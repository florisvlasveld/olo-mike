//! What the window shows of Mike: how it stands, what it does now (the
//! overlay's own model), and everything it was told and did since the
//! window's program started. It is kept here only: Mike's journal says what
//! the person chose to have written down.

use olo_kit::tr;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{
    core::Said,
    model::Model,
    models::known_as,
    protocol::{self, Line},
    wire::{Change, Did, Memory, Ready, Spent, Told, Trouble},
};

/// How Mike stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Starting(String),
    Ready,
    /// It ended by itself: why.
    Ended(String),
}

/// What begins a command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListensTo {
    #[default]
    Key,
    Name,
    Anything,
}

impl ListensTo {
    pub const ALL: [ListensTo; 3] = [ListensTo::Key, ListensTo::Name, ListensTo::Anything];

    /// As Mike's settings and its socket write it.
    pub fn name(self) -> &'static str {
        match self {
            ListensTo::Key => "key",
            ListensTo::Name => "name",
            ListensTo::Anything => "anything",
        }
    }

    pub fn named(name: &str) -> Option<ListensTo> {
        ListensTo::ALL.into_iter().find(|t| t.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Done,
    Failed,
    /// What a job found out.
    Answer,
    /// Something no command brought.
    Notice,
}

/// A line of the conversation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    /// What the person said or typed; a job's title.
    pub said: String,
    pub came: String,
    /// How long it took, what it cost, where it is from.
    pub how: String,
    /// Seconds since 1970.
    pub at: i64,
    /// Which one it is, for its buttons.
    #[serde(default)]
    pub id: u64,
    /// What kept a model from doing it, until the person did something about
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<Trouble>,
    /// Mike started again since, with somebody to ask.
    #[serde(default)]
    pub now: bool,
    /// The page that helps was opened.
    #[serde(default)]
    pub opened: bool,
    /// It is about the reply before it: that was read out, or shown.
    #[serde(default)]
    pub on_reply: bool,
    /// A model wrote it, perhaps in Markdown.
    #[serde(default)]
    pub written: bool,
    /// The person said it, so words of it may have been heard wrong.
    #[serde(default)]
    pub spoken: bool,
    /// What Mike put right in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrected: Vec<Change>,
    /// What the person told Mike that it noted, forgot or went by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<Memory>,
}

/// What helps when something was wrong: a button for each.
#[derive(Clone, Debug, PartialEq)]
pub enum Help {
    Choose,
    AddKey(String),
    NewKey(String),
    Billing(String),
    /// How to give a model more room.
    Room(String),
    Again,
    Now,
    /// Somebody else for this once: their name, and what they are called.
    Instead(String, String),
}

impl Help {
    /// Whether it does what was asked, for which Mike has to be there.
    pub fn does_it(&self) -> bool {
        matches!(self, Help::Again | Help::Now | Help::Instead(..))
    }
}

impl Entry {
    pub fn new(kind: Kind, came: String, at: i64) -> Entry {
        Entry { kind, said: String::new(), came, how: String::new(), at, id: 0, trouble: None, now: false, opened: false, on_reply: false, written: kind == Kind::Answer, spoken: false, corrected: Vec::new(), memory: Vec::new() }
    }

    /// What came of it as text for elsewhere: without a model's marks, and a
    /// table's cells a tab apart, as a spreadsheet takes them.
    pub fn to_copy(&self) -> String {
        if self.written { crate::markdown::unmarked(&self.came, "\t") } else { self.came.clone() }
    }

    /// The buttons for what was wrong, the one that helps most first.
    pub fn helps(&self) -> Vec<Help> {
        let Some(t) = &self.trouble else { return Vec::new() };
        let first = match t.what.as_str() {
            "busy" | "slow" | "network" | "off" => Help::Again,
            _ if self.now => Help::Now,
            "nobody" | "no_account" | "model" | "jobs" => Help::Choose,
            "no_key" => Help::AddKey(t.who.clone()),
            "key" => Help::NewKey(t.who.clone()),
            "credit" | "room" => match &t.page {
                Some(page) if !self.opened && t.what == "room" => Help::Room(page.clone()),
                Some(page) if !self.opened => Help::Billing(page.clone()),
                None if t.what == "room" => Help::Choose,
                _ => Help::Again,
            },
            _ => return Vec::new(),
        };
        let instead = t.instead.iter().map(|s| Help::Instead(s.name.clone(), s.title.clone()));
        // (Without its words there is nothing to do again.)
        [first].into_iter().chain(instead).filter(|h| !t.words.is_empty() || !h.does_it()).collect()
    }
}

