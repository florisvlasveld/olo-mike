//! Lists of corrections from elsewhere, whatever they look like
//! (docs/CORRECTIONS.md, "Files"): lines with an arrow, tables, and JSON. By
//! what is in a file and not by its name, and with no model asked: nobody
//! would expect their names to go to one.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::corrections::{MOST, Word};

/// The most a list may take, in bytes.
pub const LARGEST: usize = 1 << 20;

/// What something is called that holds what is heard, and what is meant:
/// titles of columns and keys in JSON, in small letters with nothing else.
const HEARD: &[&str] = &[
    "heard", "mishearing", "mishearings", "misheard", "misheardas", "pattern", "patterns", "original", "originals", "from", "find", "search", "searchfor", "wrong", "incorrect", "mistake", "mistakes", "misspelling",
    "misspellings", "misspelled", "error", "before", "old", "match", "spoken", "said", "input", "source", "soundslike", "alias", "aliases", "variant", "variants", "alternatives", "trigger", "key", "gehoord", "fout", "van", "zoek",
];
const MEANT: &[&str] = &[
    "meant", "youmean", "replacement", "replacewith", "replace", "with", "to", "correct", "corrected", "correction", "right", "after", "new", "written", "output", "target", "canonical", "displayas", "display", "spelling", "value", "word", "term",
    "phrase", "name", "text", "content", "bedoeld", "goed", "naar", "vervanging", "vervangdoor", "woord", "naam",
];
/// Lists of right spellings alone.
const NAMES: &[&str] = &["vocabulary", "customvocabulary", "words", "terms", "names", "phrases", "keyterms", "keywords", "dictionary", "wordboost"];

/// How a list is written.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Json,
    /// A table, with commas, semicolons or tabs between its columns.
    Commas,
    Semicolons,
    Tabs,
    /// One on each line, with an arrow or an = between.
    Lines,
    /// Right spellings alone.
    Names,
}

/// What was found in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub kind: Kind,
    /// Whether it says which side is the misheard one, or its words tell.
    /// Else the first is taken for it, and the person is asked.
    pub sure: bool,
    /// Whether the first is the misheard one, before they are swapped.
    pub first: bool,
    /// Patterns, which Mike doesn't take.
    pub patterns: usize,
    pub words: Vec<Word>,
}

/// Two columns whose sides aren't told apart yet, or are.
struct Pairs {
    /// (first, second), as they stand.
    all: Vec<(String, String)>,
    /// Whether the first is the misheard one, where that is said.
    first_heard: Option<bool>,
}

/// What `bytes` holds. `swap`: the sides are the other way round than Mike
/// takes them by itself. `settled`: which one Mike took for the misheard one
/// ([`Found::first`]) when the person looked at it, for a list that doesn't
/// say; its next words could tell otherwise.
pub fn read(bytes: &[u8], swap: bool, settled: Option<bool>) -> Result<Found, String> {
    if bytes.len() > LARGEST {
        return Err("It is larger than 1 MB, and no list of corrections.".into());
    }
    let text = decoded(bytes)?;
    let text = text.trim();
    if text.is_empty() {
        return Err("There is nothing in it.".into());
    }
    // (What an address often gives to who isn't signed in.)
    if text.starts_with('<') {
        return Err("This is a web page, and no list of corrections.".into());
    }
    let mut patterns = 0;
    let (kind, pairs, names) = if text.starts_with(['{', '[']) { json(text, &mut patterns)? } else { lines(text, &mut patterns) };
    let (heard_first, sure) = match pairs.first_heard.or(settled) {
        Some(first) => (first, true),
        None => guess(&pairs.all),
    };
    let mut words: Vec<Word> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut count = 0;
    let sides = pairs.all.into_iter().map(|(a, b)| if heard_first != swap { (Some(a), b) } else { (Some(b), a) });
    for (heard, meant) in sides.chain(names.into_iter().map(|n| (None, n))) {
        let (heard, meant) = (heard.map(|h| tidy(&h)).filter(|h| !h.is_empty()), tidy(&meant));
        if meant.is_empty() {
            continue;
        }
        if heard.as_deref().is_some_and(is_pattern) {
            patterns += 1;
            continue;
        }
        let i = *at.entry(meant.clone()).or_insert_with(|| {
            words.push(Word { meant: meant.clone(), heard: Vec::new() });
            words.len() - 1
        });
        if let Some(h) = heard.filter(|h| *h != meant && !words[i].heard.contains(h)) {
            words[i].heard.push(h);
            count += 1;
        }
    }
    if count.max(words.len()) > MOST {
        return Err("It has more than 5,000 words, too many for a list of names.".into());
    }
    if words.is_empty() {
        return Err(if patterns > 0 { "It only has patterns, and Mike doesn’t take those.".into() } else { "Mike finds no words in it.".into() });
    }
    Ok(Found { kind, sure: sure || count == 0, first: heard_first, patterns, words })
}

