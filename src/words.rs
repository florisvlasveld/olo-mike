//! `mike words`: the names and words Mike knows, what it hears instead, and
//! when it corrects that ([`crate::corrections`]). On its own it lists them.
//!
//! - `add MEANT HEARD…` and `remove MEANT` change the person's own.
//! - `off HEARD MEANT` ends one correction, and `everywhere HEARD MEANT` has
//!   one of an ordinary word count wherever it is heard. `whole HEARD MEANT`
//!   is for a command that is misheard: it counts when it is all you say.
//! - `look PLACE` shows what is in a list from elsewhere, `import PLACE`
//!   takes it, and `forget LIST` lets it go. The place is a file or a web
//!   address. `--swap` takes its sides the other way round, and `--key` reads
//!   the key an address asks for from stdin, alone or as JSON with the header
//!   it goes in. `look --json` is for the window.
//! - `fetch [LIST]` looks at the addresses again, or at the one of that list.
//! - `try WORDS…` shows what becomes of a sentence, on a screen with nothing
//!   on it.
//!
//! Mike Settings ▸ Words goes through this too, with `json`, and with `set`
//! and `judge`, which read what the person filled in from stdin. A Mike that
//! runs goes by a change at once.

use std::{collections::BTreeMap, io::Read as _};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    corrections::{self, Book, List, Rule, Table, Web, When, Why},
    fetched::{self, Key},
    lists,
    screen::Context,
    settings::{Listen, Settings},
};

const USAGE: &str = "usage: mike words [add MEANT HEARD… | remove MEANT | off HEARD MEANT | everywhere HEARD MEANT | whole HEARD MEANT | look PLACE [--swap] [--key] | import PLACE [--swap] [--key] | fetch [LIST] | forget LIST | try WORDS…]";

/// A word as the window fills it in.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Filled {
    /// What it was before; none for a new one.
    was: Option<String>,
    meant: String,
    heard: Vec<String>,
    everywhere: bool,
}

/// What a word is corrected from, for the window.
#[derive(Debug, PartialEq, Serialize)]
struct Heard<'a> {
    heard: &'a str,
    when: &'a str,
}

/// A row of the window's list.
#[derive(Debug, Default, PartialEq, Serialize)]
struct Row<'a> {
    meant: &'a str,
    heard: Vec<Heard<'a>>,
    /// It is in the settings file, as a name to know.
    settings: bool,
}

pub fn command(words: &[&str], given: impl Fn() -> Result<String, String>) -> Result<String, String> {
    let folder = corrections::folder();
    let (mut book, problems) = Book::read(&folder);
    let listen = &crate::settings::get().listen;
    let looks = matches!(words, [] | ["list" | "json" | "judge" | "look" | "try", ..]);
    if let Some(p) = problems.first().filter(|_| !looks) {
        return Err(format!("{p}, so nothing is changed"));
    }
    problems.iter().for_each(|p| eprintln!("mike: {p}"));
    let table = |book: &Book| Table::new(book, &listen.vocabulary, &listen.name);
    let first = words.iter().position(|w| matches!(*w, "--swap" | "--key" | "--json")).filter(|_| matches!(words, ["look" | "import", ..])).unwrap_or(words.len());
    let (words, flags) = words.split_at(first);
    let place = |place: &str| Ok::<_, String>(Place { place: place.trim().to_owned(), swap: flags.contains(&"--swap"), key: if flags.contains(&"--key") { Key::read(&given()?)? } else { Key::default() } });
    match words {
        [] | ["list"] => {
            let table = table(&book);
            return Ok(match told(listen.vocabulary.iter().map(String::as_str).chain(table.names()), &table.rules.iter().collect::<Vec<_>>()) {
                none if none.is_empty() => "No words yet. Add a name that Mike gets wrong: mike words add Kowalska Kalska\n".into(),
                all => all,
            });
        }
        ["json"] => return Ok(all(&book, &table(&book), listen)),
        ["judge"] => return Ok(judged(&book, &read(&given()?)?, listen)),
        ["try", said @ ..] if !said.is_empty() => return Ok(table(&book).corrected(&said.join(" "), &Context::default(), true).0 + "\n"),
        ["look", at] => {
            let (id, seen) = place(at)?.look(&mut book, listen)?;
            return Ok(if flags.contains(&"--json") { seen.to_string() } else { shown(&book, &id, &seen, listen) });
        }
        ["import", at] => {
            let place = place(at)?;
            let (id, _) = place.look(&mut book, listen)?;
            if book.lists[&id].web.is_some() {
                fetched::keep_key(&id, &place.key.key)?;
            }
            return book.keep_list(&folder, &id).map(|()| String::new());
        }
        ["fetch", id @ ..] if id.len() < 2 => {
            if let [id] = id
                && book.lists.get(*id).is_none_or(|l| l.web.is_none())
            {
                return Err(format!("there is no list {id} with an address"));
            }
            let looked = fetched::refresh(&folder, |l, _| id.is_empty() || id == [l]);
            return Ok(looked.iter().map(|(from, how)| format!("{from}: {}\n", how.as_ref().err().map_or("up to date", |why| why))).collect());
        }
        ["forget", id] => {
            let gone = book.lists.remove(*id).ok_or_else(|| format!("there is no list {id}"))?;
            if gone.web.is_some() {
                fetched::keep_key(id, "")?;
            }
            return book.keep_list(&folder, id).map(|()| String::new());
        }
        ["set"] => {
            let f: Filled = read(&given()?)?;
            book.set(f.was.as_deref(), &f.meant, &f.heard, f.everywhere, listen)?;
            if let Some(was) = f.was.filter(|w| *w != f.meant) {
                unknown(&was, listen)?;
            }
        }
        ["add", meant, heard @ ..] => book.add(meant, &heard.iter().map(|h| (*h).to_owned()).collect::<Vec<_>>())?,
        ["remove", meant] => {
            let (here, there) = (book.remove(meant), unknown(meant, listen)?);
            if !here && !there {
                return Err(format!("there is no word {meant}"));
            }
        }
        ["off", heard, meant] => book.off(heard, meant),
        ["everywhere", heard, meant] => book.everywhere(heard, meant, true),
        ["whole", heard, meant] => book.whole(heard, meant, true)?,
        _ => return Err(USAGE.into()),
    }
    book.keep_own(&folder).map(|()| String::new())
}

