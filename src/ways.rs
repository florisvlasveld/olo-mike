//! Names that Mike suggests itself (docs/MEMORY.md, “Names”). A model found
//! what the person meant by “the music thing”, and it was the same app as the
//! last time: Mike asks once whether that is its name from now on, and then it
//! needs no model for it.
//!
//! No model is asked for this, and nothing is kept without a yes. How often
//! the same words led to the same is counted in the journal, which has those
//! commands for as long as the person keeps it.

use std::io::{BufRead, BufReader};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{
    fast,
    journal::{Entry, Kind},
    screen::{Action, Context, KeptOut},
    told::{Change, Name, Says, Told, WORDS},
    tongue,
    window::Memory,
};

/// How many seconds lie between two times: sooner, the person may be trying
/// again because it was wrong.
const APART: u64 = 120;

/// Words that mean something else each time, so what has one is no name.
const EACH_TIME: &[&str] = &[
    "it", "this", "that", "these", "those", "them", "one", "ones", "first", "second", "third", "last", "latest", "next", "previous", "other", "another", "same", "new", "newest", "recent", "again", "back", "here", "there", "today", "tomorrow", "yesterday", "tonight", "something", "anything", "everything",
    "all", "my", "your", "me", "you", "het", "dit", "dat", "deze", "die", "eerste", "tweede", "derde", "laatste", "volgende", "vorige", "andere", "ander", "zelfde", "nieuw", "nieuwe", "nieuwste", "recente", "weer", "terug", "hier", "daar", "vandaag", "morgen", "gisteren", "vanavond", "iets", "alles",
    "alle", "mijn", "jouw", "mij", "jij",
];

/// What the person's words led to: `name` is how they called it, and `is` an
/// app, or something an app does at once (`Key Light: Turn Off`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Way {
    pub name: String,
    pub is: String,
    /// Mike asked about it then.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub asked: bool,
}

impl Way {
    /// What could be a name in `said`, which a model did with the single
    /// action `did` while `ctx` was there. Only what would make the same
    /// words work without a model.
    pub fn of(said: &str, did: &Action, ctx: &Context, told: &Told) -> Option<Way> {
        let (app, does) = leads_to(did, ctx)?;
        if KeptOut::new(&crate::settings::get().act.never_in, &[]).of("", &app).is_some() {
            return None;
        }
        let readings = tongue::spoken().flat_map(|t| t.english(said)).map(|r| r.english);
        let words: Vec<fast::Nameable> = std::iter::once(said.to_owned()).chain(readings).map(|r| fast::nameable(&r)).collect();
        let ways: Vec<Way> = match &does {
            None => words.into_iter().filter_map(|w| w.opens).map(|name| Way { name, is: app.clone(), asked: false }).collect(),
            // (A name for the app serves for more than one for what it does.
            // That is for words that don't say what to put on or off.)
            Some(what) if words.iter().all(|w| w.turns.is_none()) => words.into_iter().take(1).map(|w| Way { name: w.all, is: format!("{app}: {what}"), asked: false }).collect(),
            Some(_) => words.into_iter().filter_map(|w| w.turns).map(|name| Way { name, is: app.clone(), asked: false }).collect(),
        };
        ways.into_iter().find(|w| w.may_be(told) && w.works(said, did, ctx))
    }

    /// Whether it can be a name: short, always the same thing, and not one
    /// that the person gave already, or wouldn't.
    fn may_be(&self, told: &Told) -> bool {
        let words: Vec<&str> = self.name.split(' ').filter(|w| !w.is_empty()).collect();
        let each_time = |w: &&str| EACH_TIME.contains(w) || fast::is_number(w) || w.chars().any(|c| c.is_ascii_digit()) || tongue::word(w).any(|e| EACH_TIME.contains(&e));
        (1..=WORDS).contains(&words.len()) && self.name.chars().count() > 1 && !words.iter().any(each_time) && told.get(&self.name).is_none() && !told.declined.iter().any(|n| self.is_as(&n.name, &n.is))
    }

    /// Whether with this name `said` does the same by itself, and without it
    /// doesn't.
    fn works(&self, said: &str, did: &Action, ctx: &Context) -> bool {
        let does = |ctx: &Context| fast::plan(said, ctx).filter(|p| p.then.is_empty()).and_then(|p| leads_to(&p.action, ctx));
        let mut with = ctx.clone();
        Told { names: vec![self.named()], ..Told::default() }.apply(&mut with.apps);
        let same = leads_to(did, ctx);
        does(&with) == same && does(ctx) != same
    }

