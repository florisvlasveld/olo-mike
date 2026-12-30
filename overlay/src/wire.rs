//! What Hark's window and Hark say to each other (docs/DESIGN.md, "The
//! window's protocol"): one JSON object a line over a Unix socket that
//! `hark listen` listens on. The window writes [`Wish`]es: the key went
//! down, words typed, a button. Hark writes the overlay's own lines
//! (`protocol.rs`) and [`Told`]s, what a window needs besides them.
//!
//! The window builds this file in Olo's workspace and Hark includes it
//! (`src/window.rs`), so both read and write the same lines. What comes in
//! is read leniently: a field that isn't known is passed over.

use serde::{Deserialize, Serialize};

/// The socket Hark listens on while it works on screen `screen`:
/// `$XDG_RUNTIME_DIR/hark/listen-SCREEN.sock`.
pub fn socket_path(screen: &str) -> std::path::PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    runtime.join("hark").join(format!("listen-{screen}.sock"))
}

/// What the person wants, by the window: `{"key": true}`, `"cancel"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wish {
    /// The key that starts a command went down, or came up. Held, it
    /// listens until it comes up; tapped, until the person has finished.
    Key(bool),
    /// Words typed: a command, or the answer to what Hark asks.
    Say(String),
    /// What is being said is for nobody.
    Cancel,
    /// Listen to `key`, `name` or `anything` from now on.
    ListenTo(String),
    /// The buttons of suggestion N: Put It In, Another One, No.
    Accept(u64),
    Another(u64),
    Reject(u64),
    /// Stop, for job N.
    Stop(u64),
}

/// What Hark tells a window besides the overlay's lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// Hark is ready: sent first to every window that connects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Ready>,
    /// What Hark listens to now: `key`, `name` or `anything`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listens_to: Option<String>,
    /// A command or a job is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub did: Option<Did>,
    /// What the model calls of today cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spent: Option<Spent>,
    /// Something the person should know that no command brought.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

/// How this Hark was started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ready {
    /// The screen it acts on.
    pub screen: String,
    /// The name it answers to.
    pub name: String,
    /// A command begun with a tap of the key ends by itself.
    #[serde(default)]
    pub ends_by_itself: bool,
}

/// A command or a job that is over.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Did {
    /// The words heard or typed; for a job, its title.
    pub said: String,
    /// What came of it.
    pub came: String,
    #[serde(default)]
    pub failed: bool,
    /// Which way it went: `fast`, `model`, `steer`, `job`, …
    #[serde(default)]
    pub path: String,
    /// From the end of speech to the first action, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    /// What its model calls cost, in dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
}

/// Today's spending against the day's budget, in dollars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub today: f64,
    /// The day's budget; at 0 no model is asked.
    pub day: f64,
}
