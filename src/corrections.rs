//! What Mike hears wrong, and what the person meant (docs/CORRECTIONS.md):
//! “Kalska” is Kowalska. The person's own, and lists they brought from
//! elsewhere, are in `$XDG_DATA_HOME/mike/corrections`, a file for each.
//!
//! What was spoken is corrected before anything reads it ([`Table::apply`]),
//! but not what steers Mike: a yes stays a yes. Lists are mostly made for
//! dictation or for meetings, where “Show” may be Shaw without harm. Mike
//! gets commands, so a correction of an ordinary word counts only where it
//! is written as a name ([`When`]).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::{control, open, screen::Context, tongue};

pub use crate::window::Change;

/// How many of a language's most used words can't be corrected at all.
const SMALL: usize = 50;
/// The longest a misheard word and what is meant may be, in characters: a
/// name or a few words, and no command in itself.
const LONGEST: usize = 80;
/// The most corrections a list may have.
pub const MOST: usize = 5_000;
/// The languages with a list of ordinary words (`data/words`).
const LANGUAGES: &[&str] = &["en", "nl", "de", "fr", "es", "it", "pt"];

/// A word the person means, and what Mike hears instead: nothing, for a
/// name it should only know.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub meant: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heard: Vec<String>,
}

/// A misheard word and what it should be.
pub type Pair = (String, String);

/// The person's own (`own.json`), and what they chose about others.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub words: Vec<Word>,
    /// Ordinary words to correct everywhere all the same.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub everywhere: Vec<Pair>,
    /// Those of `words` that are a whole command, and count only when they
    /// are all that is said ([`crate::again`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub whole: Vec<Pair>,
    /// Corrections of a list that are turned off; with nothing heard, all
    /// that lists have for that word.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<Pair>,
}

/// A list from elsewhere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    /// What the person knows it by: a file's name, or an address.
    pub from: String,
    /// When it was brought in, in seconds since 1970.
    pub at: u64,
    /// Patterns in it, which Mike doesn't take.
    #[serde(skip_serializing_if = "is_none")]
    pub patterns: usize,
    pub words: Vec<Word>,
    /// Where it is fetched, when it has an address ([`crate::fetched`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<Web>,
}

/// A list's address, and how it is read. Its key is kept apart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    pub url: String,
    /// The header its key goes in; empty for `Authorization`.
    pub header: String,
    /// Its sides the other way round than Mike takes them by itself.
    pub swap: bool,
    /// Which side Mike took for the misheard one when the person looked.
    pub first: Option<bool>,
    /// The last time it was looked at, when that failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<Failed>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Failed {
    pub at: u64,
    pub why: String,
}

fn is_none(n: &usize) -> bool {
    *n == 0
}

/// When something is corrected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    /// Wherever it is heard as a whole word.
    Always,
    /// Only with a capital, and not as a sentence's first word: it is an
    /// ordinary word too.
    AsName,
    /// Only when it is all that is said.
    Whole,
    Never(Why),
}

/// Why something is never corrected.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why {
    /// It steers Mike (yes, stop), or is Mike's name.
    Steers,
    /// Nearly every sentence has it (“to”, “de”).
    Small,
    /// Another correction says something else of it.
    Disagrees,
    /// The person turned it off.
    Off,
    /// Its script has no spaces between words.
    NoSpaces,
    /// It is no word, or far too long for one.
    NoWord,
}

/// A correction and when it is made.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub heard: String,
    pub meant: String,
    pub when: When,
    /// Which of the lists it is from; none for the person's own.
    pub list: Option<usize>,
}

/// The person's own corrections and their lists, as they are kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub own: Own,
    /// By the name of each one's file, without `.json`.
    pub lists: BTreeMap<String, List>,
}

/// Where they are kept.
pub fn folder() -> PathBuf {
    let [models, _] = crate::ear::model_folders();
    models.with_file_name("corrections")
}

