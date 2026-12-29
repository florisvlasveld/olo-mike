//! Hark: say what to do, and an Olo desktop does it.
//!
//! The way from a voice to an action:
//!
//! 1. [`mic`] records while the person holds the key (or [`sound`] reads a
//!    file), 16 kHz mono.
//! 2. [`ear`] writes down what was said, on this computer.
//! 3. [`fast`] matches it against what the screen shows (menu commands,
//!    buttons, windows, apps) with no model. A sure match is one action.
//! 4. Anything else goes to [`brain`]: a model with a tool for each kind of
//!    action, given the screen as text, acting as its tool calls stream in.
//! 5. [`guard`] holds back what can't be undone until the person says yes.
//! 6. [`screen`] does it, through `olo-screen`.

pub mod apps;
pub mod brain;
pub mod claude;
pub mod ear;
pub mod endpoint;
pub mod eval;
pub mod fast;
pub mod guard;
pub mod journal;
pub mod mic;
pub mod screen;
pub mod sound;
