use super::{ChatRequest, ModelInfo, Provider, ProviderId, Role, TextSink};
use crate::{error::AppResult, stream};
use async_trait::async_trait;
use serde_json::{json, Value};

const BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

pub struct Gemini {
    http: reqwest::Client,
}

impl Gemini {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }
}

#[async_trait]
impl Provider for Gemini {
    fn id(&self) -> ProviderId {
        ProviderId::Gemini
    }

    async fn list_models(&self, api_key: Option<&str>) -> AppResult<Vec<ModelInfo>> {
        let resp = self
            .http
            .get(format!("{BASE}/models?pageSize=200"))
            .header("x-goog-api-key", api_key.unwrap_or_default())
            .send()
            .await?;
        let v: Value = stream::check(resp).await?.json().await?;
        Ok(v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                m["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x == "generateContent"))
            })
            .filter_map(|m| {
                let id = m["name"].as_str()?.trim_start_matches("models/").to_string();
                let name = m["displayName"].as_str().unwrap_or(&id).to_string();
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
        let contents: Vec<Value> = req
            .messages
            .iter()
            .map(|m| {
                let role = match m.role {
                    Role::User => "user",
                    Role::Assistant => "model",
                };
                let mut parts: Vec<Value> = m.images.iter()
                    .map(|i| json!({ "inlineData": { "mimeType": i.mime, "data": i.data } }))
                    .collect();
                if !m.content.trim().is_empty() || parts.is_empty() {
                    parts.push(json!({ "text": m.content }));
                }
                json!({ "role": role, "parts": parts })
            })
            .collect();
        let mut config = json!({ "maxOutputTokens": req.max_tokens() });
        if let Some(t) = req.temperature {
            config["temperature"] = json!(t);
        }
        let mut body = json!({ "contents": contents, "generationConfig": config });
        if let Some(s) = &req.system {
            body["systemInstruction"] = json!({ "parts": [{ "text": s }] });
        }
        let resp = self
            .http
            .post(format!("{BASE}/models/{}:streamGenerateContent?alt=sse", req.model))
            .header("x-goog-api-key", api_key.unwrap_or_default())
            .json(&body)
            .send()
            .await?;
        let resp = stream::check(resp).await?;
        stream::for_each_line(resp, |line| {
            let Some(data) = stream::sse_data(line) else { return Ok(()) };
            let ev: Value = serde_json::from_str(data)?;
            for part in ev["candidates"][0]["content"]["parts"].as_array().into_iter().flatten() {
                if let Some(t) = part["text"].as_str() {
                    sink(t.to_string());
                }
            }
            Ok(())
        })
        .await
    }
}
