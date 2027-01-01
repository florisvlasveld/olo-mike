//! What the person told Mike to remember (docs/MEMORY.md): for now the names
//! they give, in `$XDG_DATA_HOME/mike/memory/told.json`.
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
    fast::{self, key},
    screen::{App, Context, KeptOut},
    tongue,
};

/// The most words a name may have.
const WORDS: usize = 4;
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
}

/// What a name stands for, among the apps there are.
#[derive(Debug, PartialEq)]
enum Is {
    App(usize),
    /// Something that app does at once.
    Does(usize, usize),
    /// A folder, a file or a web address, and the program that opens it.
    Place(Vec<String>),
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
    let (app, what) = is.rsplit_once(':')?;
    let app = called(app)?;
    Some(Is::Does(app, apps[app].does.iter().position(|d| d.name.eq_ignore_ascii_case(what.trim()))?))
}

/// What changed for one name: undoing it puts back what it was before.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    name: String,
    was: Option<Name>,
    now: Option<Name>,
}

impl Told {
    pub fn read(file: &Path) -> Result<Told, String> {
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Told::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    fn keep(&self, file: &Path) -> Result<(), String> {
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
        self.names.extend(now.clone());
        Change { name: name.to_owned(), was, now }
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
                None => {}
            }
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

/// Puts back what `changes` changed, except a name that has changed since.
pub fn undo(changes: &[Change]) -> Result<String, String> {
    undo_in(&file(), changes)
}

fn undo_in(file: &Path, changes: &[Change]) -> Result<String, String> {
    let mut told = Told::read(file)?;
    for c in changes {
        if told.get(&c.name) == c.now.as_ref() {
            told.set(&c.name, c.was.clone());
        }
    }
    told.keep(file)?;
    let did: Vec<String> = changes.iter().map(|c| format!("{} “{}”", if c.now.is_some() { "noting" } else { "forgetting" }, c.name)).collect();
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
    if fast::says_regular_browser(said)
        && let Some(app) = fast::regular_browser(ctx)
    {
        hints.push(format!("The person's regular browser is {}.", app.name));
    }
    (!hints.is_empty()).then(|| hints.join("\n"))
}

const USAGE: &str = "usage: mike memory [json | name NAME WHAT | forget NAME]";

/// `mike memory`: what Mike remembers. WHAT is an app's name, what an app
/// does at once (`Key Light: Turn Off`), a folder, a file or a web address.
pub fn command(said: &[&str], apps: &[App]) -> Result<String, String> {
    let file = file();
    let told = Told::read(&file)?;
    match said {
        [] | ["list"] if told.names.is_empty() => Ok("Mike remembers nothing yet. Say “remember that the lamp is Key Light”, or: mike memory name lamp 'Key Light'\n".into()),
        [] | ["list"] => Ok(told
            .names
            .iter()
            .map(|n| {
                let here = if stands_for(&n.is, apps).is_some() { "" } else { "  (isn't here now)" };
                format!("{}  {}{here}{}\n", n.name, n.is, if n.on.is_empty() { String::new() } else { format!("  since {}", n.on) })
            })
            .collect()),
        ["json"] => {
            let names: Vec<_> = told.names.iter().map(|n| json!({"name": n.name, "is": n.is, "said": n.said, "on": n.on, "here": stands_for(&n.is, apps).is_some()})).collect();
            Ok(json!({"on": crate::settings::get().memory.told, "names": names}).to_string())
        }
        ["name", name, is] => {
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            if key(&name).is_empty() || name.split(' ').count() > WORDS {
                return Err(format!("a name has one to {WORDS} words"));
            }
            let what = stands_for(is, apps).ok_or_else(|| format!("there is no app, folder or file “{is}” here, and it isn't a web address"))?;
            let is = match what {
                Is::App(a) => apps[a].name.clone(),
                Is::Does(a, d) => format!("{}: {}", apps[a].name, apps[a].does[d].name),
                Is::Place(_) => (*is).to_owned(),
            };
            Ok(Says::Are { names: vec![name], is, asked: true }.keep(&file, "")?.0 + "\n")
        }
        ["forget", name] => {
            let name = told.get(name).ok_or_else(|| format!("Mike has no name “{name}”"))?.name.clone();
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
        Told { names: vec![Name { name: "lamp".into(), is: "Key Light".into(), ..Name::default() }] }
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
        Told { names }.apply(&mut ctx.apps);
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
        let told = Told { names: vec![Name { name: "sun".into(), is: "Key Light".into(), ..Name::default() }] };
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
