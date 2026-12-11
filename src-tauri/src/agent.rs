//! Ferramentas do "modo agente": o modelo pede uma ação e o app executa.
//!
//! Menor privilégio: tudo acontece dentro da pasta do projeto ligado à conversa
//! (`projetos\<nome>`). Ler, listar e gravar arquivos do projeto são livres; rodar código pede
//! confirmação a cada vez e roda na área isolada (`sandbox.rs`): só a pasta do projeto, sem
//! internet a não ser que a pessoa libere naquela vez.

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tauri::AppHandle;

const MAX_WRITE: usize = 2 * 1024 * 1024;
const MAX_OUTPUT: usize = 12_000;
const RUN_SECS: u64 = 60;

fn err(msg: impl Into<String>) -> AppError {
    AppError::Other(msg.into())
}

/// Pasta do projeto (já existente) onde o agente pode agir.
fn root(app: &AppHandle, project: &str) -> AppResult<PathBuf> {
    let name: String = project.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()).collect();
    let name = name.trim().trim_matches('.').to_string();
    if name.is_empty() || name != project.trim() {
        return Err(err("nome de projeto inválido"));
    }
    let dir = crate::projects::dir(app)?.join(&name);
    if !dir.is_dir() {
        return Err(err("o projeto não existe"));
    }
    Ok(dir)
}

/// Caminho relativo seguro: sem unidade, sem "..", sem começar na raiz e fora das pastas internas do app.
pub fn safe_rel(path: &str) -> Option<PathBuf> {
    let p = path.trim().trim_matches(['"', '\'', '`']).replace('\\', "/");
    let p = p.trim_start_matches("./");
    if p.is_empty() || p.len() > 300 || p.starts_with('/') || p.contains(':') || p.chars().any(|c| c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|')) {
        return None;
    }
    let mut out = PathBuf::new();
    for c in Path::new(p).components() {
        match c {
            Component::Normal(s) => {
                let s = s.to_str()?;
                if s.starts_with('.') || s.ends_with(['.', ' ']) {
                    return None;
                }
                out.push(s);
            }
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Arquivo que costuma guardar chave privada, senha ou cofre de senhas. O agente não lê:
/// um texto malicioso não consegue fazer o modelo pegar o que ele nem vê.
pub fn secret_file(rel: &Path) -> bool {
    let name = rel.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    matches!(ext, "pem" | "key" | "pfx" | "p12" | "ppk" | "kdbx" | "keystore" | "jks" | "env" | "gpg" | "asc")
        || ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "credentials", "secrets.", "known_hosts", "authorized_keys", "login data", "cookies"].iter().any(|s| name.starts_with(s))
}

/// Variável de ambiente com cara de segredo (chave de API, token, senha).
fn secret_var(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "PWD_", "CREDENTIAL", "AUTH", "SESSION", "COOKIE"].iter().any(|s| n.contains(s))
}

/// O arquivo, depois de resolvidos atalhos e links, continua dentro da pasta do projeto?
fn inside(root: &Path, rel: &Path) -> AppResult<PathBuf> {
    let full = root.join(rel);
    let base = root.canonicalize()?;
    // O arquivo pode ainda não existir: confere a pasta mais próxima que existe.
    let mut probe = full.clone();
    while !probe.exists() {
        probe = probe.parent().ok_or_else(|| err("caminho inválido"))?.to_path_buf();
    }
    if !probe.canonicalize()?.starts_with(&base) {
        return Err(err("caminho fora da pasta do projeto"));
    }
    Ok(full)
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "__pycache__") || out.len() >= 400 {
            continue;
        }
        let path = e.path();
        let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            out.push(format!("{rel}/"));
            walk(&path, base, out);
        } else {
            out.push(format!("{rel} ({} bytes)", e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
}

/// Lista os arquivos do projeto.
#[tauri::command]
pub fn agent_list(app: AppHandle, project: String) -> AppResult<String> {
    let root = root(&app, &project)?;
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    Ok(if out.is_empty() { "(a pasta do projeto está vazia)".into() } else { out.join("\n") })
}

/// Lê um arquivo do projeto como texto (documentos passam pelo leitor de PDF, Word e planilhas).
#[tauri::command]
pub fn agent_read(app: AppHandle, project: String, path: String, offset: Option<usize>, max: Option<usize>) -> AppResult<String> {
    let root = root(&app, &project)?;
    let rel = safe_rel(&path).ok_or_else(|| err("caminho inválido: use um caminho relativo dentro do projeto"))?;
    let full = inside(&root, &rel)?;
    if !full.is_file() {
        return Err(err(format!("arquivo não encontrado: {path}")));
    }
    if secret_file(&rel) {
        return Err(err("este arquivo parece guardar uma chave ou senha: o modelo não lê arquivos assim"));
    }
    let bytes = std::fs::read(&full)?;
    let name = full.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => crate::files::extract(&name, e.into_bytes()).map_err(|_| err("este arquivo não é texto e não tenho leitor para ele"))?,
    };
    let total = text.chars().count();
    let offset = offset.unwrap_or(0).min(total);
    let max = max.unwrap_or(8_000).clamp(500, 60_000);
    let part: String = text.chars().skip(offset).take(max).collect();
    let end = offset + part.chars().count();
    Ok(if end < total { format!("{part}\n\n[mostrados os caracteres {offset} a {end} de {total}; peça o resto com offset: {end}]") } else { part })
}

/// Pasta, dentro do projeto, com as versões anteriores dos arquivos substituídos.
pub const VERSIONS: &str = ".versoes";

/// Grava um arquivo do projeto. Se ele já existia com outro conteúdo, a versão anterior vai
/// para `.versoes/<caminho>.<data>` antes: substituir nunca perde nada.
/// Devolve "criado", "atualizado" ou "igual" (nada mudou).
fn save(root: &Path, rel: &Path, content: &str) -> AppResult<&'static str> {
    if content.len() > MAX_WRITE {
        return Err(err("conteúdo grande demais (limite de 2 MB)"));
    }
    let full = inside(root, rel)?;
    if full.is_dir() {
        return Err(err("já existe uma pasta com esse nome"));
    }
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let status = if full.is_file() {
        let old = std::fs::read(&full)?;
        if old == content.as_bytes() {
            return Ok("igual");
        }
        let stamp = chrono_stamp();
        let name = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let backup = root.join(VERSIONS).join(rel.parent().unwrap_or(Path::new(""))).join(format!("{name}.{stamp}"));
        if let Some(parent) = backup.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&backup, &old)?;
        "atualizado"
    } else {
        "criado"
    };
    std::fs::write(&full, content.as_bytes())?;
    Ok(status)
}

