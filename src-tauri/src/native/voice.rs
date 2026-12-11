//! Voz neural local, para a conversa por voz: fala (Supertonic) e escuta (Whisper).
//!
//! Os dois rodam no processador, pelo sherpa-onnx, então o modelo de texto continua na placa de
//! vídeo e não precisa sair da memória a cada fala. Nenhum áudio sai do PC.
//! Os modelos vêm do Hugging Face com a versão fixada; cada arquivo é conferido pela assinatura
//! publicada (SHA-256 nos arquivos grandes, a assinatura do git nos pequenos).

use super::{err, models_dir, stream, PullEvent, HUB};
use crate::{commands::Inflight, error::AppResult, providers::Registry};
use base64::Engine;
use futures_util::{
    future::{AbortHandle, Abortable},
    StreamExt,
};
use serde::Serialize;
use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use sherpa_onnx::{GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{ipc::Channel, State};

struct Pack {
    id: &'static str,
    title: &'static str,
    repo: &'static str,
    /// Arquivos soltos e pastas (terminadas em "/") que interessam.
    wanted: &'static [&'static str],
    size: u64,
}

const SPEAK: Pack = Pack {
    id: "fala",
    title: "Voz neural (Supertonic 3)",
    repo: "csukuangfj2/sherpa-onnx-supertonic-3-tts-int8-2026-05-11",
    wanted: &["duration_predictor.int8.onnx", "text_encoder.int8.onnx", "vector_estimator.int8.onnx", "vocoder.int8.onnx", "tts.json", "unicode_indexer.bin", "voice.bin"],
    size: 145_300_000,
};
const HEAR: Pack = Pack {
    id: "escuta",
    title: "Reconhecimento de fala (Whisper small)",
    repo: "csukuangfj/sherpa-onnx-whisper-small",
    wanted: &["small-encoder.int8.onnx", "small-decoder.int8.onnx", "small-tokens.txt"],
    size: 360_000_000,
};
const PACKS: [&Pack; 2] = [&SPEAK, &HEAR];