    /// How often the same words led to the same before, by the lines of the
    /// journal in `file`; none when Mike asked about it then. What was undone
    /// doesn't count, and after they led to something else it begins again.
    fn times(&self, file: &Path, now: u64) -> Option<usize> {
        let Ok(journal) = std::fs::File::open(file) else { return Some(0) };
        let (mut times, mut just) = (0, false);
        for line in BufReader::new(journal).split(b'\n').map_while(Result::ok) {
            let Ok(e) = serde_json::from_slice::<Entry>(&line) else { continue };
            if e.kind != Kind::Command {
                continue;
            }
            if e.path == "undo" && std::mem::take(&mut just) {
                times -= 1;
            }
            just = false;
            let Some(way) = e.way.filter(|w| fast::key(&w.name) == fast::key(&self.name)) else { continue };
            if way.is != self.is {
                times = 0;
            } else if way.asked {
                return None;
            } else if e.at + APART <= now {
                times += 1;
                just = true;
            }
        }
        Some(times)
    }

    /// Whether to ask about it now, by the journal in `file`, and whether the
    /// journal is to have it. Going to a window that is open says less than
    /// starting an app: that only counts for a name that was seen before.
    pub fn counts(&mut self, did: &Action, file: &Path, now: u64) -> bool {
        let times = self.times(file, now);
        self.asked = times.is_some_and(|t| t > 0);
        self.asked || (times.is_some() && !matches!(did, Action::Focus { .. }))
    }

    fn is_as(&self, name: &str, is: &str) -> bool {
        fast::key(name) == fast::key(&self.name) && is == self.is
    }

    fn named(&self) -> Name {
        Name { name: self.name.clone(), is: self.is.clone(), ..Name::default() }
    }

    /// The question, as a line of the window.
    pub fn offer(&self) -> Memory {
        let change = Change::Name { name: self.name.clone(), was: None, now: Some(self.named()) };
        Memory { what: "offer".into(), said: change.said().0, id: 0, change: serde_json::to_value(change).ok() }
    }

    /// The person said yes: what Mike says of it, and what changed.
    pub fn take(&self) -> Result<(String, Vec<Change>), String> {
        Says::Are { names: vec![self.name.clone()], is: self.is.clone(), asked: true }.note("")
    }

    /// The person said no: it isn't asked again.
    pub fn decline(&self) -> Result<(), String> {
        let file = crate::told::file();
        let mut told = Told::read(&file)?;
        told.declined.push(Name { on: crate::cost::date(crate::journal::now()), ..self.named() });
        told.keep(&file)
    }
}

