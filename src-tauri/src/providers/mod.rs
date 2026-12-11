//! Interface comum de provedores de IA.
//!
//! Todo provedor implementa `Provider`. O resto do app (comandos, UI, e no passo 3
//! a troca de modelo com resumo .md) fala só com essa interface, então adicionar
//! um provedor novo = um arquivo novo + uma linha no `Registry`.

mod anthropic;
mod gemini;
mod native;
mod ollama;
mod openai;

use crate::error::AppResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Anthropic,
    Openai,
    Gemini,
    Native,
    Ollama,
}

impl ProviderId {
    pub const ALL: [ProviderId; 5] = [Self::Anthropic, Self::Openai, Self::Gemini, Self::Native, Self::Ollama];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::Native => "native",
            Self::Ollama => "ollama",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Anthropic => "Claude",
            Self::Openai => "OpenAI",
            Self::Gemini => "Gemini",
            Self::Native => "PrunkiE (local)",
            Self::Ollama => "Ollama (local)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
    /// Imagens anexadas à mensagem (só vão para modelos que enxergam imagens).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Image>,
}

/// Imagem anexada: tipo (image/jpeg, image/png…) e conteúdo em base64.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Image {
    pub mime: String,
    pub data: String,
}

/// Pedido neutro de provedor. `system` carrega instruções e, no passo 3, o
/// resumo .md da conversa ao trocar de modelo.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatRequest {
    pub model: String,
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub system: Option<String>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
    /// Pede a resposta direto, sem o raciocínio longo (motor embutido, modelos que pensam).
    /// Usado nas tarefas em lote, como ler um repositório parte por parte.
    #[serde(default)]
    pub no_think: bool,
}

impl ChatRequest {
    pub fn max_tokens(&self) -> u32 {
        self.max_tokens.unwrap_or(4096)
    }

    /// Deixa a conversa num formato que TODO provedor aceita:
    /// sem mensagens vazias, começando pelo usuário e alternando
    /// usuário/assistente (mensagens seguidas do mesmo papel são unidas).
    /// Claude e Gemini recusam conversas fora desse formato.
    pub fn normalized(mut self) -> Self {
        let mut out: Vec<ChatMessage> = Vec::with_capacity(self.messages.len());
        for m in self.messages.drain(..) {
            if m.content.trim().is_empty() && m.images.is_empty() {
                continue;
            }
            if out.is_empty() && m.role == Role::Assistant {
                continue;
            }
            match out.last_mut() {
                Some(last) if last.role == m.role => {
                    last.content.push_str("\n\n");
                    last.content.push_str(&m.content);
                    last.images.extend(m.images);
                }
                _ => out.push(m),
            }
        }
        self.messages = out;
        self.system = self.system.filter(|s| !s.trim().is_empty());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: Role, c: &str) -> ChatMessage {
        ChatMessage { role, content: c.into(), images: Vec::new() }
    }

    #[test]
    fn normalized_alternates_and_starts_with_user() {
        let req = ChatRequest {
            model: "m".into(),
            messages: vec![
                msg(Role::Assistant, "sobra do modelo anterior"),
                msg(Role::User, "a"),
                msg(Role::User, "b"),
                msg(Role::Assistant, ""),
                msg(Role::Assistant, "c"),
                msg(Role::User, "d"),
            ],
            system: Some("  ".into()),
            max_tokens: None,
            temperature: None,
            no_think: false,
        }
        .normalized();
        let roles: Vec<Role> = req.messages.iter().map(|m| m.role).collect();
        assert_eq!(roles, vec![Role::User, Role::Assistant, Role::User]);
        assert_eq!(req.messages[0].content, "a\n\nb");
        assert!(req.system.is_none());
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderInfo {
    pub id: ProviderId,
    pub name: &'static str,
    pub needs_key: bool,
    pub has_key: bool,
}

/// Recebe cada trecho de texto assim que chega.
pub type TextSink<'a> = &'a (dyn Fn(String) + Send + Sync);

#[async_trait]
pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;

    fn needs_api_key(&self) -> bool {
        true
    }

    /// Modelos disponíveis, consultados na API (sem lista fixa que envelhece).
    async fn list_models(&self, api_key: Option<&str>) -> AppResult<Vec<ModelInfo>>;

    /// Envia a conversa e repassa a resposta em streaming para `sink`.
    async fn stream_chat(
        &self,
        req: &ChatRequest,
        api_key: Option<&str>,
        sink: TextSink<'_>,
    ) -> AppResult<()>;
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

pub struct Registry {
    providers: Vec<Arc<dyn Provider>>,
    /// Cliente HTTP compartilhado (também usado pela gestão de modelos e embeddings).
    pub http: reqwest::Client,
}

impl Registry {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("PrunkiE/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("cliente HTTP");
        let providers: Vec<Arc<dyn Provider>> = vec![
            Arc::new(anthropic::Anthropic::new(http.clone())),
            Arc::new(openai::OpenAi::new(http.clone())),
            Arc::new(gemini::Gemini::new(http.clone())),
            Arc::new(native::Native),
            Arc::new(ollama::Ollama::new(http.clone())),
        ];
        debug_assert_eq!(providers.len(), ProviderId::ALL.len());
        Self { providers, http }
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<dyn Provider>> {
        self.providers.iter()
    }

    pub fn get(&self, id: ProviderId) -> Arc<dyn Provider> {
        self.providers
            .iter()
            .find(|p| p.id() == id)
            .cloned()
            .expect("todo ProviderId está registrado")
    }
}
