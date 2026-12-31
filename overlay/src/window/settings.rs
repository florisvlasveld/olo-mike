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
    widgets::{Button, CheckBox, LinkButton, MenuField, Slider, StringView, TabView, TextControl, TextField, TextFieldEvent, button_width, inline_error, text_field},
};

use olo_system::audio;

use crate::{
    core,
    hub::hub,
    keys, models, services,
    voices::{self, SPEEDS, Trial, Voice},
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

const TABS: [&str; 6] = ["Listening", "Speaking", "Models", "Permissions", "Services", "Budget"];
const LISTENING: usize = 0;
const MODELS: usize = 2;
const SERVICES: usize = 4;
const BUDGET: usize = 5;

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
/// named; one that was chosen and isn't connected is last.
fn devices(all: &[audio::Device], chosen: &str) -> Vec<(String, String)> {
    let olo = all.iter().find(|d| d.is_default).map_or(tr!("Same as Olo").to_owned(), |d| tr!("Same as Olo ({})", d.description));
    let mut choices = vec![(SAME.to_owned(), olo)];
    choices.extend(all.iter().map(|d| (d.name.clone(), d.description.clone())));
    if !choices.iter().any(|(name, _)| name == chosen) {
        let what = if chosen.starts_with("bluez_") { tr!("Bluetooth device") } else { chosen };
        choices.push((chosen.to_owned(), tr!("{}, not connected", what)));
    }
    choices
}

/// What the settings call the device Olo uses.
const SAME: &str = "default";

#[derive(Clone)]
pub enum Msg {
    /// The sound devices there are now; none when Olo's sound can't be asked.
    Devices(Option<audio::Devices>),
    /// The voices there are.
    Voices(Vec<Voice>),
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
    /// Names to hear right, and apps to stay out of, with commas between.
    vocabulary: Child<TextField>,
    never_in: Child<TextField>,
    /// Apps it only looks in, and what it should always keep to.
    look_only: Child<TextField>,
    instructions: Child<TextField>,
    /// Which of [`ASKS`] it asks about.
    asks: [bool; ASKS.len()],
    /// Whom Mike asks: that goes with Save, their keys don't.
    models: Child<models::Models>,
    /// The MCP servers, changed at once and not with Save.
    services: Child<services::Services>,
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
    WindowOptions::new("Mike Settings", models::WIDTH + 2.0 * (m::WINDOW_INSET + m::SPACING) + 20.0, 420.0).dialog()
}

fn index_of(choices: &[(&str, &str)], value: &str) -> usize {
    choices.iter().position(|(v, _)| *v == value).unwrap_or(0)
}

impl Dialog {
    pub fn new(cx: &mut Cx<Dialog>) -> Dialog {
        let was = hub().values();
        let ends = hub().feed().ready.as_ref().is_none_or(|r| r.ends_by_itself);
        let name = text_field(cx, |f| f.name("Name").max_len(40).no_controls().with_text(was.text("listen.name")));
        let vocabulary = text_field(cx, |f| f.name("Names you say often").max_len(4000).no_controls().with_text(was.words("listen.vocabulary").join(", ")));
        let never_in = text_field(cx, |f| f.name("Apps Mike stays out of").max_len(4000).no_controls().with_text(was.words("act.never_in").join(", ")));
        let look_only = text_field(cx, |f| f.name("Apps Mike only looks in").max_len(4000).no_controls().with_text(was.words("act.look_only").join(", ")));
        let instructions = text_field(cx, |f| f.name("What Mike should always do").max_len(4000).no_controls().with_text(was.text("act.instructions").replace('\n', " ")));
        let budgets = BUDGETS.map(|(setting, name, ..)| text_field(cx, |f| f.name(name).max_len(8).no_controls().with_text(money(&was.text(setting)))));
        let ask_before = was.words("act.ask_before");
        for field in [&name, &vocabulary, &never_in, &look_only, &instructions].into_iter().chain(&budgets) {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| {
                if matches!(e, TextFieldEvent::Entered) {
                    cx.send(Msg::Save);
                }
            });
        }
        let save = cx.messenger();
        let models = cx.new_view(|cx| models::Models::new(&was, save, cx));
        cx.work(|| audio::devices().ok(), Msg::Devices);
        cx.work(voices::read, Msg::Voices);
        let device = |name: &str| Some(was.text(name)).filter(|d| !d.is_empty()).unwrap_or_else(|| SAME.into());
        Dialog {
            there: audio::Devices::default(),
            microphone: device("listen.microphone"),
            speaker: device("feedback.speaker"),
            voices: Vec::new(),
            voice_of: olo_kit::words::current().code.get(..2).unwrap_or("en").to_owned(),
            chosen: HashMap::new(),
            speed: was.text("feedback.speech_rate").parse().unwrap_or(1.0),
            trial: Trial::default(),
            trying: None,
            key: was.text("listen.key"),
            recording: false,
            tab: LISTENING,
            name,
            speaks: was.words("listen.languages"),
            vocabulary,
            never_in,
            look_only,
            instructions,
            models,
            services: cx.new_view(|_| services::Services::new()),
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
            ("feedback.overlay", OVERLAY[self.overlay].0.into()),
            ("feedback.sounds", self.sounds.to_string()),
            ("privacy.keep_audio", self.keep.to_string()),
        ];
        changes.retain(|(name, value)| self.was.text(name) != *value);
        for (lang, setting) in VOICES {
            if let Some(name) = self.chosen.get(lang).filter(|n| **n != self.was.text(setting)) {
                changes.push((setting, name.clone()));
            }
        }
        // (A speed from the file that the slider hasn't is left as it is.)
        if self.was.text("feedback.speech_rate").parse::<f32>().is_ok_and(|was| (was - self.speed).abs() > 0.01) {
            changes.push(("feedback.speech_rate", format!("{:.1}", self.speed)));
        }
        if self.was.words("listen.languages") != self.speaks {
            changes.push(("listen.languages", self.speaks.join(" ")));
        }
        for (setting, field) in [("listen.vocabulary", &self.vocabulary), ("act.never_in", &self.never_in), ("act.look_only", &self.look_only)] {
            let (now, was) = (names(field.read(cx).text()), self.was.words(setting));
            // (A name with a comma in it, from the file, is left as it is
            // until the field is changed.)
            if now != names(&was.join(", ")) {
                changes.push((setting, serde_json::json!(now).to_string()));
            }
        }
        // (Those written on several lines in the file are shown on one, and
        // left as they are until the field is changed.)
        let instructions = self.instructions.read(cx).text().trim().to_owned();
        if instructions != self.was.text("act.instructions").replace('\n', " ").trim() {
            changes.push(("act.instructions", instructions));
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
            Msg::Voices(voices) => self.voices = voices,
            Msg::Listen if self.trying.is_some() => self.hush(),
            Msg::Listen => {
                let Some(voice) = self.voice().cloned() else { return };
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
        let pages = [self.listening(cx), self.speaking(cx), self.models.element(), self.permissions(cx), self.services.element(), self.budget(cx)];
        let tabs = TabView::new("settings-tabs", TABS.map(SharedString::from).to_vec(), self.tab).grows().on_select(cx.msg_with(|i: &usize| Msg::Tab(*i))).pages(pages);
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
        let microphones = devices(&self.there.inputs, &self.microphone);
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
            .child(TextControl::new(cx, &self.vocabulary).label("Names I say:").divider(DIVIDER))
            .child(about("People, places and words Mike should know, with commas between them, such as Ursula Le Guin, Olo."))
            .child(under().child(CheckBox::new("Keep recordings of commands", self.keep).id("keep").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.keep = *on;
                cx.invalidate();
            }))))
            .into_element()
    }

    /// What Mike says and shows.
    fn speaking(&mut self, cx: &mut Cx<Self>) -> Element {
        let speakers = devices(&self.there.outputs, &self.speaker);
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

    /// The voice for each language, hearing it, and how fast it speaks.
    fn voicing(&mut self, cx: &mut Cx<Self>) -> Vec<Element> {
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
        let (listen, stop) = (tr!("Listen"), tr!("Stop"));
        let wide = button_width(listen, false).max(button_width(stop, false));
        let row = div()
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().w(px(DIVIDER - m::SPACING)).flex_shrink_0().child(StringView::new("Voice:")))
            .child(language)
            .child(div().flex_1().min_w_0().child(menu))
            .child(Button::new(if self.trying.is_some() { "Stop" } else { "Listen" }).id("listen").min_width(wide).on_click(cx.msg(Msg::Listen)))
            .into_element();
        let mut rows = vec![row];
        if !voice.here {
            // (Saving is to fetch it, also when it is the usual one: Mike
            // fetches a voice that the settings name.)
            self.chosen.entry(lang.to_owned()).or_insert_with(|| voice.name.clone());
            let words = if self.trying.is_some() { tr!("Fetching {} ({})…", voice.called, voice.size()) } else { tr!("{} is fetched when you listen to it or save ({}).", voice.called, voice.size()) };
            rows.push(under().child(StringView::new(words).dim(true).wrap(true)).into_element());
        }
        let speed = (self.speed * 10.0).round() / 10.0;
        let reading = if speed == 1.0 { tr!("Normal").to_string() } else { format!("{speed:.1}×") };
        let slider = Slider::new("speed", self.speed, SPEEDS).name("Speed").step(0.1).value_text(reading).limits("Slower", "Faster").on_change(cx.listener(|v: &mut Dialog, to: &f32, cx| {
            v.speed = (to * 10.0).round() / 10.0;
            cx.invalidate();
        }));
        rows.push(div().flex().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("Speed:"))).child(div().flex_1().min_w_0().child(slider)).into_element());
        rows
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
            .child(TextControl::new(cx, &self.instructions).label("Always:").divider(DIVIDER))
            .child(about("What Mike should keep to, in your own words, such as “Use Thunderbird for email.”"))
            .child(div().flex().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new("Asks me before:"))).child(asks))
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
        let device = |name: &str, description: &str, is_default| audio::Device { name: name.into(), description: description.into(), volume: audio::Volume { level: 1.0, muted: false }, channels: 2, is_default, bluetooth: None, private: false };
        let there = [device("alsa_output.built-in", "Speakers", true), device("bluez_output.AA", "Headphones", false)];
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