/// As dez vozes do modelo: as cinco primeiras são femininas. Todas falam qualquer língua dele.
const VOICE_COUNT: i32 = 10;
const FEMALE: i32 = 5;
fn dir(p: &Pack) -> AppResult<PathBuf> {
    let d = models_dir()?.join("voz").join(p.id);
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn ready(p: &Pack) -> bool {
    dir(p).map(|d| d.join("pronto.json").is_file()).unwrap_or(false)
}

#[derive(Serialize)]
pub struct VoicePack {
    id: String,
    title: String,
    repo: String,
    size: u64,
    installed: bool,
}

#[derive(Serialize)]
pub struct NeuralVoice {
    id: String,
    name: String,
    lang: String,
    female: bool,
}

#[derive(Serialize)]
pub struct VoiceState {
    packs: Vec<VoicePack>,
    voices: Vec<NeuralVoice>,
}

/// O que já está no PC e as vozes neurais que existem.
#[tauri::command]
pub fn voice_state() -> VoiceState {
    VoiceState {
        packs: PACKS.iter().map(|p| VoicePack { id: p.id.into(), title: p.title.into(), repo: p.repo.into(), size: p.size, installed: ready(p) }).collect(),
        voices: (0..VOICE_COUNT).map(|sid| NeuralVoice { id: format!("neural:{sid}"), name: format!("{}", if sid < FEMALE { sid + 1 } else { sid - FEMALE + 1 }), lang: String::new(), female: sid < FEMALE }).collect(),
    }
}

/// Caminho de arquivo do repositório que pode virar caminho no disco.
fn safe(path: &str) -> bool {
    !path.is_empty() && path.len() < 200 && path.split('/').all(|s| !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
}

struct Remote {
    path: String,
    size: u64,
    sha256: Option<String>,
    git: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Confere um arquivo já no disco contra o que o repositório publicou.
fn verified(file: &Path, r: &Remote) -> bool {
    let Ok(bytes) = std::fs::read(file) else { return false };
    if bytes.len() as u64 != r.size {
        return false;
    }
    match &r.sha256 {
        Some(want) => hex(&Sha256::digest(&bytes)) == *want,
        None => {
            let mut h = Sha1::new();
            h.update(format!("blob {}\0", bytes.len()).as_bytes());
            h.update(&bytes);
            hex(&h.finalize()) == r.git
        }
    }
}

async fn download(http: reqwest::Client, p: &'static Pack, on_event: &Channel<PullEvent>) -> AppResult<()> {
    let say = |status: &str, total: u64, completed: u64| {
        let _ = on_event.send(PullEvent::Progress { status: status.into(), total, completed });
    };
    say("consultando o Hugging Face", 0, 0);
    let info: Value = stream::check(http.get(format!("{HUB}/api/models/{}", p.repo)).send().await?).await?.json().await?;
    let rev = info["sha"].as_str().filter(|x| x.len() == 40 && x.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(|| err("o Hugging Face não informou a versão do repositório"))?.to_string();
    let tree: Value = stream::check(http.get(format!("{HUB}/api/models/{}/tree/{rev}", p.repo)).query(&[("recursive", "true")]).send().await?).await?.json().await?;
    let files: Vec<Remote> = tree
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["type"] == "file")
        .filter_map(|f| {
            let path = f["path"].as_str()?;
            let hit = p.wanted.iter().any(|w| if w.ends_with('/') { path.starts_with(w) } else { path == *w });
            (hit && safe(path)).then(|| Remote {
                path: path.into(),
                size: f["lfs"]["size"].as_u64().or(f["size"].as_u64()).unwrap_or(0),
                sha256: f["lfs"]["oid"].as_str().map(|s| s.to_ascii_lowercase()),
                git: f["oid"].as_str().unwrap_or("").to_ascii_lowercase(),
            })
        })
        .collect();
    if p.wanted.iter().filter(|w| !w.ends_with('/')).any(|w| !files.iter().any(|f| f.path == *w)) {
        return Err(err("o repositório não tem todos os arquivos esperados"));
    }
    let root = dir(p)?;
    let total: u64 = files.iter().map(|f| f.size).sum();
    let mut done = 0u64;
    let mut last = Instant::now();
    for f in &files {
        let dest = root.join(&f.path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let (d2, r2) = (dest.clone(), Remote { path: f.path.clone(), size: f.size, sha256: f.sha256.clone(), git: f.git.clone() });
        if dest.is_file() && tauri::async_runtime::spawn_blocking(move || verified(&d2, &r2)).await.unwrap_or(false) {
            done += f.size;
            continue;
        }
        let part = root.join(format!("{}.part", f.path));
        let resp = stream::check(http.get(format!("{HUB}/{}/resolve/{rev}/{}", p.repo, f.path)).send().await?).await?;
        let mut out = std::fs::File::create(&part)?;
        let mut body = resp.bytes_stream();
        let mut got = 0u64;
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            got += chunk.len() as u64;
            if got > f.size {
                drop(out);
                let _ = std::fs::remove_file(&part);
                return Err(err("o servidor enviou mais dados que o tamanho publicado; download descartado"));
            }
            out.write_all(&chunk)?;
            if last.elapsed().as_millis() >= 150 {
                last = Instant::now();
                say("baixando", total, done + got);
            }
        }
        out.flush()?;
        drop(out);
        let (p2, r2) = (part.clone(), Remote { path: f.path.clone(), size: f.size, sha256: f.sha256.clone(), git: f.git.clone() });
        if !tauri::async_runtime::spawn_blocking(move || verified(&p2, &r2)).await.unwrap_or(false) {
            let _ = std::fs::remove_file(&part);
            return Err(err(format!("o arquivo {} não bate com a assinatura publicada; download descartado", f.path)));
        }
        std::fs::rename(&part, &dest)?;
        done += f.size;
        say("baixando", total, done);
    }
    std::fs::write(root.join("pronto.json"), serde_json::to_string_pretty(&serde_json::json!({ "repo": p.repo, "revision": rev, "files": files.len(), "bytes": total }))?)?;
    Ok(())
}

/// Baixa um dos dois pacotes de voz ("fala" ou "escuta"). Cancelável com cancel_message(request_id).
#[tauri::command]
pub async fn voice_download(registry: State<'_, Registry>, inflight: State<'_, Inflight>, request_id: String, id: String, on_event: Channel<PullEvent>) -> AppResult<()> {
    let p = PACKS.iter().copied().find(|p| p.id == id).ok_or_else(|| err("pacote de voz desconhecido"))?;
    let (handle, reg) = AbortHandle::new_pair();
    inflight.register(&request_id, handle);
    let outcome = Abortable::new(download(registry.http.clone(), p, &on_event), reg).await;
    inflight.remove(&request_id);
    match outcome {
        Err(_) => {
            let _ = on_event.send(PullEvent::Stopped);
            Ok(())
        }
        Ok(Ok(())) => {
            let _ = on_event.send(PullEvent::Done);
            Ok(())
        }
        Ok(Err(e)) => {
            let _ = on_event.send(PullEvent::Error { message: e.to_string() });
            Err(e)
        }
    }
}

fn threads() -> i32 {
    (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) / 2).clamp(2, 8) as i32
}

fn text_of(p: &Path) -> Option<String> {
    Some(p.to_string_lossy().into_owned())
}

/// O sintetizador e o reconhecedor ficam na memória entre as falas.
static TTS: Mutex<Option<OfflineTts>> = Mutex::new(None);
static STT: Mutex<Option<(String, OfflineRecognizer)>> = Mutex::new(None);

fn tts_config(d: &Path) -> OfflineTtsConfig {
    let mut cfg = OfflineTtsConfig::default();
    let s = &mut cfg.model.supertonic;
    s.duration_predictor = text_of(&d.join("duration_predictor.int8.onnx"));
    s.text_encoder = text_of(&d.join("text_encoder.int8.onnx"));
    s.vector_estimator = text_of(&d.join("vector_estimator.int8.onnx"));
    s.vocoder = text_of(&d.join("vocoder.int8.onnx"));
    s.tts_json = text_of(&d.join("tts.json"));
    s.unicode_indexer = text_of(&d.join("unicode_indexer.bin"));
    s.voice_style = text_of(&d.join("voice.bin"));
    cfg.model.num_threads = threads();
    cfg
}

fn speak(text: &str, lang: &str, sid: i32, speed: f32) -> AppResult<(Vec<u8>, f32)> {
    if !ready(&SPEAK) {
        return Err(err("a voz neural ainda não foi baixada"));
    }
    let started = Instant::now();
    let mut slot = TTS.lock().unwrap();
    if slot.is_none() {
        *slot = Some(OfflineTts::create(&tts_config(&dir(&SPEAK)?)).ok_or_else(|| err("não consegui carregar a voz neural"))?);
    }
    let tts = slot.as_ref().unwrap();
    let code = match lang.split('-').next().unwrap_or("") {
        "en" => "en",
        "es" => "es",
        _ => "pt",
    };
    let mut extra = std::collections::HashMap::new();
    extra.insert("lang".to_string(), serde_json::json!(code));
    let gen = GenerationConfig { sid, speed, num_steps: 8, extra: Some(extra), ..Default::default() };
    let audio = tts.generate_with_config(text, &gen, None::<fn(&[f32], f32) -> bool>).ok_or_else(|| err("a voz neural não conseguiu falar este texto"))?;
    Ok((wav(audio.samples(), audio.sample_rate() as u32), started.elapsed().as_secs_f32()))
}
fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let n = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + n as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + n).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&n.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Amostras de um WAV PCM de 16 bits, mono (o formato que o app grava).
fn samples_of(bytes: &[u8]) -> Option<(u32, Vec<f32>)> {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let (mut at, mut rate, mut ok) = (12usize, 0u32, false);
    while at + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = bytes.get(at + 8..(at + 8 + size).min(bytes.len()))?;
        match &bytes[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                ok = u16::from_le_bytes([body[0], body[1]]) == 1 && u16::from_le_bytes([body[2], body[3]]) == 1 && u16::from_le_bytes([body[14], body[15]]) == 16;
                rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            }
            b"data" if ok => return Some((rate, body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    None
}

fn hear(bytes: &[u8], lang: &str) -> AppResult<(String, String, f32)> {
    if !ready(&HEAR) {
        return Err(err("o reconhecimento de fala ainda não foi baixado"));
    }
    let (rate, samples) = samples_of(bytes).ok_or_else(|| err("áudio em formato inesperado"))?;
    let started = Instant::now();
    let mut slot = STT.lock().unwrap();
    if slot.as_ref().map(|(l, _)| l.as_str()) != Some(lang) {
        *slot = None;
        let d = dir(&HEAR)?;
        let mut cfg = OfflineRecognizerConfig::default();
        cfg.model_config.whisper.encoder = text_of(&d.join("small-encoder.int8.onnx"));
        cfg.model_config.whisper.decoder = text_of(&d.join("small-decoder.int8.onnx"));
        cfg.model_config.whisper.language = (!lang.is_empty()).then(|| lang.to_string());
        cfg.model_config.whisper.task = Some("transcribe".into());
        cfg.model_config.tokens = text_of(&d.join("small-tokens.txt"));
        cfg.model_config.num_threads = threads();
        let rec = OfflineRecognizer::create(&cfg).ok_or_else(|| err("não consegui carregar o reconhecimento de fala"))?;
        *slot = Some((lang.to_string(), rec));
    }
    let rec = &slot.as_ref().unwrap().1;
    let st = rec.create_stream();
    st.accept_waveform(rate as i32, &samples);
    rec.decode(&st);
    let r = st.get_result().ok_or_else(|| err("não consegui entender o áudio"))?;
    Ok((r.text.trim().to_string(), r.lang, started.elapsed().as_secs_f32()))
}

#[derive(Serialize)]
pub struct Said {
    wav: String,
    secs: f32,
}

/// Fala neural: `voice` é "neural:<número>"; `lang` decide a pronúncia ("pt-BR", "en-US", "es-ES").
#[tauri::command]
pub async fn voice_say(text: String, lang: String, voice: String, speed: Option<f32>) -> AppResult<Said> {
    let text: String = text.trim().chars().take(2_000).collect();
    let sid = voice.strip_prefix("neural:").and_then(|s| s.parse::<i32>().ok()).filter(|s| (0..VOICE_COUNT).contains(s)).ok_or_else(|| err("voz desconhecida"))?;
    if text.is_empty() {
        return Err(err("nada para ler"));
    }
    let speed = speed.unwrap_or(1.05).clamp(0.6, 1.6);
    let (wav, secs) = tauri::async_runtime::spawn_blocking(move || speak(&text, &lang, sid, speed)).await.map_err(|e| err(e.to_string()))??;
    Ok(Said { wav: base64::engine::general_purpose::STANDARD.encode(wav), secs })
}

#[derive(Serialize)]
pub struct Heard {
    text: String,
    lang: String,
    secs: f32,
}

/// Transcreve um WAV (base64). `lang` é "pt", "en", "es" ou vazio para o modelo descobrir.
#[tauri::command]
pub async fn voice_hear(wav: String, lang: String) -> AppResult<Heard> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(wav).map_err(|_| err("áudio inválido"))?;
    let lang = if matches!(lang.as_str(), "pt" | "en" | "es") { lang } else { String::new() };
    let (text, lang, secs) = tauri::async_runtime::spawn_blocking(move || hear(&bytes, &lang)).await.map_err(|e| err(e.to_string()))??;
    Ok(Heard { text, lang, secs })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_wav() {
        assert!(safe("pasta/sub/pt-BR") && safe("vocoder.int8.onnx"));
        for bad in ["../x", "a/../b", ".git/config", "a//b", "C:\\x", "a b", ""] {
            assert!(!safe(bad), "{bad}");
        }
        let w = wav(&[0.0, 0.5, -0.5, 1.0], 24_000);
        let (rate, s) = samples_of(&w).unwrap();
        assert_eq!((rate, s.len()), (24_000, 4));
        assert!((s[1] - 0.5).abs() < 0.001);
        // assinatura do git de um arquivo com "oi\n"
        let f = std::env::temp_dir().join(format!("prunkie-voz-{}.txt", std::process::id()));
        std::fs::write(&f, "oi\n").unwrap();
        let r = Remote { path: "x".into(), size: 3, sha256: None, git: "e1d5a5a5fb8f8b6c7a7b7d8a0b9b0fdf4b4b8e1c".into() };
        assert!(!verified(&f, &r));
        let mut h = Sha1::new();
        h.update(b"blob 3\0oi\n");
        assert!(verified(&f, &Remote { git: hex(&h.finalize()), ..r }));
        let _ = std::fs::remove_file(f);
    }

    /// Fala com cada voz e confere com o reconhecimento: `VOZ_DIR=...\models\voz VOZ_LANG=pt|en|es cargo test voz_live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn voz_live() {
        let root = PathBuf::from(std::env::var("VOZ_DIR").unwrap());
        let (d, h) = (root.join("fala"), root.join("escuta"));
        let mut rc = OfflineRecognizerConfig::default();
        rc.model_config.whisper.encoder = text_of(&h.join("small-encoder.int8.onnx"));
        rc.model_config.whisper.decoder = text_of(&h.join("small-decoder.int8.onnx"));
        let lang = std::env::var("VOZ_LANG").unwrap_or_else(|_| "pt".into());
        rc.model_config.whisper.language = Some(lang.clone());
        rc.model_config.tokens = text_of(&h.join("small-tokens.txt"));
        rc.model_config.num_threads = 4;
        let rec = OfflineRecognizer::create(&rc).unwrap();
        let cfg = tts_config(&d);
        let tts = OfflineTts::create(&cfg).unwrap();
        println!("vozes={} taxa={}", tts.num_speakers(), tts.sample_rate());
        let text = match lang.as_str() {
            "en" => "What is the capital of Brazil, and which is the largest river in the country? Today the lemon order arrives at ten.",
            "es" => "¿Cuál es la capital de Brasil y cuál es el río más grande del país? Hoy el pedido de limones llega a las diez.",
            _ => "Qual é a capital do Brasil e qual é o maior rio do país? Hoje o pedido de limão chega às dez horas.",
        };
        for sid in 0..tts.num_speakers() {
            let mut extra = std::collections::HashMap::new();
            extra.insert("lang".to_string(), serde_json::json!(lang));
            let t = Instant::now();
            let Some(a) = tts.generate_with_config(text, &GenerationConfig { sid, num_steps: 8, speed: 1.05, extra: Some(extra), ..Default::default() }, None::<fn(&[f32], f32) -> bool>) else { println!("{sid}: não falou"); continue };
            let took = t.elapsed().as_secs_f32();
            let (x, rate) = (a.samples(), a.sample_rate() as usize);
            // tom médio da voz, por autocorrelação em janelas de 40 ms
            let mut f0 = Vec::new();
            for w in x.chunks(rate / 25).filter(|w| w.len() == rate / 25 && w.iter().map(|v| v * v).sum::<f32>() / w.len() as f32 > 0.002) {
                let (mut best, mut lag) = (0.0f32, 0);
                for l in rate / 400..rate / 70 {
                    let c: f32 = w[..w.len() - l].iter().zip(&w[l..]).map(|(a, b)| a * b).sum();
                    if c > best { best = c; lag = l; }
                }
                if lag > 0 { f0.push(rate as f32 / lag as f32); }
            }
            f0.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let st = rec.create_stream();
            st.accept_waveform(rate as i32, x);
            rec.decode(&st);
            println!("{sid}: {:.1}s de áudio em {:.1}s, tom {:.0} Hz => {:?}", x.len() as f32 / rate as f32, took, f0.get(f0.len() / 2).copied().unwrap_or(0.0), st.get_result().map(|r| r.text));
            let _ = std::fs::write(root.join(format!("teste-{lang}-{sid}.wav")), wav(x, rate as u32));
        }
    }
}