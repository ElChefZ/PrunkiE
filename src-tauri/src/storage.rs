//! Histórico de conversas em %APPDATA%\com.elchef.prunkie\conversations\<id>.json.
//! O conteúdo é opaco para o Rust (a UI define o formato); aqui só guardamos,
//! listamos (lendo o cabeçalho) e apagamos.

use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize)]
pub struct ConversationMeta {
    pub id: String,
    pub title: String,
    pub updated_at: u64,
    #[serde(default)]
    pub last_model: String,
    #[serde(default)]
    pub messages: u32,
    /// Projeto a que a conversa pertence, se pertencer a algum.
    #[serde(default)]
    pub project: Option<String>,
}

fn safe_id(id: &str) -> String {
    id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect()
}

fn dir(app: &AppHandle) -> AppResult<PathBuf> {
    let d = app.path().app_data_dir()?.join("conversations");
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

#[tauri::command]
pub fn save_conversation(app: AppHandle, id: String, data: String) -> AppResult<()> {
    let id = safe_id(&id);
    if id.is_empty() {
        return Ok(());
    }
    // Grava em arquivo temporário e renomeia: nunca deixa um JSON pela metade.
    let d = dir(&app)?;
    let tmp = d.join(format!("{id}.json.tmp"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, d.join(format!("{id}.json")))?;
    Ok(())
}

#[tauri::command]
pub fn load_conversation(app: AppHandle, id: String) -> AppResult<String> {
    Ok(std::fs::read_to_string(dir(&app)?.join(format!("{}.json", safe_id(&id))))?)
}

#[tauri::command]
pub fn delete_conversation(app: AppHandle, id: String) -> AppResult<()> {
    let p = dir(&app)?.join(format!("{}.json", safe_id(&id)));
    match std::fs::remove_file(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Lista as conversas, mais recentes primeiro. Arquivos ilegíveis são ignorados.
#[tauri::command]
pub fn list_conversations(app: AppHandle) -> AppResult<Vec<ConversationMeta>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir(&app)?)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        if let Ok(meta) = serde_json::from_str::<ConversationMeta>(&text) {
            out.push(meta);
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

/// Índice da busca semântica (embeddings.json). Conteúdo opaco, definido pela UI.
#[tauri::command]
pub fn load_index(app: AppHandle) -> AppResult<String> {
    let p = app.path().app_data_dir()?.join("embeddings.json");
    match std::fs::read_to_string(p) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

#[tauri::command]
pub fn save_index(app: AppHandle, data: String) -> AppResult<()> {
    let d = app.path().app_data_dir()?;
    std::fs::create_dir_all(&d)?;
    let tmp = d.join("embeddings.json.tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, d.join("embeddings.json"))?;
    Ok(())
}

/// Salva a conversa em Markdown na pasta Downloads e devolve o caminho.
#[tauri::command]
pub fn export_markdown(app: AppHandle, file_name: String, markdown: String) -> AppResult<String> {
    let base = app.path().download_dir().or_else(|_| app.path().document_dir())?;
    let clean: String = file_name
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' })
        .take(80)
        .collect();
    let stem = if clean.trim().is_empty() { "conversa".to_string() } else { clean.trim().to_string() };
    let mut path = base.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = base.join(format!("{stem} ({n}).md"));
        n += 1;
    }
    std::fs::write(&path, markdown)?;
    Ok(path.to_string_lossy().into_owned())
}
