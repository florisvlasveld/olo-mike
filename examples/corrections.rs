//! What corrections do to what was heard, and how long that takes. For
//! docs/MEASURED.md, “Corrections”.
//!
//!     corrections time               5,000 made-up corrections: reading and
//!                                    judging them, and correcting a sentence
//!     corrections lines LIST FILE…   how many lines of each file LIST (HEARD,
//!                                    a tab, MEANT on each line) changes, with
//!                                    Mike's check and without
//!     corrections names FILE EXTRA   FILE has a name, a tab and a sentence
//!                                    with it as the speech model wrote it.
//!                                    Which names does Mike offer when it
//!                                    knows those of FILE, and those of
//!                                    EXTRA (one on each line) as well?

use std::{collections::BTreeSet, time::Instant};

use mike::{
    corrections::{Book, List, Table, When, Word},
    names::{Known, unsure},
    screen::Context,
};

fn read(file: &str) -> Result<Vec<String>, String> {
    Ok(std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect())
}

fn pairs(file: &str) -> Result<Vec<(String, String)>, String> {
    read(file)?.iter().map(|l| l.split_once('\t').map(|(a, b)| (a.to_owned(), b.to_owned())).ok_or_else(|| format!("no tab in “{l}”"))).collect()
}

fn book(pairs: &[(String, String)]) -> Book {
    let words = pairs.iter().map(|(h, m)| Word { meant: m.clone(), heard: vec![h.clone()] }).collect();
    Book { lists: [("list".to_owned(), List { words, ..List::default() })].into(), ..Book::default() }
}

/// The middle of 200 times, in microseconds, and the slowest.
fn middle(mut f: impl FnMut()) -> (u128, u128) {
    let mut all: Vec<u128> = (0..200)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_micros()
        })
        .collect();
    all.sort_unstable();
    (all[100], all[199])
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["time"] => {
            // Names of two and three parts that no language has.
            let parts = ["ba", "ke", "lo", "mi", "nu", "ra", "se", "to", "vi", "zu", "dor", "fel", "gan", "hul", "jin", "kar", "wes"];
            let name = |mut n: usize| (0..4).map(|_| (parts[n % parts.len()], n /= parts.len()).0).collect::<String>();
            let made: Vec<(String, String)> = (0..5000).map(|i| (name(i * 7 + 1), format!("Van {}", name(i * 7 + 3)))).collect();
            let all = book(&made);
            let (judged, slowest) = middle(|| drop(Table::new(&all, &[], "Mike")));
            println!("{} corrections judged in {judged} µs (slowest {slowest})", made.len());
            let t = Table::new(&all, &[], "Mike");
            let said = format!("Zoek op wat {} over het budget schreef, en stuur het naar {} met de groeten van {}.", made[9].0, made[700].0, made[4000].0);
            println!("{} words corrected in {:?} µs (middle, slowest): {}", said.split(' ').count(), middle(|| drop(t.apply(&said, &Context::default()))), t.apply(&said, &Context::default()).0);
            let plain = "Zoek op wat er vorige week over het budget geschreven is, en zet het in een nieuw document.";
            println!("nothing to correct: {:?} µs", middle(|| drop(t.apply(plain, &Context::default()))));
            let known = Known::new(&Context::default(), t.names());
            println!("a strange name looked up among {} known ones: {:?} µs", t.names().count(), middle(|| drop(unsure("Mail it to Anna Kalska.", &known))));
        }
        ["lines", list, ref files @ ..] => {
            let all = book(&pairs(list)?);
            let t = Table::new(&all, &[], "Mike");
            let count = |w: When| t.rules.iter().filter(|r| r.when == w).count();
            println!("{} corrections: {} always, {} as a name, {} never", t.rules.len(), count(When::Always), count(When::AsName), t.rules.iter().filter(|r| matches!(r.when, When::Never(_))).count());
            let mut every = all.clone();
            t.rules.iter().for_each(|r| every.everywhere(&r.heard, &r.meant, true));
            let every = Table::new(&every, &[], "Mike");
            for f in files {
                let lines = read(f)?;
                let changed = |t: &Table| lines.iter().filter(|l| !t.apply(l, &Context::default()).1.is_empty()).count();
                println!("{f}: {} lines, {} changed with the check, {} with ordinary words corrected everywhere", lines.len(), changed(&t), changed(&every));
            }
        }
        ["names", file, extra] => {
            let heard = pairs(file)?;
            let names: BTreeSet<&str> = heard.iter().map(|(n, _)| n.as_str()).collect();
            let extra: Vec<String> = read(extra)?.into_iter().filter(|e| !names.iter().any(|n| n.to_lowercase().contains(&e.to_lowercase()))).collect();
            for take in [0, 50, 200, extra.len()] {
                let known = Known::new(&Context::default(), names.iter().copied().chain(extra.iter().take(take).map(String::as_str)));
                let (mut right, mut wrong, mut none, mut quiet) = (0, Vec::new(), 0, Vec::new());
                for (name, said) in heard.iter().filter(|(n, s)| !s.contains(n.as_str())) {
                    let asks = unsure(said, &known);
                    if asks.iter().any(|u| u.meant.as_deref() == Some(name)) {
                        right += 1;
                    } else if let Some(m) = asks.iter().find_map(|u| u.meant.clone()) {
                        wrong.push(format!("{m} for {name}"));
                    } else if asks.is_empty() {
                        quiet.push(format!("{name}: “{said}”"));
                    } else {
                        none += 1;
                    }
                }
                let again = heard.iter().filter(|(n, s)| s.contains(n.as_str()) && !unsure(s, &known).is_empty()).count();
                println!("{take} more names: the right one offered {right}, a wrong one {}, as it was heard {none}, not asked {}; asked about although right: {again}", wrong.len(), quiet.len());
                println!("    wrong: {}\n    not asked: {}", wrong.join(", "), quiet.join(" | "));
            }
        }
        _ => return Err("usage: corrections time | lines LIST FILE… | names FILE EXTRA".into()),
    }
    Ok(())
}
