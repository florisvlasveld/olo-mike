//! Mike Settings ▸ Models: whom Mike asks for what it can't do by itself.
//! Mike's own program knows who there is and keeps their keys (`mike
//! providers json|add|remove|check|try`). A key is added and taken away at
//! once; who is asked, and with which model, goes with the dialog's Save.
//!
//! What it says of the models themselves was measured: `tools/measured`
//! writes it from the records of Mike's own tests.

use std::{sync::OnceLock, time::Duration};

use olo_kit::{
    Child, Cx, Element, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent, Messenger, ParentElement as _, SharedString, Styled as _, View, WindowOptions, div,
    metrics as m, open_window_here, px, style, tr,
    widgets::{
        Button, CheckBox, Column, ColumnListView, LinkButton, LinkKind, LinkLook, LinkText, LinkTextEvent, ListModel, MenuField, PaneSwitch, RadioButton, StringView, TextControl, TextField, TextFieldEvent,
        TextView, Words, WordsLink, button_row, inline_error, inline_warning, link_text, list_height, open_alert, text_field, text_view,
    },
    words,
};
use olo_xdg::open::{Target, open};
use serde::Deserialize;

use crate::{core, hub::hub, services, settings};

/// Somebody Mike can ask, as `mike providers json` tells of them.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Provider {
    name: String,
    /// As a list has it, and as a sentence does.
    title: String,
    called: String,
    /// The person's own, with an address.
    own: bool,
    /// Where its key is.
    key: Option<String>,
    trouble: Option<Trouble>,
    problem: Option<String>,
    /// The models it does commands and jobs with unless others are named.
    operator: Option<String>,
    worker: Option<String>,
    /// Those it says it has.
    models: Vec<String>,
    /// The model Mike asks it for commands with now, if it does.
    commands: Option<String>,
    free: bool,
    /// How its keys begin, where one is got, and who sends the bill.
    begins: Option<String>,
    keys: Option<String>,
    bills: Option<String>,
    week: Option<Week>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Week {
    commands: u64,
    dollars: f64,
    ms: Option<u64>,
}

/// What stands in the way of asking them (`src/trouble.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Trouble {
    NoKey,
    Key,
    Credit,
    Busy,
    Slow,
    Network,
    Off,
    NoAccount,
    Room,
    #[serde(other)]
    Other,
}

/// What came of trying one (`mike providers check` and `try`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Tried {
    right: bool,
    did: String,
    ms: u64,
    cost: f64,
    free: bool,
    trouble: Option<Trouble>,
    problem: Option<String>,
}

/// How a provider is, in a word or two.
fn state(p: &Provider) -> SharedString {
    match p.trouble {
        None => tr!("Ready").into(),
        Some(Trouble::NoKey) => tr!("No key").into(),
        Some(Trouble::Off) => tr!("Not running").into(),
        Some(Trouble::NoAccount) => tr!("No account there").into(),
        Some(_) => tr!("Doesn’t work").into(),
    }
}

/// What is wrong, in a sentence.
pub(crate) fn wrong(trouble: Trouble, called: &str, problem: Option<&str>) -> String {
    match trouble {
        Trouble::NoKey => tr!("Mike has no key for {}.", called),
        Trouble::Key => tr!("{} doesn’t take this key.", called),
        Trouble::Credit => tr!("Your {} account has no credit left.", called),
        Trouble::Busy => tr!("{} is too busy now. Try again in a moment.", called),
        Trouble::Slow => tr!("{} took too long to answer.", called),
        Trouble::Network => tr!("{} can’t be reached.", called),
        Trouble::Off => tr!("{} isn’t running on this computer.", called),
        Trouble::NoAccount => tr!("Token Manager has no ChatGPT account.").to_owned(),
        Trouble::Room => tr!("{} gives this model too little room. Mike needs {} tokens of context.", called, olo_kit_base::numbers::integer(16_000u32)),
        Trouble::Other => core::sentence(problem.unwrap_or(tr!("Doesn’t work"))),
    }
}

/// What came of Try It: what they chose, how fast and for how much.
fn outcome(tried: &Tried, called: &str) -> String {
    if let Some(trouble) = tried.trouble {
        return wrong(trouble, called, tried.problem.as_deref());
    }
    let seconds = seconds(tried.ms);
    match (tried.right, tried.free) {
        (false, _) => tr!("“Make this bold.” {} answered in {} s, but chose something else.", called, seconds),
        (true, true) => tr!("“Make this bold.” {} chose {} in {} s.", called, tried.did, seconds),
        // (One costs less than a tenth of a cent.)
        (true, false) => tr!("“Make this bold.” {} chose {} in {} s, for {}.", called, tried.did, seconds, format!("${:.4}", tried.cost)),
    }
}

fn seconds(ms: u64) -> String {
    format!("{:.1}", ms as f64 / 1000.0)
}

/// A model as people call it: “Claude Haiku 5.5” for `claude-haiku-5-5`,
/// “GPT-6.1 Terra” for `gpt-6.1-terra`. One that isn't named so keeps its
/// own name.
pub fn known_as(model: &str) -> String {
    let name = model.rsplit('/').next().unwrap_or(model);
    let number = |w: &str| w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || c == '.');
    let mut words: Vec<&str> = name.split('-').collect();
    // (A date at its end says which day's it is.)
    if words.len() > 2 && words.last().is_some_and(|w| w.len() == 8 && number(w)) {
        words.pop();
    }
    let plain = |w: &&str| !w.is_empty() && (number(w) || w.chars().all(|c| c.is_ascii_lowercase()));
    let capital = |w: &str| w.chars().next().map(|c| c.to_ascii_uppercase()).into_iter().chain(w.chars().skip(1)).collect::<String>();
    match &words[..] {
        ["claude", rest @ ..] if !rest.is_empty() && rest.iter().all(plain) => {
            let mut said = String::from("Claude");
            for (i, w) in rest.iter().enumerate() {
                said += if i > 0 && number(w) && number(rest[i - 1]) { "." } else { " " };
                said += &capital(w);
            }
            said
        }
        ["gpt", version, rest @ ..] if number(version) && rest.iter().all(plain) => rest.iter().fold(format!("GPT-{version}"), |said, w| format!("{said} {}", capital(w))),
        _ => model.to_owned(),
    }
}

/// What Mike's own tests found of the models: a table for commands, and one
/// for jobs.
#[derive(Debug, Deserialize)]
struct Measured {
    commands: Table,
    jobs: Table,
}

#[derive(Debug, Deserialize)]
struct Table {
    /// The day, “2026-12-31”.
    date: String,
    models: Vec<Figures>,
}

/// How a model did: how many it got right, how long one usually took and
/// what one cost.
#[derive(Debug, PartialEq, Deserialize)]
struct Figures {
    who: String,
    model: String,
    right: u32,
    of: u32,
    seconds: f64,
    dollars: f64,
}

fn measured() -> &'static Measured {
    static MEASURED: OnceLock<Measured> = OnceLock::new();
    MEASURED.get_or_init(|| serde_json::from_str(include_str!("measured.json")).expect("tools/measured writes it, and a test reads it"))
}

/// “31 December 2026”, as the person's language writes it.
fn day(date: &str) -> String {
    let mut parts = date.split('-').map(|p| p.parse::<u32>().unwrap_or_default());
    let (year, month, day) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    olo_kit::clock::written_date(year as i32, month as u8, day as u8, false, true)
}

/// Whom Mike asks, as its settings write it: nothing for the usual model, for
/// the same one with jobs, or for no choice.
#[derive(Clone, Debug, Default, PartialEq)]
struct Choice {
    provider: String,
    operator: String,
    worker_provider: String,
    worker: String,
}

impl Choice {
    fn of(values: &settings::Values) -> Choice {
        Choice { provider: values.text("models.provider"), operator: values.text("models.operator"), worker_provider: values.text("models.worker_provider"), worker: values.text("models.worker") }
    }

