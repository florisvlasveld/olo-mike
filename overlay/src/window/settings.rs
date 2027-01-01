//! Mike's settings, for the person who doesn't want to write a file: how it
//! listens and speaks, whom it asks, what it may do, the services it can use
//! and what it may spend, a tab each. They stay in Mike's settings file, which `mike settings` reads and changes
//! (the rest of it, the person's own words too, is left as it was).

use olo_kit::tr;
use std::{collections::HashMap, process::Command};

use olo_kit::{
    ClickEvent, Child, Cx, Element, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement, SharedString, Styled as _, View, WindowOptions, div, metrics as m,
    px,
    menu::DetailText,
    widgets::{
        Button, CheckBox, LinkButton, MenuField, RadioButton, Slider, StatusBar, StringView, TabView, TextControl, TextField, TextFieldEvent, button_width, inline_error, inline_warning, text_field,
    },
};

use olo_system::audio;

use crate::memory;
use crate::{
    core, corrections,
    hearing::{self, Hearing},
    hub::hub,
    keys, models, services,
    voices::{self, SPEEDS, Service, Trial, Voice},
};

/// Mike's settings as it reads them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(HashMap<String, serde_json::Value>);

impl Values {
    pub fn read() -> Result<Values, String> {
        let mike = core::program();
        let out = Command::new(&mike).args(["settings", "json"]).output().map_err(|e| tr!("{} can’t be started: {}.", mike.display(), e))?;
        serde_json::from_slice(&out.stdout).map(Values).map_err(|_| tr!("Mike’s settings can’t be read. {}", String::from_utf8_lossy(&out.stderr).trim()))
    }

    /// Setting `name` as text; empty when there is none.
    pub fn text(&self, name: &str) -> String {
        match self.0.get(name) {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => String::new(),
        }
    }

    pub fn on(&self, name: &str) -> bool {
        self.0.get(name).and_then(serde_json::Value::as_bool).unwrap_or(false)
    }

    /// The words of a setting that is a list.
    fn words(&self, name: &str) -> Vec<String> {
        self.0.get(name).and_then(serde_json::Value::as_array).map(|a| a.iter().filter_map(|w| w.as_str().map(str::to_owned)).collect()).unwrap_or_default()
    }
}

/// Sets one of them in the person's settings file.
pub fn set(name: &str, value: &str) -> Result<(), String> {
    let out = Command::new(core::program()).args(["settings", "set", name, value]).output().map_err(|e| tr!("{} can’t be started: {}.", "Mike", e))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("mike: ").to_owned()) }
}

const DIVIDER: f32 = 130.0;
/// The room a language to choose has: three beside each other.
const LANGUAGE: f32 = 100.0;
/// The room the language of a voice has beside the voice.
const VOICE_LANGUAGE: f32 = 110.0;
/// The shortcut Mike has unless another is chosen.
const DEFAULT_KEY: &str = "Alt+Space";
/// What is said aloud, as the settings write it and as the menu does.
const SPEECH: [(&str, &str); 3] = [("answers", "Answers only"), ("always", "Everything it does"), ("off", "Nothing")];
const OVERLAY: [(&str, &str); 3] = [("full", "Everything it hears and does"), ("minimal", "Only what it asks"), ("off", "Nothing")];

/// The languages commands work in, as the settings write them and as each
/// calls itself.
const LANGUAGES: [(&str, &str); 10] = [
    ("en", "English"),
    ("nl", "Nederlands"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("zh", "中文"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];
/// The languages Mike has voices for, and the setting that names each one's.
const VOICES: [(&str, &str); 7] = [
    ("en", "feedback.voice_en"),
    ("nl", "feedback.voice_nl"),
    ("de", "feedback.voice_de"),
    ("fr", "feedback.voice_fr"),
    ("es", "feedback.voice_es"),
    ("it", "feedback.voice_it"),
    ("pt", "feedback.voice_pt"),
];
/// The services that can speak for Mike, and the setting that names the voice
/// of each.
const THEIRS: [(&str, &str); 3] = [("elevenlabs", "feedback.voice_elevenlabs"), ("gemini", "feedback.voice_gemini"), ("openai", "feedback.voice_openai")];
/// Who speaks for Mike when that is this computer (`feedback.voice_from`).
const HERE: &str = "here";
/// Where the comparison of who speaks has its columns.
const COLUMNS: [f32; 3] = [250.0, 120.0, 144.0];
/// What Mike can ask about before it does it (`act.ask_before`).
const ASKS: [(&str, &str); 7] = [
    ("send", "Sending something"),
    ("delete", "Deleting"),
    ("pay", "Paying or ordering"),
    ("sign-out", "Signing out"),
    ("shell", "Commands in a terminal that can’t be undone"),
    ("mcp-write", "Changes in connected services"),
    ("name", "A name it may have heard wrong"),
];
/// The budgets: the setting, its field's name, its label, and what is said
/// under it.
const BUDGETS: [(&str, &str, &str, &str); 3] = [
    ("budget.day", "Budget a day, in dollars", "A day: $", "What Mike’s model calls may cost a day. At 0 it asks no model."),
    ("budget.month", "Budget a month, in dollars", "A month: $", "The same for a month. Whichever is spent first counts."),
    ("budget.job", "Budget for a job, in dollars", "A job: $", "Work of several steps stops here. While it runs you can say “you can spend a dollar”."),
];

const TABS: [&str; 7] = ["Listening", "Words", "Speaking", "Models", "Permissions", "Services", "Budget"];
const LISTENING: usize = 0;
const WORDS: usize = 1;
const MODELS: usize = 3;
const SERVICES: usize = 5;
const BUDGET: usize = 6;

/// How often to look how far a speech model is.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(1);

/// The names in a field, with commas between them, each once.
fn names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in text.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
    }
    names
}

