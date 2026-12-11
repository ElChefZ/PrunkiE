use super::{ChatRequest, ModelInfo, Provider, ProviderId, TextSink};
use crate::{
    error::{AppError, AppResult},
    native::{self, engine},
};
use async_trait::async_trait;

/// Motor embutido do PrunkiE: roda arquivos .gguf dentro do próprio app,
/// sem Ollama nem outro programa instalado.
pub struct Native;

#[async_trait]
impl Provider for Native {
    fn id(&self) -> ProviderId {
        ProviderId::Native
    }

    fn needs_api_key(&self) -> bool {
        false
    }

    async fn list_models(&self, _api_key: Option<&str>) -> AppResult<Vec<ModelInfo>> {
        tauri::async_runtime::spawn_blocking(native::installed)
            .await
            .map_err(|e| AppError::Native(e.to_string()))?
            .map(|models| models.into_iter().map(|m| ModelInfo { name: m.label(), id: m.name }).collect())
    }

    async fn stream_chat(&self, req: &ChatRequest, _api_key: Option<&str>, sink: TextSink<'_>) -> AppResult<()> {
        let path = native::model_path(&req.model)?;
        // Se esta função for interrompida (Esc), o canal fecha e o motor para de gerar.
        let mut events = engine::chat(path, req.clone());
        while let Some(ev) = events.recv().await {
            match ev {
                engine::Event::Text(t) => sink(t),
                engine::Event::End(r) => return r.map_err(AppError::Native),
            }
        }
        Err(AppError::Native("o motor embutido parou de funcionar; reinicie o PrunkiE".into()))
    }
}
