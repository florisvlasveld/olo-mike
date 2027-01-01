//! What the person told Mike to remember (docs/MEMORY.md), in
//! `$XDG_DATA_HOME/mike/memory/told.json`: the names they give, which are
//! worked out here, and what they said of themselves ([`crate::memo`]).
//!
//! “The lamp is Key Light” and “always use Thunderbird for email” make a word
//! stand for an app, something an app does at once, a folder, a file or a web
//! address ([`Told::apply`]). That is worked out before any model is asked,
//! and no model hears of it. Mike takes a name only from the person's own
//! words ([`says`]), and only for an app that is here. `mike memory` shows
//! them, and gives and forgets them too.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    diary,
    fast::{self, key},
    memo::{self, Memo},
    screen::{App, Context, KeptOut},
    settings::{Diary, Named as _},
    tongue,
};

/// The most words a name may have.
pub(crate) const WORDS: usize = 4;
/// The most of an app's actions, and the most apps, that the model hears of
/// with a command.
const ACTIONS: usize = 6;
const APPS: usize = 3;

/// A name the person gave.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Name {
    /// As they said it, without “the”: lamp.
    pub name: String,
    /// What it stands for: `Key Light`, `Key Light: Turn Off`, a path or a web
    /// address.
    pub is: String,
    /// Their words, when they said it to Mike.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub said: String,
    /// The day, as 2027-01-01.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub on: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    pub names: Vec<Name>,
    /// Oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub memos: Vec<Memo>,
    /// Names that Mike suggested itself, and the person didn't want
    /// ([`crate::ways`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub declined: Vec<Name>,
}

/// What a name stands for, among the apps there are.
#[derive(Debug, PartialEq)]
enum Is {
    App(usize),
    /// Something that app does at once.
    Does(usize, usize),
    /// A folder, a file or a web address, and the program that opens it.
    Place(Vec<String>),
    /// One of the person's connected services, which only a model uses.
    Service(String),
}

/// The connected service called `name`.
fn service(name: &str) -> Option<String> {
    crate::settings::get().mcp.keys().find(|s| key(s) == key(name)).cloned()
}

fn stands_for(is: &str, apps: &[App]) -> Option<Is> {
    let is = is.trim();
    if is.starts_with("https://") || is.starts_with("http://") {
        return Some(Is::Place(vec!["olo-chrome".into(), is.to_owned()]));
    }
    if is.starts_with(['/', '~']) {
        let path = crate::settings::path(is)?;
        return path.exists().then(|| Is::Place(vec![if path.is_dir() { "olo-tracker" } else { "olo-open" }.into(), path.display().to_string()]));
    }
    let called = |name: &str| apps.iter().position(|a| a.name.eq_ignore_ascii_case(name.trim()));
    if let Some(app) = called(is) {
        return Some(Is::App(app));
    }
    let does = || {
        let (app, what) = is.rsplit_once(':')?;
        let app = called(app)?;
        Some(Is::Does(app, apps[app].does.iter().position(|d| d.name.eq_ignore_ascii_case(what.trim()))?))
    };
    does().or_else(|| Some(Is::Service(service(is)?)))
}

/// What changed: undoing it puts back what it was before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Name {
        name: String,
        was: Option<Name>,
        now: Option<Name>,
    },
    Memo {
        was: Option<Memo>,
        now: Option<Memo>,
    },
    /// The settings' standing instructions.
    Standing {
        was: String,
        now: String,
    },
    /// A command that Mike hears wrong ([`crate::again`]), and whether it is
    /// put right from now on.
    Heard {
        heard: String,
        meant: String,
        on: bool,
    },
    /// Lines taken out of the diary.
    Diary {
        lines: Vec<crate::diary::Line>,
    },
}

impl Change {
    /// What was noted or forgotten, in the person's words, and whether it was
    /// noted.
    pub fn said(&self) -> (String, bool) {
        match self {
            Change::Name { name, was, now } => (now.as_ref().or(was.as_ref()).map_or_else(|| name.clone(), |n| format!("“{}” is {}", n.name, n.is)), now.is_some()),
            Change::Memo { was, now } => (now.as_ref().or(was.as_ref()).map(Memo::whole).unwrap_or_default(), now.is_some()),
            Change::Standing { was, now } => {
                let gone = was.lines().find(|l| !now.lines().any(|n| n == *l)).unwrap_or_default();
                (gone.trim().to_owned(), false)
            }
            Change::Heard { heard, meant, on } => (format!("“{heard}” is “{meant}”"), *on),
            Change::Diary { lines } => (lines.first().map(|l| l.name().to_owned()).unwrap_or_default(), false),
        }
    }
}

impl Told {
    pub fn read(file: &Path) -> Result<Told, String> {
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Told::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    pub(crate) fn keep(&self, file: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())? + "\n";
        crate::settings::put(file, &text).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn get(&self, name: &str) -> Option<&Name> {
        self.names.iter().find(|n| key(&n.name) == key(name))
    }

    /// `name` is this from now on, whatever it was.
    fn set(&mut self, name: &str, now: Option<Name>) -> Change {
        let was = self.get(name).cloned();
        self.names.retain(|n| key(&n.name) != key(name));
        if now.is_some() {
            self.declined.retain(|n| key(&n.name) != key(name));
        }
        self.names.extend(now.clone());
        Change::Name { name: name.to_owned(), was, now }
    }

    /// Has `apps` go by the names the person gave them: each name is the one
    /// it was given to, and no other. What isn't here any more has none.
    pub fn apply(&self, apps: &mut Vec<App>) {
        for n in &self.names {
            match stands_for(&n.is, apps) {
                Some(Is::App(i)) => crate::apps::goes_by(apps, i, &n.name),
                Some(Is::Does(a, d)) => apps[a].does[d].also.push(key(&n.name)),
                Some(Is::Place(program)) => {
                    apps.push(App { name: n.name.clone(), program, ..App::default() });
                    let last = apps.len() - 1;
                    crate::apps::goes_by(apps, last, &n.name);
                }
                Some(Is::Service(_)) | None => {}
            }
        }
        // What goes along with everything may have names in it, as the
        // settings' standing instructions may.
        for m in self.memos.iter().filter(|m| m.always) {
            crate::apps::instructed(apps, &m.said);
        }
    }
}

/// Where it is kept.
pub fn file() -> PathBuf {
    let [models, _] = crate::ear::model_folders();
    models.with_file_name("memory").join("told.json")
}

/// What is kept now, read again when the file has changed; nothing while the
/// person has it turned off.
pub fn now() -> Arc<Told> {
    type Stamp = Option<(SystemTime, u64)>;
    static NOW: Mutex<Option<(Stamp, Arc<Told>)>> = Mutex::new(None);
    // Tests have none, whatever the person's own are.
    if cfg!(test) || !crate::settings::get().memory.told {
        return Arc::default();
    }
    let file = file();
    let is: Stamp = file.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let mut now = NOW.lock().unwrap();
    if let Some((_, told)) = now.as_ref().filter(|(was, _)| *was == is) {
        return told.clone();
    }
    let told = Arc::new(Told::read(&file).unwrap_or_else(|e| {
        eprintln!("mike: {e}");
        Told::default()
    }));
    *now = Some((is, told.clone()));
    told
}

/// What the person tells Mike about a name.
#[derive(Debug, Clone, PartialEq)]
pub enum Says {
    /// These names are this from now on.
    Are { names: Vec<String>, is: String, asked: bool },
    /// These names aren't this any more.
    Forget { names: Vec<String> },
}

impl Says {
    /// Whether they asked for it in so many words, and didn't only say what
    /// something is.
    pub fn asked(&self) -> bool {
        !matches!(self, Says::Are { asked: false, .. })
    }