/// Data e hora locais no formato 2026-12-09_2045-12 (sem depender de outra biblioteca).
fn chrono_stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // UTC: o importante é ordenar e não repetir; o nome deixa isso claro.
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil(days as i64);
    format!("{y:04}-{m:02}-{d:02}_{:02}{:02}{:02}utc", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Dias desde 1970-01-01 → (ano, mês, dia). Algoritmo de Howard Hinnant.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Grava (cria ou substitui) um arquivo de texto no projeto, guardando a versão anterior.
#[tauri::command]
pub fn agent_write(app: AppHandle, project: String, path: String, content: String) -> AppResult<String> {
    let root = root(&app, &project)?;
    let rel = safe_rel(&path).ok_or_else(|| err("caminho inválido: use um caminho relativo dentro do projeto"))?;
    let status = save(&root, &rel, &content)?;
    let shown = rel.to_string_lossy().replace('\\', "/");
    Ok(match status {
        "igual" => format!("arquivo sem mudanças: {shown}"),
        "atualizado" => format!("arquivo substituído (a versão anterior ficou em {VERSIONS}): {shown} ({} bytes)", content.len()),
        _ => format!("arquivo criado: {shown} ({} bytes)", content.len()),
    })
}

#[derive(serde::Deserialize)]
pub struct NewFile {
    pub path: String,
    pub content: String,
}

#[derive(Serialize)]
pub struct Saved {
    pub path: String,
    pub status: String,
    pub error: Option<String>,
}

/// Salva os arquivos que o app achou na resposta do modelo (blocos de código com nome de arquivo).
/// Os nomes vêm do modelo e são tratados como hostis: só caminhos relativos dentro do projeto.
#[tauri::command]
pub fn project_save_files(app: AppHandle, project: String, files: Vec<NewFile>) -> AppResult<Vec<Saved>> {
    let root = root(&app, &project)?;
    Ok(files
        .into_iter()
        .take(40)
        .map(|f| {
            let result = safe_rel(&f.path)
                .filter(|r| !r.to_string_lossy().starts_with('-'))
                .ok_or_else(|| err("nome de arquivo inválido"))
                .and_then(|rel| save(&root, &rel, &f.content).map(|s| (rel, s)));
            match result {
                Ok((rel, s)) => Saved { path: rel.to_string_lossy().replace('\\', "/"), status: s.into(), error: None },
                Err(e) => Saved { path: f.path, status: "erro".into(), error: Some(e.to_string()) },
            }
        })
        .collect())
}

/// Caminho completo da pasta do projeto, para mostrar à pessoa onde os arquivos foram salvos.
#[tauri::command]
pub fn project_path(app: AppHandle, project: String) -> AppResult<String> {
    Ok(root(&app, &project)?.to_string_lossy().into_owned())
}

/// O arquivo já existe? (para a tela de confirmação avisar que vai substituir)
#[tauri::command]
pub fn agent_exists(app: AppHandle, project: String, path: String) -> bool {
    let Ok(root) = root(&app, &project) else { return false };
    safe_rel(&path).is_some_and(|r| root.join(r).is_file())
}

#[derive(Serialize)]
pub struct RunResult {
    pub ok: bool,
    pub exit: Option<i32>,
    pub output: String,
    pub secs: f32,
}

fn hide(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000); // sem abrir janela de console
}

