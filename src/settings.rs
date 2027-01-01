//! Mike's settings, in `settings.toml` in Mike's config folder
//! (`MIKE_CONFIG_HOME`, else `XDG_CONFIG_HOME`, else `~/.config`, then
//! `mike/`). Every setting has a default, the file can change any of them,
//! and the environment variables Mike read before there was a file
//! (`MIKE_MODEL` and the others named in [`Settings::slots`]) win over it.
//!
//! A mistake in the file is named by its line and its setting; that setting
//! keeps its default and the rest of the file still counts. `mike settings`
//! prints the settings in effect and where each came from, and never a
//! secret: a token file is shown as its path, and a token written into the
//! file as “[hidden]”.
//!
//! The groups are docs/DESIGN.md's (“Settings”), with `[limits]` and a few
//! settings more for what the environment variables set.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;
use toml::Spanned;
use toml::de::{DeTable, DeValue, ValueDeserializer};

use crate::cost::Prices;
use crate::providers::{self, Given};

/// Mike's config folder: `MIKE_CONFIG_HOME` (so `tools/run-tasks` can send
/// the apps it starts elsewhere), else `XDG_CONFIG_HOME`, else `~/.config`,
/// then `mike`.
pub fn dir() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    var("MIKE_CONFIG_HOME").or_else(|| var("XDG_CONFIG_HOME")).map(PathBuf::from).unwrap_or_else(|| home().join(".config")).join("mike")
}

/// The settings file.
pub fn file() -> PathBuf {
    dir().join("settings.toml")
}

pub(crate) fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

/// The settings, read once: the file, then the environment. The first call
/// tells the person on stderr what was wrong with them.
pub fn get() -> &'static Settings {
    SETTINGS.get_or_init(|| {
        // Tests go by the defaults, whatever the person's own file says.
        if cfg!(test) {
            return Settings::default();
        }
        let s = Settings::load();
        for p in &s.problems {
            eprintln!("mike: {p}");
        }
        s
    })
}

/// Everything Mike can be told, and where each value came from.
#[derive(Debug, Clone)]
pub struct Settings {
    pub listen: Listen,
    pub models: Models,
    pub limits: Limits,
    pub act: Act,
    pub feedback: Feedback,
    /// The person's MCP servers, by the name in `[mcp.servers.NAME]`.
    pub mcp: BTreeMap<String, mike_mcp::ServerConfig>,
    /// What `[providers.NAME]` says, or why Mike can't use it. Who is asked
    /// is for [`providers::operator`] and [`providers::worker`] to say.
    pub providers: BTreeMap<String, Result<Given, String>>,
    pub web: Web,
    pub memory: Memory,
    pub privacy: Privacy,
    pub budget: Budget,
    pub prices: Prices,
    /// Where each setting that isn't a default came from, by its name
    /// (`models.operator`, `prices.claude-opus-5-6.input`).
    pub from: BTreeMap<String, Source>,
    /// What was wrong in the file or the environment. A setting that
    /// couldn't be read stayed as it was.
    pub problems: Vec<Problem>,
    /// The file, whether or not it was there.
    pub file: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Listen {
    /// What begins a command: the key, Mike's name, or anything said. With
    /// the last two the microphone stays open.
    pub to: ListenTo,
    /// The name Mike answers to.
    pub name: String,
    /// The shortcut that starts a command from anywhere, as Olo writes one
    /// (`Alt+Space`, `F5`); empty for none. Mike's window takes it.
    pub key: String,
    /// `enter`: Enter starts a command and Enter ends it. `auto`: Mike
    /// hears when it has ended, the way `end` says.
    pub mode: ListenMode,
    /// How a command ends by itself: `patient`, which waits longer the more
    /// was said, or a rule of the person's own (`sava:0.5:1200`; `mike
    /// endpoint` compares the ways).
    pub end: String,
    /// The PipeWire source to record from; `default` is the system's.
    pub microphone: String,
    /// The languages the person speaks to Mike. With one, speech to text is
    /// told it; with more, it tells them apart itself.
    pub languages: Vec<String>,
    /// Names and words to hear right, besides those on the screen.
    pub vocabulary: Vec<String>,
    /// The speech model that hears: the small one (`quick`), the larger one
    /// (`accurate`), downloaded when it isn't here ([`crate::hearing`]), or the first
    /// of Mike's and Carbon's found.
    pub hears_with: HearsWith,
    /// A speech model file of the person's own, in place of those.
    pub speech_model: Option<PathBuf>,
    /// Threads for speech to text; 0: the fast cores.
    pub threads: u32,
}

#[derive(Debug, Clone)]
pub struct Models {
    /// Who does commands and jobs, by a name of [`crate::providers`]; empty
    /// when none is chosen.
    pub provider: String,
    /// Who does the jobs, when that is another.
    pub worker_provider: String,
    /// The operator: each command, quickly. Empty for the provider's usual
    /// one, as is the worker.
    pub operator: String,
    pub operator_effort: Effort,
    /// Whether the operator thinks. Haiku doesn't unless this says so;
    /// OpenAI's do unless this says no, which Sol doesn't take.
    pub operator_thinking: bool,
    /// The worker: jobs of several steps.
    pub worker: String,
    pub worker_effort: Effort,
    /// The Responses API for a model that isn't Claude's when no provider is
    /// chosen.
    pub responses_url: String,
}

#[derive(Debug, Clone)]
pub struct Limits {
    /// Tool calls the operator may make for one command, not counting done.
    pub command_steps: u32,
    /// Model calls a job may make.
    pub job_calls: u32,
    /// Minutes a job may run.
    pub job_minutes: u32,
}

#[derive(Debug, Clone)]
pub struct Act {
    /// Where Mike acts: its Agent Screen, or the person's window taken
    /// there and given back.
    pub on: ActOn,
    /// The Agent Screen's name.
    pub screen: String,
    /// Apps Mike never reads or acts in.
    pub never_in: Vec<String>,
    /// Apps Mike reads and does nothing in.
    pub look_only: Vec<String>,
    /// What the person wants Mike to keep to, in their own words (“Use
    /// Thunderbird for email”).
    pub instructions: String,
    /// What Mike asks the person about before doing it.
    pub ask_before: Vec<Guarded>,
}

#[derive(Debug, Clone)]
pub struct Feedback {
    pub overlay: Overlay,
    pub sounds: bool,
    pub speech: Speech,
    /// The voice for each language Mike speaks; `default` is Mike's choice.
    pub voice_en: String,
    pub voice_nl: String,
    pub voice_de: String,
    pub voice_fr: String,
    pub voice_es: String,
    pub voice_it: String,
    pub voice_pt: String,
    /// Who speaks for Mike: `here`, this computer, or a service of
    /// [`crate::voices::SERVICES`]; and the voice of each.
    pub voice_from: String,
    pub voice_elevenlabs: String,
    pub voice_gemini: String,
    pub voice_openai: String,
    /// 1 is the voice's own pace.
    pub speech_rate: f64,
    /// The PipeWire sink its voice and its sounds play into; `default` is
    /// the system's.
    pub speaker: String,
}

#[derive(Debug, Clone)]
pub struct Web {
    /// Whether the worker may search the web.
    pub search: bool,
    pub searches_per_job: u32,
}

/// What Mike remembers (docs/MEMORY.md).
#[derive(Debug, Clone)]
pub struct Memory {
    /// Whether Mike keeps what the person tells it to, and goes by it.
    pub told: bool,
    /// The person's name for mails, letters and forms: `account` for the one
    /// in their account, another, or nothing ([`crate::person`]).
    pub name: String,
    /// Whether Mike keeps a diary of what they do together ([`crate::diary`]):
    /// until the person says yes or no it is to be asked.
    pub diary: Diary,
}

#[derive(Debug, Clone)]
pub struct Privacy {
    /// Days the journal keeps its lines.
    pub keep_days: u32,
    /// Whether the journal keeps what tools were asked and answered.
    pub log_contents: bool,
    /// Whether Mike keeps each recording.
    pub keep_audio: bool,
}

/// Dollars Mike may spend on models: a day, a month (both local time) and
/// one job. 0 allows nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    pub day: f64,
    pub month: f64,
    pub job: f64,
}

/// Where a setting's value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    /// The settings file, at this line.
    File(usize),
    /// This environment variable.
    Env(&'static str),
}

/// A mistake in the file or the environment.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// The file's line; none for the environment.
    pub line: Option<usize>,
    /// The environment variable, for the environment.
    pub var: Option<&'static str>,
    /// The setting, as well as it can be told (`budget.day`).
    pub setting: String,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match (self.line, self.var) {
            (Some(line), _) => write!(f, "settings.toml, line {line}: {}: {}", self.setting, self.message),
            (None, Some(var)) => write!(f, "{var} ({}): {}", self.setting, self.message),
            (None, None) => write!(f, "{}: {}", self.setting, self.message),
        }
    }
}

/// A setting that takes one of a few names.
pub trait Named: Copy + PartialEq + 'static {
    const ALL: &'static [(&'static str, Self)];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, v)| *v == self).map_or("", |(n, _)| n)
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
    }
}

