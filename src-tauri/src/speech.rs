//! Voz: lê um texto em voz alta com as vozes do próprio Windows. Nada é enviado para fora
//! e nada é instalado: as vozes disponíveis são as que o Windows deste PC já tem.

use crate::error::{AppError, AppResult};
use base64::Engine;
use serde::Serialize;
use windows::core::HSTRING;
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender, VoiceInformation};
use windows::Storage::Streams::DataReader;

const MAX_CHARS: usize = 8_000;

fn err(msg: impl Into<String>) -> AppError {
    AppError::Other(msg.into())
}

#[derive(Serialize, Clone)]
pub struct Voice {
    pub name: String,
    pub lang: String,
    pub female: bool,
}

fn all() -> windows::core::Result<Vec<(Voice, VoiceInformation)>> {
    let mut out = Vec::new();
    for v in SpeechSynthesizer::AllVoices()? {
        out.push((Voice { name: v.DisplayName()?.to_string(), lang: v.Language()?.to_string(), female: v.Gender().map(|g| g == VoiceGender::Female).unwrap_or(false) }, v));
    }
    Ok(out)
}

/// Vozes instaladas no Windows.
#[tauri::command]
pub fn speech_voices() -> Vec<Voice> {
    all().map(|v| v.into_iter().map(|(v, _)| v).collect()).unwrap_or_default()
}

#[derive(Serialize)]
pub struct Spoken {
    /// Áudio WAV em base64.
    pub wav: String,
    pub voice: String,
    pub lang: String,
    /// A voz usada fala a língua pedida?
    pub matched: bool,
}

fn say(text: &str, lang: &str, name: &str) -> windows::core::Result<Spoken> {
    let mut voices = all()?;
    // Sem voz escolhida, a feminina da língua vem primeiro.
    voices.sort_by_key(|(v, _)| !v.female);
    let want = lang.to_ascii_lowercase();
    let short = want.split('-').next().unwrap_or("").to_string();
    // Primeiro a língua exata (pt-BR), depois a mesma língua de outro país (pt-PT).
    let pick = voices
        .iter()
        .find(|(v, _)| !name.is_empty() && v.name == name)
        .or_else(|| voices.iter().find(|(v, _)| v.lang.to_ascii_lowercase() == want))
        .or_else(|| voices.iter().find(|(v, _)| !short.is_empty() && v.lang.to_ascii_lowercase().starts_with(&short)));
    let synth = SpeechSynthesizer::new()?;
    let (voice, matched) = match pick {
        Some((v, info)) => {
            synth.SetVoice(info)?;
            (v.clone(), true)
        }
        None => {
            let d = synth.Voice()?;
            (Voice { name: d.DisplayName()?.to_string(), lang: d.Language()?.to_string(), female: false }, false)
        }
    };
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
    let size = stream.Size()? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut wav = vec![0u8; size as usize];
    reader.ReadBytes(&mut wav)?;
    Ok(Spoken { wav: base64::engine::general_purpose::STANDARD.encode(wav), voice: voice.name, lang: voice.lang, matched })
}

/// Transforma o texto em fala (WAV). `lang` é a língua desejada, como "pt-BR".
#[tauri::command]
pub async fn speech_say(text: String, lang: String, voice: Option<String>) -> AppResult<Spoken> {
    let voice = voice.unwrap_or_default();
    let text: String = text.trim().chars().take(MAX_CHARS).collect();
    if text.is_empty() {
        return Err(err("nada para ler"));
    }
    tauri::async_runtime::spawn_blocking(move || say(&text, &lang, &voice).map_err(|e| err(format!("o Windows não conseguiu gerar a voz: {}", e.message()))))
        .await
        .map_err(|e| err(e.to_string()))?
}

#[cfg(test)]
mod tests {
    #[test]
    fn speaks_wav() {
        let s = super::say("Hello from PrunkiE.", "en-US", "").unwrap();
        let wav = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s.wav).unwrap();
        assert!(wav.starts_with(b"RIFF") && wav.len() > 10_000, "{}", wav.len());
        if let Ok(out) = std::env::var("SPEECH_OUT") {
            let text = std::env::var("SPEECH_TEXT").unwrap_or_else(|_| "The order for Friday is ten boxes of lemons and four cases of olive oil.".into());
            let s = super::say(&text, "en-US", "").unwrap();
            std::fs::write(out, base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s.wav).unwrap()).unwrap();
        }
    }
}