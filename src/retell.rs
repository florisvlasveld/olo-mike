//! What Mike says of its own accord, in the language the person speaks. The
//! sentences are made in the code in English, which the journal and the
//! models read too; where one is shown or said, it is looked up here and told
//! again (`data/replies.txt`), as Olo's kit does with its own
//! (`olo_kit::words::of_said`). What a model wrote is in the person's
//! language already and fits none of the sentences: it is left as it is.

use std::sync::OnceLock;

use crate::tongue;

/// The languages there are sentences in, by Olo's codes.
pub const LANGUAGES: [&str; 10] = ["nl", "de", "fr", "es", "it", "pt-BR", "zh-Hans", "zh-Hant", "ja", "ko"];

/// The language [`tongue`] calls `code`, as it is named here; Chinese in the
/// characters `said` has.
pub fn code(code: &'static str, said: &str) -> &'static str {
    match code {
        "pt" => "pt-BR",
        "zh" if said.chars().any(|c| tongue::simplified(c) != c) || tongue::olos() == "zh-Hant" => "zh-Hant",
        "zh" => "zh-Hans",
        other => other,
    }
}

/// Olo's own language, as [`tongue`] names it and as it is named here;
/// English where there are no sentences in it.
pub fn olos() -> (&'static str, &'static str) {
    let olos = tongue::olos();
    let here = LANGUAGES.iter().find(|c| **c == olos).copied().unwrap_or("en");
    (here.split('-').next().unwrap_or(here), here)
}

#[derive(Debug, PartialEq)]
enum Piece {
    Text(&'static str),
    /// A part, and how it is told again.
    Part(Part),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    /// Not at all.
    Kept,
    /// It must be a phrase of the file.
    Phrase,
    /// It may be one.
    Perhaps,
}

struct Entry {
    english: Vec<Piece>,
    /// How much of it is fixed: more goes first.
    fixed: usize,
    said: [&'static str; LANGUAGES.len()],
}

struct Replies {
    sentences: Vec<Entry>,
    phrases: Vec<Entry>,
    /// What stands between two phrases (“, then ”).
    between: Vec<Entry>,
}

fn pieces(english: &'static str) -> Vec<Piece> {
    let (mut found, mut rest) = (Vec::new(), english);
    while let Some((before, part, after)) = rest.find('{').and_then(|open| {
        let close = open + rest[open..].find('}')?;
        let part = match &rest[open + 1..close] {
            "+" => Part::Phrase,
            "?" => Part::Perhaps,
            _ => Part::Kept,
        };
        Some((&rest[..open], part, &rest[close + 1..]))
    }) {
        if !before.is_empty() {
            found.push(Piece::Text(before));
        }
        found.push(Piece::Part(part));
        rest = after;
    }
    if !rest.is_empty() {
        found.push(Piece::Text(rest));
    }
    found
}

fn replies() -> &'static Replies {
    static READ: OnceLock<Replies> = OnceLock::new();
    READ.get_or_init(|| {
        let mut all = Replies { sentences: Vec::new(), phrases: Vec::new(), between: Vec::new() };
        for block in include_str!("../data/replies.txt").split("\n\n") {
            let mut lines = block.lines().filter(|l| !l.starts_with('#'));
            let Some((kind, english)) = lines.next().and_then(|l| l.split_at_checked(2)) else { continue };
            let mut said = [""; LANGUAGES.len()];
            for (code, text) in lines.filter_map(|l| l.split_once(':')) {
                if let Some(i) = LANGUAGES.iter().position(|c| *c == code) {
                    // (In quotes: its spaces are its own.)
                    said[i] = text.strip_prefix('“').and_then(|t| t.strip_suffix('”')).unwrap_or_else(|| text.trim());
                }
            }
            let english_pieces = pieces(english);
            let fixed = english_pieces.iter().map(|p| if let Piece::Text(t) = p { t.len() } else { 0 }).sum();
            let list = match kind {
                "> " => &mut all.sentences,
                _ if english.starts_with([' ', ',']) => &mut all.between,
                _ => &mut all.phrases,
            };
            list.push(Entry { english: english_pieces, fixed, said });
        }
        for list in [&mut all.sentences, &mut all.phrases, &mut all.between] {
            // One whose parts must be phrases fits little by mistake.
            list.sort_by_key(|e| (!e.english.contains(&Piece::Part(Part::Phrase)), std::cmp::Reverse(e.fixed)));
        }
        all
    })
}

/// What is made of a sentence's parts, when they will do.
type Made<'m, 't> = &'m mut dyn FnMut(&[(Part, &'t str)]) -> Option<String>;