fn read(given: &str) -> Result<Filled, String> {
    serde_json::from_str(given).map_err(|e| e.to_string())
}

/// Takes `meant` out of the names in the settings file. Whether it was there.
fn unknown(meant: &str, listen: &Listen) -> Result<bool, String> {
    let rest: Vec<&String> = listen.vocabulary.iter().filter(|v| *v != meant).collect();
    if rest.len() == listen.vocabulary.len() {
        return Ok(false);
    }
    Settings::set("listen.vocabulary", &json!(rest).to_string()).map(|()| true)
}

/// What is in the list `id`, for a person.
fn shown(book: &Book, id: &str, seen: &Value, listen: &Listen) -> String {
    let table = Table::new(book, &listen.vocabulary, &listen.name);
    let at = book.lists.keys().position(|k| k == id);
    let rules: Vec<_> = table.rules.iter().filter(|r| r.list == at).collect();
    let mut said = told(book.lists[id].words.iter().map(|w| w.meant.as_str()), &rules);
    if seen["sure"] == false {
        said += "The list doesn't say which word is the misheard one. If this is the wrong way round, add --swap.\n";
    }
    match book.lists[id].patterns {
        0 => {}
        1 => said += "1 pattern is left out.\n",
        n => said += &format!("{n} patterns are left out.\n"),
    }
    said
}

/// Each word with what is heard for it, for a person.
fn told<'a>(names: impl Iterator<Item = &'a str>, rules: &[&'a Rule]) -> String {
    let mut of: BTreeMap<&str, Vec<String>> = names.map(|n| (n, Vec::new())).collect();
    for r in rules {
        let when = match r.when {
            When::Always => "",
            When::AsName => " (as a name)",
            When::Whole => " (when it is all you say)",
            When::Never(Why::Steers) => " (never: it steers Mike)",
            When::Never(Why::Small) => " (never: nearly every sentence has it)",
            When::Never(Why::Disagrees) => " (not now: another one says otherwise)",
            When::Never(Why::Off) => " (off)",
            When::Never(Why::NoSpaces) => " (not in this script yet)",
            When::Never(Why::NoWord) => " (never: it is no word)",
        };
        of.entry(&r.meant).or_default().push(format!("{}{when}", r.heard));
    }
    of.iter().map(|(meant, heard)| format!("{meant}{}{}\n", if heard.is_empty() { "" } else { ": " }, heard.join(", "))).collect()
}

