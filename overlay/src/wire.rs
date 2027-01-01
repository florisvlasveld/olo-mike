//! What Mike's window and Mike say to each other (docs/DESIGN.md, "The
//! window's protocol"): one JSON object a line over a Unix socket that
//! `mike listen` listens on. The window writes [`Wish`]es: the key went
//! down, words typed, a button. Mike writes the overlay's own lines
//! (`protocol.rs`) and [`Told`]s, what a window needs besides them.
//!
//! The window builds this file in Olo's workspace and Mike includes it
//! (`src/window.rs`), so both read and write the same lines. What comes in
//! is read leniently: a field that isn't known is passed over.

use serde::{Deserialize, Serialize};

/// The socket Mike listens on while it works on screen `screen`:
/// `$XDG_RUNTIME_DIR/mike/listen-SCREEN.sock`.
pub fn socket_path(screen: &str) -> std::path::PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    runtime.join("mike").join(format!("listen-{screen}.sock"))
}

/// About fifteen seconds aloud, and what the cards have room for.
pub const LONG: usize = 240;

/// Whether `text` is more than is said and shown of a reply at once.
pub fn is_long(text: &str) -> bool {
    let text = text.trim();
    text.chars().count() > LONG || text.lines().count() > 3 || crate::markdown::has_more(text)
}

/// What the person wants, by the window: `{"key": true}`, `"cancel"`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wish {
    /// The key that starts a command went down, or came up. Held, it
    /// listens until it comes up; tapped, until the person has finished.
    Key(bool),
    /// Words typed: a command, or the answer to what Mike asks.
    Say(String),
    /// The same, with whom to ask for this once (a provider, as the settings
    /// name it).
    Ask { words: String, who: String },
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
    /// Keep a diary of what they do together, or none.
    Diary(bool),
    /// The person has control of Mike's screen in the window, or gave it back.
    Control(bool),
}

/// What Mike tells a window besides the overlay's lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// Mike is ready: sent first to every window that connects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready: Option<Ready>,
    /// What Mike listens to now: `key`, `name` or `anything`.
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
    /// The person asked to see this reply, whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// The person asked for control of Mike's screen, or for Mike to take it
    /// back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<bool>,
    /// Whether Mike keeps a diary: `on`, `off`, or `ask` while the person has
    /// yet to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diary: Option<String>,
}

/// How this Mike was started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ready {
    /// The screen it acts on.
    pub screen: String,
    /// The name it answers to.
    pub name: String,
    /// A command begun with a tap of the key ends by itself.
    #[serde(default)]
    pub ends_by_itself: bool,
    /// Who does commands that need a model, and who does jobs; none while
    /// nobody can be asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<Somebody>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jobs: Option<Somebody>,
}

/// Somebody Mike can ask.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Somebody {
    /// As the settings name them (`openai`).
    pub name: String,
    /// As a sentence does (“OpenAI”).
    pub title: String,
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
    /// Which way it went: `fast`, `model`, `steer`, `job`, …; `reply` for
    /// what is about the reply before it (reading it out, showing it).
    #[serde(default)]
    pub path: String,
    /// From the end of speech to the first action, in milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    /// The model that was asked, as its provider calls it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What its model calls cost, in dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<f64>,
    /// What kept a model from doing it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<Trouble>,
    /// It was said, not typed: words of it may have been heard wrong.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spoken: bool,
    /// What was corrected in `said`, in its order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrected: Vec<Change>,
    /// What the person told Mike that it noted, forgot or went by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub memory: Vec<Memory>,
}

/// Something the person told Mike, now or on another day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// What became of it with this command: `noted`, `forgotten`, `went` when
    /// Mike went by it, `offer` for what it asks about, or `diary` when it
    /// looked there (the days are in `change`).
    pub what: String,
    /// Their words; for a name, “lamp” is Key Light.
    pub said: String,
    /// Which one it is; 0 for a name, and for a line of the settings.
    pub id: u64,
    /// What `mike memory undo` is given to take it back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<serde_json::Value>,
}

impl Memory {
    /// For a command that Mike hears wrong: what it heard, and what was meant.
    pub fn misheard(&self) -> Option<(&str, &str)> {
        let c = self.change.as_ref()?.get("heard")?;
        Some((c.get("heard")?.as_str()?, c.get("meant")?.as_str()?))
    }

    /// For a name: how the person calls it, and what it is, or was until now.
    pub fn name(&self) -> Option<(&str, &str)> {
        let c = self.change.as_ref()?.get("name")?;
        let name = ["now", "was"].iter().find_map(|k| c.get(k).filter(|n| !n.is_null()))?;
        Some((name.get("name")?.as_str()?, name.get("is")?.as_str()?))
    }

    /// For lines taken out of the diary: how many. (How a job ended goes with
    /// the line it began with.)
    pub fn lines(&self) -> usize {
        let lines = self.change.as_ref().and_then(|c| c.get("diary")?.get("lines")?.as_array());
        lines.map_or(0, |l| l.iter().filter(|l| l.get("of").is_none()).count())
    }
}

/// A word that Mike heard wrong and put right.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub heard: String,
    pub meant: String,
    /// Where `meant` begins in the corrected words, in bytes.
    pub at: usize,
}

/// What went wrong with a model, and what the window needs to help.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trouble {
    /// What kind it is (`no_key`, `credit`, `busy`, … as `src/trouble.rs`
    /// has them).
    pub what: String,
    /// Who it was with, as the settings name them; empty for no one.
    pub who: String,
    /// The words that do it when they are said again.
    pub words: String,
    /// The page that helps: to add credit, or on giving a model more room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// Somebody else who is set up and could do this one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instead: Option<Somebody>,
}

/// Today's spending against the day's budget, in dollars.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub today: f64,
    /// The day's budget; at 0 no model is asked.
    pub day: f64,
    /// How many of today's commands asked who does them, when nothing is
    /// paid for each.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<u64>,
}