    /// Keeps it as the person said it, unless they have that turned off or it
    /// is about an app that Mike stays out of. What Mike answers, and what
    /// changed.
    pub fn note(&self, said: &str) -> Result<(String, Vec<Change>), String> {
        let s = crate::settings::get();
        if !s.memory.told {
            return Err("I remember nothing: that is turned off (settings: memory.told).".into());
        }
        if let Says::Are { is, .. } = self
            && let Some(app) = KeptOut::new(&s.act.never_in, &[]).of("", is)
        {
            return Err(crate::screen::keeps_out(app));
        }
        self.keep(&file(), said)
    }

    /// Keeps it in `file`.
    fn keep(&self, file: &Path, said: &str) -> Result<(String, Vec<Change>), String> {
        let mut told = Told::read(file)?;
        let (mut answers, mut changes) = (Vec::new(), Vec::new());
        match self {
            Says::Are { names, is, .. } => {
                for name in names {
                    let was = told.get(name).map(|n| n.is.clone());
                    if was.as_deref() == Some(is) {
                        answers.push(format!("I had that already: “{name}” is {is}."));
                        continue;
                    }
                    let now = Name { name: name.clone(), is: is.clone(), said: said.trim().to_owned(), on: crate::cost::date(crate::journal::now()) };
                    changes.push(told.set(name, Some(now)));
                    answers.push(was.map_or_else(|| format!("Noted: “{name}” is {is}."), |was| format!("Noted: “{name}” is {is}, and no longer {was}.")));
                }
            }
            Says::Forget { names } => {
                for name in names {
                    let Some(was) = told.get(name).map(|n| n.is.clone()) else { continue };
                    changes.push(told.set(name, None));
                    answers.push(format!("Forgotten: “{name}” is no longer {was}."));
                }
            }
        }
        if !changes.is_empty() {
            told.keep(file)?;
        }
        Ok((answers.join(" "), changes))
    }
}

/// Keeps `memo`, in place of `was`. What Mike answers, and what changed.
pub fn remember(memo: Memo, was: Option<Memo>) -> Result<(String, Vec<Change>), String> {
    remember_in(&file(), memo, was)
}

fn remember_in(file: &Path, memo: Memo, was: Option<Memo>) -> Result<(String, Vec<Change>), String> {
    let mut told = Told::read(file)?;
    let said = memo.whole();
    let Some(change) = told.note(memo, was) else { return Ok((format!("I had that already: “{said}”."), Vec::new())) };
    told.keep(file)?;
    let answer = match &change {
        Change::Memo { was: Some(was), .. } => format!("Noted: “{said}”, and no longer “{}”.", was.whole()),
        _ => format!("Noted: “{said}”."),
    };
    Ok((answer, vec![change]))
}

/// Forgets those with these ids. Their words also go from the journal,
/// wherever they were noted, used or asked about.
pub fn forget(ids: &[u64]) -> Result<(String, Vec<Change>), String> {
    let done = forget_in(&file(), ids)?;
    let words: Vec<String> = done.1.iter().map(|c| c.said().0).collect();
    crate::journal::strike(|e| e.went_by.iter().any(|id| ids.contains(id)) || e.quotes(&words)).map_err(|e| format!("the journal still has it: {e}"))?;
    crate::diary::strike(&words).map_err(|e| format!("the diary still has it: {e}"))?;
    Ok(done)
}

/// Takes the lines with these ids out of the diary, and their words out of
/// the journal.
pub fn forget_lines(ids: &[u64]) -> Result<(String, Vec<Change>), String> {
    let gone = crate::diary::forget(ids)?;
    // (How a job ended goes with the line it began with.)
    let said = match gone.iter().filter(|l| l.of == 0).collect::<Vec<_>>()[..] {
        [] => return Ok((NOTHING_TO_FORGET.into(), Vec::new())),
        [one] => format!("Forgotten: “{}”.", one.name()),
        ref more => format!("Forgotten: {} lines of the diary.", more.len()),
    };
    Ok((said, vec![Change::Diary { lines: gone }]))
}

fn forget_in(file: &Path, ids: &[u64]) -> Result<(String, Vec<Change>), String> {
    let mut told = Told::read(file)?;
    let changes: Vec<Change> = ids.iter().filter_map(|id| told.drop_memo(*id)).collect();
    if changes.is_empty() {
        return Ok((NOTHING_TO_FORGET.into(), changes));
    }
    told.keep(file)?;
    let said: Vec<String> = changes.iter().map(|c| c.said().0).collect();
    Ok((format!("Forgotten: “{}”.", said.join("”, “")), changes))
}

pub const NOTHING_TO_FORGET: &str = "I have nothing like that to forget.";

/// What `changes` noted and forgot, for the window: each with what takes it
/// back.
pub fn for_window(changes: &[Change]) -> Vec<crate::window::Memory> {
    let of = |c: &Change| {
        let (said, noted) = c.said();
        let id = if let Change::Memo { was, now } = c { now.as_ref().or(was.as_ref()).map_or(0, |m| m.id) } else { 0 };
        crate::window::Memory { what: if noted { "noted" } else { "forgotten" }.into(), said, id, change: serde_json::to_value(c).ok() }
    };
    changes.iter().map(of).collect()
}

/// Puts back what `changes` changed, except a name that has changed since.
pub fn undo(changes: &[Change]) -> Result<String, String> {
    undo_in(&file(), changes)
}

fn undo_in(file: &Path, changes: &[Change]) -> Result<String, String> {
    let mut told = Told::read(file)?;
    let mut did = Vec::new();
    for c in changes {
        if let Change::Heard { heard, meant, on } = c {
            crate::corrections::keep_whole(heard, meant, !on)?;
            did.push((heard.clone(), *on));
        }
        match c {
            Change::Name { name, was, now } => {
                if told.get(name) == now.as_ref() {
                    told.set(name, was.clone());
                }
                did.push((name.clone(), now.is_some()));
            }
            Change::Memo { was, now } => {
                if let Some(now) = now {
                    told.memos.retain(|m| m != now);
                }
                if let Some(was) = was.as_ref().filter(|w| !told.memos.iter().any(|m| m.id == w.id)) {
                    let at = told.memos.iter().position(|m| m.id > was.id).unwrap_or(told.memos.len());
                    told.memos.insert(at, was.clone());
                }
                did.push(c.said());
            }
            Change::Standing { was, now } => {
                if crate::settings::Settings::load().act.instructions == *now {
                    crate::settings::Settings::set("act.instructions", was)?;
                }
                did.push(c.said());
            }
            Change::Diary { lines } => {
                crate::diary::put_back(lines)?;
                did.push(c.said());
            }
            Change::Heard { .. } => {}
        }
    }
    if changes.iter().any(|c| !matches!(c, Change::Heard { .. } | Change::Diary { .. })) {
        told.keep(file)?;
    }
    let did: Vec<String> = did.iter().map(|(what, noted)| format!("{} “{what}”", if *noted { "noting" } else { "forgetting" })).collect();
    Ok(format!("Undone: {}.", did.join(", then ")))
}

/// What `said` tells Mike about a name, in any language the person speaks;
/// None for anything else, which is most of what is said.
pub fn says(said: &str, apps: &[App], told: &Told) -> Option<Says> {
    let english = tongue::spoken().flat_map(|t| t.told(said, TOLD));
    std::iter::once(said.to_owned()).chain(english).find_map(|s| in_english(&s, apps, told))
}

/// How the English that other languages give for this begins
/// (`data/speech`).
const TOLD: &[&str] = &["remember that ", "forget that ", "always use ", "for * always use "];

/// Ways to ask Mike to remember something, and to forget it.
const REMEMBER: &[&str] = &["remember that", "remember to", "remember", "note that", "keep in mind that", "onthoud dat", "onthoud", "weet dat"];
const FORGET: &[&str] = &["forget that", "forget the name", "forget", "stop using", "vergeet dat", "vergeet de naam", "vergeet", "stop met"];
/// What says that it is to last.
const LASTING: &[&str] = &["from now on", "from here on", "always", "vanaf nu", "voortaan", "altijd"];
/// What an app is used for, in many words.
const ABOUT: &[&str] = &[
    "anything related to",
    "everything related to",
    "anything to do with",
    "everything to do with",
    "anything about",
    "everything about",
    "anything that has to do with",
    "all my",
    "all",
    "my",
    "our",
    "alles wat te maken heeft met",
    "alles wat met",
    "alles over",
    "alles met",
    "al mijn",
    "alle",
    "mijn",
    "onze",
];
/// These stand for what was just said or what is there, and are no names.
const NO_NAMES: &[&str] = &[
    "it", "this", "that", "he", "she", "they", "what", "which", "who", "here", "there", "today", "tomorrow", "het", "dit", "dat", "hij", "zij", "ze", "wat", "wie", "hier", "daar", "morgen", "vandaag",
];

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_owned).collect()
}