/// How many commands are done before Mike asks whether it may keep a diary.
const DIARY_AFTER: usize = 3;

/// The most entries kept.
const KEPT: usize = 200;

#[derive(Debug)]
pub struct Feed {
    pub phase: Phase,
    pub ready: Option<Ready>,
    pub listens_to: ListensTo,
    pub now: Model,
    pub entries: Vec<Entry>,
    /// The last [`Entry::id`] there was.
    last: u64,
    pub spent: Option<Spent>,
    /// Whether Mike keeps a diary: `on`, `off` or `ask`.
    pub diary: Option<String>,
    /// The shortcut, as the settings write it, and whether Olo gave it.
    pub key: String,
    pub key_taken: Option<bool>,
}

impl Feed {
    pub fn new() -> Feed {
        Feed { phase: Phase::Starting(String::new()), ready: None, listens_to: ListensTo::Key, now: Model::default(), entries: Vec::new(), last: 0, spent: None, diary: None, key: String::new(), key_taken: None }
    }

    /// Mike said something, at `at` (and `unix`, for the entry's clock).
    pub fn hear(&mut self, said: Said, at: Instant, unix: i64) {
        match said {
            Said::Starting(what) => {
                self.now.disconnected(1);
                self.phase = Phase::Starting(what);
            }
            Said::Ended(why) => {
                self.now.disconnected(1);
                self.phase = Phase::Ended(why);
            }
            Said::Line(line) => self.line(*line, at, unix),
            Said::Told(told) => self.told(*told, unix),
        }
    }

    fn line(&mut self, line: Line, at: Instant, unix: i64) {
        if let Some(Some(a)) = &line.answer {
            self.add(Entry { how: sources(&a.sources), ..Entry::new(Kind::Answer, a.text.clone(), unix) });
        }
        self.now.apply(line, at, 1);
    }

    fn told(&mut self, told: Told, unix: i64) {
        if let Some(ready) = told.ready {
            // What nobody could do before, somebody may do now.
            for e in &mut self.entries {
                e.now = e.trouble.as_ref().is_some_and(|t| if t.what == "jobs" { ready.jobs.is_some() } else { ready.asks.is_some() });
            }
            self.ready = Some(ready);
            self.phase = Phase::Ready;
        }
        if let Some(to) = told.listens_to.as_deref().and_then(ListensTo::named) {
            self.listens_to = to;
        }
        if told.spent.is_some() {
            self.spent = told.spent;
        }
        if told.diary.is_some() {
            self.diary = told.diary;
        }
        if let Some(did) = told.did {
            // (What Mike asked about was answered.)
            if did.path == "told" {
                self.entries.iter_mut().for_each(|e| e.memory.retain(|m| m.what != "offer"));
            }
            // A job's answer came by itself, with its sources.
            let again = did.path == "job" && !did.failed && self.entries.iter().rev().take(4).any(|e| e.kind == Kind::Answer && e.came.trim() == did.came.trim());
            if !again {
                let kind = if did.failed { Kind::Failed } else { Kind::Done };
                let came = if did.came.trim().is_empty() { tr!("Done.").into() } else { did.came.clone() };
                self.add(Entry { how: how(&did), on_reply: did.path == "reply", written: !did.failed && matches!(did.path.as_str(), "model" | "job"), said: did.said, trouble: did.trouble, spoken: did.spoken, corrected: did.corrected, memory: did.memory, ..Entry::new(kind, came, unix) });
            } else if let Some(e) = self.entries.iter_mut().rev().take(4).find(|e| e.kind == Kind::Answer && e.came.trim() == did.came.trim()) {
                e.memory = did.memory;
            }
        }
        if let Some(notice) = told.notice {
            self.add(Entry::new(Kind::Notice, notice, unix));
        }
    }