/// `text` put together from `pieces`: every way its parts can fall is tried,
/// until `made` is content with one.
fn fits<'t>(pieces: &[Piece], text: &'t str, parts: &mut Vec<(Part, &'t str)>, made: Made<'_, 't>) -> Option<String> {
    match pieces {
        [] => text.is_empty().then(|| made(parts)).flatten(),
        [Piece::Text(t), rest @ ..] => fits(rest, text.strip_prefix(t)?, parts, made),
        [Piece::Part(p), rest @ ..] => {
            let ends: Vec<usize> = match rest.first() {
                Some(Piece::Text(next)) => text.match_indices(next).map(|(i, _)| i).collect(),
                _ => vec![text.len()],
            };
            ends.into_iter().filter(|end| *end > 0).find_map(|end| {
                parts.push((*p, &text[..end]));
                let found = fits(rest, &text[end..], parts, made);
                parts.pop();
                found
            })
        }
    }
}

/// `pattern` with `parts` in its places, in order or by number.
fn fill(pattern: &str, parts: &[String]) -> String {
    let (mut said, mut rest, mut next) = (String::new(), pattern, 0);
    while let Some((open, close)) = rest.find('{').and_then(|o| Some((o, o + rest[o..].find('}')?))) {
        said.push_str(&rest[..open]);
        let i = rest[open + 1..close].parse::<usize>().map_or(next, |n| n - 1);
        said.push_str(parts.get(i).map_or("", String::as_str));
        (next, rest) = (next + 1, &rest[close + 1..]);
    }
    said + rest
}

/// `text` as `entry` has it in language `to`. With `loose`, a part that may
/// be a phrase and isn't stays as it is.
fn as_entry(entry: &Entry, text: &str, to: usize, loose: bool) -> Option<String> {
    fits(&entry.english, text, &mut Vec::new(), &mut |parts| {
        // A name that begins a sentence doesn't take in the one before it.
        if entry.english.first() == Some(&Piece::Part(Part::Kept)) && parts.first().is_some_and(|(_, first)| first.contains(". ")) {
            return None;
        }
        let told: Option<Vec<String>> = parts
            .iter()
            .map(|(part, text)| match part {
                Part::Kept => Some((*text).to_owned()),
                Part::Phrase => phrase(text, to),
                Part::Perhaps => phrase(text, to).or_else(|| loose.then(|| (*text).to_owned())),
            })
            .collect();
        Some(fill(entry.said[to], &told?))
    })
}

/// A phrase, or several with something between.
fn phrase(text: &str, to: usize) -> Option<String> {
    let all = replies();
    let one = |text: &str| all.phrases.iter().find_map(|e| as_entry(e, text, to, false));
    for b in &all.between {
        let [Piece::Text(between)] = b.english[..] else { continue };
        for (i, _) in text.match_indices(between) {
            if let Some(first) = one(&text[..i])
                && let Some(rest) = phrase(&text[i + between.len()..], to)
            {
                return Some(first + b.said[to] + &rest);
            }
        }
    }
    one(text)
}

/// A phrase that is a line by itself: it may begin with a capital, and then
/// what is made of it does too.
fn line(text: &str, to: usize) -> Option<String> {
    let small = || {
        let first = text.chars().next().filter(|c| c.is_uppercase())?;
        let small = first.to_lowercase().chain(text.chars().skip(1)).collect::<String>();
        phrase(&small, to).map(|said| crate::undo::capital(&said))
    };
    small().or_else(|| phrase(text, to))
}

