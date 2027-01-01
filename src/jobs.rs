//! Jobs: work the operator hands to the worker ([`crate::worker`]), which
//! runs in the background while Mike goes on listening. What a job tells
//! the person comes out as [`Event`]s; what the person says to a job goes in
//! as [`Input`]s. See docs/DESIGN.md, "Two layers".

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tokio::sync::mpsc::UnboundedSender;

use crate::screen::Context;

/// What kind of work a job is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Finding out or writing: the web, the person's MCP servers, then a
    /// suggestion or an answer. It goes to the screen only when the task
    /// needs it, as when a text goes in a mail that isn't open yet.
    Find,
    /// Steps on the screen, as the operator takes them, but more of them.
    Do,
}

/// Where the person was when they asked: where a suggestion goes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    pub window: u64,
    pub app: String,
    pub title: String,
    /// The focused field, as the screen text names it, if one had the focus.
    pub field: Option<String>,
}

impl Place {
    /// Window `window` of the screen, with the field in it that has the
    /// focus.
    pub fn of(ctx: &Context, window: u64) -> Option<Place> {
        let w = ctx.windows.iter().find(|w| w.id == window)?;
        let field = ctx.focused.as_ref().filter(|t| t.window == window).and_then(|t| t.nodes.iter().rev().find(|n| n.focused));
        Some(Place { window, app: w.app_id.clone(), title: w.title.clone(), field: field.map(|n| format!("{} “{}”", n.role, n.name.clone().unwrap_or_default())) })
    }
}

/// A web page or a record a suggestion or an answer came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub title: String,
    pub url: String,
}

/// Text the worker offers for the person's document or mail.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub id: u64,
    pub job: u64,
    pub text: String,
    pub sources: Vec<Source>,
    /// Said beside it, such as “from Claude's memory, not checked”.
    pub note: Option<String>,
    pub place: Option<Place>,
}

/// What a job tells Mike, for the overlay, the voice and the journal.
#[derive(Debug, Clone)]
pub enum Event {
    Started {
        job: u64,
        title: String,
        /// The person's words that it came from.
        said: String,
        /// Who does it, as the settings name them.
        who: String,
    },
    Plan {
        job: u64,
        steps: Vec<String>,
    },
    /// What it does now; `done` steps of the plan are finished.
    Progress {
        job: u64,
        now: String,
        done: usize,
    },
    Suggest(Suggestion),
    Answer {
        job: u64,
        text: String,
        sources: Vec<Source>,
    },
    /// A question for the person; their next words answer it.
    Ask {
        job: u64,
        question: String,
    },
    /// Something that needs the person's yes first.
    Confirm {
        job: u64,
        what: String,
    },
    /// Spending so far.
    Spent {
        job: u64,
        dollars: f64,
        calls: u32,
        seconds: u64,
    },
    Ended {
        job: u64,
        end: End,
    },
}

/// How a job ended, with what it cost.
#[derive(Debug, Clone)]
pub struct End {
    pub how: How,
    pub model: String,
    /// One sentence for the person.
    pub said: String,
    pub calls: u32,
    pub dollars: f64,
    pub web_searches: i64,
    pub tokens: crate::brain::Tokens,
    pub ms: u64,
    pub actions: Vec<String>,
    pub tool_calls: Vec<ToolUse>,
    /// Each model call, with what it cost.
    pub model_calls: Vec<crate::journal::ModelCall>,
    /// What the person told Mike before that it went by.
    pub went_by: Vec<crate::memo::Memo>,
    /// Why it failed, when it did.
    pub trouble: Option<crate::trouble::Trouble>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Done,
    Stopped,
    /// A limit (calls, time, money) ended it.
    Limit,
    Failed,
}

/// One call to a tool of the person's servers, as the journal keeps it:
/// never its contents.
#[derive(Debug, Clone, Serialize)]
pub struct ToolUse {
    pub tool: String,
    pub ms: u64,
    pub bytes: usize,
    pub ok: bool,
}

/// What the person says to a job.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// Words for it: an answer to its question, or a correction.
    Words(String),
    Yes,
    No,
    Accept(u64),
    Another(u64),
    Reject(u64),
    Pause,
    Resume,
    Stop,
    /// What it may take from now on.
    Limits(crate::worker::Limits),
}

/// A job Mike knows of: its title, how to reach it, and what it waits for.
pub struct Handle {
    pub title: String,
    pub input: UnboundedSender<Input>,
    pub waiting: Waiting,
    pub paused: bool,
    pub limits: crate::worker::Limits,
}

/// What a job waits for from the person, so their words go to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Waiting {
    Nothing,
    Answer,
    Yes,
    Verdict(u64),
}

/// Every running job, shared between the listening loop and the jobs.
#[derive(Clone, Default)]
pub struct Jobs(Arc<Mutex<Registry>>);

#[derive(Default)]
struct Registry {
    next: u64,
    next_suggestion: u64,
    running: BTreeMap<u64, Handle>,
}

impl Jobs {
    pub fn add(&self, title: &str, limits: crate::worker::Limits, input: UnboundedSender<Input>) -> u64 {
        let mut r = self.0.lock().unwrap();
        r.next += 1;
        let id = r.next;
        r.running.insert(id, Handle { title: title.to_owned(), input, waiting: Waiting::Nothing, paused: false, limits });
        id
    }

    pub fn suggestion_id(&self) -> u64 {
        let mut r = self.0.lock().unwrap();
        r.next_suggestion += 1;
        r.next_suggestion
    }

    pub fn remove(&self, job: u64) {
        self.0.lock().unwrap().running.remove(&job);
    }

    pub fn wait_for(&self, job: u64, waiting: Waiting) {
        if let Some(h) = self.0.lock().unwrap().running.get_mut(&job) {
            h.waiting = waiting;
        }
    }

    pub fn set_paused(&self, job: u64, paused: bool) {
        if let Some(h) = self.0.lock().unwrap().running.get_mut(&job) {
            h.paused = paused;
        }
    }

    /// Changes what `job` may take as the person `said`: its limits now, or
    /// None when it has ended.
    pub fn limit(&self, job: u64, said: &crate::limits::Said) -> Option<crate::worker::Limits> {
        let mut r = self.0.lock().unwrap();
        let h = r.running.get_mut(&job)?;
        h.limits = said.apply(h.limits);
        h.input.send(Input::Limits(h.limits)).ok().map(|()| h.limits)
    }

    /// Sends `input` to `job`; false when it has ended.
    pub fn send(&self, job: u64, input: Input) -> bool {
        self.0.lock().unwrap().running.get(&job).is_some_and(|h| h.input.send(input).is_ok())
    }

    /// The jobs running, newest last: id, title, what each waits for, paused.
    pub fn list(&self) -> Vec<(u64, String, Waiting, bool)> {
        self.0.lock().unwrap().running.iter().map(|(id, h)| (*id, h.title.clone(), h.waiting.clone(), h.paused)).collect()
    }

    /// The newest job waiting for something of the person's, and what.
    pub fn waiting(&self) -> Option<(u64, Waiting)> {
        self.list().into_iter().rev().find(|(_, _, w, _)| *w != Waiting::Nothing).map(|(id, _, w, _)| (id, w))
    }

    /// The newest job.
    pub fn newest(&self) -> Option<u64> {
        self.list().last().map(|j| j.0)
    }

    pub fn is_empty(&self) -> bool {
        self.0.lock().unwrap().running.is_empty()
    }
}
