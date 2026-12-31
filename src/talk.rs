//! What a job says to whoever does it, and hears back, the same for each
//! ([`crate::worker`] knows no provider's own words). [`open`] gives the one
//! for a provider: Claude ([`claude`]), or a server of OpenAI's Responses API
//! ([`responses`]).
//!
//! The conversation is kept there, in the shape that provider's API has it:
//! what a model thought and what its searches found go back as they came, and
//! a job never needs to look in them.

mod claude;
mod responses;

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::brain::Provider;
use crate::journal::ModelCall;
use crate::providers::{self, Server};
use crate::trouble::{Trouble, What};

/// What a job starts with.
pub(crate) struct Opening {
    pub model: String,
    pub effort: String,
    pub instructions: String,
    pub tools: Vec<Tool>,
    /// The tools of the person's services, which may be many: the model
    /// searches among them.
    pub services: Vec<Tool>,
    /// The most web searches; 0: none.
    pub searches: i64,
    /// The task, with what the job sees.
    pub first: String,
}

pub(crate) struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

/// A reply, as far as a job acts on it.
#[derive(Debug, Default)]
pub(crate) struct Reply {
    /// What it said to the person, if anything.
    pub text: String,
    pub calls: Vec<Call>,
    pub ended: Ended,
    /// It asked for a search that has no result yet.
    pub searching: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Call {
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// Why a reply ended.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) enum Ended {
    /// It isn't finished: asked again, it goes on.
    Paused,
    /// It waits for the results of its calls.
    Calls,
    /// It has said what it had to say.
    #[default]
    Said,
    /// It was cut short: too long, or refused.
    Cut,
}

/// What came of a call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome {
    /// The call's.
    pub id: String,
    pub told: String,
    pub ok: bool,
}

/// What a reply tells of itself while it comes in, for the line that says
/// what a job does now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Heard {
    /// What the model is thinking about, in a few words.
    Title(String),
    /// It searches the web for this; empty while that isn't known.
    Search(String),
    /// A search has its result.
    Found,
}

pub(crate) type Replying<'a> = Pin<Box<dyn Future<Output = Result<Reply, Trouble>> + Send + 'a>>;

/// A conversation with a model that does a job.
pub(crate) trait Talk: Send {
    /// The model's next reply. `heard` is told what it shows of itself as it
    /// comes in, and `spent` has each call as far as it has come: one that
    /// breaks off, or that nobody waits for any more, costs money too.
    fn reply<'a>(&'a mut self, heard: UnboundedSender<Heard>, spent: &'a Mutex<Vec<ModelCall>>) -> Replying<'a>;

    /// What the last reply is answered with: the results of its calls, and
    /// what the person said meanwhile.
    fn answer(&mut self, results: Vec<Outcome>, words: Vec<String>);
}

/// Whether `provider` can be asked to do a job, as far as is known without
/// asking it.
pub fn ready(provider: &Provider) -> Result<(), Trouble> {
    match provider {
        Provider::Claude => crate::claude::worker_client().map(|_| ()),
        Provider::Responses(server) => does_jobs(server)?.key().map(|_| ()),
    }
}

/// Not each server has what a job needs: a web search of its own, and one
/// among many tools.
fn does_jobs(server: &Server) -> Result<&Server, Trouble> {
    match providers::known(&server.name).and_then(|k| k.worker) {
        Some(_) => Ok(server),
        None => Err(Trouble::new(What::Jobs, &server.title, "")),
    }
}

pub(crate) fn open(provider: &Provider, opening: Opening) -> Result<Box<dyn Talk>, Trouble> {
    match provider {
        Provider::Claude => Ok(Box::new(claude::Claude::new(crate::claude::worker_client()?, opening))),
        Provider::Responses(server) => Ok(Box::new(responses::Responses::new(does_jobs(server)?.clone(), opening))),
    }
}
