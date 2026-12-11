//! Geração de imagens com modelo de difusão local.
//!
//! O cálculo roda num programa à parte (prunkie-imagem.exe, também em Rust), que fica ao lado
//! do app: o motor de imagem e o motor de texto não podem morar no mesmo executável.
//! Os modelos vêm do Hugging Face pela mesma porta dos modelos de texto: versão fixada,
//! SHA-256 conferido e cabeçalho GGUF validado antes de entrar na pasta.

use super::{engine, err, fetch, models_dir, repo_all, stream, PullEvent, HUB};
use crate::{commands::Inflight, error::AppResult, providers::Registry};
use base64::Engine;
use futures_util::future::{AbortHandle, Abortable};
use serde::Serialize;
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{ipc::Channel, State};

struct Spec {
    id: &'static str,
    title: &'static str,
    repo: &'static str,
    file: &'static str,
    size: u64,
    note: &'static str,
    side: i32,
    steps: i32,
    cfg: f32,
}

const CATALOG: &[Spec] = &[Spec {
    id: "sd15",
    title: "Stable Diffusion 1.5",
    repo: "second-state/stable-diffusion-v1-5-GGUF",
    file: "stable-diffusion-v1-5-pruned-emaonly-Q8_0.gguf",
    size: 1_763_000_000,
    note: "leve e rápido, imagens de 512 pixels",
    side: 512,
    steps: 20,
    cfg: 7.0,
}];

#[derive(Serialize)]
pub struct ImageModel {
    id: String,
    title: String,
    repo: String,
    size: u64,
    note: String,
    installed: bool,
}

