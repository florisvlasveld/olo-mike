//! What people say to Mike in languages other than English and Dutch, which
//! the fast path knows by itself ([`crate::fast`], [`crate::sayings`]).
//!
//! Each language is one file, `data/speech/CODE.txt`, for someone who speaks
//! it to read and mend. It has ways to say things, each with the English
//! that means the same (“mach * auf” is `open *`), so what Mike can do with
//! no model is written once, for English. What was said must fit a way from
//! its first word to its last, as with the sayings.
//!
//! A file's sections:
//!
//! - `[sets]`: words that do the same, by a name the ways use (`$file`).
//! - `[lists]`: words left out (`polite` and `articles`; `fillers` where a
//!   way fits without them), pronouns that a verb ends in (`endings`:
//!   “imprímelo”), what starts a question, a wish, a second command, and
//!   words that no command ends in (`unfinished`).
//! - `[forms]`: other forms of a word that the ways use.
//! - `[words]`: names of keys, apps and kinds of things, and numbers.
//! - `[steer]`: what steers Mike itself ([`crate::control`]).
//! - `[says]`: the ways to say each command, apart by `;`. `a|b` is either,
//!   `a_b` two words, `?` at the end may be left out, and `*` is a name.
//!
//! Chinese, Japanese and Korean are read a character at a time, since they
//! leave no space between words, or not always the same ones. Chinese is
//! compared in Simplified characters.
//!
//! The names on the screen are in Olo's language, and what is said is in the
//! person's. [`Labels`] has each of Olo's labels in both, from Olo's own
//! catalogs ([`also_called`]).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use crate::control::Control;
use crate::settings::ListenTo;

/// The languages Mike knows, as the settings write them, with their own name
/// and Olo's catalogs for them. (Olo has Russian and Hindi too, which the
/// speech model doesn't.)
pub const LANGUAGES: &[(&str, &str, &[&str])] = &[
    ("en", "English", &[]),
    ("nl", "Nederlands", &["nl"]),
    ("de", "Deutsch", &["de"]),
    ("fr", "Français", &["fr"]),
    ("es", "Español", &["es"]),
    ("it", "Italiano", &["it"]),
    ("pt", "Português", &["pt-BR"]),
    ("zh", "中文", &["zh-Hans", "zh-Hant"]),
    ("ja", "日本語", &["ja"]),
    ("ko", "한국어", &["ko"]),
];

const FILES: &[(&str, &str)] = &[
    ("de", include_str!("../data/speech/de.txt")),
    ("fr", include_str!("../data/speech/fr.txt")),
    ("es", include_str!("../data/speech/es.txt")),
    ("it", include_str!("../data/speech/it.txt")),
    ("pt", include_str!("../data/speech/pt.txt")),
    ("zh", include_str!("../data/speech/zh.txt")),
    ("ja", include_str!("../data/speech/ja.txt")),
    ("ko", include_str!("../data/speech/ko.txt")),
];

/// A word of what was said, or a character where words aren't apart.
#[derive(Debug, Clone, PartialEq)]
struct Unit {
    text: String,
    /// Where it is in what was said.
    from: usize,
    to: usize,
    /// Whether a space or a mark is before it.
    apart: bool,
}

/// One word of a way to say something.
#[derive(Debug)]
enum Token {
    /// `*`: one unit or more.
    Name,
    /// One of these, each some units.
    Word { any: Vec<Vec<String>>, optional: bool },
}

type Way = Vec<Token>;

/// A language, as its file has it.
#[derive(Debug)]
pub struct Tongue {
    pub code: &'static str,
    /// Words run together.
    solid: bool,
    lists: HashMap<&'static str, Vec<Vec<String>>>,
    /// Longest first.
    words: Vec<(Vec<String>, &'static str)>,
    /// Another form of a word, and the one the ways use.
    forms: HashMap<String, String>,
    /// The words the ways begin with, which are verbs mostly.
    first: HashSet<String>,
    steer: Vec<(Control, Vec<Way>)>,
    says: Vec<(&'static str, Vec<Way>)>,
}

/// What a sentence may mean, in English.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub english: String,
    /// It joins two things (“und”): then it is one command only if the name
    /// it finds has that word too.
    pub joined: Option<String>,
    /// It fits no way to say something, so it can only be a name.
    pub bare: bool,
}

/// The languages with a file.
pub fn all() -> &'static [Tongue] {
    static ALL: OnceLock<Vec<Tongue>> = OnceLock::new();
    ALL.get_or_init(|| FILES.iter().map(|(code, text)| Tongue::read(code, text).unwrap_or_else(|e| panic!("data/speech/{code}.txt: {e}"))).collect())
}

/// Those of the languages the person speaks to Mike.
pub fn spoken() -> impl Iterator<Item = &'static Tongue> {
    all().iter().filter(|t| speaks(t.code))
}

/// Whether the person speaks `code` to Mike: every language, when the
/// settings name none.
pub fn speaks(code: &str) -> bool {
    // A test has them all: what is English or Dutch must mean the same then.
    let said = &crate::settings::get().listen.languages;
    cfg!(test) || said.is_empty() || said.iter().any(|l| l == code)
}

/// What `said` says to Mike itself. “Stop” and “no” count in every language,
/// and anything else in those the person speaks: a yes lets things be
/// deleted, and may be another word elsewhere.
pub fn steer(said: &str) -> Option<Control> {
    let harmless = |c: &Control| matches!(c, Control::Stop | Control::StopAll | Control::No);
    all().iter().find_map(|t| t.steers(said).filter(|c| harmless(c) || speaks(t.code)))
}

/// Whether words begun like `said` may turn out to be a “stop”.
pub fn may_stop(said: &str) -> bool {
    all().iter().any(|t| {
        let units = t.units(said);
        let Some(first) = units.first() else { return false };
        let begins = |way: &Way| matches!(way.first(), Some(Token::Word { any, .. }) if any.iter().any(|a| a[0] == first.text));
        t.steer.iter().filter(|(c, _)| matches!(c, Control::Stop | Control::StopAll)).any(|(_, ways)| ways.iter().any(begins))
    })
}

/// The language `text` is in, by its script, or by the short words each
/// language uses most. None when it can't be told (a name, a number).
pub fn language_of(text: &str) -> Option<&'static str> {
    let has = |r: std::ops::RangeInclusive<char>| text.chars().any(|c| r.contains(&c));
    if has('\u{ac00}'..='\u{d7a3}') {
        return Some("ko");
    }
    if has('\u{3040}'..='\u{30ff}') {
        return Some("ja");
    }
    if has('\u{4e00}'..='\u{9fff}') {
        return Some("zh");
    }
    let counts = common_words(text);
    // The same number of two languages' words says nothing.
    (counts[0].1 > counts[1].1).then_some(counts[0].0)
}

