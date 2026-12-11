use crate::{
    error::{AppError, AppResult},
    keystore,
    providers::{ChatRequest, ModelInfo, ProviderId, ProviderInfo, Registry},
};
use futures_util::future::{AbortHandle, Abortable};
use serde::Serialize;
use std::{collections::HashMap, sync::Mutex};
use tauri::{ipc::Channel, AppHandle, Manager, State};

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum StreamEvent {
    Delta { text: String },
    Done,
    Stopped,
    Error { message: String },
}

/// Respostas em andamento, para poder interromper com Esc.
#[derive(Default)]
pub struct Inflight(Mutex<HashMap<String, AbortHandle>>);

impl Inflight {
    pub fn register(&self, id: &str, h: AbortHandle) {
        self.0.lock().unwrap().insert(id.to_string(), h);
    }
    pub fn remove(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

#[tauri::command]
pub fn list_providers(registry: State<'_, Registry>) -> Vec<ProviderInfo> {
    registry
        .all()
        .map(|p| ProviderInfo {
            id: p.id(),
            name: p.id().display_name(),
            needs_key: p.needs_api_key(),
            has_key: p.needs_api_key() && keystore::has(p.id()),
        })
        .collect()
}

#[tauri::command]
pub fn set_api_key(provider: ProviderId, key: String) -> AppResult<()> {
    keystore::set(provider, &key)
}

#[tauri::command]
pub fn delete_api_key(provider: ProviderId) -> AppResult<()> {
    keystore::delete(provider)
}

fn key_for(registry: &Registry, provider: ProviderId) -> AppResult<Option<String>> {
    let p = registry.get(provider);
    if !p.needs_api_key() {
        return Ok(None);
    }
    keystore::get(provider)?
        .map(Some)
        .ok_or(AppError::MissingKey(provider.display_name()))
}

#[tauri::command]
pub async fn list_models(
    registry: State<'_, Registry>,
    provider: ProviderId,
) -> AppResult<Vec<ModelInfo>> {
    let key = key_for(&registry, provider)?;
    registry.get(provider).list_models(key.as_deref()).await
}

/// Resposta em streaming: cada trecho de texto chega no `on_event` do frontend.
#[tauri::command]
pub async fn send_message(
    registry: State<'_, Registry>,
    inflight: State<'_, Inflight>,
    provider: ProviderId,
    request_id: String,
    request: ChatRequest,
    on_event: Channel<StreamEvent>,
) -> AppResult<()> {
    let key = key_for(&registry, provider)?;
    let p = registry.get(provider);
    let request = request.normalized();
    let sink = |text: String| {
        let _ = on_event.send(StreamEvent::Delta { text });
    };

    let (handle, reg) = AbortHandle::new_pair();
    inflight.0.lock().unwrap().insert(request_id.clone(), handle);
    let outcome = Abortable::new(p.stream_chat(&request, key.as_deref(), &sink), reg).await;
    inflight.0.lock().unwrap().remove(&request_id);

    match outcome {
        Err(_aborted) => {
            let _ = on_event.send(StreamEvent::Stopped);
            Ok(())
        }
        Ok(result) => {
            let _ = on_event.send(match &result {
                Ok(()) => StreamEvent::Done,
                Err(e) => StreamEvent::Error { message: e.to_string() },
            });
            result
        }
    }
}

/// Grava o resumo .md da troca de modelo em
/// %APPDATA%\com.elchef.prunkie\handoffs\<conversa>\<horário>.md e devolve o caminho.
#[tauri::command]
pub fn save_handoff(app: AppHandle, conversation_id: String, markdown: String) -> AppResult<String> {
    let safe: String = conversation_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    let dir = app.path().app_data_dir()?.join("handoffs").join(if safe.is_empty() { "sem-id".into() } else { safe });
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    let path = dir.join(format!("handoff-{stamp}.md"));
    std::fs::write(&path, markdown)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Memória compartilhada: um único memoria.md que TODOS os modelos recebem.
fn memory_path(app: &AppHandle) -> AppResult<std::path::PathBuf> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("memoria.md"))
}

#[tauri::command]
pub fn load_memory(app: AppHandle) -> AppResult<String> {
    match std::fs::read_to_string(memory_path(&app)?) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

#[tauri::command]
pub fn save_memory(app: AppHandle, markdown: String) -> AppResult<String> {
    let path = memory_path(&app)?;
    std::fs::write(&path, markdown)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Um lugar do disco onde o PrunkiE guarda coisas, para mostrar na tela.
#[derive(Serialize)]
pub struct DataPlace {
    key: &'static str,
    path: String,
    exists: bool,
    files: u64,
    bytes: u64,
    /// Os arquivos principais do lugar (modelos .gguf, skills .md): nome e tamanho.
    items: Vec<(String, u64)>,
}

/// Lista os modelos (.gguf) ou as skills (.md e pasta/SKILL.md) de uma pasta, em ordem alfabética.
fn items(key: &str, dir: &std::path::Path) -> Vec<(String, u64)> {
    if key == "projects" {
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut out: Vec<(String, u64)> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| (e.file_name().to_string_lossy().into_owned(), measure(&e.path(), 6).1)).collect();
        out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        return out;
    }
    let ext = match key {
        "models" => "gguf",
        "skills" => "md",
        _ => return Vec::new(),
    };
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, u64)> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                let inner = path.join("SKILL.md");
                return (key == "skills" && inner.is_file()).then(|| (format!("{name}\\SKILL.md"), inner.metadata().map(|m| m.len()).unwrap_or(0)));
            }
            path.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)).then(|| (name, e.metadata().map(|m| m.len()).unwrap_or(0)))
        })
        .collect();
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out.truncate(200);
    out
}