impl Book {
    /// What is in `folder`, and what can't be read there.
    pub fn read(folder: &Path) -> (Book, Vec<String>) {
        let (mut book, mut problems) = (Book::default(), Vec::new());
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "json")) {
            let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&file).map_err(|e| e.to_string());
            let read = text.and_then(|t| if name == "own" { serde_json::from_str(&t).map(|own| book.own = own) } else { serde_json::from_str(&t).map(|l| _ = book.lists.insert(name, l)) }.map_err(|e| e.to_string()));
            problems.extend(read.err().map(|e| format!("{}: {e}", file.display())));
        }
        (book, problems)
    }

    /// Keeps the person's own.
    pub fn keep_own(&self, folder: &Path) -> Result<(), String> {
        keep(&folder.join("own.json"), &self.own)
    }

    /// The person means `meant`, and Mike hears `heard` instead: added to
    /// what it hears for that word already. What one of them was corrected
    /// to before, it no longer is.
    pub fn add(&mut self, meant: &str, heard: &[String]) -> Result<(), String> {
        let meant = tidy(meant);
        if !is_word(&meant) {
            return Err(format!("“{meant}” is no word or name"));
        }
        let heard: Vec<String> = heard.iter().map(|h| tidy(h)).filter(|h| !h.is_empty() && *h != meant).collect();
        if let Some(h) = heard.iter().find(|h| !is_word(h)) {
            return Err(format!("“{h}” is nothing Mike can hear"));
        }
        let keys: HashSet<String> = heard.iter().map(|h| key(h)).collect();
        // (A word that had only this stays, as a name to know. A command
        // that had only this is no name.)
        let whole: HashSet<Pair> = self.own.whole.iter().filter(|(h, _)| keys.contains(&key(h))).cloned().collect();
        self.own.words.iter_mut().for_each(|w| w.heard.retain(|h| !keys.contains(&key(h))));
        self.own.words.retain(|w| !w.heard.is_empty() || w.meant == meant || !whole.iter().any(|(_, m)| *m == w.meant));
        self.own.whole.retain(|p| !whole.contains(p));
        self.own.off.retain(|(h, m)| !((h.is_empty() || keys.contains(&key(h))) && *m == meant));
        match self.own.words.iter_mut().find(|w| w.meant == meant) {
            Some(w) => w.heard.extend(heard),
            None => self.own.words.push(Word { meant, heard }),
        }
        Ok(())
    }

    /// `heard` is taken for `meant` when it is all that is said, or not any
    /// more.
    pub fn whole(&mut self, heard: &str, meant: &str, yes: bool) -> Result<(), String> {
        if !yes {
            self.off(heard, meant);
            self.own.words.retain(|w| w.meant != meant || !w.heard.is_empty());
            return Ok(());
        }
        self.add(meant, &[heard.to_owned()])?;
        self.own.whole.push((tidy(heard), tidy(meant)));
        Ok(())
    }

    /// Nothing is corrected to `meant` any more, whoever says so, and it is
    /// no name of the person's own. Whether there was anything to remove.
    pub fn remove(&mut self, meant: &str) -> bool {
        let had = self.own.words.len();
        self.own.words.retain(|w| w.meant != meant);
        self.own.everywhere.retain(|(_, m)| m != meant);
        self.own.whole.retain(|(_, m)| m != meant);
        let gone = (String::new(), meant.to_owned());
        let listed = !self.own.off.contains(&gone) && self.lists.values().flat_map(|l| &l.words).any(|w| w.meant == meant);
        if listed {
            self.own.off.retain(|(_, m)| m != meant);
            self.own.off.push(gone);
        }
        listed || had > self.own.words.len()
    }

    /// The person means `meant`, and Mike hears just `heard` instead. `was`
    /// is what the word was before; of one that is new here, what is known of
    /// it already stays. What a list has already stays the list's. With
    /// `everywhere`, those that are ordinary words too are corrected
    /// everywhere.
    pub fn set(&mut self, was: Option<&str>, meant: &str, heard: &[String], everywhere: bool, settings: &crate::settings::Listen) -> Result<(), String> {
        let mut new = self.clone();
        let meant = &tidy(meant);
        // What is a whole command stays one.
        let whole: Vec<String> = new.own.whole.iter().filter(|(h, m)| Some(m.as_str()) == was && heard.iter().any(|n| key(n) == key(h))).map(|(h, _)| h.clone()).collect();
        if let Some(was) = was.filter(|w| w != meant) {
            new.remove(was);
        }
        let keys: HashSet<String> = heard.iter().map(|h| key(h)).collect();
        let listed: Vec<String> = new.lists.values().flat_map(|l| &l.words).filter(|w| w.meant == *meant).flat_map(|w| w.heard.clone()).collect();
        if was.is_some_and(|w| w == meant) {
            listed.iter().filter(|h| !keys.contains(&key(h))).for_each(|h| new.off(h, meant));
            new.own.words.iter_mut().filter(|w| w.meant == *meant).for_each(|w| w.heard.clear());
            new.own.everywhere.retain(|(_, m)| m != meant);
        }
        // (One that is turned off, or that others disagree on, becomes the
        // person's own.)
        let table = Table::new(&new, &settings.vocabulary, &settings.name);
        let theirs: HashSet<String> = table.rules.iter().filter(|r| r.list.is_some() && r.meant == *meant && !matches!(r.when, When::Never(Why::Off | Why::Disagrees))).map(|r| key(&r.heard)).collect();
        let mine: Vec<String> = heard.iter().filter(|h| !theirs.contains(&key(h))).cloned().collect();
        if !mine.is_empty() || listed.is_empty() && !table.names().any(|n| n == meant) {
            new.add(meant, &mine)?;
        }
        new.own.whole.extend(whole.into_iter().map(|h| (h, meant.clone())));
        // (A word of the person's that a list has whole needs no second place.)
        new.own.words.retain(|w| w.meant != *meant || !w.heard.is_empty() || listed.is_empty());
        if everywhere {
            let table = Table::new(&new, &settings.vocabulary, &settings.name);
            table.rules.iter().filter(|r| r.meant == *meant && r.when == When::AsName && keys.contains(&key(&r.heard))).for_each(|r| new.everywhere(&r.heard, meant, true));
        }
        *self = new;
        Ok(())
    }

    /// Takes `list` in the place of the one from the same place, or as a new
    /// one; its name.
    pub fn take(&mut self, list: List) -> String {
        let same = |l: &List| match (&l.web, &list.web) {
            (Some(a), Some(b)) => a.url == b.url,
            (None, None) => l.from == list.from,
            _ => false,
        };
        let had = self.lists.iter().find(|(_, l)| same(l)).map(|(id, _)| id.clone());
        let id = had.unwrap_or_else(|| {
            let plain: String = list.from.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
            let plain = plain.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
            let plain = format!("list-{}", plain.chars().take(40).collect::<String>());
            (1..).map(|n| if n == 1 { plain.clone() } else { format!("{plain}-{n}") }).find(|id| !self.lists.contains_key(id)).unwrap_or(plain)
        });
        self.lists.insert(id.clone(), list);
        id
    }

    /// Keeps the list called `id`, or takes its file away when it is gone.
    pub fn keep_list(&self, folder: &Path, id: &str) -> Result<(), String> {
        let file = folder.join(format!("{id}.json"));
        match self.lists.get(id) {
            Some(list) => keep(&file, list),
            None => std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display())),
        }
    }

    /// `heard` is not corrected to `meant` any more.
    pub fn off(&mut self, heard: &str, meant: &str) {
        let same = |h: &str, m: &str| key(h) == key(heard) && m == meant;
        for w in self.own.words.iter_mut().filter(|w| w.meant == meant) {
            w.heard.retain(|h| key(h) != key(heard));
        }
        self.own.everywhere.retain(|(h, m)| !same(h, m));
        self.own.whole.retain(|(h, m)| !same(h, m));
        let listed = self.lists.values().flat_map(|l| &l.words).any(|w| w.heard.iter().any(|h| same(h, &w.meant)));
        if listed && !self.own.off.iter().any(|(h, m)| same(h, m)) {
            self.own.off.push((heard.to_owned(), meant.to_owned()));
        }
    }

    /// Whether `heard` is corrected to `meant` everywhere, although it is an
    /// ordinary word too.
    pub fn everywhere(&mut self, heard: &str, meant: &str, yes: bool) {
        self.own.everywhere.retain(|(h, m)| !(key(h) == key(heard) && m == meant));
        if yes {
            self.own.everywhere.push((heard.to_owned(), meant.to_owned()));
        }
    }
}

