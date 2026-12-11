//! Motor de inferência embutido (llama.cpp ligado direto no executável).
//!
//! Uma única thread é dona do modelo carregado e atende um pedido por vez.
//! O modelo fica na memória entre as mensagens, e o que já foi processado da
//! conversa é reaproveitado: a cada nova mensagem só o trecho novo é calculado.
//! A GPU é usada sozinha (Vulkan); o que não couber na placa roda na CPU.

use crate::providers::{ChatMessage, ChatRequest, Role};
use base64::Engine as _;
use llama_cpp_2::mtmd::{mtmd_default_marker, MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText};
use llama_cpp_2::{
    context::{params::LlamaContextParams, LlamaContext},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{params::LlamaModelParams, LlamaChatMessage, LlamaModel},
    sampling::LlamaSampler,
    token::LlamaToken,
    LlamaBackendDeviceType,
};
use serde::Serialize;
use std::{
    ffi::CString,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex, OnceLock,
    },
    time::Instant,
};
use tauri::async_runtime::{channel, Receiver, Sender};

/// Contexto pedido por padrão (o resumo da troca de modelo precisa de espaço).
const N_CTX: u32 = 8192;
/// Abaixo disto não vale a pena carregar: prefere tirar camadas da GPU.
const N_CTX_MIN: u32 = 4096;

/// Ajustes de desempenho de uma carga do modelo.
#[derive(Clone, Copy)]
struct Tune {
    /// Quantos tokens da conversa são lidos por vez.
    n_batch: u32,
    /// Folga de memória deixada livre em cada placa (o Windows e a tela também usam VRAM).
    vram_margin: usize,
    /// Núcleos usados para ler a conversa (a parte que roda na CPU).
    threads_batch: i32,
    flash: bool,
}

impl Tune {
    fn new(turbo: bool) -> Self {
        let t = threads();
        if turbo {
            let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
            Tune { n_batch: 2048, vram_margin: 512 << 20, threads_batch: logical.clamp(1, 32) as i32, flash: false }
        } else {
            Tune { n_batch: 512, vram_margin: 1 << 30, threads_batch: t, flash: false }
        }
    }
}

/// Camadas na placa pedidas na mão pela medição: -1 = normal, -2 = escolha automática pura.
static FORCE_LAYERS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// `Some(n)`: a próxima carga põe exatamente n camadas na placa. `None`: escolha automática,
/// ignorando ajuste guardado. `reset_layers` volta ao normal.
pub fn force_layers(n: Option<u32>) {
    FORCE_LAYERS.store(n.map(|v| v as i32).unwrap_or(-2), Ordering::Relaxed);
}

pub fn reset_layers() {
    FORCE_LAYERS.store(-1, Ordering::Relaxed);
}

/// Memória livre agora na melhor placa de vídeo (0 = sem placa).
pub fn gpu_free() -> u64 {
    llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .filter(|d| matches!(d.device_type, LlamaBackendDeviceType::Gpu | LlamaBackendDeviceType::IntegratedGpu))
        .map(|d| d.memory_free as u64)
        .max()
        .unwrap_or(0)
}

/// Só nos testes: finge que parte da placa está ocupada, para simular um modelo que não cabe.
fn test_vram_hold() -> usize {
    if cfg!(test) {
        std::env::var("PRUNKIE_VRAM_HOLD").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) << 20
    } else {
        0
    }
}

/// Modo TURBO: espreme mais do hardware (ver `Tune::new` e `load`).
static TURBO: AtomicBool = AtomicBool::new(false);

pub fn turbo() -> bool {
    TURBO.load(Ordering::Relaxed)
}

pub fn set_turbo(on: bool) {
    TURBO.store(on, Ordering::Relaxed);
    priority(on);
}

/// No TURBO o PrunkiE pede prioridade acima do normal ao Windows,
/// para outros programas não roubarem os núcleos no meio da resposta.
#[cfg(windows)]
fn priority(high: bool) {
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetPriorityClass(process: isize, class: u32) -> i32;
    }
    const NORMAL: u32 = 0x20;
    const ABOVE_NORMAL: u32 = 0x8000;
    unsafe {
        SetPriorityClass(GetCurrentProcess(), if high { ABOVE_NORMAL } else { NORMAL });
    }
}
#[cfg(not(windows))]
fn priority(_high: bool) {}

/// Medidas da última resposta (para mostrar o ganho real do TURBO).
#[derive(Serialize, Clone, Default)]
pub struct Stats {
    pub turbo: bool,
    /// Tempo para colocar o modelo na memória (0 = já estava carregado).
    pub load_ms: u64,
    pub gpu_layers: u32,
    pub layers: u32,
    /// Tokens da conversa que precisaram ser lidos (o resto veio do cache).
    pub prompt_tokens: u32,
    pub prompt_ms: u64,
    pub gen_tokens: u32,
    pub gen_ms: u64,
    /// Do pedido até o primeiro trecho da resposta, contando a carga do modelo.
    pub first_ms: u64,
    /// Modelo pequeno que rascunhou a resposta (vazio = sem rascunho).
    pub draft: String,
    /// Tokens que o modelo pequeno propôs e quantos o modelo grande aceitou.
    pub drafted: u32,
    pub accepted: u32,
}

