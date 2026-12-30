//! A job's limits, as the person sets them in words: “take twenty minutes
//! for this”, “you can spend a dollar”, “geef het nog tien minuten”. Read
//! here and not by a model, so nothing a model reads (a web page, a mail)
//! can raise them.

use crate::worker::Limits;

/// What was said about a job's limits.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Said {
    pub minutes: Option<f64>,
    pub dollars: Option<f64>,
    pub calls: Option<f64>,
    /// On top of what it has (“another ten minutes”).
    pub more: bool,
}

/// Words that let a job take or spend something. One must be there: “five
/// minutes” alone may answer a question.
const LETS: &[&str] = &["take", "spend", "use", "give", "may", "can", "run", "work", "another", "extra", "more", "longer", "mag", "kan", "neem", "gebruik", "geef", "besteed", "uitgeven", "nog", "langer"];
const MORE: &[&str] = &["another", "extra", "more", "longer", "nog", "langer", "erbij"];
/// Words that change nothing in such a sentence. With any other word in it
/// (“wait five minutes”, “a five minute video”) it is about something else.
const BESIDE: &[&str] = &[
    "you", "it", "this", "that", "job", "the", "to", "up", "at", "most", "for", "on", "in", "with", "all", "if", "need", "needed", "be", "please", "okay", "ok", "yes", "go", "a", "an", "and", "of", "maximum", "about", "one",
    "je", "het", "er", "deze", "dit", "dat", "klus", "taak", "de", "tot", "maximaal", "hoogstens", "over", "doen", "aan", "voor", "hier", "hiervoor", "daarvoor", "in", "totaal", "als", "nodig", "is", "en", "ja", "ga", "door", "een", "alsjeblieft",
];
/// Who else may be spoken of: “she can spend a dollar” sets no limit.
const OTHERS: &[&str] = &["i", "we", "they", "he", "she", "to", "can", "could", "should", "would", "will", "may", "ik", "wij", "ze", "zij", "hij", "wil", "zal", "kan", "mag"];
/// Where a sentence about limits can begin inside a longer one.
const BEGINS: &[&str] = &["take", "spend", "use", "you", "give", "neem", "gebruik", "besteed", "je", "geef"];

const NUMBERS: &[(&str, f64)] = &[
    ("one", 1.0), ("two", 2.0), ("three", 3.0), ("four", 4.0), ("five", 5.0), ("six", 6.0), ("seven", 7.0), ("eight", 8.0), ("nine", 9.0), ("ten", 10.0), ("twelve", 12.0), ("fifteen", 15.0), ("twenty", 20.0),
    ("twenty-five", 25.0), ("thirty", 30.0), ("forty", 40.0), ("forty-five", 45.0), ("fifty", 50.0), ("sixty", 60.0), ("ninety", 90.0), ("hundred", 100.0),
    ("één", 1.0), ("een", 1.0), ("twee", 2.0), ("drie", 3.0), ("vier", 4.0), ("vijf", 5.0), ("zes", 6.0), ("zeven", 7.0), ("acht", 8.0), ("negen", 9.0), ("tien", 10.0), ("twaalf", 12.0), ("vijftien", 15.0), ("twintig", 20.0),
    ("vijfentwintig", 25.0), ("dertig", 30.0), ("veertig", 40.0), ("vijfenveertig", 45.0), ("vijftig", 50.0), ("zestig", 60.0), ("negentig", 90.0), ("honderd", 100.0),
    ("a", 1.0), ("an", 1.0),
];

#[derive(Clone, Copy)]
enum Unit {
    Minutes(f64),
    Dollars(f64),
    Calls,
}

fn unit(word: &str) -> Option<Unit> {
    Some(match word {
        "minute" | "minutes" | "min" | "minuut" | "minuten" => Unit::Minutes(1.0),
        "hour" | "hours" | "uur" => Unit::Minutes(60.0),
        "dollar" | "dollars" | "euro" | "euros" | "euro's" => Unit::Dollars(1.0),
        "cent" | "cents" => Unit::Dollars(0.01),
        "calls" | "steps" | "stappen" => Unit::Calls,
        _ => return None,
    })
}

fn number(word: &str) -> Option<f64> {
    NUMBERS.iter().find(|(w, _)| *w == word).map(|(_, n)| *n).or_else(|| word.replace(',', ".").parse().ok()).filter(|n| *n > 0.0)
}

/// Words in small letters, without the marks between them.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split_whitespace().map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || "$€".contains(c))).to_owned()).filter(|w| !w.is_empty()).collect()
}

/// What the whole of `said` says about a job's limits, when that is all it
/// is about.
pub fn whole(said: &str) -> Option<Said> {
    read(&words(said)).or_else(|| elsewhere(said))
}