/// `speaks` with `code` in it or not, in the order of [`LANGUAGES`]; what is
/// none of these, from the file, stays behind them.
fn with(speaks: &[String], code: &str, on: bool) -> Vec<String> {
    let has = |c: &str| if c == code { on } else { speaks.iter().any(|s| s == c) };
    let others = speaks.iter().filter(|s| !LANGUAGES.iter().any(|(c, _)| c == s)).cloned();
    LANGUAGES.iter().filter(|(c, _)| has(c)).map(|(c, _)| (*c).to_owned()).chain(others).collect()
}

/// The sound devices to choose from for one of Mike's settings: what the
/// setting would say, and what the menu does. Olo's own choice is first,
/// named; one that was chosen and isn't connected is last. Of each device it
/// gets the name, what to show, and whether Olo uses it.
fn devices(all: &[(&str, &str, bool)], chosen: &str) -> Vec<(String, String)> {
    let olo = all.iter().find(|(.., olos)| *olos).map_or(tr!("Same as Olo").to_owned(), |(_, shown, _)| tr!("Same as Olo ({})", shown));
    let mut choices = vec![(SAME.to_owned(), olo)];
    choices.extend(all.iter().map(|(name, shown, _)| ((*name).to_owned(), (*shown).to_owned())));
    if !choices.iter().any(|(name, _)| name == chosen) {
        let what = if chosen.starts_with("bluez_") { tr!("Bluetooth device") } else { chosen };
        choices.push((chosen.to_owned(), tr!("{}, not connected", what)));
    }
    choices
}

/// What [`devices`] goes by.
fn known(all: &[audio::Device]) -> Vec<(&str, &str, bool)> {
    all.iter().map(|d| (d.name.as_str(), d.description.as_str(), d.is_default)).collect()
}

/// What the settings call the device Olo uses.
const SAME: &str = "default";

#[derive(Clone)]
pub enum Msg {
    /// The sound devices there are now; none when Olo's sound can't be asked.
    Devices(Option<audio::Devices>),
    /// The speech models there are, and how far one is that is downloaded; to
    /// be asked again, and no longer downloaded.
    Hearing(Hearing),
    LookAtHearing,
    StopHearing,
    StoppedHearing(Result<(), String>),
    /// Mike, started again, goes on downloading it.
    FetchHearing,
    /// The voices there are.
    Voices(Vec<Voice>),
    /// Who else can speak for Mike; to be asked again, as a key came or went.
    Services(Vec<Service>),
    Keys,
    /// Who speaks for Mike, by name; and the voices that one has.
    From(String),
    Theirs(String, voices::List),
    /// A key for who is to speak.
    Key(String),
    /// Hear the voice that is shown, or stop it.
    Listen,
    /// It is here now, or can't be fetched: its name, and why.
    Fetched(String, Result<(), String>),
    /// It has said it, or can't: its name, and why.
    Heard(String, Result<(), String>),
    Record,
    /// The keys pressed, and whether Mike can have them.
    Recorded(Option<(String, bool)>),
    Default,
    Tab(usize),
    /// The tab Models, and the window for a key there: for whom, if that is
    /// known.
    Models(Option<Option<String>>),
    /// The tab Words, at this one.
    Words(String),
    Save,
    Saved(Result<(), String>),
    Close,
}

pub struct Dialog {
    was: Values,
    ends_was: bool,
    tab: usize,
    key: String,
    recording: bool,
    name: Child<TextField>,
    /// The languages the person speaks; with none, any of them.
    speaks: Vec<String>,
    /// The speech models, and the one chosen here.
    hearing: Hearing,
    hears: Option<String>,
    /// Names to hear right, and apps to stay out of, with commas between.
    never_in: Child<TextField>,
    /// Apps it only looks in, and what it should always keep to.
    look_only: Child<TextField>,
    /// Which of [`ASKS`] it asks about.
    asks: [bool; ASKS.len()],
    /// Whom Mike asks: that goes with Save, their keys don't.
    models: Child<models::Models>,
    /// The MCP servers, changed at once and not with Save.
    services: Child<services::Services>,
    /// The words Mike should know: changed at once too.
    corrections: Child<corrections::Corrections>,
    /// The amounts of [`BUDGETS`].
    budgets: [Child<TextField>; BUDGETS.len()],
    ends: bool,
    speech: usize,
    /// The devices there are, and those chosen, as the settings name them.
    there: audio::Devices,
    microphone: String,
    speaker: String,
    /// The voices there are, the language whose voice is shown, and the
    /// voices chosen here, by language.
    voices: Vec<Voice>,
    voice_of: String,
    chosen: HashMap<String, String>,
    /// Who speaks: [`HERE`], or one of the services; their voices as far as
    /// they were asked for, and the voices chosen here.
    from: String,
    who: Vec<Service>,
    theirs: HashMap<String, voices::List>,
    picked: HashMap<String, String>,
    speed: f32,
    trial: Trial,
    /// The voice being heard, or fetched to be.
    trying: Option<Voice>,
    overlay: usize,
    sounds: bool,
    keep: bool,
    saving: bool,
    error: Option<String>,
    /// The keyboard, before the person goes to a field: for Escape.
    focus: FocusHandle,
}

pub fn options() -> WindowOptions {
    // As tall as the tab that shows: the kit follows that up, and down only for
    // a window nobody makes larger.
    WindowOptions { fixed: true, ..WindowOptions::new("Mike Settings", models::WIDTH + 2.0 * (m::WINDOW_INSET + m::SPACING) + 46.0, 260.0).dialog() }
}

fn index_of(choices: &[(&str, &str)], value: &str) -> usize {
    choices.iter().position(|(v, _)| *v == value).unwrap_or(0)
}