/// `w` without the phrase it begins with.
fn after<'w>(w: &'w [String], phrases: &[&str]) -> Option<&'w [String]> {
    let found = phrases.iter().filter(|p| p.split(' ').count() <= w.len() && p.split(' ').zip(w).all(|(a, b)| a == b)).max_by_key(|p| p.split(' ').count())?;
    Some(&w[found.split(' ').count()..])
}

/// `w` without a phrase, wherever it stands; None when it isn't there.
fn without(w: &[String], phrases: &[&str]) -> Option<Vec<String>> {
    (0..w.len()).find_map(|i| after(&w[i..], phrases).map(|rest| [&w[..i], rest].concat()))
}

fn in_english(said: &str, apps: &[App], told: &Told) -> Option<Says> {
    // (A question tells nothing: “What is Key Light?”)
    if said.trim_end().ends_with('?') {
        return None;
    }
    let mut w = fast::words(said);
    while w.first().is_some_and(|f| ["please", "hey", "ok", "okay", "oke", "and", "en", "so", "dus"].contains(&f.as_str())) {
        w.remove(0);
    }
    let mut lasts = false;
    while let Some(rest) = without(&w, LASTING) {
        (w, lasts) = (rest, true);
    }
    if let Some(rest) = after(&w, FORGET) {
        return forgotten(&w, rest, apps, told);
    }
    // “Forget it”, “use Thunderbird no longer for email”.
    if let Some(rest) = without(&w, &["no longer", "not any more", "niet meer", "niet langer"]) {
        return forgotten(&w, &rest, apps, told);
    }
    let asked = after(&w, REMEMBER).map(<[String]>::to_vec);
    let w = asked.clone().unwrap_or(w);
    let (names, app, form) = given(&w, apps, asked.is_some())?;
    // What is only said in passing counts when the app itself says it is for
    // that, or when it is one of the things every desktop has an app for:
    // “the lamp is Key Light”, but not “the problem is Slack”. And “remember
    // to open Notes for the meeting tomorrow” is a reminder.
    let usual = || names.iter().all(|n| fast::is_for(&apps[app], n) || fast::ALIASES.iter().any(|(_, all)| all.contains(&n.as_str())));
    let counts = match form {
        Form::Is => asked.is_some() || lasts || usual(),
        Form::Use => lasts || (asked.is_some() && usual()),
        Form::Beside => usual(),
        Form::Mean => true,
    };
    counts.then(|| Says::Are { names, is: apps[app].name.clone(), asked: asked.is_some() })
}