/// The same in another language the person speaks: “nimm dir zwanzig
/// Minuten dafür” is “take 20 minutes” there ([`crate::tongue`]).
fn elsewhere(said: &str) -> Option<Said> {
    crate::tongue::spoken().flat_map(|t| t.english(said)).find_map(|r| read(&words(&r.english)))
}

/// The same, in a request that also says what to do: “find the best one,
/// and take up to twenty minutes”.
pub fn within(said: &str) -> Option<Said> {
    // “1.50” keeps its point, “… me. Take …” doesn't.
    said.split([';', '!', '?', '。', '，', '、']).flat_map(|p| p.split(". ")).flat_map(|p| p.split(", ")).find_map(|part| {
        let all = words(part);
        whole(part).or_else(|| (1..all.len()).filter(|i| BEGINS.contains(&all[*i].as_str()) && !OTHERS.contains(&all[i - 1].as_str())).find_map(|i| read(&all[i..])))
    })
}

fn read(all: &[String]) -> Option<Said> {
    let mut said = Said::default();
    // “Ten more minutes” is “more ten minutes”.
    let mut all = all.to_vec();
    for i in 1..all.len().saturating_sub(1) {
        if MORE.contains(&all[i].as_str()) && number(&all[i - 1]).is_some() && unit(&all[i + 1]).is_some() {
            all.swap(i - 1, i);
        }
    }
    let (mut lets, mut i) = (false, 0);
    while i < all.len() {
        if let Some((n, u, used)) = amount(&all[i..]) {
            let slot = match u {
                Unit::Minutes(_) => &mut said.minutes,
                Unit::Dollars(_) => &mut said.dollars,
                Unit::Calls => &mut said.calls,
            };
            *slot = Some(slot.unwrap_or(0.0) + n);
            i += used;
            continue;
        }
        let w = all[i].as_str();
        lets |= LETS.contains(&w);
        said.more |= MORE.contains(&w);
        if !LETS.contains(&w) && !MORE.contains(&w) && !BESIDE.contains(&w) {
            return None;
        }
        i += 1;
    }
    (lets && (said.minutes, said.dollars, said.calls) != (None, None, None)).then_some(said)
}

/// An amount at the start of `w`, in minutes, dollars or calls, and how
/// many words it takes.
fn amount(w: &[String]) -> Option<(f64, Unit, usize)> {
    let at = |i: usize| w.get(i).map_or("", String::as_str);
    let sized = |n: f64, u: Unit, used: usize| {
        let size = match u {
            Unit::Minutes(s) | Unit::Dollars(s) => s,
            Unit::Calls => 1.0,
        };
        Some((n * size, u, used))
    };
    // “$1.50”
    if let Some(n) = at(0).strip_prefix(['$', '€']) {
        return sized(number(n)?, Unit::Dollars(1.0), 1);
    }
    // “half an hour”, “een half uur”, “a quarter of an hour”, “een kwartier”
    let skip = usize::from(matches!(at(0), "a" | "an" | "een"));
    let half = matches!((at(skip), at(skip + 1), at(skip + 2)), ("half", "an" | "a", "hour" | "dollar"));
    if half {
        return sized(0.5, unit(at(skip + 2))?, skip + 3);
    }
    match (at(skip), at(skip + 1)) {
        ("half", "hour" | "uur" | "dollar" | "euro") => return sized(0.5, unit(at(skip + 1))?, skip + 2),
        ("halfuur", _) => return sized(0.5, Unit::Minutes(60.0), skip + 1),
        ("kwartier", _) => return sized(15.0, Unit::Minutes(1.0), skip + 1),
        ("anderhalf", "uur") => return sized(1.5, Unit::Minutes(60.0), skip + 2),
        ("quarter", "of") if at(skip + 3) == "hour" => return sized(15.0, Unit::Minutes(1.0), skip + 4),
        _ => {}
    }
    let n = number(at(0))?;
    // “a hundred calls”
    if n == 1.0 && matches!(at(1), "hundred" | "honderd") {
        return sized(100.0, unit(at(2))?, 3);
    }
    let u = unit(at(1))?;
    // “an hour and a half”
    if at(2) == "and" && at(3) == "a" && at(4) == "half" {
        return sized(n + 0.5, u, 5);
    }
    sized(n, u, 2)
}