fn last() -> &'static Mutex<Option<Stats>> {
    static LAST: OnceLock<Mutex<Option<Stats>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(None))
}

pub fn last_stats() -> Option<Stats> {
    last().lock().unwrap().clone()
}

pub enum Event {
    Text(String),
    End(Result<(), String>),
}

struct ChatJob {
    path: PathBuf,
    turbo: bool,
    asked: Instant,
    req: ChatRequest,
    tx: Sender<Event>,
}

enum Job {
    Chat(ChatJob),
    /// Deixa o modelo carregado antes da primeira mensagem.
    Warm(PathBuf, bool),
    /// Solta o modelo da memória (antes de apagar o arquivo, por exemplo).
    Unload(mpsc::Sender<()>),
    Status(mpsc::Sender<EngineStatus>),
}

#[derive(Serialize, Clone, Default)]
pub struct Device {
    name: String,
    backend: String,
    kind: &'static str,
    memory_total: u64,
    memory_free: u64,
}

#[derive(Serialize, Clone, Default)]
pub struct EngineStatus {
    /// Falha ao iniciar o motor (vazio = tudo certo).
    error: String,
    gpu: bool,
    devices: Vec<Device>,
    /// Arquivo do modelo que está na memória agora (vazio = nenhum).
    loaded: String,
    n_ctx: u32,
    threads: i32,
    turbo: bool,
    gpu_layers: u32,
    layers: u32,
    last: Option<Stats>,
}

fn sender() -> mpsc::Sender<Job> {
    static TX: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("prunkie-motor".into())
            .spawn(move || worker(rx))
            .expect("thread do motor");
        Mutex::new(tx)
    })
    .lock()
    .unwrap()
    .clone()
}

/// Enfileira uma conversa; os trechos da resposta chegam pelo canal devolvido.
/// Soltar o receptor cancela a geração.
pub fn chat(path: PathBuf, req: ChatRequest) -> Receiver<Event> {
    chat_with(path, req, turbo())
}

/// Igual a `chat`, escolhendo na mão se o TURBO vale para este pedido (usado na medição).
pub fn chat_with(path: PathBuf, req: ChatRequest, turbo: bool) -> Receiver<Event> {
    let (tx, rx) = channel(256);
    if let Err(mpsc::SendError(Job::Chat(job))) = sender().send(Job::Chat(ChatJob { path, turbo, asked: Instant::now(), req, tx })) {
        let _ = job.tx.try_send(Event::End(Err("o motor embutido parou de funcionar; reinicie o PrunkiE".into())));
    }
    rx
}

/// Carrega o modelo em segundo plano, para a primeira resposta não esperar a carga.
pub fn warm(path: PathBuf) {
    warm_with(path, turbo());
}

pub fn warm_with(path: PathBuf, turbo: bool) {
    let _ = sender().send(Job::Warm(path, turbo));
}

/// Bloqueia até o modelo sair da memória.
pub fn unload() {
    let (tx, rx) = mpsc::channel();
    if sender().send(Job::Unload(tx)).is_ok() {
        let _ = rx.recv();
    }
}

pub fn status() -> EngineStatus {
    let (tx, rx) = mpsc::channel();
    if sender().send(Job::Status(tx)).is_ok() {
        if let Ok(s) = rx.recv() {
            return s;
        }
    }
    EngineStatus { error: "o motor embutido parou de funcionar; reinicie o PrunkiE".into(), ..Default::default() }
}

fn threads() -> i32 {
    // Núcleos físicos rendem mais que os lógicos; sem como contar, metade dos lógicos.
    let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    (logical / 2).clamp(1, 16) as i32
}

fn base_status(backend: &LlamaBackend) -> EngineStatus {
    let devices: Vec<Device> = llama_cpp_2::list_llama_ggml_backend_devices()
        .into_iter()
        .map(|d| Device {
            name: if d.description.is_empty() { d.name } else { d.description },
            backend: d.backend,
            kind: match d.device_type {
                LlamaBackendDeviceType::Gpu => "gpu",
                LlamaBackendDeviceType::IntegratedGpu => "igpu",
                LlamaBackendDeviceType::Cpu => "cpu",
                _ => "outro",
            },
            memory_total: d.memory_total as u64,
            memory_free: d.memory_free as u64,
        })
        .collect();
    EngineStatus {
        error: String::new(),
        gpu: backend.supports_gpu_offload() && devices.iter().any(|d| d.kind == "gpu" || d.kind == "igpu"),
        devices,
        loaded: String::new(),
        n_ctx: 0,
        threads: threads(),
        turbo: turbo(),
        gpu_layers: 0,
        layers: 0,
        last: last_stats(),
    }
}