macro_rules! named {
    ($t:ident { $($name:literal => $v:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $t { $($v),+ }
        impl Named for $t {
            const ALL: &'static [(&'static str, Self)] = &[$(($name, Self::$v)),+];
        }
    };
}

named!(ListenTo { "key" => Key, "name" => Name, "anything" => Anything });
named!(ListenMode { "enter" => Enter, "auto" => Auto });
named!(HearsWith { "any" => Any, "quick" => Quick, "accurate" => Accurate });
named!(Effort { "low" => Low, "medium" => Medium, "high" => High, "xhigh" => XHigh, "max" => Max });
named!(ActOn { "agent-screen" => AgentScreen, "take-and-give" => TakeAndGive });
named!(Guarded { "send" => Send, "delete" => Delete, "pay" => Pay, "sign-out" => SignOut, "mcp-write" => McpWrite, "shell" => Shell, "name" => Name });
named!(Overlay { "full" => Full, "minimal" => Minimal, "off" => Off });
named!(Diary { "ask" => Ask, "on" => On, "off" => Off });
named!(Speech { "always" => Always, "answers" => Answers, "off" => Off });

/// The languages Mike listens for unless the settings say others: English,
/// Dutch, and Olo's own.
fn usual_languages() -> Vec<String> {
    let mut usual = vec!["en".to_owned(), "nl".to_owned()];
    let olos = crate::retell::olos().0;
    // (Not in a test: what it says would hang on the computer it runs on.)
    if !cfg!(test) && !usual.iter().any(|l| l == olos) {
        usual.push(olos.to_owned());
    }
    usual
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            listen: Listen {
                to: ListenTo::Key,
                name: "Mike".into(),
                key: "Alt+Space".into(),
                mode: ListenMode::Enter,
                end: "patient".into(),
                microphone: "default".into(),
                languages: usual_languages(),
                vocabulary: Vec::new(),
                hears_with: HearsWith::Any,
                speech_model: None,
                threads: 0,
            },
            models: Models {
                provider: String::new(),
                worker_provider: String::new(),
                operator: String::new(),
                operator_effort: Effort::Low,
                operator_thinking: false,
                worker: String::new(),
                worker_effort: Effort::Medium,
                responses_url: crate::providers::TOKEN_MANAGER.into(),
            },
            limits: Limits { command_steps: 20, job_calls: 60, job_minutes: 10 },
            act: Act { on: ActOn::AgentScreen, screen: "mike".into(), never_in: vec!["Passwords".into()], look_only: Vec::new(), instructions: String::new(), ask_before: Guarded::ALL.iter().map(|(_, g)| *g).collect() },
            feedback: Feedback { overlay: Overlay::Full, sounds: true, speech: Speech::Answers, voice_en: "default".into(), voice_nl: "default".into(), voice_de: "default".into(), voice_fr: "default".into(), voice_es: "default".into(), voice_it: "default".into(), voice_pt: "default".into(), voice_from: "here".into(), voice_elevenlabs: "default".into(), voice_gemini: "default".into(), voice_openai: "default".into(), speech_rate: 1.0, speaker: "default".into() },
            mcp: BTreeMap::new(),
            providers: BTreeMap::new(),
            web: Web { search: true, searches_per_job: 10 },
            memory: Memory { told: true, name: crate::person::ACCOUNT.into(), diary: Diary::Ask },
            privacy: Privacy { keep_days: 30, log_contents: false, keep_audio: false },
            budget: Budget { day: 2.0, month: 20.0, job: 0.5 },
            prices: Prices::default(),
            from: BTreeMap::new(),
            problems: Vec::new(),
            file: PathBuf::new(),
        }
    }
}