/// How many of each language's short words `text` has, the most first. (Not
/// of those whose script tells them.)
fn common_words(text: &str) -> Vec<(&'static str, usize)> {
    let words: Vec<String> = text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let mut counts = vec![("en", 0), ("nl", 0)];
    counts.extend(all().iter().filter(|t| !t.solid).map(|t| (t.code, 0)));
    for w in &words {
        let has = |code: &str| match code {
            "en" => EN.contains(&w.as_str()),
            "nl" => NL.contains(&w.as_str()),
            _ => all().iter().any(|t| t.code == code && t.list("common").iter().any(|c| c[0] == *w)),
        };
        let mut of: Vec<_> = counts.iter_mut().filter(|(code, _)| has(code)).collect();
        // A word only one of them has says more.
        let says = if of.len() == 1 { 2 } else { 1 };
        of.iter_mut().for_each(|(_, n)| *n += says);
    }
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts
}

/// The language the person goes on in after saying `said`. None leaves it as
/// it was: when it can't be told, and for a yes or a no alone, since the
/// speech model may write “Nee” as “No” and “Ja” as “Yeah”.
pub fn goes_on_in(said: &str) -> Option<&'static str> {
    if let Some(language) = steered_in(said) {
        return Some(language);
    }
    let language = language_of(said)?;
    // (Their script tells these, however short.)
    if matches!(language, "zh" | "ja" | "ko") {
        return Some(language);
    }
    let words = said.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case("mike")).count();
    let alone = words == 1 && matches!(crate::control::control(said), Some(Control::Yes | Control::No));
    (!alone).then_some(language)
}

/// The one language the person speaks in which `said` steers Mike. That says
/// more than its short words: “Me dá o controle” has one of Spanish too.
fn steered_in(said: &str) -> Option<&'static str> {
    if crate::control::in_english_or_dutch(said).is_some() {
        return None;
    }
    let mut of = spoken().filter(|t| t.steers(said).is_some_and(|c| !matches!(c, Control::Yes | Control::No))).map(|t| t.code);
    of.next().filter(|_| of.next().is_none())
}

/// Whether what was said so far can't be all: it ends in a word that hardly
/// any command ends in (“open the”), or in dots or a comma, as the speech
/// model writes down who breaks off. Words that often end one aren't in the
/// lists: “doe dat”, “turn it on”, “schalte das Licht ein”.
pub fn leaves_open(said: &str) -> bool {
    const OPEN_NL: &[&str] = &["de", "een", "en", "of", "maar", "want", "met", "naar", "van", "te", "tot", "als", "ik", "je", "mijn", "jouw", "onze", "eh", "uh", "uhm", "ehm"];
    const OPEN_EN: &[&str] = &["the", "a", "an", "and", "or", "but", "to", "of", "with", "from", "for", "at", "into", "because", "if", "i", "my", "your", "our", "their", "uh", "um", "uhm"];
    /// In [`EN`] only as other languages' words.
    const NOT_EN: &[&str] = &["con", "den", "met", "par", "pour", "van"];
    let said = said.trim_end();
    if said.ends_with(['…', ',', '、', '，']) || said.ends_with("...") {
        return true;
    }
    // (“What is this for?” is whole, and so is the “para” that is “stop”.)
    if said.ends_with(['?', '？']) || crate::control::control(said).is_some() {
        return false;
    }
    let text = said.trim_end_matches(|c: char| !c.is_alphanumeric());
    let last = text.rsplit(|c: char| c.is_whitespace() || matches!(c, '\'' | '’')).next().unwrap_or_default();
    // (“Press Control A.”)
    if last.len() == 1 && last != "I" && last.chars().all(char::is_uppercase) {
        return false;
    }
    let last = last.to_lowercase();
    let open = |code: &str| match code {
        "en" => OPEN_EN.contains(&last.as_str()),
        "nl" => OPEN_NL.contains(&last.as_str()),
        _ => all().iter().filter(|t| t.code == code).any(|t| t.list("unfinished").iter().any(|w| if t.solid { text.ends_with(&w.concat()) } else { w.concat() == last })),
    };
    if let Some(code @ ("zh" | "ja" | "ko")) = language_of(said) {
        return open(code);
    }
    // A few words may be as much of one language as of another: then none of
    // those that have the word may end in it (“zoom in” isn't Italian).
    let counts: Vec<_> = common_words(said).into_iter().filter(|(code, n)| *n > 0 && speaks(code)).collect();
    let has = |code: &str| match code {
        "en" => EN.contains(&last.as_str()) && !NOT_EN.contains(&last.as_str()),
        "nl" => NL.contains(&last.as_str()),
        _ => all().iter().any(|t| t.code == code && t.list("common").iter().any(|c| c[0] == last)),
    };
    let mut like = counts.iter().take_while(|(_, n)| *n == counts[0].1).map(|(code, _)| *code).filter(|code| has(code) || open(code)).peekable();
    like.peek().is_some() && like.all(open)
}

