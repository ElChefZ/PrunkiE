//! Leitor do cabeçalho GGUF (só metadados, nunca os pesos).
//!
//! Serve para mostrar o que é o modelo (família, tamanho, quantização,
//! contexto) e para a checagem de segurança ler o template de chat sem
//! precisar carregar o modelo. Todo tamanho lido do arquivo tem limite,
//! porque o arquivo vem da internet e pode estar malformado de propósito.

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek},
    path::Path,
};

const MAX_KV: u64 = 100_000;
const MAX_KEY: u64 = 1 << 16;
/// Textos maiores que isto são pulados (um template de chat real tem poucos KB).
const MAX_KEEP: u64 = 1 << 20;
const MAX_ARRAY: u64 = 50_000_000;

#[derive(Debug, Default, Clone)]
pub struct GgufInfo {
    #[allow(dead_code)]
    pub version: u32,
    pub architecture: String,
    pub name: String,
    pub size_label: String,
    pub quantization: String,
    pub context_length: u64,
    pub chat_template: Option<String>,
    /// Os outros textos do cabeçalho (descrição, autor, licença…), para a checagem de segurança.
    pub notes: Vec<(String, String)>,
    /// Só em arquivos de projetor (mmproj): tem a parte que entende imagem / áudio?
    pub vision_encoder: Option<bool>,
    pub audio_encoder: Option<bool>,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("GGUF inválido: {msg}"))
}

struct Reader<R: Read + Seek> {
    r: R,
}

impl<R: Read + Seek> Reader<R> {
    fn bytes<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let mut b = [0u8; N];
        self.r.read_exact(&mut b)?;
        Ok(b)
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }
    fn u64(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.bytes()?))
    }
    fn skip(&mut self, n: u64) -> io::Result<()> {
        let n = i64::try_from(n).map_err(|_| bad("tamanho absurdo"))?;
        self.r.seek_relative(n)
    }
    /// Lê um texto; devolve None (e pula) se passar do limite.
    fn string(&mut self, keep: bool) -> io::Result<Option<String>> {
        let len = self.u64()?;
        if !keep || len > MAX_KEEP {
            self.skip(len)?;
            return Ok(None);
        }
        let mut buf = vec![0u8; len as usize];
        self.r.read_exact(&mut buf)?;
        Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
    }
}

fn fixed_size(ty: u32) -> Option<u64> {
    Some(match ty {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4 | 5 | 6 => 4,
        10 | 11 | 12 => 8,
        _ => return None,
    })
}

enum Val {
    Int(u64),
    Text(String),
    Other,
}

fn value<R: Read + Seek>(r: &mut Reader<R>, ty: u32, keep: bool, depth: u8) -> io::Result<Val> {
    if let Some(sz) = fixed_size(ty) {
        let mut b = [0u8; 8];
        r.r.read_exact(&mut b[..sz as usize])?;
        // Inteiros sem sinal (e bool) viram número; o resto não interessa aqui.
        return Ok(if matches!(ty, 0 | 2 | 4 | 7 | 10) { Val::Int(u64::from_le_bytes(b)) } else { Val::Other });
    }
    match ty {
        8 => Ok(r.string(keep)?.map(Val::Text).unwrap_or(Val::Other)),
        9 => {
            if depth > 2 {
                return Err(bad("listas aninhadas demais"));
            }
            let elem = r.u32()?;
            let count = r.u64()?;
            if count > MAX_ARRAY {
                return Err(bad("lista grande demais"));
            }
            if let Some(sz) = fixed_size(elem) {
                r.skip(count * sz)?;
            } else {
                for _ in 0..count {
                    value(r, elem, false, depth + 1)?;
                }
            }
            Ok(Val::Other)
        }
        _ => Err(bad("tipo de valor desconhecido")),
    }
}

fn quant_name(file_type: u64) -> &'static str {
    match file_type {
        0 => "F32",
        1 => "F16",
        2 => "Q4_0",
        3 => "Q4_1",
        7 => "Q8_0",
        8 => "Q5_0",
        9 => "Q5_1",
        10 => "Q2_K",
        11 => "Q3_K_S",
        12 => "Q3_K_M",
        13 => "Q3_K_L",
        14 => "Q4_K_S",
        15 => "Q4_K_M",
        16 => "Q5_K_S",
        17 => "Q5_K_M",
        18 => "Q6_K",
        19 => "IQ2_XXS",
        20 => "IQ2_XS",
        22 => "IQ3_XS",
        23 => "IQ3_XXS",
        24 => "IQ1_S",
        25 => "IQ4_NL",
        26 => "IQ3_S",
        27 => "IQ3_M",
        28 => "IQ2_S",
        29 => "IQ2_M",
        30 => "IQ4_XS",
        32 => "BF16",
        _ => "",
    }
}