/// The app that `action` opens, goes to or has do something, and what it has
/// it do.
fn leads_to(action: &Action, ctx: &Context) -> Option<(String, Option<String>)> {
    let app = match action {
        Action::Run { program } => ctx.apps.iter().find(|a| a.program == *program)?,
        Action::Focus { window } => {
            let w = ctx.windows.iter().find(|w| w.id == *window)?;
            ctx.apps.iter().find(|a| fast::same_app(w, a, &ctx.apps))?
        }
        Action::Does { app, what, .. } => return Some((app.clone(), Some(what.clone()))),
        _ => return None,
    };
    Some((app.name.clone(), None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::tests::Scratch;
    use crate::screen::{App, Does, Window};

    fn app(name: &str, does: &[&str]) -> App {
        let program = vec![name.to_lowercase().replace(' ', "-")];
        let does = does.iter().map(|d| Does { name: (*d).into(), program: vec![program[0].clone(), d.to_lowercase()], ..Does::default() }).collect();
        App { name: name.into(), program, does, ..App::default() }
    }

    fn desk() -> Context {
        let window = Window { id: 7, app_id: "cassette".into(), title: "Cassette".into(), ..Window::default() };
        Context { apps: vec![app("Cassette", &["Play"]), app("Desk Lamp", &["Turn On", "Turn Off"]), app("Ledger", &[]), app("Old Ledger", &[])], windows: vec![window], ..Context::default() }
    }

    fn run(name: &str) -> Action {
        Action::Run { program: app(name, &[]).program }
    }

    fn does(name: &str, what: &str) -> Action {
        Action::Does { app: name.into(), what: what.into(), program: vec![app(name, &[]).program[0].clone(), what.to_lowercase()] }
    }

    fn way(name: &str, is: &str) -> Way {
        Way { name: name.into(), is: is.into(), asked: false }
    }

    #[test]
    fn finds_what_could_be_a_name() {
        let ctx = desk();
        let of = |said: &str, did: &Action| Way::of(said, did, &ctx, &Told::default());
        for (said, did, name, is) in [
            ("Open the music thing.", run("Cassette"), "music thing", "Cassette"),
            ("Could you please open the music thing?", run("Cassette"), "music thing", "Cassette"),
            ("Open de boekhouding.", run("Ledger"), "boekhouding", "Ledger"),
            ("Go to the music thing", Action::Focus { window: 7 }, "music thing", "Cassette"),
            ("Turn off the sun.", does("Desk Lamp", "Turn Off"), "sun", "Desk Lamp"),
            ("Good night.", does("Desk Lamp", "Turn Off"), "good night", "Desk Lamp: Turn Off"),
            ("Mach die Sonne aus.", does("Desk Lamp", "Turn Off"), "sonne", "Desk Lamp"),
            ("Ouvre la comptabilité", run("Ledger"), "comptabilité", "Ledger"),
        ] {
            assert_eq!(of(said, &did), Some(way(name, is)), "{said}");
        }
        for (said, did) in [
            // It means something else each time.
            ("Open it", run("Ledger")),
            ("Open the last one", run("Ledger")),
            ("Open my new thing", run("Ledger")),
            ("Open de vorige app", run("Ledger")),
            ("Open number 3", run("Ledger")),
            // A question, a long sentence, and what no name would do.
            ("What plays music?", run("Cassette")),
            ("It is much too bright in here", does("Desk Lamp", "Turn Off")),
            ("I want to hear some music", run("Cassette")),
            ("Open the music thing and play something", run("Cassette")),
            // Going to something only works with a window that is open.
            ("Go to the accounts", run("Ledger")),
            // It needs no name: it works as it is.
            ("Open Ledger", run("Ledger")),
            // No app.
            ("Scroll to the music", Action::Scroll { dy: 400 }),
        ] {
            assert_eq!(of(said, &did), None, "{said}");
        }
    }

    #[test]
    fn leaves_names_that_were_given_or_declined() {
        let (ctx, name) = (desk(), way("music thing", "Cassette").named());
        let of = |told: &Told| Way::of("Open the music thing", &run("Cassette"), &ctx, told);
        assert_eq!(of(&Told { names: vec![Name { is: "Ledger".into(), ..name.clone() }], ..Told::default() }), None);
        assert_eq!(of(&Told { declined: vec![name.clone()], ..Told::default() }), None);
        let sun = Told { declined: vec![way("sun", "Desk Lamp").named()], ..Told::default() };
        assert_eq!(Way::of("Turn off the sun", &does("Desk Lamp", "Turn Off"), &ctx, &sun), None, "nor by a way around it");
        // A no was for that app.
        assert!(of(&Told { declined: vec![Name { is: "Ledger".into(), ..name }], ..Told::default() }).is_some());
    }

    #[test]
    fn asks_once_the_second_time() {
        let dir = Scratch::new("ways");
        let file = dir.0.join("commands.jsonl");
        let (now, music) = (1_800_000_000, way("music thing", "Cassette"));
        let line = |ago: u64, path: &str, way: Option<Way>| Entry { at: now - ago, path: path.into(), way, ..Entry::default() };
        let counts = |lines: &[Entry], did: &Action| {
            std::fs::write(&file, lines.iter().map(|l| serde_json::to_string(l).unwrap() + "\n").collect::<String>()).unwrap();
            let mut way = music.clone();
            (way.counts(did, &file, now), way.asked)
        };
        let (start, go) = (run("Cassette"), Action::Focus { window: 7 });
        let had = || line(90_000, "model", Some(music.clone()));
        // The first time it is only kept, and going to a window not even that.
        assert_eq!((counts(&[], &start), counts(&[], &go)), ((true, false), (false, false)));
        assert_eq!((counts(&[had()], &start), counts(&[had()], &go)), ((true, true), (true, true)));
        // A moment ago: the person tries again.
        assert_eq!(counts(&[line(30, "model", Some(music.clone()))], &start), (true, false));
        // Undone, but not when something else was.
        assert_eq!(counts(&[had(), line(89_990, "undo", None)], &start), (true, false));
        assert_eq!(counts(&[had(), line(80_000, "fast", None), line(79_990, "undo", None)], &start), (true, true));
        // It was something else the last time.
        assert_eq!(counts(&[had(), line(80_000, "model", Some(way("music thing", "Ledger")))], &start), (true, false));
        // Mike asked already, and there was no answer.
        assert_eq!(counts(&[had(), line(80_000, "model", Some(Way { asked: true, ..music.clone() })), had()], &start), (false, false));
    }

    /// `cargo test --release -p mike --lib a_months_journal -- --ignored --nocapture`:
    /// how long looking in the journal takes.
    #[test]
    #[ignore]
    fn a_months_journal() {
        let dir = Scratch::new("ways-month");
        let file = dir.0.join("commands.jsonl");
        let line = |n: u64| Entry { at: 1_700_000_000 + n * 600, said: format!("Make the title of page {n} bold"), path: "model".into(), model_said: Some("The title is bold now. ".repeat(8)), actions: vec!["menu command bold".into(); 3], way: (n % 40 == 0).then(|| way(&format!("thing {n}"), "Ledger")), ..Entry::default() };
        std::fs::write(&file, (0..6000).map(|n| serde_json::to_string(&line(n)).unwrap() + "\n").collect::<String>()).unwrap();
        let mut took: Vec<f64> = (0..21)
            .map(|_| {
                let began = std::time::Instant::now();
                assert_eq!(way("music thing", "Cassette").times(&file, 1_800_000_000), Some(0));
                began.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!("6000 commands, {} KB: middle {:.1} ms, most {:.1} ms", file.metadata().unwrap().len() / 1000, took[10], took[20]);
    }
}