fn worker(rx: mpsc::Receiver<Job>) {
    let mut backend = match LlamaBackend::init() {
        Ok(b) => b,
        Err(e) => {
            let msg = format!("não consegui iniciar o motor embutido: {e}");
            for job in rx {
                match job {
                    Job::Chat(j) => drop(j.tx.blocking_send(Event::End(Err(msg.clone())))),
                    Job::Unload(ack) => drop(ack.send(())),
                    Job::Warm(..) => {}
                    Job::Status(tx) => drop(tx.send(EngineStatus { error: msg.clone(), ..Default::default() })),
                }
            }
            return;
        }
    };
    backend.void_logs();
    let mut next: Option<Job> = None;
    loop {
        let job = match next.take() {
            Some(j) => j,
            None => match rx.recv() {
                Ok(j) => j,
                Err(_) => return,
            },
        };
        match job {
            Job::Unload(ack) => drop(ack.send(())),
            Job::Status(tx) => drop(tx.send(base_status(&backend))),
            Job::Warm(path, turbo) => next = serve(&mut backend, path, turbo, None, &rx),
            Job::Chat(job) => next = serve(&mut backend, job.path.clone(), job.turbo, Some(job), &rx),
        }
    }
}

/// Carrega o modelo e atende enquanto os pedidos forem para ele (com o mesmo ajuste).
/// Devolve o primeiro pedido que precisa de outra coisa (outro modelo, soltar da memória).
fn serve(backend: &mut LlamaBackend, path: PathBuf, turbo: bool, first: Option<ChatJob>, rx: &mpsc::Receiver<Job>) -> Option<Job> {
    let fail = |e: String| {
        if let Some(job) = &first {
            let _ = job.tx.blocking_send(Event::End(Err(e)));
        }
    };
    let started = Instant::now();
    // TURBO: um modelo pequeno da mesma família rascunha e o grande só confere.
    let draft_path = if turbo { super::draft_for(&path) } else { None };
    let draft_bytes = draft_path.as_ref().and_then(|p| p.metadata().ok()).map(|m| m.len() as usize + (256 << 20)).unwrap_or(0);
    let (model, cparams, gpu_layers) = match load(backend, &path, Tune::new(turbo), draft_bytes) {
        Ok(x) => x,
        Err(e) => {
            fail(e);
            return None;
        }
    };
    let mut ctx = match model.new_context(backend, cparams) {
        Ok(c) => c,
        Err(e) => {
            fail(format!("não consegui preparar o modelo: {e}"));
            return None;
        }
    };
    let layers = model.n_layer() + 1; // as camadas do modelo mais a de saída
    let gpu_layers = gpu_layers.min(layers);
    let mut load_ms;
    // Tokens que já estão calculados dentro do contexto (para reaproveitar entre mensagens).
    let mut cached: Vec<LlamaToken> = Vec::new();
    // Só com placa de vídeo: no processador esse ensaio custaria mais do que economiza.
    if first.is_none() && gpu_layers > 0 {
        warm_up(&model, &mut ctx);
    }
    let draft_model = draft_path.as_ref().and_then(|p| {
        let params = LlamaModelParams::default().with_n_gpu_layers(if gpu_layers > 0 { 999 } else { 0 });
        let m = LlamaModel::load_from_file(backend, p, &params).ok()?;
        same_vocab(&model, &m).then_some(m)
    });
    let mut draft = draft_model.as_ref().and_then(|m| {
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(ctx.n_ctx()))
            .with_n_batch(512)
            .with_n_threads(threads())
            .with_n_threads_batch(threads());
        let name = draft_path.as_ref()?.file_name()?.to_str()?.to_string();
        Some(Draft { ctx: m.new_context(backend, params).ok()?, cached: Vec::new(), name })
    });
    backend.void_logs();
    load_ms = started.elapsed().as_millis() as u64;
    let mut vision = Vision::default();
    let mut job = first;
    loop {
        if let Some(job) = job.take() {
            let mut stats = Stats { turbo, load_ms, gpu_layers, layers, ..Default::default() };
            // A parte de visão só é carregada quando chega a primeira imagem.
            if !vision.tried && job.req.messages.iter().any(|m| !m.images.is_empty()) {
                vision.tried = true;
                let mmproj = super::mmproj_path(&path);
                if let Some(p) = mmproj.to_str().filter(|_| mmproj.is_file()) {
                    let params = MtmdContextParams { use_gpu: gpu_layers > 0, print_timings: false, n_threads: threads(), ..Default::default() };
                    vision.ctx = MtmdContext::init_from_file(p, &model, &params).ok().filter(|c| c.support_vision() || c.support_audio());
                    backend.void_logs();
                }
            }
            let result = generate(&model, &mut ctx, &mut cached, &mut vision, draft.as_mut(), &job, &mut stats);
            *last().lock().unwrap() = Some(stats);
            let _ = job.tx.blocking_send(Event::End(result));
        }
        load_ms = 0;
        job = loop {
            match rx.recv() {
                Ok(Job::Chat(j)) if j.path == path && j.turbo == turbo => break Some(j),
                Ok(Job::Warm(p, t)) if p == path && t == turbo => {}
                Ok(Job::Status(tx)) => {
                    let mut s = base_status(backend);
                    s.loaded = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
                    s.n_ctx = ctx.n_ctx();
                    s.gpu_layers = gpu_layers;
                    s.layers = layers;
                    let _ = tx.send(s);
                }
                Ok(other) => return Some(other),
                Err(_) => return None,
            }
        };
    }
}
fn load(backend: &mut LlamaBackend, path: &Path, tune: Tune, extra_vram: usize) -> Result<(LlamaModel, LlamaContextParams, u32), String> {
    // Com ajuste guardado: se a placa está mais cheia hoje e a carga não fecha, volta para a
    // escolha automática em vez de dar erro.
    let saved = FORCE_LAYERS.load(Ordering::Relaxed) == -1 && super::tuned_layers(path, gpu_free()).is_some();
    if saved {
        if let Ok((model, cparams, gpu_layers)) = load_with(backend, path, tune, extra_vram, true) {
            if model.new_context(backend, cparams.clone()).is_ok() {
                return Ok((model, cparams, gpu_layers));
            }
        }
    }
    load_with(backend, path, tune, extra_vram, false)
}

