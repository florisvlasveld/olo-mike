//! A second try: what the person said came to nothing, they said it again,
//! and then it worked. When the two sound alike, Mike heard the first one
//! wrong, and asks once whether to take it for the second from now on
//! (docs/MEMORY.md, “Names”). No model is asked, and nothing is kept without
//! a yes.
//!
//! What is kept is a correction of a whole command (`corrections.rs`): it
//! counts only when it is all that is said, so it can't change a word in
//! the middle of something else.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use crate::{corrections, fast, open, told::Change, ways::Way, window::Memory};

/// How long after a try that came to nothing another one may be the same
/// wish.
const WITHIN: Duration = Duration::from_secs(60);
/// How long Mike takes a “yes” for an answer to its question.
const ANSWER: Duration = Duration::from_secs(30);
/// How alike two tries must sound: measured in docs/MEASURED.md, “A second
/// try”.
const ALIKE: f64 = 0.6;

/// What was heard, and what was meant by it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub heard: String,
    pub meant: String,
}

/// The tries of one running Mike. They are never written down.
#[derive(Debug, Default)]
pub struct Tries {
    /// What came to nothing, and when: since something last worked.
    missed: Vec<(String, Instant)>,
    /// The last one that did something, which the person may undo.
    worked: Option<(String, Instant)>,
    /// What Mike asked about already, whatever came of it, in small letters.
    asked: HashSet<(String, String)>,
    /// What it asks about now.
    asks: Option<(Asks, Instant)>,
}

/// What Mike asks of its own accord, with a yes or a no for an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Asks {
    /// To take what was heard for what was meant.
    Heard(Pair),
    /// To keep a name that a model found out.
    Name(Way),
}

impl Asks {
    /// Mike asks it in the window too, with a button.
    pub fn offer(&self) -> Memory {
        match self {
            Asks::Heard(pair) => pair.asked(),
            Asks::Name(way) => way.offer(),
        }
    }

    /// The question in a sentence.
    pub fn told(&self) -> String {
        match self {
            Asks::Heard(Pair { heard, meant }) => format!("Say yes to take “{heard}” as “{meant}” from now on."),
            Asks::Name(Way { name, is, .. }) => format!("Say yes to use {is} for “{name}” from now on."),
        }
    }

    /// The person said yes. What Mike says of it, and what changed.
    pub fn take(&self) -> Result<(String, Vec<Change>), String> {
        match self {
            Asks::Heard(pair) => take(pair),
            Asks::Name(way) => way.take(),
        }
    }

    /// The person said no.
    pub fn decline(&self) -> Result<(), String> {
        match self {
            // (Mike asks about a pair once for as long as it runs.)
            Asks::Heard(_) => Ok(()),
            Asks::Name(way) => way.decline(),
        }
    }
}

impl Tries {
    /// `said` was heard at `at`, and nothing came of it.
    pub fn missed(&mut self, said: &str, at: Instant) {
        self.missed.retain(|(_, was)| at.duration_since(*was) < WITHIN);
        self.missed.push((said.to_owned(), at));
        self.worked = None;
    }

    /// `said`, which began at `at`, did something: what to ask about, if the
    /// person had said it before and Mike heard it wrong. `as_heard` is what
    /// the speech model wrote; none for what was typed.
    pub fn worked(&mut self, said: &str, as_heard: Option<&str>, at: Instant, name: &str) -> Option<Pair> {
        let missed = std::mem::take(&mut self.missed);
        self.worked = as_heard.map(|a| (a.to_owned(), at));
        let meant = plain(said, name);
        // (The last try is the nearest to what was meant.)
        let pair = missed.into_iter().rev().filter(|(_, was)| at.saturating_duration_since(*was) < WITHIN).map(|(heard, _)| Pair { heard: plain(&heard, name), meant: meant.clone() });
        let pair = pair.filter(|p| corrections::may_be_whole(&p.heard, &p.meant, name) && sounds_like(&p.heard, &p.meant)).find(|p| self.asked.insert((p.heard.to_lowercase(), p.meant.to_lowercase())))?;
        self.asks = Some((Asks::Heard(pair.clone()), Instant::now()));
        Some(pair)
    }