    fn changes(&self, was: &Choice) -> Vec<(&'static str, String)> {
        let all = [
            ("models.provider", &self.provider, &was.provider),
            ("models.operator", &self.operator, &was.operator),
            ("models.worker_provider", &self.worker_provider, &was.worker_provider),
            ("models.worker", &self.worker, &was.worker),
        ];
        all.into_iter().filter(|(_, now, was)| now != was).map(|(setting, now, _)| (setting, now.clone())).collect()
    }

    /// Who does commands: who is chosen, or whom Mike asks without a choice.
    fn commands<'a>(&self, all: &'a [Provider]) -> Option<&'a Provider> {
        all.iter().find(|p| if self.provider.is_empty() { p.commands.is_some() } else { p.name == self.provider })
    }

    /// Who does jobs; none while nobody who can is chosen.
    fn jobs<'a>(&self, all: &'a [Provider]) -> Option<&'a Provider> {
        let who = if self.worker_provider.is_empty() { self.commands(all) } else { all.iter().find(|p| p.name == self.worker_provider) };
        who.filter(|p| p.worker.is_some())
    }

    /// The model for commands (or for `jobs`) of `p`, who does them.
    fn model(&self, p: &Provider, jobs: bool) -> String {
        let (named, usual) = if jobs { (&self.worker, &p.worker) } else { (&self.operator, &p.operator) };
        if named.is_empty() { usual.clone().or_else(|| p.commands.clone().filter(|_| !jobs)).unwrap_or_default() } else { named.clone() }
    }

    /// Has `name` do commands with a good model, and jobs too unless somebody
    /// else does those. Choosing who it was brings back what was chosen.
    fn ask(&mut self, all: &[Provider], was: &Choice, name: &str) {
        let Some(p) = all.iter().find(|p| p.name == name) else { return };
        let before = was.commands(all).is_some_and(|p| p.name == name);
        (self.provider, self.operator) = if before {
            (was.provider.clone(), was.operator.clone())
        } else {
            (name.to_owned(), if p.operator.is_some() { String::new() } else { p.models.first().cloned().unwrap_or_default() })
        };
        if self.worker_provider == name {
            self.worker_provider.clear();
        } else if self.worker_provider.is_empty() {
            self.worker = if before && was.worker_provider.is_empty() { was.worker.clone() } else { String::new() };
        }
    }

    /// Has `name` do jobs; nothing for whoever does commands.
    fn ask_for_jobs(&mut self, all: &[Provider], was: &Choice, name: &str) {
        let same = self.commands(all).is_some_and(|p| p.name == name);
        if self.jobs(all).is_some_and(|p| p.name == name) && !name.is_empty() {
            return;
        }
        self.worker_provider = if same { String::new() } else { name.to_owned() };
        self.worker = if self.worker_provider == was.worker_provider && self.provider == was.provider { was.worker.clone() } else { String::new() };
    }

    /// Has `who` do it with `model`.
    fn ask_with(&mut self, all: &[Provider], was: &Choice, who: &str, model: &str, jobs: bool) {
        let doing = if jobs { self.jobs(all) } else { self.commands(all) };
        if doing.is_none_or(|p| p.name != who) {
            if jobs { self.ask_for_jobs(all, was, who) } else { self.ask(all, was, who) }
        }
        let usual = all.iter().find(|p| p.name == who).and_then(|p| if jobs { p.worker.as_deref() } else { p.operator.as_deref() });
        let (to, was) = if jobs { (&mut self.worker, &was.worker) } else { (&mut self.operator, &was.operator) };
        // (The usual one needs no name, unless the person wrote it down.)
        *to = if was == model || usual != Some(model) { model.to_owned() } else { String::new() };
    }
}

/// One of Which models.
struct Row<'a> {
    who: &'a Provider,
    model: String,
    figures: Option<&'static Figures>,
}

/// The most models of one that has many: the others are for Other….
const MOST_MODELS: usize = 6;

/// The models that were measured, with who has them.
fn compared<'a>(all: &'a [Provider], table: &'static Table) -> Vec<Row<'a>> {
    table.models.iter().filter_map(|f| Some(Row { who: all.iter().find(|p| p.name == f.who)?, model: f.model.clone(), figures: Some(f) })).collect()
}

/// The models of `p` to choose from: those that were measured, and then the
/// others it is known to have.
fn rows<'a>(all: &'a [Provider], table: &'static Table, p: &'a Provider, jobs: bool) -> Vec<Row<'a>> {
    let mut rows: Vec<Row> = compared(all, table).into_iter().filter(|r| r.who.name == p.name).collect();
    let usual = if jobs { &p.worker } else { &p.operator };
    // (What it says it has may do no jobs.)
    for model in usual.iter().chain(p.models.iter().take(if jobs { 0 } else { MOST_MODELS })) {
        if !rows.iter().any(|r| r.model == *model) {
            rows.push(Row { who: p, model: model.clone(), figures: None });
        }
    }
    rows
}

/// Where what is on Mike's screen goes, said before it goes there.
fn goes(commands: Option<&Provider>, jobs: Option<&Provider>) -> String {
    let finds = tr!("A job also sends what it finds in your services.");
    // (`src/brain.rs` asks for it with each request.)
    let passed_on = tr!("OpenRouter passes it on to the company that runs the model. Mike allows only those that don’t train on it, and that keep it only to look for abuse, if at all.");
    match (commands, jobs) {
        (None, _) => tr!("Nothing on Mike’s screen goes anywhere until you choose.").to_owned(),
        (Some(c), None) if c.name == "openrouter" => format!("{} {passed_on}", tr!("What is on Mike’s screen goes to {} with each command that needs a model.", c.called)),
        (Some(c), None) => tr!("What is on Mike’s screen goes to {} with each command that needs a model.", c.called),
        (Some(c), Some(j)) if c.name == j.name => format!("{} {finds}", tr!("What is on Mike’s screen goes to {} with each command that needs a model.", c.called)),
        (Some(c), Some(j)) => {
            let both = tr!("What is on Mike’s screen goes to {} with each command that needs a model, and to {} with a job.", c.called, j.called);
            if c.name == "openrouter" { format!("{both} {finds} {passed_on}") } else { format!("{both} {finds}") }
        }
    }
}

/// How whoever is asked did this week.
fn this_week(p: &Provider) -> Option<String> {
    let week = p.week.as_ref().filter(|w| w.commands > 0)?;
    let mut parts = vec![words::count(week.commands, "1 command", "{n} commands")];
    if !p.free {
        parts.push(crate::feed::dollars(week.dollars));
    }
    parts.extend(week.ms.map(|ms| tr!("usually {} s", seconds(ms))));
    Some(tr!("This week: {}", parts.join(", ")))
}

fn ask(words: &[&str], given: Option<&str>) -> Result<String, String> {
    services::program("providers", words, given)
}

fn read() -> Result<Vec<Provider>, String> {
    serde_json::from_str(&ask(&["json"], None)?).map_err(|e| e.to_string())
}

fn tried(said: Result<String, String>) -> Tried {
    let failed = |why: String| Tried { trouble: Some(Trouble::Other), problem: Some(why), ..Tried::default() };
    said.map_or_else(failed, |said| serde_json::from_str(&said).unwrap_or_else(|e| failed(e.to_string())))
}

fn page(address: &str) {
    if address.starts_with("https://") {
        let _ = open(&Target::Url(address.to_owned()));
    }
}

#[derive(Clone)]
pub enum Msg {
    /// The tab is shown: who there is, and how each is.
    Shown,
    Read(Result<Vec<Provider>, String>),
    Selected,
    /// A key, for the one with this name if it is for one.
    Add(Option<String>),
    /// A key for who is to speak for Mike, which isn't to be asked for that.
    AddToSpeak(String),
    /// The window for a key closed; whom it added.
    Added(Option<String>),
    Remove,
    Removing(String),
    Removed(Result<(), String>),
    Try,
    Tried(String, Tried),
    /// Who does commands, and who jobs, by name.
    Ask(String),
    AskForJobs(String),
    /// Whether somebody else does jobs.
    Another(bool),
    /// Which models, unfolded or not.
    Which(bool),
    /// Who does it with which model; `true` for jobs.
    With(String, String, bool),
    Other(bool),
    /// Another model's name was typed; Return was pressed there.
    Typed(bool),
    Entered,
    Sent,
    /// The models of everyone beside each other.
    Compare,
}