// (A word that is English too is in both: “another ten minutes” isn't Dutch.)
const NL: &[&str] = &[
    "de", "het", "een", "en", "van", "niet", "dat", "die", "ik", "je", "jij", "ze", "we", "wij", "op", "met", "voor", "naar", "heeft", "hebben", "zijn", "er", "maar", "ook", "om", "als", "bij", "nog", "wat", "hoe",
    "dit", "deze", "geen", "uit", "wordt", "worden", "kan", "wil", "zet", "zoek", "morgen", "vandaag", "dagen", "week", "mijn", "jouw", "hier", "daar", "welke", "waar", "wanneer", "graag", "dank", "ja", "nee",
    "aan", "acht", "al", "alle", "alleen", "alles", "altijd", "ander", "andere", "ben", "bent", "bijna", "binnen", "buiten", "dan", "dezelfde", "doe", "doen", "doet", "door", "drie", "dus", "eerst", "eerste",
    "eigen", "elk", "elke", "euro", "gaan", "gaat", "gedaan", "haar", "had", "heb", "hebt", "hij", "hoeveel", "hun", "iemand", "iets", "in", "is", "jou", "jullie", "keer", "klaar", "kost", "kun", "kunnen", "kunt",
    "laat", "laatste", "links", "maak", "mag", "me", "meer", "meest", "mij", "minder", "moet", "moeten", "mogen", "na", "naast", "negen", "niemand", "niets", "nieuw", "nieuwe", "nooit", "nu", "of", "omdat", "onder",
    "ons", "onze", "open", "over", "per", "rechts", "sinds", "sluit", "staan", "staat", "te", "tegen", "ten", "terwijl", "tien", "toch", "toen", "tot", "tussen", "twee", "u", "uur", "veel", "vier", "vijf",
    "volgende", "waarom", "waarvan", "want", "waren", "was", "weer", "weinig", "wel", "wie", "zal", "zes", "zeven", "zien", "zij", "zodat", "zonder", "zou", "zullen",
];
const EN: &[&str] = &[
    "the", "a", "an", "and", "of", "not", "that", "it", "i", "you", "to", "with", "for", "has", "have", "are", "there", "but", "also", "on", "what", "how", "this", "these", "no", "from", "be", "was", "can", "will",
    "put", "find", "tomorrow", "today", "days", "week", "my", "your", "here", "which", "where", "when", "please", "thanks", "yes", "about", "after", "again", "all", "am", "any", "as", "at", "because", "been",
    "before", "being", "bent", "between", "bin", "by", "close", "come", "comment", "con", "costs", "could", "den", "did", "die", "do", "does", "don", "done", "door", "down", "due", "encore", "era", "every", "fare",
    "file", "first", "get", "give", "go", "had", "hat", "hay", "he", "her", "his", "if", "into", "is", "isn", "its", "just", "last", "left", "like", "list", "ll", "look", "m", "mail", "make", "many", "me", "met",
    "minder", "more", "most", "much", "need", "new", "next", "nothing", "nova", "now", "off", "one", "only", "open", "or", "other", "our", "out", "over", "page", "par", "per", "plus", "pour", "premier", "re",
    "right", "s", "said", "says", "she", "should", "show", "sim", "sin", "so", "solo", "some", "something", "son", "start", "still", "t", "take", "tell", "ten", "text", "than", "their", "them", "then", "they",
    "three", "ton", "turn", "two", "up", "us", "use", "van", "very", "want", "war", "we", "went", "were", "while", "who", "why", "window", "without", "would",
];

/// Whether `w` is one of the short words that a language the person speaks
/// uses most.
pub fn is_common(w: &str) -> bool {
    EN.contains(&w) || (speaks("nl") && NL.contains(&w)) || spoken().any(|t| t.list("common").iter().any(|c| c.len() == 1 && c[0] == w))
}

/// Whether `c` is of a script whose characters are read one at a time.
pub fn is_solid(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}')
}

/// `c` in Simplified Chinese.
pub(crate) fn simplified(c: char) -> char {
    static TABLE: OnceLock<HashMap<char, char>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let text = include_str!("../data/speech/simplified.txt");
        text.lines().filter(|l| !l.starts_with('#')).flat_map(|l| l.chars().step_by(2).zip(l.chars().skip(1).step_by(2))).collect()
    });
    if ('\u{4e00}'..='\u{9fff}').contains(&c) { table.get(&c).copied().unwrap_or(c) } else { c }
}

fn units(said: &str, chinese: bool) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    // Whether the last unit goes on, and whether a space or mark came since.
    let (mut open, mut apart) = (false, true);
    for (at, c) in said.char_indices() {
        let to = at + c.len_utf8();
        if is_solid(c) {
            let c = if chinese { simplified(c) } else { c };
            out.push(Unit { text: c.to_string(), from: at, to, apart });
            (open, apart) = (false, false);
        } else if c.is_alphanumeric() || "+×÷−=%".contains(c) {
            if !open {
                out.push(Unit { text: String::new(), from: at, to, apart });
            }
            let last = out.last_mut().expect("pushed");
            last.text.extend(c.to_lowercase());
            last.to = to;
            (open, apart) = (true, false);
        } else {
            (open, apart) = (false, true);
        }
    }
    out
}