/// Everything, for the window: the words by their letters, without what is
/// turned off, and the lists.
fn all(book: &Book, table: &Table, listen: &Listen) -> String {
    let mut of: BTreeMap<(String, &str), Row> = BTreeMap::new();
    let at = |meant: &str| meant.to_lowercase();
    for n in listen.vocabulary.iter().map(String::as_str) {
        of.insert((at(n), n), Row { meant: n, settings: true, ..Row::default() });
    }
    for n in table.names() {
        of.entry((at(n), n)).or_insert(Row { meant: n, ..Row::default() });
    }
    for r in table.rules.iter().filter(|r| r.when != When::Never(Why::Off)) {
        let known = (at(&r.meant), r.meant.as_str());
        // (A whole command is no name, and has a row all the same.)
        if r.when == When::Whole {
            of.entry(known.clone()).or_insert(Row { meant: &r.meant, ..Row::default() });
        }
        let Some(row) = of.get_mut(&known) else { continue };
        if !row.heard.iter().any(|h| h.heard == r.heard) {
            row.heard.push(Heard { heard: &r.heard, when: r.when.name() });
        }
    }
    let list = |(i, (id, l)): (usize, (&String, &List))| {
        let mut said = json!({"id": id, "from": l.from, "at": l.at, "words": l.words.len(), "patterns": l.patterns, "web": l.web.is_some(), "failed": l.web.as_ref().and_then(|w| w.failed.as_ref())});
        said.as_object_mut().expect("an object").extend(counted(table, i));
        said
    };
    let lists: Vec<_> = book.lists.iter().enumerate().map(list).collect();
    json!({"words": of.values().collect::<Vec<_>>(), "lists": lists}).to_string()
}

/// How each of the misheard words the person is filling in would count, and
/// whether ordinary ones among them are corrected everywhere.
fn judged(book: &Book, f: &Filled, listen: &Listen) -> String {
    // (What others say of it counts, but not what it says itself now.)
    let everywhere = f.was.as_deref().is_some_and(|w| book.own.everywhere.iter().any(|(_, m)| m == w));
    let others = Table::new(book, &listen.vocabulary, &listen.name);
    let mut alone = Book::default();
    let heard: Vec<String> = f.heard.iter().filter(|h| !h.trim().is_empty()).cloned().collect();
    alone.lists.insert("new".into(), List { words: heard.iter().map(|h| corrections::Word { meant: f.meant.clone(), heard: vec![h.clone()] }).collect(), ..List::default() });
    let table = Table::new(&alone, &[], &listen.name);
    let all: Vec<_> = table
        .rules
        .iter()
        .map(|r| {
            let other = others.meant(&r.heard).into_iter().find(|m| *m != f.meant && Some(*m) != f.was.as_deref());
            let whole = f.was.as_deref().is_some_and(|w| others.rules.iter().any(|o| o.when == When::Whole && o.meant == w && o.heard.eq_ignore_ascii_case(&r.heard)));
            json!({"heard": r.heard, "when": if whole { When::Whole } else { r.when }.name(), "other": other})
        })
        .collect();
    json!({"heard": all, "everywhere": everywhere}).to_string()
}

/// How many corrections the list at `at` has, and how they count.
fn counted(table: &Table, at: usize) -> serde_json::Map<String, Value> {
    let rules = || table.rules.iter().filter(|r| r.list == Some(at));
    let count = |is: fn(When) -> bool| json!(rules().filter(|r| is(r.when)).count());
    [("corrections", count(|_| true)), ("always", count(|w| w == When::Always)), ("as_name", count(|w| w == When::AsName)), ("held", count(|w| matches!(w, When::Never(_))))].map(|(k, n)| (k.to_owned(), n)).into_iter().collect()
}

/// Where a list is, and how the person wants it read.
struct Place {
    place: String,
    swap: bool,
    key: Key,
}

impl Place {
    /// What is there, now in `book` too: its name in it, and what the window
    /// shows of it.
    fn look(&self, book: &mut Book, listen: &Listen) -> Result<(String, Value), String> {
        if fetched::is_address(&self.place) {
            let found = lists::read(&fetched::fetch(&self.place, &self.key)?, self.swap, None)?;
            let web = Web { url: self.place.clone(), header: self.key.header.trim().to_owned(), swap: self.swap, first: Some(found.first), failed: None };
            return Ok(taken(book, fetched::called(&self.place), Some(web), found, listen));
        }
        let file = &crate::settings::path(&self.place).ok_or("no file is named")?;
        let told = |e: std::io::Error| format!("{}: {e}", file.display());
        let mut bytes = Vec::new();
        // (No more than is needed to say that it is too much.)
        std::fs::File::open(file).and_then(|f| f.take(lists::LARGEST as u64 + 1).read_to_end(&mut bytes)).map_err(told)?;
        let found = lists::read(&bytes, self.swap, None)?;
        Ok(taken(book, file.file_name().unwrap_or_default().to_string_lossy().into_owned(), None, found, listen))
    }
}

