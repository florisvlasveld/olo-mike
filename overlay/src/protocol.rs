//! Mike's overlay protocol (docs/DESIGN.md, "Overlay protocol"): one JSON
//! object a line over a Unix socket. Mike writes [`Line`]s; each replaces
//! what it names and leaves the rest as it is. The overlay writes back
//! [`Event`]s, the person's clicks.
//!
//! The overlay builds this file in Olo's workspace and Mike includes it
//! (`src/overlay.rs`), so both read and write the same lines. What comes
//! in is read leniently: a field left out keeps what the overlay shows,
//! a state it doesn't know is shown as running.

use serde::{Deserialize, Deserializer, Serialize};

/// The overlay's socket for screen `screen`: `$XDG_RUNTIME_DIR/mike/overlay-SCREEN.sock`.
pub fn socket_path(screen: &str) -> std::path::PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    runtime.join("mike").join(format!("overlay-{screen}.sock"))
}

/// What Mike does now, for the overlay's status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nothing: the status line goes.
    Idle,
    /// The microphone is open (`words`: what is written down so far).
    Listening,
    /// The words are heard and Mike decides what they mean (`words`).
    Deciding,
    /// Mike does something (`doing`).
    Acting,
    /// It went well (`said`); the line fades after a few seconds.
    Done,
    /// It didn't (`said`); the line fades after a few seconds.
    Failed,
}

/// A microphone that stays open between commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Microphone {
    /// Mike waits for its name, or for someone to speak.
    Waiting,
    /// The next words are for Mike. (So is anything this overlay doesn't
    /// know: an open microphone is never shown as less.)
    #[serde(other)]
    Open,
}

/// One line from Mike. Every field is optional: a line names what it
/// changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Line {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<State>,
    /// What was heard (listening, deciding).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// What Mike does (acting).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
    /// What came of it (done, failed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// The microphone stays open between commands; `null`: it is shut.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub microphone: Option<Option<Microphone>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
    /// An answer; `null` takes it away.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub answer: Option<Option<Answer>>,
    /// A question for the person; `null` takes it away.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub ask: Option<Option<Ask>>,
    /// Where Mike is about to click or type, in the screen's points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub highlight: Option<Rect>,
    /// What Mike points at, in the screen's points: a mark round it that
    /// stays; `null` takes it away.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub mark: Option<Option<Rect>>,
    /// How much of today's budget is spent; `null` takes it away.
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub budget: Option<Option<Budget>>,
}

/// A field that is there, `null` or not: `Some(None)` for `null`, so that
/// `null` can take a thing away (a field left out is `None`).
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// A job the worker does. Only `id` is needed: the rest changes what the
/// overlay shows of job `id`, and what is left out stays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The worker's plan, a few short steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
    /// How many steps of the plan are done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<usize>,
    /// What it does now, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// How long it has run. The overlay counts on from it while it runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
    /// What it has cost so far, in dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<JobState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobState {
    Running,
    /// Waiting for the person to say “go on”.
    Paused,
    /// Waiting for the person's answer to a question.
    Asking,
    /// Over: the overlay takes its line away.
    Ended,
    /// A state this overlay doesn't know, shown as running.
    #[serde(other)]
    Other,
}

/// A source of what the worker found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
}

/// Text the worker wrote for where the person was, with its sources:
/// shown with Put It In, Another One and No. `"state": "gone"` takes it
/// away.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: u64,
    /// The job it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Source>>,
    /// A word about it (“From Claude's memory, not checked”).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Standing>,
}

/// A card's `state`: `"gone"` takes it away; anything else leaves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Gone,
    #[serde(other)]
    Shown,
}

/// A short answer, shown until it has had time to be read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
}

/// A question for the person; the next words they say answer it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    pub id: u64,
    #[serde(default)]
    pub question: String,
    /// Yes or no answers it (Mike's window has a button for each).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yes_or_no: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Standing>,
}

/// A rectangle on the screen, in points from its top left (as
/// `olo-screen tree` gives them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Today's spending against the day's budget, in dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Budget {
    pub spent_today: f64,
    pub day: f64,
}

/// What the person chose on the overlay, written back on the same
/// connection: `{"accept": 7}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// Put It In, for suggestion N.
    Accept(u64),
    /// Another One, for suggestion N.
    Another(u64),
    /// No, for suggestion N.
    Reject(u64),
    /// Stop, for job N.
    Stop(u64),
}