fn load_with(backend: &mut LlamaBackend, path: &Path, tune: Tune, extra_vram: usize, use_saved: bool) -> Result<(LlamaModel, LlamaContextParams, u32), String> {    let trained = super::gguf::read(path).map(|i| i.context_length).unwrap_or(0);
    let n_ctx = if trained == 0 { N_CTX } else { N_CTX.min(trained as u32) };
    let t = threads();
    let mut cparams = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(n_ctx))
        .with_n_batch(tune.n_batch)
        .with_n_ubatch(tune.n_batch.min(1024))
        .with_n_threads(t)
        .with_n_threads_batch(tune.threads_batch);
    if tune.flash {
        cparams = cparams.with_flash_attention_policy(llama_cpp_sys_2::LLAMA_FLASH_ATTN_TYPE_ENABLED);
    }
    // Camadas na placa: a medição pede um número na mão; fora dela vale o que a medição
    // guardou para este modelo, se a placa está tão livre quanto estava na hora.
    let forced = match FORCE_LAYERS.load(Ordering::Relaxed) {
        n if n >= 0 => Some(n as u32),
        -2 => None, // medição pedindo a escolha automática, sem olhar o que está guardado
        _ if use_saved => super::tuned_layers(path, gpu_free()),
        _ => None,
    };
    let mut mparams = Box::pin(match forced {
        Some(n) => LlamaModelParams::default().with_n_gpu_layers(n),
        None => LlamaModelParams::default(),
    });

    // Deixa o llama.cpp medir a memória livre e decidir quantas camadas vão para a GPU.
    // Se não der para medir, segue com o padrão (tudo na GPU quando existe uma).
    if let Some(cpath) = path.to_str().and_then(|s| CString::new(s).ok()).filter(|_| forced.is_none()) {
        // O arquivo de visão também vai para a placa: reserva o espaço dele.
        let vision_bytes = super::mmproj_path(path).metadata().map(|m| m.len() as usize).unwrap_or(0);
        let mut margins = vec![tune.vram_margin + vision_bytes + extra_vram + test_vram_hold(); llama_cpp_2::max_devices().max(1)];
        let _ = mparams.as_mut().fit_params(
            &cpath,
            &mut cparams,
            &mut margins,
            N_CTX_MIN.min(n_ctx),
            llama_cpp_sys_2::GGML_LOG_LEVEL_ERROR,
        );
        backend.void_logs(); // o ajuste acima mexe no destino dos logs
    }

    let model = LlamaModel::load_from_file(backend, path, &mparams)
        .map_err(|e| format!("não consegui carregar o modelo: {e}"))?;
    // Negativo quer dizer "todas as camadas".
    let gpu_layers = u32::try_from(mparams.n_gpu_layers()).unwrap_or(u32::MAX);
    Ok((model, cparams, gpu_layers))
}