/// What to forget: `w` is all that was said, and `rest` what came after
/// “forget”. Only a name that is kept.
fn forgotten(w: &[String], rest: &[String], apps: &[App], told: &Told) -> Option<Says> {
    let kept = |names: Vec<String>| -> Option<Vec<String>> { names.iter().map(|n| told.get(n).map(|n| n.name.clone())).collect() };
    // “Forget that the lamp is Key Light”, “forget the lamp”, “stop using
    // Thunderbird for email”.
    let using = || given(&[vec!["use".to_owned()], rest.to_vec()].concat(), apps, false);
    let names = given(rest, apps, true).or_else(|| w.first().is_some_and(|w| w == "stop").then(using).flatten()).map(|(names, ..)| names).and_then(kept);
    let names = names.or_else(|| kept(vec![fast::strip(rest, true).join(" ")]))?;
    (!names.is_empty()).then_some(Says::Forget { names })
}

/// How a name was given.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Form {
    /// “The lamp is Key Light”, “call Key Light the lamp”.
    Is,
    /// “Use Thunderbird for email.”
    Use,
    /// “By the lamp I mean Key Light.”
    Mean,
    /// “Lamp Key Light”, where a language's word for “is” was left out as one
    /// that says little (the Portuguese é).
    Beside,
}

/// The names given and the app they are for. `asked` to remember or forget
/// it, they may be no more than a name and an app.
fn given(w: &[String], apps: &[App], asked: bool) -> Option<(Vec<String>, usize, Form)> {
    let called = |w: &[String]| (!w.is_empty() && w.len() <= 6).then(|| fast::app_called(apps, &w.join(" "))).flatten();
    let name = |w: &[String]| {
        let w = after(w, ABOUT).unwrap_or(w);
        let name = fast::strip(w, true);
        let fits = (1..=WORDS).contains(&name.len()) && !name.iter().any(|n| NO_NAMES.contains(&n.as_str()));
        fits.then(|| name.join(" "))
    };
    // Names and an app, unless the one is the other already.
    let pair = |names: Vec<String>, app: usize, form: Form| (!names.is_empty() && !names.iter().any(|n| *n == key(&apps[app].name))).then_some((names, app, form));
    let split = |w: &[String], at: &[&str]| w.iter().position(|x| at.contains(&x.as_str())).map(|i| (w[..i].to_vec(), w[i + 1..].to_vec()));

    // “Call Key Light the lamp”, “noem Key Light de lamp”.
    if let Some(rest) = after(w, &["call", "noem"]) {
        return (1..rest.len()).rev().find_map(|i| pair(vec![name(&rest[i..])?], called(&rest[..i])?, Form::Is));
    }
    // “When I say the lamp I mean Key Light”, “met de lamp bedoel ik …”.
    if let Some(rest) = after(w, &["when i say", "if i say", "by", "with", "als ik", "met"])
        && let Some((n, app)) = [&["i", "mean"][..], &["zeg", "bedoel", "ik"], &["bedoel", "ik"]].iter().find_map(|m| {
            let i = rest.windows(m.len()).position(|x| x.iter().zip(*m).all(|(a, b)| a == b))?;
            Some((&rest[..i], &rest[i + m.len()..]))
        })
    {
        return pair(vec![name(n)?], called(app)?, Form::Mean);
    }
    // “Use Thunderbird for email and newsletters”, “for email use …”.
    let uses = ["use", "open", "start", "take", "gebruik", "pak", "neem"];
    let several = |w: &[String]| w.split(|w| ["and", "or", "en", "of"].contains(&w.as_str())).map(name).collect::<Option<Vec<String>>>();
    let to = after(w, &["to"]).unwrap_or(w);
    if let Some(rest) = after(to, &uses) {
        let (app, what) = split(rest, &["for", "voor"])?;
        return pair(several(&what)?, called(&app)?, Form::Use);
    }
    if let Some((what, app)) = after(to, &["for", "voor"]).and_then(|rest| split(rest, &uses)) {
        return pair(several(&what)?, called(&app)?, Form::Use);
    }
    // “The lamp is Key Light”, and as Dutch ends a clause: “dat de lamp Key
    // Light is”.
    let is = ["is", "are", "means", "zijn", "betekent", "heet", "ist", "heißt"];
    if let Some((_, rest)) = w.split_last().filter(|(l, _)| is.contains(&l.as_str())) {
        return (1..rest.len()).find_map(|i| pair(vec![name(&rest[..i])?], called(&rest[i..])?, Form::Is));
    }
    match split(w, &is) {
        Some((n, app)) => pair(vec![name(&n)?], called(&app)?, Form::Is),
        None if !asked => None,
        None => (1..w.len()).find_map(|i| pair(vec![name(&w[..i])?], called(&w[i..])?, Form::Beside)),
    }
}

/// Words that put something on or off, in the languages Mike can be spoken to.
const TURNS: &[&str] = &[
    "on",
    "off",
    "aan",
    "uit",
    "an",
    "aus",
    "ein",
    "anmachen",
    "ausmachen",
    "einschalten",
    "ausschalten",
    "allume",
    "allumer",
    "éteins",
    "éteindre",
    "enciende",
    "encender",
    "apaga",
    "apagar",
    "accendi",
    "accendere",
    "spegni",
    "spegnere",
    "acende",
    "acenda",
    "acender",
    "liga",
    "ligue",
    "ligar",
    "apague",
    "desliga",
    "desligue",
    "desligar",
    "开",
    "關",
    "关",
    "開",
    "つけ",
    "消",
    "オン",
    "オフ",
    "켜",
    "꺼",
    "끄",
];