/// Text as the programs that write lists write it: UTF-8, UTF-16 with its
/// mark (Excel), or the older Western one.
fn decoded(bytes: &[u8]) -> Result<String, String> {
    let wide = |rest: &[u8], of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&rest.as_chunks().0.iter().map(|c| of(*c)).collect::<Vec<_>>());
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            // (Windows-1252, of which the few signs at 0x80 to 0x9f don't
            // stand in names but for these.)
            Err(_) => bytes
                .iter()
                .map(|b| match b {
                    0x8a => 'Š',
                    0x8c => 'Œ',
                    0x8e => 'Ž',
                    0x91 | 0x92 => '’',
                    0x93 | 0x94 => '"',
                    0x9a => 'š',
                    0x9c => 'œ',
                    0x9e => 'ž',
                    0x9f => 'Ÿ',
                    b => char::from(*b),
                })
                .collect(),
        },
    };
    if text.contains('\0') { Err("It is no text.".into()) } else { Ok(text) }
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title or a key, to be looked up in [`HEARD`] and [`MEANT`].
fn title(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Whether `heard` is a pattern (a regular expression) and no word.
fn is_pattern(heard: &str) -> bool {
    // (/colou?r/, and a ? * or + between letters: “C++” is a word.)
    let letters: Vec<char> = heard.chars().collect();
    let amid = letters.windows(3).any(|w| matches!(w[1], '?' | '*' | '+') && w[0].is_alphanumeric() && w[2].is_alphanumeric());
    let slashes = heard.len() > 2 && heard.starts_with('/') && heard[1..].contains('/');
    amid || slashes || heard.contains('\\') || ["(?", ".*", ".+", "[^", ")?", "|"].iter().any(|p| heard.contains(p)) || heard.contains('[') && heard.contains(']') || heard.starts_with('^') || heard.ends_with('$')
}

/// Which side is the misheard one when nothing says so, and whether that is
/// sure: several misheard words share one right spelling, and hardly ever
/// the other way round.
fn guess(pairs: &[(String, String)]) -> (bool, bool) {
    let distinct = |of: fn(&(String, String)) -> &String| pairs.iter().map(|p| of(p).to_lowercase()).collect::<HashSet<_>>().len();
    let (first, second) = (distinct(|p| &p.0), distinct(|p| &p.1));
    // (One pair of twins may be a mistake in the list.)
    let clear = first.abs_diff(second) > 1 || first.abs_diff(second) == 1 && pairs.len() < 20;
    (first >= second, clear)
}

/// Lines and tables.
fn lines(text: &str, patterns: &mut usize) -> (Kind, Pairs, Vec<String>) {
    const ARROWS: [&str; 5] = ["->", "=>", "→", "⇒", "➜"];
    let all: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("//")).collect();
    let most = |n: usize| n * 10 >= all.len() * 8;
    let none = || Pairs { all: Vec::new(), first_heard: None };
    let split = |by: &[&str]| all.iter().filter_map(|l| by.iter().find_map(|a| l.split_once(a))).map(|(a, b)| (unquoted(a), unquoted(b))).collect::<Vec<_>>();
    let arrows = split(&ARROWS);
    if !arrows.is_empty() && most(arrows.len()) {
        return (Kind::Lines, Pairs { all: arrows, first_heard: Some(true) }, Vec::new());
    }
    for (sign, kind) in [('\t', Kind::Tabs), (';', Kind::Semicolons), (',', Kind::Commas)] {
        let rows: Vec<Vec<String>> = table(text, sign).into_iter().filter(|r| r.iter().any(|c| !c.is_empty()) && !r[0].starts_with('#')).collect();
        // (“Kowalska, Le Guin, Lisbon” are names.)
        if let [only] = &rows[..]
            && only.len() > 2
        {
            return (Kind::Names, none(), only.clone());
        }
        let wide = rows.iter().filter(|r| r.len() > 1).count();
        if wide > 0 && wide * 10 >= rows.len() * 8 {
            return (kind, columns(rows, patterns), Vec::new());
        }
    }
    let equals = split(&["="]);
    if !equals.is_empty() && most(equals.len()) {
        return (Kind::Lines, Pairs { all: equals, first_heard: None }, Vec::new());
    }
    (Kind::Names, none(), all.into_iter().map(unquoted).collect())
}