/// Whether `heard` may be taken for `meant` when it is all that is said.
pub fn may_be_whole(heard: &str, meant: &str, called: &str) -> bool {
    is_word(heard) && is_word(meant) && key(heard) != key(called) && control::control(heard).is_none() && control::control(meant).is_none()
}

/// Writes `what` to `file`, which only the person can read.
fn keep(file: &Path, what: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_string_pretty(what).map_err(|e| e.to_string())? + "\n";
    crate::settings::put(file, &text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Without space round it, and with one space between its words.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `text` may be a word or a name of a few.
fn is_word(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric) && text.chars().count() <= LONGEST && !text.chars().any(char::is_control)
}

/// What two ways to write the same misheard word have in common: small
/// letters, a straight apostrophe, and nothing but words.
fn key(text: &str) -> String {
    let text = text.trim_matches(|c: char| c.is_whitespace() || ".,!?;:…\"“”„«»()".contains(c));
    tidy(text).chars().flat_map(|c| if c == '’' { '\''.to_lowercase() } else { c.to_lowercase() }).collect()
}

/// A whole command by its words alone: however it is written, as the speech
/// model puts a comma here and there.
fn spoken(text: &str) -> String {
    key(text).split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The words in `text`, by where they begin and end.
fn words(text: &str) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_alphanumeric()) {
        match all.last_mut() {
            Some(last) if last.1 == i => last.1 = i + c.len_utf8(),
            _ => all.push((i, i + c.len_utf8())),
        }
    }
    all
}

/// The parts of `text` that are letters alone, in small ones.
fn letters(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase)
}

/// What is known of a language's words.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Use {
    Small,
    Ordinary,
}

/// Where the lists of ordinary words are: beside this program when it is
/// installed, else where it was built.
fn lists_of_words() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/words"));
    }
    let exe = std::env::current_exe().ok()?;
    std::iter::once(exe.with_file_name("words")).chain(exe.ancestors().skip(1).take(5).map(|d| d.join("data/words"))).find(|d| d.join("en.txt").is_file())
}

/// How much those of `asked` are used that are ordinary words in a language
/// the person speaks to Mike. None when the lists aren't there: then any
/// word may be one.
fn ordinary(asked: &HashSet<String>) -> Option<HashMap<String, Use>> {
    let folder = lists_of_words()?;
    let mut found = HashMap::new();
    for language in LANGUAGES.iter().filter(|l| tongue::speaks(l)) {
        let text = std::fs::read_to_string(folder.join(format!("{language}.txt"))).ok()?;
        for (i, w) in text.lines().enumerate().filter(|(_, w)| asked.contains(*w)) {
            let used = if i < SMALL { Use::Small } else { Use::Ordinary };
            let was = found.entry(w.to_owned()).or_insert(used);
            if used == Use::Small {
                *was = used;
            }
        }
    }
    Some(found)
}

/// What is corrected, ready for use.
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub rules: Vec<Rule>,
    /// The rules that are used, by what is heard.
    by_key: HashMap<String, usize>,
    /// The most words one of them has.
    longest: usize,
    /// The whole commands among them, by their words alone.
    whole: HashMap<String, usize>,
    /// The right spellings, the person's own first.
    names: Vec<String>,
    /// Mike's own name.
    called: String,
}

impl When {
    /// As the window is told of it.
    pub fn name(self) -> &'static str {
        match self {
            When::Always => "always",
            When::AsName => "as_name",
            When::Whole => "whole",
            When::Never(Why::Steers) => "steers",
            When::Never(Why::Small) => "small",
            When::Never(Why::Disagrees) => "disagrees",
            When::Never(Why::Off) => "off",
            When::Never(Why::NoSpaces) => "no_spaces",
            When::Never(Why::NoWord) => "no_word",
        }
    }
}

impl Table {
    /// Judges what is in `book`. `known` are the names in the settings,
    /// `called` is Mike's own.
    pub fn new(book: &Book, known: &[String], called: &str) -> Table {
        let mut rules: Vec<Rule> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        // What is a right spelling for someone isn't a misheard word.
        let mut right: HashMap<String, HashSet<&str>> = HashMap::new();
        for meant in known {
            right.entry(key(meant)).or_default().insert(meant);
        }
        // (Newest list last, as the person sees them.)
        let mut lists: Vec<(usize, &List)> = book.lists.values().enumerate().collect();
        lists.sort_by_key(|(_, l)| l.at);
        let all = std::iter::once((None, &book.own.words)).chain(lists.iter().map(|(i, l)| (Some(*i), &l.words)));
        let chosen = |of: &[Pair]| of.iter().map(|(h, m)| (key(h), m.clone())).collect::<HashSet<Pair>>();
        let whole = chosen(&book.own.whole);
        let gone: HashSet<&str> = book.own.off.iter().filter(|(h, _)| h.is_empty()).map(|(_, m)| m.as_str()).collect();
        for (list, words) in all {
            for w in words.iter().filter(|w| is_word(&w.meant) && !(list.is_some() && gone.contains(w.meant.as_str()))) {
                // (A command is no name.)
                if list.is_some() || w.heard.is_empty() || !w.heard.iter().all(|h| whole.contains(&(key(h), w.meant.clone()))) {
                    right.entry(key(&w.meant)).or_default().insert(&w.meant);
                    names.push(w.meant.clone());
                }
                for heard in w.heard.iter().filter(|h| **h != w.meant) {
                    rules.push(Rule { heard: heard.clone(), meant: w.meant.clone(), when: When::Always, list });
                }
            }
        }
        let keys: Vec<String> = rules.iter().map(|r| key(&r.heard)).collect();
        let asked: HashSet<String> = keys.iter().flat_map(|k| letters(k)).collect();
        let used = if asked.is_empty() { Some(HashMap::new()) } else { ordinary(&asked) };
        // Who says what of a word: the person, else all of the lists.
        let mut mine: HashMap<&str, &str> = HashMap::new();
        let mut theirs: HashMap<&str, HashSet<&str>> = HashMap::new();
        let (off, everywhere) = (chosen(&book.own.off), chosen(&book.own.everywhere));
        let is = |of: &HashSet<Pair>, k: &str, meant: &str| !of.is_empty() && of.contains(&(k.to_owned(), meant.to_owned()));
        for (r, k) in rules.iter().zip(&keys) {
            match r.list {
                None => _ = mine.entry(k).or_insert(&r.meant),
                Some(_) if is(&off, k, &r.meant) => {}
                Some(_) => _ = theirs.entry(k).or_default().insert(&r.meant),
            }
        }
        let when: Vec<When> = rules
            .iter()
            .zip(&keys)
            .map(|(r, k)| {
                let disagrees = match r.list {
                    None => mine[k.as_str()] != r.meant,
                    Some(_) => mine.get(k.as_str()).is_some_and(|m| *m != r.meant) || theirs.get(k.as_str()).is_some_and(|t| t.len() > 1) || (*k != key(&r.meant) && right.contains_key(k)),
                };
                if r.list.is_none() && is(&whole, k, &r.meant) {
                    return if may_be_whole(&r.heard, &r.meant, called) { When::Whole } else { When::Never(Why::Steers) };
                }
                match judge(&r.heard, &r.meant, k, used.as_ref(), called) {
                    When::Never(why) => When::Never(why),
                    _ if r.list.is_some() && is(&off, k, &r.meant) => When::Never(Why::Off),
                    _ if disagrees => When::Never(Why::Disagrees),
                    When::AsName if is(&everywhere, k, &r.meant) => When::Always,
                    when => when,
                }
            })
            .collect();
        let (mut by_key, mut by_all) = (HashMap::new(), HashMap::new());
        let mut longest = 0;
        for (i, ((r, when), k)) in rules.iter_mut().zip(when).zip(&keys).enumerate() {
            r.when = when;
            if when == When::Whole {
                by_all.insert(spoken(&r.heard), i);
            } else if !matches!(when, When::Never(_)) {
                longest = longest.max(words(k).len());
                by_key.entry(k.clone()).or_insert(i);
            }
        }
        let mut seen = HashSet::new();
        names.retain(|n| seen.insert(n.clone()));
        Table { rules, by_key, longest, whole: by_all, names, called: called.to_owned() }
    }