/// Os lugares conhecidos: (chave, caminho, é arquivo único).
fn places(app: &AppHandle) -> AppResult<Vec<(&'static str, std::path::PathBuf, bool)>> {
    let root = app.path().app_data_dir()?;
    Ok(vec![
        ("root", root.clone(), false),
        ("memory", root.join("memoria.md"), true),
        ("handoffs", root.join("handoffs"), false),
        ("conversations", root.join("conversations"), false),
        ("projects", root.join("projetos"), false),
        ("skills", root.join("skills"), false),
        ("presets", root.join("presets.json"), true),
        ("models", root.join("models"), false),
        ("ollama", crate::security::ollama_models_dir(), false),
    ])
}

/// Conta arquivos e bytes de uma pasta (até 4 níveis, o bastante para as nossas).
fn measure(dir: &std::path::Path, depth: u8) -> (u64, u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return (0, 0) };
    rd.flatten().fold((0, 0), |(n, b), e| match e.metadata() {
        Ok(m) if m.is_dir() && depth > 0 => {
            let (n2, b2) = measure(&e.path(), depth - 1);
            (n + n2, b + b2)
        }
        Ok(m) if m.is_file() => (n + 1, b + m.len()),
        _ => (n, b),
    })
}

/// Onde ficam a memória, as conversas, os presets e os modelos baixados.
#[tauri::command]
pub async fn data_places(app: AppHandle) -> AppResult<Vec<DataPlace>> {
    let list = places(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        list.into_iter()
            .map(|(key, path, single)| {
                let exists = path.exists();
                let (files, bytes) = match (exists, single) {
                    (false, _) => (0, 0),
                    (true, true) => (1, path.metadata().map(|m| m.len()).unwrap_or(0)),
                    // A pasta raiz mostra só o total; as outras contam o que têm dentro.
                    (true, false) => measure(&path, 4),
                };
                let items = items(key, &path);
                DataPlace { key, path: path.to_string_lossy().into_owned(), exists, files, bytes, items }
            })
            .collect()
    })
    .await
    .map_err(|e| AppError::Other(e.to_string()))
}

/// Abre no Explorador de Arquivos um dos lugares conhecidos (nunca um caminho vindo da tela).
#[tauri::command]
pub fn open_place(app: AppHandle, key: String) -> AppResult<()> {
    let (_, path, single) = places(&app)?.into_iter().find(|(k, ..)| *k == key).ok_or_else(|| AppError::Other("lugar desconhecido".into()))?;
    let mut cmd = std::process::Command::new("explorer.exe");
    if single && path.is_file() {
        cmd.arg(format!("/select,{}", path.display()));
    } else {
        let dir = if single { path.parent().map(|p| p.to_path_buf()).unwrap_or(path) } else { path };
        if !dir.exists() {
            if key == "ollama" {
                return Err(AppError::Other("o Ollama não tem modelos neste PC".into()));
            }
            std::fs::create_dir_all(&dir)?;
        }
        cmd.arg(dir);
    }
    cmd.spawn()?;
    Ok(())
}

/// Cópia dos presets em arquivo (presets.json), para ficarem visíveis e fáceis de guardar.
#[tauri::command]
pub fn save_presets_file(app: AppHandle, data: String) -> AppResult<()> {
    if data.len() > 2 << 20 || serde_json::from_str::<serde_json::Value>(&data).is_err() {
        return Err(AppError::Other("presets inválidos".into()));
    }
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("presets.json"), data)?;
    Ok(())
}

#[tauri::command]
pub fn cancel_message(inflight: State<'_, Inflight>, request_id: String) {
    if let Some(h) = inflight.0.lock().unwrap().remove(&request_id) {
        h.abort();
    }
}