impl Tongue {
    fn read(code: &'static str, text: &'static str) -> Result<Tongue, String> {
        let solid = matches!(code, "zh" | "ja" | "ko");
        let mut t = Tongue { code, solid, lists: HashMap::new(), words: Vec::new(), forms: HashMap::new(), first: HashSet::new(), steer: Vec::new(), says: Vec::new() };
        let mut sets: HashMap<&str, &str> = HashMap::new();
        let mut section = "";
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = s;
                continue;
            }
            let wrong = |what: &str| format!("line {}: {what}", n + 1);
            let (name, rest) = line.split_once(" = ").ok_or_else(|| wrong("no “ = ”"))?;
            let phrases = || rest.split(',').map(|p| t.plain(p)).filter(|p| !p.is_empty());
            let ways = || rest.split(';').map(|w| t.way(w, &sets)).collect::<Result<Vec<Way>, String>>().map_err(|e| wrong(&e));
            match section {
                "sets" => {
                    sets.insert(name, rest);
                }
                "lists" => {
                    let mut all: Vec<Vec<String>> = phrases().collect();
                    all.sort_by_key(|p| std::cmp::Reverse(p.len()));
                    t.lists.insert(name, all);
                }
                "words" => {
                    let all: Vec<Vec<String>> = phrases().collect();
                    t.words.extend(all.into_iter().map(|p| (p, name)));
                }
                "forms" => {
                    let all: Vec<String> = phrases().map(|p| p.concat()).collect();
                    t.forms.extend(all.into_iter().map(|f| (f, name.to_owned())));
                }
                "steer" => {
                    let control = control(name).ok_or_else(|| wrong("nothing that steers Mike"))?;
                    let ways = ways()?;
                    t.steer.push((control, ways));
                }
                "says" => {
                    let ways = ways()?;
                    if ways.iter().any(|w| w.iter().filter(|t| matches!(t, Token::Name)).count() != name.matches('*').count()) {
                        return Err(wrong("not as many names as the English has"));
                    }
                    t.says.push((name, ways));
                }
                _ => return Err(wrong("in no section")),
            }
        }
        t.words.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        // What names nothing before what does: “go to the trash” is a command.
        t.says.sort_by_key(|(english, _)| english.matches('*').count());
        // Ways are compared with what was said without its articles, so
        // they have none either, but where one is all there is (“le”).
        let articles: HashSet<String> = t.list("articles").iter().filter(|a| a.len() == 1).map(|a| a[0].clone()).collect();
        let bare = |phrase: &mut Vec<String>| {
            if !solid && phrase.iter().any(|w| !articles.contains(w)) {
                phrase.retain(|w| !articles.contains(w));
            }
        };
        let ways = t.says.iter_mut().flat_map(|(_, ways)| ways);
        // The longest first, so that a name begins after all of it: 再给你.
        ways.flatten().for_each(|token| {
            if let Token::Word { any, .. } = token {
                any.iter_mut().for_each(bare);
                any.sort_by_key(|a| std::cmp::Reverse(a.len()));
            }
        });
        t.lists.get_mut("wishes").into_iter().flatten().for_each(bare);
        let first = t.says.iter().flat_map(|(_, ways)| ways).filter_map(|w| w.first()).filter_map(|t| if let Token::Word { any, .. } = t { Some(any) } else { None });
        t.first = first.flatten().map(|a| a[0].clone()).collect();
        Ok(t)
    }

    fn units(&self, said: &str) -> Vec<Unit> {
        units(said, self.code == "zh")
    }

    fn plain(&self, phrase: &str) -> Vec<String> {
        self.units(phrase).into_iter().map(|u| u.text).collect()
    }

    fn way(&self, way: &str, sets: &HashMap<&str, &str>) -> Result<Way, String> {
        way.split_whitespace()
            .map(|token| {
                let (words, optional) = token.strip_suffix('?').map_or((token, false), |t| (t, true));
                if words == "*" {
                    return if optional { Err("a name that may be left out".to_owned()) } else { Ok(Token::Name) };
                }
                let mut any = Vec::new();
                for w in words.split('|') {
                    match w.strip_prefix('$') {
                        Some(set) => any.extend(sets.get(set).ok_or_else(|| format!("no set {set}"))?.split('|').map(|w| self.plain(&w.replace('_', " ")))),
                        None => any.push(self.plain(&w.replace('_', " "))),
                    }
                }
                if any.iter().any(Vec::is_empty) { Err(format!("nothing to say in {token}")) } else { Ok(Token::Word { any, optional }) }
            })
            .collect()
    }

    fn list(&self, name: &str) -> &[Vec<String>] {
        self.lists.get(name).map_or(&[], Vec::as_slice)
    }

    /// `u` without the phrases of `lists`: wherever they stand as words of
    /// their own, and, where words run together, at either end. Nothing is
    /// left out when nothing would be left.
    fn without(&self, u: &[Unit], lists: &[&str]) -> Vec<Unit> {
        let phrases: Vec<&Vec<String>> = lists.iter().flat_map(|l| self.list(l)).collect();
        let mut out: Vec<Unit> = Vec::new();
        let mut i = 0;
        'next: while i < u.len() {
            for p in &phrases {
                let n = p.len();
                let alone = || !self.solid || (u[i].apart && u.get(i + n).is_none_or(|next| next.apart));
                if is(&u[i..], p) && alone() {
                    i += n;
                    continue 'next;
                }
            }
            out.push(u[i].clone());
            i += 1;
        }
        // Never an article there: 이메일 begins with one. Nor half a word where
        // there are spaces: 자동 begins with 자.
        let ends: Vec<&Vec<String>> = lists.iter().filter(|l| **l != "articles").flat_map(|l| self.list(l)).collect();
        while !out.is_empty() && self.solid {
            let whole = |n: usize, out: &[Unit]| self.code != "ko" || out.get(n).is_none_or(|next| next.apart);
            if let Some(p) = ends.iter().find(|p| is(&out, p) && whole(p.len(), &out)) {
                out.drain(..p.len());
            } else if let Some(p) = ends.iter().find(|p| out.len() >= p.len() && is(&out[out.len() - p.len()..], p)) {
                out.truncate(out.len() - p.len());
            } else {
                break;
            }
        }
        if out.is_empty() { u.to_vec() } else { out }
    }

    /// `u` without the phrases of `lists` that it begins with. (In Korean a
    /// whole word: 안녕하세요 begins with a greeting.)
    fn after<'u>(&self, mut u: &'u [Unit], lists: &[&str]) -> &'u [Unit] {
        while let Some(p) = lists.iter().flat_map(|l| self.list(l)).find(|p| u.len() > p.len() && is(u, p) && (self.code != "ko" || u[p.len()].apart)) {
            u = &u[p.len()..];
        }
        u
    }

    fn begins(&self, u: &[Unit], list: &str) -> bool {
        self.list(list).iter().any(|p| is(u, p))
    }

    /// The first word of `list` in `u`.
    fn has(&self, u: &[Unit], list: &str) -> Option<String> {
        self.list(list).iter().find(|p| (0..u.len()).any(|i| is(&u[i..], p))).map(|p| self.join(p.iter().map(String::as_str)))
    }

    /// Units as one name: a space between words, none between characters.
    fn join<'a>(&self, units: impl Iterator<Item = &'a str>) -> String {
        let mut out = String::new();
        for u in units {
            let solid = |c: Option<char>| c.is_some_and(is_solid);
            if !out.is_empty() && !(solid(out.chars().last()) && solid(u.chars().next())) {
                out.push(' ');
            }
            out.push_str(u);
        }
        out
    }

    /// A name on the screen, as [`Tongue::english`] gives one that was said.
    pub fn key(&self, name: &str) -> String {
        let u = self.without(&self.units(name), &["articles"]);
        self.join(u.iter().map(|u| u.text.as_str()))
    }

    fn steers(&self, said: &str) -> Option<Control> {
        // (算了 ends in a word that is only polite elsewhere.)
        let all = self.units(said);
        let u = self.without(&all, &["polite"]);
        let bare = self.without(&u, &["articles"]);
        let fits = |ways: &[Way]| ways.iter().any(|w| [&all, &u, &bare].into_iter().any(|u| fit(w, u).is_some()));
        let control = self.steer.iter().find(|(_, ways)| fits(ways)).map(|(c, _)| *c)?;
        // “Ja?” and 是吗 want to know what is going on.
        let asked = asks(said) || (self.solid && self.list("asks").iter().any(|p| all.len() > p.len() && is(&all[all.len() - p.len()..], p)));
        (control != Control::Yes || !asked).then_some(control)
    }

    /// What `said` asks Mike to do, as English the fast path knows, the
    /// likelier first; empty for a question.
    pub fn english(&self, said: &str) -> Vec<Reading> {
        self.reads(said, &|_| true)
    }

    /// [`Self::english`], looking only for the sentences that begin as one of
    /// `all` in English: less work than looking for every command.
    pub fn told(&self, said: &str, all: &[&str]) -> Vec<String> {
        // (Not what it makes of a name alone.)
        self.reads(said, &|e| all.iter().any(|a| e.starts_with(a))).into_iter().filter(|r| !r.bare).map(|r| r.english).collect()
    }

    fn reads(&self, said: &str, wanted: &dyn Fn(&str) -> bool) -> Vec<Reading> {
        if self.solid != said.contains(is_solid) {
            return Vec::new();
        }
        let units = self.units(said);
        let all = self.after(&units, &["polite", "greetings"]);
        let polite = self.has(&units, "asks").is_some();
        // (“Est-ce que tu peux …” starts like a question.)
        if (asks(said) && !polite) || (self.begins(all, "question") && !self.begins(all, "asks")) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let full = self.without(all, &["polite", "asks"]);
        let u = self.without(&full, &["articles"]);
        let (u, wish) = match self.list("wishes").iter().find(|p| u.len() > p.len() && is(&u, p)) {
            Some(p) => (u[p.len()..].to_vec(), "i want to "),
            None => (u, ""),
        };
        let mut heard = vec![u.clone()];
        // What ends a sentence is no article: “Füg das ein”.
        if let Some(last) = full.last().filter(|l| u.last() != Some(l)) {
            heard.push(u.iter().chain([last]).cloned().collect());
        }
        for i in 0..heard.len() {
            let usual: Vec<Unit> = heard[i].iter().map(|u| self.usual(u)).collect();
            if usual != heard[i] {
                heard.push(usual);
            }
        }
        for i in 0..heard.len() {
            let less = self.leaving_out(&heard[i], "fillers");
            if !less.is_empty() && !heard.contains(&less) {
                heard.push(less);
            }
        }
        // The commands with no name in them first: “Suchen und ersetzen” is
        // one, not a search for what follows.
        for u in &heard {
            for (english, ways) in self.says.iter().filter(|(e, _)| !e.contains('*') && wanted(e)) {
                if ways.iter().any(|w| fit(w, u).is_some()) {
                    push(&mut out, format!("{wish}{english}"), &None, false);
                }
            }
            // (All that was heard says more than a part of it: 再给十分钟 is
            // ten minutes more.)
            if !out.is_empty() {
                return out;
            }
        }
        // What is typed or searched for keeps every word, as it was said.
        let spoken = self.after(all, &["asks", "polite"]);
        for (english, ways) in self.says.iter().filter(|(e, _)| verbatim(e) && wanted(e)) {
            // Where the verb ends it, what is polite after the verb isn't typed.
            let of = |w: &Way| if matches!(w.last(), Some(Token::Name)) { spoken } else { full.as_slice() };
            let Some((of, names)) = ways.iter().find_map(|w| Some((of(w), fit(w, of(w))?))) else { continue };
            let u = &of[names[0].0..names[0].1];
            let two = (1..u.len()).any(|i| self.begins(&u[i..], "and") && (i + 1..u.len().min(i + 5)).any(|j| self.starts(&u[j..])));
            let composed = self.has(&u[..u.len().min(if self.solid { 12 } else { 5 })], "composed").is_some();
            if two || self.begins(u, "into") || (*english == "type *" && composed) {
                return Vec::new();
            }
            out.push(Reading { english: english.replace('*', raw(said, u, true)), joined: None, bare: false });
            return out;
        }
        let joined = self.has(&u, "and");
        for (u, english, ways) in heard.iter().flat_map(|u| self.says.iter().map(move |(e, w)| (u, *e, w))).filter(|(_, e, _)| e.contains('*') && !verbatim(e) && !points(e) && wanted(e)) {
            for names in ways.iter().filter_map(|w| fit(w, u)) {
                // (Two names are joined by a word of their own.)
                let joined = joined.clone().filter(|_| names.len() < 2);
                for name in [Tongue::as_said, Tongue::as_known, Tongue::in_english] {
                    let mut line = String::from(wish);
                    let mut parts = english.split('*');
                    line.push_str(parts.next().unwrap_or_default());
                    for ((from, to), part) in names.iter().zip(parts) {
                        line.push_str(&name(self, said, &u[*from..*to]));
                        line.push_str(part);
                    }
                    push(&mut out, line, &joined, false);
                }
            }
        }
        // A name alone: “Speichern”, “sieben”.
        for name in [Tongue::as_said, Tongue::as_known, Tongue::in_english] {
            push(&mut out, format!("{wish}{}", name(self, said, &u)), &joined, true);
        }
        out
    }

    /// The name of what `said` asks to be shown, and whether it can only be
    /// a thing on the screen (“Zeig mir, wo … ist”).
    pub fn pointed(&self, said: &str) -> Vec<(String, bool)> {
        let u = self.without(&self.units(said), &["polite", "asks", "articles"]);
        let mut out: Vec<(String, bool)> = Vec::new();
        for (english, ways) in self.says.iter().filter(|(e, _)| points(e)) {
            for names in ways.iter().filter_map(|w| fit(w, &u)) {
                for name in [Tongue::as_said, Tongue::as_known, Tongue::in_english] {
                    let name = name(self, said, &u[names[0].0..names[0].1]);
                    if !out.iter().any(|(n, _)| *n == name) {
                        out.push((name, english.starts_with("show")));
                    }
                }
            }
        }
        out
    }

    /// `u` in the form the ways use: “stampi” as “stampa”, and “imprímelo”
    /// without the pronoun it ends in, and the accent that came with that.
    fn usual(&self, u: &Unit) -> Unit {
        let form = |w: &str| self.forms.get(w).cloned();
        let bare = |w: &str| w.chars().map(|c| "áéíóú".chars().zip("aeiou".chars()).find(|(a, _)| *a == c).map_or(c, |(_, b)| b)).collect::<String>();
        let ends = || {
            self.list("endings").iter().filter_map(|e| u.text.strip_suffix(e[0].as_str())).filter(|w| w.len() > 1).find_map(|w| {
                // (Italian's “stamparlo” is “stampare lo”.)
                [w.to_owned(), bare(w), format!("{w}e")].into_iter().find_map(|w| if self.first.contains(&w) { Some(w) } else { form(&w) })
            })
        };
        Unit { text: form(&u.text).or_else(ends).unwrap_or_else(|| u.text.clone()), ..u.clone() }
    }

    /// `u` without any of the phrases of `list`, wherever they are.
    fn leaving_out(&self, u: &[Unit], list: &str) -> Vec<Unit> {
        let (mut out, mut i) = (Vec::new(), 0);
        while i < u.len() {
            match self.list(list).iter().find(|p| is(&u[i..], p)) {
                Some(p) => i += p.len(),
                None => {
                    out.push(u[i].clone());
                    i += 1;
                }
            }
        }
        out
    }

    /// Whether a way to say a command starts here.
    fn starts(&self, u: &[Unit]) -> bool {
        self.says.iter().flat_map(|(_, ways)| ways).any(|w| matches!(w.first(), Some(Token::Word { any, optional: false }) if any.iter().any(|a| is(u, a))))
    }

    /// A name as it was said.
    fn as_said(&self, said: &str, u: &[Unit]) -> String {
        raw(said, u, false).to_owned()
    }

    /// The same without articles, as [`Tongue::key`] has names.
    fn as_known(&self, _: &str, u: &[Unit]) -> String {
        self.join(u.iter().map(|u| u.text.as_str()))
    }

    /// The same with the words Mike has an English word for in English
    /// (“Rechner Fenster” is “calculator window”). A word of one character
    /// counts only where all of it is such words: 七加八 is, 一下 isn't.
    fn in_english(&self, _: &str, u: &[Unit]) -> String {
        let known = |i: usize, short: bool| self.words.iter().find(|(p, _)| (short || !self.solid || p.len() > 1) && is(&u[i..], p));
        let mut at = 0;
        while let Some((p, _)) = known(at, true) {
            at += p.len();
        }
        let short = at == u.len();
        let mut out: Vec<String> = Vec::new();
        let mut i = 0;
        let mut last = false;
        while i < u.len() {
            match known(i, short) {
                Some((p, english)) => {
                    out.push((*english).to_owned());
                    i += p.len();
                    last = false;
                }
                None => {
                    let c = &u[i].text;
                    match out.last_mut().filter(|_| last && self.solid) {
                        Some(o) => *o = self.join([o.as_str(), c.as_str()].into_iter()),
                        None => out.push(c.clone()),
                    }
                    i += 1;
                    last = true;
                }
            }
        }
        out.join(" ")
    }

    /// Whether `word` starts a call for Mike: “hallo”, 嘿.
    pub fn greets(&self, word: &str) -> bool {
        self.list("greetings").iter().any(|p| p.concat() == word)
    }

    /// Where the greeting ends that `text` begins with, in a language whose
    /// words run together.
    pub fn greeting(&self, text: &str) -> Option<usize> {
        self.list("greetings").iter().filter(|_| self.solid).find(|p| text.starts_with(&p.concat())).map(|p| p.concat().len())
    }

    /// The English the file has ways for.
    pub fn known(&self) -> Vec<&'static str> {
        self.says.iter().map(|(e, _)| *e).collect()
    }
}

