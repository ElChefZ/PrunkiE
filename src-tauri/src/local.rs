//! Funções inspiradas no Ollama:
//! - gerenciar modelos locais (listar, baixar com progresso, apagar) via API do Ollama;
//! - embeddings (Ollama, OpenAI ou Gemini) para a busca semântica na memória e no histórico.

use crate::{
    commands::Inflight,
    error::{AppError, AppResult},
    keystore,
    providers::{ProviderId, Registry},
    stream,
};
use futures_util::future::{AbortHandle, Abortable};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{ipc::Channel, State};

const OLLAMA: &str = "http://127.0.0.1:11434";

#[derive(Serialize)]
pub struct OllamaStatus {
    running: bool,
    version: String,
}

#[derive(Serialize)]
pub struct LocalModel {
    name: String,
    size: u64,
    parameter_size: String,
    quantization: String,
    family: String,
    modified_at: String,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PullEvent {
    Progress { status: String, total: u64, completed: u64 },
    Done,
    Stopped,
    Error { message: String },
}

#[tauri::command]
pub async fn ollama_status(registry: State<'_, Registry>) -> AppResult<OllamaStatus> {
    let resp = registry.http.get(format!("{OLLAMA}/api/version")).send().await;
    Ok(match resp {
        Ok(r) if r.status().is_success() => {
            let v: Value = r.json().await.unwrap_or_default();
            OllamaStatus { running: true, version: v["version"].as_str().unwrap_or("").into() }
        }
        _ => OllamaStatus { running: false, version: String::new() },
    })
}

#[tauri::command]
pub async fn ollama_list(registry: State<'_, Registry>) -> AppResult<Vec<LocalModel>> {
    let resp = registry.http.get(format!("{OLLAMA}/api/tags")).send().await?;
    let v: Value = stream::check(resp).await?.json().await?;
    let s = |x: &Value| x.as_str().unwrap_or("").to_string();
    Ok(v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| LocalModel {
            name: s(&m["name"]),
            size: m["size"].as_u64().unwrap_or(0),
            parameter_size: s(&m["details"]["parameter_size"]),
            quantization: s(&m["details"]["quantization_level"]),
            family: s(&m["details"]["family"]),
            modified_at: s(&m["modified_at"]),
        })
        .collect())
}

/// Baixa um modelo; o progresso chega em `on_event`. Cancelável com cancel_message(request_id).
#[tauri::command]
pub async fn ollama_pull(
    registry: State<'_, Registry>,
    inflight: State<'_, Inflight>,
    request_id: String,
    model: String,
    on_event: Channel<PullEvent>,
) -> AppResult<()> {
    let http = registry.http.clone();
    let work = async {
        let resp = http
            .post(format!("{OLLAMA}/api/pull"))
            .json(&json!({ "model": model.trim(), "stream": true }))
            .send()
            .await?;
        let resp = stream::check(resp).await?;
        stream::for_each_line(resp, |line| {
            let ev: Value = serde_json::from_str(line)?;
            if let Some(err) = ev["error"].as_str() {
                return Err(AppError::Api { status: 0, body: err.into() });
            }
            let _ = on_event.send(PullEvent::Progress {
                status: ev["status"].as_str().unwrap_or("").into(),
                total: ev["total"].as_u64().unwrap_or(0),
                completed: ev["completed"].as_u64().unwrap_or(0),
            });
            Ok(())
        })
        .await
    };
    let (handle, reg) = AbortHandle::new_pair();
    inflight.register(&request_id, handle);
    let outcome = Abortable::new(work, reg).await;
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
pub async fn ollama_delete(registry: State<'_, Registry>, model: String) -> AppResult<()> {
    let resp = registry
        .http
        .delete(format!("{OLLAMA}/api/delete"))
        .json(&json!({ "model": model }))
        .send()
        .await?;
    stream::check(resp).await?;
    Ok(())
}

/// O modelo do Ollama enxerga imagens? (o próprio Ollama informa em "capabilities")
#[tauri::command]
pub async fn ollama_vision(registry: State<'_, Registry>, model: String) -> AppResult<bool> {
    let resp = registry.http.post(format!("{OLLAMA}/api/show")).json(&json!({ "model": model })).send().await?;
    let v: Value = stream::check(resp).await?.json().await?;
    Ok(v["capabilities"].as_array().is_some_and(|a| a.iter().any(|c| c == "vision")))
}

/// Vetores (embeddings) para uma lista de textos, no provedor escolhido.
#[tauri::command]
pub async fn embed(
    registry: State<'_, Registry>,
    provider: ProviderId,
    model: String,
    texts: Vec<String>,
) -> AppResult<Vec<Vec<f32>>> {
    if texts.is_empty() {
        return Ok(vec![]);
    }
    let http = &registry.http;
    let key = || keystore::get(provider)?.ok_or(AppError::MissingKey(provider.display_name()));
    let floats = |v: &Value| -> Vec<f32> {
        v.as_array().into_iter().flatten().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()
    };
    match provider {
        ProviderId::Ollama => {
            let resp = http.post(format!("{OLLAMA}/api/embed")).json(&json!({ "model": model, "input": texts })).send().await?;
            let v: Value = stream::check(resp).await?.json().await?;
            Ok(v["embeddings"].as_array().into_iter().flatten().map(floats).collect())
        }
        ProviderId::Openai => {
            let resp = http
                .post("https://api.openai.com/v1/embeddings")
                .bearer_auth(key()?)
                .json(&json!({ "model": model, "input": texts }))
                .send()
                .await?;
            let v: Value = stream::check(resp).await?.json().await?;
            let mut items: Vec<(u64, Vec<f32>)> = v["data"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|d| (d["index"].as_u64().unwrap_or(0), floats(&d["embedding"])))
                .collect();
            items.sort_by_key(|(i, _)| *i);
            Ok(items.into_iter().map(|(_, e)| e).collect())
        }
        ProviderId::Gemini => {
            let requests: Vec<Value> = texts
                .iter()
                .map(|t| json!({ "model": format!("models/{model}"), "content": { "parts": [{ "text": t }] } }))
                .collect();
            let resp = http
                .post(format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:batchEmbedContents"))
                .header("x-goog-api-key", key()?)
                .json(&json!({ "requests": requests }))
                .send()
                .await?;
            let v: Value = stream::check(resp).await?.json().await?;
            Ok(v["embeddings"].as_array().into_iter().flatten().map(|e| floats(&e["values"])).collect())
        }
        ProviderId::Native => Err(AppError::Native("o motor embutido ainda não gera embeddings; use Ollama, OpenAI ou Gemini".into())),
        ProviderId::Anthropic => Err(AppError::Api {
            status: 0,
            body: "a Anthropic não oferece embeddings; use Ollama, OpenAI ou Gemini".into(),
        }),
    }
}
