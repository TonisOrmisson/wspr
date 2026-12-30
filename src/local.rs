//! TinyASR uses the same 16 kHz mono WAV for dictation and tray retries.
use crate::packs::{self, Pack};
use crate::{audio, history, platform, update};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;
use tinyasr::{Files, Models, Transcription};

const VAD: Pack = Pack {
    name: "silero_vad.onnx.gz",
    size: 1936861,
    sha256: "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
};

pub fn missing_bytes(lang: &str) -> Option<u64> {
    let dir = platform::data_dir().join("models");
    Some(
        [packs::pack(lang)?, &VAD]
            .iter()
            .filter(|p| !dir.join(p.name).metadata().is_ok_and(|m| m.len() == p.size))
            .map(|p| p.size)
            .sum(),
    )
}

fn download(pack: &Pack) -> Result<Vec<u8>, String> {
    let url = format!(
        "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{}/models/{}",
        packs::REVISION,
        pack.name
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .build()
        .into();
    let mut response = agent
        .get(&url)
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|e| format!("Model download failed: {e}"))?;
    response
        .body_mut()
        .with_config()
        .limit(pack.size)
        .read_to_vec()
        .map_err(|e| format!("Model download failed: {e}"))
}

fn unpack(dir: &Path, pack: &Pack, install: bool) -> Result<Vec<u8>, String> {
    let path = dir.join(pack.name);
    let valid = |b: &[u8]| b.len() as u64 == pack.size && update::sha256_matches(b, pack.sha256);
    let bytes = match std::fs::read(&path) {
        Ok(b) if valid(&b) => b,
        _ if install => {
            let b = download(pack)?;
            if !valid(&b) {
                return Err(format!("Checksum mismatch for {}", pack.name));
            }
            history::write_atomic(&path, &b).map_err(|e| format!("Could not save model: {e}"))?;
            b
        }
        _ => {
            return Err(format!(
                "Missing or corrupt {}. Save TinyASR settings to download it again",
                pack.name
            ));
        }
    };
    let mut data = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice())
        .read_to_end(&mut data)
        .map_err(|e| format!("Could not unpack {}: {e}", pack.name))?;
    Ok(data)
}

#[derive(Default)]
pub struct Engine {
    models: OnceLock<Models>,
}

impl Engine {
    // Each saved configuration has its own engine. Only saving can use the network.
    pub fn prepare(lang: &str) -> Result<Self, String> {
        // A closed form can still be downloading to the same temporary file.
        static INSTALL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = INSTALL
            .lock()
            .map_err(|_| "Restart wspr to retry installation")?;
        let engine = Self::default();
        engine.load(lang, true)?;
        Ok(engine)
    }

    fn load(&self, lang: &str, install: bool) -> Result<&Models, String> {
        let pack = packs::pack(lang).ok_or("Choose a TinyASR language")?;
        if let Some(models) = self.models.get() {
            return Ok(models);
        }
        let dir = platform::data_dir().join("models");
        if install {
            std::fs::create_dir_all(&dir).map_err(|e| format!("Model directory: {e}"))?;
        }
        let mut models = Models::load(Files {
            asr: &unpack(&dir, pack, install)?,
            vad: &unpack(&dir, &VAD, install)?,
        })?;
        Transcription::new(&models, lang, tinyasr::DEFAULT_BEAM)?;
        models.set_threads(4);
        Ok(self.models.get_or_init(|| models))
    }

    pub fn transcribe(&self, lang: &str, wav: &[u8]) -> Result<String, String> {
        let data = pcm(wav)?;
        let models = self.load(lang, false)?;
        let mut decoder = Transcription::new(models, lang, tinyasr::DEFAULT_BEAM)?;
        let mut text = String::new();
        let mut chunks = data.chunks(2 * audio::TARGET_RATE as usize).peekable();
        while let Some(chunk) = chunks.next() {
            let samples: Vec<_> = chunk
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b) as f32 / 32768.0)
                .collect();
            decoder.push(&samples);
            if chunks.peek().is_none() {
                decoder.finish();
            }
            for word in decoder.by_ref().flatten() {
                if !word.join && !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&word.text);
            }
        }
        Ok(text)
    }
}

fn pcm(wav: &[u8]) -> Result<&[u8], String> {
    let header = audio::wav(&[], audio::TARGET_RATE);
    if wav.len() <= 44
        || !wav.len().is_multiple_of(2)
        || wav[..4] != header[..4]
        || wav[8..40] != header[8..40]
        || wav[40..44] != ((wav.len() - 44) as u32).to_le_bytes()
        || wav[4..8] != ((wav.len() - 8) as u32).to_le_bytes()
    {
        return Err("Invalid wspr recording".into());
    }
    Ok(&wav[44..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accept_complete_wspr_audio() {
        let mut wav = audio::wav(&[1, -2], audio::TARGET_RATE);
        assert_eq!(pcm(&wav).unwrap(), [1, 0, 254, 255]);
        wav.truncate(46);
        assert!(pcm(&wav).is_err());
        assert!(pcm(&audio::wav(&[1], 48000)).is_err());
        assert!(pcm(&[]).is_err());
    }

    #[test]
    fn offline_rejects_bad_cache_without_replacing_it() {
        let dir = std::env::temp_dir().join(format!("wspr-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pack = Pack {
            name: "test.gz",
            size: 3,
            sha256: VAD.sha256,
        };
        let path = dir.join(pack.name);
        assert!(unpack(&dir, &pack, false).is_err());
        std::fs::write(&path, b"bad").unwrap();
        assert!(unpack(&dir, &pack, false).is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"bad");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