    /// The conversation of the version before this one.
    pub fn go_on(&mut self, entries: Vec<Entry>) {
        self.entries.clear();
        for entry in entries {
            self.add(entry);
        }
    }

    /// Today's spending; when nothing is paid for a command, how many asked.
    pub fn today(&self) -> Option<String> {
        let spent = self.spent.as_ref()?;
        let asks = self.ready.as_ref().and_then(|r| r.asks.as_ref());
        match (spent.asked, asks) {
            (Some(0), _) if spent.today < 0.005 => None,
            (Some(n), Some(who)) if spent.today < 0.005 => Some(tr!("Today: {} asked {}", olo_kit::words::count(n, "1 command", "{n} commands"), who.title)),
            _ => Some(tr!("Today: {} of {}", dollars(spent.today), dollars(spent.day))),
        }
    }

    /// Whether it is time to ask if Mike may keep a diary: once they have
    /// done a few things together, and nothing else waits for an answer.
    pub fn asks_for_diary(&self) -> bool {
        let done = self.entries.iter().filter(|e| e.kind == Kind::Done && !e.said.is_empty()).count();
        self.phase == Phase::Ready && self.diary.as_deref() == Some("ask") && done >= DIARY_AFTER && self.now.ask.is_none() && self.now.suggestions.is_empty()
    }

    /// Says something in the conversation that no command brought.
    pub fn note(&mut self, words: String, unix: i64) {
        self.add(Entry::new(Kind::Notice, words, unix));
    }

    /// `heard` is no longer corrected to `meant`: not marked any more.
    pub fn unmark(&mut self, heard: &str, meant: &str) {
        self.entries.iter_mut().for_each(|e| e.corrected.retain(|c| c.heard != heard || c.meant != meant));
    }

    /// What was forgotten isn't gone by or noted here any more either.
    pub fn forgotten(&mut self, gone: &[Memory]) {
        let forgotten = |k: &Memory| gone.iter().any(|g| g.said == k.said && g.id == k.id);
        self.entries.iter_mut().for_each(|e| e.memory.retain(|k| !forgotten(k)));
    }

    fn add(&mut self, entry: Entry) {
        self.last += 1;
        self.entries.push(Entry { id: self.last, ..entry });
        if self.entries.len() > KEPT {
            self.entries.remove(0);
        }
    }

    /// It has nothing to do, and nothing to hear from the person. What came
    /// of the last command is over once that has had its time, whether a
    /// window took it away or there is none.
    pub fn idle(&self, now: Instant) -> bool {
        let over = self.now.status.as_ref().is_none_or(|s| s.until.is_some_and(|u| now >= u));
        self.phase != Phase::Ready || (over && self.now.jobs.is_empty() && self.now.ask.is_none() && self.now.suggestions.is_empty())
    }

    /// The name Mike answers to.
    pub fn name(&self) -> &str {
        self.ready.as_ref().map_or("Mike", |r| r.name.as_str())
    }

