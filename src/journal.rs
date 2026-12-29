//! Every command, one JSON line each in `$XDG_STATE_HOME/hark/commands.jsonl`:
//! what was said, which path took it, what was done and how long each part
//! took. The misses are what tell how much the fast path covers.

use std::io::Write;
use std::path::PathBuf;

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Entry {
    /// Seconds since 1970.
    pub at: u64,
    pub said: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// "fast", "model", "none" (nothing matched and no model), "refused".
    pub path: String,
    pub actions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Sound in, speech to text, reading the screen, deciding, acting.
    pub ms: Timings,
    /// The model path's model, each of its calls' time to an answer, what
    /// the model said at the end, and the tokens it read and wrote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub model_ms: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_said: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<crate::brain::Tokens>,
    /// Everything, from the end of speech (or the text given) to the end.
    pub ms_total: u64,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Timings {
    pub sound: u64,
    pub hear: u64,
    pub read: u64,
    pub decide: u64,
    pub act: u64,
    /// From the end of speech (or the text given) to the first action done.
    pub to_first_action: u64,
}

fn path() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    state.join("hark/commands.jsonl")
}

/// Adds `entry`; a journal that can't be written never stops a command.
pub fn add(mut entry: Entry) {
    entry.at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let p = path();
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    if let (Ok(mut f), Ok(line)) = (std::fs::OpenOptions::new().create(true).append(true).open(&p), serde_json::to_string(&entry)) {
        let _ = writeln!(f, "{line}");
    }
}