impl Dialog {
    pub fn new(cx: &mut Cx<Dialog>) -> Dialog {
        let was = hub().values();
        let ends = hub().feed().ready.as_ref().is_none_or(|r| r.ends_by_itself);
        let name = text_field(cx, |f| f.name("Name").max_len(40).no_controls().with_text(was.text("listen.name")));
        let never_in = text_field(cx, |f| f.name("Apps Mike stays out of").max_len(4000).no_controls().with_text(was.words("act.never_in").join(", ")));
        let look_only = text_field(cx, |f| f.name("Apps Mike only looks in").max_len(4000).no_controls().with_text(was.words("act.look_only").join(", ")));
        let budgets = BUDGETS.map(|(setting, name, ..)| text_field(cx, |f| f.name(name).max_len(8).no_controls().with_text(money(&was.text(setting)))));
        let ask_before = was.words("act.ask_before");
        for field in [&name, &never_in, &look_only].into_iter().chain(&budgets) {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| {
                if matches!(e, TextFieldEvent::Entered) {
                    cx.send(Msg::Save);
                }
            });
        }
        let save = cx.messenger();
        let models = cx.new_view(|cx| models::Models::new(&was, save, cx));
        cx.work(|| audio::devices().ok(), Msg::Devices);
        cx.work(hearing::read, Msg::Hearing);
        cx.work(voices::read, Msg::Voices);
        cx.work(voices::services, Msg::Services);
        let from = Some(was.text("feedback.voice_from")).filter(|f| !f.is_empty()).unwrap_or_else(|| HERE.into());
        if from != HERE {
            cx.send(Msg::From(from.clone()));
        }
        let device = |name: &str| Some(was.text(name)).filter(|d| !d.is_empty()).unwrap_or_else(|| SAME.into());
        Dialog {
            there: audio::Devices::default(),
            microphone: device("listen.microphone"),
            speaker: device("feedback.speaker"),
            voices: Vec::new(),
            voice_of: olo_kit::words::current().code.get(..2).unwrap_or("en").to_owned(),
            chosen: HashMap::new(),
            from,
            who: Vec::new(),
            theirs: HashMap::new(),
            picked: HashMap::new(),
            speed: was.text("feedback.speech_rate").parse().unwrap_or(1.0),
            trial: Trial::default(),
            trying: None,
            key: was.text("listen.key"),
            recording: false,
            tab: LISTENING,
            name,
            speaks: was.words("listen.languages"),
            hearing: Hearing::default(),
            hears: None,
            never_in,
            look_only,
            models,
            services: cx.new_view(|_| services::Services::new()),
            corrections: cx.new_view(corrections::Corrections::new),
            asks: ASKS.map(|(what, _)| ask_before.iter().any(|a| a == what)),
            budgets,
            ends,
            ends_was: ends,
            speech: index_of(&SPEECH, &was.text("feedback.speech")),
            overlay: index_of(&OVERLAY, &was.text("feedback.overlay")),
            sounds: was.on("feedback.sounds"),
            keep: was.on("privacy.keep_audio"),
            saving: false,
            error: None,
            focus: FocusHandle::new(),
            was,
        }
    }

    /// What differs from the settings as they were; else what is wrong, and
    /// the tab it is on.
    fn changes(&self, cx: &Cx<Self>) -> Result<Vec<(&'static str, String)>, (usize, String)> {
        let name = self.name.read(cx).text().trim().to_owned();
        if name.is_empty() {
            return Err((LISTENING, tr!("Mike needs a name to answer to.").into()));
        }
        let mut changes: Vec<(&'static str, String)> = vec![
            ("listen.key", self.key.clone()),
            ("listen.name", name),
            ("listen.microphone", self.microphone.clone()),
            ("feedback.speaker", self.speaker.clone()),
            ("feedback.speech", SPEECH[self.speech].0.into()),
            ("feedback.voice_from", self.from.clone()),
            ("feedback.overlay", OVERLAY[self.overlay].0.into()),
            ("feedback.sounds", self.sounds.to_string()),
            ("privacy.keep_audio", self.keep.to_string()),
        ];
        changes.retain(|(name, value)| self.was.text(name) != *value);
        if let Some(name) = self.hears.as_ref().filter(|n| *n != self.hears_saved()) {
            // (A file of their own goes before these two.)
            changes.extend([("listen.hears_with", name.clone()), ("listen.speech_model", String::new())].into_iter().filter(|(s, v)| self.was.text(s) != *v));
        }
        for (lang, setting) in VOICES {
            if let Some(name) = self.chosen.get(lang).filter(|n| **n != self.was.text(setting)) {
                changes.push((setting, name.clone()));
            }
        }
        for (who, voice) in &self.picked {
            let setting = THEIRS.iter().find(|(name, _)| name == who).map(|(_, setting)| *setting);
            changes.extend(setting.filter(|s| self.was.text(s) != *voice).map(|s| (s, voice.clone())));
        }
        // (A speed from the file that the slider hasn't is left as it is.)
        if self.was.text("feedback.speech_rate").parse::<f32>().is_ok_and(|was| (was - self.speed).abs() > 0.01) {
            changes.push(("feedback.speech_rate", format!("{:.1}", self.speed)));
        }
        if self.was.words("listen.languages") != self.speaks {
            changes.push(("listen.languages", self.speaks.join(" ")));
        }
        for (setting, field) in [("act.never_in", &self.never_in), ("act.look_only", &self.look_only)] {
            let (now, was) = (names(field.read(cx).text()), self.was.words(setting));
            // (A name with a comma in it, from the file, is left as it is
            // until the field is changed.)
            if now != names(&was.join(", ")) {
                changes.push((setting, serde_json::json!(now).to_string()));
            }
        }
        let (asks, asked) = (ASKS.iter().zip(self.asks).filter(|(_, on)| *on).map(|((what, _), _)| *what).collect::<Vec<_>>(), self.was.words("act.ask_before"));
        if asks.len() != asked.len() || !asks.iter().all(|a| asked.iter().any(|b| a == b)) {
            changes.push(("act.ask_before", asks.join(" ")));
        }
        for ((setting, ..), field) in BUDGETS.iter().zip(&self.budgets) {
            let amount = field.read(cx).text().trim().trim_start_matches('$').replace(',', ".");
            let amount: f64 = amount.parse().ok().filter(|d: &f64| d.is_finite() && *d >= 0.0).ok_or((BUDGET, tr!("A budget is an amount in dollars, such as 2.50.").to_owned()))?;
            if self.was.text(setting).parse() != Ok(amount) {
                changes.push((setting, amount.to_string()));
            }
        }
        changes.extend(self.models.read(cx).changes().map_err(|why| (MODELS, why))?);
        if self.ends != self.ends_was {
            changes.push(("listen.mode", if self.ends { "auto" } else { "enter" }.into()));
        }
        Ok(changes)
    }
}

