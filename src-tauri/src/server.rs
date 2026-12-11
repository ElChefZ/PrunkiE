//! Servidor local compatível com a API da OpenAI, para outros programas usarem os
//! modelos do motor embutido (`/v1/models` e `/v1/chat/completions`).
//!
//! Cuidados: desligado por padrão; só atende o próprio PC (127.0.0.1) a menos que a
//! pessoa ligue o acesso pela rede; toda chamada precisa da senha de acesso (Bearer);
//! pedidos vindos de páginas de navegador são recusados.

use crate::error::{AppError, AppResult};
use crate::native::{self, engine};
use crate::providers::{ChatMessage, ChatRequest, Image, Role};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const MAX_BODY: usize = 24 * 1024 * 1024;
const DEFAULT_PORT: u16 = 11435;

fn err(msg: impl Into<String>) -> AppError {
    AppError::Other(msg.into())
}

#[derive(Serialize, Deserialize, Clone)]
struct Config {
    enabled: bool,
    port: u16,
    /// Atender também outros aparelhos da rede de casa.
    lan: bool,
    token: String,
}

struct Running {
    stop: Arc<AtomicBool>,
    port: u16,
    lan: bool,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

fn new_token() -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    // Sementes aleatórias do sistema (as mesmas que protegem os mapas do Rust) mais o relógio.
    for _ in 0..8 {
        h.update(std::collections::hash_map::RandomState::new().build_hasher().finish().to_le_bytes());
    }
    h.update(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0).to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let hex: String = h.finalize().iter().take(20).map(|b| format!("{b:02x}")).collect();
    format!("pk-{hex}")
}

fn config_path() -> Option<PathBuf> {
    DIR.get().map(|d| d.join("servidor.json"))
}

fn load() -> Config {
    let saved = config_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<Config>(&t).ok());
    match saved {
        Some(c) if c.token.len() >= 20 => c,
        _ => {
            let c = Config { enabled: false, port: DEFAULT_PORT, lan: false, token: new_token() };
            save(&c);
            c
        }
    }
}

fn save(c: &Config) {
    if let (Some(p), Ok(t)) = (config_path(), serde_json::to_string_pretty(c)) {
        let _ = std::fs::write(p, t);
    }
}

/// Chamado na abertura do app: liga o servidor se a pessoa deixou ligado.
pub fn init(app_data_dir: &std::path::Path) {
    let _ = DIR.set(app_data_dir.to_path_buf());
    let c = load();
    if c.enabled {
        apply(&c);
    }
}

fn stop() {
    if let Some(r) = RUNNING.lock().unwrap().take() {
        r.stop.store(true, Ordering::Relaxed);
    }
}

fn apply(c: &Config) {
    let same = RUNNING.lock().unwrap().as_ref().is_some_and(|r| r.port == c.port && r.lan == c.lan);
    if c.enabled && same {
        return;
    }
    stop();
    LAST_ERROR.lock().unwrap().clear();
    if !c.enabled {
        return;
    }
    let host = if c.lan { "0.0.0.0" } else { "127.0.0.1" };
    let listener = match TcpListener::bind((host, c.port)) {
        Ok(l) => l,
        Err(e) => {
            *LAST_ERROR.lock().unwrap() = format!("não consegui abrir a porta {}: {e}", c.port);
            return;
        }
    };
    let _ = listener.set_nonblocking(true);
    let flag = Arc::new(AtomicBool::new(false));
    *RUNNING.lock().unwrap() = Some(Running { stop: flag.clone(), port: c.port, lan: c.lan });
    std::thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    std::thread::spawn(move || {
                        let _ = stream.set_nonblocking(false);
                        let _ = handle(stream);
                    });
                }
                Err(_) => std::thread::sleep(Duration::from_millis(80)),
            }
        }
    });
}

