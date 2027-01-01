//! Speech to text on this computer, with transcribe.cpp and a model Carbon
//! already keeps (Cohere Transcribe 2, Dutch and English among its
//! languages), or one named by `MIKE_STT_MODEL`. The model is loaded once
//! and warmed up, so the first command is as fast as the rest.

use std::path::{Path, PathBuf};
use std::time::Instant;

use transcribe_cpp::{Error, Feature, Model, RunOptions, Session, SessionOptions};

/// The models Mike looks for, fastest first: its own folder, then Carbon's.
const MODELS: &[&str] = &["cohere-transcribe-2.0-nano-Q8_0.gguf", "parakeet-ultra-Q8_0.gguf", "cohere-transcribe-2.0-Q8_0.gguf", "cohere-transcribe-2.0-Q4_K_M.gguf"];

pub struct Ear {
    session: Session,
    options: RunOptions,
    pub model: PathBuf,
    pub threads: i32,
    /// Whether the model takes a list of words to listen for.
    pub takes_words: bool,
    /// Its languages and whether it streams, for the person.
    pub about: String,
    /// How long loading took, and the warm-up run after it.
    pub ms_load: u64,
    pub ms_warm: u64,
}

/// What was said.
#[derive(Debug, Clone)]
pub struct Heard {
    pub text: String,
    pub language: Option<String>,
    /// How long the model took for it.
    pub ms: u64,
}

/// Where models are looked for: Mike's folder, then Carbon's.
pub fn model_folders() -> [PathBuf; 2] {
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    [data.join("mike/models"), data.join("carbon/models")]
}

/// Whether this processor has what the speech engine is built for
/// (.cargo/config.toml). On an older one the first step of a model would end
/// the process, without a word about why.
fn able() -> bool {
    #[cfg(target_arch = "x86_64")]
    return is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c") && is_x86_feature_detected!("bmi2");
    #[cfg(target_arch = "aarch64")]
    return std::arch::is_aarch64_feature_detected!("dotprod") && std::arch::is_aarch64_feature_detected!("fp16");
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    true
}

impl Ear {
    /// The model the settings name (`listen.speech_model`, or
    /// `MIKE_STT_MODEL`), else the one they choose (`listen.hears_with`), else
    /// the first of [`MODELS`] found.
    pub fn find_model() -> Result<PathBuf, String> {
        if let Some(p) = &crate::settings::get().listen.speech_model {
            return Ok(p.clone());
        }
        if let Some(p) = crate::hearing::chosen() {
            return Ok(p);
        }
        let dirs = model_folders();
        MODELS
            .iter()
            .flat_map(|m| dirs.iter().map(move |d| d.join(m)))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("no speech model: put one of {} in {}, or set MIKE_STT_MODEL", MODELS.join(", "), dirs[0].display()))
    }

    pub fn load(path: &Path) -> Result<Ear, String> {
        if !able() {
            return Err("this computer's processor is too old for Mike's speech model".into());
        }
        transcribe_cpp::disable_logging();
        let start = Instant::now();
        let model = Model::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let threads = fast_cores();
        let session = model.session_with(&SessionOptions { n_threads: threads, ..Default::default() }).map_err(|e| e.to_string())?;
        let ms_load = start.elapsed().as_millis() as u64;
        let takes_words = model.supports(Feature::Vocabulary);
        let caps = model.capabilities().map_err(|e| e.to_string())?;
        // Auto-detection settles on one language per run; a person who
        // speaks only Dutch to Mike says so once (`listen.languages = ["nl"]`
        // or `MIKE_LANGUAGE=nl`). With several, the model tells them apart.
        let languages = &crate::settings::get().listen.languages;
        let language = if languages.len() == 1 { languages.first().cloned() } else { None };
        let about = format!("{} languages, streaming {}", caps.languages.len(), if caps.supports_streaming { "yes" } else { "no" });
        let options = RunOptions { language, ..Default::default() };
        let mut ear = Ear { session, options, model: path.to_owned(), threads, takes_words, about, ms_load, ms_warm: 0 };
        // The first run allocates its buffers: do it now, on a second of
        // quiet noise, rather than on the person's first command.
        let start = Instant::now();
        let noise: Vec<f32> = (0..16_000u32).map(|i| ((i.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 - 0.5) * 0.002).collect();
        let _ = ear.hear(&noise);
        ear.ms_warm = start.elapsed().as_millis() as u64;
        Ok(ear)
    }

    /// Names on the screen (menu labels, buttons, apps) as hints, for a
    /// model that takes them (Parakeet Ultra). Others would only log a
    /// warning, so they aren't given any. The person's own
    /// (`listen.vocabulary`) come first.
    pub fn vocabulary(&mut self, words: Vec<String>) {
        if self.takes_words {
            self.options.vocabulary = crate::settings::get().listen.vocabulary.iter().cloned().chain(words).collect();
        }
    }

    pub fn hear(&mut self, sound: &[f32]) -> Result<Heard, String> {
        let start = Instant::now();
        let found = match self.session.run(sound, &self.options) {
            Ok(t) => t,
            Err(Error::OutputTruncated { partial, .. } | Error::OutputRepetition { partial, .. }) => partial.map(|p| *p).unwrap_or_default(),
            Err(Error::InputTooShort(_)) => Default::default(),
            Err(e) => return Err(e.to_string()),
        };
        Ok(Heard { text: found.text.trim().to_owned(), language: found.language, ms: start.elapsed().as_millis() as u64 })
    }
}

/// The fast cores, as Carbon counts them: with the slow ones in, every
/// step waits for the slowest thread.
fn fast_cores() -> i32 {
    // `listen.threads` (or `MIKE_THREADS`); 0 is the fast cores.
    let set = crate::settings::get().listen.threads;
    if set > 0 {
        return set.min(64) as i32;
    }
    let all = std::thread::available_parallelism().map_or(4, |n| n.get());
    let speed = |i: usize| std::fs::read_to_string(format!("/sys/devices/system/cpu/cpu{i}/cpu_capacity")).ok().and_then(|s| s.trim().parse::<u32>().ok());
    let speeds: Vec<u32> = (0..all).filter_map(speed).collect();
    let top = speeds.iter().max().copied().unwrap_or(0);
    let fast = speeds.iter().filter(|s| **s * 10 >= top * 8).count();
    (if fast == 0 { all } else { fast }).clamp(1, 16) as i32
}
