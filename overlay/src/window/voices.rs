//! The voices Mike can speak with, for its settings: which there are, whose
//! they sound like, and hearing one. Mike's own program knows them, fetches
//! them and speaks with them. A service can speak for Mike too, with voices of
//! its own.

use std::{
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
};

use olo_kit::{SharedString, tr, words};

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

/// Who else can speak for Mike, as `mike voices services` tells of them.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Service {
    pub name: String,
    pub title: String,
    /// Whose it is, and the provider that has the key.
    pub maker: String,
    pub provider: String,
    pub through: String,
    pub key: bool,
    /// How long it takes to begin, and dollars for a hundred replies.
    pub ms: f32,
    pub hundred: f32,
}

impl Service {
    /// “through OpenRouter”, where it isn't its own provider.
    pub fn way(&self) -> Option<String> {
        (self.through != self.title).then(|| tr!("through {}", self.through))
    }

    /// Who gets what Mike says.
    pub fn who(&self) -> String {
        if self.through == self.maker { self.maker.clone() } else { tr!("{} through {}", self.maker, self.through) }
    }
}

/// All of them; none when Mike can't say.
pub fn services() -> Vec<Service> {
    Command::new(core::program()).args(["voices", "services"]).output().ok().and_then(|out| serde_json::from_slice(&out.stdout).ok()).unwrap_or_default()
}

/// A voice of a service.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Theirs {
    pub id: String,
    pub called: String,
    pub who: String,
    how: String,
    accent: String,
}

/// The words for how voices sound that Mike has in its languages. (What else
/// a service says of one is shown as it says it.)
const HOW: [&str; 22] = [
    "bright", "upbeat", "informative", "firm", "excitable", "youthful", "breezy", "easy-going", "breathy", "clear", "smooth", "gravelly", "soft", "even", "mature", "forward", "friendly", "casual", "gentle", "lively",
    "knowledgeable", "warm",
];
const ACCENTS: [&str; 4] = ["American", "British", "Australian", "Irish"];

impl Theirs {
    /// What the menu says beside its name.
    pub fn about(&self) -> Option<String> {
        let ours = |known: &[&'static str], word: &str| known.iter().find(|k| k.eq_ignore_ascii_case(word)).map_or_else(|| word.to_owned(), |k| words::of(*k).to_string());
        let all: Vec<String> = [ours(&ACCENTS, &self.accent), ours(&HOW, &self.how)].into_iter().filter(|w| !w.is_empty()).collect();
        (!all.is_empty()).then(|| all.join(", "))
    }

    fn group(&self) -> usize {
        ["woman", "man"].iter().position(|w| *w == self.who).unwrap_or(2)
    }
}

/// The voices of a service, as `mike voices of` tells: the women, the men and
/// the others, each by name.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct List {
    pub voices: Vec<Theirs>,
    /// The one it speaks with when none is chosen.
    pub usual: Option<String>,
}

impl List {
    /// The voices `service` has now; none when that can't be known. Off the
    /// UI thread, as it asks the service.
    pub fn of(service: &str) -> List {
        let said = Command::new(core::program()).args(["voices", "of", service]).output().ok();
        said.and_then(|out| serde_json::from_slice::<List>(&out.stdout).ok()).unwrap_or_default().sorted()
    }

    fn sorted(mut self) -> List {
        self.voices.sort_by(|a, b| (a.group(), &a.called).cmp(&(b.group(), &b.called)));
        self
    }

    /// Where the voice called `chosen` in the settings is, else the usual.
    pub fn at(&self, chosen: &str) -> Option<usize> {
        let at = |id: &str| self.voices.iter().position(|v| v.id == id);
        at(chosen).or_else(|| at(self.usual.as_deref()?)).or((!self.voices.is_empty()).then_some(0))
    }

    /// The headings over the women and the men; none when nobody says who is
    /// which.
    pub fn headings(&self) -> Vec<(usize, SharedString)> {
        let first: Vec<usize> = (0..self.voices.len()).filter(|&i| i == 0 || self.voices[i].group() != self.voices[i - 1].group()).collect();
        let called = |i: usize| match self.voices[i].group() {
            0 => tr!("Women"),
            1 => tr!("Men"),
            _ => tr!("Others"),
        };
        if first.len() < 2 { Vec::new() } else { first.into_iter().map(|i| (i, called(i).into())).collect() }
    }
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

    #[test]
    fn a_services_voices_are_in_groups() {
        let list = r#"{"usual": "b", "voices": [{"id": "z", "called": "Zed", "who": "man", "how": "warm"}, {"id": "b", "called": "Bo", "who": "man", "accent": "american", "how": "chill"}, {"id": "i", "called": "Io", "who": "neither"}, {"id": "a", "called": "Ada", "who": "woman"}]}"#;
        let list = serde_json::from_str::<List>(list).unwrap().sorted();
        assert_eq!(list.voices.iter().map(|v| v.called.as_str()).collect::<Vec<_>>(), ["Ada", "Bo", "Zed", "Io"]);
        assert_eq!(list.headings(), [(0, "Women".into()), (1, "Men".into()), (3, "Others".into())]);
        assert_eq!((list.voices[1].about().as_deref(), list.voices[3].about()), (Some("American, chill"), None));
        // The one chosen, and the usual when it is gone.
        assert_eq!((list.at("z"), list.at("default"), list.at("gone"), List::default().at("z")), (Some(2), Some(1), Some(1), None));
        let nobody_says = List { voices: vec![Theirs::default(), Theirs::default()], usual: None };
        assert!(nobody_says.headings().is_empty() && nobody_says.at("default") == Some(0));
    }

    /// (The test in words.rs sees only words that are asked for one by one.)
    #[test]
    fn how_voices_sound_is_translated() {
        let words = include_str!("../words.txt");
        let missing: Vec<_> = HOW.iter().chain(&ACCENTS).filter(|w| !words.contains(&format!("\n\n{w}\nnl: "))).collect();
        assert!(missing.is_empty(), "{missing:?}");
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