// ───────────── HTTP mínimo ─────────────

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &TcpStream) -> std::io::Result<Request> {
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    let mut r = BufReader::new(stream.try_clone()?).take((MAX_BODY + 64 * 1024) as u64);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next().ok_or_else(|| bad("pedido vazio"))?.to_string(), parts.next().ok_or_else(|| bad("sem caminho"))?.to_string());
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        if headers.len() > 100 {
            return Err(bad("cabeçalhos demais"));
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let len = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return Err(bad("pedido grande demais"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    Ok(Request { method, path, headers, body })
}

fn respond(stream: &mut TcpStream, status: &str, body: &Value) -> std::io::Result<()> {
    let text = body.to_string();
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len())?;
    stream.flush()
}

fn fail(stream: &mut TcpStream, status: &str, kind: &str, message: &str) -> std::io::Result<()> {
    respond(stream, status, &json!({ "error": { "message": message, "type": kind, "param": null, "code": null } }))
}

/// Comparação que leva o mesmo tempo para senha certa ou errada.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Converte as mensagens no formato da OpenAI para o pedido do motor embutido.
fn to_request(v: &Value) -> Result<ChatRequest, String> {
    let model = v["model"].as_str().ok_or("falta o campo model")?.to_string();
    let list = v["messages"].as_array().ok_or("falta o campo messages")?;
    let mut system = Vec::new();
    let mut messages = Vec::new();
    for m in list {
        let role = m["role"].as_str().unwrap_or("user");
        let mut text = String::new();
        let mut images = Vec::new();
        match &m["content"] {
            Value::String(s) => text.push_str(s),
            Value::Array(parts) => {
                for p in parts {
                    match p["type"].as_str() {
                        Some("text") | Some("input_text") => {
                            if !text.is_empty() {
                                text.push('\n');
                            }
                            text.push_str(p["text"].as_str().unwrap_or(""));
                        }
                        Some("image_url") => {
                            // Só imagem embutida no pedido (data:). O servidor não baixa nada da internet.
                            let url = p["image_url"]["url"].as_str().or(p["image_url"].as_str()).unwrap_or("");
                            let Some((head, data)) = url.strip_prefix("data:").and_then(|u| u.split_once(";base64,")) else {
                                return Err("imagem por endereço não é aceita: envie a imagem embutida (data:image/...;base64,...)".into());
                            };
                            images.push(Image { mime: head.to_string(), data: data.to_string() });
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        match role {
            "system" | "developer" => system.push(text),
            "assistant" => messages.push(ChatMessage { role: Role::Assistant, content: text, images: Vec::new() }),
            "tool" => messages.push(ChatMessage { role: Role::User, content: format!("[tool result]\n{text}"), images: Vec::new() }),
            _ => messages.push(ChatMessage { role: Role::User, content: text, images }),
        }
    }
    let max_tokens = v["max_completion_tokens"].as_u64().or(v["max_tokens"].as_u64()).map(|n| n.min(16_384) as u32);
    let system = system.join("\n\n");
    Ok(ChatRequest { model, messages, system: (!system.trim().is_empty()).then_some(system), max_tokens, temperature: v["temperature"].as_f64().map(|t| t as f32), no_think: false }.normalized())
}

fn handle(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(60)))?;
    let req = match read_request(&stream) {
        Ok(r) => r,
        Err(e) => return fail(&mut stream, "400 Bad Request", "invalid_request_error", &e.to_string()),
    };
    // Página de navegador não usa este servidor: pedido com Origin é recusado, e nenhum
    // cabeçalho de CORS é enviado. Assim um site aberto no PC não consegue falar com ele.
    if req.header("origin").is_some() {
        return fail(&mut stream, "403 Forbidden", "forbidden", "pedidos de páginas de navegador não são aceitos");
    }
    let token = load().token;
    let given = req.header("authorization").and_then(|a| a.strip_prefix("Bearer ").or(a.strip_prefix("bearer "))).or(req.header("x-api-key")).unwrap_or("");
    if !same_secret(given.trim(), &token) {
        // Um pouco de espera a cada erro atrapalha quem tenta adivinhar a senha.
        std::thread::sleep(Duration::from_millis(400));
        return fail(&mut stream, "401 Unauthorized", "invalid_api_key", "senha de acesso ausente ou errada: use a que aparece em Configurações do PrunkiE como chave de API");
    }
    let path = req.path.split('?').next().unwrap_or("").trim_end_matches('/');
    match (req.method.as_str(), path) {
        ("GET", "/v1/models") | ("GET", "/models") => {
            let models = native::installed().unwrap_or_default();
            let data: Vec<Value> = models.iter().map(|m| json!({ "id": m.name, "object": "model", "created": 0, "owned_by": "prunkie" })).collect();
            respond(&mut stream, "200 OK", &json!({ "object": "list", "data": data }))
        }
        ("POST", "/v1/chat/completions") | ("POST", "/chat/completions") => chat(&mut stream, &req.body),
        ("GET", "") | ("GET", "/v1") => respond(&mut stream, "200 OK", &json!({ "name": "PrunkiE", "api": "OpenAI compatible", "endpoints": ["/v1/models", "/v1/chat/completions"] })),
        _ => fail(&mut stream, "404 Not Found", "not_found", "caminho desconhecido: este servidor atende /v1/models e /v1/chat/completions"),
    }
}

fn chat(stream: &mut TcpStream, body: &[u8]) -> std::io::Result<()> {
    let v: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return fail(stream, "400 Bad Request", "invalid_request_error", &format!("JSON inválido: {e}")),
    };
    let req = match to_request(&v) {
        Ok(r) => r,
        Err(e) => return fail(stream, "400 Bad Request", "invalid_request_error", &e),
    };
    if req.messages.is_empty() {
        return fail(stream, "400 Bad Request", "invalid_request_error", "nenhuma mensagem");
    }
    let path = match native::model_path(&req.model) {
        Ok(p) if p.is_file() => p,
        _ => return fail(stream, "404 Not Found", "model_not_found", &format!("modelo \"{}\" não encontrado: veja os nomes em /v1/models", req.model)),
    };
    let model = req.model.clone();
    let id = format!("chatcmpl-{:x}{:x}", now(), std::collections::hash_map::RandomState::new().build_hasher().finish());
    let mut events = engine::chat(path, req);
    let streaming = v["stream"].as_bool().unwrap_or(false);
    if !streaming {
        let mut text = String::new();
        loop {
            match events.blocking_recv() {
                Some(engine::Event::Text(t)) => text.push_str(&t),
                Some(engine::Event::End(Ok(()))) => break,
                Some(engine::Event::End(Err(e))) => return fail(stream, "500 Internal Server Error", "server_error", &e),
                None => return fail(stream, "500 Internal Server Error", "server_error", "o motor embutido parou"),
            }
        }
        let usage = engine::last_stats().map(|s| json!({ "prompt_tokens": s.prompt_tokens, "completion_tokens": s.gen_tokens, "total_tokens": s.prompt_tokens + s.gen_tokens })).unwrap_or(json!({ "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 }));
        return respond(
            stream,
            "200 OK",
            &json!({ "id": id, "object": "chat.completion", "created": now(), "model": model, "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }], "usage": usage }),
        );
    }
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n")?;
    let chunk = |delta: Value, finish: Value| json!({ "id": id, "object": "chat.completion.chunk", "created": now(), "model": model, "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }] });
    let mut send = |v: &Value| -> std::io::Result<()> {
        write!(stream, "data: {v}\n\n")?;
        stream.flush()
    };
    send(&chunk(json!({ "role": "assistant", "content": "" }), Value::Null))?;
    loop {
        match events.blocking_recv() {
            // Erro de escrita = o cliente desligou: soltar `events` faz o motor parar de gerar.
            Some(engine::Event::Text(t)) => send(&chunk(json!({ "content": t }), Value::Null))?,
            Some(engine::Event::End(Ok(()))) => break,
            Some(engine::Event::End(Err(e))) => {
                send(&json!({ "error": { "message": e, "type": "server_error" } }))?;
                break;
            }
            None => break,
        }
    }
    send(&chunk(json!({}), json!("stop")))?;
    write!(stream, "data: [DONE]\n\n")?;
    stream.flush()
}

// ───────────── Comandos para a tela de Configurações ─────────────

#[derive(Serialize)]
pub struct ServerInfo {
    enabled: bool,
    running: bool,
    port: u16,
    lan: bool,
    token: String,
    /// Endereços para colar em outros programas.
    urls: Vec<String>,
    error: String,
}

fn lan_ip() -> Option<String> {
    // Não envia nada: só pergunta ao sistema qual endereço da rede seria usado para sair.
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip().to_string()).filter(|ip| ip != "0.0.0.0")
}

fn info() -> ServerInfo {
    let c = load();
    let running = RUNNING.lock().unwrap().is_some();
    let mut urls = vec![format!("http://127.0.0.1:{}/v1", c.port)];
    if c.lan {
        if let Some(ip) = lan_ip() {
            urls.push(format!("http://{ip}:{}/v1", c.port));
        }
    }
    ServerInfo { enabled: c.enabled, running, port: c.port, lan: c.lan, token: c.token, urls, error: LAST_ERROR.lock().unwrap().clone() }
}

#[tauri::command]
pub fn server_get() -> ServerInfo {
    info()
}

#[tauri::command]
pub fn server_set(enabled: bool, port: u16, lan: bool) -> AppResult<ServerInfo> {
    if port < 1024 {
        return Err(err("use uma porta entre 1024 e 65535"));
    }
    let mut c = load();
    (c.enabled, c.port, c.lan) = (enabled, port, lan);
    save(&c);
    apply(&c);
    Ok(info())
}

/// Troca a senha de acesso: quem tinha a antiga deixa de entrar na hora.
#[tauri::command]
pub fn server_new_token() -> ServerInfo {
    let mut c = load();
    c.token = new_token();
    save(&c);
    info()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_messages_become_a_request() {
        let v = json!({ "model": "m.gguf", "max_tokens": 50, "messages": [
            { "role": "system", "content": "Seja breve." },
            { "role": "user", "content": [{ "type": "text", "text": "Olá" }, { "type": "image_url", "image_url": { "url": "data:image/png;base64,AAAA" } }] },
            { "role": "assistant", "content": "Oi." },
            { "role": "user", "content": "Tudo bem?" }
        ] });
        let r = to_request(&v).unwrap();
        assert_eq!(r.system.as_deref(), Some("Seja breve."));
        assert_eq!((r.messages.len(), r.messages[0].images.len(), r.max_tokens), (3, 1, Some(50)));
        assert!(to_request(&json!({ "model": "m", "messages": [{ "role": "user", "content": [{ "type": "image_url", "image_url": { "url": "https://example.com/a.png" } }] }] })).is_err());
        assert!(same_secret("pk-abc", "pk-abc") && !same_secret("pk-abc", "pk-abd") && !same_secret("", "pk-abc"));
        let (a, b) = (new_token(), new_token());
        assert!(a != b && a.len() == 43);
    }
}
