//! Names Mike may have heard wrong. The speech model writes a name it
//! doesn't know as the nearest thing it does (“Kalska” for Kowalska,
//! docs/MEASURED.md, "Names in a command"), but nearly always with its
//! capital. So before a job, and in the question before an action that
//! can't be undone, a name that is on neither the screen nor in
//! `listen.vocabulary` is said back ([`unsure`]).

use std::collections::HashSet;

use crate::screen::Context;

/// Written with a capital, but no name anyone mishears for another.
const NO_NAMES: &[&str] = &[
    "i", "i'm", "i'll", "i've", "i'd", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december", "christmas", "easter", "english", "dutch", "german", "french", "spanish", "italian", "polish", "european", "american", "british", "nederlands", "nederlandse", "engels",
    "engelse", "duits", "duitse", "frans", "franse", "spaans", "spaanse", "mr", "mrs", "ms", "dr", "internet", "web", "google", "wikipedia", "youtube", "kerst", "pasen", "mevrouw", "meneer", "noël", "pâques", "navidad", "natale", "pasqua", "natal", "páscoa",
];
/// What a name comes after. In German, where every noun has a capital, a
/// name of one word is known by this alone.
const TITLES: &[&str] = &[
    "herr", "herrn", "frau", "familie", "doktor", "dr", "professor", "mr", "mrs", "ms", "mevrouw", "meneer", "madame", "monsieur", "mme", "señor", "señora", "signor", "signora", "senhor", "senhora",
];
/// Small words inside a name.
const INSIDE: &[&str] = &["de", "den", "der", "van", "von", "la", "le", "da", "di", "du", "ter", "ten", "te", "het", "'t", "el", "al", "bin", "of", "des", "del", "della", "dos", "das", "do", "zu"];

/// The words Mike can take as heard right, and names a misheard one may be.
#[derive(Debug, Clone, Default)]
pub struct Known {
    words: HashSet<String>,
    names: Vec<String>,
    /// Whole names of more than one word (“Ursula Le Guin”), which may be
    /// written down as fewer (“Ursula Legin”).
    whole: Vec<String>,
}

impl Known {
    /// Those on the screen, and `more`: the vocabulary, Mike's own name,
    /// the names the person has said yes to.
    pub fn new<'a>(ctx: &Context, more: impl IntoIterator<Item = &'a str>) -> Known {
        let mut k = Known::default();
        for m in more {
            k.add(m, true);
            if m.contains(' ') {
                k.whole.push(m.to_owned());
            }
        }
        for w in &ctx.windows {
            k.add(&w.title, true);
        }
        for n in ctx.focused.iter().flat_map(|t| &t.nodes) {
            // A button's or a menu's words are no one's name.
            let content = !matches!(n.role.as_str(), "Button" | "ToggleButton" | "MenuItem" | "Menu" | "MenuBarItem" | "Tab" | "CheckBox" | "RadioButton");
            k.add(n.name.as_deref().unwrap_or(""), content);
            k.add(n.value.as_deref().unwrap_or(""), content);
        }
        for e in &ctx.menus.entries {
            k.add(&e.label, false);
        }
        for a in &ctx.apps {
            k.add(&a.name, false);
        }
        k
    }

    fn add(&mut self, text: &str, names: bool) {
        for w in split(text) {
            if names && w.chars().next().is_some_and(char::is_uppercase) && w.chars().count() > 3 && !self.names.iter().any(|n| n == w) {
                self.names.push(w.to_owned());
            }
            self.words.insert(w.to_lowercase());
        }
    }

    fn has(&self, word: &str) -> bool {
        self.words.contains(&word.to_lowercase())
    }

    /// The known name spelt nearest to `heard` (one word, or all of a
    /// name), when it is near. Spaces don't count.
    fn near(&self, heard: &str) -> Option<&str> {
        let close = |s: &str| s.replace(' ', "");
        let most = close(heard).chars().count() / 3;
        let all = self.whole.iter().chain(self.names.iter().filter(|_| !heard.contains(' ')));
        all.map(|n| (distance(&close(heard), &close(n)), n)).filter(|(d, n)| *d <= most && *n != heard).min_by_key(|(d, _)| *d).map(|(_, n)| n.as_str())
    }
}

