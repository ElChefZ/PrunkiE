//! Leitura de anexos que não são texto puro: PDF, Word, PowerPoint, Excel e os formatos
//! do LibreOffice viram texto para ir na conversa. Tudo é feito aqui no PC, sem internet.

use crate::error::{AppError, AppResult};
use base64::Engine;
use std::io::{Cursor, Read};

/// Arquivo maior que isto não é lido.
const MAX_BYTES: usize = 40 << 20;
/// Texto extraído além disto é cortado (o app ainda corta de novo conforme o modelo).
const MAX_CHARS: usize = 2_000_000;
/// Linhas por planilha.
const MAX_ROWS: usize = 5_000;

fn err(msg: impl Into<String>) -> AppError {
    AppError::Other(msg.into())
}

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// Tira as marcas de um XML de documento, trocando o fim de parágrafo por quebra de linha.
fn xml_text(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        out.push_str(&rest[..lt]);
        let Some(gt) = rest[lt..].find('>') else { break };
        let tag = &rest[lt + 1..lt + gt];
        let name = tag.trim_start_matches('/').split([' ', '/']).next().unwrap_or("");
        match name {
            "w:p" | "a:p" | "text:p" | "text:h" | "w:br" | "a:br" | "text:line-break" | "w:tr" | "table:table-row"
                if tag.starts_with('/') || tag.ends_with('/') || matches!(name, "w:br" | "a:br" | "text:line-break") =>
            {
                out.push('\n')
            }
            "w:tab" | "text:tab" => out.push('\t'),
            "w:tc" | "a:tc" | "table:table-cell" if tag.starts_with('/') => out.push('\t'),
            _ => {}
        }
        rest = &rest[lt + gt + 1..];
    }
    out.push_str(rest);
    let out = out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    // Junta linhas em branco repetidas.
    let mut clean = String::with_capacity(out.len());
    let mut blank = 0;
    for line in out.lines() {
        let line = line.trim_end();
        blank = if line.trim().is_empty() { blank + 1 } else { 0 };
        if blank <= 1 {
            clean.push_str(line);
            clean.push('\n');
        }
    }
    clean.trim().to_string()
}

fn zip_entry(zip: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    if f.size() > 200 << 20 {
        return None;
    }
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

fn office(bytes: &[u8], kind: &str) -> AppResult<String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| err("arquivo danificado ou protegido por senha"))?;
    match kind {
        "docx" => zip_entry(&mut zip, "word/document.xml").map(|x| xml_text(&x)).ok_or_else(|| err("não achei o texto do documento")),
        "odt" | "odp" => zip_entry(&mut zip, "content.xml").map(|x| xml_text(&x)).ok_or_else(|| err("não achei o texto do documento")),
        _ => {
            // pptx: um XML por slide, em ordem.
            let mut slides: Vec<(u32, String)> = zip
                .file_names()
                .filter_map(|n| {
                    let n = n.ok()?;
                    let num = n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?.parse().ok()?;
                    Some((num, n.to_string()))
                })
                .collect();
            slides.sort();
            let mut out = String::new();
            for (num, name) in slides {
                if let Some(x) = zip_entry(&mut zip, &name) {
                    out.push_str(&format!("--- Slide {num} ---\n{}\n\n", xml_text(&x)));
                }
            }
            Ok(out.trim().to_string())
        }
    }
}

fn sheets(bytes: &[u8]) -> AppResult<String> {
    use calamine::{Data, Reader};
    let mut book = calamine::open_workbook_auto_from_rs(Cursor::new(bytes)).map_err(|e| err(format!("não consegui abrir a planilha: {e}")))?;
    let mut out = String::new();
    for name in book.sheet_names().to_vec() {
        let Ok(range) = book.worksheet_range(&name) else { continue };
        out.push_str(&format!("--- Planilha: {name} ({} linhas) ---\n", range.height()));
        for row in range.rows().take(MAX_ROWS) {
            let cells: Vec<String> = row
                .iter()
                .map(|c| match c {
                    Data::Empty => String::new(),
                    Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", *f as i64),
                    other => other.to_string().replace(['\t', '\n', '\r'], " "),
                })
                .collect();
            let last = cells.iter().rposition(|c| !c.is_empty()).map_or(0, |i| i + 1);
            if last > 0 {
                out.push_str(&cells[..last].join("\t"));
                out.push('\n');
            }
        }
        if range.height() > MAX_ROWS {
            out.push_str(&format!("[… mais {} linhas não lidas]\n", range.height() - MAX_ROWS));
        }
        out.push('\n');
        if out.len() > MAX_CHARS {
            break;
        }
    }
    Ok(out.trim().to_string())
}

/// PDF escaneado: as páginas viram imagem e o leitor de texto do próprio Windows lê cada uma.
mod ocr {
    use windows::core::Result;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    pub const MAX_PAGES: u32 = 80;

    fn stream_of(bytes: &[u8]) -> Result<InMemoryRandomAccessStream> {
        let s = InMemoryRandomAccessStream::new()?;
        let w = DataWriter::CreateDataWriter(&s)?;
        w.WriteBytes(bytes)?;
        w.StoreAsync()?.join()?;
        w.FlushAsync()?.join()?;
        w.DetachStream()?;
        s.Seek(0)?;
        Ok(s)
    }