impl Dialog {
    /// The languages whose voice can be chosen: those the person speaks that
    /// Mike has voices for.
    fn voiced(&self) -> Vec<&'static str> {
        VOICES.iter().map(|(lang, _)| *lang).filter(|l| self.speaks.is_empty() || self.speaks.iter().any(|s| s == l)).collect()
    }

    /// The speech model as the settings have it: the one that hears when they
    /// name none.
    fn hears_saved(&self) -> &str {
        let saved = self.was.0.get("listen.hears_with").and_then(serde_json::Value::as_str).unwrap_or_default();
        if self.was.text("listen.speech_model").is_empty() && self.hearing.of(saved).is_some() { saved } else { self.hearing.now() }
    }

    /// The language whose voice is shown.
    fn voice_lang(&self) -> Option<&'static str> {
        let voiced = self.voiced();
        voiced.iter().find(|l| **l == self.voice_of).or(voiced.first()).copied()
    }

    /// The voice that is shown.
    fn voice(&self) -> Option<&Voice> {
        let lang = self.voice_lang()?;
        let setting = VOICES.iter().find(|(l, _)| *l == lang)?.1;
        let was = self.was.text(setting);
        voices::speaking(&self.voices, lang, self.chosen.get(lang).unwrap_or(&was))
    }

    /// The service that is chosen to speak.
    fn service(&self) -> Option<&Service> {
        self.who.iter().find(|s| s.name == self.from)
    }

    /// The voice chosen of the service `who`, as the settings have it.
    fn picked(&self, who: &str) -> String {
        let was = || THEIRS.iter().find(|(name, _)| *name == who).map(|(_, setting)| self.was.text(setting)).unwrap_or_default();
        self.picked.get(who).cloned().unwrap_or_else(was)
    }

    /// The voice that Listen lets hear, by the name Mike's program has for it.
    fn shown(&self) -> Option<Voice> {
        let Some(service) = self.service() else { return self.voice().cloned() };
        let list = self.theirs.get(&service.name)?;
        let voice = &list.voices[list.at(&self.picked(&service.name))?];
        Some(Voice { name: format!("{}:{}", service.name, voice.id), called: voice.called.clone(), here: true, ..Voice::default() })
    }

    /// Has `voice` say something, at the speed and through the speaker that
    /// are chosen here.
    fn hear(&self, voice: Voice, cx: &mut Cx<Self>) {
        let (trial, speed, speaker) = (self.trial.clone(), self.speed, self.speaker.clone());
        cx.work(move || (voice.name.clone(), trial.hear(&voice, speed, &speaker)), |(name, how)| Msg::Heard(name, how));
    }

    /// Stops the voice that is being heard.
    fn hush(&mut self) {
        self.trying = None;
        self.trial.stop();
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.hush();
    }
}

/// An amount as a person writes it: “2.50”, “2”.
fn money(value: &str) -> String {
    value.parse::<f64>().map_or(value.to_owned(), |v| if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.2}") })
}

