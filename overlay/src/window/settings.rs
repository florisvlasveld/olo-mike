//! Mike's settings, for the person who doesn't want to write a file: the
//! shortcut, its name, how it listens and answers, what it may spend. They
//! stay in Mike's settings file, which `mike settings` reads and changes
//! (the rest of it, the person's own words too, is left as it was).

use std::{collections::HashMap, process::Command};

use olo_kit::{
    ClickEvent, Child, Cx, Element, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _, SharedString, Styled as _, View, WindowOptions, div, metrics as m,
    px,
    widgets::{Button, CheckBox, LinkButton, MenuField, StringView, TextControl, TextField, TextFieldEvent, button_width, inline_error, text_field},
};

use crate::{core, hub::hub, keys};

/// Mike's settings as it reads them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(HashMap<String, serde_json::Value>);

impl Values {
    pub fn read() -> Result<Values, String> {
        let mike = core::program();
        let out = Command::new(&mike).args(["settings", "json"]).output().map_err(|e| format!("{} can't be started: {e}.", mike.display()))?;
        serde_json::from_slice(&out.stdout).map(Values).map_err(|_| format!("Mike’s settings can’t be read. {}", String::from_utf8_lossy(&out.stderr).trim()))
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
}

/// Sets one of them in the person's settings file.
pub fn set(name: &str, value: &str) -> Result<(), String> {
    let out = Command::new(core::program()).args(["settings", "set", name, value]).output().map_err(|e| format!("Mike can't be started: {e}."))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("mike: ").to_owned()) }
}

const DIVIDER: f32 = 130.0;
/// The shortcut Mike has unless another is chosen.
const DEFAULT_KEY: &str = "Alt+Space";
/// What is said aloud, as the settings write it and as the menu does.
const SPEECH: [(&str, &str); 3] = [("answers", "Answers only"), ("always", "Everything it does"), ("off", "Nothing")];
const OVERLAY: [(&str, &str); 3] = [("full", "Everything it hears and does"), ("minimal", "Only what it asks"), ("off", "Nothing")];

#[derive(Clone)]
pub enum Msg {
    Record,
    /// The keys pressed, and whether Mike can have them.
    Recorded(Option<(String, bool)>),
    Default,
    Save,
    Saved(Result<(), String>),
    Close,
}

pub struct Dialog {
    was: Values,
    ends_was: bool,
    key: String,
    recording: bool,
    name: Child<TextField>,
    day: Child<TextField>,
    ends: bool,
    speech: usize,
    overlay: usize,
    sounds: bool,
    keep: bool,
    saving: bool,
    error: Option<String>,
    /// The keyboard, before the person goes to a field: for Escape.
    focus: FocusHandle,
}

pub fn options() -> WindowOptions {
    WindowOptions::new("Mike Settings", 480.0, 420.0).dialog()
}

fn index_of(choices: &[(&str, &str)], value: &str) -> usize {
    choices.iter().position(|(v, _)| *v == value).unwrap_or(0)
}