fn unquoted(text: &str) -> String {
    text.trim().trim_matches(['"', '“', '”']).to_owned()
}

/// A table's rows, with `sign` between its cells. Cells with quotes round
/// them may have the sign, a line's end and doubled quotes in them.
fn table(text: &str, sign: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => cell.extend(chars.next()),
            '"' if quoted => quoted = false,
            '"' if cell.trim().is_empty() => (cell, quoted) = (String::new(), true),
            c if quoted => cell.push(c),
            c if c == sign => row.push(tidy(&std::mem::take(&mut cell))),
            '\n' => {
                row.push(tidy(&std::mem::take(&mut cell)));
                rows.push(std::mem::take(&mut row));
            }
            c => cell.push(c),
        }
    }
    row.push(tidy(&cell));
    rows.push(row);
    rows
}

/// The two columns that count, by their titles, or the first two. Without
/// titles and with rows of different lengths, each begins with what is meant.
fn columns(mut rows: Vec<Vec<String>>, patterns: &mut usize) -> Pairs {
    let titles: Vec<String> = rows[0].iter().map(|c| title(c)).collect();
    let find = |of: &[&str]| of.iter().find_map(|t| titles.iter().position(|c| c == t));
    let regex = titles.iter().position(|t| matches!(t.as_str(), "kind" | "type" | "regex" | "isregex"));
    let named = match (find(HEARD), find(MEANT)) {
        (Some(h), Some(m)) if h != m => Some((h, m)),
        _ => None,
    };
    if let Some((heard, meant)) = named {
        rows.remove(0);
        let several = titles[heard].ends_with('s') && titles[heard] != "previous";
        let mut all = Vec::new();
        for r in rows {
            if regex.and_then(|i| r.get(i)).is_some_and(|k| matches!(title(k).as_str(), "regex" | "regexp" | "pattern" | "true" | "yes" | "1")) {
                *patterns += 1;
                continue;
            }
            let (Some(h), Some(m)) = (r.get(heard), r.get(meant)) else { continue };
            let parts: Vec<&str> = if several { h.split([',', ';', '|']).collect() } else { vec![h] };
            all.extend(parts.into_iter().map(|h| (h.trim().to_owned(), m.clone())));
        }
        return Pairs { all, first_heard: Some(true) };
    }
    let longest = rows.iter().map(Vec::len).max().unwrap_or(0);
    let filled = |r: &Vec<String>| r.iter().filter(|c| !c.is_empty()).count();
    if longest > 2 && rows.iter().any(|r| filled(r) != filled(&rows[0])) {
        let all = rows.into_iter().flat_map(|r| {
            let meant = r[0].clone();
            r.into_iter().skip(1).filter(|h| !h.is_empty()).map(move |h| (h, meant.clone())).collect::<Vec<_>>()
        });
        return Pairs { all: all.collect(), first_heard: Some(true) };
    }
    Pairs { all: rows.into_iter().filter(|r| r.len() > 1).map(|mut r| (std::mem::take(&mut r[0]), std::mem::take(&mut r[1]))).collect(), first_heard: None }
}