/// One setting, as the file, the environment and `mike settings` see it.
enum Slot<'a> {
    Text(&'a mut String, fn(&str) -> Result<(), String>),
    Path(&'a mut Option<PathBuf>),
    Words(&'a mut Vec<String>, fn(&str) -> Result<(), String>),
    Flag(&'a mut bool),
    Count(&'a mut u32, u32, u32),
    Number(&'a mut f64, f64, f64),
    One(&'a mut dyn OneOf),
    Many(&'a mut dyn ManyOf),
}

trait OneOf {
    fn set(&mut self, name: &str) -> bool;
    fn current(&self) -> &'static str;
    fn names(&self) -> Vec<&'static str>;
}

impl<T: Named> OneOf for T {
    fn set(&mut self, name: &str) -> bool {
        T::named(name).map(|v| *self = v).is_some()
    }
    fn current(&self) -> &'static str {
        Named::name(*self)
    }
    fn names(&self) -> Vec<&'static str> {
        T::ALL.iter().map(|(n, _)| *n).collect()
    }
}

trait ManyOf {
    fn set(&mut self, names: &[String]) -> Result<(), String>;
    fn current(&self) -> Vec<&'static str>;
}

impl<T: Named> ManyOf for Vec<T> {
    fn set(&mut self, names: &[String]) -> Result<(), String> {
        let all: Vec<&str> = T::ALL.iter().map(|(n, _)| *n).collect();
        let mut chosen = Vec::new();
        for n in names {
            let v = T::named(n).ok_or_else(|| format!("“{n}” isn't {}", or_list(&all)))?;
            if !chosen.contains(&v) {
                chosen.push(v);
            }
        }
        *self = chosen;
        Ok(())
    }
    fn current(&self) -> Vec<&'static str> {
        self.iter().map(|v| v.name()).collect()
    }
}

impl Slot<'_> {
    /// Sets it from the file, or says what was wrong.
    fn set_toml(&mut self, v: &DeValue) -> Result<(), String> {
        match self {
            Slot::Text(t, check) => {
                let s = v.as_str().ok_or_else(|| isnt(v, "text in quotes"))?;
                (*check)(s)?;
                **t = s.to_owned();
            }
            Slot::Path(p) => **p = path(v.as_str().ok_or_else(|| isnt(v, "a path in quotes"))?),
            Slot::Words(w, check) => {
                let words = words(v)?;
                words.iter().try_for_each(|x| (*check)(x))?;
                **w = words;
            }
            Slot::Flag(b) => **b = v.as_bool().ok_or_else(|| isnt(v, "true or false"))?,
            Slot::Count(n, least, most) => {
                let i = v.as_integer().and_then(|i| i64::from_str_radix(i.as_str(), i.radix()).ok()).ok_or_else(|| isnt(v, "a whole number"))?;
                **n = u32::try_from(i).ok().filter(|i| (*least..=*most).contains(i)).ok_or_else(|| format!("{i} isn't from {least} to {most}"))?;
            }
            Slot::Number(x, least, most) => {
                let f = number(v).ok_or_else(|| isnt(v, "a number"))?;
                **x = in_range(f, *least, *most)?;
            }
            Slot::One(o) => {
                let s = v.as_str().ok_or_else(|| isnt(v, "a name in quotes"))?;
                if !o.set(s) {
                    return Err(format!("“{s}” isn't {}", or_list(&o.names())));
                }
            }
            Slot::Many(m) => m.set(&words(v)?)?,
        }
        Ok(())
    }

    /// Sets it from an environment variable, or says what was wrong.
    fn set_env(&mut self, s: &str) -> Result<(), String> {
        let s = s.trim();
        let split = || s.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        match self {
            Slot::Text(t, check) => {
                (*check)(s)?;
                **t = s.to_owned();
            }
            Slot::Path(p) => **p = path(s),
            Slot::Words(w, check) => {
                let words = split();
                words.iter().try_for_each(|x| (*check)(x))?;
                **w = words;
            }
            Slot::Flag(b) => {
                **b = match s.to_ascii_lowercase().as_str() {
                    "on" | "true" | "yes" | "1" => true,
                    "off" | "false" | "no" | "0" => false,
                    _ => return Err(format!("“{s}” isn't on or off")),
                }
            }
            Slot::Count(n, least, most) => {
                let i: u32 = s.parse().map_err(|_| format!("“{s}” isn't a whole number"))?;
                **n = Some(i).filter(|i| (*least..=*most).contains(i)).ok_or_else(|| format!("{i} isn't from {least} to {most}"))?;
            }
            Slot::Number(x, least, most) => **x = in_range(s.parse().map_err(|_| format!("“{s}” isn't a number"))?, *least, *most)?,
            Slot::One(o) => {
                if !o.set(s) {
                    return Err(format!("“{s}” isn't {}", or_list(&o.names())));
                }
            }
            Slot::Many(m) => m.set(&split())?,
        }
        Ok(())
    }

    /// Sets it from what `mike settings set` is given: a list may be in
    /// brackets as the file has it, for names with spaces in them
    /// (`["Ursula Le Guin", "Olo"]`); the rest is as the environment has it.
    fn set_given(&mut self, s: &str) -> Result<(), String> {
        match self {
            Slot::Words(w, check) if s.trim_start().starts_with('[') => {
                let words: Vec<String> = serde_json::from_str(s).map_err(|_| format!("{s} isn't a list, such as [\"Ursula Le Guin\", \"Olo\"]"))?;
                words.iter().try_for_each(|x| (*check)(x))?;
                **w = words;
                Ok(())
            }
            _ => self.set_env(s),
        }
    }

    /// The value, as the settings file would have it.
    fn text(&self) -> String {
        match self {
            Slot::Text(t, _) => quote(t),
            Slot::Path(p) => quote(&p.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
            Slot::Words(w, _) => list(w.iter().map(String::as_str)),
            Slot::Flag(b) => b.to_string(),
            Slot::Count(n, ..) => n.to_string(),
            Slot::Number(x, ..) => number_text(**x),
            Slot::One(o) => quote(o.current()),
            Slot::Many(m) => list(m.current().into_iter()),
        }
    }
}

/// A value as a person would name it in a sentence.
fn found(v: &DeValue) -> String {
    match v {
        DeValue::String(s) => format!("“{s}”"),
        DeValue::Integer(i) => i.to_string(),
        DeValue::Float(x) => x.to_string(),
        DeValue::Boolean(b) => b.to_string(),
        DeValue::Datetime(d) => d.to_string(),
        DeValue::Array(_) => "a list".into(),
        DeValue::Table(_) => "a table".into(),
    }
}

/// “… isn't EXPECTED”, naming what was found.
fn isnt(v: &DeValue, expected: &str) -> String {
    format!("{} isn't {expected}", found(v))
}

fn number(v: &DeValue) -> Option<f64> {
    match v {
        DeValue::Integer(i) => i64::from_str_radix(i.as_str(), i.radix()).ok().map(|i| i as f64),
        DeValue::Float(x) => x.as_str().parse().ok(),
        _ => None,
    }
}

fn in_range(x: f64, least: f64, most: f64) -> Result<f64, String> {
    if x.is_finite() && (least..=most).contains(&x) { Ok(x) } else { Err(format!("{} isn't from {} to {}", number_text(x), number_text(least), number_text(most))) }
}

/// A list of words; one word alone is a list of one.
fn words(v: &DeValue) -> Result<Vec<String>, String> {
    match v {
        DeValue::String(s) => Ok(vec![s.to_string()]),
        DeValue::Array(a) => a.iter().map(|w| w.get_ref().as_str().map(str::to_owned).ok_or_else(|| isnt(w.get_ref(), "a word in quotes"))).collect(),
        _ => Err(isnt(v, "a list of words, such as [\"en\", \"nl\"]")),
    }
}

/// A path as written, with `~/` for the home folder; empty is none.
pub(crate) fn path(s: &str) -> Option<PathBuf> {
    let s = s.trim();
    match s.strip_prefix("~/") {
        _ if s.is_empty() => None,
        Some(rest) => Some(home().join(rest)),
        None => Some(PathBuf::from(s)),
    }
}

pub(crate) fn quote(s: &str) -> String {
    // A JSON string is a TOML basic string.
    serde_json::to_string(s).unwrap_or_default()
}

fn list<'a>(words: impl Iterator<Item = &'a str>) -> String {
    format!("[{}]", words.map(quote).collect::<Vec<_>>().join(", "))
}

/// A value as `text` gives it, for a sentence: a quoted word in “…”.
fn plain(text: String) -> String {
    match text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        Some(word) if !word.contains('"') => format!("“{word}”"),
        _ => text,
    }
}

/// “a, b and c”.
fn and_list(items: &[&str]) -> String {
    joined(items, "and")
}

/// “a, b or c”.
fn or_list(items: &[&str]) -> String {
    joined(items, "or")
}

fn joined(items: &[&str], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

fn number_text(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 { format!("{x:.1}") } else { x.to_string() }
}

/// A key as TOML writes it: bare when it can be.
pub(crate) fn key_text(k: &str) -> String {
    if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { k.to_owned() } else { quote(k) }
}

fn any(_: &str) -> Result<(), String> {
    Ok(())
}

/// Standing instructions go along with every command and job: a page at
/// most.
fn standing(s: &str) -> Result<(), String> {
    if s.chars().count() <= 4000 { Ok(()) } else { Err("they can be 4000 characters at most".into()) }
}

fn not_empty(s: &str) -> Result<(), String> {
    if s.trim().is_empty() { Err("it can't be empty".into()) } else { Ok(()) }
}

fn a_name(s: &str) -> Result<(), String> {
    if s.chars().count() > 100 || s.chars().any(char::is_control) { Err("it is a name on one line, of at most 100 characters".into()) } else { Ok(()) }
}

fn a_voice_from(s: &str) -> Result<(), String> {
    let names: Vec<&str> = ["here"].into_iter().chain(crate::voices::SERVICES.iter().map(|s| s.name)).collect();
    if names.contains(&s) { Ok(()) } else { Err(format!("it is one of {}{}", names.join(", "), suggest(s, names.iter().map(|n| (*n).to_owned())))) }
}

/// A name to answer to: a word or a few, that isn't already something Mike
/// is told (“Stop”) or said before a name (“Hey”).
fn spoken_name(s: &str) -> Result<(), String> {
    let letters = s.split_whitespace().all(|w| w.chars().all(char::is_alphanumeric));
    if s.trim().is_empty() || !letters || s.split_whitespace().count() > 3 {
        Err(format!("“{s}” isn't a name of one to three words"))
    } else if crate::control::control(s).is_some() || crate::open::called(s, s).is_none() {
        Err(format!("“{s}” already means something to Mike"))
    } else {
        Ok(())
    }
}

/// Keys with a `+` between them, or none. Which ones Olo can give is for
/// Olo to say, when the window asks for them.
fn shortcut(s: &str) -> Result<(), String> {
    let keys = s.split('+').all(|k| !k.is_empty() && k.chars().all(char::is_alphanumeric));
    if s.is_empty() || keys { Ok(()) } else { Err(format!("“{s}” isn't a shortcut, such as Alt+Space or F5")) }
}

/// A model's name, or none for the usual one of who is asked.
fn model(s: &str) -> Result<(), String> {
    if s.contains(char::is_whitespace) { Err(format!("“{s}” isn't a model's name, such as claude-haiku-5-5")) } else { Ok(()) }
}

/// A provider's name, or none. (Whether there is one of that name shows once
/// the whole file is read.)
fn provider(s: &str) -> Result<(), String> {
    if s.is_empty() { Ok(()) } else { provider_name(s) }
}

/// A provider's name goes before a colon and is the name of its key's file.
pub(crate) fn provider_name(s: &str) -> Result<(), String> {
    let fits = s.len() <= 32 && s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if fits { Ok(()) } else { Err(format!("“{s}” isn't a provider's name: letters, digits, - and _, 32 at most, such as openai")) }
}

pub(crate) fn url(s: &str) -> Result<(), String> {
    if s.starts_with("http://") || s.starts_with("https://") { Ok(()) } else { Err(format!("“{s}” isn't an http:// or https:// address")) }
}

fn language(s: &str) -> Result<(), String> {
    if (2..=3).contains(&s.len()) && s.chars().all(|c| c.is_ascii_lowercase()) { Ok(()) } else { Err(format!("“{s}” isn't a language's code, such as en or nl")) }
}

fn end_way(s: &str) -> Result<(), String> {
    crate::endpoint::Way::parse(s).map(|_| ())
}

/// Line numbers of places in the file.
struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        Lines { text, starts }
    }

    /// The line, from 1, that byte `at` is on.
    fn of(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at).max(1)
    }

    /// The first and last line of a value.
    fn span(&self, span: std::ops::Range<usize>) -> (usize, usize) {
        (self.of(span.start), self.of(span.end.saturating_sub(1).max(span.start)))
    }

    fn line(&self, n: usize) -> &'a str {
        let start = self.starts.get(n.wrapping_sub(1)).copied().unwrap_or(self.text.len());
        let end = self.starts.get(n).map_or(self.text.len(), |e| e - 1);
        self.text.get(start..end.max(start)).unwrap_or("")
    }

    /// The setting a line sets, as well as its text tells: the table above
    /// it and its key.
    fn setting(&self, n: usize) -> String {
        let text = self.line(n).trim();
        if let Some(header) = text.strip_prefix('[') {
            return header.trim_start_matches('[').split(']').next().unwrap_or("").trim().to_owned();
        }
        let table = (1..n).rev().map(|i| self.line(i).trim()).find(|l| l.starts_with('[')).map(|l| l.trim_matches(|c| c == '[' || c == ']').trim().to_owned());
        let key = text.split_once('=').map(|(k, _)| k.trim().trim_matches(|c| c == '"' || c == '\'').to_owned()).filter(|k| !k.is_empty());
        match (table, key) {
            (Some(t), Some(k)) => format!("{t}.{k}"),
            (None, Some(k)) => k,
            (Some(t), None) => t,
            (None, None) => format!("“{}”", text.chars().take(40).collect::<String>()),
        }
    }
}

/// The field, and the fields there are, in serde's “unknown field `x`,
/// expected one of `a`, `b`”.
fn unknown_field(message: &str) -> Option<(String, Vec<String>)> {
    let (field, rest) = message.strip_prefix("unknown field `")?.split_once('`')?;
    Some((field.to_owned(), rest.split('`').skip(1).step_by(2).map(str::to_owned).collect()))
}

/// The closest of `known` to `name`, as “ (did you mean …?)”.
pub(crate) fn suggest(name: &str, known: impl Iterator<Item = String>) -> String {
    known.map(|k| (strsim::jaro_winkler(name, &k), k)).filter(|(score, _)| *score > 0.85).max_by(|a, b| a.0.total_cmp(&b.0)).map_or(String::new(), |(_, k)| format!(" (did you mean {k}?)"))
}