pub fn read_from<R: Read + Seek>(r: R) -> io::Result<GgufInfo> {
    let mut r = Reader { r };
    if &r.bytes::<4>()? != b"GGUF" {
        return Err(bad("não começa com GGUF"));
    }
    let version = r.u32()?;
    if !(2..=3).contains(&version) {
        return Err(bad("versão não suportada"));
    }
    let _tensors = r.u64()?;
    let kv = r.u64()?;
    if kv > MAX_KV {
        return Err(bad("metadados demais"));
    }
    let mut info = GgufInfo { version, ..Default::default() };
    let mut contexts: Vec<(String, u64)> = Vec::new();
    for _ in 0..kv {
        let klen = r.u64()?;
        if klen > MAX_KEY {
            return Err(bad("chave grande demais"));
        }
        let mut kb = vec![0u8; klen as usize];
        r.r.read_exact(&mut kb)?;
        let key = String::from_utf8_lossy(&kb).into_owned();
        let ty = r.u32()?;
        let wanted = key.starts_with("general.") || key == "tokenizer.chat_template" || key.ends_with(".context_length");
        match (key.as_str(), value(&mut r, ty, wanted, 0)?) {
            ("general.architecture", Val::Text(s)) => info.architecture = s,
            ("general.name", Val::Text(s)) => info.name = s,
            ("general.size_label", Val::Text(s)) => info.size_label = s,
            ("general.file_type", Val::Int(n)) => info.quantization = quant_name(n).into(),
            ("tokenizer.chat_template", Val::Text(s)) => info.chat_template = Some(s),
            ("clip.has_vision_encoder", Val::Int(n)) => info.vision_encoder = Some(n != 0),
            ("clip.has_audio_encoder", Val::Int(n)) => info.audio_encoder = Some(n != 0),
            (k, Val::Int(n)) if k.ends_with(".context_length") => contexts.push((k.to_string(), n)),
            (k, Val::Text(s)) if k.starts_with("general.") && info.notes.len() < 64 => info.notes.push((k.to_string(), s)),
            _ => {}
        }
    }
    let own = format!("{}.context_length", info.architecture);
    info.context_length = contexts
        .iter()
        .find(|(k, _)| *k == own)
        .or(contexts.first())
        .map(|(_, n)| *n)
        .unwrap_or(0);
    Ok(info)
}

pub fn read(path: &Path) -> io::Result<GgufInfo> {
    read_from(BufReader::with_capacity(1 << 16, File::open(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn s(out: &mut Vec<u8>, t: &str) {
        out.extend_from_slice(&(t.len() as u64).to_le_bytes());
        out.extend_from_slice(t.as_bytes());
    }
    fn kv_str(out: &mut Vec<u8>, k: &str, v: &str) {
        s(out, k);
        out.extend_from_slice(&8u32.to_le_bytes());
        s(out, v);
    }
    fn kv_u32(out: &mut Vec<u8>, k: &str, v: u32) {
        s(out, k);
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }

    fn sample() -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        b.extend_from_slice(&6u64.to_le_bytes());
        kv_str(&mut b, "general.architecture", "qwen2");
        kv_str(&mut b, "general.name", "Teste 0.5B");
        kv_u32(&mut b, "general.file_type", 15);
        kv_u32(&mut b, "qwen2.context_length", 32768);
        // lista de textos (como o vocabulário), que deve ser pulada
        s(&mut b, "tokenizer.ggml.tokens");
        b.extend_from_slice(&9u32.to_le_bytes());
        b.extend_from_slice(&8u32.to_le_bytes());
        b.extend_from_slice(&2u64.to_le_bytes());
        s(&mut b, "a");
        s(&mut b, "bc");
        kv_str(&mut b, "tokenizer.chat_template", "{{ messages }}");
        b
    }

    #[test]
    fn reads_metadata() {
        let i = read_from(Cursor::new(sample())).unwrap();
        assert_eq!(i.architecture, "qwen2");
        assert_eq!(i.name, "Teste 0.5B");
        assert_eq!(i.quantization, "Q4_K_M");
        assert_eq!(i.context_length, 32768);
        assert_eq!(i.chat_template.as_deref(), Some("{{ messages }}"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(read_from(Cursor::new(b"PK\x03\x04aaaaaaaaaaaaaaaaaaaa".to_vec())).is_err());
        // Truncado no meio: erro, sem travar nem alocar memória absurda.
        let mut b = sample();
        b.truncate(40);
        assert!(read_from(Cursor::new(b)).is_err());
        // Tamanho de chave gigante.
        let mut b = b"GGUF".to_vec();
        b.extend_from_slice(&3u32.to_le_bytes());
        b.extend_from_slice(&0u64.to_le_bytes());
        b.extend_from_slice(&1u64.to_le_bytes());
        b.extend_from_slice(&u64::MAX.to_le_bytes());
        assert!(read_from(Cursor::new(b)).is_err());
    }
}