/// A name Mike may have heard wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Unsure {
    /// As it was written down: “Anna Kalska”.
    pub heard: String,
    /// The same with known names in place of those near them: “Anna
    /// Kowalska”, when that is on the screen or in the vocabulary.
    pub meant: Option<String>,
}

/// The names in `said` that hold a word Mike doesn't know. A sentence's
/// first word has its capital anyway, so it counts as none. In German a
/// word alone is one only after a title, or near a name Mike knows.
pub fn unsure(said: &str, known: &Known) -> Vec<Unsure> {
    let german = crate::tongue::language_of(said) == Some("de");
    let mut found: Vec<Unsure> = Vec::new();
    let mut name: Vec<&str> = Vec::new();
    // Small words that belong to the name if another capital follows.
    let mut inside: Vec<&str> = Vec::new();
    let mut starts = true;
    let (mut last_word, mut titled) = (String::new(), false);
    let close = |name: &mut Vec<&str>, inside: &mut Vec<&str>, found: &mut Vec<Unsure>, titled: bool| {
        inside.clear();
        let words = std::mem::take(name);
        let strange = |w: &&str| w.chars().next().is_some_and(char::is_uppercase) && !known.has(w);
        let heard = words.join(" ");
        let noun = german && words.len() == 1 && !titled && known.near(&heard).is_none();
        if noun || !words.iter().any(&strange) || found.iter().any(|u| u.heard == heard) {
            return;
        }
        if let Some(whole) = known.near(&heard).filter(|_| words.len() > 1) {
            found.push(Unsure { meant: Some(whole.to_owned()), heard });
            return;
        }
        let meant = words.iter().map(|w| if strange(w) { known.near(w).unwrap_or(w) } else { w }).collect::<Vec<_>>().join(" ");
        found.push(Unsure { meant: Some(meant).filter(|m| *m != heard), heard });
    };
    for part in said.split_whitespace() {
        let word = trimmed(part);
        let capital = word.chars().next().is_some_and(char::is_uppercase);
        // “PDF”, “A4”
        let letters = word.chars().filter(|c| c.is_alphabetic()).count();
        let short = word.chars().all(|c| c.is_uppercase() || !c.is_alphabetic()) && letters <= 5 || word.chars().any(|c| c.is_ascii_digit());
        if capital && !starts && !short && !NO_NAMES.contains(&word.to_lowercase().as_str()) && !TITLES.contains(&word.to_lowercase().as_str()) {
            if name.is_empty() {
                titled = TITLES.contains(&last_word.as_str());
            }
            name.append(&mut inside);
            name.push(word);
        } else if !name.is_empty() && INSIDE.contains(&word.to_lowercase().as_str()) {
            inside.push(word);
        } else {
            close(&mut name, &mut inside, &mut found, titled);
        }
        // A comma ends a name, a full stop a sentence too.
        let last = part.chars().last();
        if last.is_some_and(|c| ".!?:,;".contains(c)) {
            close(&mut name, &mut inside, &mut found, titled);
        }
        starts = last.is_some_and(|c| ".!?:".contains(c));
        last_word = word.to_lowercase();
    }
    close(&mut name, &mut inside, &mut found, titled);
    found
}

/// `text` with each of `names` as it was meant.
pub fn mended(text: &str, names: &[Unsure]) -> String {
    let mut s = text.to_owned();
    for u in names {
        let Some(meant) = &u.meant else { continue };
        s = s.replace(&u.heard, meant);
        // The model may have used only a part of it (“Kalska's budget”).
        if u.heard.split(' ').count() == meant.split(' ').count() {
            for (a, b) in u.heard.split(' ').zip(meant.split(' ')).filter(|(a, b)| a != b) {
                s = s.replace(a, b);
            }
        }
    }
    s
}