const GROUPS: [&str; 12] = ["listen", "models", "providers", "limits", "act", "feedback", "mcp", "web", "memory", "privacy", "budget", "prices"];

impl Settings {
    /// The settings from the file and the environment. It never fails:
    /// whatever can't be read keeps its default and is a [`Problem`].
    pub fn load() -> Settings {
        let file = file();
        let (text, problem) = match std::fs::read_to_string(&file) {
            Ok(t) => (Some(t), None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
            Err(e) => (None, Some(e.to_string())),
        };
        let mut s = Settings::read(text.as_deref(), &file, &|k| std::env::var(k).ok());
        if let Some(message) = problem {
            s.problems.insert(0, Problem { line: None, var: None, setting: file.display().to_string(), message: format!("{message}; Mike goes on without the file") });
        }
        s
    }

    /// The defaults, then `text` (the file's contents, if it is there),
    /// then the variables `env` has.
    pub fn read(text: Option<&str>, file: &Path, env: &dyn Fn(&str) -> Option<String>) -> Settings {
        let mut s = Settings { file: file.to_owned(), ..Settings::default() };
        if let Some(text) = text {
            s.read_file(text);
            s.problems.sort_by_key(|p| p.line);
        }
        s.read_env(env);
        s.check_providers();
        if s.act.on == ActOn::TakeAndGive {
            let line = match s.source("act.on") {
                Source::File(line) => Some(line),
                _ => None,
            };
            s.act.on = ActOn::AgentScreen;
            s.from.remove("act.on");
            s.problems.push(Problem { line, var: None, setting: "act.on".into(), message: "take-and-give isn't built yet; it stays \"agent-screen\"".into() });
            s.problems.sort_by_key(|p| p.line);
        }
        s
    }

    /// `text` (the settings file) with setting `name` set to `value`, as an
    /// environment variable or the file would write it; the rest of the file, its
    /// comments too, stays as it is. An error when the value isn't one, or
    /// the file has it in a way only a person can change.
    pub fn changed(text: &str, name: &str, value: &str) -> Result<String, String> {
        let mut scratch = Settings::default();
        let value = {
            let mut slots = scratch.slots();
            let (.., slot) = slots.iter_mut().find(|(n, ..)| *n == name).ok_or_else(|| format!("there is no setting {name}{}", suggest(name, Settings::default().slots().iter().map(|(n, ..)| (*n).to_owned()))))?;
            slot.set_given(value)?;
            slot.text()
        };
        let read = |text: &str| Settings::read(Some(text), Path::new(""), &|_| None);
        if matches!(name, "models.provider" | "models.worker_provider") {
            let chosen: String = serde_json::from_str(&value).unwrap_or_default();
            if !chosen.is_empty() {
                providers::named(&read(text), &chosen).map_err(|t| t.why().to_owned())?;
            }
        }
        let (group, key) = name.rsplit_once('.').ok_or("a setting is GROUP.NAME")?;
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        let line = format!("{key} = {value}");
        match read(text).source(name) {
            Source::File(at) => {
                let old = &lines[at - 1];
                // What follows the value on its line, a comment, stays.
                let comment = old.rfind(" #").filter(|i| !old[*i..].contains('"')).map_or("", |i| old[i..].trim_start());
                lines[at - 1] = if comment.is_empty() { line } else { format!("{line} {comment}") };
            }
            _ => match lines.iter().position(|l| l.trim() == format!("[{group}]")) {
                Some(header) => lines.insert(header + 1, line),
                None => {
                    if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                        lines.push(String::new());
                    }
                    lines.extend([format!("[{group}]"), line]);
                }
            },
        }
        let new = lines.join("\n") + "\n";
        // Read again, it must say this and nothing else must have moved.
        let (mut was, mut is) = (read(text), read(&new));
        let values = |s: &mut Settings| s.slots().into_iter().map(|(n, _, slot)| (n, slot.text())).collect::<Vec<_>>();
        let changed: Vec<_> = values(&mut was).into_iter().zip(values(&mut is)).filter(|((n, a), (_, b))| a != b || *n == name).map(|(_, b)| b).collect();
        if changed == [(name, value)] && is.problems.len() <= was.problems.len() { Ok(new) } else { Err(format!("{name} can't be changed for you in this file; change it by hand")) }
    }

    /// Every setting of the plain groups by its name, as JSON.
    pub fn json(mut self) -> String {
        // (What a value is in TOML it is in JSON, for the kinds there are.)
        let all: Vec<String> = self.slots().into_iter().map(|(name, _, slot)| format!("{}: {}", quote(name), slot.text())).collect();
        format!("{{{}}}", all.join(", "))
    }

    /// Sets `name` to `value` in the person's settings file.
    pub fn set(name: &str, value: &str) -> Result<(), String> {
        let file = std::fs::canonicalize(file()).unwrap_or_else(|_| file());
        let told = |e: std::io::Error| format!("{}: {e}", file.display());
        let text = match std::fs::read_to_string(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            text => text.map_err(told)?,
        };
        let new = Settings::changed(&text, name, value)?;
        put(&file, &new).map_err(told)
    }

    /// Where `name`'s value came from.
    pub fn source(&self, name: &str) -> Source {
        self.from.get(name).copied().unwrap_or(Source::Default)
    }

    /// Every setting of the plain groups: its name, the environment
    /// variable that wins over the file, and where its value is.
    fn slots(&mut self) -> Vec<(&'static str, Option<&'static str>, Slot<'_>)> {
        let Settings { listen: l, models: m, limits: n, act: a, feedback: f, web: w, memory, privacy: p, budget: b, .. } = self;
        vec![
            ("listen.to", None, Slot::One(&mut l.to)),
            ("listen.name", None, Slot::Text(&mut l.name, spoken_name)),
            ("listen.key", None, Slot::Text(&mut l.key, shortcut)),
            ("listen.mode", None, Slot::One(&mut l.mode)),
            ("listen.end", None, Slot::Text(&mut l.end, end_way)),
            ("listen.microphone", None, Slot::Text(&mut l.microphone, not_empty)),
            ("listen.languages", Some("MIKE_LANGUAGE"), Slot::Words(&mut l.languages, language)),
            ("listen.vocabulary", None, Slot::Words(&mut l.vocabulary, any)),
            ("listen.hears_with", None, Slot::One(&mut l.hears_with)),
            ("listen.speech_model", Some("MIKE_STT_MODEL"), Slot::Path(&mut l.speech_model)),
            ("listen.threads", Some("MIKE_THREADS"), Slot::Count(&mut l.threads, 0, 64)),
            ("models.provider", Some("MIKE_PROVIDER"), Slot::Text(&mut m.provider, provider)),
            ("models.worker_provider", None, Slot::Text(&mut m.worker_provider, provider)),
            ("models.operator", Some("MIKE_MODEL"), Slot::Text(&mut m.operator, model)),
            ("models.operator_effort", Some("MIKE_EFFORT"), Slot::One(&mut m.operator_effort)),
            ("models.operator_thinking", Some("MIKE_THINKING"), Slot::Flag(&mut m.operator_thinking)),
            ("models.worker", Some("MIKE_WORKER"), Slot::Text(&mut m.worker, model)),
            ("models.worker_effort", Some("MIKE_WORKER_EFFORT"), Slot::One(&mut m.worker_effort)),
            ("models.responses_url", Some("MIKE_MODEL_BASE"), Slot::Text(&mut m.responses_url, url)),
            ("limits.command_steps", Some("MIKE_MAX_STEPS"), Slot::Count(&mut n.command_steps, 1, 200)),
            ("limits.job_calls", None, Slot::Count(&mut n.job_calls, 1, 1000)),
            ("limits.job_minutes", None, Slot::Count(&mut n.job_minutes, 1, 24 * 60)),
            ("act.on", None, Slot::One(&mut a.on)),
            ("act.screen", Some("MIKE_SCREEN"), Slot::Text(&mut a.screen, not_empty)),
            ("act.never_in", None, Slot::Words(&mut a.never_in, not_empty)),
            ("act.look_only", None, Slot::Words(&mut a.look_only, not_empty)),
            ("act.instructions", None, Slot::Text(&mut a.instructions, standing)),
            ("act.ask_before", None, Slot::Many(&mut a.ask_before)),
            ("feedback.overlay", None, Slot::One(&mut f.overlay)),
            ("feedback.sounds", None, Slot::Flag(&mut f.sounds)),
            ("feedback.speech", None, Slot::One(&mut f.speech)),
            ("feedback.voice_en", None, Slot::Text(&mut f.voice_en, not_empty)),
            ("feedback.voice_nl", None, Slot::Text(&mut f.voice_nl, not_empty)),
            ("feedback.voice_de", None, Slot::Text(&mut f.voice_de, not_empty)),
            ("feedback.voice_fr", None, Slot::Text(&mut f.voice_fr, not_empty)),
            ("feedback.voice_es", None, Slot::Text(&mut f.voice_es, not_empty)),
            ("feedback.voice_it", None, Slot::Text(&mut f.voice_it, not_empty)),
            ("feedback.voice_pt", None, Slot::Text(&mut f.voice_pt, not_empty)),
            ("feedback.voice_from", None, Slot::Text(&mut f.voice_from, a_voice_from)),
            ("feedback.voice_elevenlabs", None, Slot::Text(&mut f.voice_elevenlabs, not_empty)),
            ("feedback.voice_gemini", None, Slot::Text(&mut f.voice_gemini, not_empty)),
            ("feedback.voice_openai", None, Slot::Text(&mut f.voice_openai, not_empty)),
            ("feedback.speech_rate", None, Slot::Number(&mut f.speech_rate, 0.5, 2.0)),
            ("feedback.speaker", None, Slot::Text(&mut f.speaker, not_empty)),
            ("web.search", None, Slot::Flag(&mut w.search)),
            ("web.searches_per_job", None, Slot::Count(&mut w.searches_per_job, 0, 100)),
            ("memory.told", None, Slot::Flag(&mut memory.told)),
            ("memory.name", Some("MIKE_PERSON"), Slot::Text(&mut memory.name, a_name)),
            ("memory.diary", None, Slot::One(&mut memory.diary)),
            ("privacy.keep_days", None, Slot::Count(&mut p.keep_days, 1, 3650)),
            ("privacy.log_contents", None, Slot::Flag(&mut p.log_contents)),
            ("privacy.keep_audio", None, Slot::Flag(&mut p.keep_audio)),
            ("budget.day", None, Slot::Number(&mut b.day, 0.0, 10_000.0)),
            ("budget.month", None, Slot::Number(&mut b.month, 0.0, 100_000.0)),
            ("budget.job", None, Slot::Number(&mut b.job, 0.0, 1_000.0)),
        ]
    }