    /// Texto das páginas (até MAX_PAGES) e quantas páginas o PDF tem.
    pub fn pdf(bytes: &[u8]) -> Result<(String, u32)> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let doc = PdfDocument::LoadFromStreamAsync(&stream_of(bytes)?)?.join()?;
        let pages = doc.PageCount()?;
        let mut out = String::new();
        for i in 0..pages.min(MAX_PAGES) {
            let page = doc.GetPage(i)?;
            let size = page.Size()?;
            // Lado maior com uns 2200 pixels: letra miúda fica legível sem estourar o limite do leitor.
            let scale = (2200.0 / size.Width.max(size.Height).max(1.0)).clamp(1.0, 4.0);
            let opt = PdfPageRenderOptions::new()?;
            opt.SetDestinationWidth((size.Width * scale) as u32)?;
            opt.SetDestinationHeight((size.Height * scale) as u32)?;
            let img = InMemoryRandomAccessStream::new()?;
            page.RenderWithOptionsToStreamAsync(&img, &opt)?.join()?;
            img.Seek(0)?;
            let bmp = BitmapDecoder::CreateAsync(&img)?.join()?.GetSoftwareBitmapAsync()?.join()?;
            let bmp = SoftwareBitmap::ConvertWithAlpha(&bmp, BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?;
            let read = engine.RecognizeAsync(&bmp)?.join()?;
            for line in read.Lines()? {
                out.push_str(&line.Text()?.to_string());
                out.push('\n');
            }
            out.push('\n');
        }
        Ok((out, pages))
    }
}

fn pdf(bytes: Vec<u8>) -> AppResult<String> {
    // A biblioteca pode entrar em pânico com PDF fora do padrão: isso vira um erro normal.
    let text = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(&bytes)))
        .map_err(|_| "não consegui ler este PDF".to_string())
        .and_then(|r| r.map_err(|e| format!("não consegui ler este PDF: {e}")))
        .map(|t| t.trim().to_string());
    // Com texto de verdade, pronto. Sem texto (ou quase), o PDF é imagem escaneada: lê com o OCR do Windows.
    if let Ok(t) = &text {
        if t.chars().filter(|c| c.is_alphanumeric()).count() >= 40 {
            return text.map_err(err);
        }
    }
    match ocr::pdf(&bytes) {
        Ok((t, pages)) if t.chars().filter(|c| c.is_alphanumeric()).count() >= 10 => {
            let cut = if pages > ocr::MAX_PAGES { format!(" Só as primeiras {} de {pages} páginas foram lidas.", ocr::MAX_PAGES) } else { String::new() };
            Ok(format!("[Texto lido por OCR de um PDF escaneado: pode ter erros de leitura.{cut}]\n\n{}", t.trim()))
        }
        _ => match text {
            Ok(t) if !t.is_empty() => Ok(t),
            Ok(_) => Err(err("este PDF não tem texto e o leitor do Windows (OCR) não conseguiu ler as páginas")),
            Err(e) => Err(err(e)),
        },
    }
}

pub fn extract(name: &str, bytes: Vec<u8>) -> AppResult<String> {
    let text = match ext(name).as_str() {
        "pdf" => pdf(bytes)?,
        k @ ("docx" | "pptx" | "odt" | "odp") => office(&bytes, k)?,
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => sheets(&bytes)?,
        _ => return Err(err("formato sem leitor")),
    };
    Ok(match text.char_indices().nth(MAX_CHARS) {
        Some((i, _)) => text[..i].to_string(),
        None => text,
    })
}

/// Extrai o texto de um PDF, documento ou planilha (conteúdo em base64).
#[tauri::command]
pub async fn extract_text(name: String, data: String) -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| err("dados inválidos"))?;
        if bytes.len() > MAX_BYTES {
            return Err(err("arquivo grande demais (máximo 40 MB)"));
        }
        extract(&name, bytes)
    })
    .await
    .map_err(|e| err(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OCR de verdade num PDF escaneado: `SCAN_PDF=arquivo.pdf cargo test ocr_live -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn ocr_live() {
        let bytes = std::fs::read(std::env::var("SCAN_PDF").unwrap()).unwrap();
        let t = extract("scan.pdf", bytes).unwrap();
        println!("{t}");
        assert!(t.contains("OCR") && t.to_lowercase().contains("polvo"));
    }

    #[test]
    fn docx_xml_becomes_text() {
        let xml = r#"<w:document><w:body><w:p><w:r><w:t>Olá &amp; tchau</w:t></w:r></w:p><w:p><w:r><w:t>Linha 2</w:t><w:tab/><w:t>fim</w:t></w:r></w:p></w:body></w:document>"#;
        assert_eq!(xml_text(xml), "Olá & tchau\nLinha 2\tfim");
        assert_eq!(ext("Relatório.PDF"), "pdf");
        assert!(extract("x.bin", vec![1, 2, 3]).is_err());
    }
}
