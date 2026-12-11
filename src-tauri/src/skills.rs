//! Skills: instruções prontas guardadas em arquivos .md na pasta `skills`, que o usuário
//! chama pelo nome na conversa (`/nome`). Cada skill é um `nome.md` ou uma pasta
//! `nome/SKILL.md` (o formato das skills do Claude), com um cabeçalho opcional:
//!
//! ```text
//! ---
//! name: revisor-de-texto
//! description: Revisa um texto apontando erros
//! ---
//! instruções…
//! ```

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Skill maior que isto não é lida (as instruções vão inteiras para o modelo).
const MAX_BYTES: u64 = 64 << 10;

#[derive(Serialize)]
pub struct Skill {
    name: String,
    description: String,
    body: String,
    file: String,
}

pub fn dir(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(app.path().app_data_dir()?.join("skills"))
}

fn err(msg: &str) -> AppError {
    AppError::Other(msg.into())
}

/// Nome de skill: letras minúsculas, números e hífen, sem começar por hífen.
fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// "Revisor de Texto" → "revisor-de-texto".
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        let c = match c.to_ascii_lowercase() {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
            'é' | 'ê' | 'è' | 'É' | 'Ê' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => 'o',
            'ú' | 'ü' | 'Ú' => 'u',
            'ç' | 'Ç' => 'c',
            c => c,
        };
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').chars().take(48).collect::<String>().trim_end_matches('-').to_string()
}

/// Separa o cabeçalho (description) do corpo.
fn parse(text: &str) -> (String, String) {
    let text = text.trim_start_matches('\u{feff}');
    let Some(rest) = text.strip_prefix("---") else { return (String::new(), text.trim().to_string()) };
    let Some(end) = rest.find("\n---") else { return (String::new(), text.trim().to_string()) };
    let head = &rest[..end];
    let body = rest[end + 4..].trim_start_matches('-').trim().to_string();
    let description = head
        .lines()
        .find_map(|l| l.trim().strip_prefix("description:"))
        .map(|d| d.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
        .unwrap_or_default();
    (description, body)
}

fn read(name: String, file: &Path) -> Option<Skill> {
    if !valid(&name) || file.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    let (description, body) = parse(&std::fs::read_to_string(file).ok()?);
    (!body.is_empty()).then(|| Skill { name, description, body, file: file.to_string_lossy().into_owned() })
}

/// Onde está o arquivo de uma skill que já existe.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    [dir.join(format!("{name}.md")), dir.join(name).join("SKILL.md")].into_iter().find(|p| p.is_file())
}

const EXAMPLE: &str = "---\nname: revisor-de-texto\ndescription: Revisa um texto apontando erros e sugerindo uma versão melhor\n---\nVocê é um revisor de texto cuidadoso.\n\n1. Aponte erros de ortografia, gramática e pontuação, um por linha.\n2. Aponte trechos confusos ou repetitivos.\n3. No fim, entregue o texto corrigido, mantendo o tom e o sentido do autor.\n\nSe o usuário não mandar um texto, peça o texto.\n";

/// As skills que já vêm com o app: (nome, conteúdo).
const BUILTIN: &[(&str, &str)] = &[("revisor-de-texto", EXAMPLE), ("entender-app", include_str!("../skills/entender-app.md"))];
/// Arquivo que lembra quais skills embutidas já foram colocadas na pasta, para não voltarem depois de apagadas.
const SEEDED: &str = ".embutidas";

/// Coloca na pasta as skills embutidas que ainda não foram entregues a este usuário.
fn seed(dir: &Path) {
    let first = !dir.exists();
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let mark = dir.join(SEEDED);
    let mut done: Vec<String> = std::fs::read_to_string(&mark).unwrap_or_default().lines().map(str::to_string).collect();
    // Pasta que já existia sem a marca: veio de uma versão que só trazia o exemplo.
    if !first && done.is_empty() {
        done.push("revisor-de-texto".into());
    }
    let before = done.len();
    for (name, body) in BUILTIN {
        if !done.iter().any(|d| d == name) {
            if find(dir, name).is_none() {
                let _ = std::fs::write(dir.join(format!("{name}.md")), body);
            }
            done.push(name.to_string());
        }
    }
    if done.len() != before || !mark.exists() {
        let _ = std::fs::write(mark, done.join("\n"));
    }
}

/// Todas as skills da pasta, em ordem alfabética. As embutidas são entregues uma vez.
#[tauri::command]
pub fn skills_list(app: AppHandle) -> AppResult<Vec<Skill>> {
    let dir = dir(&app)?;
    seed(&dir);
    let mut out: Vec<Skill> = std::fs::read_dir(&dir)?
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let stem = path.file_stem()?.to_str()?.to_string();
            if path.is_dir() {
                read(slug(&stem), &path.join("SKILL.md"))
            } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                read(slug(&stem), &path)
            } else {
                None
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out.dedup_by(|a, b| a.name == b.name);
    Ok(out)
}

/// Cria ou atualiza uma skill. Devolve o nome final (o texto digitado vira um nome simples).
#[tauri::command]
pub fn skill_save(app: AppHandle, name: String, description: String, body: String) -> AppResult<String> {
    let name = slug(&name);
    if !valid(&name) {
        return Err(err("dê um nome à skill (letras, números e hífen)"));
    }
    let body = body.trim();
    if body.is_empty() {
        return Err(err("escreva as instruções da skill"));
    }
    if body.len() as u64 > MAX_BYTES {
        return Err(err("instruções longas demais (máximo 64 KB)"));
    }
    let dir = dir(&app)?;
    std::fs::create_dir_all(&dir)?;
    let file = find(&dir, &name).unwrap_or_else(|| dir.join(format!("{name}.md")));
    let description = description.replace(['\r', '\n'], " ");
    std::fs::write(file, format!("---\nname: {name}\ndescription: {}\n---\n{body}\n", description.trim()))?;
    Ok(name)
}

/// Apaga o arquivo da skill (numa skill em pasta, só o SKILL.md: o resto da pasta fica).
#[tauri::command]
pub fn skill_delete(app: AppHandle, name: String) -> AppResult<()> {
    if !valid(&name) {
        return Err(err("nome de skill inválido"));
    }
    if let Some(file) = find(&dir(&app)?, &name) {
        std::fs::remove_file(file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_header() {
        assert_eq!(slug("Revisor de Texto"), "revisor-de-texto");
        assert_eq!(slug("  Análise: Preços!! "), "analise-precos");
        assert!(valid("minhas-receitas"));
        assert!(!valid("../fora"));
        assert!(!valid(""));
        let (d, b) = parse("---\nname: x\ndescription: \"Faz algo\"\n---\n\nCorpo\nlinha 2\n");
        assert_eq!((d.as_str(), b.as_str()), ("Faz algo", "Corpo\nlinha 2"));
        let (d, b) = parse("Só instruções");
        assert_eq!((d.as_str(), b.as_str()), ("", "Só instruções"));
    }
}