    fn names(&mut self) -> Vec<String> {
        self.slots().into_iter().map(|(n, ..)| n.to_owned()).collect()
    }

    fn problem(&mut self, line: usize, setting: impl Into<String>, message: impl Into<String>) {
        self.problems.push(Problem { line: Some(line), var: None, setting: setting.into(), message: message.into() });
    }

    fn read_file(&mut self, text: &str) {
        let (doc, errors) = DeTable::parse_recoverable(text);
        let lines = Lines::new(text);
        // A line TOML can't read is named once, and whatever the parser made
        // of it is left alone: its setting keeps its default.
        let mut broken = Vec::new();
        for e in &errors {
            let line = lines.of(e.span().map_or(0, |s| s.start));
            if !broken.contains(&line) {
                broken.push(line);
                self.problem(line, lines.setting(line), e.message().replace('\n', "; "));
            }
        }
        let whole = |span: std::ops::Range<usize>| {
            let (first, last) = lines.span(span);
            !broken.iter().any(|b| (first..=last).contains(b))
        };
        for (key, value) in doc.get_ref() {
            let group: &str = key.get_ref();
            let line = lines.of(key.span().start);
            if !whole(value.span()) && !value.get_ref().is_table() {
                continue;
            }
            match group {
                "mcp" => self.read_mcp(value, &lines, &whole),
                "prices" => self.read_prices(value, &lines, &whole),
                "providers" => self.read_providers(value, &lines, &whole),
                g if GROUPS.contains(&g) => {
                    let Some(table) = value.get_ref().as_table() else {
                        self.problem(line, g, format!("{} isn't a group of settings, which [{g}] starts", found(value.get_ref())));
                        continue;
                    };
                    for (k, v) in table {
                        if whole(v.span()) {
                            self.set_from_file(&format!("{g}.{}", k.get_ref()), v, &lines);
                        }
                    }
                }
                other => {
                    let known = self.names();
                    let hint = match known.iter().find(|n| n.split_once('.').is_some_and(|(_, k)| k == other)) {
                        Some(n) => format!(" (did you mean {n}?)"),
                        None => suggest(other, GROUPS.iter().map(|g| g.to_string())),
                    };
                    self.problem(line, other, format!("no such group or setting{hint}"));
                }
            }
        }
    }

    fn set_from_file(&mut self, name: &str, v: &Spanned<DeValue>, lines: &Lines) {
        let line = lines.of(v.span().start);
        let outcome = {
            let mut slots = self.slots();
            match slots.iter_mut().find(|(n, ..)| *n == name) {
                None => None,
                Some((_, _, slot)) => {
                    let before = plain(slot.text());
                    Some(slot.set_toml(v.get_ref()).map_err(|e| format!("{e}; it stays {before}")))
                }
            }
        };
        match outcome {
            Some(Ok(())) => {
                self.from.insert(name.to_owned(), Source::File(line));
            }
            Some(Err(e)) => self.problem(line, name, e),
            None => {
                let hint = suggest(name, self.names().into_iter());
                self.problem(line, name, format!("no such setting{hint}"));
            }
        }
    }

    fn read_env(&mut self, env: &dyn Fn(&str) -> Option<String>) {
        let mut found = Vec::new();
        for (name, var, mut slot) in self.slots() {
            let Some(var) = var else { continue };
            let Some(value) = env(var).filter(|v| !v.trim().is_empty()) else { continue };
            let before = plain(slot.text());
            found.push(match slot.set_env(&value) {
                Ok(()) => Ok((name.to_owned(), var)),
                Err(e) => Err(Problem { line: None, var: Some(var), setting: name.to_owned(), message: format!("{e}; it stays {before}") }),
            });
        }
        for f in found {
            match f {
                Ok((name, var)) => {
                    self.from.insert(name, Source::Env(var));
                }
                Err(p) => self.problems.push(p),
            }
        }
    }

    /// The MCP servers, as `mike_mcp::Mcp::connect` takes them.
    pub fn mcp_servers(&self) -> Vec<(String, mike_mcp::ServerConfig)> {
        self.mcp.iter().map(|(name, config)| (name.clone(), config.clone())).collect()
    }

    /// `[mcp.servers.NAME]`, each read as mike-mcp's `ServerConfig`. A
    /// server with a mistake in its table is left out, so a misspelled
    /// `refuse` can't let a tool run without asking.
    fn read_mcp(&mut self, v: &Spanned<DeValue>, lines: &Lines, whole: &dyn Fn(std::ops::Range<usize>) -> bool) {
        let line = lines.of(v.span().start);
        let Some(mcp) = v.get_ref().as_table() else {
            return self.problem(line, "mcp", "each MCP server is a table of its own, [mcp.servers.NAME]");
        };
        for (k, servers) in mcp {
            let line = lines.of(k.span().start);
            let Some(servers) = servers.get_ref().as_table().filter(|_| k.get_ref() == "servers") else {
                self.problem(line, format!("mcp.{}", k.get_ref()), "no such setting: each MCP server is a table of its own, [mcp.servers.NAME]");
                continue;
            };
            for (name, server) in servers {
                let setting = format!("mcp.servers.{}", name.get_ref());
                let line = lines.of(name.span().start);
                if !whole(server.span()) {
                    continue;
                }
                let Some(table) = server.get_ref().as_table() else {
                    self.problem(line, setting, "a server is a table: [mcp.servers.NAME], then url or command");
                    continue;
                };
                let config = match mike_mcp::ServerConfig::deserialize(ValueDeserializer::from(server.clone())) {
                    Ok(c) => c,
                    Err(e) => {
                        let at = e.span().map_or(line, |s| lines.of(s.start));
                        let (key, message) = match unknown_field(e.message()) {
                            Some((field, expected)) => (format!("{setting}.{field}"), format!("no such setting{}", suggest(&field, expected.into_iter()))),
                            None => (if at == line { setting } else { lines.setting(at) }, e.message().replace('\n', "; ")),
                        };
                        self.problem(at, key, format!("{message}, so Mike leaves the server out"));
                        continue;
                    }
                };
                if config.url.is_some() == config.command.is_some() {
                    self.problem(line, setting, "a server needs a url (streamable HTTP) or a command (stdio), and not both, so Mike leaves it out");
                    continue;
                }
                for (k, v) in table {
                    self.from.insert(format!("{setting}.{}", k.get_ref()), Source::File(lines.of(v.span().start)));
                }
                self.from.insert(setting, Source::File(line));
                self.mcp.insert(name.get_ref().to_string(), config);
            }
        }
    }