impl View for Dialog {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Devices(there) => self.there = there.unwrap_or_default(),
            Msg::Hearing(now) => {
                let same = self.hearing == now;
                self.hearing = now;
                // (Mike may still be starting again, to begin with it.)
                if self.hearing.of(self.hears_saved()).is_some_and(|m| !m.here) {
                    cx.after(LOOK_AGAIN, Msg::LookAtHearing);
                }
                if same {
                    return;
                }
            }
            Msg::LookAtHearing => {
                cx.work(hearing::read, Msg::Hearing);
                return;
            }
            Msg::StopHearing => {
                cx.work(|| hub().set(&[("listen.hears_with", "any".into())]), Msg::StoppedHearing);
                return;
            }
            Msg::StoppedHearing(how) => {
                self.error = how.err();
                self.hears = None;
                self.was.0.extend(hub().values().0.into_iter().filter(|(name, _)| name == "listen.hears_with"));
            }
            Msg::FetchHearing => {
                hub().again();
                return;
            }
            Msg::Voices(voices) => self.voices = voices,
            Msg::Services(who) => self.who = who,
            Msg::Keys => {
                cx.work(voices::services, Msg::Services);
                return;
            }
            Msg::From(who) => {
                self.hush();
                self.error = None;
                if who != HERE && self.theirs.get(&who).is_none_or(|l| l.voices.is_empty()) {
                    let of = who.clone();
                    self.theirs.remove(&who);
                    cx.work(move || (voices::List::of(&of), of), |(list, of)| Msg::Theirs(of, list));
                }
                self.from = who;
            }
            Msg::Theirs(who, list) => {
                // (A voice that is gone gives way to the usual one, which
                // Save writes then.)
                let chosen = self.picked(&who);
                if !list.voices.is_empty() && !["", "default"].contains(&chosen.as_str()) && !list.voices.iter().any(|v| v.id == chosen) {
                    self.picked.insert(who.clone(), "default".into());
                }
                self.theirs.insert(who, list);
            }
            Msg::Key(who) => {
                self.models.send(cx, models::Msg::AddToSpeak(who));
                return;
            }
            Msg::Listen if self.trying.is_some() => self.hush(),
            Msg::Listen => {
                let Some(voice) = self.shown() else { return };
                self.error = None;
                self.trying = Some(voice.clone());
                if voice.here {
                    self.hear(voice, cx);
                } else {
                    let trial = self.trial.clone();
                    cx.work(move || (voice.name.clone(), trial.fetch(&voice)), |(name, how)| Msg::Fetched(name, how));
                }
            }
            Msg::Fetched(name, Ok(())) => {
                for voice in self.voices.iter_mut().filter(|v| v.name == name) {
                    voice.here = true;
                }
                if let Some(voice) = self.trying.take_if(|v| v.name == name) {
                    self.trying = Some(Voice { here: true, ..voice.clone() });
                    self.hear(voice, cx);
                }
            }
            Msg::Fetched(name, how) | Msg::Heard(name, how) => {
                if self.trying.take_if(|v| v.name == name).is_some()
                    && let Err(why) = how
                {
                    self.error = Some(tr!("This voice can’t be heard: {}", why));
                }
            }
            Msg::Record if !self.recording => {
                self.recording = true;
                // (Its own keys come back to it while they are recorded.)
                hub().shortcut.set("");
                self.error = None;
                cx.work(keys::record_free, Msg::Recorded);
            }
            Msg::Recorded(keys) => {
                self.recording = false;
                match keys {
                    Some((keys, true)) => self.key = keys,
                    Some((keys, false)) => self.error = Some(tr!("{} is taken, by Olo or by another program. Record another.", keys::label(&keys))),
                    None => {}
                }
                let kept = hub().feed().key.clone();
                hub().shortcut.set(&kept);
            }
            Msg::Default => self.key = DEFAULT_KEY.into(),
            // (The shortcut being recorded is on the tab it began on.)
            Msg::Tab(i) if !self.recording => {
                self.tab = i;
                if i == SERVICES {
                    self.services.send(cx, services::Msg::Shown);
                } else if i == WORDS {
                    self.corrections.send(cx, corrections::Msg::Shown);
                } else if i == MODELS {
                    self.models.send(cx, models::Msg::Shown);
                }
            }
            Msg::Models(add) => {
                cx.send(Msg::Tab(MODELS));
                if let Some(who) = add {
                    self.models.send(cx, models::Msg::Add(who));
                }
                return;
            }
            Msg::Words(word) => {
                cx.send(Msg::Tab(WORDS));
                self.corrections.send(cx, corrections::Msg::Find(word));
                return;
            }
            Msg::Save if !self.saving && !self.recording => match self.changes(cx) {
                Ok(changes) if changes.is_empty() => cx.close_window(),
                Ok(changes) => {
                    self.saving = true;
                    self.error = None;
                    cx.work(move || hub().set(&changes), Msg::Saved);
                }
                Err((tab, why)) => {
                    self.tab = tab;
                    self.error = Some(why);
                }
            },
            Msg::Saved(Ok(())) => cx.close_window(),
            Msg::Saved(Err(why)) => {
                self.saving = false;
                self.error = Some(why);
            }
            Msg::Close => cx.close_window(),
            Msg::Record | Msg::Save | Msg::Tab(_) => return,
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        // (The one that shows alone: with all of them, `pages`, the window would be
        // as tall as the tallest, and half empty on the others.)
        let shown = match self.tab {
            0 => self.listening(cx),
            1 => page().child(&self.corrections).into_element(),
            2 => self.speaking(cx),
            3 => self.models.element(),
            4 => self.permissions(cx),
            5 => self.services.element(),
            _ => self.budget(cx),
        };
        let tabs = TabView::new("settings-tabs", TABS.map(SharedString::from).to_vec(), self.tab).grows().on_select(cx.msg_with(|i: &usize| Msg::Tab(*i))).child(shown);
        let mut col = div()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v: &mut Dialog, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" && !v.recording {
                    cx.close_window();
                }
            }))
            .child(div().w_full().flex_shrink_0().child(tabs));
        if let Some(why) = &self.error {
            col = col.child(inline_error(why.clone()));
        }
        let bw = button_width(tr!("Cancel"), false).max(button_width(tr!("Save"), false));
        col.child(
            div()
                .flex()
                .items_center()
                .gap(px(m::SPACING))
                .child(LinkButton::new("Open the settings file").id("file").on_click(|_: &ClickEvent, _| {
                    let dir = std::env::var_os("MIKE_CONFIG_HOME").filter(|d| !d.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(olo_kit::config_dir);
                    let _ = olo_xdg::open::open(&olo_xdg::open::Target::Path(dir.join("mike/settings.toml")));
                }))
                .child(div().flex_1())
                .child(Button::new("Cancel").min_width(bw).on_click(cx.msg(Msg::Close)))
                .child(Button::new("Save").default(true).enabled(!self.saving && !self.recording).min_width(bw).on_click(cx.msg(Msg::Save))),
        )
        .into_element()
    }
}

/// A tab's page.
fn page() -> impl ParentElement + IntoElement {
    div().w_full().flex().flex_col().gap(px(m::STACK))
}

/// What belongs to the control above it, in line with it.
fn under() -> impl ParentElement + IntoElement {
    div().pl(px(DIVIDER))
}

fn about(words: &'static str) -> Element {
    under().child(StringView::new(words).dim(true).wrap(true)).into_element()
}