/// JSON: a list of objects with two texts in them, at whatever depth, or one
/// object with a text or a list of them for each word.
fn json(text: &str, patterns: &mut usize) -> Result<(Kind, Pairs, Vec<String>), String> {
    let whole = match serde_json::from_str::<Value>(text) {
        Ok(v) => v,
        // One object on each line.
        Err(_) => Value::Array(text.lines().filter(|l| !l.trim().is_empty()).map(serde_json::from_str).collect::<Result<_, _>>().map_err(|_| "It looks like JSON, but it isn’t whole.")?),
    };
    let mut in_it = InIt::default();
    in_it.look(&whole, "", 0);
    *patterns += in_it.patterns;
    if !in_it.told.is_empty() {
        return Ok((Kind::Json, Pairs { all: in_it.told, first_heard: Some(true) }, in_it.names));
    }
    if !in_it.pairs.is_empty() {
        return Ok((Kind::Json, Pairs { all: in_it.pairs, first_heard: None }, in_it.names));
    }
    if in_it.names.is_empty() {
        in_it.names = in_it.texts;
    }
    Ok((Kind::Json, Pairs { all: Vec::new(), first_heard: None }, in_it.names))
}

/// What a walk through JSON finds.
#[derive(Default)]
struct InIt {
    /// (heard, meant), from objects that say which is which.
    told: Vec<(String, String)>,
    /// Pairs that don't.
    pairs: Vec<(String, String)>,
    /// Right spellings, in lists with a name for that.
    names: Vec<String>,
    /// Texts in any other list.
    texts: Vec<String>,
    patterns: usize,
}