    /// What was done last was undone: it wasn't what the person wanted.
    pub fn undone(&mut self) {
        if let Some((said, at)) = self.worked.take() {
            self.missed(&said, at);
        }
    }

    /// What Mike asked about just now, which the next words may answer. It
    /// asks no longer.
    pub fn asks(&mut self) -> Option<Asks> {
        self.asks.take().filter(|(_, since)| since.elapsed() < ANSWER).map(|(p, _)| p)
    }

    /// Mike asks about `way` now.
    pub fn suggests(&mut self, way: Way) -> Asks {
        let asks = Asks::Name(way);
        self.asks = Some((asks.clone(), Instant::now()));
        asks
    }

    /// Nothing that was said is kept in mind, for a conversation that is
    /// private.
    pub fn forget(&mut self) {
        *self = Tries { asked: std::mem::take(&mut self.asked), ..Tries::default() };
    }
}

impl Pair {
    /// For the window and for `mike memory`.
    pub fn change(&self, on: bool) -> Change {
        Change::Heard { heard: self.heard.clone(), meant: self.meant.clone(), on }
    }

    /// The question, as a line of the window.
    pub fn asked(&self) -> Memory {
        Memory { what: "offer".into(), said: self.change(true).said().0, id: 0, change: serde_json::to_value(self.change(true)).ok() }
    }
}

/// The person said yes: from now on what was heard is taken for what was
/// meant. What Mike says of it, and what changed.
pub fn take(pair: &Pair) -> Result<(String, Vec<Change>), String> {
    corrections::keep_whole(&pair.heard, &pair.meant, true)?;
    let change = pair.change(true);
    Ok((format!("Noted: {}.", change.said().0), vec![change]))
}

/// `said` without Mike's name before it and without the full stop after it.
pub fn plain(said: &str, name: &str) -> String {
    let said = open::called(said, name).filter(|rest| !rest.is_empty()).unwrap_or(said);
    said.trim().trim_end_matches(['.', '!', '。', '！']).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `heard` may be `meant`, heard wrong: the same but for some words
/// that sound alike.
pub fn sounds_like(heard: &str, meant: &str) -> bool {
    alike(heard, meant).is_some_and(|a| a >= ALIKE)
}

/// How alike the words sound in which `a` and `b` differ, from 0 to 1. None
/// where they differ in nothing that can be misheard: in no word, in words
/// that only one of them has, in a number, or in what makes one the opposite
/// of the other.
pub fn alike(a: &str, b: &str) -> Option<f64> {
    let of = |s: &str| fast::strip(&fast::words(s), false);
    let (a, b) = (of(a), of(b));
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[same..], &b[same..]);
    let same = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[..a.len() - same], &b[..b.len() - same]);
    let number = |w: &String| w.chars().any(|c| c.is_ascii_digit()) || fast::is_number(w);
    let (x, y) = (a.concat(), b.concat());
    if x.is_empty() || y.is_empty() || x == y || a.iter().chain(b).any(number) || opposite(&x, &y) {
        return None;
    }
    let (p, q) = (sound(&x), sound(&y));
    Some((strsim::normalized_damerau_levenshtein(&x, &y) + strsim::normalized_damerau_levenshtein(&p, &q)) / 2.0)
}

/// Whether the two differ only in what turns a word round: “mute” and
/// “unmute”, “increase” and “decrease”.
fn opposite(a: &str, b: &str) -> bool {
    let bare = |w: &str| ["un", "in", "de", "dis", "re", "ont", "ver", "on"].iter().find_map(|p| w.strip_prefix(p).filter(|r| r.chars().count() > 2)).unwrap_or(w).to_owned();
    bare(a) == bare(b)
}

