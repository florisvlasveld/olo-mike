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
    /// When it began, in seconds since 1970.
    since: Option<u64>,
    /// The person asked that nothing of it is written down.
    private: bool,
    /// The jobs of such a conversation, which may end after it.
    quiet: Vec<u64>,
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
        self.since.get_or_insert_with(crate::journal::now);
    }

    /// Something more came of the last turn, such as a job's result.
    pub fn note(&mut self, came: &str) {
        if let Some(t) = self.turns.last_mut() {
            t.came.push(came.trim().to_owned());
        }
    }

    pub fn clear(&mut self) {
        self.turns.clear();
        (self.since, self.private) = (None, false);
    }

    /// Nothing of this conversation is written down from here on, nor of the
    /// `jobs` it has running. When it began.
    pub fn keep_private(&mut self, jobs: impl IntoIterator<Item = u64>) -> u64 {
        self.expire();
        self.private = true;
        self.last = Some(Instant::now());
        self.quiet.extend(jobs);
        *self.since.get_or_insert_with(crate::journal::now)
    }

    /// When it began, in seconds.
    pub fn since(&mut self) -> u64 {
        self.expire();
        *self.since.get_or_insert_with(crate::journal::now)
    }

    pub fn is_private(&mut self) -> bool {
        self.expire();
        self.private
    }

    /// Job `job` has begun.
    pub fn began(&mut self, job: u64) {
        if self.is_private() {
            self.quiet.push(job);
        }
    }

    /// Whether `job` is of a conversation that nothing is kept of.
    pub fn is_quiet(&self, job: u64) -> bool {
        self.quiet.contains(&job)
    }

    /// What the person said in it, oldest first.
    pub fn said(&mut self) -> Vec<String> {
        self.expire();
        self.turns.iter().map(|t| t.said.clone()).collect()
    }

    /// Lets go of each turn with `words` in it.
    pub fn forget(&mut self, words: &str) {
        let words = words.to_lowercase();
        self.turns.retain(|t| ![&t.said].into_iter().chain(&t.came).any(|s| s.to_lowercase().contains(&words)));
    }

    /// The conversation as text for a model, oldest first; empty when there
    /// is none.
    pub fn text(&mut self) -> String {
        self.expire();
        self.turns.iter().map(|t| format!("- They said “{}”: {}", t.said, t.came.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" "))).collect::<Vec<_>>().join("\n")
    }

    fn expire(&mut self) {
        if self.last.is_some_and(|t| t.elapsed() > FORGETS_AFTER) {
            self.clear();
            self.last = None;
        }
    }
}
