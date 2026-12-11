use super::{ChatRequest, ModelInfo, Provider, ProviderId, TextSink};
use crate::{error::AppResult, stream};
use async_trait::async_trait;
use serde_json::{json, Value};

const BASE: &str = "https://api.openai.com/v1";

pub struct OpenAi {
    http: reqwest::Client,
}

impl OpenAi {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }
}

#[async_trait]
impl Provider for OpenAi {
    fn id(&self) -> ProviderId {
        ProviderId::Openai
    }

    async fn list_models(&self, api_key: Option<&str>) -> AppResult<Vec<ModelInfo>> {
        let resp = self
            .http
            .get(format!("{BASE}/models"))
            .bearer_auth(api_key.unwrap_or_default())
            .send()
            .await?;
        let v: Value = stream::check(resp).await?.json().await?;
        let mut models: Vec<ModelInfo> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str())
            // Só modelos de chat; esconde embeddings, áudio, imagem, moderação.
            .filter(|id| {
                (id.starts_with("gpt") || id.starts_with('o') || id.starts_with("chatgpt"))
                    && !["audio", "realtime", "tts", "transcribe", "image", "search", "embedding"]
                        .iter()
                        .any(|bad| id.contains(bad))
            })
            .map(|id| ModelInfo { id: id.into(), name: id.into() })
            .collect();
        models.sort_by(|a, b| b.id.cmp(&a.id));
        Ok(models)
    }

    async fn stream_chat(
        &self,
        req: &ChatRequest,
        api_key: Option<&str>,
        sink: TextSink<'_>,
    ) -> AppResult<()> {
        let mut messages = Vec::with_capacity(req.messages.len() + 1);
        if let Some(s) = &req.system {
            messages.push(json!({ "role": "system", "content": s }));
        }
        messages.extend(req.messages.iter().map(|m| {
            if m.images.is_empty() {
                return json!({ "role": super::role_name(m.role), "content": m.content });
            }
            let mut parts: Vec<Value> = Vec::with_capacity(m.images.len() + 1);
            if !m.content.trim().is_empty() {
                parts.push(json!({ "type": "text", "text": m.content }));
            }
            parts.extend(m.images.iter().map(|i| json!({ "type": "image_url", "image_url": { "url": format!("data:{};base64,{}", i.mime, i.data) } })));
            json!({ "role": super::role_name(m.role), "content": parts })
        }));
        let mut body = json!({
            "model": req.model,
            "messages": messages,
            "max_completion_tokens": req.max_tokens(),
            "stream": true,
        });
        // Modelos de raciocínio (o1/o3/o4, gpt-5…) recusam temperature.
        let reasoning = req.model.starts_with('o') || req.model.starts_with("gpt-5");
        if let (Some(t), false) = (req.temperature, reasoning) {
            body["temperature"] = json!(t);
        }
        let resp = self
            .http
            .post(format!("{BASE}/chat/completions"))
            .bearer_auth(api_key.unwrap_or_default())
            .json(&body)
            .send()
            .await?;
        let resp = stream::check(resp).await?;
        stream::for_each_line(resp, |line| {
            let Some(data) = stream::sse_data(line) else { return Ok(()) };
            if data == "[DONE]" {
                return Ok(());
            }
            let ev: Value = serde_json::from_str(data)?;
            if let Some(t) = ev["choices"][0]["delta"]["content"].as_str() {
                if !t.is_empty() {
                    sink(t.to_string());
                }
            }
            Ok(())
        })
        .await
    }
}
