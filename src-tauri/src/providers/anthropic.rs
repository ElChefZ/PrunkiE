use super::{ChatRequest, ModelInfo, Provider, ProviderId, TextSink};
use crate::{error::AppResult, stream};
use async_trait::async_trait;
use serde_json::{json, Value};

const BASE: &str = "https://api.anthropic.com/v1";
const VERSION: &str = "2023-06-01";

pub struct Anthropic {
    http: reqwest::Client,
}

impl Anthropic {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }
}

#[async_trait]
impl Provider for Anthropic {
    fn id(&self) -> ProviderId {
        ProviderId::Anthropic
    }

    async fn list_models(&self, api_key: Option<&str>) -> AppResult<Vec<ModelInfo>> {
        let resp = self
            .http
            .get(format!("{BASE}/models?limit=100"))
            .header("x-api-key", api_key.unwrap_or_default())
            .header("anthropic-version", VERSION)
            .send()
            .await?;
        let v: Value = stream::check(resp).await?.json().await?;
        Ok(v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = m["id"].as_str()?.to_string();
                let name = m["display_name"].as_str().unwrap_or(&id).to_string();
                Some(ModelInfo { id, name })
            })
            .collect())
    }

    async fn stream_chat(
        &self,
        req: &ChatRequest,
        api_key: Option<&str>,
        sink: TextSink<'_>,
    ) -> AppResult<()> {
        let mut body = json!({
            "model": req.model,
            "max_tokens": req.max_tokens(),
            "messages": req.messages.iter().map(|m| {
                if m.images.is_empty() {
                    return json!({ "role": super::role_name(m.role), "content": m.content });
                }
                let mut parts: Vec<Value> = m.images.iter()
                    .map(|i| json!({ "type": "image", "source": { "type": "base64", "media_type": i.mime, "data": i.data } }))
                    .collect();
                if !m.content.trim().is_empty() {
                    parts.push(json!({ "type": "text", "text": m.content }));
                }
                json!({ "role": super::role_name(m.role), "content": parts })
            }).collect::<Vec<_>>(),
            "stream": true,
        });
        if let Some(s) = &req.system {
            body["system"] = json!(s);
        }
        if let Some(t) = req.temperature {
            body["temperature"] = json!(t);
        }
        let resp = self
            .http
            .post(format!("{BASE}/messages"))
            .header("x-api-key", api_key.unwrap_or_default())
            .header("anthropic-version", VERSION)
            .json(&body)
            .send()
            .await?;
        let resp = stream::check(resp).await?;
        stream::for_each_line(resp, |line| {
            let Some(data) = stream::sse_data(line) else { return Ok(()) };
            let ev: Value = serde_json::from_str(data)?;
            match ev["type"].as_str() {
                Some("content_block_delta") => {
                    if let Some(t) = ev["delta"]["text"].as_str() {
                        sink(t.to_string());
                    }
                }
                Some("error") => {
                    return Err(crate::error::AppError::Api {
                        status: 0,
                        body: ev["error"]["message"].as_str().unwrap_or("erro").into(),
                    })
                }
                _ => {}
            }
            Ok(())
        })
        .await
    }
}