impl Said {
    /// `now` with what was said. The model calls go up with the time and
    /// the money, as no one thinks of those. A day's time at most; the
    /// day's and the month's budget hold as ever.
    pub fn apply(&self, now: Limits) -> Limits {
        let set = |said: Option<f64>, old: f64| said.map_or(old, |n| if self.more { old + n } else { n });
        let minutes = set(self.minutes, now.seconds as f64 / 60.0).clamp(1.0, 24.0 * 60.0);
        let dollars = set(self.dollars, now.dollars).max(0.01);
        let grew = (minutes * 60.0 / now.seconds.max(1) as f64).max(dollars / now.dollars.max(0.01)).max(1.0);
        let calls = if self.calls.is_some() { set(self.calls, f64::from(now.calls)) } else { (f64::from(now.calls) * grew).round() };
        Limits { seconds: (minutes * 60.0).round() as u64, dollars, calls: calls.clamp(1.0, 1000.0) as u32, ..now }
    }
}

/// `l` for the person: “20 minutes and $0.50”.
pub fn told(l: &Limits) -> String {
    let minutes = l.seconds / 60;
    if minutes == 1 { format!("{minutes} minute and ${:.2}", l.dollars) } else { format!("{minutes} minutes and ${:.2}", l.dollars) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(minutes: Option<f64>, dollars: Option<f64>, more: bool) -> Option<Said> {
        Some(Said { minutes, dollars, more, calls: None })
    }

    /// The ways a person says it, in English and Dutch, as the speech model
    /// writes them; and sentences about minutes and money that aren't it.
    #[test]
    fn reads_what_a_job_may_take() {
        for (words, means) in [
            ("Take twenty minutes for this.", said(Some(20.0), None, false)),
            ("You can take up to 20 minutes.", said(Some(20.0), None, false)),
            ("Give it another ten minutes.", said(Some(10.0), None, true)),
            ("Ten more minutes.", said(Some(10.0), None, true)),
            ("You may spend a dollar on this.", said(None, Some(1.0), false)),
            ("Spend at most $1.50.", said(None, Some(1.5), false)),
            ("Use fifty cents and half an hour.", said(Some(30.0), Some(0.5), false)),
            ("Take an hour and a half.", said(Some(90.0), None, false)),
            ("Neem hier een kwartier voor.", said(Some(15.0), None, false)),
            ("Je mag een half uur doen over dit.", said(Some(30.0), None, false)),
            ("Geef het nog tien minuten.", said(Some(10.0), None, true)),
            ("Je mag twee euro uitgeven.", said(None, Some(2.0), false)),
            ("Nimm dir zwanzig Minuten dafür.", said(Some(20.0), None, false)),
            ("Prends vingt minutes.", said(Some(20.0), None, false)),
            ("Tómate 20 minutos.", said(Some(20.0), None, false)),
            ("Prenditi venti minuti.", said(Some(20.0), None, false)),
            ("Leva vinte minutos.", said(Some(20.0), None, false)),
            ("用二十分钟做这个。", said(Some(20.0), None, false)),
            ("20分かけていいよ。", said(Some(20.0), None, false)),
            ("20분 동안 해 줘.", said(Some(20.0), None, false)),
            ("再给你十分钟。", said(Some(10.0), None, true)),
        ] {
            assert_eq!(whole(words), means, "{words}");
        }
        for other in ["Five minutes.", "Wait five minutes.", "Set a timer for twenty minutes.", "Take the five minute video.", "Go on.", "Take it.", "Geef me een dollarteken.", "You can stop."] {
            assert_eq!(whole(other), None, "{other}");
        }
    }

    /// In a request, only what is said to Mike counts.
    #[test]
    fn reads_it_in_a_request() {
        assert_eq!(within("Find the best phone for my mum, and take up to twenty minutes."), said(Some(20.0), None, false));
        assert_eq!(within("Zoek het uit en neem hoogstens een uur. Mail het mij niet."), said(Some(60.0), None, false));
        assert_eq!(within("Find a quote. You can spend a dollar."), said(None, Some(1.0), false));
        for other in ["Write her that I can spend a dollar.", "Find a video of twenty minutes about bread.", "Tell Anna we take twenty minutes.", "Find a recipe that takes ten minutes."] {
            assert_eq!(within(other), None, "{other}");
        }
    }

    /// More time brings more calls with it, and leaves the money alone.
    #[test]
    fn sets_the_limits() {
        let l = Limits::default();
        let more = |s: &str| whole(s).unwrap().apply(l);
        let t = more("Take twenty minutes.");
        assert_eq!((t.seconds, t.calls, t.dollars), (1200, 120, 0.5));
        assert_eq!(more("Another five minutes.").seconds, 900);
        assert_eq!((more("Take five minutes.").seconds, more("Take five minutes.").calls), (300, 60));
        let d = more("Spend a dollar.");
        assert_eq!((d.seconds, d.dollars, told(&d).as_str()), (600, 1.0, "10 minutes and $1.00"));
        assert_eq!(more("Use a hundred calls.").calls, 100);
    }
}
