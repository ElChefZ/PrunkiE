use super::{ChatRequest, ModelInfo, Provider, ProviderId, TextSink};
use crate::{error::AppResult, stream};
use async_trait::async_trait;
use serde_json::{json, Value};

/// Ollama roda na própria máquina; não precisa de chave.
const BASE: &str = "http://127.0.0.1:11434";

pub struct Ollama {
    http: reqwest::Client,
}

impl Ollama {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }
}

#[async_trait]
impl Provider for Ollama {
    fn id(&self) -> ProviderId {
        ProviderId::Ollama
    }

    fn needs_api_key(&self) -> bool {
        false
    }

    async fn list_models(&self, _api_key: Option<&str>) -> AppResult<Vec<ModelInfo>> {
        let resp = self.http.get(format!("{BASE}/api/tags")).send().await?;
        let v: Value = stream::check(resp).await?.json().await?;
        Ok(v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str())
            .map(|n| ModelInfo { id: n.into(), name: n.into() })
            .collect())
    }

    async fn stream_chat(
        &self,
        req: &ChatRequest,
        _api_key: Option<&str>,
        sink: TextSink<'_>,
    ) -> AppResult<()> {
        let mut messages = Vec::with_capacity(req.messages.len() + 1);
        if let Some(s) = &req.system {
            messages.push(json!({ "role": "system", "content": s }));
        }
        messages.extend(req.messages.iter().map(|m| {
            let mut v = json!({ "role": super::role_name(m.role), "content": m.content });
            if !m.images.is_empty() {
                v["images"] = json!(m.images.iter().map(|i| i.data.as_str()).collect::<Vec<_>>());
            }
            v
        }));
        // O contexto padrão do Ollama é curto e corta o resumo do handoff em silêncio.
        let mut options = json!({ "num_predict": req.max_tokens(), "num_ctx": 16384 });
        if let Some(t) = req.temperature {
            options["temperature"] = json!(t);
        }
        let body = json!({ "model": req.model, "messages": messages, "stream": true, "options": options });
        let resp = self.http.post(format!("{BASE}/api/chat")).json(&body).send().await?;
        let resp = stream::check(resp).await?;
        // NDJSON: um objeto JSON por linha.
        stream::for_each_line(resp, |line| {
            let ev: Value = serde_json::from_str(line)?;
            if let Some(t) = ev["message"]["content"].as_str() {
                if !t.is_empty() {
                    sink(t.to_string());
                }
            }
            Ok(())
        })
        .await
    }
}