    /// `[providers.NAME]`. One with a mistake in its table stays known as
    /// that, so Mike doesn't ask it at another address or with another key
    /// than the person meant.
    fn read_providers(&mut self, v: &Spanned<DeValue>, lines: &Lines, whole: &dyn Fn(std::ops::Range<usize>) -> bool) {
        let Some(providers) = v.get_ref().as_table() else {
            return self.problem(lines.of(v.span().start), "providers", "each provider is a table of its own, [providers.NAME]");
        };
        for (name, v) in providers {
            let name: &str = name.get_ref();
            let (setting, line) = (format!("providers.{name}"), lines.of(v.span().start));
            let known = providers::known(name).is_some();
            let read = match v.get_ref().as_table() {
                _ if !whole(v.span()) => Err((line, setting.clone(), "it has a line that can't be read".to_owned())),
                None => Err((line, setting.clone(), "a provider is a table: [providers.NAME], then url".into())),
                Some(_) if name == "claude" => Err((line, setting.clone(), "Claude has no settings here: its key goes in the file anthropic-key beside this one".into())),
                Some(_) => Given::deserialize(ValueDeserializer::from(v.clone()))
                    .map_err(|e| {
                        let at = e.span().map_or(line, |s| lines.of(s.start));
                        match unknown_field(e.message()) {
                            Some((field, expected)) => (at, format!("{setting}.{field}"), format!("no such setting{}", suggest(&field, expected.into_iter()))),
                            None => (at, if at == line { setting.clone() } else { lines.setting(at) }, e.message().replace('\n', "; ")),
                        }
                    })
                    .and_then(|given| {
                        let fits = provider_name(name).and_then(|()| match &given.url {
                            Some(address) => url(address),
                            None if known => Ok(()),
                            None => Err("a provider of your own needs a url".into()),
                        });
                        fits.map(|()| given).map_err(|e| (line, setting.clone(), e))
                    }),
            };
            let read = read.map_err(|(at, key, message)| {
                self.problem(at, key, format!("{message}, so Mike doesn't ask it"));
                message
            });
            if read.is_ok() {
                for (k, v) in v.get_ref().as_table().into_iter().flatten() {
                    self.from.insert(format!("{setting}.{}", k.get_ref()), Source::File(lines.of(v.span().start)));
                }
            }
            self.providers.insert(name.to_owned(), read);
        }
    }

    /// Names a chosen provider that isn't there.
    fn check_providers(&mut self) {
        for (setting, name) in [("models.provider", self.models.provider.clone()), ("models.worker_provider", self.models.worker_provider.clone())] {
            // (One with a mistake in its table is named by that already.)
            if name.is_empty() || matches!(self.providers.get(&name), Some(Err(_))) {
                continue;
            }
            if let Err(t) = providers::named(self, &name) {
                let (line, var) = match self.source(setting) {
                    Source::File(line) => (Some(line), None),
                    Source::Env(var) => (None, Some(var)),
                    Source::Default => (None, None),
                };
                self.problems.push(Problem { line, var, setting: setting.into(), message: format!("{}, so Mike asks no one", t.why()) });
            }
        }
    }

    /// `[prices]`: `web_search`, and a table for each model. A model Mike
    /// knows can change any of its prices; a new one needs all four.
    fn read_prices(&mut self, v: &Spanned<DeValue>, lines: &Lines, whole: &dyn Fn(std::ops::Range<usize>) -> bool) {
        let Some(prices) = v.get_ref().as_table() else {
            return self.problem(lines.of(v.span().start), "prices", "prices are a table: [prices], then [prices.MODEL]");
        };
        for (key, v) in prices {
            let key: &str = key.get_ref();
            let line = lines.of(v.span().start);
            if !whole(v.span()) {
                continue;
            }
            if key == "web_search" {
                match number(v.get_ref()).ok_or_else(|| isnt(v.get_ref(), "a number of dollars")).and_then(|x| in_range(x, 0.0, 10.0)) {
                    Ok(x) => {
                        self.prices.web_search = x;
                        self.from.insert("prices.web_search".into(), Source::File(line));
                    }
                    Err(e) => self.problem(line, "prices.web_search", format!("{e}; it stays {}", number_text(self.prices.web_search))),
                }
                continue;
            }
            let setting = format!("prices.{key}");
            let Some(fields) = v.get_ref().as_table() else {
                self.problem(line, setting, format!("a model's prices are a table: [prices.{}] with input, output, cache_read and cache_write", key_text(key)));
                continue;
            };
            let known = self.prices.models.get(key).copied();
            let mut price = known.unwrap_or_default();
            let mut given = Vec::new();
            for (f, fv) in fields {
                let f: &str = f.get_ref();
                let at = lines.of(fv.span().start);
                let place = match f {
                    "input" => &mut price.input,
                    "output" => &mut price.output,
                    "cache_read" => &mut price.cache_read,
                    "cache_write" => &mut price.cache_write,
                    "web_search" => {
                        self.problem(at, format!("{setting}.{f}"), "a web search costs the same with every model: set web_search under [prices]");
                        continue;
                    }
                    _ => {
                        let hint = suggest(f, ["input", "output", "cache_read", "cache_write"].iter().map(|s| s.to_string()));
                        self.problem(at, format!("{setting}.{f}"), format!("no such price{hint}"));
                        continue;
                    }
                };
                let before = *place;
                match number(fv.get_ref()).ok_or_else(|| isnt(fv.get_ref(), "dollars per million tokens")).and_then(|x| in_range(x, 0.0, 1000.0)) {
                    Ok(x) => {
                        *place = x;
                        given.push((f, at));
                    }
                    Err(e) => self.problem(at, format!("{setting}.{f}"), format!("{e}; it stays {}", number_text(before))),
                }
            }
            if known.is_none() && given.len() < 4 {
                let missing: Vec<&str> = ["input", "output", "cache_read", "cache_write"].into_iter().filter(|f| !given.iter().any(|(g, _)| g == f)).collect();
                let dearest = self.prices.of(key).0.to_owned();
                self.problem(line, setting, format!("a model Mike has no price for needs all four prices; without {}, it is counted at {dearest}'s", and_list(&missing)));
                continue;
            }
            self.prices.models.insert(key.to_owned(), price);
            for (f, at) in given {
                self.from.insert(format!("prices.{key}.{f}"), Source::File(at));
            }
        }
    }

    /// The settings in effect, as a settings file: each with where it came
    /// from, and what was wrong at the top. No secret is shown.
    pub fn show(&self, env: &dyn Fn(&str) -> Option<String>) -> String {
        let mut out = String::new();
        let there = if self.file.is_file() { "" } else { ", which isn't there yet" };
        let _ = writeln!(out, "# Mike's settings in effect: the defaults, then {}{there}, then\n# the environment. Each says where it came from.", self.file.display());
        if !self.problems.is_empty() {
            let _ = writeln!(out, "#\n# Problems, each setting left as it was:");
            for p in &self.problems {
                let _ = writeln!(out, "#   {p}");
            }
        }
        let entry = |out: &mut String, setting: String, source: String| {
            let _ = writeln!(out, "{setting:<44} # {source}");
        };
        let describe = |s: Source| match s {
            Source::Default => "default".to_owned(),
            Source::File(line) => format!("settings.toml, line {line}"),
            Source::Env(var) => var.to_owned(),
        };
        let mut copy = self.clone();
        // A model that isn't named is the usual one of who does the work.
        let m = &self.models;
        let jobs = if m.worker_provider.is_empty() { &m.provider } else { &m.worker_provider };
        for (setting, who, model) in [("models.operator", &m.provider, &mut copy.models.operator), ("models.worker", jobs, &mut copy.models.worker)] {
            if model.is_empty() {
                let who = if who.is_empty() { "claude" } else { who };
                let usual = providers::known(who).and_then(|k| if setting == "models.worker" { k.worker } else { k.operator });
                *model = usual.unwrap_or_default().to_owned();
            }
        }
        let mut group = "";
        for (name, _, slot) in copy.slots() {
            let (g, key) = name.split_once('.').unwrap_or(("", name));
            if g != group {
                let _ = writeln!(out, "\n[{g}]");
                group = g;
            }
            let text = slot.text();
            let note = match (name, text.as_str()) {
                ("listen.hears_with", "\"any\"") => ": the first speech model found",
                ("listen.speech_model", "\"\"") => ": none of your own",
                ("listen.threads", "0") => ": the fast cores",
                ("models.provider", "\"\"") => ": none chosen, so Claude where there is a key for it",
                ("models.worker_provider", "\"\"") => ": the same",
                ("models.operator", "\"\"") => ": this provider has no usual one, so name one",
                ("models.worker", "\"\"") => ": this provider does no jobs with Mike",
                _ => "",
            };
            entry(&mut out, format!("{key} = {text}"), format!("{}{note}", describe(self.source(name))));
        }
        if self.mcp.is_empty() {
            let _ = writeln!(out, "\n# No MCP servers: each is [mcp.servers.NAME] with a url or a command.");
        }
        for (name, config) in &self.mcp {
            let _ = writeln!(out, "\n[mcp.servers.{}]", key_text(name));
            // As mike-mcp shows it: the values of `env` and an address's
            // query hidden.
            let table = match toml::Value::try_from(config) {
                Ok(toml::Value::Table(t)) => t,
                _ => toml::Table::new(),
            };
            for (k, v) in &table {
                let note = if k.ends_with("_file") { " (a path; what is in it isn't shown)" } else { "" };
                entry(&mut out, format!("{} = {}", key_text(k), shown(k, v)), format!("{}{note}", describe(self.source(&format!("mcp.servers.{name}.{k}")))));
            }
        }
        for (name, given) in &self.providers {
            let Ok(given) = given else { continue };
            let _ = writeln!(out, "\n[providers.{}]", key_text(name));
            let mut line = |k: &str, v: String| entry(&mut out, format!("{k} = {v}"), describe(self.source(&format!("providers.{name}.{k}"))));
            if let Some(url) = &given.url {
                line("url", shown("url", &toml::Value::String(url.clone())));
            }
            if let Some(file) = &given.key_file {
                line("key_file", quote(&file.to_string_lossy()));
            }
            if let Some(free) = given.free {
                line("free", free.to_string());
            }
        }
        let _ = writeln!(out, "\n[prices]");
        entry(&mut out, format!("web_search = {}", number_text(self.prices.web_search)), describe(self.source("prices.web_search")));
        for (model, p) in &self.prices.models {
            let _ = writeln!(out, "\n[prices.{}]", key_text(model));
            for (k, x) in [("input", p.input), ("output", p.output), ("cache_read", p.cache_read), ("cache_write", p.cache_write)] {
                entry(&mut out, format!("{k} = {}", number_text(x)), describe(self.source(&format!("prices.{model}.{k}"))));
            }
        }
        let _ = writeln!(
            out,
            "\n# Credentials, never shown (`mike providers` has them all):\n#   Claude: {}\n#   models.responses_url: {}",
            self.claude_credential(env),
            match env("MIKE_MODEL_KEY") {
                Some(k) if !k.trim().is_empty() => "MIKE_MODEL_KEY in the environment",
                _ => "none of Mike's own (Olo's Token Manager adds one)",
            }
        );
        out
    }