/// The tab's page.
pub struct Models {
    /// Where Return in a field goes: the dialog's Save.
    save: Messenger<settings::Msg>,
    /// None until they are read.
    all: Option<Vec<Provider>>,
    list: ListModel,
    selected: Option<String>,
    was: Choice,
    now: Choice,
    which: bool,
    /// Other… is chosen, for commands and for jobs, and what is typed there.
    other: [bool; 2],
    typed: [Child<TextField>; 2],
    goes: Child<LinkText>,
    adding: bool,
    /// A key is to be added once it is known who there is: for whom.
    add: Option<Option<String>>,
    /// Who was added, to be asked when nobody is; and whether the key is
    /// only for speaking.
    added: Option<String>,
    to_speak: bool,
    /// Who is being tried, and what came of the last.
    trying: Option<String>,
    tried: Option<(String, Tried)>,
    error: Option<String>,
}

/// How many the list has room for: those Mike knows, and a few more.
const ROWS: (usize, usize) = (5, 8);
/// Where the menus begin, and how wide they are.
const DIVIDER: f32 = 102.0;
const MENU: f32 = 130.0;
/// Which models: how far in, and where its columns begin.
const INDENT: f32 = 14.0;
const COLUMNS: [f32; 3] = [186.0, 100.0, 112.0];
/// What the field for an address shows while it is empty.
const EXAMPLE: &str = "https://example.com/v1";
/// The room the page has inside the dialog.
pub const WIDTH: f32 = 514.0;

impl Models {
    pub fn new(values: &settings::Values, save: Messenger<settings::Msg>, cx: &mut Cx<Self>) -> Models {
        let was = Choice::of(values);
        let typed = [("Model for commands", false), ("Model for jobs", true)].map(|(name, jobs)| {
            let field = text_field(cx, |f| f.name(words::of(name)).max_len(200).no_controls());
            cx.subscribe(&field, move |_, e: &TextFieldEvent, cx| cx.send(if matches!(e, TextFieldEvent::Entered) { Msg::Entered } else { Msg::Typed(jobs) }));
            field
        });
        let goes = link_text(cx, "goes");
        cx.subscribe(&goes, |_, e: &LinkTextEvent, cx| {
            let LinkTextEvent::Go { .. } = e;
            cx.send(Msg::Sent);
        });
        Models {
            save,
            all: None,
            list: ListModel::new(false),
            selected: None,
            now: was.clone(),
            was,
            which: false,
            other: [false; 2],
            typed,
            goes,
            adding: false,
            add: None,
            added: None,
            to_speak: false,
            trying: None,
            tried: None,
            error: None,
        }
    }

    /// What Save writes; else what is still to be filled in.
    pub fn changes(&self) -> Result<Vec<(&'static str, String)>, String> {
        let all = self.all.as_deref().unwrap_or_default();
        let nameless = |jobs: bool, p: Option<&Provider>| p.is_some_and(|p| self.now.model(p, jobs).is_empty());
        let changes = self.now.changes(&self.was);
        if !changes.is_empty() && (nameless(false, self.now.commands(all)) || self.other[0] && self.now.operator.is_empty() || self.other[1] && self.now.worker.is_empty()) {
            return Err(tr!("Name the model that Mike should ask.").into());
        }
        Ok(changes)
    }

    fn chosen(&self) -> Option<&Provider> {
        self.all.as_ref()?.iter().find(|p| Some(&p.name) == self.selected.as_ref())
    }

    /// Those the menus have: who is ready, and who is chosen however they are.
    fn choices(&self, jobs: bool) -> Vec<&Provider> {
        let all = self.all.as_deref().unwrap_or_default();
        let now = if jobs { self.now.jobs(all) } else { self.now.commands(all) }.map(|p| p.name.as_str());
        all.iter().filter(|p| Some(p.name.as_str()) == now || p.trouble.is_none() && (!jobs || p.worker.is_some())).collect()
    }

    /// After a choice: what is typed belongs to it, and a model nobody named
    /// is asked for.
    fn settle(&mut self, cx: &mut Cx<Self>) {
        let Some(all) = &self.all else { return };
        for (i, table) in [&measured().commands, &measured().jobs].into_iter().enumerate() {
            let jobs = i == 1;
            let who = if jobs { self.now.jobs(all) } else { self.now.commands(all) };
            let model = who.map(|p| self.now.model(p, jobs)).unwrap_or_default();
            let listed = who.is_some_and(|w| rows(all, table, w, jobs).iter().any(|r| r.model == model));
            self.other[i] = who.is_some() && !listed;
            if self.other[i] {
                self.typed[i].update(cx, |f, cx| f.set_text(&model, cx));
                self.which |= model.is_empty();
            }
        }
    }

    fn open_add(&mut self, who: Option<String>, cx: &mut Cx<Self>) {
        let Some(all) = self.all.clone() else {
            self.add = Some(who);
            return;
        };
        if !self.adding {
            let to = cx.messenger();
            self.adding = open_window_here(cx, Add::options(), move |cx| Add::new(to, all, who, cx)).is_some();
        }
    }
}

