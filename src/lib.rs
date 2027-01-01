//! Mike: say what to do, and an Olo desktop does it.
//!
//! The way from a voice to an action:
//!
//! 1. [`mic`] records while the person holds the key (or [`sound`] reads a
//!    file), 16 kHz mono. With the microphone open, [`open`] tells what is
//!    said to Mike from what isn't.
//! 2. [`ear`] writes down what was said, on this computer.
//! 3. [`fast`] matches it against what the screen shows (menu commands,
//!    buttons, windows, apps) with no model. A sure match is one action.
//! 4. Anything else goes to [`brain`]: a model with a tool for each kind of
//!    action, given the screen as text, acting as its tool calls stream in.
//! 5. [`guard`] holds back what can't be undone until the person says yes.
//! 6. [`screen`] does it, through `olo-screen`.

pub mod again;
pub mod aloud;
pub mod apps;
pub mod arrange;
pub mod ask;
pub mod brain;
pub mod claude;
pub mod control;
pub mod conversation;
pub mod corrections;
pub mod cost;
pub mod diary;
pub mod ear;
pub mod hearing;
pub mod endpoint;
pub mod eval;
pub mod fast;
pub mod fetched;
pub mod figures;
pub mod guard;
pub mod hand;
pub mod jobs;
pub mod journal;
pub mod keys;
pub mod limits;
pub mod lists;
#[path = "../overlay/src/markdown.rs"]
pub mod markdown;
pub mod mcp;
pub mod memo;
pub mod mic;
pub mod names;
pub mod open;
pub mod overlay;
pub mod patience;
pub mod person;
pub mod point;
pub mod providers;
mod realtime;
mod responses;
pub mod sayings;
pub mod retell;
pub mod screen;
pub mod services;
pub mod settings;
pub mod sound;
pub mod tables;
pub mod talk;
pub mod told;
pub mod tongue;
pub mod trouble;
pub mod undo;
pub mod voices;
pub mod ways;
pub mod window;
pub mod words;
pub mod worker;