fn dir() -> AppResult<PathBuf> {
    let d = models_dir()?.join("imagem");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn out_dir() -> AppResult<PathBuf> {
    let d = models_dir()?.parent().map(|p| p.join("imagens")).ok_or_else(|| err("pasta de dados inválida"))?;
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn spec(id: &str) -> AppResult<&'static Spec> {
    CATALOG.iter().find(|s| s.id == id).ok_or_else(|| err("modelo de imagem desconhecido"))
}

/// O programa gerador, que fica ao lado do app.
fn helper() -> AppResult<PathBuf> {
    let exe = std::env::current_exe()?;
    let p = exe.parent().map(|d| d.join("prunkie-imagem.exe")).filter(|p| p.is_file());
    p.ok_or_else(|| err("o gerador de imagens (prunkie-imagem.exe) não está na pasta do app"))
}

/// Modelos de imagem que o app sabe usar, e quais já estão no PC.
#[tauri::command]
pub fn image_models() -> AppResult<Vec<ImageModel>> {
    let d = dir()?;
    Ok(CATALOG.iter().map(|s| ImageModel { id: s.id.into(), title: s.title.into(), repo: s.repo.into(), size: s.size, note: s.note.into(), installed: d.join(s.file).is_file() }).collect())
}

async fn download(http: reqwest::Client, s: &'static Spec, on_event: &Channel<PullEvent>) -> AppResult<()> {
    let _ = on_event.send(PullEvent::Progress { status: "consultando o Hugging Face".into(), total: 0, completed: 0 });
    let info: Value = stream::check(http.get(format!("{HUB}/api/models/{}", s.repo)).send().await?).await?.json().await?;
    let rev = info["sha"].as_str().filter(|x| x.len() == 40 && x.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(|| err("o Hugging Face não informou a versão do repositório"))?.to_string();
    let (files, _) = repo_all(&http, s.repo, &rev).await?;
    let file = files.into_iter().find(|f| f.path == s.file).ok_or_else(|| err("arquivo não encontrado no repositório"))?;
    let d = dir()?;
    let part = d.join(format!("{}.part", s.file));
    fetch(&http, s.repo, &rev, &file, &part, "", on_event).await?;
    std::fs::rename(&part, d.join(s.file))?;
    std::fs::write(d.join(format!("{}.origem.json", s.file)), serde_json::to_string_pretty(&serde_json::json!({ "repo": s.repo, "revision": rev, "path": file.path, "sha256": file.sha256, "size": file.size }))?)?;
    Ok(())
}

/// Baixa um modelo de imagem do catálogo. Cancelável com cancel_message(request_id).
#[tauri::command]
pub async fn image_download(registry: State<'_, Registry>, inflight: State<'_, Inflight>, request_id: String, id: String, on_event: Channel<PullEvent>) -> AppResult<()> {
    let s = spec(&id)?;
    let (handle, reg) = AbortHandle::new_pair();
    inflight.register(&request_id, handle);
    let outcome = Abortable::new(download(registry.http.clone(), s, &on_event), reg).await;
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

#[tauri::command]
pub fn image_delete(id: String) -> AppResult<()> {
    let s = spec(&id)?;
    let d = dir()?;
    let _ = std::fs::remove_file(d.join(format!("{}.origem.json", s.file)));
    Ok(std::fs::remove_file(d.join(s.file))?)
}

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ImageEvent {
    Loading,
    Step { step: u32, steps: u32 },
}

#[derive(Serialize)]
pub struct Generated {
    /// Nome do arquivo PNG na pasta de imagens do app.
    file: String,
    path: String,
    png: String,
    seed: i64,
    secs: f32,
    width: i32,
    height: i32,
}

static RUNNING: Mutex<Option<Child>> = Mutex::new(None);

fn number_after(line: &str, key: &str) -> Option<u32> {
    let rest = &line[line.find(key)? + key.len()..];
    rest.trim_start().chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}

fn generate(s: &'static Spec, prompt: String, negative: String, seed: i64, on_event: Channel<ImageEvent>) -> AppResult<Generated> {
    use std::os::windows::process::CommandExt;
    let model = dir()?.join(s.file);
    if !model.is_file() {
        return Err(err("o modelo de imagem ainda não foi baixado"));
    }
    let helper = helper()?;
    // A placa de vídeo não comporta os dois ao mesmo tempo: o modelo de texto sai da memória.
    engine::unload();
    let seed = if seed >= 0 { seed } else { (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) % 2_000_000_000) as i64 };
    let file = format!("imagem-{}-{seed}.png", super::now());
    let output = out_dir()?.join(&file);
    let job = serde_json::json!({ "model": model, "output": output, "prompt": prompt, "negative": negative, "width": s.side, "height": s.side, "steps": s.steps, "cfg": s.cfg, "seed": seed });
    let started = Instant::now();
    let _ = on_event.send(ImageEvent::Loading);
    let mut child = Command::new(helper).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn()?;
    child.stdin.take().ok_or_else(|| err("não consegui falar com o gerador"))?.write_all(job.to_string().as_bytes())?;
    let stdout = child.stdout.take().ok_or_else(|| err("não consegui ouvir o gerador"))?;
    *RUNNING.lock().unwrap() = Some(child);
    let mut verdict = String::new();
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if line.starts_with("P ") {
            // O gerador também avisa o andamento de carregar o modelo; só os passos do desenho interessam.
            if let Some((step, steps)) = number_after(&line, "step:").zip(number_after(&line, "steps:")).filter(|(_, n)| *n == s.steps as u32) {
                let _ = on_event.send(ImageEvent::Step { step, steps });
            }
        } else if line == "OK" || line.starts_with("ERR ") {
            verdict = line;
        }
    }
    let cancelled = match RUNNING.lock().unwrap().take() {
        Some(mut c) => {
            let _ = c.wait();
            false
        }
        None => true,
    };
    if cancelled {
        let _ = std::fs::remove_file(&output);
        return Err(err("geração interrompida"));
    }
    if verdict != "OK" || !output.is_file() {
        let why = verdict.strip_prefix("ERR ").unwrap_or("o gerador parou sem terminar (pode ter faltado memória na placa de vídeo)");
        return Err(err(format!("não consegui gerar a imagem: {why}")));
    }
    let png = base64::engine::general_purpose::STANDARD.encode(std::fs::read(&output)?);
    Ok(Generated { file, path: output.to_string_lossy().into_owned(), png, seed, secs: started.elapsed().as_secs_f32(), width: s.side, height: s.side })
}

/// Gera uma imagem a partir do texto. O andamento chega em `on_event`; `image_cancel` interrompe.
#[tauri::command]
pub async fn image_generate(id: String, prompt: String, negative: Option<String>, seed: Option<i64>, on_event: Channel<ImageEvent>) -> AppResult<Generated> {
    let s = spec(&id)?;
    let prompt: String = prompt.trim().chars().take(1_500).collect();
    if prompt.is_empty() {
        return Err(err("descreva a imagem"));
    }
    if RUNNING.lock().unwrap().is_some() {
        return Err(err("já existe uma imagem sendo gerada"));
    }
    let negative = negative.unwrap_or_default().chars().take(800).collect();
    tauri::async_runtime::spawn_blocking(move || generate(s, prompt, negative, seed.unwrap_or(-1), on_event)).await.map_err(|e| err(e.to_string()))?
}

#[tauri::command]
pub fn image_cancel() {
    if let Some(mut c) = RUNNING.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// Lê de volta uma imagem já gerada (para reabrir a conversa).
#[tauri::command]
pub fn image_read(file: String) -> AppResult<String> {
    let ok = file.ends_with(".png") && file.len() < 80 && file.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) && !file.contains("..");
    if !ok {
        return Err(err("nome de imagem inválido"));
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(std::fs::read(out_dir()?.join(file))?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_progress() {
        assert_eq!(super::number_after("P Progress { step: 3, steps: 20, time: 1.5 }", "step:"), Some(3));
        assert_eq!(super::number_after("P Progress { step: 3, steps: 20, time: 1.5 }", "steps:"), Some(20));
        assert!(super::image_read("..\\x.png".into()).is_err() && super::image_read("a/b.png".into()).is_err());
    }
}