/// A word as it roughly sounds: letters that are easily taken for each other
/// are one, and so are all vowels.
fn sound(word: &str) -> String {
    let w = word.replace("wh", "w").replace("ck", "k").replace("ph", "f").replace("gh", "g").replace("ch", "s").replace("sch", "s");
    let mut out = String::new();
    for c in w.chars() {
        let c = match c {
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' | 'à'..='æ' | 'è'..='ï' | 'ò'..='ö' | 'ù'..='ü' => 'a',
            'p' => 'b',
            't' => 'd',
            'c' | 'k' | 'q' | 'x' => 'g',
            'v' | 'w' => 'f',
            'z' | 'ç' => 's',
            'm' => 'n',
            c => c,
        };
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn pair(heard: &str, meant: &str) -> Option<Pair> {
        Some(Pair { heard: heard.into(), meant: meant.into() })
    }

    #[test]
    fn what_sounds_alike_is_told_from_another_wish() {
        for (heard, meant) in [
            ("Clothes the tap.", "Close the tab."),
            ("Edit the program.", "Exit the program."),
            ("Open the note spook", "Open the notebook"),
            ("Mark, dit vet gedrukt.", "Maak dit vetgedrukt."),
            ("Search for patients in this document.", "Search for patience in this document."),
            ("Zeg deze woorden beschouwen.", "Zet deze woorden schuin."),
            ("Make this boat.", "Make this bold."),
        ] {
            assert!(sounds_like(heard, meant), "{heard} | {meant}: {:?}", alike(heard, meant));
        }
        for (a, b) in [
            ("Save it.", "Please save it"),
            ("Turn it off", "Turn it on"),
            ("Scroll up", "Scroll down"),
            ("Mute the sound", "Unmute the sound"),
            ("Increase the font size", "Decrease the font size"),
            ("Mail Robin about Friday", "Mail Noor about Friday"),
            ("Open report one", "Open report two"),
            ("Open report 15", "Open report 50"),
            ("Open the budget", "Open the budget of 2027"),
            ("Maak dit vet", "Maak dit groter"),
            ("Yeah.", "Go to the previous tab."),
            ("いい感じ。", "Nieuw document."),
            ("", "Save"),
        ] {
            assert!(!sounds_like(a, b), "{a} | {b}: {:?}", alike(a, b));
        }
    }

    #[test]
    fn asks_once_after_a_second_try() {
        let (now, mut t) = (Instant::now(), Tries::default());
        t.missed("Mike, clothes the tap.", now);
        t.missed("What's the weather?", now + 5 * S);
        let asked = t.worked("Close the tab.", Some("Close the tab."), now + 9 * S, "Mike");
        assert_eq!(asked, pair("clothes the tap", "Close the tab"));
        // The next words answer it, or end it.
        assert_eq!((t.asks(), t.asks()), (asked.map(Asks::Heard), None));
        t.missed("Clothes the tap.", now + 20 * S);
        t.missed("clothes the tap", now + 22 * S);
        assert_eq!(t.worked("Close the tab", None, now + 25 * S, "Mike"), None);
    }

    #[test]
    fn nothing_is_asked_of_another_wish() {
        let (now, mut t) = (Instant::now(), Tries::default());
        // Too long ago.
        t.missed("Clothes the tap", now);
        assert_eq!(t.worked("Close the tab", None, now + 61 * S, "Mike"), None);
        // Something else worked in between.
        t.missed("Clothes the tap", now + 70 * S);
        assert_eq!(t.worked("Save it", None, now + 72 * S, "Mike"), None);
        assert_eq!(t.worked("Close the tab", None, now + 74 * S, "Mike"), None);
        // It worked the first time, and the person wants it again.
        assert_eq!(t.worked("Make this boat", Some("Make this boat"), now + 80 * S, "Mike"), None);
        assert_eq!(t.worked("Make this bold", Some("Make this bold"), now + 83 * S, "Mike"), None);
        // What steers Mike is never put right, nor made of something else.
        t.missed("Stock", now + 90 * S);
        assert_eq!(t.worked("Stop", None, now + 91 * S, "Mike"), None);
        // A private conversation leaves nothing.
        t.missed("Clothes the tap", now + 100 * S);
        t.forget();
        assert_eq!(t.worked("Close the tab", None, now + 101 * S, "Mike"), None);
    }

    /// It did the wrong thing, which was undone.
    #[test]
    fn what_was_undone_came_to_nothing() {
        let (now, mut t) = (Instant::now(), Tries::default());
        assert_eq!(t.worked("Edit the program", Some("Edit the program"), now, "Mike"), None);
        t.undone();
        t.undone();
        assert_eq!(t.worked("Exit the program", None, now + 8 * S, "Mike"), pair("Edit the program", "Exit the program"));
    }
}
