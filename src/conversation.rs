//! The conversation: what the person said and what came of it in the last
//! minutes, so “a shorter one” or “put that in the other mail” can be
//! understood. It lives in memory only; the journal keeps its own record.

use std::time::{Duration, Instant};

/// After this long without a command, a new conversation begins.
const FORGETS_AFTER: Duration = Duration::from_secs(10 * 60);
/// At most this many turns are kept.
const MOST: usize = 8;

#[derive(Default)]
pub struct Conversation {
    turns: Vec<Turn>,
    last: Option<Instant>,
}

struct Turn {
    said: String,
    came: Vec<String>,
}

impl Conversation {
    /// The person said `said`; `came` is what was done or said back.
    pub fn add(&mut self, said: &str, came: &str) {
        self.expire();
        self.turns.push(Turn { said: said.trim().to_owned(), came: vec![came.trim().to_owned()] });
        if self.turns.len() > MOST {
            self.turns.remove(0);
        }
        self.last = Some(Instant::now());
    }

    /// Something more came of the last turn, such as a job's result.
    pub fn note(&mut self, came: &str) {
        if let Some(t) = self.turns.last_mut() {
            t.came.push(came.trim().to_owned());
        }
    }

    pub fn clear(&mut self) {
        self.turns.clear();
    }

    /// The conversation as text for a model, oldest first; empty when there
    /// is none.
    pub fn text(&mut self) -> String {
        self.expire();
        self.turns.iter().map(|t| format!("- They said “{}”: {}", t.said, t.came.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join("\n")
    }

    fn expire(&mut self) {
        if self.last.is_some_and(|t| t.elapsed() > FORGETS_AFTER) {
            self.turns.clear();
        }
    }
}