impl Dialog {
    /// When Mike listens, and what helps it hear right.
    fn listening(&mut self, cx: &mut Cx<Self>) -> Element {
        let shown: SharedString = if self.recording {
            "Press the new shortcut…".into()
        } else if self.key.is_empty() {
            "None".into()
        } else {
            keys::label(&self.key).into()
        };
        let shortcut = div()
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().w(px(DIVIDER - m::SPACING)).child(StringView::new("Shortcut:")))
            .child(div().flex_1().min_w_0().child(StringView::new(shown).bold(!self.recording).cut(true)))
            .child(Button::new("Record…").id("record").enabled(!self.recording).on_click(cx.msg(Msg::Record)))
            .child(Button::new("Use Default").id("default-key").enabled(!self.recording && self.key != DEFAULT_KEY).on_click(cx.msg(Msg::Default)));
        let about_key = if self.recording {
            "Escape keeps the one there was. Backspace leaves Mike without one."
        } else {
            "Hold it while you speak, or tap it and speak. The microphone key (F5) turns the microphone off in Olo; Fn with it is F5, which Mike can have."
        };
        let microphones = devices(&known(&self.there.inputs), &self.microphone);
        let spoken = LANGUAGES.iter().map(|(code, itself)| {
            let on = self.speaks.iter().any(|s| s == code);
            let speaks = CheckBox::new(SharedString::from((*itself).to_owned()), on).id(format!("speaks-{code}"));
            div().w(px(LANGUAGE)).child(speaks.on_toggle(cx.listener(move |v: &mut Dialog, on: &bool, cx| {
                v.speaks = with(&v.speaks, code, *on);
                cx.invalidate();
            })))
        });
        let spoken = div().flex().flex_wrap().gap(px(m::TIGHT)).children(spoken.collect::<Vec<_>>());
        page()
            .child(shortcut)
            .child(about(about_key))
            .child(under().child(CheckBox::new("After a tap, end when I stop speaking", self.ends).id("ends").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.ends = *on;
                cx.invalidate();
            }))))
            .child(TextControl::new(cx, &self.name).label("Name:").divider(DIVIDER))
            .child(about("What Mike answers to when it listens for its name."))
            .child(MenuField::new("microphone", said(&microphones), at(&microphones, &self.microphone)).label("Listens to:").divider(DIVIDER).on_change(cx.listener({
                let microphones = microphones.clone();
                move |v: &mut Dialog, i: &usize, cx| {
                    v.microphone = microphones[*i].0.clone();
                    cx.invalidate();
                }
            })))
            .children((self.microphone != SAME).then(|| about("Olo takes noise and echo out of its own input only, not out of this one.")))
            .child(div().flex().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("I speak:"))).child(spoken))
            .child(about("Commands work in these. With none chosen, in all of them."))
            .children(self.hears_with(cx))
            .child(under().child(CheckBox::new("Keep recordings of commands", self.keep).id("keep").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.keep = *on;
                cx.invalidate();
            }))))
            .into_element()
    }

    /// Which speech model hears, and how far it is when it is downloaded.
    fn hears_with(&self, cx: &mut Cx<Self>) -> Vec<Element> {
        let choices = self.hearing.choices();
        if choices.is_empty() {
            return Vec::new();
        }
        let saved = self.hears_saved();
        let chosen = self.hears.as_deref().unwrap_or(saved);
        let (names, details) = choices.iter().map(|(_, shown, detail)| (shown.clone(), detail.clone())).unzip();
        let at = choices.iter().position(|(name, ..)| name == chosen).unwrap_or(0);
        let menu = MenuField::new("hears", names, at).label("Hears with:").divider(DIVIDER).details(details).on_change(cx.listener(move |v: &mut Dialog, i: &usize, cx| {
            v.hears = Some(choices[*i].0.clone());
            cx.invalidate();
        }));
        let mut rows = vec![menu.into_element()];
        let model = self.hearing.of(chosen);
        let bar = model.and_then(hearing::Model::done);
        if let Some(done) = bar {
            let stop = Button::new("Stop").id("stop-hearing").on_click(cx.msg(Msg::StopHearing));
            rows.push(under().child(div().flex().items_center().gap(px(m::SPACING)).child(div().flex_1().min_w_0().child(StatusBar::new(done))).child(stop)).into_element());
        }
        let words = StringView::new(self.hearing.about(chosen, saved)).dim(true).wrap(true);
        rows.push(if bar.is_none() && chosen == saved && model.is_some_and(|m| !m.here) {
            let fetch = Button::new("Download").id("fetch-hearing").on_click(cx.msg(Msg::FetchHearing));
            under().child(div().flex().items_center().gap(px(m::SPACING)).child(div().flex_1().min_w_0().child(words)).child(fetch)).into_element()
        } else {
            under().child(words).into_element()
        });
        rows
    }

    /// What Mike says and shows.
    fn speaking(&mut self, cx: &mut Cx<Self>) -> Element {
        let speakers = devices(&known(&self.there.outputs), &self.speaker);
        let choices = |all: &[(&'static str, &'static str)]| all.iter().map(|(_, said)| SharedString::from(*said)).collect::<Vec<_>>();
        page()
            .child(MenuField::new("speech", choices(&SPEECH), self.speech).label("Says aloud:").divider(DIVIDER).on_change(cx.listener(|v: &mut Dialog, i: &usize, cx| {
                v.speech = *i;
                cx.invalidate();
            })))
            .child(MenuField::new("speaker", said(&speakers), at(&speakers, &self.speaker)).label("Speaks through:").divider(DIVIDER).on_change(cx.listener({
                let speakers = speakers.clone();
                move |v: &mut Dialog, i: &usize, cx| {
                    v.speaker = speakers[*i].0.clone();
                    cx.invalidate();
                }
            })))
            .children(self.from(cx))
            .children(self.voicing(cx))
            .child(under().child(CheckBox::new("Play sounds", self.sounds).id("sounds").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.sounds = *on;
                cx.invalidate();
            }))))
            .child(MenuField::new("overlay", choices(&OVERLAY), self.overlay).label("On its screen:").divider(DIVIDER).on_change(cx.listener(|v: &mut Dialog, i: &usize, cx| {
                v.overlay = *i;
                cx.invalidate();
            })))
            .into_element()
    }

    /// Who speaks for Mike: how soon each begins, what it costs, and where
    /// the words go.
    fn from(&self, cx: &Cx<Self>) -> Vec<Element> {
        if self.who.is_empty() {
            return Vec::new();
        }
        let row = || div().flex().items_center().min_h(px(m::MARK_ROW));
        let cell = |at: usize, words: StringView| div().w(px(COLUMNS[at])).flex_shrink_0().child(words);
        let head = |words: &'static str| StringView::new(olo_kit::words::of(words)).dim(true).small(true);
        let line = |name: &str, title: SharedString, way: Option<String>, ms: f32, costs: SharedString| {
            let mark = RadioButton::new(title, self.from == name).id(format!("from-{name}")).on_select(cx.msg(Msg::From(name.to_owned())));
            let who = div().w(px(COLUMNS[0])).flex_shrink_0().flex().items_center().gap(px(m::TIGHT)).child(mark).children(way.map(|w| StringView::new(w).dim(true).small(true)));
            row().child(who).child(cell(1, StringView::new(format!("{:.1} s", ms / 1000.0)))).child(cell(2, StringView::new(costs)))
        };
        let table = div()
            .flex()
            .flex_col()
            .child(row().child(cell(0, StringView::new("Voice from:"))).child(cell(1, head(tr!("Starts after")))).child(cell(2, head(tr!("100 replies cost")))))
            .child(line(HERE, tr!("This computer").into(), None, 100.0, tr!("free").into()))
            .children(self.who.iter().map(|s| line(&s.name, s.title.clone().into(), s.way(), s.ms, format!("${:.2}", s.hundred).into())));
        let goes = match self.service() {
            None => tr!("What Mike says stays on this computer.").to_owned(),
            Some(s) => {
                let goes = if self.voiced().is_empty() {
                    tr!("What Mike says aloud goes to {}, also where it quotes a mail or a note. When it can’t speak, Mike shows its answers.", s.who())
                } else {
                    tr!("What Mike says aloud goes to {}, also where it quotes a mail or a note. When it can’t speak, this computer’s voice takes over and Mike tells you.", s.who())
                };
                // (docs/MEASURED.md)
                if s.name == "openai" { format!("{goes} {}", tr!("{}’s voices are made by a computer and may change a word now and then.", s.title)) } else { goes }
            }
        };
        vec![table.into_element(), StringView::new(goes).dim(true).wrap(true).into_element()]
    }

    /// The voice of the service that speaks, or what it lacks.
    fn their_voice(&self, s: &Service, cx: &mut Cx<Self>) -> Element {
        let row = || div().flex().items_center().gap(px(m::SPACING));
        if !s.key {
            let add = Button::new("Add a Key…").id("voice-key").on_click(cx.msg(Msg::Key(s.provider.clone())));
            return row().child(inline_warning(models::wrong(models::Trouble::NoKey, &s.through, None))).child(add).into_element();
        }
        let label = div().w(px(DIVIDER - m::SPACING)).flex_shrink_0().child(StringView::new("Voice:"));
        let Some(list) = self.theirs.get(&s.name) else { return row().child(label).child(StringView::new("Looking up the voices…").dim(true)).into_element() };
        let Some(at) = list.at(&self.picked(&s.name)) else {
            return row().child(label).child(StringView::new(tr!("The list of voices of {} can’t be read now.", s.title)).dim(true)).into_element();
        };
        let names = list.voices.iter().map(|v| SharedString::from(v.called.clone())).collect::<Vec<_>>();
        let details = list.voices.iter().map(|v| v.about().map(|a| DetailText { prefix: a.into(), status: None })).collect();
        let (who, ids) = (s.name.clone(), list.voices.iter().map(|v| v.id.clone()).collect::<Vec<_>>());
        let menu = MenuField::new("their-voice", names, at).name("Voice").details(details).headings(list.headings()).on_change(cx.listener(move |v: &mut Dialog, i: &usize, cx| {
            v.hush();
            v.picked.insert(who.clone(), ids[*i].clone());
            cx.invalidate();
        }));
        row().child(label).child(div().flex_1().min_w_0().child(menu)).child(self.listen(cx)).into_element()
    }

    fn listen(&self, cx: &mut Cx<Self>) -> Button {
        let (listen, stop) = (tr!("Listen"), tr!("Stop"));
        let wide = button_width(listen, false).max(button_width(stop, false));
        Button::new(if self.trying.is_some() { "Stop" } else { "Listen" }).id("listen").min_width(wide).on_click(cx.msg(Msg::Listen))
    }

    /// The voice, for each language where it is one of this computer, hearing
    /// it, and how fast it speaks.
    fn voicing(&mut self, cx: &mut Cx<Self>) -> Vec<Element> {
        if let Some(s) = self.service().cloned() {
            let voice = self.their_voice(&s, cx);
            return if s.key { vec![voice, self.pace(cx)] } else { vec![voice] };
        }
        let Some(lang) = self.voice_lang() else {
            return vec![about("Mike has no voice for the languages you speak yet. It shows its answers.")];
        };
        let Some(voice) = self.voice().cloned() else { return Vec::new() };
        let langs = self.voiced();
        let called = langs.iter().map(|l| SharedString::from(LANGUAGES.iter().find(|(c, _)| c == l).map_or(*l, |(_, itself)| itself).to_owned())).collect::<Vec<_>>();
        let of: Vec<Voice> = self.voices.iter().filter(|v| v.lang == lang).cloned().collect();
        let refs: Vec<&Voice> = of.iter().collect();
        let names = of.iter().map(|v| SharedString::from(v.called.clone())).collect();
        let details = of.iter().map(|v| Some(DetailText { prefix: v.about().into(), status: None })).collect();
        let at = of.iter().position(|v| v.name == voice.name).unwrap_or(0);
        let language = MenuField::new("voice-language", called, langs.iter().position(|l| *l == lang).unwrap_or(0)).name("Voice for").width(VOICE_LANGUAGE).on_change(cx.listener(move |v: &mut Dialog, i: &usize, cx| {
            v.hush();
            v.voice_of = langs[*i].to_owned();
            cx.invalidate();
        }));
        let headings = voices::countries(&refs);
        let menu = MenuField::new("voice", names, at).name("Voice").details(details).headings(headings).on_change(cx.listener(move |v: &mut Dialog, i: &usize, cx| {
            v.hush();
            v.chosen.insert(lang.to_owned(), of[*i].name.clone());
            cx.invalidate();
        }));
        let row = div()
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().w(px(DIVIDER - m::SPACING)).flex_shrink_0().child(StringView::new("Voice:")))
            .child(language)
            .child(div().flex_1().min_w_0().child(menu))
            .child(self.listen(cx))
            .into_element();
        let mut rows = vec![row];
        if !voice.here {
            // (Saving is to fetch it, also when it is the usual one: Mike
            // fetches a voice that the settings name.)
            self.chosen.entry(lang.to_owned()).or_insert_with(|| voice.name.clone());
            let words = if self.trying.is_some() { tr!("Fetching {} ({})…", voice.called, voice.size()) } else { tr!("{} is fetched when you listen to it or save ({}).", voice.called, voice.size()) };
            rows.push(under().child(StringView::new(words).dim(true).wrap(true)).into_element());
        }
        rows.push(self.pace(cx));
        rows
    }

    /// How fast it speaks.
    fn pace(&self, cx: &mut Cx<Self>) -> Element {
        let speed = (self.speed * 10.0).round() / 10.0;
        let reading = if speed == 1.0 { tr!("Normal").to_string() } else { format!("{speed:.1}×") };
        let slider = Slider::new("speed", self.speed, SPEEDS).name("Speed").step(0.1).value_text(reading).limits("Slower", "Faster").on_change(cx.listener(|v: &mut Dialog, to: &f32, cx| {
            v.speed = (to * 10.0).round() / 10.0;
            cx.invalidate();
        }));
        div().flex().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("Speed:"))).child(div().flex_1().min_w_0().child(slider)).into_element()
    }

    /// Where Mike stays out or only looks, what it keeps to, and what it asks
    /// before it does it.
    fn permissions(&mut self, cx: &mut Cx<Self>) -> Element {
        let asks = ASKS.iter().zip(self.asks).enumerate().map(|(i, ((what, said), on))| {
            CheckBox::new(*said, on).id(format!("ask-{what}")).on_toggle(cx.listener(move |v: &mut Dialog, on: &bool, cx| {
                v.asks[i] = *on;
                cx.invalidate();
            }))
        });
        let asks = div().flex().flex_col().gap(px(m::TIGHT)).children(asks.collect::<Vec<_>>());
        page()
            .child(TextControl::new(cx, &self.never_in).label("Stays out of:").divider(DIVIDER))
            .child(about("Apps and windows with one of these in their name, with commas between them. Mike never reads them or acts in them."))
            .child(TextControl::new(cx, &self.look_only).label("Only looks in:").divider(DIVIDER))
            .child(about("Mike reads and scrolls these, and does nothing else in them."))
            .child(div().flex().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("Asks me before:"))).child(asks))
            .child(div().flex().items_center().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("Remembers:"))).child(Button::new("Mike’s Memory…").id("memory").on_click(|_: &ClickEvent, _| memory::open())))
            .child(about("What you told it, such as “Use Thunderbird for email”. Say it, or write it there."))
            .into_element()
    }

    /// What Mike's model calls may cost.
    fn budget(&mut self, cx: &mut Cx<Self>) -> Element {
        let mut page = page();
        for ((.., label, words), field) in BUDGETS.iter().zip(&self.budgets) {
            page = page.child(TextControl::new(cx, field).label(*label).divider(DIVIDER)).child(about(words));
        }
        page.into_element()
    }
}