/// `text`, made by Mike in English, in language `code` (Olo's codes). What
/// isn't Mike's own stays as it is, from there on.
pub fn into(text: &str, code: &str) -> String {
    let Some(to) = LANGUAGES.iter().position(|c| *c == code) else { return text.to_owned() };
    // (A model's long answer is none of Mike's sentences.)
    if text.len() > 2000 {
        return text.to_owned();
    }
    let ends: Vec<usize> = text.match_indices(['.', '?', ')']).map(|(i, _)| i + 1).filter(|i| text[*i..].starts_with(' ')).chain([text.trim_end().len()]).collect();
    let whole = |end: &usize, loose: bool| replies().sentences.iter().find_map(|e| Some((as_entry(e, &text[..*end], to, loose)?, *end)));
    let Some((said, end)) = ends.iter().rev().find_map(|e| whole(e, false)).or_else(|| ends.iter().find_map(|e| whole(e, true))) else { return text.to_owned() };
    let rest = text[end..].trim_start();
    if rest.is_empty() {
        return said;
    }
    let space = if matches!(code, "zh-Hans" | "zh-Hant" | "ja") { "" } else { " " };
    said + space + &into(rest, code)
}

/// Whether `text` is one of Mike's own sentences, in any language, with
/// nothing of the person's in it.
pub fn is_fixed(text: &str) -> bool {
    let whole = |e: &Entry| matches!(e.english[..], [Piece::Text(english)] if english == text || e.said.contains(&text));
    replies().sentences.iter().any(whole)
}