/// Roda uma leitura e um passo de escrita de mentira. Na primeira vez a placa de vídeo
/// prepara os programas dela (leva segundos); feito aqui, a primeira resposta não paga isso.
fn warm_up(model: &LlamaModel, ctx: &mut LlamaContext<'_>) {
    let Some(bos) = model.vocab().tokenize(b"a", false, false).first().copied() else { return };
    // Tamanhos diferentes de leitura usam programas diferentes: bloco cheio, médio e um token só.
    let full = (ctx.n_batch() as usize).min(1024).min(ctx.n_ctx() as usize / 2).max(1);
    let mut batch = LlamaBatch::new(full, 1);
    for n in [full, full.min(256), 1] {
        batch.clear();
        for i in 0..n {
            let _ = batch.add(bos, i as i32, &[0], i + 1 == n);
        }
        let _ = ctx.decode(&mut batch);
        ctx.clear_kv_cache();
    }
}

/// Monta o texto final no formato de conversa que o modelo foi treinado para ler.
fn prompt(model: &LlamaModel, fixed: Option<&str>, system: Option<&str>, messages: &[crate::providers::ChatMessage]) -> Result<String, String> {
    let role = |r: Role| if r == Role::User { "user" } else { "assistant" };
    let mut chat = Vec::with_capacity(messages.len() + 1);
    let mut push = |role: &str, content: &str| -> Result<(), String> {
        // Um byte nulo no meio cortaria o texto na fronteira com o C.
        chat.push(LlamaChatMessage::new(role.to_string(), content.replace('\0', "")).map_err(|e| e.to_string())?);
        Ok(())
    };
    if let Some(s) = system {
        push("system", s)?;
    }
    for m in messages {
        // O raciocínio de respostas antigas não volta para o modelo: só a resposta.
        let content = match (m.role, m.content.rfind("</think>")) {
            (Role::User, _) | (_, None) => m.content.as_str(),
            (_, Some(i)) => m.content[i + "</think>".len()..].trim_start(),
        };
        push(role(m.role), content)?;
    }
    // Template corrigido pela checagem de segurança tem preferência sobre o do arquivo.
    let fixed = fixed.and_then(|t| llama_cpp_2::model::LlamaChatTemplate::new(t).ok());
    if let Some(tmpl) = fixed.map(Ok).or_else(|| Some(model.chat_template(None))).and_then(|t| t.ok()) {
        if let Ok(text) = model.apply_chat_template(&tmpl, &chat, true) {
            return Ok(text);
        }
    }
    // Modelo sem template (ou com um que o motor não entende): ChatML, o formato mais comum.
    let mut out = String::new();
    if let Some(s) = system {
        out.push_str(&format!("<|im_start|>system\n{s}<|im_end|>\n"));
    }
    for m in messages {
        out.push_str(&format!("<|im_start|>{}\n{}<|im_end|>\n", role(m.role), m.content));
    }
    out.push_str("<|im_start|>assistant\n");
    Ok(out)
}

/// Modelo que pensa antes de responder (template com <think>): o raciocínio já começa fechado,
/// como o "enable_thinking=false" do Qwen3. Nos outros modelos não muda nada.
fn skip_thinking(model: &LlamaModel, fixed: Option<&str>, text: &mut String) {
    let template = fixed.map(str::to_string).or_else(|| model.meta_val_str("tokenizer.chat_template").ok()).unwrap_or_default();
    if text.trim_end().ends_with("<think>") {
        text.push_str("\n\n</think>\n\n");
    } else if template.contains("</think>") && !text.trim_end().ends_with("</think>") {
        text.push_str("<think>\n\n</think>\n\n");
    }
}

fn sampler(temperature: Option<f32>) -> LlamaSampler {
    let t = temperature.unwrap_or(0.7);
    if t <= 0.0 {
        return LlamaSampler::chain_simple([LlamaSampler::greedy()]);
    }
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ d.as_secs() as u32)
        .unwrap_or(42);
    LlamaSampler::chain_simple([
        LlamaSampler::top_k(40),
        LlamaSampler::top_p(0.95, 1),
        LlamaSampler::min_p(0.05, 1),
        LlamaSampler::temp(t),
        LlamaSampler::dist(seed),
    ])
}

/// Modelo pequeno que rascunha os próximos tokens para o grande conferir de uma vez só.
struct Draft<'a> {
    ctx: LlamaContext<'a>,
    /// Tokens que já estão calculados no contexto do rascunho.
    cached: Vec<LlamaToken>,
    name: String,
}

/// Quantos tokens o rascunho propõe por rodada, no máximo.
const DRAFT_MAX: usize = 8;
/// O rascunho para quando a própria certeza cai abaixo disto (chutes custam mais do que rendem).
const DRAFT_P_MIN: f32 = 0.75;

/// Os dois modelos precisam "falar" os mesmos tokens para um conferir o outro.
fn same_vocab(a: &LlamaModel, b: &LlamaModel) -> bool {
    let (na, nb) = (a.n_vocab(), b.n_vocab());
    if (na - nb).abs() > 128 {
        return false;
    }
    let (mut pa, mut pb) = (Vec::new(), Vec::new());
    (5..na.min(nb)).all(|i| {
        pa.clear();
        pb.clear();
        a.vocab().token_to_piece_into(LlamaToken::new(i), &mut pa, true, None);
        b.vocab().token_to_piece_into(LlamaToken::new(i), &mut pb, true, None);
        pa == pb
    })
}