fn push(out: &mut Vec<Reading>, english: String, joined: &Option<String>, bare: bool) {
    if !out.iter().any(|r| r.english == english) {
        out.push(Reading { english, joined: joined.clone(), bare });
    }
}

/// What `name` is in English, by the words Mike has for things in the
/// languages the person speaks: “Rechner” is a calculator.
pub fn word(name: &str) -> impl Iterator<Item = &'static str> + '_ {
    spoken().flat_map(move |t| t.words.iter().filter(move |(p, _)| t.join(p.iter().map(String::as_str)) == name).map(|(_, english)| *english))
}

/// The other way: the words for `english` in the languages the person speaks.
pub fn words_for(english: &str) -> impl Iterator<Item = String> + '_ {
    spoken().flat_map(move |t| t.words.iter().filter(move |(_, e)| *e == english).map(|(p, _)| t.join(p.iter().map(String::as_str))))
}

/// Whether `english` takes words as they were said.
fn verbatim(english: &str) -> bool {
    matches!(english, "type *" | "search for *")
}

/// Whether `english` asks where something is.
fn points(english: &str) -> bool {
    matches!(english, "where is *" | "show me where * is")
}

fn asks(said: &str) -> bool {
    said.trim_end().ends_with(['?', '？'])
}

/// The words of `u` as they were said; with `whole`, with what follows them
/// to the end (a mark, a word that is only polite elsewhere).
fn raw<'s>(said: &'s str, u: &[Unit], whole: bool) -> &'s str {
    let (Some(first), Some(last)) = (u.first(), u.last()) else { return "" };
    let end = if whole && said[last.to..].chars().all(|c| !c.is_alphanumeric()) { said.len() } else { last.to };
    // (The full stop that ends a sentence is taken off with the English one.)
    let text = said[first.from..end].trim_end();
    text.strip_suffix(['。', '？']).unwrap_or(text)
}