fn taken(book: &mut Book, from: String, web: Option<Web>, found: lists::Found, listen: &Listen) -> (String, Value) {
    let id = book.take(List { from, at: crate::journal::now(), patterns: found.patterns, words: found.words, web });
    let table = Table::new(book, &listen.vocabulary, &listen.name);
    let at = book.lists.keys().position(|k| *k == id).expect("it was taken");
    let names: Vec<&str> = book.lists[&id].words.iter().filter(|w| w.heard.is_empty()).map(|w| w.meant.as_str()).collect();
    let rows = table.rules.iter().filter(|r| r.list == Some(at)).map(|r| json!([r.heard, r.meant, r.when.name()])).chain(names.iter().map(|n| json!(["", n, "known"])));
    let mut seen = json!({"kind": found.kind, "sure": found.sure, "patterns": found.patterns, "names": names.len(), "rows": rows.collect::<Vec<_>>()});
    seen.as_object_mut().expect("an object").extend(counted(&table, at));
    (id, seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap()
    }

    /// What the window's list shows: a row for each word that is meant, by
    /// its letters, and nothing that is turned off.
    #[test]
    fn the_window_gets_each_word_once() {
        let mut listen = Settings::default().listen;
        listen.vocabulary = vec!["Lisbon".into()];
        let mut book = Book::default();
        book.add("Shaw", &["Show".into()]).unwrap();
        let found = lists::read(b"Kalska,Kowalska\nKovalska,Kowalska\nshow,Shaw\nLegin,Le Guin\nyes,Jess\n", false, None).unwrap();
        let (id, seen) = taken(&mut book, "names.csv".into(), None, found, &listen);
        let lines = ["Jess: yes (never: it steers Mike)", "Kowalska: Kalska, Kovalska", "Le Guin: Legin", "Shaw: show (as a name)", ""];
        assert_eq!(shown(&book, &id, &json!({"sure": true}), &listen).split('\n').collect::<Vec<_>>(), lines);
        assert_eq!((&seen["corrections"], &seen["always"], &seen["as_name"], &seen["held"]), (&json!(5), &json!(3), &json!(1), &json!(1)));
        assert_eq!(seen["rows"][2], json!(["show", "Shaw", "as_name"]));
        book.off("Legin", "Le Guin");
        let all = value(&all(&book, &Table::new(&book, &listen.vocabulary, "Mike"), &listen));
        let rows: Vec<String> = all["words"].as_array().unwrap().iter().map(|r| format!("{}: {}", r["meant"].as_str().unwrap(), r["heard"].as_array().unwrap().iter().map(|h| format!("{} {}", h["heard"].as_str().unwrap(), h["when"].as_str().unwrap())).collect::<Vec<_>>().join(", "))).collect();
        assert_eq!(rows, ["Jess: yes steers", "Kowalska: Kalska always, Kovalska always", "Le Guin: ", "Lisbon: ", "Shaw: Show as_name, show as_name"]);
        assert_eq!((&all["lists"][0]["id"], &all["lists"][0]["corrections"]), (&json!(id), &json!(5)));
    }

    /// What is told while a word is being filled in.
    #[test]
    fn a_word_is_judged_while_it_is_typed() {
        let listen = Settings::default().listen;
        let mut book = Book::default();
        book.add("Shaw", &["Show".into()]).unwrap();
        book.everywhere("Show", "Shaw", true);
        let f = Filled { meant: "Kowalska".into(), heard: ["Kalska", "Show", "", "stop"].map(str::to_owned).into(), ..Filled::default() };
        assert_eq!(value(&judged(&book, &f, &listen)), json!({"everywhere": false, "heard": [{"heard": "Kalska", "when": "always", "other": null}, {"heard": "Show", "when": "as_name", "other": "Shaw"}, {"heard": "stop", "when": "steers", "other": null}]}));
        let f = Filled { was: Some("Shaw".into()), meant: "Shore".into(), heard: vec!["Show".into()], ..Filled::default() };
        assert_eq!(value(&judged(&book, &f, &listen)), json!({"everywhere": true, "heard": [{"heard": "Show", "when": "as_name", "other": null}]}));
    }
}