/// Token mais provável e a probabilidade dele.
fn top(logits: &[f32]) -> (LlamaToken, f32) {
    let (mut best, mut max) = (0usize, f32::NEG_INFINITY);
    for (i, &l) in logits.iter().enumerate() {
        if l > max {
            (best, max) = (i, l);
        }
    }
    let sum: f32 = logits.iter().map(|&l| (l - max).exp()).sum();
    (LlamaToken::new(best as i32), 1.0 / sum)
}

/// Deixa o contexto do rascunho com exatamente estes tokens calculados.
fn sync_draft(d: &mut Draft<'_>, tokens: &[LlamaToken]) -> bool {
    let mut keep = d.cached.iter().zip(tokens).take_while(|(a, b)| a == b).count();
    if keep < d.cached.len() {
        if !(keep > 0 && matches!(d.ctx.clear_kv_cache_seq(Some(0), Some(keep as u32), None), Ok(true))) {
            d.ctx.clear_kv_cache();
            keep = 0;
        }
        d.cached.truncate(keep);
    }
    let n_batch = d.ctx.n_batch() as usize;
    let mut batch = LlamaBatch::new(n_batch, 1);
    for chunk in tokens[keep..].chunks(n_batch) {
        batch.clear();
        for (i, tok) in chunk.iter().enumerate() {
            if batch.add(*tok, (d.cached.len() + i) as i32, &[0], false).is_err() {
                return false;
            }
        }
        if d.ctx.decode(&mut batch).is_err() {
            d.ctx.clear_kv_cache();
            d.cached.clear();
            return false;
        }
        d.cached.extend_from_slice(chunk);
    }
    true
}

/// Parte de visão do modelo (arquivo mmproj), quando existe.
#[derive(Default)]
struct Vision {
    ctx: Option<MtmdContext>,
    tried: bool,
    /// A última conversa calculada tinha imagem: o que está no contexto não serve de cache de texto.
    dirty: bool,
}

/// Lê uma conversa com imagens: o texto vira tokens e cada imagem vira os vetores que o modelo entende.
/// Devolve quantas posições do contexto ficaram ocupadas.
fn read_with_images(model: &LlamaModel, ctx: &mut LlamaContext<'_>, vision: &mut Vision, job: &ChatJob, budget: usize, stats: &mut Stats) -> Result<usize, String> {
    let mm = vision.ctx.as_mut().ok_or("este modelo não tem a parte de visão instalada; baixe de novo um modelo que traga o arquivo de visão")?;
    let marker = mtmd_default_marker();
    let fixed = crate::security::fixed_template(&job.path);
    let n_batch = ctx.n_batch() as i32;
    let mut messages = &job.req.messages[..];
    loop {
        // Cada imagem entra como uma marca no começo da mensagem; o texto não pode conter a marca.
        let marked: Vec<ChatMessage> = messages
            .iter()
            .map(|m| {
                let text = m.content.replace(marker, "<media>");
                let content = if m.images.is_empty() { text } else { format!("{}\n{text}", marker.repeat(m.images.len())) };
                ChatMessage { role: m.role, content, images: Vec::new() }
            })
            .collect();
        let text = prompt(model, fixed.as_deref(), job.req.system.as_deref(), &marked)?;
        let mut bitmaps = Vec::new();
        for image in messages.iter().flat_map(|m| &m.images) {
            let bytes = base64::engine::general_purpose::STANDARD.decode(&image.data).map_err(|_| "imagem inválida")?;
            bitmaps.push(MtmdBitmap::from_buffer(mm, &bytes, false).map_err(|_| "não consegui abrir a imagem")?);
        }
        let refs: Vec<&MtmdBitmap> = bitmaps.iter().collect();
        let chunks = mm
            .tokenize(MtmdInputText { text, add_special: true, parse_special: true }, &refs)
            .map_err(|e| format!("não consegui preparar a imagem: {e}"))?;
        let total = chunks.total_tokens();
        if total <= budget {
            if job.tx.is_closed() {
                return Ok(0);
            }
            ctx.clear_kv_cache();
            stats.prompt_tokens = total as u32;
            let n = chunks.eval_chunks(mm, ctx, 0, 0, n_batch, true).map_err(|e| {
                ctx.clear_kv_cache();
                format!("falha ao processar a imagem: {e}")
            })?;
            return Ok(n as usize);
        }
        if messages.len() <= 1 {
            return Err(format!("a mensagem com imagem não cabe na memória de trabalho deste modelo ({total} de {budget} tokens)"));
        }
        messages = &messages[2.min(messages.len() - 1)..];
    }
}