fn is(u: &[Unit], phrase: &[String]) -> bool {
    u.len() >= phrase.len() && !phrase.is_empty() && u.iter().zip(phrase).all(|(u, p)| u.text == *p)
}

/// The names in `u`, by where they begin and end, when `way` fits all of it.
/// A name is as short as it can be.
fn fit(way: &[Token], u: &[Unit]) -> Option<Vec<(usize, usize)>> {
    fn go(way: &[Token], u: &[Unit], at: usize, names: &mut Vec<(usize, usize)>) -> bool {
        let Some((token, rest)) = way.split_first() else { return at == u.len() };
        match token {
            Token::Name => (at + 1..=u.len()).any(|end| {
                names.push((at, end));
                let fits = go(rest, u, end, names);
                if !fits {
                    names.pop();
                }
                fits
            }),
            Token::Word { any, optional } => any.iter().any(|a| is(&u[at..], a) && go(rest, u, at + a.len(), names)) || (*optional && go(rest, u, at, names)),
        }
    }
    let mut names = Vec::new();
    go(way, u, 0, &mut names).then_some(names)
}

fn control(name: &str) -> Option<Control> {
    Some(match name {
        "stop" => Control::Stop,
        "stop all" => Control::StopAll,
        "pause" => Control::Pause,
        "resume" => Control::Resume,
        "yes" => Control::Yes,
        "no" => Control::No,
        "accept" => Control::Accept,
        "another" => Control::Another,
        "undo" => Control::Undo,
        "start over" => Control::StartOver,
        "private" => Control::Private,
        "clear" => Control::Clear,
        "read out" => Control::ReadOut,
        "read rest" => Control::ReadRest,
        "show rest" => Control::ShowRest,
        "give control" => Control::GiveMe,
        "take control back" => Control::TakeBack,
        "listen to name" => Control::Listen(ListenTo::Name),
        "listen to anything" => Control::Listen(ListenTo::Anything),
        "listen to key" => Control::Listen(ListenTo::Key),
        _ => return None,
    })
}

/// Olo's labels in one language, both ways, as the fast path compares names.
#[derive(Debug, Default)]
struct Labels {
    english: HashMap<String, Vec<String>>,
    theirs: HashMap<String, Vec<String>>,
}

/// Longer ones are sentences.
const MOST_WORDS: usize = 6;