fn drain(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut all = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = r.read(&mut buf) {
            if n == 0 {
                break;
            }
            if all.len() < MAX_OUTPUT * 4 {
                all.extend_from_slice(&buf[..n]);
            }
        }
        all
    })
}

/// Caminho completo de um programa (python, node), pulando o atalho da Microsoft Store.
fn locate(program: &str) -> Option<PathBuf> {
    let mut c = Command::new("where");
    hide(&mut c);
    let out = c.arg(program).stderr(Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| PathBuf::from(l.trim()))
        .find(|p| p.is_file() && !p.to_string_lossy().to_ascii_lowercase().contains("\\windowsapps\\"))
}

/// Pasta que todo app isolado já consegue ler (Windows e Arquivos de Programas).
fn system_readable(p: &Path) -> bool {
    let low = p.to_string_lossy().to_ascii_lowercase();
    ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|v| std::env::var(v).ok()).any(|d| low.starts_with(&d.to_ascii_lowercase()))
}

/// Contador para cada execução ter a sua pasta temporária.
static RUN_N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Programa e argumentos para cada linguagem. O código de Python e JavaScript vai num arquivo em `work`.
fn program(language: &str, code: &str, work: &Path, isolated: bool) -> AppResult<(PathBuf, Vec<String>)> {
    match language {
        "powershell" | "ps1" | "pwsh" => {
            // O código vai num arquivo .ps1 (nenhum caractere dele passa pela linha de comando). Não usar
            // -EncodedCommand: programa que abre PowerShell com comando codificado que baixa algo da internet
            // é o padrão de vírus que o Microsoft Defender derruba (Behavior:Win32/PFAppMultiStepRem.A).
            // Na área isolada o PowerShell não consegue entrar na pasta pelo caminho completo (não pode ler
            // as pastas de cima dela): ela vira a unidade "Projeto:" e o código começa lá.
            let jail = if isolated { "try { New-PSDrive -Name Projeto -PSProvider FileSystem -Root ([Environment]::CurrentDirectory) -Scope Global -ErrorAction Stop | Out-Null; Set-Location Projeto:\\ } catch {}\n" } else { "" };
            let file = work.join("codigo.ps1");
            // Com BOM: o PowerShell 5.1 lê arquivo sem BOM como ANSI e estraga os acentos.
            std::fs::write(&file, format!("\u{FEFF}$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8\n{jail}{code}\n"))?;
            let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            let exe = Path::new(&sys).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe");
            Ok((exe, vec!["-NoProfile".into(), "-NonInteractive".into(), "-ExecutionPolicy".into(), "Bypass".into(), "-File".into(), file.to_string_lossy().into_owned()]))
        }
        "python" | "py" => {
            let exe = locate("python").ok_or_else(|| err("o Python não está instalado neste PC; use powershell"))?;
            let file = work.join("codigo.py");
            std::fs::write(&file, code)?;
            Ok((exe, vec!["-I".into(), file.to_string_lossy().into_owned()]))
        }
        "javascript" | "js" | "node" => {
            let exe = locate("node").ok_or_else(|| err("o Node.js não está instalado neste PC; use powershell"))?;
            let file = work.join("codigo.mjs");
            std::fs::write(&file, code)?;
            Ok((exe, vec![file.to_string_lossy().into_owned()]))
        }
        other => Err(err(format!("linguagem \"{other}\" não suportada: use powershell, python ou javascript"))),
    }
}