impl View for Models {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        let all = self.all.clone().unwrap_or_default();
        match message {
            Msg::Shown => {
                cx.work(read, Msg::Read);
                return;
            }
            Msg::Read(Ok(mut all)) => {
                // Whom the settings name and nobody knows is there to be seen.
                for name in [&self.was.provider, &self.was.worker_provider] {
                    if !name.is_empty() && !all.iter().any(|p| p.name == *name) {
                        let problem = tr!("Mike knows no one called {}.", name);
                        all.push(Provider { name: name.clone(), title: name.clone(), called: name.clone(), trouble: Some(Trouble::Other), problem: Some(problem), ..Provider::default() });
                    }
                }
                if let Some(name) = self.added.take()
                    && self.now.commands(&all).is_none_or(|p| p.trouble == Some(Trouble::NoKey))
                {
                    self.now.ask(&all, &self.was, &name);
                }
                let row = all.iter().position(|p| Some(&p.name) == self.selected.as_ref()).or_else(|| all.iter().position(|p| self.now.commands(&all) == Some(p))).unwrap_or(0);
                self.selected = all.get(row).map(|p| p.name.clone());
                self.list.state_mut().selected.clear();
                self.list.select_row(row);
                self.all = Some(all);
                self.settle(cx);
                self.save.send(settings::Msg::Keys);
                if let Some(who) = self.add.take() {
                    self.open_add(who, cx);
                }
            }
            Msg::Read(Err(why)) => self.error = Some(why),
            Msg::Selected => {
                self.selected = self.list.selected_row().and_then(|r| all.get(r)).map(|p| p.name.clone());
                self.error = None;
            }
            Msg::Add(who) => {
                (self.error, self.to_speak) = (None, false);
                self.open_add(who, cx);
            }
            Msg::AddToSpeak(who) => {
                self.to_speak = true;
                if self.all.is_none() {
                    cx.work(read, Msg::Read);
                }
                self.open_add(Some(who), cx);
            }
            Msg::Added(name) => {
                self.adding = false;
                if name.is_some() {
                    self.selected.clone_from(&name);
                    (self.added, self.tried) = (name.filter(|_| !self.to_speak), None);
                    cx.work(read, Msg::Read);
                }
            }
            Msg::Remove => {
                let Some(p) = self.chosen() else { return };
                let (to, name) = (cx.messenger(), p.name.clone());
                let (asks, then) = match &p.bills {
                    _ if p.own => (tr!("Remove {}?", p.called), tr!("Mike forgets its address and its key.").to_owned()),
                    Some(bills) => (tr!("Remove the key for {}?", p.called), tr!("Mike deletes the file it is in. At {} the key goes on working until you delete it there.", bills)),
                    None => (tr!("Remove the key for {}?", p.called), String::new()),
                };
                open_alert(cx, tr!("Remove Key"), "warning", format!("{asks}\n\n{then}").trim(), &["Cancel", "Remove"], move |choice, _| {
                    if *choice == Some(1) {
                        to.send(Msg::Removing(name.clone()));
                    }
                });
                return;
            }
            Msg::Removing(name) => {
                (self.error, self.tried) = (None, None);
                cx.work(move || ask(&["remove", &name], None).map(|_| hub().again()), Msg::Removed);
            }
            Msg::Removed(how) => {
                self.error = how.err();
                cx.work(read, Msg::Read);
            }
            Msg::Try => {
                let Some(p) = self.chosen().filter(|_| self.trying.is_none()) else { return };
                let (name, same) = (p.name.clone(), self.now.commands(&all).is_some_and(|c| c.name == p.name));
                // (With the model that is chosen here, also before Save.)
                let model = if same || p.operator.is_none() { Some(self.now.model(p, false)).filter(|m| same && !m.is_empty()).or_else(|| p.models.first().cloned()) } else { None };
                (self.error, self.tried, self.trying) = (None, None, Some(name.clone()));
                cx.work(
                    move || {
                        let words: Vec<&str> = ["check", &name].into_iter().chain(model.as_deref()).collect();
                        (tried(ask(&words, None)), name)
                    },
                    |(tried, name)| Msg::Tried(name, tried),
                );
            }
            Msg::Tried(name, tried) => {
                self.trying = None;
                self.tried = Some((name, tried));
            }
            Msg::Ask(name) => {
                self.now.ask(&all, &self.was, &name);
                self.settle(cx);
            }
            Msg::AskForJobs(name) => {
                self.now.ask_for_jobs(&all, &self.was, &name);
                self.settle(cx);
            }
            Msg::Another(on) => {
                let other = self.choices(true).into_iter().find(|p| self.now.commands(&all).is_none_or(|c| c.name != p.name)).map(|p| p.name.clone());
                let was = Some(self.was.worker_provider.clone()).filter(|w| !w.is_empty() && self.choices(true).iter().any(|p| p.name == *w));
                self.now.ask_for_jobs(&all, &self.was, &if on { was.or(other).unwrap_or_default() } else { self.now.commands(&all).map(|p| p.name.clone()).unwrap_or_default() });
                self.settle(cx);
            }
            Msg::Which(open) => self.which = open,
            Msg::With(who, model, jobs) => {
                self.now.ask_with(&all, &self.was, &who, &model, jobs);
                self.settle(cx);
            }
            Msg::Other(jobs) => {
                let i = usize::from(jobs);
                self.other[i] = true;
                // (A model's name as this one writes them.)
                let who = if jobs { self.now.jobs(&all) } else { self.now.commands(&all) };
                let like = who.and_then(|p| if jobs { p.worker.clone() } else { p.operator.clone() }.filter(|m| !m.is_empty()).or_else(|| p.models.first().cloned()));
                self.typed[i].update(cx, |f, cx| {
                    f.set_hint(like.unwrap_or_default(), cx);
                    f.set_text("", cx);
                });
                self.typed[i].focus(cx);
                if jobs { self.now.worker.clear() } else { self.now.operator.clear() }
            }
            Msg::Typed(jobs) => {
                let i = usize::from(jobs);
                if !self.other[i] {
                    return;
                }
                let name = self.typed[i].read(cx).text().trim().to_owned();
                if jobs { self.now.worker = name } else { self.now.operator = name }
            }
            Msg::Entered => {
                self.save.send(settings::Msg::Save);
                return;
            }
            Msg::Sent => {
                let who = self.now.commands(&all).map(|p| p.called.clone());
                open_window_here(cx, Sent::options(), move |cx| Sent::new(who, cx));
            }
            Msg::Compare => {
                let all = self.all.clone().unwrap_or_default();
                let with = |p: Option<&Provider>, jobs: bool| p.map(|p| (p.name.clone(), self.now.model(p, jobs)));
                let now = [with(self.now.commands(&all), false), with(self.now.jobs(&all), true)];
                open_window_here(cx, Compared::options(), move |_| Compared { all, now, focus: FocusHandle::new() });
                return;
            }
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let all = self.all.clone().unwrap_or_default();
        let columns = vec![Column::new("Who", 262.0).no_sort(), Column::new("State", 200.0).no_sort()];
        let list = ColumnListView::new(cx, "models", &self.list, columns, all.len(), |v: &Models, cell, g| {
            let Some(p) = v.all.as_ref().and_then(|all| all.get(cell.row)) else { return };
            match cell.column {
                0 => cell.text(g, words::of_text(&p.title)),
                _ => cell.text(g, state(p)),
            }
        })
        .type_select(|v: &Models, row| v.all.as_ref().and_then(|all| all.get(row)).map(|p| p.title.clone()).unwrap_or_default().into())
        .empty_text(if self.all.is_some() { "" } else { tr!("Checking…") })
        .on_select(cx.msg(Msg::Selected));
        let chosen = self.chosen();
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(Button::new("Add a Key…").id("add-key").enabled(!self.adding && self.all.is_some()).on_click(cx.msg(Msg::Add(None))))
            .child(Button::new("Remove…").id("remove-key").enabled(chosen.is_some_and(|p| p.own || p.key.as_deref() == Some("file"))).on_click(cx.msg(Msg::Remove)))
            .child(Button::new("Try It").id("try").min_width(m::BUTTON_MIN_WIDTH).enabled(self.trying.is_none() && chosen.is_some_and(|p| p.trouble.is_none())).on_click(cx.msg(Msg::Try)));
        let mut page = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(StringView::new("Mike does much by itself. For the rest it asks a model.").dim(true).wrap(true))
            .child(div().w_full().h(px(list_height(all.len().clamp(ROWS.0, ROWS.1), m::LIST_ROW, true))).child(list))
            .child(buttons);
        // What came of trying the one that is selected, or what is wrong.
        if let Some(p) = chosen {
            if self.trying.as_ref() == Some(&p.name) {
                page = page.child(StringView::new(tr!("Asking {}…", p.called)).dim(true));
            } else if let Some((_, tried)) = self.tried.as_ref().filter(|(name, _)| *name == p.name) {
                let said = outcome(tried, &p.called);
                page = page.child(if tried.trouble.is_some() || !tried.right { inline_error(said).into_any_element() } else { StringView::new(said).wrap(true).into_any_element() });
            } else if p.trouble == Some(Trouble::Other) {
                page = page.child(inline_error(wrong(Trouble::Other, &p.called, p.problem.as_deref())));
            }
        }
        if let Some(why) = &self.error {
            page = page.child(inline_error(why.clone()));
        }
        let (commands, jobs) = (self.now.commands(&all), self.now.jobs(&all));
        page = page.children(self.who(&all, commands, jobs, cx));
        if commands.is_some() {
            page = page.child(div().flex().child(PaneSwitch::new(tr!("Which models"), self.which).id("which").on_toggle(cx.msg_with(|on: &bool| Msg::Which(*on)))));
            if self.which {
                page = page.child(self.which(&all, commands, jobs, cx));
            }
        }
        if self.all.is_some() {
            let said = goes(commands, jobs);
            let see = if commands.is_some() { tr!("See What Is Sent…") } else { tr!("See What Would Be Sent…") };
            let text = format!("{said} {see}");
            let link = WordsLink { range: said.len() + 1..text.len(), target: "sent".into(), tip: "".into(), kind: LinkKind::Place, written: false };
            let look = LinkLook { dim: true, width: WIDTH, ..LinkLook::default() };
            self.goes.update(cx, |g, cx| g.set(Words { text, links: vec![link], ..Words::default() }, look, cx));
            page = page.child(self.goes.element());
        }
        page.into_element()
    }
}

/// `label` before what it is of, where the menus begin.
fn labelled(label: &'static str) -> impl olo_kit::ParentElement + olo_kit::IntoElement {
    div().flex().items_center().child(div().w(px(DIVIDER)).flex_shrink_0().child(StringView::new(words::of(label))))
}

/// What belongs to the control above it.
fn about(words: impl Into<SharedString>) -> Element {
    div().pl(px(DIVIDER)).child(StringView::new(words).dim(true).wrap(true)).into_element()
}

