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
    protocol::{self, Line},
    wire::{Did, Ready, Spent, Told},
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
}

/// The most entries kept.
const KEPT: usize = 200;

#[derive(Debug)]
pub struct Feed {
    pub phase: Phase,
    pub ready: Option<Ready>,
    pub listens_to: ListensTo,
    pub now: Model,
    pub entries: Vec<Entry>,
    pub spent: Option<Spent>,
    /// The shortcut, as the settings write it, and whether Olo gave it.
    pub key: String,
    pub key_taken: Option<bool>,
}

impl Feed {
    pub fn new() -> Feed {
        Feed { phase: Phase::Starting(String::new()), ready: None, listens_to: ListensTo::Key, now: Model::default(), entries: Vec::new(), spent: None, key: String::new(), key_taken: None }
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
            self.add(Entry { kind: Kind::Answer, said: String::new(), came: a.text.clone(), how: sources(&a.sources), at: unix });
        }
        self.now.apply(line, at, 1);
    }

    fn told(&mut self, told: Told, unix: i64) {
        if let Some(ready) = told.ready {
            self.ready = Some(ready);
            self.phase = Phase::Ready;
        }
        if let Some(to) = told.listens_to.as_deref().and_then(ListensTo::named) {
            self.listens_to = to;
        }
        if told.spent.is_some() {
            self.spent = told.spent;
        }
        if let Some(did) = told.did {
            // A job's answer came by itself, with its sources.
            let again = did.path == "job" && !did.failed && self.entries.iter().rev().take(4).any(|e| e.kind == Kind::Answer && e.came.trim() == did.came.trim());
            if !again {
                let kind = if did.failed { Kind::Failed } else { Kind::Done };
                let came = if did.came.trim().is_empty() { tr!("Done.").into() } else { did.came.clone() };
                self.add(Entry { kind, how: how(&did), said: did.said, came, at: unix });
            }
        }
        if let Some(notice) = told.notice {
            self.add(Entry { kind: Kind::Notice, said: String::new(), came: notice, how: String::new(), at: unix });
        }
    }

    fn add(&mut self, entry: Entry) {
        self.entries.push(entry);
        if self.entries.len() > KEPT {
            self.entries.remove(0);
        }
    }

    /// It has nothing to do, and nothing to hear from the person.
    pub fn idle(&self) -> bool {
        self.phase != Phase::Ready || (self.now.status.is_none() && self.now.jobs.is_empty() && self.now.ask.is_none() && self.now.suggestions.is_empty())
    }

    /// The name Mike answers to.
    pub fn name(&self) -> &str {
        self.ready.as_ref().map_or("Mike", |r| r.name.as_str())
    }

    /// The conversation as text, for the clipboard.
    pub fn as_text(&self) -> String {
        let lines = self.entries.iter().map(|e| [e.said.as_str(), e.came.as_str(), e.how.as_str()].into_iter().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
        lines.collect::<Vec<_>>().join("\n\n")
    }
}

/// How long it took and what it cost: “0.4 s, no model”.
fn how(did: &Did) -> String {
    let mut parts = Vec::new();
    if let Some(ms) = did.ms {
        parts.push(format!("{:.1} s", ms as f64 / 1000.0));
    }
    match did.cost {
        Some(cost) if cost >= 0.0005 => parts.push(dollars(cost)),
        Some(_) => {}
        None if did.path == "fast" && !did.failed => parts.push(tr!("no model").into()),
        None => {}
    }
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
        heard(&mut f, r#"{"did":{"said":"Delete it","came":"Nothing was done.","path":"refused","failed":true,"ms":0,"cost":0.0031}}"#);
        heard(&mut f, r#"{"answer":{"text":"Ninety-six.","sources":[{"title":"A","url":"https://www.a.org/x"},{"title":"B","url":"https://a.org/y"}]}}"#);
        heard(&mut f, r#"{"did":{"said":"Twelve times eight","came":"Ninety-six.","path":"job","cost":0.21}}"#);
        let shown: Vec<_> = f.entries.iter().map(|e| (e.kind, e.said.as_str(), e.how.as_str())).collect();
        assert_eq!(shown, [(Kind::Done, "Open the calculator.", "0.4 s, no model"), (Kind::Failed, "Delete it", "0.0 s, $0.003"), (Kind::Answer, "", "From a.org")], "the job's answer isn't said twice");
        f.hear(Said::Ended("PipeWire didn't answer in 5 s.".into()), Instant::now(), 101);
        assert!(f.now.status.is_none() && matches!(f.phase, Phase::Ended(_)) && f.entries.len() == 3);
    }
}