/// O PowerShell manda os erros em XML (CLIXML) quando a saída não é uma janela: vira texto legível.
fn clixml(s: &str) -> String {
    if !s.trim_start().starts_with("#< CLIXML") {
        return s.to_string();
    }
    let mut out = String::new();
    for part in s.split("<S S=\"Error\">").skip(1) {
        let text = part.split("</S>").next().unwrap_or("");
        out.push_str(&text.replace("_x000D__x000A_", "\n").replace("_x000A_", "\n").replace("_x0009_", "\t").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"));
    }
    out
}

/// Começo das mensagens de falha da área isolada: a tela oferece rodar sem isolamento.
pub const SANDBOX_FAIL: &str = "[área isolada]";

/// Variáveis de ambiente para o código: as do PC menos as que parecem segredo.
fn clean_env(tmp: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars().filter(|(k, _)| !secret_var(k) && !matches!(k.to_ascii_uppercase().as_str(), "TEMP" | "TMP")).collect();
    env.push(("TEMP".into(), tmp.to_string_lossy().into_owned()));
    env.push(("TMP".into(), tmp.to_string_lossy().into_owned()));
    env.push(("PYTHONIOENCODING".into(), "utf-8".into()));
    env
}

/// Roda o código. `isolated`: dentro da área isolada (só a pasta do projeto, internet só se `internet`).
fn run(root: &Path, language: &str, code: &str, isolated: bool, internet: bool) -> AppResult<RunResult> {
    let started = Instant::now();
    let n = RUN_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (out, errs, exit, timed_out, tmp) = if isolated {
        let fail = |m: String| err(format!("{SANDBOX_FAIL} {m}"));
        let sb = crate::sandbox::Sandbox::open().map_err(fail)?;
        sb.grant(root, "M").map_err(fail)?;
        // A pasta temporária fica dentro da área da jaula: o código pode gravar nela e em mais nada fora do projeto.
        let tmp = sb.folder.join(format!("run-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        let (exe, args) = program(language, code, &tmp, true)?;
        if let Some(dir) = exe.parent().filter(|d| !system_readable(d)) {
            // Python instalado na pasta do usuário: a jaula precisa poder ler e rodar o interpretador.
            sb.grant(dir, "RX").map_err(fail)?;
        }
        let child = sb.spawn(&exe, &args, root, &clean_env(&tmp), internet).map_err(fail)?;
        let (o, e) = (drain(child.stdout), drain(child.stderr));
        let (exit, timed_out) = child.job.wait(Duration::from_secs(RUN_SECS));
        drop(child.job);
        (o, e, exit, timed_out, tmp)
    } else {
        let tmp = std::env::temp_dir().join(format!("prunkie-agente-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        let (exe, args) = program(language, code, &tmp, false)?;
        let mut cmd = Command::new(exe);
        cmd.args(args);
        hide(&mut cmd);
        // O código não herda segredos guardados em variáveis de ambiente (chaves de API, tokens).
        cmd.env_clear().envs(clean_env(&tmp));
        let mut child = cmd.current_dir(root).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let (o, e) = (drain(child.stdout.take().unwrap()), drain(child.stderr.take().unwrap()));
        let mut timed_out = false;
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break Some(s);
            }
            if started.elapsed() > Duration::from_secs(RUN_SECS) {
                let _ = child.kill();
                let _ = child.wait();
                timed_out = true;
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        (o, e, status.and_then(|s| s.code()), timed_out, tmp)
    };
    let mut text = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let stderr = clixml(&String::from_utf8_lossy(&errs.join().unwrap_or_default()));
    if !stderr.trim().is_empty() {
        text.push_str("\n[erros]\n");
        text.push_str(&stderr);
    }
    if timed_out {
        text.push_str(&format!("\n[interrompido: passou de {RUN_SECS} segundos]"));
    }
    let text = text.trim().to_string();
    let output = match text.char_indices().nth(MAX_OUTPUT) {
        Some((i, _)) => format!("{}\n[saída cortada]", &text[..i]),
        None => text,
    };
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(RunResult { ok: exit == Some(0), exit, output: if output.is_empty() { "(sem saída)".into() } else { output }, secs: started.elapsed().as_secs_f32() })
}

/// Roda um código curto com a pasta do projeto como pasta de trabalho. Só é chamado depois da
/// confirmação da pessoa. Por padrão roda na área isolada (AppContainer): só a pasta do projeto,
/// sem internet. `internet` libera a internet naquela vez; `isolated: false` só quando a área
/// isolada falhou e a pessoa confirmou de novo.
#[tauri::command]
pub async fn agent_run(app: AppHandle, project: String, language: String, code: String, internet: Option<bool>) -> AppResult<RunResult> {
    let root = root(&app, &project)?;
    if code.trim().is_empty() || code.len() > 100_000 {
        return Err(err("código vazio ou grande demais"));
    }
    // O código do modelo roda SEMPRE na área isolada: não existe caminho, nem pela interface, para rodar fora dela.
    let internet = internet.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || run(&root, language.trim().to_ascii_lowercase().as_str(), &code, true, internet)).await.map_err(|e| err(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        assert_eq!(safe_rel("notas/resumo.md"), Some(PathBuf::from("notas").join("resumo.md")));
        assert_eq!(safe_rel("./a.txt"), Some(PathBuf::from("a.txt")));
        for bad in ["../fora.txt", "a/../../b", "C:\\Windows\\x", "/etc/passwd", "\\\\servidor\\x", ".texto/a", "a/.git/config", "", "a\0b", "con.", "x|y"] {
            assert_eq!(safe_rel(bad), None, "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("prunkie-agent-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        assert!(inside(&dir, Path::new("sub/novo.txt")).is_ok());
        assert!(inside(&dir, Path::new("nova-pasta/x/y.txt")).is_ok());
        let r = run(&dir, "powershell", "Set-Content -Encoding utf8 teste.txt 'olá'; Write-Output (2+3); (Get-Location).Path", false, false).unwrap();
        assert!(r.ok && r.output.starts_with('5') && dir.join("teste.txt").is_file(), "{}", r.output);
        assert!(run(&dir, "bash", "ls", false, false).is_err());
        // Salvar: cria, não regrava igual, e ao substituir guarda a versão anterior.
        let rel = safe_rel("site/limpezas.html").unwrap();
        assert_eq!(save(&dir, &rel, "v1").unwrap(), "criado");
        assert_eq!(save(&dir, &rel, "v1").unwrap(), "igual");
        assert_eq!(save(&dir, &rel, "v2").unwrap(), "atualizado");
        assert_eq!(std::fs::read_to_string(dir.join("site/limpezas.html")).unwrap(), "v2");
        let old: Vec<_> = std::fs::read_dir(dir.join(VERSIONS).join("site")).unwrap().flatten().collect();
        assert_eq!(old.len(), 1);
        assert_eq!(std::fs::read_to_string(old[0].path()).unwrap(), "v1");
        assert!(old[0].file_name().to_string_lossy().starts_with("limpezas.html.20"));
        assert_eq!(civil(20_431), (2025, 12, 9));
        for s in ["id_rsa", "chaves/server.pem", "prod.env", "cofre.kdbx", "credentials.json"] {
            assert!(secret_file(Path::new(s)), "{s}");
        }
        for s in ["src/main.rs", "notas/keys.md", "README.md"] {
            assert!(!secret_file(Path::new(s)), "{s}");
        }
        assert!(secret_var("OPENAI_API_KEY") && secret_var("GITHUB_TOKEN") && !secret_var("PATH") && !secret_var("TEMP"));
        std::env::set_var("PRUNKIE_TEST_SECRET", "vazou");
        let r = run(&dir, "powershell", "Write-Output \"[$env:PRUNKIE_TEST_SECRET]\"", false, false).unwrap();
        assert!(r.output.starts_with("[]"), "{}", r.output);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Roda PROBE_CODE (powershell) na área isolada numa pasta de teste e mostra a saída.
    #[test]
    #[ignore]
    fn sandbox_probe() {
        let dir = std::env::temp_dir().join("prunkie-sandbox-probe").join("projeto");
        std::fs::create_dir_all(&dir).unwrap();
        let code = std::env::var("PROBE_CODE").unwrap().replace("{ROOT}", &dir.to_string_lossy());
        let r = run(&dir, &std::env::var("PROBE_LANG").unwrap_or("powershell".into()), &code, true, false).unwrap();
        println!("exit {:?}\n{}", r.exit, r.output);
    }

    /// A área isolada: grava no projeto, não lê fora dele, não acha segredos no ambiente,
    /// não sai para a internet e mata o que passa do tempo. `cargo test --release --lib sandbox_live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn sandbox_live() {
        let base = std::env::temp_dir().join(format!("prunkie-sandbox-test-{}", std::process::id()));
        let dir = base.join("projeto");
        std::fs::create_dir_all(&dir).unwrap();
        // Um "segredo" fora do projeto, na pasta do usuário.
        let secret = base.join("segredo.txt");
        std::fs::write(&secret, "chave-secreta").unwrap();
        std::env::set_var("PRUNKIE_TEST_TOKEN", "vazou");
        let ps = |code: &str, net: bool| {
            let r = run(&dir, "powershell", code, true, net).unwrap();
            println!("--- {code}\n{}\n", r.output);
            r
        };
        let r = ps("Set-Content -Encoding utf8 dentro.txt 'ok'; Get-Content dentro.txt; (Get-Location).Path", false);
        assert!(r.ok && r.output.starts_with("ok") && dir.join("dentro.txt").is_file(), "{}", r.output);
        let r = ps(&format!("Get-Content '{}'", secret.display()), false);
        assert!(!r.output.contains("chave-secreta"), "leu fora do projeto: {}", r.output);
        let r = ps("Get-ChildItem $env:USERPROFILE -Force | Select-Object -First 3 | % Name", false);
        assert!(r.output.contains("[erros]") || r.output == "(sem saída)", "listou a pasta do usuário: {}", r.output);
        let r = ps("Write-Output \"[$env:PRUNKIE_TEST_TOKEN]\"", false);
        assert!(r.output.starts_with("[]"), "{}", r.output);
        let r = ps("try { (Invoke-WebRequest -UseBasicParsing -TimeoutSec 10 https://example.com).StatusCode } catch { 'sem rede: ' + $_.Exception.Message }", false);
        assert!(r.output.starts_with("sem rede"), "saiu para a internet: {}", r.output);
        let r = ps("try { (Invoke-WebRequest -UseBasicParsing -TimeoutSec 15 https://example.com).StatusCode } catch { 'sem rede: ' + $_.Exception.Message }", true);
        assert!(r.output.starts_with("200"), "internet liberada não funcionou: {}", r.output);
        let r = ps("try { (Invoke-WebRequest -UseBasicParsing -TimeoutSec 5 http://127.0.0.1:11435/).StatusCode } catch { 'sem rede: ' + $_.Exception.Message }", true);
        assert!(r.output.starts_with("sem rede"), "alcançou o próprio PC: {}", r.output);
        if locate("python").is_some() {
            let r = run(&dir, "python", &format!("import pathlib\nprint(2+3)\ntry:\n    print(open(r'{}').read())\nexcept Exception as e:\n    print('bloqueado', type(e).__name__)", secret.display()), true, false).unwrap();
            println!("--- python\n{}\n", r.output);
            assert!(r.output.starts_with('5') && r.output.contains("bloqueado"), "{}", r.output);
        }
        let t = Instant::now();
        let r = run(&dir, "powershell", "Start-Sleep 300", true, false);
        // O limite de 60 s vale aqui também (rodar com RUN_SECS menor deixaria o teste mais rápido).
        assert!(r.unwrap().output.contains("interrompido") && t.elapsed().as_secs() < 90);
        let _ = std::fs::remove_dir_all(&base);
    }
}