/// A line of a table of models, and one of its cells.
fn row() -> impl olo_kit::ParentElement + olo_kit::IntoElement {
    div().flex().items_center().min_h(px(m::MARK_ROW))
}

fn cell(at: usize, words: StringView) -> Element {
    div().w(px(COLUMNS.get(at).copied().unwrap_or(WIDTH - INDENT - COLUMNS.iter().sum::<f32>()))).flex_shrink_0().child(words).into_element()
}

/// What its columns are.
fn heads(jobs: bool) -> Element {
    let heads = if jobs { ["For jobs:", "Jobs right", "Time for a job", "10 jobs cost"] } else { ["For commands:", "Tasks right", "Time for a task", "100 tasks cost"] };
    let head = |at: usize| StringView::new(words::of(heads[at])).dim(true).small(true);
    row().child(cell(0, StringView::new(words::of(heads[0])))).children((1..4).map(|at| cell(at, head(at)))).into_element()
}

/// How a model did, in the cells after its name.
fn results(figures: Option<&Figures>, jobs: bool) -> Vec<Element> {
    let Some(f) = figures else { return vec![StringView::new("not measured").dim(true).into_element()] };
    let many = if jobs { 10.0 } else { 100.0 };
    vec![cell(1, StringView::new(tr!("{} of {}", f.right, f.of))), cell(2, StringView::new(format!("{:.1} s", f.seconds))), cell(3, StringView::new(format!("${:.2}", f.dollars * many)))]
}

/// Whose figures they are, and of when.
fn tested(t: &Table) -> Element {
    StringView::new(tr!("From Mike’s own tests, {}.", day(&t.date))).dim(true).small(true).into_element()
}

impl Models {
    /// Who does commands, and who jobs.
    fn who(&self, all: &[Provider], commands: Option<&Provider>, jobs: Option<&Provider>, cx: &Cx<Self>) -> Vec<Element> {
        if self.all.is_none() {
            return Vec::new();
        }
        let menu = |id: &'static str, name: &'static str, who: Vec<&Provider>, now: Option<&Provider>, does: fn(String) -> Msg| {
            // (No one is there only while it is so.)
            let mut names: Vec<String> = who.iter().map(|p| p.name.clone()).collect();
            let mut said: Vec<SharedString> = who.iter().map(|p| p.called.clone().into()).collect();
            if now.is_none() {
                names.insert(0, String::new());
                said.insert(0, tr!("No one yet").into());
            }
            let at = now.and_then(|n| names.iter().position(|w| *w == n.name)).unwrap_or(0);
            MenuField::new(id, said, at).name(words::of(name)).width(MENU).on_change(cx.msg_with(move |i: &usize| does(names[*i].clone())))
        };
        let beside = match commands {
            None => Some(tr!("Mike does only what it can by itself.").to_owned()),
            Some(p) => this_week(p),
        };
        let asks = labelled("Mike asks:").child(menu("asks", "Mike asks", self.choices(false), commands, Msg::Ask));
        let asks = asks.children(beside.map(|b| div().pl(px(m::STACK)).flex_1().min_w_0().child(StringView::new(b).dim(true).wrap(true))));
        let mut parts = vec![asks.into_element()];
        let Some(c) = commands else { return parts };
        parts.push(about("Does what Mike can’t work out by itself, such as “make this sound friendlier”."));
        parts.extend(c.trouble.map(|t| div().pl(px(DIVIDER)).child(inline_warning(wrong(t, &c.called, c.problem.as_deref()))).into_element()));
        let does = tr!("A job takes several steps, such as looking something up and writing a mail about it.");
        let others = self.choices(true).iter().any(|p| p.name != c.name);
        let forced = c.worker.is_none();
        let another = forced || !self.now.worker_provider.is_empty();
        if !forced && (others || another) {
            let check = CheckBox::new("Another for jobs", another).id("another").on_toggle(cx.msg_with(|on: &bool| Msg::Another(*on)));
            parts.push(div().pl(px(DIVIDER)).child(check.description(does)).into_element());
        }
        if another {
            parts.push(labelled("For jobs:").child(menu("asks-for-jobs", "For jobs", self.choices(true), jobs, Msg::AskForJobs)).into_element());
            if forced {
                parts.push(about(format!("{} {does}", tr!("{} can’t do jobs with Mike.", c.called))));
            }
            let theirs = jobs.or_else(|| all.iter().find(|p| p.name == self.now.worker_provider)).filter(|j| j.name != c.name);
            parts.extend(theirs.and_then(|j| Some(div().pl(px(DIVIDER)).child(inline_warning(wrong(j.trouble?, &j.called, j.problem.as_deref()))).into_element())));
        }
        parts
    }

    /// The models to choose from and how each did in Mike's own tests.
    fn which(&self, all: &[Provider], commands: Option<&Provider>, jobs: Option<&Provider>, cx: &Cx<Self>) -> Element {
        let all_measured = measured();
        let mut col = div().pl(px(INDENT)).flex().flex_col().gap(px(m::STACK));
        for (i, (table, who)) in [(&all_measured.commands, commands), (&all_measured.jobs, jobs)].into_iter().enumerate() {
            let is_for_jobs = i == 1;
            // (While nobody does jobs, that is chosen first.)
            let Some(who) = who else { continue };
            col = col.child(self.table(all, table, who, is_for_jobs, cx));
            if is_for_jobs || jobs.is_none() || all_measured.jobs.date != table.date {
                col = col.child(tested(table));
            }
        }
        col.child(div().flex().child(LinkButton::new("Compare With Others…").id("compare").on_click(cx.msg(Msg::Compare)))).into_element()
    }

    fn table(&self, all: &[Provider], table: &'static Table, who: &Provider, jobs: bool, cx: &Cx<Self>) -> Element {
        let i = usize::from(jobs);
        let model = self.now.model(who, jobs);
        let mut col = div().flex().flex_col().child(heads(jobs));
        for r in rows(all, table, who, jobs) {
            let chosen = !self.other[i] && r.model == model;
            let mark = RadioButton::new(SharedString::from(known_as(&r.model)), chosen)
                .id(format!("{}-{}-{}", if jobs { "job" } else { "command" }, r.who.name, r.model))
                .enabled(chosen || r.who.trouble.is_none())
                .on_select(cx.msg(Msg::With(r.who.name.clone(), r.model.clone(), jobs)));
            col = col.child(row().child(div().w(px(COLUMNS[0])).flex_shrink_0().flex().child(mark)).children(results(r.figures, jobs)));
        }
        let other = RadioButton::new(tr!("Other…"), self.other[i]).id(if jobs { "job-other" } else { "command-other" }).on_select(cx.msg(Msg::Other(jobs)));
        col = col.child(row().child(div().w(px(COLUMNS[0])).flex_shrink_0().flex().child(other)).child(StringView::new("not measured").dim(true)));
        if self.other[i] {
            col = col.child(div().pl(px(RadioButton::LABEL_INSET)).w(px(300.0)).child(TextControl::new(cx, &self.typed[i])));
        }
        col.into_element()
    }
}

#[derive(Clone)]
enum Input {
    Typed,
    /// Nothing was typed for a moment since this turn.
    Pause(u64),
    Tried(u64, Tried),
    /// The provider's page for a new key.
    Get,
    Elsewhere,
    Free(bool),
    Add,
    Added(Result<String, String>),
    Cancel,
}

/// How long after the last letter a key is tried. (Pasted, it is whole.)
const PAUSE: Duration = Duration::from_millis(400);
/// Shorter than this it isn't a key yet.
const A_KEY: usize = 20;

/// The window for a key.
struct Add {
    to: Messenger<Msg>,
    all: Vec<Provider>,
    /// Whom it is for, when that is known before there is a key.
    who: Option<String>,
    key: Child<TextField>,
    /// Another address is given with it.
    elsewhere: bool,
    url: Child<TextField>,
    name: Child<TextField>,
    free: bool,
    /// Which text of the key is being tried, or was.
    turn: u64,
    trying: bool,
    tried: Option<Tried>,
    /// Add was chosen before the answer was there.
    then_add: bool,
    get: Child<LinkText>,
    adding: bool,
    added: Option<String>,
    error: Option<String>,
    focus: FocusHandle,
}