    /// The right spellings of names and words, the person's own first.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// What those who say something of `heard` take it for.
    pub fn meant(&self, heard: &str) -> Vec<&str> {
        let k = key(heard);
        self.rules.iter().filter(|r| r.when != When::Never(Why::Off) && key(&r.heard) == k).map(|r| r.meant.as_str()).collect()
    }

    /// `said` as it was meant, and what was changed in it: as a whole, unless
    /// it may have been said to somebody else, or word for word.
    pub fn corrected(&self, said: &str, ctx: &Context, to_mike: bool) -> (String, Vec<Change>) {
        to_mike.then(|| self.apply_whole(said)).flatten().unwrap_or_else(|| self.apply(said, ctx))
    }

    /// What `said` is taken for when the whole of it is a command that Mike
    /// is known to hear wrong, with or without its name before it.
    pub fn apply_whole(&self, said: &str) -> Option<(String, Vec<Change>)> {
        if self.whole.is_empty() {
            return None;
        }
        let begins = open::called(said, &self.called).map_or(0, |rest| said.len() - rest.len());
        let rest = &said[begins..];
        let rule = &self.rules[*self.whole.get(&spoken(rest))?];
        let ends = words(rest).last()?.1;
        let heard = rest[..ends].trim_start_matches(|c: char| !c.is_alphanumeric());
        let after = if rule.meant.ends_with(char::is_alphanumeric) { rest[ends..].trim_end() } else { "" };
        Some((format!("{}{}{after}", &said[..begins], rule.meant), vec![Change { heard: heard.to_owned(), meant: rule.meant.clone(), at: begins }]))
    }

    /// `said` as it was meant, on this screen, and what was changed in it.
    /// Each word is looked at once, as part of the longest correction that
    /// fits there.
    pub fn apply(&self, said: &str, ctx: &Context) -> (String, Vec<Change>) {
        let as_it_is = || (said.to_owned(), Vec::new());
        if self.by_key.is_empty() || control::control(said).is_some() {
            return as_it_is();
        }
        let german = tongue::language_of(said) == Some("de");
        // Where the command begins, after “Mike,”.
        let begins = open::called(said, &self.called).map_or(0, |rest| said.len() - rest.len());
        let all = words(said);
        let (mut text, mut changes, mut done) = (String::with_capacity(said.len()), Vec::new(), 0);
        let mut i = 0;
        while i < all.len() {
            let from = all[i].0;
            let starts = i == 0 || all[i - 1].1 <= begins && from >= begins || said[all[i - 1].1..from].contains(['.', '!', '?', ':', '"', '“', '„', '«', '\n']);
            let found = (1..=self.longest.min(all.len() - i)).rev().find_map(|n| {
                let heard = &said[from..all[i + n - 1].1];
                let rule = &self.rules[*self.by_key.get(&key(heard))?];
                let capital = heard.starts_with(char::is_uppercase);
                let counts = rule.when == When::Always || capital && !starts && !german;
                let changes = heard != rule.meant && !(key(heard) != key(&rule.meant) && shows(ctx, heard, rule.when));
                (counts && changes).then_some((n, heard, rule, capital))
            });
            let Some((n, heard, rule, capital)) = found else {
                i += 1;
                continue;
            };
            text.push_str(&said[done..from]);
            let mut first = rule.meant.chars();
            // (A sentence goes on beginning with a capital.)
            let meant = if starts && capital { first.next().map(|c| c.to_uppercase().collect::<String>() + first.as_str()).unwrap_or_default() } else { rule.meant.clone() };
            changes.push(Change { heard: heard.to_owned(), meant: meant.clone(), at: text.len() });
            text.push_str(&meant);
            i += n;
            done = all[i - 1].1;
        }
        text.push_str(&said[done..]);
        // No list makes a yes, or any word for Mike, of something else.
        if changes.is_empty() || control::control(&text).is_some() { as_it_is() } else { (text, changes) }
    }
}