    /// Where Mike's way to reach Claude comes from, as `claude.rs` looks for
    /// it: never the credential itself.
    pub(crate) fn claude_credential(&self, env: &dyn Fn(&str) -> Option<String>) -> String {
        if let Some(k) = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE"].into_iter().find(|k| env(k).is_some_and(|v| !v.is_empty())) {
            return format!("{k} in the environment");
        }
        let key = self.file.with_file_name("anthropic-key");
        match std::fs::metadata(&key) {
            Ok(m) if m.permissions().mode() & 0o077 != 0 => format!("{}, which others can read: chmod 600 it", key.display()),
            Ok(_) => format!("{} (only you can read it)", key.display()),
            Err(_) if crate::claude::signed_in() => "an `ant auth login` sign-in".into(),
            Err(_) => "none".into(),
        }
    }
}

/// Writes `text` to `file` whole or not at all: beside it, then put in its
/// place, with the permissions it had. A new one only the person can read.
pub(crate) fn put(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut beside = file.as_os_str().to_owned();
    beside.push(format!(".{}", std::process::id()));
    let mut new = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&beside)?;
    new.write_all(text.as_bytes())?;
    if let Ok(m) = std::fs::metadata(file) {
        new.set_permissions(m.permissions())?;
    }
    std::fs::rename(&beside, file)
}

/// A value of an MCP server's table as `mike settings` shows it: secrets,
/// by their name or their look, hidden, as are the values of `env` and an
/// address's query, as mike-mcp hides them.
fn shown(key: &str, v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) if secret_name(key) || key == "env" || hide(s, &[]) != s.as_str() => quote(HIDDEN),
        toml::Value::String(s) if s.contains("://") && s.contains('?') => quote(&format!("{}?{HIDDEN}", s.split('?').next().unwrap_or(""))),
        toml::Value::String(s) => quote(s),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(x) => number_text(*x),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Datetime(d) => d.to_string(),
        // In a command's arguments, the word after `--token` and the like.
        toml::Value::Array(a) => {
            let flag = |x: Option<&toml::Value>| x.and_then(toml::Value::as_str).is_some_and(|f| f.starts_with('-') && secret_name(f.trim_start_matches('-')));
            let words: Vec<String> = a.iter().enumerate().map(|(i, x)| if flag(i.checked_sub(1).and_then(|j| a.get(j))) { quote(HIDDEN) } else { shown(key, x) }).collect();
            format!("[{}]", words.join(", "))
        }
        toml::Value::Table(t) => {
            let shown_as = |k: &str| if key == "env" { "env" } else { k }.to_owned();
            format!("{{ {} }}", t.iter().map(|(k, x)| format!("{} = {}", key_text(k), shown(&shown_as(k), x))).collect::<Vec<_>>().join(", "))
        }
    }
}

/// What a hidden secret is written as, as mike-mcp writes it.
pub const HIDDEN: &str = "[hidden]";

/// Whether a setting's name says it holds a secret. A file's name, a path
/// or an address holds none.
pub fn secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if ["_file", "_path", "_url", "_dir"].iter().any(|s| n.ends_with(s)) || matches!(n.as_str(), "url" | "oauth" | "command") {
        return false;
    }
    ["token", "key", "secret", "password", "passwd", "auth", "bearer", "cookie", "credential"].iter().any(|w| n.contains(w))
}

/// How keys and tokens begin, for those Mike doesn't hold itself.
const SECRET_STARTS: [&str; 17] = ["sk-", "sk_", "ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "xapp-", "AKIA", "ASIA", "AIza", "ya29.", "eyJ", "hf_"];

/// `text` with every key and token in it replaced by “[hidden]”: the
/// secrets Mike holds ([`held_secrets`]), anything after `Bearer ` or
/// `Basic `, a password in an address, and anything that begins as keys
/// and tokens do (`sk-ant-…`, `ghp_…`, a JWT) and is long enough to be one.
pub fn hide_secrets(text: &str) -> Cow<'_, str> {
    hide(text, held_secrets())
}

/// [`hide_secrets`], with the secrets held given.
pub fn hide<'a>(text: &'a str, held: &[String]) -> Cow<'a, str> {
    let mut out = Cow::Borrowed(text);
    for s in held.iter().filter(|s| s.len() >= 8) {
        if out.contains(s.as_str()) {
            out = Cow::Owned(out.replace(s.as_str(), HIDDEN));
        }
    }
    let token = |c: char| c.is_ascii_alphanumeric() || "-_.+/=".contains(c);
    let mut kept = String::with_capacity(out.len());
    let mut changed = false;
    let mut rest: &str = &out;
    while let Some(start) = rest.find(token) {
        let (before, from) = rest.split_at(start);
        let len = from.find(|c: char| !token(c)).unwrap_or(from.len());
        let (run, after) = from.split_at(len);
        kept.push_str(before);
        let ends_with = |w: &str| kept.get(kept.len().saturating_sub(w.len())..).is_some_and(|t| t.eq_ignore_ascii_case(w));
        let after_scheme = (ends_with("bearer ") || ends_with("basic ")) && run.len() >= 8;
        // `scheme://user:password@host`: the password.
        let word = kept.rsplit(|c: char| c.is_whitespace() || c == '"' || c == '\'').next().unwrap_or("");
        let password = kept.ends_with(':') && after.starts_with('@') && word.split_once("://").is_some_and(|(_, user)| !user.contains(['/', '@']));
        let looks = run.len() >= 20 && SECRET_STARTS.iter().any(|p| run.starts_with(p));
        if after_scheme || password || looks {
            kept.push_str(HIDDEN);
            changed = true;
        } else {
            kept.push_str(run);
        }
        rest = after;
    }
    kept.push_str(rest);
    if changed { Cow::Owned(kept) } else { out }
}

/// The secret in `file`, which only its owner may read. The error names the
/// file, never what is in it.
pub(crate) fn secret(file: &Path) -> Result<String, String> {
    let wrong = |e: std::io::Error| format!("{}: {e}", file.display());
    if std::fs::metadata(file).map_err(wrong)?.permissions().mode() & 0o077 != 0 {
        return Err(format!("{} can be read by others; `chmod 600` it first", file.display()));
    }
    let text = std::fs::read_to_string(file).map_err(wrong)?;
    match text.trim() {
        "" => Err(format!("{} is empty", file.display())),
        text => Ok(text.to_owned()),
    }
}