impl Add {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Add a Key", 420.0, 1.0).dialog().child() }
    }

    fn new(to: Messenger<Msg>, all: Vec<Provider>, who: Option<String>, cx: &mut Cx<Self>) -> Add {
        let key = text_field(cx, |f| f.name("Key").max_len(4000).no_controls().password(true).secret(true));
        let url = text_field(cx, |f| f.name("Address").max_len(2000).no_controls().hint(EXAMPLE));
        let name = text_field(cx, |f| f.name("Name").max_len(32).no_controls());
        for field in [&key, &url, &name] {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| match e {
                TextFieldEvent::Entered => cx.send(Input::Add),
                TextFieldEvent::Changed => cx.send(Input::Typed),
                TextFieldEvent::Typed(_) => {}
            });
        }
        key.focus(cx);
        Add {
            to,
            all,
            who,
            key,
            elsewhere: false,
            url,
            name,
            free: false,
            turn: 0,
            trying: false,
            tried: None,
            then_add: false,
            get: link_text(cx, "get-a-key"),
            adding: false,
            added: None,
            error: None,
            focus: FocusHandle::new(),
        }
    }

    fn text(&self, field: &Child<TextField>, cx: &Cx<Self>) -> String {
        field.read(cx).text().trim().to_owned()
    }

    /// What `mike providers add` is given; none while something is still to
    /// be filled in, or the key was refused.
    fn given(&self, cx: &Cx<Self>) -> Option<(String, serde_json::Value)> {
        let key = self.text(&self.key, cx);
        if self.elsewhere {
            let url = Some(self.text(&self.url, cx)).filter(|u| u.contains("://"))?;
            let name = Some(self.text(&self.name, cx)).filter(|n| !n.is_empty()).or_else(|| name_of(&url))?;
            return Some((name, serde_json::json!({ "url": url, "key": key, "free": self.free })));
        }
        let refused = self.tried.as_ref().is_some_and(|t| t.trouble == Some(Trouble::Key));
        let whose = whose(&self.all, &key).filter(|_| key.len() >= A_KEY && !refused)?;
        Some((whose.name.clone(), serde_json::json!({ "key": key })))
    }
}

/// Whose key this is, by how it begins.
fn whose<'a>(all: &'a [Provider], key: &str) -> Option<&'a Provider> {
    all.iter().filter(|p| p.begins.as_ref().is_some_and(|b| key.starts_with(b.as_str()))).max_by_key(|p| p.begins.as_ref().map(String::len))
}

/// A name for the server at `url`: `example-com` for one at
/// https://api.example.com/v1.
fn name_of(url: &str) -> Option<String> {
    let host = url.split_once("://")?.1.split(['/', '?', '#']).next()?.rsplit('@').next()?.split(':').next()?;
    let host = host.trim_start_matches("api.").trim_start_matches("www.");
    let name: String = host.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(32).collect();
    Some(name.trim_matches('-').to_owned()).filter(|n| !n.is_empty())
}

/// What a key is, by whose it is.
fn is_a_key(p: &Provider) -> String {
    match p.name.as_str() {
        "claude" => tr!("This is a Claude key.").to_owned(),
        "openai" => tr!("This is an OpenAI key.").to_owned(),
        _ => tr!("This is a key for {}.", p.called),
    }
}

/// However it closes, the tab hears of it.
impl Drop for Add {
    fn drop(&mut self) {
        self.to.send(Msg::Added(self.added.take()));
    }
}

impl View for Add {
    type Message = Input;

    fn message(&mut self, message: Input, cx: &mut Cx<Self>) {
        match message {
            Input::Typed => {
                self.turn += 1;
                (self.trying, self.tried, self.then_add, self.error) = (false, None, false, None);
                let key = self.text(&self.key, cx);
                if !self.elsewhere && key.len() >= A_KEY && whose(&self.all, &key).is_some() {
                    cx.after(PAUSE, Input::Pause(self.turn));
                }
            }
            Input::Pause(turn) => {
                let Some((name, _)) = self.given(cx).filter(|_| turn == self.turn && !self.elsewhere && !self.trying && !self.adding && self.tried.is_none()) else { return };
                let key = self.text(&self.key, cx);
                self.trying = true;
                cx.work(move || tried(ask(&["try", &name], Some(&key))), move |tried| Input::Tried(turn, tried));
            }
            Input::Tried(turn, tried) if turn == self.turn => {
                self.trying = false;
                self.tried = Some(tried);
                if std::mem::take(&mut self.then_add) {
                    cx.send(Input::Add);
                }
            }
            Input::Tried(..) => return,
            Input::Get => {
                let key = self.text(&self.key, cx);
                if let Some(p) = whose(&self.all, &key).or_else(|| self.all.iter().find(|p| Some(&p.name) == self.who.as_ref())) {
                    page(p.keys.as_deref().unwrap_or_default());
                }
                return;
            }
            Input::Elsewhere => {
                self.elsewhere = true;
                (self.trying, self.tried, self.then_add) = (false, None, false);
                self.turn += 1;
                self.url.focus(cx);
            }
            Input::Free(free) => self.free = free,
            Input::Add if self.adding => return,
            Input::Add => {
                let Some((name, given)) = self.given(cx) else { return };
                if !self.elsewhere && self.tried.is_none() {
                    // (Its answer comes in a moment, and may be a no.)
                    self.then_add = true;
                    cx.send(Input::Pause(self.turn));
                } else {
                    self.adding = true;
                    self.error = None;
                    cx.work(move || ask(&["add", &name], Some(&given.to_string())).map(|_| hub().again()).map(|()| name), Input::Added);
                }
            }
            Input::Added(Ok(name)) => {
                self.key.update(cx, |f, cx| f.clear_secret(cx));
                self.added = Some(name);
                cx.close_window();
            }
            Input::Added(Err(why)) => {
                self.adding = false;
                self.error = Some(why);
            }
            Input::Cancel => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let key = self.text(&self.key, cx);
        let theirs = whose(&self.all, &key);
        let dim = |words: SharedString| StringView::new(words).dim(true).wrap(true);
        let field = |label: &'static str, field: &Child<TextField>| div().flex().flex_col().gap(px(m::TIGHT)).child(StringView::new(words::of(label))).child(TextControl::new(cx, field));
        let mut form = div().w_full().p(px(m::WINDOW_INSET)).flex().flex_col().gap(px(m::STACK)).track_focus(&self.focus).on_key_down(cx.listener(|_: &mut Add, e: &KeyDownEvent, cx| {
            if e.keystroke.key == "escape" {
                cx.close_window();
            }
        }));
        if self.elsewhere {
            let named = name_of(&self.text(&self.url, cx)).unwrap_or_default();
            form = form
                .child(field("Address:", &self.url))
                .child(dim(tr!("Of a server with OpenAI’s Responses API.").into()))
                .child(field("Key, if it asks for one:", &self.key))
                .child(field("Name:", &self.name))
                .children((!named.is_empty() && self.text(&self.name, cx).is_empty()).then(|| dim(tr!("Without one it is called {}.", named).into())))
                .child(CheckBox::new("Nothing is paid for each call there", self.free).id("free").on_toggle(cx.msg_with(|on: &bool| Input::Free(*on))));
        } else {
            form = form.child(field("Paste a key:", &self.key));
            form = match (theirs, &self.tried) {
                (Some(p), Some(Tried { trouble: Some(t), problem, .. })) => {
                    let said = wrong(*t, &p.called, problem.as_deref());
                    form.child(if *t == Trouble::Key { inline_error(said).into_any_element() } else { inline_warning(said).into_any_element() })
                }
                (Some(p), tried) => {
                    let then = tried.as_ref().map(|t| tr!("It works: {} answered in {} s.", p.called, seconds(t.ms))).or(self.trying.then(|| tr!("Trying it…").to_owned()));
                    form.child(StringView::new([Some(is_a_key(p)), then].into_iter().flatten().collect::<Vec<_>>().join(" ")).wrap(true))
                }
                (None, _) if key.len() >= A_KEY => form.child(inline_warning(tr!("Mike doesn’t know whose key this is. Give its address too, with Another Address…."))),
                (None, _) => form,
            };
            let stays = tr!("It stays in a file only you can read.");
            form = form.child(dim(match theirs.and_then(|p| p.bills.as_ref()) {
                Some(bills) => format!("{stays} {}", tr!("{} bills you for what Mike asks.", bills)).into(),
                None => stays.into(),
            }));
            // Whose key to get: theirs, or any of those Mike knows.
            let one = theirs.is_some() || self.who.is_some();
            if !one {
                let from: Vec<&Provider> = self.all.iter().filter(|p| p.keys.is_some()).collect();
                let names: Vec<&str> = from.iter().map(|p| p.called.as_str()).collect();
                if let [a, b, c] = names[..] {
                    let text = tr!("Get one from {}, {} or {}.", a, b, c);
                    let links = from.iter().filter_map(|p| {
                        let at = text.find(p.called.as_str())?;
                        let page = p.keys.clone()?;
                        Some(WordsLink { range: at..at + p.called.len(), target: page.clone().into(), tip: page.into(), kind: LinkKind::Web, written: false })
                    });
                    let mut links: Vec<_> = links.collect();
                    links.sort_by_key(|l| l.range.start);
                    let look = LinkLook { width: 420.0 - 2.0 * m::WINDOW_INSET, ..LinkLook::default() };
                    self.get.update(cx, |g, cx| g.set(Words { text, links, ..Words::default() }, look, cx));
                    form = form.child(self.get.element());
                }
            }
            let link = |words: &'static str, id: &'static str, does: Input| LinkButton::new(words::of(words)).id(id).on_click(cx.msg(does));
            form = form.child(div().flex().gap(px(18.0)).children(one.then(|| link("Get a Key…", "get", Input::Get))).child(link("Another Address…", "elsewhere", Input::Elsewhere)));
        }
        if let Some(why) = &self.error {
            form = form.child(inline_error(why.clone()));
        }
        let ready = !self.adding && !self.then_add && self.given(cx).is_some();
        form.child(button_row().child(Button::new("Cancel").on_click(cx.msg(Input::Cancel))).child(Button::new("Add").default(true).enabled(ready).on_click(cx.msg(Input::Add)))).into_element()
    }
}

/// How the models of everyone did in Mike's own tests, to look at.
struct Compared {
    all: Vec<Provider>,
    /// Who does commands and jobs now, and with which model.
    now: [Option<(String, String)>; 2],
    focus: FocusHandle,
}

impl Compared {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Models Compared", WIDTH - INDENT + 2.0 * m::WINDOW_INSET, 200.0).dialog().child() }
    }
}

