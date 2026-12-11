//! Leitura de respostas em streaming, linha a linha (SSE e NDJSON).

use crate::error::{AppError, AppResult};
use futures_util::StreamExt;

/// Erro HTTP vira AppError::Api com o corpo (truncado) para diagnóstico.
pub async fn check(resp: reqwest::Response) -> AppResult<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let mut body = resp.text().await.unwrap_or_default();
    body.truncate(600);
    Err(AppError::Api { status: status.as_u16(), body })
}

/// Chama `f` para cada linha não vazia. Divide em bytes para não quebrar UTF-8.
pub async fn for_each_line<F>(resp: reqwest::Response, mut f: F) -> AppResult<()>
where
    F: FnMut(&str) -> AppResult<()>,
{
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
            let raw: Vec<u8> = buf.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&raw);
            let text = text.trim();
            if !text.is_empty() {
                f(text)?;
            }
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let text = text.trim();
    if !text.is_empty() {
        f(text)?;
    }
    Ok(())
}

/// Conteúdo de uma linha `data:` de Server-Sent Events.
pub fn sse_data(line: &str) -> Option<&str> {
    line.strip_prefix("data:").map(str::trim_start)
}