impl Labels {
    /// A catalog of Olo's: blocks apart by an empty line, the English and
    /// then the translation.
    fn read(text: &str, code: &str) -> Labels {
        let tongue = all().iter().find(|t| LANGUAGES.iter().any(|(c, _, olo)| *c == t.code && olo.contains(&code)));
        let mut labels = Labels::default();
        for block in text.split("\n\n") {
            let mut lines = block.lines().filter(|l| !l.is_empty() && !l.starts_with('#'));
            let (Some(english), Some(theirs), None) = (lines.next(), lines.next(), lines.next()) else { continue };
            if english.split(' ').count() > MOST_WORDS || english.ends_with(['.', '?', ':']) || english.contains(['{', '\\']) {
                continue;
            }
            let e = crate::fast::key(english);
            let mut names = vec![crate::fast::key(theirs)];
            names.extend(tongue.map(|t| crate::fast::key(&t.key(theirs))));
            names.dedup();
            // (“Vet!” is Dutch for Bold, and said to someone “cool!”.)
            for t in names.into_iter().filter(|t| !t.is_empty() && !e.is_empty() && t != "vet") {
                let add = |to: &mut Vec<String>, x: &str| {
                    if !to.iter().any(|o| o == x) {
                        to.push(x.to_owned());
                    }
                };
                add(labels.english.entry(t.clone()).or_default(), &e);
                add(labels.theirs.entry(e.clone()).or_default(), &t);
            }
        }
        labels
    }
}

/// Olo's labels in the languages the person speaks and in Olo's own.
fn labels() -> Vec<&'static Labels> {
    static READ: Mutex<Vec<(String, &'static Labels)>> = Mutex::new(Vec::new());
    let mut codes: Vec<String> = LANGUAGES.iter().filter(|(c, _, _)| speaks(c)).flat_map(|(_, _, olo)| olo.iter().map(|o| (*o).to_owned())).collect();
    let olo = olos();
    if !olo.is_empty() && !codes.contains(&olo) {
        codes.push(olo);
    }
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    codes
        .into_iter()
        .map(|code| match read.iter().find(|(c, _)| *c == code) {
            Some((_, l)) => *l,
            None => {
                let l: &'static Labels = Box::leak(Box::new(catalog(&code).map_or_else(Labels::default, |t| Labels::read(&t, &code))));
                read.push((code, l));
                l
            }
        })
        .collect()
}

/// The language Olo is in, as its catalogs name it; empty for English.
pub fn olos() -> String {
    static OLO: OnceLock<String> = OnceLock::new();
    OLO.get_or_init(|| {
        if let Some(code) = std::env::var("OLO_LANGUAGE").ok().filter(|c| !c.is_empty()) {
            return code;
        }
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
        let read = || serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(config.join("olo/app_server.json")).ok()?).ok()?.get("language")?.as_str().map(str::to_owned);
        read().unwrap_or_default()
    })
    .clone()
}