    /// The conversation as text, for the clipboard.
    pub fn as_text(&self) -> String {
        let lines = self.entries.iter().map(|e| [e.said.clone(), e.to_copy(), e.how.clone()].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
        lines.collect::<Vec<_>>().join("\n\n")
    }
}

/// How long it took and who did it: “0.4 s, no model”, “1.1 s, Claude
/// Haiku 5.5”; and what it cost, from a cent.
fn how(did: &Did) -> String {
    let mut parts = Vec::new();
    if let Some(ms) = did.ms {
        parts.push(format!("{:.1} s", ms as f64 / 1000.0));
    }
    match &did.model {
        Some(model) => parts.push(known_as(model)),
        None if ["fast", "told"].contains(&did.path.as_str()) && !did.failed => parts.push(tr!("no model").into()),
        None => {}
    }
    parts.extend(did.cost.filter(|c| *c >= 0.01).map(dollars));
    parts.join(", ")
}

/// Dollars: to a tenth of a cent under ten cents, else to a cent.
pub fn dollars(v: f64) -> String {
    if (0.0005..0.1).contains(&v) { format!("${v:.3}") } else { format!("${v:.2}") }
}

/// Where an answer is from: “From goodreads.com, wikipedia.org”.
fn sources(sources: &[protocol::Source]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for s in sources {
        let host = s.url.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).map(|h| h.trim_start_matches("www.")).filter(|h| !h.is_empty()).unwrap_or(s.title.trim());
        if !host.is_empty() && !names.contains(&host) {
            names.push(host);
        }
    }
    if names.is_empty() { String::new() } else { tr!("From {}", names.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line from Mike's socket, as `core.rs` reads it.
    fn heard(feed: &mut Feed, json: &str) {
        let told: Told = serde_json::from_str(json).unwrap();
        let said = if told == Told::default() { Said::Line(Box::new(serde_json::from_str(json).unwrap())) } else { Said::Told(Box::new(told)) };
        feed.hear(said, Instant::now(), 100);
    }

    /// A morning with Mike: it gets ready, does two commands (one that
    /// needed the model, one that failed), and a job answers.
    #[test]
    fn the_conversation_says_what_was_asked_and_what_came_of_it() {
        let mut f = Feed::new();
        assert!(matches!(f.phase, Phase::Starting(_)));
        heard(&mut f, r#"{"ready":{"screen":"mike","name":"Robin","ends_by_itself":true},"listens_to":"name","spent":{"today":0.4,"day":2.0}}"#);
        assert_eq!((f.phase.clone(), f.name(), f.listens_to), (Phase::Ready, "Robin", ListensTo::Name));
        heard(&mut f, r#"{"state":"deciding","words":"open the calculator"}"#);
        assert!(f.now.status.is_some());
        heard(&mut f, r#"{"did":{"said":"Open the calculator.","came":"Done: Open DeskCalc.","path":"fast","ms":412}}"#);
        heard(&mut f, r#"{"did":{"said":"Delete it","came":"Nothing was done.","path":"refused","failed":true,"ms":1140,"model":"claude-haiku-5-5","cost":0.0031}}"#);
        heard(&mut f, r#"{"answer":{"text":"Ninety-six.","sources":[{"title":"A","url":"https://www.a.org/x"},{"title":"B","url":"https://a.org/y"}]}}"#);
        heard(&mut f, r#"{"did":{"said":"Twelve times eight","came":"Ninety-six.","path":"job","cost":0.21}}"#);
        let shown: Vec<_> = f.entries.iter().map(|e| (e.kind, e.said.as_str(), e.how.as_str())).collect();
        assert_eq!(shown, [(Kind::Done, "Open the calculator.", "0.4 s, no model"), (Kind::Failed, "Delete it", "1.1 s, Claude Haiku 5.5"), (Kind::Answer, "", "From a.org")], "the job's answer isn't said twice");
        f.hear(Said::Ended("PipeWire didn't answer in 5 s.".into()), Instant::now(), 101);
        assert!(f.now.status.is_none() && matches!(f.phase, Phase::Ended(_)) && f.entries.len() == 3);
    }

    /// The first command that needs a model, with nobody to ask: it stays,
    /// with a button that helps, and can be done once somebody is there.
    #[test]
    fn what_went_wrong_has_a_button_that_helps() {
        let mut f = Feed::new();
        let ready = |asks: &str| format!(r#"{{"ready":{{"screen":"mike","name":"Mike","ends_by_itself":true{asks}}}}}"#);
        let openai = r#","asks":{"name":"openai","title":"OpenAI"}"#;
        heard(&mut f, &ready(""));
        let did = |what: &str, more: &str| format!(r#"{{"did":{{"said":"Write a nicer line","came":"I can't.","path":"model","failed":true,"trouble":{{"what":"{what}","who":"openai","words":"Write a nicer line"{more}}}}}}}"#);
        heard(&mut f, &did("nobody", ""));
        assert_eq!(f.entries[0].helps(), [Help::Choose]);
        // Mike started again without anybody: still to be chosen.
        heard(&mut f, &ready(""));
        assert_eq!(f.entries[0].helps(), [Help::Choose]);
        heard(&mut f, &ready(openai));
        assert_eq!(f.entries[0].helps(), [Help::Now]);
        // Each kind has its own, and somebody else who can is offered too.
        let instead = r#","instead":{"name":"claude","title":"Claude"},"page":"https://example.com/page""#;
        let claude = Help::Instead("claude".into(), "Claude".into());
        for (what, help) in [("no_key", Help::AddKey("openai".into())), ("key", Help::NewKey("openai".into())), ("credit", Help::Billing("https://example.com/page".into())), ("room", Help::Room("https://example.com/page".into())), ("busy", Help::Again), ("slow", Help::Again), ("network", Help::Again), ("off", Help::Again), ("model", Help::Choose), ("jobs", Help::Choose)] {
            heard(&mut f, &did(what, instead));
            assert_eq!(f.entries.last().unwrap().helps(), [help, claude.clone()], "{what}");
        }
        // Jobs wait for somebody who does those.
        heard(&mut f, &ready(openai));
        assert_eq!(f.entries.last().unwrap().helps()[0], Help::Choose);
        // The bill's page once opened, it can be tried again.
        let credit = f.entries.iter_mut().find(|e| e.trouble.as_ref().is_some_and(|t| t.what == "credit")).unwrap();
        (credit.now, credit.opened) = (false, true);
        assert_eq!(credit.helps()[0], Help::Again);
        // Taken along to another version of the window, and one from before
        // there were buttons is read too.
        let carried: Vec<Entry> = serde_json::from_str(&serde_json::to_string(&f.entries).unwrap()).unwrap();
        assert_eq!(carried, f.entries);
        let old: Entry = serde_json::from_str(r#"{"kind":"Failed","said":"Hey","came":"No","how":"","at":5}"#).unwrap();
        assert!(old.helps().is_empty());
    }

    /// The question about the diary waits for the third command, and for
    /// what Mike itself asks.
    #[test]
    fn the_diary_is_asked_about_after_a_few_commands() {
        let mut f = Feed::new();
        heard(&mut f, r#"{"ready":{"screen":"mike","name":"Mike","ends_by_itself":true},"diary":"ask"}"#);
        let did = r#"{"did":{"said":"Open the calculator.","came":"Done: Open DeskCalc.","path":"fast"}}"#;
        heard(&mut f, did);
        heard(&mut f, r#"{"did":{"said":"Delete it","came":"Nothing was done.","path":"refused","failed":true}}"#);
        heard(&mut f, did);
        assert!(!f.asks_for_diary());
        heard(&mut f, did);
        assert!(f.asks_for_diary());
        heard(&mut f, r#"{"diary":"off"}"#);
        assert!(!f.asks_for_diary());
    }

    /// New settings wait for a command to end, and not for the next one.
    #[test]
    fn it_is_free_once_a_command_has_ended() {
        let mut f = Feed::new();
        heard(&mut f, r#"{"ready":{"screen":"mike","name":"Mike","ends_by_itself":true}}"#);
        let (now, later) = (Instant::now(), Instant::now() + std::time::Duration::from_secs(60));
        assert!(f.idle(now));
        heard(&mut f, r#"{"state":"deciding","words":"open the calculator"}"#);
        assert!(!f.idle(later));
        heard(&mut f, r#"{"state":"failed","words":"I can't."}"#);
        assert!(!f.idle(now) && f.idle(later));
    }

    /// With a subscription or a model on this computer there is nothing to
    /// pay for a command, so the foot counts them.
    #[test]
    fn the_foot_counts_what_costs_nothing() {
        let mut f = Feed::new();
        heard(&mut f, r#"{"ready":{"screen":"mike","name":"Mike","ends_by_itself":true,"asks":{"name":"olo","title":"ChatGPT"}},"spent":{"today":0.0,"day":2.0,"asked":14}}"#);
        assert_eq!(f.today().unwrap(), "Today: 14 commands asked ChatGPT");
        heard(&mut f, r#"{"spent":{"today":0.0,"day":2.0,"asked":0}}"#);
        assert_eq!(f.today(), None);
        heard(&mut f, r#"{"spent":{"today":0.12,"day":2.0,"asked":3}}"#);
        assert_eq!(f.today().unwrap(), "Today: $0.12 of $2.00");
        heard(&mut f, r#"{"spent":{"today":0.0,"day":2.0}}"#);
        assert_eq!(f.today().unwrap(), "Today: $0.00 of $2.00");
    }
}