fn generate(model: &LlamaModel, ctx: &mut LlamaContext<'_>, cached: &mut Vec<LlamaToken>, vision: &mut Vision, draft: Option<&mut Draft<'_>>, job: &ChatJob, stats: &mut Stats) -> Result<(), String> {
    let vocab = model.vocab();
    let n_ctx = ctx.n_ctx() as usize;
    let max_new = job.req.max_tokens() as usize;
    // Espaço garantido para a resposta; o resto é para a conversa.
    let budget = n_ctx - max_new.min(n_ctx / 4).max(64);
    let n_batch = ctx.n_batch() as usize;
    let mut batch = LlamaBatch::new(n_batch, 1);
    let reading = Instant::now();

    // `pos`: posição do próximo token no contexto. `track`: o contexto serve de cache de texto.
    let (mut pos, mut logits_at, track) = if job.req.messages.iter().any(|m| !m.images.is_empty()) {
        cached.clear();
        vision.dirty = true;
        let n = read_with_images(model, ctx, vision, job, budget, stats)?;
        if n == 0 {
            return Ok(()); // cancelado antes de ler
        }
        (n, -1, false)
    } else {
        if vision.dirty {
            ctx.clear_kv_cache();
            cached.clear();
            vision.dirty = false;
        }
        // Conversa longa demais para o contexto: as mensagens mais antigas saem primeiro.
        let mut messages = &job.req.messages[..];
        let tokens = loop {
            let fixed = crate::security::fixed_template(&job.path);
            let mut text = prompt(model, fixed.as_deref(), job.req.system.as_deref(), messages)?;
            if job.req.no_think {
                skip_thinking(model, fixed.as_deref(), &mut text);
            }
            let tokens = vocab.tokenize(text.as_bytes(), true, true);
            if tokens.len() <= budget {
                break tokens;
            }
            if messages.len() <= 1 {
                return Err(format!(
                    "a mensagem não cabe na memória de trabalho deste modelo ({} de {budget} tokens). Encurte o texto ou a memória compartilhada",
                    tokens.len()
                ));
            }
            // Tira um par usuário/assistente para a conversa continuar começando pelo usuário.
            messages = &messages[2.min(messages.len() - 1)..];
        };

        // Reaproveita o começo que já está calculado de uma mensagem anterior.
        let mut keep = cached.iter().zip(&tokens).take_while(|(a, b)| a == b).count();
        if keep == tokens.len() {
            keep -= 1; // precisa calcular ao menos um token para ter de onde continuar
        }
        if keep < cached.len() {
            let partial_ok = keep > 0 && matches!(ctx.clear_kv_cache_seq(Some(0), Some(keep as u32), None), Ok(true));
            if !partial_ok {
                ctx.clear_kv_cache();
                keep = 0;
            }
        }
        cached.truncate(keep);

        let todo = &tokens[keep..];
        stats.prompt_tokens = todo.len() as u32;
        for (ci, chunk) in todo.chunks(n_batch).enumerate() {
            if job.tx.is_closed() {
                return Ok(()); // cancelado enquanto lia a conversa
            }
            batch.clear();
            let last_chunk = (ci + 1) * n_batch >= todo.len();
            for (i, tok) in chunk.iter().enumerate() {
                let last = last_chunk && i + 1 == chunk.len();
                batch.add(*tok, cached.len() as i32 + i as i32, &[0], last).map_err(|e| e.to_string())?;
            }
            if let Err(e) = ctx.decode(&mut batch) {
                ctx.clear_kv_cache();
                cached.clear();
                return Err(format!("falha ao processar a conversa: {e}"));
            }
            cached.extend_from_slice(chunk);
        }
        (cached.len(), batch.n_tokens() - 1, true)
    };

    stats.prompt_ms = reading.elapsed().as_millis() as u64;
    let writing = Instant::now();
    let mut sampler = sampler(job.req.temperature);
    let mut decoder = encoding_rs::UTF_8.new_decoder();
    let mut piece: Vec<u8> = Vec::with_capacity(32);
    // Manda um token para a tela. Devolve falso quando quem pediu foi embora (Esc).
    let mut emit = |token: LlamaToken, stats: &mut Stats| -> bool {
        piece.clear();
        vocab.token_to_piece_into(token, &mut piece, false, None);
        if piece.is_empty() {
            // Marcas de raciocínio são tokens especiais: passam adiante para a tela
            // poder recolher o raciocínio. Os outros tokens especiais seguem ocultos.
            vocab.token_to_piece_into(token, &mut piece, true, None);
            if !matches!(piece.as_slice(), b"<think>" | b"</think>") {
                piece.clear();
            }
        }
        let mut text = String::with_capacity(decoder.max_utf8_buffer_length(piece.len()).unwrap_or(piece.len() * 3 + 4));
        let _ = decoder.decode_to_string(&piece, &mut text, false);
        if !text.is_empty() && job.tx.blocking_send(Event::Text(text)).is_err() {
            return false;
        }
        if stats.gen_tokens == 0 {
            stats.first_ms = job.asked.elapsed().as_millis() as u64;
        }
        stats.gen_tokens += 1;
        stats.gen_ms = writing.elapsed().as_millis() as u64;
        true
    };

    // Com rascunho: o modelo pequeno propõe alguns tokens e o grande confere todos numa
    // leitura só. Os que batem saem de graça; no primeiro que não bate, vale o do grande.
    let mut draft = draft;
    if !draft.as_deref_mut().is_some_and(|d| track && sync_draft(d, cached)) {
        draft = None;
    }
    if let Some(d) = draft.as_deref_mut() {
        stats.draft = d.name.clone();
        let mut dbatch = LlamaBatch::new(1, 1);
        let envf = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        let (draft_max, p_min) = (envf("PRUNKIE_DRAFT_MAX", DRAFT_MAX as f32) as usize, envf("PRUNKIE_DRAFT_PMIN", DRAFT_P_MIN));
        let mut drafted: Vec<LlamaToken> = Vec::with_capacity(draft_max);
        let mut produced = 0usize;
        let mut last = sampler.sample(ctx, logits_at);
        let mut draft_ok = true;
        while !vocab.is_eog(last) && produced < max_new && pos + 1 < n_ctx && !job.tx.is_closed() {
            if !emit(last, stats) {
                break;
            }
            produced += 1;
            // 1. O pequeno lê o último token e propõe os próximos.
            drafted.clear();
            let room = (n_ctx - pos - 1).min(max_new - produced).min(draft_max);
            let base = d.cached.len();
            let mut feed = last;
            while draft_ok {
                dbatch.clear();
                if dbatch.add(feed, d.cached.len() as i32, &[0], true).is_err() || d.ctx.decode(&mut dbatch).is_err() {
                    draft_ok = false;
                    break;
                }
                d.cached.push(feed);
                if drafted.len() >= room {
                    break;
                }
                let (tok, p) = top(d.ctx.get_logits_ith(0));
                if p < p_min || vocab.is_eog(tok) {
                    break;
                }
                drafted.push(tok);
                feed = tok;
            }
            if !draft_ok {
                drafted.clear();
            }
            // 2. O grande lê o último token e o rascunho inteiro de uma vez.
            batch.clear();
            batch.add(last, pos as i32, &[0], true).map_err(|e| e.to_string())?;
            for (k, tok) in drafted.iter().enumerate() {
                batch.add(*tok, (pos + 1 + k) as i32, &[0], true).map_err(|e| e.to_string())?;
            }
            if let Err(e) = ctx.decode(&mut batch) {
                ctx.clear_kv_cache();
                cached.clear();
                return Err(format!("falha ao gerar a resposta: {e}"));
            }
            // 3. Confere: aceita enquanto o grande escolheria o mesmo token.
            let mut ok = 0usize;
            let mut next = sampler.sample(ctx, 0);
            while ok < drafted.len() && next == drafted[ok] && produced < max_new {
                if !emit(next, stats) {
                    break;
                }
                produced += 1;
                ok += 1;
                next = sampler.sample(ctx, ok as i32);
            }
            stats.drafted += drafted.len() as u32;
            stats.accepted += ok as u32;
            cached.push(last);
            cached.extend_from_slice(&drafted[..ok]);
            pos += 1 + ok;
            if ok < drafted.len() {
                // Sobra do rascunho que não valeu: sai dos dois contextos.
                if !matches!(ctx.clear_kv_cache_seq(Some(0), Some(pos as u32), None), Ok(true)) {
                    ctx.clear_kv_cache();
                    cached.clear();
                    break;
                }
            }
            let keep = (base + 1 + ok).min(d.cached.len());
            if keep < d.cached.len() {
                if matches!(d.ctx.clear_kv_cache_seq(Some(0), Some(keep as u32), None), Ok(true)) {
                    d.cached.truncate(keep);
                } else {
                    d.ctx.clear_kv_cache();
                    d.cached.clear();
                    draft_ok = false;
                }
            }
            last = next;
        }
        stats.gen_ms = writing.elapsed().as_millis() as u64;
        return Ok(());
    }

    for _ in 0..max_new {
        if pos >= n_ctx || job.tx.is_closed() {
            break;
        }
        let token = sampler.sample(ctx, logits_at);
        if vocab.is_eog(token) {
            break;
        }
        if !emit(token, stats) {
            break; // quem pediu foi embora (Esc)
        }
        batch.clear();
        batch.add(token, pos as i32, &[0], true).map_err(|e| e.to_string())?;
        if let Err(e) = ctx.decode(&mut batch) {
            ctx.clear_kv_cache();
            cached.clear();
            return Err(format!("falha ao gerar a resposta: {e}"));
        }
        pos += 1;
        if track {
            cached.push(token);
        }
        logits_at = 0;
        stats.gen_ms = writing.elapsed().as_millis() as u64;
    }
    Ok(())
}