/// Olo's catalog for `code`, from its data. In a test, a few labels.
fn catalog(code: &str) -> Option<String> {
    if cfg!(test) {
        return std::fs::read_to_string(format!("{}/tests/fixtures/words/{code}.txt", env!("CARGO_MANIFEST_DIR"))).ok();
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    let dirs = std::env::var_os("OLO_DATA").map(PathBuf::from).into_iter().chain([data.join("olo"), "/usr/local/share/olo".into(), "/usr/share/olo".into()]);
    dirs.map(|d| d.join("words").join(format!("{code}.txt"))).find_map(|p| std::fs::read_to_string(p).ok())
}

/// Reads the catalogs that will be wanted, before the first command.
pub fn warm() {
    labels();
}

/// Olo's label `name` (as the fast path has names), and the English it may
/// be the translation of.
pub fn in_english(name: &str) -> Vec<String> {
    let mut out = vec![name.to_owned()];
    // One that is English itself (“Archive” is French for Archive too).
    let labels = labels();
    if !labels.iter().any(|l| l.theirs.contains_key(name)) {
        labels.iter().for_each(|l| add(&mut out, l.english.get(name)));
    }
    out
}

/// What Olo's label `name` is called in English and in the languages the
/// person speaks, but for `name` itself.
pub fn also_called(name: &str) -> Vec<String> {
    let mut out = in_english(name);
    let labels = labels();
    for e in out.clone() {
        labels.iter().for_each(|l| add(&mut out, l.theirs.get(&e)));
    }
    out.remove(0);
    out
}

fn add(to: &mut Vec<String>, all: Option<&Vec<String>>) {
    for x in all.into_iter().flatten() {
        if !to.contains(x) {
            to.push(x.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_sentence_is_told_from_a_whole_one() {
        let half = [
            "Open the",
            "Open the.",
            "Write an email to",
            "I would like you to...",
            "Make a list with,",
            "Put in my calendar that I",
            "Find a, uh",
            "Open de",
            "Schrijf een mail naar",
            "Ik wil graag dat je",
            "Zet in mijn agenda dat ik…",
            "Maak een lijstje met",
            "Zoek het op en",
            "Öffne den",
            "Schreib eine Mail an meinen",
            "Ouvre la fenêtre et le",
            "Écris un mail à",
            "Abre el",
            "Busca un hotel en",
            "Apri il",
            "Scrivi una mail a",
            "Abre o",
            "Escreve um e-mail para",
            "打开文件和",
            "ファイルを",
            "파일을",
        ];
        let whole = [
            "Open the settings.",
            "Turn it on.",
            "Zoom in.",
            "Log in.",
            "Undo that.",
            "Do that.",
            "What can you do",
            "What is this for?",
            "Press Control A.",
            "Stop.",
            "Yes.",
            "Scroll down",
            "DeskCalc",
            "Doe dat.",
            "Verwijder het.",
            "Zet het licht aan.",
            "Werk het bij.",
            "Lees de mail voor.",
            "Sluit deze.",
            "Zet het geluid uit.",
            "Log in.",
            "Ga door.",
            "Lösche das.",
            "Schalte das Licht ein.",
            "Mach das Fenster zu.",
            "Coupe le son.",
            "Ferme-la.",
            "Ouvre-le.",
            "Para.",
            "Ciérralo.",
            "Scorri in su.",
            "Apaga isso.",
            "删除这个",
            "保存して",
            "저장해",
        ];
        let wrong: Vec<_> = half.iter().filter(|s| !leaves_open(s)).chain(whole.iter().filter(|s| leaves_open(s))).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    /// Every file says the same commands, each in English that the fast path
    /// or the limits know (`fast::tests` tries them).
    /// Mike's own sentences in each language, by themselves: most are told
    /// right, and hardly any for another language. (What can't be told is
    /// taken for the one the person spoke last.)
    #[test]
    fn mikes_own_sentences_are_told_apart() {
        let (mut all, mut right, mut wrong) = (0, 0, Vec::new());
        for line in include_str!("../data/replies.txt").lines() {
            let Some((code, said)) = line.strip_prefix("> ").map(|s| ("en", s)).or_else(|| line.split_once(": ")) else { continue };
            let code = code.trim_end_matches("-BR");
            if !["en", "nl", "de", "fr", "es", "it", "pt"].contains(&code) || said.split(' ').count() < 4 {
                continue;
            }
            all += 1;
            match language_of(&said.replace("{}", "3")) {
                Some(told) if told == code => right += 1,
                Some(told) => wrong.push(format!("{code} as {told}: {said}")),
                None => {}
            }
        }
        assert!(all > 800 && right * 100 > all * 85 && wrong.len() * 100 < all, "{right} of {all}, and {wrong:#?}");
    }

    #[test]
    fn every_language_has_every_command() {
        let known = |t: &Tongue| {
            let mut k: Vec<&str> = t.known().into_iter().filter(|e| !e.ends_with("use * for *")).collect();
            k.sort_unstable();
            k
        };
        let first = known(&all()[0]);
        for t in all() {
            assert_eq!(known(t), first, "{}", t.code);
            assert_eq!(t.steer.len(), all()[0].steer.len(), "{}", t.code);
        }
    }

    /// Stop, no and yes, as said in each language; and what must not be
    /// taken for one: a command for the screen, a question, a yes with a no.
    #[test]
    fn each_language_steers() {
        use Control::*;
        for (said, means) in [
            ("Stopp!", Some(Stop)),
            ("Hör auf.", Some(Stop)),
            ("Ja, bitte.", Some(Yes)),
            ("Nein, danke.", Some(No)),
            ("Ja?", None),
            ("Stopp die Aufnahme.", None),
            ("Arrête !", Some(Stop)),
            ("Oui, vas-y.", Some(Yes)),
            ("Non, merci.", Some(No)),
            ("Para.", Some(Stop)),
            ("Sí, por favor.", Some(Yes)),
            ("No.", Some(No)),
            ("Fermati.", Some(Stop)),
            ("Sì.", Some(Yes)),
            ("Pare!", Some(Stop)),
            ("Sim.", Some(Yes)),
            ("Não.", Some(No)),
            ("停！", Some(Stop)),
            ("全部停止。", Some(StopAll)),
            ("算了。", Some(Stop)),
            ("好的。", Some(Yes)),
            ("是吗？", None),
            ("好吗", None),
            ("不要。", Some(No)),
            ("不好。", Some(No)),
            ("止めて。", Some(Stop)),
            ("はい、お願いします。", Some(Yes)),
            ("いいえ。", Some(No)),
            ("録音を止めて。", None),
            ("멈춰!", Some(Stop)),
            ("네.", Some(Yes)),
            ("네?", None),
            ("아니요.", Some(No)),
            ("하지 마.", Some(No)),
            ("Mach das rückgängig.", Some(Undo)),
            ("Annule ça.", Some(Undo)),
            ("Annule.", Some(Stop)),
            ("Deshaz eso.", Some(Undo)),
            ("Annulla quello che hai fatto.", Some(Undo)),
            ("Desfaz isso.", Some(Undo)),
            ("元に戻して。", Some(Undo)),
        ] {
            assert_eq!(steer(said), means, "{said}");
        }
        assert!(may_stop("Hör") && may_stop("止") && !may_stop("Öffne"));
    }

    /// The answer to a question that waits: a plain yes, also with what
    /// follows it, and never a yes that a no comes after.
    #[test]
    fn each_language_answers() {
        use crate::ask::answer;
        for (said, yes) in [
            ("Ja, mach das.", Some(true)),
            ("Ja, aber nicht jetzt.", None),
            ("Oui, bien sûr.", Some(true)),
            ("好的，可以。", Some(true)),
            ("はい、どうぞ。", Some(true)),
            ("네, 그래.", Some(true)),
            ("Nein.", Some(false)),
        ] {
            assert_eq!(answer(said), yes, "{said}");
        }
    }

    /// Olo's own labels, both ways, from its catalogs.
    #[test]
    fn labels_have_their_other_names() {
        let german = also_called("save as");
        assert!(german.iter().any(|n| n == "sichern unter"), "{german:?}");
        assert_eq!(in_english("sichern unter").get(1).map(String::as_str), Some("save as"));
    }

    #[test]
    fn the_language_shows() {
        for (text, code) in [
            ("The report is on your desktop.", Some("en")),
            ("Het verslag staat op je bureaublad.", Some("nl")),
            ("Der Bericht liegt auf deinem Schreibtisch.", Some("de")),
            ("Le rapport est sur ton bureau.", Some("fr")),
            ("El informe está en tu escritorio.", Some("es")),
            ("Il rapporto è sulla tua scrivania.", Some("it")),
            ("O relatório está na sua área de trabalho.", Some("pt")),
            ("报告在桌面上。", Some("zh")),
            ("レポートはデスクトップにあります。", Some("ja")),
            ("보고서는 바탕화면에 있습니다.", Some("ko")),
            ("42", None),
            ("Hoeveel is 12 keer 8?", Some("nl")),
            ("De reis kost €1.249 per persoon, inclusief ontbijt.", Some("nl")),
            ("Give it another ten minutes.", Some("en")),
            ("Open the door, then.", Some("en")),
        ] {
            assert_eq!(language_of(text), code, "{text}");
        }
    }

    /// “Nee” that was heard as “No” doesn't turn Mike's Dutch into English;
    /// more words than that do.
    #[test]
    fn a_yes_or_a_no_alone_changes_no_language() {
        for said in ["No.", "Yes.", "Yeah.", "Nee.", "Ja!", "Mike, no.", "Nein.", "Oui.", "Sí."] {
            assert_eq!(goes_on_in(said), None, "{said}");
        }
        // (Told by what they say to Mike, unless that is so in two languages.)
        for (said, code) in [("Dammi il controllo.", Some("it")), ("Me dá o controle.", Some("pt")), ("Stop.", None), ("Continua.", None)] {
            assert_eq!(goes_on_in(said), code, "{said}");
        }
        for (said, code) in [("No, the other one.", "en"), ("Nee, die andere.", "nl"), ("Zoek het rapport.", "nl"), ("はい", "ja")] {
            assert_eq!(goes_on_in(said), Some(code), "{said}");
        }
    }
}