fn texts(v: &Value) -> Vec<&str> {
    match v {
        Value::String(s) => vec![s],
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

impl InIt {
    fn look(&mut self, v: &Value, under: &str, deep: usize) {
        if deep > 16 {
            return;
        }
        match v {
            Value::Array(all) => {
                for one in all {
                    match one {
                        Value::String(s) if NAMES.contains(&under) => self.names.push(s.clone()),
                        Value::String(s) => self.texts.push(s.clone()),
                        Value::Array(two) if matches!(&two[..], [Value::String(_), Value::String(_)]) => {
                            let two = texts(one);
                            self.pairs.push((two[0].to_owned(), two[1].to_owned()));
                        }
                        other => self.look(other, under, deep + 1),
                    }
                }
            }
            Value::Object(o) => {
                let keys: Vec<(String, &Value)> = o.iter().map(|(k, v)| (title(k), v)).collect();
                let find = |of: &[&str]| of.iter().find_map(|t| keys.iter().find(|(k, v)| k == t && !texts(v).is_empty()));
                let is = |names: &[&str], yes: bool| keys.iter().any(|(k, v)| names.contains(&k.as_str()) && v.as_bool() == Some(yes));
                let heard = find(HEARD);
                let meant = find(MEANT).filter(|(_, v)| v.is_string());
                if let (Some((h, heard)), Some((m, meant))) = (heard, meant)
                    && h != m
                {
                    if is(&["enabled", "active"], false) || is(&["disabled"], true) {
                        return;
                    }
                    let kind = keys.iter().find(|(k, _)| k == "kind" || k == "type").and_then(|(_, v)| v.as_str()).map(title);
                    if is(&["regex", "isregex", "useregex", "regexp"], true) || kind.is_some_and(|k| k.starts_with("reg")) {
                        self.patterns += 1;
                        return;
                    }
                    let meant = meant.as_str().unwrap_or_default();
                    self.told.extend(texts(heard).into_iter().map(|h| (h.to_owned(), meant.to_owned())));
                    return;
                }
                // A right spelling with nothing heard: {"content": "Kowalska"}.
                if let (None, Some((_, meant)), true) = (heard, meant, NAMES.contains(&under)) {
                    self.names.extend(meant.as_str().map(str::to_owned));
                    return;
                }
                let plain = o.values().filter(|v| v.is_string()).count();
                let several = o.values().filter(|v| v.as_array().is_some_and(|a| !a.is_empty() && a.iter().all(Value::is_string))).count();
                let names = keys.iter().any(|(k, _)| NAMES.contains(&k.as_str()));
                if several == o.len() && several > 0 && !names {
                    // {"Kowalska": ["Kalska", "Kovalska"]}
                    for (meant, heard) in o {
                        self.told.extend(texts(heard).into_iter().map(|h| (h.to_owned(), meant.clone())));
                    }
                } else if plain == o.len() && plain > 0 {
                    // {"Kalska": "Kowalska"}
                    self.pairs.extend(o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))));
                } else {
                    for (k, v) in o {
                        self.look(v, &title(k), deep + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Found {
        read(text.as_bytes(), false, None).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    /// Each word with what is heard for it, in one line.
    fn told(f: &Found) -> String {
        f.words.iter().map(|w| format!("{}: {}", w.meant, w.heard.join(", "))).collect::<Vec<_>>().join("; ")
    }

    const THREE: &str = "Kowalska: Kalska, Kovalska; Le Guin: Legin";

    /// The same three corrections, as other programs write them.
    #[test]
    fn a_list_is_read_however_it_is_written() {
        for (kind, sure, text) in [
            (Kind::Lines, true, "# mine\nKalska -> Kowalska\nKovalska → Kowalska\n\nLegin => Le Guin\n"),
            (Kind::Lines, true, "Kalska = Kowalska\nKovalska=Kowalska\nLegin = Le Guin"),
            // Wispr Flow: no titles, the misheard word first.
            (Kind::Commas, true, "Kalska,Kowalska\r\nKovalska,Kowalska\r\n\"Legin\",\"Le Guin\"\r\n"),
            // Talon: the right one first.
            (Kind::Commas, true, "Replacement,Original\nKowalska,Kalska\nKowalska,Kovalska\nLe Guin,Legin\n"),
            (Kind::Semicolons, true, "Nr;Gehoord;Bedoeld;Notitie\n1;Kalska;Kowalska;\"van; het werk\"\n2;Kovalska;Kowalska;\n3;Legin;Le Guin;\n"),
            (Kind::Tabs, true, "\u{feff}wrong\tright\nKalska\tKowalska\nKovalska\tKowalska\nLegin\tLe Guin"),
            (Kind::Commas, true, "word,aliases\nKowalska,\"Kalska, Kovalska\"\nLe Guin,Legin\n"),
            (Kind::Commas, true, "Kowalska,Kalska,Kovalska\nLe Guin,Legin\n"),
            (Kind::Json, true, r#"[{"from":"Kalska","to":"Kowalska"},{"from":"Kovalska","to":"Kowalska"},{"from":"Legin","to":"Le Guin"}]"#),
            // AssemblyAI.
            (Kind::Json, true, r#"{"custom_spelling":[{"from":["Kalska","Kovalska"],"to":"Kowalska"},{"from":["Legin"],"to":"Le Guin"}]}"#),
            (Kind::Json, true, r#"{"version":"1","data":{"corrections":[{"id":1,"pattern":"Kalska","replacement":"Kowalska","kind":"word","case_sensitive":false},{"id":2,"pattern":"Kovalska","replacement":"Kowalska","kind":"word"},{"id":3,"pattern":"Legin","replacement":"Le Guin","kind":"word"}]}}"#),
            (Kind::Json, true, r#"{"replacements":[{"original":"Kalska","with":"Kowalska"},{"original":"Kovalska","with":"Kowalska"},{"original":"Legin","with":"Le Guin"}]}"#),
            (Kind::Json, true, r#"{"Kalska":"Kowalska","Kovalska":"Kowalska","Legin":"Le Guin"}"#),
            (Kind::Json, true, r#"{"Kowalska":["Kalska","Kovalska"],"Le Guin":["Legin"]}"#),
            (Kind::Json, true, r#"[["Kalska","Kowalska"],["Kovalska","Kowalska"],["Legin","Le Guin"]]"#),
            (Kind::Json, true, "{\"find\":\"Kalska\",\"replace\":\"Kowalska\"}\n{\"find\":\"Kovalska\",\"replace\":\"Kowalska\"}\n{\"find\":\"Legin\",\"replace\":\"Le Guin\"}\n"),
        ] {
            let f = found(text);
            assert_eq!((f.kind, f.sure, told(&f).as_str(), f.patterns), (kind, sure, THREE, 0), "{text}");
        }
    }

    /// Without titles the right spellings tell, as several misheard words
    /// share one; else the misheard one is taken to come first, and the
    /// person can swap them.
    #[test]
    fn which_side_is_which() {
        assert_eq!(told(&found("Kowalska;Kalska\nKowalska;Kovalska\nLe Guin;Legin\n")), THREE);
        let text = "Kalska,Kowalska\nLegin,Le Guin\n";
        let f = found(text);
        assert_eq!((told(&f).as_str(), f.sure), ("Kowalska: Kalska; Le Guin: Legin", false));
        let f = read(text.as_bytes(), true, None).unwrap();
        assert_eq!(told(&f), "Kalska: Kowalska; Legin: Le Guin");
        // Swapped where it was sure, too.
        assert_eq!(told(&read(b"Kalska -> Kowalska", true, None).unwrap()), "Kalska: Kowalska");
    }

    #[test]
    fn right_spellings_alone_are_names() {
        for (kind, text) in [
            (Kind::Names, "Kowalska\nLe Guin\n"),
            (Kind::Names, "Kowalska, Le Guin,"),
            (Kind::Json, r#"["Kowalska","Le Guin"]"#),
            (Kind::Json, r#"{"language":"en","vocabulary":["Kowalska","Le Guin"]}"#),
            (Kind::Json, r#"{"vocabulary":[{"content":"Kowalska"},{"content":"Le Guin"}]}"#),
        ] {
            let f = found(text);
            assert_eq!((f.kind, told(&f).as_str(), f.sure), (kind, "Kowalska: ; Le Guin: ", true), "{text}");
        }
        // Beside corrections as well.
        assert_eq!(told(&found(r#"{"vocabulary":["Lisbon"],"replacements":[{"from":"Kalska","to":"Kowalska"}]}"#)), "Kowalska: Kalska; Lisbon: ");
    }

    /// Patterns are counted and left out, and so is what is turned off.
    #[test]
    fn patterns_are_left_out() {
        let f = found(r#"[{"pattern":"Kalska","replacement":"Kowalska"},{"pattern":"(?i)kal+ska","replacement":"Kowalska"},{"pattern":"Kovalska","replacement":"Kowalska","kind":"regex"},{"pattern":"Legin","replacement":"Le Guin","enabled":false}]"#);
        assert_eq!((told(&f).as_str(), f.patterns), ("Kowalska: Kalska", 2));
        let f = found("heard,meant,type\nKalska,Kowalska,word\nkal.ska,Kowalska,regex\n\\bLegin\\b,Le Guin,word\n");
        assert_eq!((told(&f).as_str(), f.patterns), ("Kowalska: Kalska", 2));
        assert!(read(br"\bKalska\b -> Kowalska", false, None).unwrap_err().contains("patterns"));
        let f = found("heard,correct\n/kal ska/i,Kowalska\ncolou?r,colour\nsee plus plus,C++\nC+,C++\nwhat's up?,WhatsApp\n");
        assert_eq!((told(&f).as_str(), f.patterns), ("C++: see plus plus, C+; WhatsApp: what's up?", 2));
    }

    /// Programs on other systems write other letters.
    #[test]
    fn other_encodings() {
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("Kalska\tKowałska\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(told(&read(&wide, false, None).unwrap()), "Kowałska: Kalska");
        assert_eq!(told(&read(b"Zoe,Zo\xeb\n", false, None).unwrap()), "Zoë: Zoe");
    }

    /// What is no list is told of, and nothing is taken from it.
    #[test]
    fn what_is_no_list() {
        for (bytes, why) in [
            (&b""[..], "nothing in it"),
            (b"  \n\n", "nothing in it"),
            (b"{\"a\": ", "isn’t whole"),
            (b"{\"a\": 1}", "no words"),
            (b"PK\x03\x04\x00\x00", "no text"),
            (b"# only a remark", "no words"),
            (b"<!DOCTYPE html>\n<html lang=\"en\"><title>Sign In</title>", "web page"),
        ] {
            let e = read(bytes, false, None).unwrap_err();
            assert!(e.contains(why), "{e}");
            // (The window says it in the person's language.)
            assert!(include_str!("../overlay/src/words.txt").contains(&format!("\n{e}\nnl: ")), "no translation: {e}");
        }
        assert!(read(&vec![b'a'; LARGEST + 1], false, None).unwrap_err().contains("1 MB"));
        let many: String = (0..=MOST).map(|i| format!("a{i} -> b{i}\n")).collect();
        assert!(read(many.as_bytes(), false, None).unwrap_err().contains("more than 5,000"));
        // Never ends.
        let deep = "[".repeat(200) + &"]".repeat(200);
        assert!(read(deep.as_bytes(), false, None).is_err());
    }
}
