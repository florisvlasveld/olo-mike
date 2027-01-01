//! What the fast path does with many sentences, to lay beside what it did
//! before a change, and how long it takes over each. For docs/MEASURED.md,
//! “Names”.
//!
//!     names FILE… > before.tsv       each line of each file on four saved
//!                                    screens, with the apps that are
//!                                    installed here: the app in front, what
//!                                    was said and what Mike would do
//!
//! Set `MIKE_LANGUAGES` and `XDG_DATA_HOME` for a person who isn't there.

use std::{path::Path, time::Instant};

use mike::{apps, fast, screen::Context, told};

const SCREENS: [&str; 4] = ["styled-edit", "tracker", "terminal", "deskcalc"];

fn main() -> Result<(), String> {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    mike::tongue::warm();
    let installed = apps::installed();
    let screens: Vec<(&str, Context)> = SCREENS
        .iter()
        .map(|app| Ok((*app, Context::from_files(&fixtures.join("windows-all.json"), &fixtures.join(format!("tree-{app}.json")), &fixtures.join(format!("menus-{app}.json")), installed.clone())?)))
        .collect::<Result<_, String>>()?;
    let mut said = Vec::new();
    for file in std::env::args().skip(1) {
        said.extend(std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?.lines().filter(|l| !l.is_empty()).map(str::to_owned));
    }
    let (said, screens) = (&said, &screens);
    let at_once = 6;
    let done: Vec<Vec<(usize, String, u128)>> = std::thread::scope(|s| {
        let parts: Vec<_> = (0..at_once)
            .map(|part| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    for (i, line) in said.iter().enumerate().skip(part).step_by(at_once) {
                        for (app, ctx) in screens {
                            let t = Instant::now();
                            let plan = fast::plan(line, ctx);
                            let took = t.elapsed().as_micros();
                            let does = plan.map_or("-".to_owned(), |p| p.actions().map(|a| serde_json::to_string(a).unwrap_or_default()).collect::<Vec<_>>().join(" "));
                            out.push((i, format!("{app}\t{line}\t{does}"), took));
                        }
                    }
                    out
                })
            })
            .collect();
        parts.into_iter().map(|p| p.join().expect("a part")).collect()
    });
    let mut all: Vec<(usize, String, u128)> = done.into_iter().flatten().collect();
    all.sort_by_key(|(i, ..)| *i);
    let mut took: Vec<u128> = all.iter().map(|(.., t)| *t).collect();
    took.sort_unstable();
    eprintln!("{} sentences on {} screens: {} µs middle, {} µs at 99%, {} µs slowest", said.len(), screens.len(), took[took.len() / 2], took[took.len() * 99 / 100], took[took.len() - 1]);
    // What looking for a name given, and for what the model should hear, adds.
    let (_, ctx) = &screens[0];
    let names = told::Told { names: (0..50).map(|i| told::Name { name: format!("thing {i}"), is: "Terminal".into(), ..Default::default() }).collect(), ..Default::default() };
    let mut named = ctx.clone();
    names.apply(&mut named.apps);
    for (what, f) in [("names given", &(|l: &str| told::says(l, &named.apps, &names).is_some()) as &dyn Fn(&str) -> bool), ("hints", &|l| told::hints(l, &named, &names).is_some())] {
        let mut took = Vec::new();
        let some: Vec<&String> = said.iter().collect();
        let found = some.iter().filter(|l| {
            let t = Instant::now();
            let found = f(l);
            took.push(t.elapsed().as_micros());
            found
        });
        let found: Vec<&&String> = found.collect();
        took.sort_unstable();
        eprintln!(
            "{what}, with 50 names: {} of {} sentences; {} µs middle, {} µs at 99%; {:?}",
            found.len(),
            some.len(),
            took[took.len() / 2],
            took[took.len() * 99 / 100],
            found.iter().take(12).collect::<Vec<_>>()
        );
    }
    for (_, line, _) in &all {
        println!("{line}");
    }
    Ok(())
}