/// What a menu shows of `all`: what each is called.
fn said(all: &[(String, String)]) -> Vec<SharedString> {
    all.iter().map(|(_, said)| SharedString::from(said.clone())).collect()
}

/// Where `chosen` is in `all`.
fn at(all: &[(String, String)], chosen: &str) -> usize {
    all.iter().position(|(value, _)| value == chosen).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Olo's choice comes first and says which that is, and a device that
    /// was chosen stays in the list while it isn't connected.
    #[test]
    fn a_chosen_device_stays_listed_when_it_is_away() {
        let there = [("alsa_output.built-in", "Speakers", true), ("bluez_output.AA", "Headphones", false)];
        let said = |chosen| devices(&there, chosen).into_iter().map(|(_, s)| s).collect::<Vec<_>>();
        assert_eq!(said(SAME), ["Same as Olo (Speakers)", "Speakers", "Headphones"]);
        assert_eq!(said("bluez_output.AA").len(), 3);
        assert_eq!(said("bluez_output.BB").last().unwrap(), "Bluetooth device, not connected");
        assert_eq!(devices(&[], "usb-desk"), [("default".into(), "Same as Olo".into()), ("usb-desk".into(), "usb-desk, not connected".to_string())]);
    }
    /// Names have commas between them and may have spaces in them; what the
    /// settings have and the list doesn't, stays.
    #[test]
    fn names_and_languages_as_the_person_writes_them() {
        assert_eq!(names(" Ursula Le Guin,Olo, ,Olo,"), ["Ursula Le Guin", "Olo"]);
        assert!(names(" , ").is_empty());
        let speaks = |codes: &str| codes.split(' ').filter(|c| !c.is_empty()).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(with(&speaks("en nl"), "de", true), speaks("en nl de"));
        assert_eq!(with(&speaks("de pl nl"), "en", true), speaks("en nl de pl"));
        assert!(with(&speaks("nl"), "nl", false).is_empty());
    }
}