impl Dialog {
    pub fn new(cx: &mut Cx<Dialog>) -> Dialog {
        let was = hub().values();
        let ends = hub().feed().ready.as_ref().is_none_or(|r| r.ends_by_itself);
        let name = text_field(cx, |f| f.name("Name").max_len(40).no_controls().with_text(was.text("listen.name")));
        let day = text_field(cx, |f| f.name("Budget a day, in dollars").max_len(8).no_controls().with_text(money(&was.text("budget.day"))));
        for field in [&name, &day] {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| {
                if matches!(e, TextFieldEvent::Entered) {
                    cx.send(Msg::Save);
                }
            });
        }
        Dialog {
            key: was.text("listen.key"),
            recording: false,
            name,
            day,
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

    /// What differs from the settings as they were.
    fn changes(&self, cx: &Cx<Self>) -> Result<Vec<(&'static str, String)>, String> {
        let name = self.name.read(cx).text().trim().to_owned();
        if name.is_empty() {
            return Err("Mike needs a name to answer to.".into());
        }
        let day = self.day.read(cx).text().trim().trim_start_matches('$').replace(',', ".");
        let day: f64 = day.parse().ok().filter(|d: &f64| d.is_finite() && *d >= 0.0).ok_or("The budget is an amount in dollars, such as 2.50.")?;
        let mut changes: Vec<(&'static str, String)> = vec![
            ("listen.key", self.key.clone()),
            ("listen.name", name),
            ("feedback.speech", SPEECH[self.speech].0.into()),
            ("feedback.overlay", OVERLAY[self.overlay].0.into()),
            ("feedback.sounds", self.sounds.to_string()),
            ("privacy.keep_audio", self.keep.to_string()),
        ];
        changes.retain(|(name, value)| self.was.text(name) != *value);
        if self.was.text("budget.day").parse() != Ok(day) {
            changes.push(("budget.day", day.to_string()));
        }
        if self.ends != self.ends_was {
            changes.push(("listen.mode", if self.ends { "auto" } else { "enter" }.into()));
        }
        Ok(changes)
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
                    Some((keys, false)) => self.error = Some(format!("{} is taken, by Olo or by another program. Record another.", keys::label(&keys))),
                    None => {}
                }
                let kept = hub().feed().key.clone();
                hub().shortcut.set(&kept);
            }
            Msg::Default => self.key = DEFAULT_KEY.into(),
            Msg::Save if !self.saving && !self.recording => match self.changes(cx) {
                Ok(changes) if changes.is_empty() => cx.close_window(),
                Ok(changes) => {
                    self.saving = true;
                    self.error = None;
                    cx.work(move || hub().set(&changes), Msg::Saved);
                }
                Err(why) => self.error = Some(why),
            },
            Msg::Saved(Ok(())) => cx.close_window(),
            Msg::Saved(Err(why)) => {
                self.saving = false;
                self.error = Some(why);
            }
            Msg::Close => cx.close_window(),
            Msg::Record | Msg::Save => return,
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let under = || div().pl(px(DIVIDER));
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
        let choices = |all: &[(&'static str, &'static str)]| all.iter().map(|(_, said)| SharedString::from(*said)).collect::<Vec<_>>();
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
            .child(shortcut)
            .child(under().child(StringView::new(about_key).dim(true).wrap(true)))
            .child(under().child(CheckBox::new("After a tap, end when I stop speaking", self.ends).id("ends").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.ends = *on;
                cx.invalidate();
            }))))
            .child(TextControl::new(cx, &self.name).label("Name:").divider(DIVIDER))
            .child(under().child(StringView::new("What Mike answers to when it listens for its name.").dim(true).wrap(true)))
            .child(MenuField::new("speech", choices(&SPEECH), self.speech).label("Says aloud:").divider(DIVIDER).on_change(cx.listener(|v: &mut Dialog, i: &usize, cx| {
                v.speech = *i;
                cx.invalidate();
            })))
            .child(MenuField::new("overlay", choices(&OVERLAY), self.overlay).label("On its screen:").divider(DIVIDER).on_change(cx.listener(|v: &mut Dialog, i: &usize, cx| {
                v.overlay = *i;
                cx.invalidate();
            })))
            .child(under().child(CheckBox::new("Play sounds", self.sounds).id("sounds").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.sounds = *on;
                cx.invalidate();
            }))))
            .child(TextControl::new(cx, &self.day).label("Budget a day: $").divider(DIVIDER))
            .child(under().child(StringView::new("What its model calls may cost a day. At 0 it asks no model.").dim(true).wrap(true)))
            .child(under().child(CheckBox::new("Keep recordings of commands", self.keep).id("keep").on_toggle(cx.listener(|v: &mut Dialog, on: &bool, cx| {
                v.keep = *on;
                cx.invalidate();
            }))))
            .child(under().flex().child(LinkButton::new("Open the settings file").id("file").on_click(|_: &ClickEvent, _| {
                let dir = std::env::var_os("MIKE_CONFIG_HOME").filter(|d| !d.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(olo_kit::config_dir);
                let _ = olo_xdg::open::open(&olo_xdg::open::Target::Path(dir.join("mike/settings.toml")));
            })));
        if let Some(why) = &self.error {
            col = col.child(under().child(inline_error(why.clone())));
        }
        let bw = button_width("Cancel", false).max(button_width("Save", false));
        col.child(
            div()
                .mt(px(m::SPACING))
                .flex()
                .justify_end()
                .gap(px(m::SPACING))
                .child(Button::new("Cancel").min_width(bw).on_click(cx.msg(Msg::Close)))
                .child(Button::new("Save").default(true).enabled(!self.saving && !self.recording).min_width(bw).on_click(cx.msg(Msg::Save))),
        )
        .into_element()
    }
}