/// What the model that does a command should know of this, and hears only
/// when the words ask for it: what an app named here can do at once, which
/// app the person calls so, and which browser is their usual one.
pub fn hints(said: &str, ctx: &Context, told: &Told) -> Option<String> {
    let w = fast::strip(&fast::words(said), true);
    let has = |name: &str| {
        let n = words(name);
        !name.is_empty() && (w.windows(n.len()).any(|x| x == n.as_slice()) || (name.contains(tongue::is_solid) && said.contains(name)))
    };
    // (Where words run together, a part of them.)
    let turns = TURNS.iter().any(|t| if t.contains(tongue::is_solid) { said.contains(t) } else { w.iter().any(|w| w == t) });
    let mut hints = Vec::new();
    let mut can = Vec::new();
    for a in &ctx.apps {
        for n in a.also.iter().filter(|n| has(n) && !has(&key(&a.name)) && told.get(n).is_some()) {
            hints.push(format!("By “{n}” the person means {}.", a.name));
        }
        let named = has(&key(&a.name)) || a.also.iter().any(|n| has(n));
        let about = || a.about.iter().any(|k| has(&key(k)) || has(&format!("{}s", key(k))));
        let asked = || a.does.iter().any(|d| if fast::turns(d) { turns } else { key(&d.name).split(' ').all(has) });
        if !a.does.is_empty() && can.len() < APPS && (named || about()) && asked() {
            can.push(a.does.iter().take(ACTIONS).map(|d| format!("“{}: {}”", a.name, d.name)).collect::<Vec<_>>().join(", "));
        }
    }
    if !can.is_empty() {
        hints.push(format!("start_app also does these at once, without opening a window: {}.", can.join(", ")));
    }
    for n in told.names.iter().filter(|n| has(&key(&n.name))) {
        if let Some(Is::Service(s)) = stands_for(&n.is, &ctx.apps) {
            hints.push(format!("By “{}” the person means their connected service “{s}”.", n.name));
        }
    }
    if fast::says_regular_browser(said)
        && let Some(app) = fast::regular_browser(ctx)
    {
        hints.push(format!("The person's regular browser is {}.", app.name));
    }
    (!hints.is_empty()).then(|| hints.join("\n"))
}

const USAGE: &str = "usage: mike memory [json | add WORDS… | name NAME WHAT | forget NAME|NUMBER | diary [on|off]]
       mike memory put|forget|undo, with what in JSON on its input (docs/MEMORY.md)";

/// What `mike memory diary json` is given: the words typed to find, the line
/// before which, and how many.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Page {
    find: String,
    before: u64,
    most: usize,
}

/// What `mike memory put` is given: something to keep, new or in the place of
/// what it was.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Put {
    /// Which one it was; 0 for a new one.
    id: u64,
    /// The line of the settings it was.
    standing: String,
    said: String,
    when: Vec<String>,
    always: bool,
    /// For a name: what it was called, its name, and what it is.
    was: String,
    name: String,
    is: String,
}

/// What `mike memory forget` is given on its input: one of these.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Gone {
    id: u64,
    name: String,
    standing: String,
    /// Lines of the diary, by their ids.
    lines: Vec<u64>,
    /// All of the diary with these words in it: with none, all of it.
    found: Option<String>,
}

/// The settings' standing instructions without `line`, as a change.
fn without_standing(line: &str) -> Option<Change> {
    let was = crate::settings::Settings::load().act.instructions;
    let mut lines: Vec<&str> = was.lines().collect();
    lines.remove(lines.iter().position(|l| l.trim() == line.trim())?);
    let now = lines.join("\n");
    Some(Change::Standing { now: now.trim_end().to_owned(), was })
}

/// Gives `name` to what is called `is`.
fn name(file: &Path, name: &str, is: &str, apps: &[App]) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if key(&name).is_empty() || name.split(' ').count() > WORDS {
        return Err(format!("A name has one to {WORDS} words."));
    }
    let what = stands_for(is.trim(), apps).ok_or_else(|| format!("There is no app, folder or file “{is}” here, and it isn't a web address."))?;
    let is = match what {
        Is::App(a) => apps[a].name.clone(),
        Is::Does(a, d) => format!("{}: {}", apps[a].name, apps[a].does[d].name),
        Is::Service(s) => s,
        Is::Place(_) => is.trim().to_owned(),
    };
    Ok(Says::Are { names: vec![name], is, asked: true }.keep(file, "")?.0)
}

fn put(file: &Path, p: Put, apps: &[App]) -> Result<String, String> {
    if !p.name.is_empty() {
        let noted = name(file, &p.name, &p.is, apps)?;
        if !p.was.is_empty() && key(&p.was) != key(&p.name) {
            Says::Forget { names: vec![p.was] }.keep(file, "")?;
        }
        return Ok(noted);
    }
    // (Written as it may be said: “Remember that the lamp is Key Light”.)
    let p = Put { said: memo::remembers(&p.said).unwrap_or(p.said), ..p };
    if p.id == 0
        && p.standing.is_empty()
        && let Some(tells @ Says::Are { .. }) = says(&format!("Remember that {}", p.said), apps, &Told::read(file)?)
    {
        return Ok(tells.keep(file, &p.said)?.0);
    }
    let said = p.said.split_whitespace().collect::<Vec<_>>().join(" ");
    if said.is_empty() {
        return Err("There are no words to remember.".into());
    }
    if said.chars().count() > memo::LONGEST {
        return Err(format!("That is longer than {} characters.", memo::LONGEST));
    }
    if memo::is_secret(&said) {
        return Err(memo::NO_SECRETS.into());
    }
    let mut told = Told::read(file)?;
    let when = memo::whens(&p.when);
    if let Some(m) = told.memos.iter_mut().find(|m| m.id == p.id && p.id != 0) {
        // (What “this” was goes with the words it was in.)
        if m.said != said {
            m.this.clear();
        }
        (m.said, m.when, m.always) = (said.clone(), when, p.always);
        told.keep(file)?;
        return Ok(format!("Noted: “{said}”."));
    }
    let had = told.note(Memo { said: said.clone(), when, always: p.always, ..Memo::new() }, None).is_none();
    told.keep(file)?;
    if let Some(Change::Standing { now, .. }) = Some(p.standing).filter(|l| !l.is_empty()).and_then(|l| without_standing(&l)) {
        crate::settings::Settings::set("act.instructions", &now)?;
    }
    Ok(if had { format!("I had that already: “{said}”.") } else { format!("Noted: “{said}”.") })
}