/// When `heard`, which is `k` by its [`key`], may be corrected to `meant`,
/// by itself.
fn judge(heard: &str, meant: &str, k: &str, used: Option<&HashMap<String, Use>>, called: &str) -> When {
    let edge = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    if !is_word(heard) || !is_word(meant) || !edge(k.chars().next()) || !edge(k.chars().last()) {
        return When::Never(Why::NoWord);
    }
    if heard.chars().any(tongue::is_solid) {
        return When::Never(Why::NoSpaces);
    }
    if control::control(heard).is_some() || k == key(called) {
        return When::Never(Why::Steers);
    }
    let parts: Vec<String> = letters(k).collect();
    if !parts.is_empty() && used.is_some_and(|u| parts.iter().all(|p| u.get(p) == Some(&Use::Small))) {
        return When::Never(Why::Small);
    }
    if k == key(meant) {
        // Only the capitals change.
        return When::Always;
    }
    // (Without letters it is a number; without the lists, anything.)
    if used.is_none_or(|u| parts.iter().all(|p| u.contains_key(p))) { When::AsName } else { When::Always }
}

/// Whether something on the screen is called `heard`: a button, a menu, a
/// window or an app. What is no ordinary word may be a part of a window's
/// title (“Kalska.txt”).
fn shows(ctx: &Context, heard: &str, when: When) -> bool {
    let heard = key(heard);
    let is = |name: &str| key(name) == heard;
    let part = |title: &str| {
        let title = key(title);
        words(&title).iter().any(|(from, _)| title[*from..].strip_prefix(heard.as_str()).is_some_and(|rest| !rest.starts_with(char::is_alphanumeric)))
    };
    ctx.windows.iter().any(|w| is(&w.title) || when == When::Always && part(&w.title))
        || ctx.menus.entries.iter().any(|e| is(&e.label) || e.path.iter().any(|p| is(p)))
        || ctx.apps.iter().any(|a| is(&a.name) || a.theirs.iter().chain(&a.also).any(|n| is(n)))
        || ctx.focused.iter().flat_map(|t| &t.nodes).any(|n| n.name.as_deref().is_some_and(is))
}

/// Which files there are, and when each changed.
type Stamp = Vec<(PathBuf, Option<SystemTime>, u64)>;

fn stamp(folder: &Path) -> Stamp {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Stamp = files.map(|f| (f.path(), f.metadata().ok())).map(|(p, m)| (p, m.as_ref().and_then(|m| m.modified().ok()), m.map_or(0, |m| m.len()))).collect();
    all.sort();
    all
}

/// The corrections as they are now: read again when a file has changed, so
/// that what the person changes counts for the next words.
pub fn now() -> Arc<Table> {
    static NOW: Mutex<Option<(Stamp, Arc<Table>)>> = Mutex::new(None);
    // Tests have none, whatever the person's own are.
    if cfg!(test) {
        return Arc::default();
    }
    let folder = folder();
    let is = stamp(&folder);
    let mut now = NOW.lock().unwrap();
    if let Some((_, table)) = now.as_ref().filter(|(was, _)| *was == is) {
        return table.clone();
    }
    let (book, problems) = Book::read(&folder);
    for p in problems {
        eprintln!("mike: {p}");
    }
    let listen = &crate::settings::get().listen;
    let table = Arc::new(Table::new(&book, &listen.vocabulary, &listen.name));
    *now = Some((is, table.clone()));
    table
}