impl View for Compared {
    type Message = ();

    fn message(&mut self, (): (), cx: &mut Cx<Self>) {
        cx.close_window();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let both = measured();
        let table = |table: &'static Table, jobs: bool| {
            let now = self.now[usize::from(jobs)].as_ref();
            div().flex().flex_col().child(heads(jobs)).children(compared(&self.all, table).into_iter().map(|r| {
                let chosen = now.is_some_and(|(who, model)| *who == r.who.name && *model == r.model);
                // (Claude's have it in their names.)
                let whose = (r.who.name != "claude").then(|| div().min_w_0().flex_1().child(StringView::new(r.who.called.clone()).dim(true).small(true).cut(true)));
                let name = div().flex_shrink_0().child(StringView::new(known_as(&r.model)).bold(chosen));
                row().child(div().w(px(COLUMNS[0])).flex_shrink_0().flex().items_center().gap(px(m::TIGHT)).child(name).children(whose)).children(results(r.figures, jobs))
            }))
        };
        div()
            .size_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_: &mut Compared, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" {
                    cx.close_window();
                }
            }))
            .child(StringView::new("Each did the same tests. What you use now is in bold.").dim(true).wrap(true))
            .child(table(&both.commands, false))
            .children((both.commands.date != both.jobs.date).then(|| tested(&both.commands)))
            .child(table(&both.jobs, true))
            .child(tested(&both.jobs))
            .child(button_row().child(Button::new("Close").default(true).on_click(cx.msg(()))))
            .into_element()
    }
}

/// What is on Mike's screen now, as a model is told of it.
struct Sent {
    who: Option<String>,
    text: Child<TextView>,
    error: Option<String>,
    focus: FocusHandle,
}

#[derive(Clone)]
enum Seen {
    Read(Result<String, String>),
    Again,
    Close,
}

impl Sent {
    fn options() -> WindowOptions {
        WindowOptions::new("What Is Sent", 600.0, 480.0).dialog().child()
    }

    fn new(who: Option<String>, cx: &mut Cx<Self>) -> Sent {
        cx.send(Seen::Again);
        Sent { who, text: text_view(cx, |t| t.mono(true).size(style::SMALL_SIZE).wrap(true).links(false)), error: None, focus: FocusHandle::new() }
    }
}

impl View for Sent {
    type Message = Seen;