/// What Mike does now, a phrase by itself (“Clicking “Send””).
pub fn doing(text: &str, code: &str) -> String {
    LANGUAGES.iter().position(|c| *c == code).and_then(|to| line(text, to)).unwrap_or_else(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reply_is_in_every_language() {
        let all = replies();
        assert!(all.sentences.len() > 70 && all.phrases.len() > 60 && all.between.len() == 3, "{} {} {}", all.sentences.len(), all.phrases.len(), all.between.len());
        for e in all.sentences.iter().chain(&all.phrases).chain(&all.between) {
            let parts = e.english.iter().filter(|p| matches!(p, Piece::Part(_))).count();
            for (code, said) in LANGUAGES.iter().zip(e.said) {
                assert!(!said.is_empty(), "{code} has no {:?}", e.english);
                // (One that numbers its parts may leave one out.)
                assert!(said.matches('{').count() == parts || said.contains("{2}"), "{code}: {said}");
                assert!(!said.contains(['—', '–']), "{code}: {said}");
            }
        }
    }

    /// A sentence changed in the code and not here would be shown in English.
    #[test]
    fn the_code_says_what_the_replies_know() {
        let mut code = String::new();
        let mut folders = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
        while let Some(folder) = folders.pop() {
            for file in std::fs::read_dir(folder).unwrap().flatten() {
                if file.path().is_dir() {
                    folders.push(file.path());
                } else if file.file_name() != "retell.rs" {
                    code += &std::fs::read_to_string(file.path()).unwrap();
                }
            }
        }
        let mut missing = Vec::new();
        for e in replies().sentences.iter().chain(&replies().phrases) {
            for p in &e.english {
                let Piece::Text(t) = p else { continue };
                // (Two are written apart: “(job 3)”, and what a list has.)
                let t = t.trim().trim_matches(['“', '”', '$', '(', ')', ',', '.', ':', '%', '?', ' ']);
                if t.len() > 3 && !t.split(" (job").next().is_some_and(|t| code.contains(t)) && !code.contains(t) {
                    missing.push(t);
                }
            }
        }
        assert!(missing.is_empty(), "not in the code: {missing:#?}");
    }

    #[test]
    fn only_sentences_without_the_persons_words_are_fixed() {
        assert!(is_fixed("I heard nobody speak.") && is_fixed("Ik hoorde niemand spreken.") && is_fixed("Go ahead?"));
        assert!(!is_fixed("Here is Save.") && !is_fixed("Hier is Save.") && !is_fixed("Hier is {}.") && !is_fixed("I heard nobody speak. Ada did.") && !is_fixed(""));
    }

    #[test]
    fn retells_what_mike_says() {
        let nl = |t: &str| into(t, "nl");
        assert_eq!(nl("I heard nobody speak."), "Ik hoorde niemand spreken.");
        assert_eq!(nl("Waiting while you have control"), "Wacht zolang jij mijn scherm bedient");
        assert_eq!(
            nl("Done: scroll down. You have control of my screen. Say “your turn again” when I may go on."),
            "Klaar: scrol omlaag. Jij bedient mijn scherm nu zelf. Zeg “jij weer” als ik verder mag."
        );
        assert_eq!(nl("Here is Save."), "Hier is Save.");
        assert_eq!(nl("This chooses File ▸ Move to Trash. Go ahead?"), "Dit kiest File ▸ Move to Trash. Doorgaan?");
        assert_eq!(nl("This presses Return, which may send what is in “Message”. Say yes or no."), "Dit drukt op Return en verstuurt misschien wat er in “Message” staat. Zeg ja of nee.");
        assert_eq!(nl("Done: click “Save”, then type “a, then b”, then start olo-tracker."), "Klaar: klik “Save”, daarna typ “a, then b”, daarna start olo-tracker.");
        assert_eq!(nl("This types a command that deletes files (“rm x”), and I don't know the name “Ada” and “Bo”."), "Dit typt een opdracht die bestanden verwijdert (“rm x”), en de naam “Ada” en “Bo” ken ik niet.");
        assert_eq!(nl("Job 3 may take 20 minutes and $0.50 in all."), "Taak 3 mag in totaal 20 minuten en $0.50 kosten.");
        assert_eq!(nl("press Cmd+Enter (may press “Send”)?"), "druk op Cmd+Enter (drukt misschien op “Send”)?");
        // What a model wrote stays as it is, beside Mike's own.
        assert_eq!(nl("Did: click “Save”, press Enter. This is a letter."), "Gedaan: klik “Save”, druk op Enter. This is a letter.");
        assert_eq!(nl("Did: something new. Het staat er."), "Gedaan: something new. Het staat er.");
        assert_eq!(nl("Did: click “Save”. Failed: The model's server answered 503."), "Gedaan: klik “Save”. Mislukt: The model's server answered 503.");
        assert_eq!(nl("Did: click “Save”. OpenAI asks me to wait a little."), "Gedaan: klik “Save”. OpenAI vraagt me even te wachten.");
        assert_eq!(nl("I can't work this one out by myself. Choose who I may ask, and I'll do it."), "Dit krijg ik niet zelf voor elkaar. Kies aan wie ik het mag vragen, dan doe ik het.");
        assert_eq!(nl("Ada Lovelace was born in 1815. Shall I say more?"), "Ada Lovelace was born in 1815. Shall I say more?");
        assert_eq!(into("Save is in the File menu. It is off now.", "ja"), "Save は「File」メニューにあります。今は使えません。");
        assert_eq!(into("Go ahead?", "en"), "Go ahead?");
        assert_eq!(doing("click Button “Send”", "de"), "Klick auf „Send“");
        assert_eq!(doing("something else", "de"), "something else");
        assert_eq!(doing("click “Send”", "de"), "Klick auf „Send“");
        assert_eq!(doing("Choosing File ▸ Save", "de"), "File ▸ Save gewählt");
        assert_eq!(doing("Clicking “Send”", "nl"), "Geklikt op “Send”");
        assert_eq!(nl("Undone: choosing “Select All”, then closing “a.txt”."), "Ongedaan gemaakt: “Select All” gekozen, daarna “a.txt” gesloten.");
    }
}