/// `mike memory`: what Mike remembers. WHAT is an app's name, what an app
/// does at once (`Key Light: Turn Off`), a folder, a file or a web address.
/// `given` reads what is on its input, where Mike's window puts the words.
pub fn command(said: &[&str], apps: &[App], given: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    fn json<T: serde::de::DeserializeOwned>(text: Result<String, String>) -> Result<T, String> {
        serde_json::from_str(&text?).map_err(|e| e.to_string())
    }
    let file = file();
    let told = Told::read(&file)?;
    let standing = &crate::settings::get().act.instructions;
    match said {
        [] | ["list"] if told.names.is_empty() && told.memos.is_empty() => {
            Ok("Mike remembers nothing yet. Say “remember that I like my mails short”, or: mike memory name lamp 'Key Light'\n".into())
        }
        [] | ["list"] => {
            let since = |on: &str| if on.is_empty() { String::new() } else { format!("  since {on}") };
            let names = told.names.iter().map(|n| {
                let here = if stands_for(&n.is, apps).is_some() { "" } else { "  (isn't here now)" };
                format!("{}  {}{here}{}\n", n.name, n.is, since(&n.on))
            });
            let memos = told.memos.iter().enumerate().map(|(i, m)| format!("{}  “{}”{}{}\n", i + 1, m.whole(), if m.always { "  always" } else { "" }, since(&m.on)));
            Ok(names.chain(memos).collect())
        }
        ["json"] => {
            let names: Vec<_> = told.names.iter().map(|n| json!({"name": n.name, "is": n.is, "said": n.said, "on": n.on, "here": stands_for(&n.is, apps).is_some()})).collect();
            let standing: Vec<&str> = standing.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let name = json!({"is": crate::person::name(), "account": crate::person::account()});
            Ok(json!({"on": crate::settings::get().memory.told, "names": names, "memos": told.memos, "standing": standing, "name": name}).to_string())
        }
        ["diary"] | ["diary", "json"] => {
            let lines = diary::read(&diary::file()).map_err(|e| e.to_string())?;
            if let ["diary", "json"] = said {
                let Page { find, before, most } = json(given())?;
                let (page, more) = diary::page(&lines, &find, before, most.clamp(1, 1000));
                let fit = diary::matching(&lines, &find).count();
                return Ok(json!({"kept": diary::kept().name(), "lines": page, "more": more, "fit": fit}).to_string());
            }
            let on = match diary::kept() {
                Diary::On => "",
                Diary::Ask => "Mike keeps no diary yet: mike memory diary on\n",
                Diary::Off => "Mike keeps no diary: mike memory diary on\n",
            };
            Ok(lines.iter().map(|l| format!("{} {}  {}\n", crate::cost::date(l.at()), crate::cost::clock(l.at()), [l.name(), &l.came].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": "))).collect::<String>() + on)
        }
        ["diary", on @ ("on" | "off")] => {
            diary::keep(*on == "on")?;
            Ok(if *on == "on" { "Mike keeps a diary of what you do together, for a year. (If it is running, from the next time it starts.)\n" } else { "Mike keeps no diary now. What is in it stays until you remove it. (If Mike is running, from the next time it starts.)\n" }.into())
        }
        ["add", ..] if said.len() > 1 => Ok(put(&file, Put { said: said[1..].join(" "), ..Put::default() }, apps)? + "\n"),
        ["put"] => Ok(put(&file, json(given())?, apps)? + "\n"),
        ["undo"] => Ok(undo(&[json(given())?])? + "\n"),
        // (For the window: yes to what Mike asked of its own accord.)
        ["again"] => {
            let changes = match json(given())? {
                Change::Heard { heard, meant, on: true } => crate::again::take(&crate::again::Pair { heard, meant })?.1,
                Change::Name { now: Some(Name { name, is, .. }), .. } if stands_for(&is, apps).is_some() => crate::ways::Way { name, is, asked: true }.take()?.1,
                _ => return Err("again takes what Mike asked about".into()),
            };
            Ok(serde_json::to_string(&for_window(&changes)).unwrap_or_default() + "\n")
        }
        ["name", called, is] => Ok(name(&file, called, is, apps)? + "\n"),
        // (For the window: what can be taken back, as it is told of a command.)
        ["forget"] => {
            let gone: Gone = json(given())?;
            let changes = if !gone.lines.is_empty() {
                forget_lines(&gone.lines)?.1
            } else if let Some(find) = &gone.found {
                let all = diary::read(&diary::file()).map_err(|e| e.to_string())?;
                forget_lines(&diary::matching(&all, find).map(|l| l.id).collect::<Vec<_>>())?.1
            } else if gone.id != 0 {
                forget(&[gone.id])?.1
            } else if !gone.name.is_empty() {
                Says::Forget { names: vec![gone.name] }.keep(&file, "")?.1
            } else {
                let change = without_standing(&gone.standing).ok_or(NOTHING_TO_FORGET)?;
                if let Change::Standing { now, .. } = &change {
                    crate::settings::Settings::set("act.instructions", now)?;
                }
                vec![change]
            };
            serde_json::to_string(&for_window(&changes)).map_err(|e| e.to_string())
        }
        ["forget", which] => {
            if let Some(m) = which.parse::<usize>().ok().and_then(|n| told.memos.get(n.checked_sub(1)?)) {
                return Ok(forget(&[m.id])?.0 + "\n");
            }
            let name = told.get(which).ok_or_else(|| format!("Mike has no name “{which}”"))?.name.clone();
            Ok(Says::Forget { names: vec![name] }.keep(&file, "")?.0 + "\n")
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Does;

    fn apps() -> Vec<App> {
        let app =
            |name: &str, about: &[&str]| App { name: name.into(), program: vec![name.to_lowercase().replace(' ', "-")], about: about.iter().map(|a| (*a).to_owned()).collect(), ..App::default() };
        let mut lamp = app("Key Light", &["light", "lamp", "Licht", "lampe", "lumière", "lámpara", "lampada", "lâmpada", "灯", "ランプ", "램프"]);
        lamp.does = ["Turn On", "Turn Off"].map(|n| Does { name: n.into(), program: vec!["keylight".into(), n.to_lowercase()], ..Does::default() }).into();
        vec![lamp, app("Thunderbird", &["mail"]), App { name: "Mail".into(), program: vec!["olo-mail".into()], ..App::default() }, app("Slack", &["chat"]), app("Notes", &[])]
    }

    fn lamp() -> Told {
        Told { names: vec![Name { name: "lamp".into(), is: "Key Light".into(), ..Name::default() }], ..Told::default() }
    }

    /// A folder of its own for a test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("told-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn hears_a_name_being_given() {
        let hears = |said: &str| match says(said, &apps(), &Told::default())? {
            Says::Are { names, is, asked } => Some((names.join(", "), is, asked)),
            Says::Forget { .. } => panic!("{said}"),
        };
        for (said, name, is, asked) in [
            ("Remember that the lamp is Key Light.", "lamp", "Key Light", true),
            ("The lamp is Key Light.", "lamp", "Key Light", false),
            ("Remember: my radio is Slack", "radio", "Slack", true),
            ("When I say the big one I mean Key Light", "big one", "Key Light", false),
            ("Call Key Light the lamp", "lamp", "Key Light", false),
            ("From now on call Key Light the sun", "sun", "Key Light", false),
            ("Remember to always open Thunderbird for anything related to email.", "email", "Thunderbird", true),
            ("Always use Thunderbird for email and newsletters.", "email, newsletters", "Thunderbird", false),
            ("From now on, use Thunderbird for my email.", "email", "Thunderbird", false),
            ("For email always use Thunderbird", "email", "Thunderbird", false),
            ("Remember to use Thunderbird for email", "email", "Thunderbird", true),
            ("Onthoud dat de lamp Key Light is.", "lamp", "Key Light", true),
            ("Onthoud: de lamp is Key Light", "lamp", "Key Light", true),
            ("De lamp is Key Light", "lamp", "Key Light", false),
            ("Gebruik voortaan Thunderbird voor mijn e-mail.", "e mail", "Thunderbird", false),
            ("Gebruik altijd Thunderbird voor alles wat te maken heeft met e-mail", "e mail", "Thunderbird", false),
            ("Met de zon bedoel ik Key Light", "zon", "Key Light", false),
            // The other languages, with an app's name as it is.
            ("Merk dir, die Lampe ist Key Light.", "lampe", "Key Light", true),
            ("Merk dir, dass die Lampe Key Light ist.", "lampe", "Key Light", true),
            ("Benutze ab jetzt immer Thunderbird für E-Mails.", "e mails", "Thunderbird", false),
            ("Retiens que la lampe, c'est Key Light.", "lampe", "Key Light", true),
            ("Utilise toujours Thunderbird pour mail", "mail", "Thunderbird", false),
            ("Recuerda que la lámpara es Key Light.", "lámpara", "Key Light", true),
            ("Für E-Mails benutze immer Thunderbird", "e mails", "Thunderbird", false),
            ("メールはいつもThunderbirdを使って。", "メール", "Thunderbird", false),
            ("Usa siempre Thunderbird para correo.", "correo", "Thunderbird", false),
            ("Ricordati che la lampada è Key Light.", "lampada", "Key Light", true),
            ("Lembre que a lâmpada é Key Light.", "lâmpada", "Key Light", true),
            ("记住灯就是Key Light。", "灯", "Key Light", true),
            ("ランプはKey Lightだと覚えて。", "ランプ", "Key Light", true),
            ("램프는 Key Light라고 기억해 줘.", "램프", "Key Light", true),
        ] {
            assert_eq!(hears(said), Some((name.to_owned(), is.to_owned(), asked)), "{said:?}");
        }
    }

    /// Not a reminder, a question, a remark, or an app that isn't here.
    #[test]
    fn takes_nothing_else_for_a_name() {
        for said in [
            "The problem is Slack.",
            "Remember to open Notes for the meeting tomorrow.",
            "Remember to send Robin the slides",
            "Remember that I don't like purple",
            "Remember this",
            "Use Thunderbird for this",
            "Use Thunderbird for the invoice",
            "Is the lamp Key Light?",
            "What is Key Light?",
            "This is Slack",
            "Remember that it is Slack",
            "Remember that the lamp is Hue",
            "Key Light is Key Light",
            "Remember that Key Light is on",
            "Call Slack",
            "Call Slack tomorrow",
            "Remember to call Slack",
            "Remember Robin Slack",
            "Call Robin",
            "Open Slack",
            "Turn off the lamp",
            "Onthoud dat ik morgen naar Utrecht ga",
            "De vergadering is om drie uur",
        ] {
            assert_eq!(says(said, &apps(), &lamp()), None, "{said:?}");
        }
    }

    #[test]
    fn forgets_only_what_it_was_told() {
        for said in [
            "Forget that the lamp is Key Light.",
            "Forget the lamp",
            "Forget the name lamp",
            "Stop using Key Light for the lamp",
            "Vergeet dat de lamp Key Light is",
            "Vergeet de naam lamp",
            "The lamp is no longer Key Light",
            "De lamp is niet meer Key Light",
        ] {
            assert_eq!(says(said, &apps(), &lamp()), Some(Says::Forget { names: vec!["lamp".into()] }), "{said:?}");
            assert_eq!(says(said, &apps(), &Told::default()), None, "{said:?}");
        }
        for said in ["Forget that", "Forget it", "Forget that I don't like purple", "Vergeet het", "Stop"] {
            assert_eq!(says(said, &apps(), &lamp()), None, "{said:?}");
        }
    }

    #[test]
    fn keeps_changes_and_undoes() {
        let dir = folder("keep");
        let file = dir.join("memory/told.json");
        let are = |name: &str, is: &str| Says::Are { names: vec![name.into()], is: is.into(), asked: true };
        let (said, first) = are("lamp", "Key Light").keep(&file, " The lamp is Key Light. ").unwrap();
        assert_eq!(said, "Noted: “lamp” is Key Light.");
        let kept = Told::read(&file).unwrap();
        assert_eq!((kept.names[0].said.as_str(), kept.names[0].on.len()), ("The lamp is Key Light.", 10));
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(are("Lamp", "Key Light").keep(&file, "").unwrap(), ("I had that already: “Lamp” is Key Light.".into(), vec![]));
        let (said, second) = are("lamp", "Slack").keep(&file, "").unwrap();
        assert_eq!(said, "Noted: “lamp” is Slack, and no longer Key Light.");
        // (The first can't be undone any more: the name has changed since.)
        undo_in(&file, &first).unwrap();
        assert_eq!(Told::read(&file).unwrap().get("lamp").unwrap().is, "Slack");
        assert_eq!(undo_in(&file, &second).unwrap(), "Undone: noting “lamp”.");
        assert_eq!(Told::read(&file).unwrap(), kept);
        let (said, gone) = Says::Forget { names: vec!["lamp".into()] }.keep(&file, "").unwrap();
        assert_eq!((said.as_str(), Told::read(&file).unwrap().names.len()), ("Forgotten: “lamp” is no longer Key Light.", 0));
        assert_eq!(undo_in(&file, &gone).unwrap(), "Undone: forgetting “lamp”.");
        assert_eq!(Told::read(&file).unwrap(), kept);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn remembers_forgets_and_undoes() {
        let dir = folder("memos");
        let file = dir.join("memory/told.json");
        let memo = |said: &str| Memo { said: said.into(), ..Memo::new() };
        let purple = memo("I think purple is an ugly color");
        let (said, noted) = remember_in(&file, purple.clone(), None).unwrap();
        assert_eq!(said, "Noted: “I think purple is an ugly color”.");
        assert_eq!(remember_in(&file, memo("I think purple is an ugly color."), None).unwrap(), ("I had that already: “I think purple is an ugly color.”.".into(), vec![]));
        let was = Told::read(&file).unwrap().memos[0].clone();
        let (said, changed) = remember_in(&file, memo("I like purple now"), Some(was.clone())).unwrap();
        assert_eq!(said, "Noted: “I like purple now”, and no longer “I think purple is an ugly color”.");
        assert_eq!(Told::read(&file).unwrap().memos.len(), 1);
        undo_in(&file, &changed).unwrap();
        assert_eq!(Told::read(&file).unwrap().memos, std::slice::from_ref(&was));
        let (said, gone) = forget_in(&file, &[was.id]).unwrap();
        assert_eq!((said.as_str(), Told::read(&file).unwrap().memos.len()), ("Forgotten: “I think purple is an ugly color”.", 0));
        assert_eq!(forget_in(&file, &[was.id]).unwrap().0, NOTHING_TO_FORGET);
        // As the window hands it back, for its Undo.
        let shown = for_window(&gone);
        assert_eq!((shown[0].what.as_str(), shown[0].id), ("forgotten", was.id));
        let back: Change = serde_json::from_value(shown[0].change.clone().unwrap()).unwrap();
        undo_in(&file, &[back]).unwrap();
        assert_eq!(Told::read(&file).unwrap().memos, [was]);
        undo_in(&file, &noted).unwrap();
        assert!(Told::read(&file).unwrap().memos.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What is put in the window: new, changed, and never a password.
    #[test]
    fn keeps_what_is_written_in_the_window() {
        let dir = folder("put");
        let file = dir.join("memory/told.json");
        let new = |said: &str| Put { said: said.into(), ..Put::default() };
        let put = |file: &Path, p: Put| super::put(file, p, &apps());
        assert_eq!(put(&file, new("  Keep my   mails short ")).unwrap(), "Noted: “Keep my mails short”.");
        let id = Told::read(&file).unwrap().memos[0].id;
        put(&file, Put { id, said: "Keep my mails very short".into(), when: vec!["Mail".into(), "reply".into()], always: true, ..Put::default() }).unwrap();
        let told = Told::read(&file).unwrap();
        assert_eq!(told.memos.len(), 1);
        let m = &told.memos[0];
        assert_eq!((m.id, m.said.as_str(), m.always, m.when.len()), (id, "Keep my mails very short", true, 2));
        for bad in ["", "My password is hunter2", &"long ".repeat(200)] {
            assert!(put(&file, new(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(Told::read(&file).unwrap(), told);
        // A name may be written as it is said, and changed.
        assert_eq!(put(&file, new("The lamp is Key Light")).unwrap(), "Noted: “lamp” is Key Light.");
        put(&file, Put { was: "lamp".into(), name: "sun".into(), is: "key light: turn off".into(), ..Put::default() }).unwrap();
        let names = Told::read(&file).unwrap().names;
        assert_eq!(names.iter().map(|n| (n.name.as_str(), n.is.as_str())).collect::<Vec<_>>(), [("sun", "Key Light: Turn Off")]);
        assert!(put(&file, Put { was: "sun".into(), name: "moon".into(), is: "Nothing".into(), ..Put::default() }).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The names count without a model, each for one app; a name of something
    /// that isn't here counts for nothing.
    #[test]
    fn a_name_is_what_it_was_given_to() {
        let dir = folder("names");
        let name = |name: &str, is: &str| Name { name: name.into(), is: is.into(), ..Name::default() };
        let names = vec![
            name("email", "Thunderbird"),
            name("the sun", "Key Light"),
            name("good night", "Key Light: Turn Off"),
            name("invoices", &dir.display().to_string()),
            name("news", "https://example.com/"),
            name("gone", "Hue"),
        ];
        let mut ctx = Context { apps: apps(), ..Context::default() };
        let plan = |ctx: &Context, said: &str| fast::plan(said, ctx).map(|p| p.action.describe());
        assert_eq!(plan(&ctx, "Open my email").as_deref(), Some("start olo-mail"));
        Told { names, ..Told::default() }.apply(&mut ctx.apps);
        for (said, want) in [
            ("Open my email", "start thunderbird"),
            ("Open my e-mail", "start thunderbird"),
            ("Open Mail", "start olo-mail"),
            ("Turn off the sun", "choose “Turn Off” in Key Light"),
            ("Good night.", "choose “Turn Off” in Key Light"),
            ("Open the invoices", &format!("start olo-tracker {}", dir.display())),
            ("Open the news", "start olo-chrome https://example.com/"),
        ] {
            assert_eq!(plan(&ctx, said).as_deref(), Some(want), "{said:?}");
        }
        assert_eq!(plan(&ctx, "Open gone"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The model hears of a name or of what an app can do only when the words
    /// have to do with it.
    #[test]
    fn hints_only_when_asked_for() {
        let mut ctx = Context { apps: apps(), ..Context::default() };
        let told = Told { names: vec![Name { name: "sun".into(), is: "Key Light".into(), ..Name::default() }], ..Told::default() };
        told.apply(&mut ctx.apps);
        let hints = |said: &str| hints(said, &ctx, &told);
        let both = "start_app also does these at once, without opening a window: “Key Light: Turn On”, “Key Light: Turn Off”.";
        assert_eq!(hints("Turn off the lights and open my mail").as_deref(), Some(both));
        assert_eq!(hints("Mach das Licht aus und öffne Slack").as_deref(), Some(both));
        assert_eq!(hints("Turn off the sun and open my mail"), Some(format!("By “sun” the person means Key Light.\n{both}")));
        assert_eq!(super::hints("Use my regular browser for this", &ctx, &told), None);
        let mut with = ctx.clone();
        with.apps.push(App { name: "Google Chrome".into(), program: vec!["olo-chrome".into()], ..App::default() });
        assert_eq!(super::hints("Use my regular browser for this", &with, &told).as_deref(), Some("The person's regular browser is Google Chrome."));
        for said in ["Make the slide lighter", "What does light cost?", "Turn off the radio", "Open my mail", "Summarize this"] {
            assert_eq!(hints(said), None, "{said:?}");
        }
    }
}