    fn message(&mut self, message: Seen, cx: &mut Cx<Self>) {
        match message {
            Seen::Again => {
                let screen = hub().core.screen().to_owned();
                cx.work(move || services::program("screen", &["text", "--screen", &screen], None), Seen::Read);
                return;
            }
            Seen::Read(Ok(text)) => {
                self.error = None;
                self.text.update(cx, |t, cx| t.set_text(text, None, cx));
            }
            Seen::Read(Err(why)) => self.error = Some(why),
            Seen::Close => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let about = match &self.who {
            Some(who) => tr!("This is Mike’s screen now, as {} reads it with a command. Your words go with it.", who),
            None => tr!("This is Mike’s screen now, as a model would read it with a command. Your words would go with it.").to_owned(),
        };
        div()
            .size_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_: &mut Sent, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" {
                    cx.close_window();
                }
            }))
            .child(StringView::new(about).dim(true).wrap(true))
            .child(div().w_full().flex_1().min_h(px(0.0)).child(&self.text))
            .children(self.error.clone().map(inline_error))
            .child(button_row().child(Button::new("Refresh").id("again").on_click(cx.msg(Seen::Again))).child(Button::new("Close").default(true).on_click(cx.msg(Seen::Close))))
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Mike's program tells them: Claude and OpenAI are ready, and so is
    /// Ollama with two models.
    fn all() -> Vec<Provider> {
        let all = r#"[
            {"name":"claude","title":"Claude","called":"Claude","key":"file","trouble":null,"operator":"claude-haiku-5-5","worker":"claude-sonnet-5-6","commands":"claude-haiku-5-5","jobs":"claude-sonnet-5-6","begins":"sk-ant-","bills":"Anthropic","week":{"commands":41,"dollars":0.04,"ms":912}},
            {"name":"openai","title":"OpenAI","called":"OpenAI","key":"file","operator":"gpt-6.1-terra","worker":"gpt-6.1-terra","begins":"sk-","bills":"OpenAI"},
            {"name":"openrouter","title":"OpenRouter","called":"OpenRouter","trouble":"no_key","operator":"anthropic/claude-haiku-5.5","worker":null,"begins":"sk-or-"},
            {"name":"olo","title":"ChatGPT, in Token Manager","called":"ChatGPT","trouble":"no_account","operator":"gpt-6.1-terra","free":true},
            {"name":"ollama","title":"Ollama, on this computer","called":"Ollama","models":["qwen3:8b","gemma4"],"free":true}
        ]"#;
        serde_json::from_str(all).unwrap()
    }

    fn names(all: &[Provider], c: &Choice) -> (String, String, String, String) {
        let name = |p: Option<&Provider>| p.map(|p| p.name.clone()).unwrap_or_default();
        let model = |p: Option<&Provider>, jobs| p.map(|p| c.model(p, jobs)).unwrap_or_default();
        (name(c.commands(all)), model(c.commands(all), false), name(c.jobs(all)), model(c.jobs(all), true))
    }

    /// One choice sets both, each with a good model; and back where it was,
    /// there is nothing to save.
    #[test]
    fn choosing_who_sets_commands_and_jobs() {
        let (all, was) = (all(), Choice::default());
        let mut now = was.clone();
        let says = |c: &str, cm: &str, j: &str, jm: &str| (c.to_owned(), cm.to_owned(), j.to_owned(), jm.to_owned());
        assert_eq!(names(&all, &now), says("claude", "claude-haiku-5-5", "claude", "claude-sonnet-5-6"));
        now.ask(&all, &was, "openai");
        assert_eq!(names(&all, &now), says("openai", "gpt-6.1-terra", "openai", "gpt-6.1-terra"));
        assert_eq!(now.changes(&was), [("models.provider", "openai".to_owned())]);
        // Another for jobs, and that same one for commands after all.
        now.ask_for_jobs(&all, &was, "claude");
        assert_eq!(names(&all, &now), says("openai", "gpt-6.1-terra", "claude", "claude-sonnet-5-6"));
        now.ask(&all, &was, "claude");
        assert_eq!(now.changes(&was), []);
        // Ollama has no usual model, and does no jobs: nobody is asked for
        // those unless the person says so.
        now.ask(&all, &was, "ollama");
        assert_eq!(names(&all, &now), says("ollama", "qwen3:8b", "", ""));
        assert_eq!(now.changes(&was), [("models.provider", "ollama".to_owned()), ("models.operator", "qwen3:8b".to_owned())]);
        now.ask_for_jobs(&all, &was, "openai");
        assert_eq!(names(&all, &now), says("ollama", "qwen3:8b", "openai", "gpt-6.1-terra"));
    }

    /// A model brings who has it along, and the usual one needs no name.
    #[test]
    fn choosing_a_model_sets_who_has_it() {
        let (all, was) = (all(), Choice { provider: "claude".into(), operator: "claude-opus-5-6".into(), ..Choice::default() });
        let mut now = was.clone();
        now.ask_with(&all, &was, "openai", "gpt-6-luna", false);
        assert_eq!(now, Choice { provider: "openai".into(), operator: "gpt-6-luna".into(), ..Choice::default() });
        now.ask_with(&all, &was, "openai", "gpt-6.1-terra", false);
        assert_eq!(now.operator, "");
        now.ask_with(&all, &was, "claude", "claude-sonnet-5-6", true);
        assert_eq!((now.worker_provider.as_str(), now.worker.as_str()), ("claude", ""));
        now.ask_with(&all, &was, "openai", "gpt-6.1-sol", true);
        assert_eq!((now.worker_provider.as_str(), now.worker.as_str()), ("", "gpt-6.1-sol"));
        // Back to Claude is back to what was chosen there.
        now.ask(&all, &was, "claude");
        assert_eq!(now, was);
        now.ask_with(&all, &was, "claude", "claude-haiku-5-5", false);
        assert_eq!(now.changes(&was), [("models.operator", String::new())]);
    }

    /// Only those of who does it. Those that were measured come first, and
    /// nothing is made up for the others.
    #[test]
    fn the_models_to_choose_from() {
        let all = all();
        let m = measured();
        assert!([&m.commands, &m.jobs].iter().all(|t| !t.models.is_empty() && t.date.len() == 10 && t.models.iter().all(|f| f.of > 0 && f.right <= f.of && f.seconds > 0.0)));
        let of = |who: &str, jobs: bool| {
            let who = all.iter().find(|p| p.name == who).unwrap();
            rows(&all, if jobs { &m.jobs } else { &m.commands }, who, jobs).into_iter().map(|r| (known_as(&r.model), r.figures.is_some())).collect::<Vec<_>>()
        };
        assert!(of("claude", false).iter().all(|(name, measured)| *measured && name.starts_with("Claude")) && of("claude", false)[0].0 == "Claude Haiku 5.5");
        assert!(of("openai", true).iter().all(|(name, measured)| *measured && name.starts_with("GPT")) && !of("openai", true).is_empty());
        assert_eq!(of("ollama", false), [("qwen3:8b".to_owned(), false), ("gemma4".to_owned(), false)]);
        // (Nobody's are left out of the comparison.)
        assert!([&m.commands, &m.jobs].iter().all(|t| compared(&all, t).len() == t.models.len()));
    }

    #[test]
    fn models_have_the_names_people_use() {
        for (model, said) in [
            ("claude-haiku-5-5", "Claude Haiku 5.5"),
            ("claude-sonnet-5-6-20261101", "Claude Sonnet 5.6"),
            ("anthropic/claude-haiku-5.5", "Claude Haiku 5.5"),
            ("claude-opus-5", "Claude Opus 5"),
            ("gpt-6.1-terra", "GPT-6.1 Terra"),
            ("gpt-6-luna", "GPT-6 Luna"),
            ("openai/gpt-oss-120b", "openai/gpt-oss-120b"),
            ("qwen3:8b", "qwen3:8b"),
            ("claude-", "claude-"),
            ("", ""),
        ] {
            assert_eq!(known_as(model), said);
        }
    }

    /// Where the screen's text goes names each who gets it, and no one else.
    #[test]
    fn says_where_the_screen_goes() {
        let all = all();
        let said = |c: &Choice| goes(c.commands(&all), c.jobs(&all));
        let ask = |provider: &str, worker_provider: &str| Choice { provider: provider.into(), worker_provider: worker_provider.into(), ..Choice::default() };
        assert_eq!(said(&ask("", "")), "What is on Mike’s screen goes to Claude with each command that needs a model. A job also sends what it finds in your services.");
        assert!(said(&ask("openai", "claude")).contains("goes to OpenAI with each command that needs a model, and to Claude with a job."));
        assert_eq!(said(&ask("ollama", "")), "What is on Mike’s screen goes to Ollama with each command that needs a model.");
        assert_eq!(said(&ask("openrouter", "")), "What is on Mike’s screen goes to OpenRouter with each command that needs a model. OpenRouter passes it on to the company that runs the model. Mike allows only those that don’t train on it, and that keep it only to look for abuse, if at all.");
        assert!(said(&ask("openrouter", "claude")).contains("and to Claude with a job. A job also sends what it finds in your services. OpenRouter passes it on"));
        assert_eq!(goes(None, None), "Nothing on Mike’s screen goes anywhere until you choose.");
        assert_eq!(this_week(&all[0]).unwrap(), "This week: 41 commands, $0.040, usually 0.9 s");
        assert_eq!(this_week(&all[1]), None);
    }

    /// Whose a key is, what came of trying one, and what a server is called.
    #[test]
    fn a_key_says_whose_it_is() {
        let all = all();
        let of = |key: &str| whose(&all, key).map(|p| p.name.as_str());
        assert_eq!((of("sk-ant-api03-x"), of("sk-or-v1-x"), of("sk-proj-x"), of("hf_x")), (Some("claude"), Some("openrouter"), Some("openai"), None));
        assert_eq!(name_of("https://api.example.com/v1").as_deref(), Some("example-com"));
        assert_eq!((name_of("http://10.0.0.2:8080").as_deref(), name_of("example"), name_of("http://")), (Some("10-0-0-2"), None, None));
        let said = |json: &str| outcome(&tried(Ok(json.into())), "OpenAI");
        assert_eq!(said(r#"{"right":true,"did":"Font ▸ Bold","ms":912,"cost":0.00021}"#), "“Make this bold.” OpenAI chose Font ▸ Bold in 0.9 s, for $0.0002.");
        assert_eq!(said(r#"{"right":true,"did":"Font ▸ Bold","ms":912,"free":true}"#), "“Make this bold.” OpenAI chose Font ▸ Bold in 0.9 s.");
        assert_eq!(said(r#"{"trouble":"key","problem":"HTTP 401"}"#), "OpenAI doesn’t take this key.");
        assert_eq!(said(r#"{"trouble":"something_new","problem":"it is Sunday"}"#), "It is Sunday.");
        assert!(said("what?").ends_with('.'));
    }
}