/// `names` in a sentence: “Anna Kalska” and “Wieringer”.
pub fn listed(names: &[String]) -> String {
    names.iter().map(|n| format!("“{n}”")).collect::<Vec<_>>().join(" and ")
}

/// A word without the marks round it and a possessive's 's.
fn trimmed(part: &str) -> &str {
    let w = part.trim_matches(|c: char| !c.is_alphanumeric());
    w.strip_suffix("'s").or_else(|| w.strip_suffix("’s")).unwrap_or(w)
}

fn split(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’')).map(trimmed).filter(|w| !w.is_empty())
}

/// How many letters to change, put in or leave out to make `b` of `a`,
/// whatever their capitals.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(words: &[&str]) -> Known {
        let mut k = Known::default();
        for w in words {
            k.add(w, true);
            k.whole.extend(w.contains(' ').then(|| w.to_string()));
        }
        k
    }

    fn heard(said: &str, words: &[&str]) -> Vec<String> {
        unsure(said, &known(words)).into_iter().map(|u| u.heard).collect()
    }

    /// Names in English and Dutch sentences, whole, whatever stands in or
    /// after them; not a sentence's first word, a day or “PDF”.
    #[test]
    fn finds_the_names() {
        for (said, names) in [
            ("Find what Anna Kalska wrote about the budget.", vec!["Anna Kalska"]),
            ("Zoek op wat Joost van den Berg over het budget schreef.", vec!["Joost van den Berg"]),
            ("Send this file to Ursula Legin.", vec!["Ursula Legin"]),
            ("Look up Wieringer's number, then mail Thijs.", vec!["Wieringer", "Thijs"]),
            ("Is it Jan of Piet?", vec!["Jan of Piet"]),
            ("Export it to PDF on Monday. Then I'm done.", vec![]),
            ("Write a reply. Thank Marek for it.", vec!["Marek"]),
            ("find a quote about patience", vec![]),
            // German has a capital on every noun.
            ("Schick den Bericht über das Budget an Anna Kalska.", vec!["Anna Kalska"]),
            ("Such die Datei und sag Herrn Kalska, dass sie fertig ist.", vec!["Kalska"]),
            ("Fass das Dokument zusammen und leg die Datei auf den Schreibtisch.", vec![]),
            ("Envoie le rapport à Anne Kalska, s'il te plaît.", vec!["Anne Kalska"]),
        ] {
            assert_eq!(heard(said, &[]), names, "{said}");
        }
    }

    /// A name on the screen or in the vocabulary was heard right; with one
    /// word of it strange, the whole is said back.
    #[test]
    fn what_is_known_needs_no_question() {
        assert!(heard("Reply to Anna Kowalska.", &["Mail from anna kowalska, 9:41"]).is_empty());
        assert_eq!(heard("Reply to Anna Kalska.", &["Anna Bakker"]), ["Anna Kalska"]);
    }

    /// A known name near the one heard is offered, and goes into the words
    /// the job is given, also where they have only a part of the name.
    #[test]
    fn a_near_name_is_offered() {
        let u = unsure("Find what Anna Kalska wrote.", &known(&["Kowalska", "Wieringa"]));
        assert_eq!(u[0].meant.as_deref(), Some("Anna Kowalska"));
        assert_eq!(mended("Find what Anna Kalska wrote; use Kalska's own words.", &u), "Find what Anna Kowalska wrote; use Kowalska's own words.");
        assert_eq!(unsure("Mail it to Wieringer.", &known(&["Wieringa"]))[0].meant.as_deref(), Some("Wieringa"));
        for (heard, meant) in [("Ursula Legin", "Ursula Le Guin"), ("Leguin", "Le Guin"), ("Juist Vandenberg", "Joost van den Berg")] {
            assert_eq!(unsure(&format!("Find what {heard} wrote."), &known(&["Le Guin", "Ursula Le Guin", "Joost van den Berg"]))[0].meant.as_deref(), Some(meant), "{heard}");
        }
        assert_eq!(unsure("Mail it to Thijs.", &known(&["Wieringa", "Anna"]))[0].meant, None);
    }
}