/// The secrets Mike holds, read once: its keys in the environment, the files
/// with the Anthropic key and the other providers', the MCP servers' token
/// files and the variables the settings give their programs.
pub fn held_secrets() -> &'static [String] {
    static HELD: OnceLock<Vec<String>> = OnceLock::new();
    HELD.get_or_init(|| {
        let (vars, mut files) = providers::may_hold_keys(get());
        let mut held: Vec<String> = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"].into_iter().chain(vars).filter_map(|k| std::env::var(k).ok()).map(|v| v.trim().to_owned()).collect();
        files.push(dir().join("anthropic-key"));
        let servers = &get().mcp;
        files.extend(servers.values().filter_map(|c| path(&c.token_file.as_ref()?.to_string_lossy())));
        held.extend(servers.values().flat_map(|c| c.env.values().cloned()));
        for f in files {
            // A token file is small; anything bigger isn't one.
            if std::fs::metadata(&f).is_ok_and(|m| m.is_file() && m.len() < 16_384)
                && let Ok(text) = std::fs::read_to_string(&f)
            {
                held.extend(text.lines().map(|l| l.trim().to_owned()));
            }
        }
        held.retain(|s| s.len() >= 8);
        held
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::Price;

    fn env(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    /// Mike waits for the key unless told otherwise, and a name it couldn't
    /// tell from something else it is told isn't taken.
    #[test]
    fn when_mike_listens() {
        let read = |text: &str| Settings::read(Some(text), Path::new("/x/settings.toml"), &env(&[]));
        let s = read("");
        assert_eq!((s.listen.to, s.listen.name.as_str()), (ListenTo::Key, "Mike"));
        let s = read("[listen]\nto = \"name\"\nname = \"Miss Robin\"\n");
        assert_eq!((s.listen.to, s.listen.name.as_str(), s.problems.len()), (ListenTo::Name, "Miss Robin", 0));
        for wrong in ["", "Hey", "Stop", "Mike!", "one two three four"] {
            let s = read(&format!("[listen]\nname = \"{wrong}\"\n"));
            assert_eq!((s.listen.name.as_str(), s.problems.len()), ("Mike", 1), "{wrong}");
        }
        let s = read("[listen]\nto = \"everyone\"\n");
        assert_eq!((s.listen.to, s.problems.len()), (ListenTo::Key, 1));
    }

    /// The window changes a setting: the person's comments, their other
    /// settings and their servers stay as they wrote them.
    #[test]
    fn a_setting_changed_leaves_the_rest_of_the_file() {
        let text = "# Mine.\n[listen]\nname = \"Robin\" # as at home\n\n[mcp.servers.wiki]\nurl = \"http://127.0.0.1:1/mcp\"\n";
        let set = |t: &str, n: &str, v: &str| Settings::changed(t, n, v);
        assert_eq!(set(text, "listen.name", "Miss Robin").unwrap(), text.replace("\"Robin\"", "\"Miss Robin\""));
        assert_eq!(set(text, "listen.key", "F5").unwrap(), text.replace("[listen]\n", "[listen]\nkey = \"F5\"\n"));
        assert_eq!(set(text, "listen.key", "").unwrap(), text.replace("[listen]\n", "[listen]\nkey = \"\"\n"));
        assert_eq!(set(text, "budget.day", "5").unwrap(), format!("{text}\n[budget]\nday = 5.0\n"));
        assert_eq!(set("", "feedback.sounds", "off").unwrap(), "[feedback]\nsounds = false\n");
        for (name, wrong) in [("listen.to", "everyone"), ("listen.mood", "x"), ("budget.day", "lots"), ("listen.key", "Alt + Space")] {
            assert!(set(text, name, wrong).is_err(), "{name} {wrong}");
        }
        // Names with spaces in them, in brackets; without, each word is one.
        let one = "[listen]\nvocabulary = [\"Olo\"] # names\n";
        assert_eq!(set(one, "listen.vocabulary", r#"["Ursula Le Guin", "Zoë"]"#).unwrap(), "[listen]\nvocabulary = [\"Ursula Le Guin\", \"Zoë\"] # names\n");
        assert_eq!(set(one, "act.never_in", "[]").unwrap(), format!("{one}\n[act]\nnever_in = []\n"));
        assert_eq!(set("", "listen.languages", "en nl").unwrap(), "[listen]\nlanguages = [\"en\", \"nl\"]\n");
        assert!(set(one, "listen.vocabulary", "[Ursula]").is_err() && set(one, "act.never_in", r#"[""]"#).is_err());
        // A list over several lines is the person's to change.
        assert!(set("[listen]\nvocabulary = [\n  \"Olo\",\n]\n", "listen.vocabulary", "Mike").is_err());
    }

    /// A person sets the model in the file and later runs Mike with
    /// MIKE_MODEL for one session: the variable wins, and `mike settings`
    /// says so, while the file's other settings still count.
    #[test]
    fn an_environment_variable_beats_the_file() {
        let text = "[models]\noperator = \"claude-opus-5-6\"\noperator_effort = \"high\"\n";
        let s = Settings::read(Some(text), Path::new("/x/settings.toml"), &env(&[("MIKE_MODEL", "claude-sonnet-5-6"), ("MIKE_MAX_STEPS", "lots")]));
        assert_eq!(s.models.operator, "claude-sonnet-5-6");
        assert_eq!(s.source("models.operator"), Source::Env("MIKE_MODEL"));
        assert_eq!((s.models.operator_effort, s.source("models.operator_effort")), (Effort::High, Source::File(3)));
        // A variable Mike can't read is named, and the setting stays.
        assert_eq!(s.limits.command_steps, 20);
        assert!(s.problems.iter().any(|p| p.var == Some("MIKE_MAX_STEPS") && p.to_string().contains("“lots”")), "{:?}", s.problems);
        let shown = s.show(&env(&[]));
        assert!(shown.lines().any(|l| l.starts_with("operator = \"claude-sonnet-5-6\"") && l.ends_with("# MIKE_MODEL")), "{shown}");
    }

    /// A typo, a word where a number goes and a line TOML can't read: each
    /// is named by its line and setting and keeps its default, and the rest
    /// of the file still counts. A typo in an MCP server's table leaves
    /// that server out.
    #[test]
    fn a_bad_line_names_itself_and_the_rest_loads() {
        let text = "\
[listen]
mode = \"auto\"
mood = \"enter\"

[budget]
day = \"lots\"
month = 50

[feedback]
speech = \"always
sounds = false

[prices.claude-haiku-5-5]
input = 0.2

[mcp.servers.wiki]
url = \"http://127.0.0.1:7486/mcp\"
refuze = [\"wiki-page-delete\"]

[mcp.servers.notes]
command = \"notes-mcp\"
";
        let s = Settings::read(Some(text), Path::new("/x/settings.toml"), &env(&[]));
        let named = |line: usize, setting: &str| s.problems.iter().any(|p| p.line == Some(line) && p.setting == setting);
        assert!(named(3, "listen.mood"), "{:?}", s.problems);
        assert!(s.problems.iter().any(|p| p.line == Some(3) && p.message.contains("listen.mode")), "a typo should suggest the setting: {:?}", s.problems);
        assert!(named(6, "budget.day"), "{:?}", s.problems);
        assert!(named(10, "feedback.speech"), "{:?}", s.problems);
        assert_eq!(s.budget.day, 2.0, "a bad value keeps its default");
        assert_eq!(s.feedback.speech, Speech::Answers);
        assert_eq!((s.listen.mode, s.budget.month, s.feedback.sounds), (ListenMode::Auto, 50.0, false), "the good settings around them count: {:?}", s.problems);
        assert_eq!(s.prices.of("claude-haiku-5-5").1, Price { input: 0.2, output: 0.5, cache_read: 0.01, cache_write: 0.125 });
        assert_eq!(s.source("budget.month"), Source::File(7));
        // A misspelled `refuse` leaves its server out rather than letting
        // the tool run without asking.
        assert!(s.problems.iter().any(|p| p.line == Some(18) && p.setting == "mcp.servers.wiki.refuze" && p.message.contains("refuse?")), "{:?}", s.problems);
        assert_eq!(s.mcp_servers().into_iter().map(|(name, _)| name).collect::<Vec<_>>(), ["notes"]);
    }

    /// `mike settings` may be pasted into an issue or shown on a shared
    /// screen: a token written into the file, a key in the environment and a
    /// key that reaches any text Mike writes are hidden; a token file shows
    /// as its path.
    #[test]
    fn a_secret_never_prints() {
        let text = "\
[mcp.servers.wiki]
url = \"http://127.0.0.1:8787/mcp?key=wiki-0123456789abcdef\"
token_file = \"/home/someone/.config/mike/wiki-token\"

[mcp.servers.notes]
command = \"notes-mcp\"
args = [\"--stdio\", \"--token\", \"notes-0123456789\"]
env = { NOTES_HOME = \"zzz-9876543210-zzz\" }

[mcp.servers.fabric]
url = \"https://example.com/mcp\"
token = \"fab-SECRET-0123456789\"
";
        let vars = env(&[("ANTHROPIC_API_KEY", "sk-ant-api03-ENV-0123456789abcdef"), ("MIKE_MODEL_KEY", "codex-key-0123456789")]);
        let s = Settings::read(Some(text), Path::new("/x/settings.toml"), &vars);
        let shown = s.show(&vars);
        for secret in ["wiki-0123456789abcdef", "notes-0123456789", "zzz-9876543210-zzz", "fab-SECRET-0123456789", "sk-ant-api03-ENV", "codex-key-0123456789"] {
            assert!(!shown.contains(secret), "{secret} printed:\n{shown}");
        }
        assert!(shown.contains("token_file = \"/home/someone/.config/mike/wiki-token\""), "{shown}");
        assert!(shown.contains("ANTHROPIC_API_KEY in the environment") && shown.contains("MIKE_MODEL_KEY in the environment"), "{shown}");
        assert!(shown.contains("[mcp.servers.notes]") && shown.contains("NOTES_HOME = \"[hidden]\""), "{shown}");
        // A token written into a server's table is named, with the setting
        // it belongs in, and its server is left out.
        let named = s.problems.iter().find(|p| p.setting == "mcp.servers.fabric.token" && p.line == Some(12));
        assert!(named.is_some_and(|p| p.message.contains("token_file")), "{:?}", s.problems);
        assert!(!s.mcp.contains_key("fabric"));
        // The same goes for anything written to the journal.
        let line = r#"{"error":"401 for sk-ant-api03-AbCdEfGhIjKlMnOpQrStUv at https://bob:hunter22@example.com/x, held fab-SECRET-0123456789"}"#;
        let hidden = hide(line, &["fab-SECRET-0123456789".into()]);
        assert!(!hidden.contains("sk-ant-api03") && !hidden.contains("hunter22") && !hidden.contains("fab-SECRET"), "{hidden}");
        assert!(hidden.contains("https://bob:[hidden]@example.com/x"), "{hidden}");
    }
}
