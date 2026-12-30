//! The voices Mike can speak with, for its settings: which there are, whose
//! they sound like, and hearing one. Mike's own program knows them, fetches
//! them and speaks with them.

use std::{
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

use olo_kit::{SharedString, tr};

use crate::core;

/// The slowest and the fastest the settings offer; 1 is a voice's normal pace.
pub const SPEEDS: std::ops::RangeInclusive<f32> = 0.7..=1.5;

/// A voice, as `mike voices json` tells of it.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Voice {
    pub name: String,
    pub lang: String,
    pub called: String,
    pub who: String,
    pub country: String,
    pub bytes: u64,
    pub here: bool,
    pub default: bool,
}

impl Voice {
    /// How much there is to fetch.
    pub fn size(&self) -> String {
        format!("{} MB", self.bytes / 1_000_000)
    }

    /// What the menu says beside its name.
    pub fn about(&self) -> String {
        let who = match self.who.as_str() {
            "woman" => tr!("woman"),
            "man" => tr!("man"),
            _ => tr!("neither man nor woman"),
        };
        if self.here { who.to_string() } else { format!("{who}, {}", self.size()) }
    }

    fn country(&self) -> SharedString {
        match self.country.as_str() {
            "United States" => tr!("United States").into(),
            "United Kingdom" => tr!("United Kingdom").into(),
            "Ireland" => tr!("Ireland").into(),
            "Netherlands" => tr!("Netherlands").into(),
            "Belgium" => tr!("Belgium").into(),
            other => other.to_owned().into(),
        }
    }
}

/// All of them; none when Mike can't say.
pub fn read() -> Vec<Voice> {
    Command::new(core::program()).args(["voices", "json"]).output().ok().and_then(|out| serde_json::from_slice(&out.stdout).ok()).unwrap_or_default()
}

/// The voice of `all` that speaks `lang`: the one called `chosen` in the
/// settings, else Mike's own choice.
pub fn speaking<'a>(all: &'a [Voice], lang: &str, chosen: &str) -> Option<&'a Voice> {
    let of = || all.iter().filter(|v| v.lang == lang);
    of().find(|v| v.name == chosen).or_else(|| of().find(|v| v.default))
}

/// The countries' names over a language's voices, each with the first voice
/// under it; none when they are all from one.
pub fn countries(of: &[&Voice]) -> Vec<(usize, SharedString)> {
    let first: Vec<usize> = (0..of.len()).filter(|&i| i == 0 || of[i].country != of[i - 1].country).collect();
    if first.len() < 2 { Vec::new() } else { first.into_iter().map(|i| (i, of[i].country())).collect() }
}

/// Mike's program, speaking with a voice to be heard; it stops when this goes.
#[derive(Clone, Default)]
pub struct Trial(Arc<Mutex<Option<Child>>>);

impl Trial {
    /// Fetches `voice`; back when it is here. Off the UI thread.
    pub fn fetch(&self, voice: &Voice) -> Result<(), String> {
        self.run(&["fetch", &voice.name])
    }

    /// Has `voice` say something at `speed` through `speaker`; back when it
    /// has. Off the UI thread.
    pub fn hear(&self, voice: &Voice, speed: f32, speaker: &str) -> Result<(), String> {
        self.run(&["try", &voice.name, &format!("{speed:.1}"), speaker])
    }

    /// Runs `mike voices …` to its end, or until it is stopped.
    fn run(&self, words: &[&str]) -> Result<(), String> {
        let mut child = Command::new(core::program())
            .arg("voices")
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| tr!("{} can’t be started: {}.", "Mike", e))?;
        let why = child.stderr.take();
        *self.0.lock().unwrap() = Some(child);
        // (Its end closes this, whoever ended it.)
        let why = why.map(std::io::read_to_string).and_then(Result::ok).unwrap_or_default();
        let Some(mut child) = self.0.lock().unwrap().take() else { return Err(String::new()) };
        if child.wait().is_ok_and(|s| s.success()) { Ok(()) } else { Err(why.trim().trim_start_matches("mike: ").to_owned()) }
    }

    /// Stops it, if it speaks or fetches.
    pub fn stop(&self) {
        if let Some(mut child) = self.0.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(name: &str, lang: &str, country: &str, default: bool) -> Voice {
        Voice { name: name.into(), lang: lang.into(), country: country.into(), default, ..Voice::default() }
    }

    /// The person's choice, else Mike's; a voice of another language is none.
    #[test]
    fn a_language_speaks_with_the_voice_chosen_for_it() {
        let all = [voice("mike", "en", "United States", true), voice("cori", "en", "United Kingdom", false), voice("pim", "nl", "Netherlands", false), voice("ronnie", "nl", "Netherlands", true)];
        let name = |lang, chosen| speaking(&all, lang, chosen).map(|v| v.name.as_str());
        assert_eq!(name("en", "cori"), Some("cori"));
        assert_eq!(name("en", "default"), Some("mike"));
        assert_eq!(name("nl", "cori"), Some("ronnie"));
        assert_eq!(name("ja", "default"), None);
        assert_eq!(countries(&all[..2].iter().collect::<Vec<_>>()).len(), 2);
        assert!(countries(&all[2..].iter().collect::<Vec<_>>()).is_empty());
    }
}
