//! How often what the person told Mike goes along with what they say, whether
//! that is the right thing, and how long choosing takes. For docs/MEASURED.md,
//! “What you told Mike”.
//!
//!     memos [FILE…]       tests/eval/told.json, and then how many of the
//!                         lines of each file get something along, with its
//!                         ten and with 300 others beside them; and which
//!                         lines are kept or a secret, without a model; and
//!                         which the person's name goes along with
//!
//! No model is asked. Set `MIKE_LANGUAGES` for a person who isn't there.

use std::{path::Path, time::Instant};

use mike::{
    memo::{self, Memo},
    told::Told,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Labelled {
    memos: Vec<One>,
}

#[derive(Deserialize)]
struct One {
    said: String,
    when: Vec<String>,
    r#for: Vec<String>,
    not: Vec<String>,
}

fn main() -> Result<(), String> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/eval/told.json");
    let labelled: Labelled = serde_json::from_str(&std::fs::read_to_string(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    mike::tongue::warm();
    let ten: Vec<Memo> = (1..).zip(&labelled.memos).map(|(id, m)| Memo { id, said: m.said.clone(), when: memo::whens(&m.when), ..Memo::default() }).collect();
    // Others, each about something of its own and a few things many share.
    let share = ["mail", "file", "meeting", "photo", "music", "list", "website", "document"];
    let others = (0..300).map(|i| Memo { id: 1000 + i, said: format!("I keep subject{i} in place{i}"), when: vec![format!("subject{i}"), format!("topic{i}"), share[i as usize % share.len()].into()], ..Memo::default() });
    let few = Told { memos: ten.clone(), ..Told::default() };
    let many = Told { memos: others.chain(ten).collect(), ..Told::default() };

    for (what, told) in [("10", &few), ("310", &many)] {
        let gets = |said: &str, id: u64| told.about(said, None, "", memo::WITH_A_COMMAND).iter().any(|m| m.id == id);
        let (mut right, mut of, mut near, mut nears) = (0, 0, 0, 0);
        for (id, m) in (1..).zip(&labelled.memos) {
            for said in &m.r#for {
                of += 1;
                if gets(said, id) { right += 1 } else { eprintln!("  {what}: “{said}” goes without “{}”", m.said) }
            }
            for said in &m.not {
                nears += 1;
                near += usize::from(gets(said, id));
            }
        }
        println!("told {what} things: {right} of {of} commands get what matters for them, and {near} of {nears} near ones get it too");
    }
    for file in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let named: Vec<&str> = text.lines().filter(|l| mike::person::note(l, &Default::default(), &Told::default()).is_some()).collect();
        println!("{file}: the person's name goes along with {} of {}", named.len(), text.lines().count());
        named.iter().for_each(|l| eprintln!("  name: {l}"));
        for (what, told) in [("10", &few), ("310", &many)] {
            let (mut some, mut all, mut chars, mut took) = (0, 0, 0, Vec::new());
            let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
            for said in &lines {
                let t = Instant::now();
                let given = told.about(said, None, "", memo::WITH_A_COMMAND);
                took.push(t.elapsed().as_micros());
                some += usize::from(!given.is_empty());
                all += given.len();
                chars += memo::given(&given).map_or(0, |g| g.len());
            }
            took.sort_unstable();
            let (n, at) = (lines.len(), |part: usize| took[(took.len() - 1) * part / 100]);
            println!(
                "{}, told {what}: {some} of {n} get something ({:.1}%), {:.2} each, {} characters each; {} µs middle, {} µs at 99%",
                Path::new(&file).file_name().unwrap_or_default().to_string_lossy(),
                100.0 * some as f64 / n as f64,
                all as f64 / some.max(1) as f64,
                chars / some.max(1),
                at(50),
                at(99)
            );
        }
        let those = |what: &str, f: &dyn Fn(&str) -> bool| {
            let all: Vec<&str> = text.lines().filter(|l| !l.is_empty() && f(l)).collect();
            println!("  {what}: {}, such as {:?}", all.len(), &all[..all.len().min(12)]);
        };
        those("kept without a model when there is none", &|l| memo::remembers(l).is_some());
        those("a secret", &memo::is_secret);
    }
    Ok(())
}
