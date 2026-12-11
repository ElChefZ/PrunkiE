use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("nenhuma chave de API salva para {0}")]
    MissingKey(&'static str),
    #[error("erro da API ({status}): {body}")]
    Api { status: u16, body: String },
    #[error("falha de rede: {0}")]
    Http(#[from] reqwest::Error),
    #[error("resposta inválida: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cofre de credenciais: {0}")]
    Keyring(#[from] keyring::Error),
    #[error("arquivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
    #[error("{0}")]
    Tauri(#[from] tauri::Error),
    /// Motor embutido (modelos locais sem Ollama).
    #[error("{0}")]
    Native(String),
}

// Tauri envia o erro ao frontend como string legível.
impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