/// From now on `heard` is taken for `meant` when it is all that is said, or
/// no longer.
pub fn keep_whole(heard: &str, meant: &str, yes: bool) -> Result<(), String> {
    let folder = folder();
    let (mut book, problems) = Book::read(&folder);
    if let Some(p) = problems.first() {
        return Err(format!("{p}, so nothing is changed"));
    }
    book.whole(heard, meant, yes)?;
    book.keep_own(&folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{App, MenuEntry, Window};

    fn word(meant: &str, heard: &[&str]) -> Word {
        Word { meant: meant.into(), heard: heard.iter().map(|h| (*h).to_owned()).collect() }
    }

    fn own(words: &[(&str, &[&str])]) -> Book {
        Book { own: Own { words: words.iter().map(|(m, h)| word(m, h)).collect(), ..Own::default() }, ..Book::default() }
    }

    fn list(book: &mut Book, name: &str, words: &[(&str, &[&str])]) {
        book.lists.insert(name.into(), List { from: format!("{name}.csv"), words: words.iter().map(|(m, h)| word(m, h)).collect(), ..List::default() });
    }

    fn table(book: &Book) -> Table {
        Table::new(book, &[], "Mike")
    }

    fn when(book: &Book, heard: &str) -> Vec<When> {
        table(book).rules.iter().filter(|r| r.heard == heard).map(|r| r.when).collect()
    }

    fn said(t: &Table, text: &str) -> String {
        t.apply(text, &Context::default()).0
    }

    /// A whole command counts when it is all that is said, and is no name.
    #[test]
    fn a_command_is_put_right_as_a_whole() {
        let mut book = own(&[("Shaw", &["Show"])]);
        book.whole("Clothes the tap", "Close the tab", true).unwrap();
        book.whole("Is it the problem", "Exit the program", true).unwrap();
        let t = table(&book);
        let whole = |said: &str| t.apply_whole(said).map(|(text, _)| text);
        assert_eq!(whole("Clothes the tap.").as_deref(), Some("Close the tab."));
        assert_eq!(whole("clothes, the tap").as_deref(), Some("Close the tab"));
        assert_eq!(whole("Mike, clothes the tap.").as_deref(), Some("Mike, Close the tab."));
        assert_eq!(t.apply_whole("Hey Mike, is it the problem?").unwrap().1, [Change { heard: "is it the problem".into(), meant: "Exit the program".into(), at: 10 }]);
        for other in ["Clothes the tap again.", "Put the clothes the tap", "Tap.", "", "Mike."] {
            assert_eq!(whole(other), None, "{other}");
            assert_eq!(said(&t, other), other);
        }
        assert_eq!(said(&t, "Clothes the tap."), "Clothes the tap.");
        assert_eq!(t.names().collect::<Vec<_>>(), ["Shaw"]);
        // Nothing that steers Mike, either way.
        for (heard, meant) in [("Yes", "Save it"), ("Stock", "Stop"), ("Mike", "Save it")] {
            let mut book = Book::default();
            book.whole(heard, meant, true).unwrap();
            assert_eq!(table(&book).apply_whole(heard), None, "{heard}");
        }
    }

    /// It stays one while the person changes it, and leaves nothing behind.
    #[test]
    fn a_whole_command_is_changed_and_taken_back() {
        let listen = crate::settings::Settings::default().listen;
        let mut book = Book::default();
        let heard = || vec!["Clothes the tap".to_owned()];
        book.whole("Clothes the tap", "Close the tab", true).unwrap();
        book.set(Some("Close the tab"), "Close this tab", &heard(), false, &listen).unwrap();
        assert_eq!(table(&book).apply_whole("Clothes the tap").unwrap().0, "Close this tab");
        book.set(Some("Close this tab"), "Close this tab", &[heard(), vec!["Kloza".into()]].concat(), false, &listen).unwrap();
        assert_eq!((when(&book, "Clothes the tap"), when(&book, "Kloza")), (vec![When::Whole], vec![When::Always]));
        // Taken for something else now.
        book.whole("clothes the tap", "Close the top", true).unwrap();
        assert_eq!(table(&book).apply_whole("Clothes the tap").unwrap().0, "Close the top");
        book.whole("clothes the tap", "Close the top", false).unwrap();
        book.off("Kloza", "Close this tab");
        book.remove("Close this tab");
        assert_eq!(book, Book::default());
    }

    /// A name that is no ordinary word is put right wherever it is heard,
    /// as a whole word and however it is written.
    #[test]
    fn a_misheard_name_is_put_right() {
        let t = table(&own(&[("Kowalska", &["Kalska"]), ("Sanne Bakker", &["Sandbaker"]), ("Le Guin", &["Legin", "Lee Gwin"]), ("Olo", &["olo"]), ("van Dorstwijk", &["Dorstwick"])]));
        for (heard, meant) in [
            ("Mail Kalska about Friday.", "Mail Kowalska about Friday."),
            ("Zoek Kalska's rapport, en Sandbaker.", "Zoek Kowalska's rapport, en Sanne Bakker."),
            ("find lee  gwin", "find Le Guin"),
            ("Open olo.", "Open Olo."),
            ("Kalska called. Mail her.", "Kowalska called. Mail her."),
            // A sentence goes on beginning with a capital.
            ("Dorstwick called.", "Van Dorstwijk called."),
            ("Kalskaya and Leginski stay, and so does le-gin.", "Kalskaya and Leginski stay, and so does le-gin."),
            ("Lee, Gwin", "Lee, Gwin"),
            ("Mail Kowalska.", "Mail Kowalska."),
        ] {
            assert_eq!(said(&t, heard), meant);
        }
        let (text, changes) = t.apply("Mail Kalska and Legin.", &Context::default());
        assert_eq!(changes.iter().map(|c| (c.heard.as_str(), &text[c.at..c.at + c.meant.len()])).collect::<Vec<_>>(), [("Kalska", "Kowalska"), ("Legin", "Le Guin")]);
    }

    /// An ordinary word counts only as a name: with a capital, not as the
    /// first word of a sentence or after “Mike,”, and not in German.
    #[test]
    fn an_ordinary_word_only_as_a_name() {
        let mut book = own(&[("Shaw", &["Show"]), ("Kuhn", &["Kun"]), ("Mailroom", &["mail room"])]);
        let t = table(&book);
        assert!(t.rules.iter().all(|r| r.when == When::AsName), "{:?}", t.rules);
        for (heard, meant) in [
            ("Mail Show about Friday.", "Mail Shaw about Friday."),
            ("Show me the notes.", "Show me the notes."),
            ("Save it. Show me the notes.", "Save it. Show me the notes."),
            ("Mike, Show me the notes.", "Mike, Show me the notes."),
            ("Hey Mike. Mail Show.", "Hey Mike. Mail Shaw."),
            ("Please show me the notes.", "Please show me the notes."),
            ("Kun je Kun mailen?", "Kun je Kuhn mailen?"),
            ("Zeig mir bitte die Show und das Dokument.", "Zeig mir bitte die Show und das Dokument."),
            ("Open mail room.", "Open mail room."),
        ] {
            assert_eq!(said(&t, heard), meant);
        }
        book.everywhere("mail room", "Mailroom", true);
        assert_eq!(said(&table(&book), "Open mail room."), "Open Mailroom.");
        book.everywhere("Mail Room", "Mailroom", false);
        assert_eq!(said(&table(&book), "Open mail room."), "Open mail room.");
    }

    /// Nothing changes what steers Mike, its name, or the smallest words,
    /// and nothing becomes a yes.
    #[test]
    fn what_steers_mike_is_never_touched() {
        let mut book = own(&[("Jess", &["yes", "Yes please"]), ("Stef", &["stop", "halt", "para"]), ("Maike", &["Mike"]), ("Thé", &["the", "de", "to the"]), ("yes", &["Kalska"]), ("stop it", &["Legin"])]);
        for heard in ["yes", "Yes please", "stop", "halt", "para", "Mike"] {
            assert_eq!(when(&book, heard), [When::Never(Why::Steers)], "{heard}");
        }
        for heard in ["the", "de", "to the"] {
            assert_eq!(when(&book, heard), [When::Never(Why::Small)], "{heard}");
            book.everywhere(heard, "Thé", true);
            assert_eq!(when(&book, heard), [When::Never(Why::Small)], "{heard}");
        }
        for text in ["Kalska.", "Kalska, please.", "Legin", "Stop.", "Ja, graag."] {
            assert_eq!(said(&table(&book), text), text);
        }
        assert_eq!(said(&table(&book), "Mail Kalska."), "Mail yes.");
    }

    #[test]
    fn what_is_no_word_is_never_used() {
        let long = "x".repeat(LONGEST + 1);
        let mut book = Book::default();
        list(&mut book, "a", &[("Kowalska", &["…", "", "C++", &long]), (&long, &["Kalska"]), ("小明", &["小名"]), ("Delete\nall", &["Legin"])]);
        let t = table(&book);
        assert_eq!(t.rules.iter().map(|r| r.when).collect::<Vec<_>>(), [Why::NoWord, Why::NoWord, Why::NoWord, Why::NoWord, Why::NoSpaces].map(When::Never));
        assert_eq!(said(&t, "Mail Kalska and Legin in C++."), "Mail Kalska and Legin in C++.");
    }

    /// The person's own win from any list. Lists that disagree, or that
    /// correct what is a right spelling elsewhere, wait for the person.
    #[test]
    fn who_wins_when_corrections_disagree() {
        let mut book = own(&[("Kowalska", &["Kalska"]), ("Legin", &[])]);
        list(&mut book, "a", &[("Kalski", &["Kalska"]), ("Le Guin", &["Legin"]), ("Wieringa", &["Wieringer"]), ("Fitz", &["Fitsch"]), ("Olo", &["olo", "Ollo"])]);
        list(&mut book, "b", &[("Wierenga", &["wieringer"]), ("Fitz", &["Fitsch"]), ("Olo", &["olo"])]);
        assert_eq!(when(&book, "Kalska"), [When::Always, When::Never(Why::Disagrees)]);
        assert_eq!(when(&book, "Legin"), [When::Never(Why::Disagrees)]);
        assert_eq!(when(&book, "Wieringer"), [When::Never(Why::Disagrees)]);
        assert_eq!(when(&book, "Fitsch"), [When::Always, When::Always]);
        assert_eq!(said(&table(&book), "Mail Kalska, Legin, Wieringer, Fitsch and olo."), "Mail Kowalska, Legin, Wieringer, Fitz and Olo.");
        // With one of the two turned off, the other counts.
        book.off("Wieringer", "Wierenga");
        assert_eq!(said(&table(&book), "Mail Wieringer."), "Mail Wieringa.");
        // What is in the settings as a name was heard right.
        let t = Table::new(&book, &["Fitsch".into()], "Mike");
        assert_eq!(said(&t, "Mail Fitsch."), "Mail Fitsch.");
    }

    /// One pass: what a correction wrote no other changes, and the longest
    /// that fits goes first.
    #[test]
    fn each_word_is_looked_at_once() {
        let t = table(&own(&[("Legin", &["Kalska"]), ("Le Guin", &["Legin"]), ("Ursula Le Guin", &["Ursula Legin"]), ("Wieringa", &["Show"]), ("Show van Dam", &["Show Vandam"])]));
        assert_eq!(said(&t, "Mail Kalska, Ursula Legin and Show Vandam."), "Mail Legin, Ursula Le Guin and Show van Dam.");
        // The longer one doesn't count as the first words, the shorter does.
        let t = table(&own(&[("Mark de Vries", &["Mark Freeze"]), ("Vreeze", &["Freezze"])]));
        assert_eq!(said(&t, "Mark Freeze it. Ask Mark Freeze and Freezze."), "Mark Freeze it. Ask Mark de Vries and Vreeze.");
    }

    /// What is called that on the screen was heard right.
    #[test]
    fn the_screen_wins() {
        let t = table(&own(&[("Kowalska", &["Kalska"]), ("Male", &["Mail"]), ("Exbert", &["Export"]), ("Olo", &["olo"])]));
        let mut ctx = Context::default();
        let text = "Ask Mail to Export Kalska.";
        assert_eq!(t.apply(text, &ctx).0, "Ask Male to Exbert Kowalska.");
        ctx.apps.push(App { name: "Mail".into(), ..App::default() });
        ctx.menus.entries.push(MenuEntry { path: vec!["File".into()], label: "Export…".into(), command: "export".into(), keys: None, enabled: true, checked: false });
        ctx.windows.push(Window { title: "Kalska.txt - StyledEdit".into(), ..Window::default() });
        assert_eq!(t.apply(text, &ctx).0, text);
        ctx.windows[0].title = "Kalskaya.txt".into();
        ctx.apps[0].name = "Olo".into();
        assert_eq!(t.apply("Ask Mail to Export Kalska to olo.", &ctx).0, "Ask Male to Export Kowalska to Olo.");
    }

    /// What the person changes: a misheard word goes with the word meant
    /// last, and what they took out of a list stays out of it.
    #[test]
    fn the_person_changes_the_list() {
        let mut book = Book::default();
        list(&mut book, "a", &[("Kowalska", &["Kalska", "Kovalska"]), ("Shaw", &["Show"])]);
        book.add(" Ursula  Le Guin ", &["Legin".into(), "Legin".into(), "Ursula Le Guin".into()]).unwrap();
        book.add("Leggin", &["legin".into()]).unwrap();
        assert_eq!(book.own.words[0], word("Ursula Le Guin", &[]));
        assert_eq!(said(&table(&book), "Mail Legin."), "Mail Leggin.");
        assert!(book.add("Anna", &["?!".into()]).is_err() && book.add("  ", &[]).is_err());
        book.off("kalska", "Kowalska");
        assert_eq!(said(&table(&book), "Mail Kalska and Kovalska."), "Mail Kalska and Kowalska.");
        // Added by hand, it counts again.
        book.add("Kowalska", &["Kalska".into()]).unwrap();
        assert_eq!(said(&table(&book), "Mail Kalska."), "Mail Kowalska.");
        assert!(book.remove("Kowalska") && !book.remove("Nobody"));
        assert_eq!(said(&table(&book), "Mail Kalska and Kovalska."), "Mail Kalska and Kovalska.");
        // Fetched again, the list has them still, and they stay off.
        list(&mut book, "a", &[("Kowalska", &["Kalska", "Kovalska"])]);
        assert_eq!(said(&table(&book), "Mail Kalska and Kovalska."), "Mail Kalska and Kovalska.");
    }

    /// A word as the person leaves it in the window: what a list has stays
    /// the list's, and only what they changed is their own.
    #[test]
    fn a_word_is_changed() {
        let listen = crate::settings::Settings::default().listen;
        let heard = |h: &[&str]| h.iter().map(|h| (*h).to_owned()).collect::<Vec<_>>();
        let mut book = Book::default();
        list(&mut book, "a", &[("Kowalska", &["Kalska", "Kovalska"]), ("Shaw", &["Show"]), ("Wieringa", &["Wieringer"])]);
        list(&mut book, "b", &[("Wierenga", &["Wieringer"])]);
        book.set(Some("Kowalska"), "Kowalska", &heard(&["Kalska", "Kovalska"]), false, &listen).unwrap();
        assert_eq!(book.own, Own::default());
        book.set(Some("Kowalska"), "Kowalska", &heard(&["Kalska", "Kowalsca"]), false, &listen).unwrap();
        assert_eq!((&book.own.words[..], &book.own.off[..]), (&[word("Kowalska", &["Kowalsca"])][..], &[("Kovalska".to_owned(), "Kowalska".to_owned())][..]));
        // Kept as it is, one that lists disagree on is the person's choice.
        book.set(Some("Wieringa"), "Wieringa", &heard(&["Wieringer"]), false, &listen).unwrap();
        assert_eq!(said(&table(&book), "Mail Wieringer and Kovalska."), "Mail Wieringa and Kovalska.");
        book.set(Some("Shaw"), "Shaw", &heard(&["Show", "Sjaw"]), true, &listen).unwrap();
        assert_eq!(book.own.everywhere, [("Show".to_owned(), "Shaw".to_owned())]);
        book.set(Some("Shaw"), "Shaw", &heard(&["Show"]), false, &listen).unwrap();
        assert!(book.own.everywhere.is_empty() && book.own.words.iter().all(|w| w.meant != "Shaw"));
        // Spelt otherwise, the old one goes.
        book.set(Some("Shaw"), "Shore", &heard(&["Show"]), false, &listen).unwrap();
        assert_eq!(said(&table(&book), "Mail Show."), "Mail Shore.");
        assert!(!table(&book).names().any(|n| n == "Shaw"));
        // From the conversation: what was known of it stays.
        book.set(None, "Kowalska", &heard(&["Kalsca"]), false, &listen).unwrap();
        assert_eq!(said(&table(&book), "Mail Kalsca, Kowalsca and Kalska."), "Mail Kowalska, Kowalska and Kowalska.");
        book.set(None, "Lisbon", &[], false, &listen).unwrap();
        assert!(table(&book).names().any(|n| n == "Lisbon"));
        let was = book.clone();
        assert!(book.set(Some("Lisbon"), " ", &[], false, &listen).is_err() && book == was);
    }

    #[test]
    fn a_list_takes_the_place_of_the_one_before() {
        let from = |from: &str| List { from: from.into(), ..List::default() };
        let mut book = Book::default();
        assert_eq!(book.take(from("My names.csv")), "list-my-names-csv");
        assert_eq!(book.take(from("My names.csv")), "list-my-names-csv");
        assert_eq!(book.take(from("my-names.csv")), "list-my-names-csv-2");
        assert_eq!(book.take(from("own")), "list-own");
        assert_eq!(book.take(from("名前")), "list-");
        assert_eq!(book.lists.len(), 4);
    }

    /// What is kept is read again as it was, and a file that can't be read
    /// is told of and takes nothing else with it.
    #[test]
    fn what_is_kept_is_read_again() {
        let dir = std::env::temp_dir().join(format!("mike-corrections-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Book::read(&dir), (Book::default(), vec![]));
        let mut book = own(&[("Kowalska", &["Kalska"]), ("Lisbon", &[])]);
        list(&mut book, "names", &[("Shaw", &["Show"])]);
        book.everywhere("Show", "Shaw", true);
        book.keep_own(&dir).unwrap();
        keep(&dir.join("names.json"), &book.lists["names"]).unwrap();
        assert_eq!(Book::read(&dir), (book, vec![]));
        let was = stamp(&dir);
        std::fs::write(dir.join("names.json"), "{").unwrap();
        assert_ne!(stamp(&dir), was);
        let (read, problems) = Book::read(&dir);
        assert!(read.lists.is_empty() && read.own.words.len() == 2 && problems.len() == 1, "{problems:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every sentence the tests have, in seven languages.
    fn commands() -> Vec<String> {
        fn of(v: &serde_json::Value, all: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(o) => o.iter().for_each(|(k, v)| match v.as_str().filter(|_| k == "said") {
                    Some(s) => all.push(s.to_owned()),
                    None => of(v, all),
                }),
                serde_json::Value::Array(a) => a.iter().for_each(|v| of(v, all)),
                _ => {}
            }
        }
        let (mut all, tests) = (Vec::new(), Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"));
        for f in std::fs::read_dir(tests.join("eval")).unwrap().flatten() {
            of(&serde_json::from_str(&std::fs::read_to_string(f.path()).unwrap()).unwrap(), &mut all);
        }
        for f in std::fs::read_dir(tests.join("said")).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "txt")) {
            all.extend(std::fs::read_to_string(f.path()).unwrap().lines().filter_map(|l| l.rsplit_once(" = ")).map(|(said, _)| said.to_owned()));
        }
        all
    }

    /// A list made to do harm: every word of a command, by itself and with
    /// the one after it, is the misheard form of some name. In a command
    /// with no capital but its first, nothing changes, except for words
    /// that aren't among the ordinary ones.
    #[test]
    fn a_list_of_ordinary_words_changes_no_command() {
        let commands = commands();
        assert!(commands.len() > 1000, "{}", commands.len());
        let (mut book, mut heard) = (Book::default(), HashSet::new());
        for c in &commands {
            let w = words(c);
            heard.extend(w.iter().map(|(a, b)| key(&c[*a..*b])));
            heard.extend(w.windows(2).map(|w| key(&c[w[0].0..w[1].1])));
        }
        let all: HashSet<String> = heard.iter().flat_map(|h| letters(h)).collect();
        let known = ordinary(&all).unwrap();
        heard.retain(|h| letters(h).all(|w| known.contains_key(&w)));
        assert!(heard.len() > 3000, "{}", heard.len());
        book.lists.insert("harm".into(), List { words: heard.iter().map(|h| Word { meant: format!("Xy {h}"), heard: vec![h.clone()] }).collect(), ..List::default() });
        let t = table(&book);
        let mut names = 0;
        for c in &commands {
            let (text, changes) = t.apply(c, &Context::default());
            for change in &changes {
                assert!(change.heard.starts_with(char::is_uppercase) && change.at > 0, "{c} became {text}");
            }
            names += usize::from(!changes.is_empty());
        }
        // (“Open Downloads”, “in January”: a capital inside, which the
        // screen and a real list's being about names keep out of harm.)
        assert!(names * 10 < commands.len(), "{names} of {}", commands.len());
    }
}
