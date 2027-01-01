//! Mike's MCP client: connects to the MCP servers in the settings (streamable
//! HTTP or stdio), lists their tools for the worker and calls them. See
//! docs/DESIGN.md, "Finding things out".
//!
//! ```no_run
//! # async fn example(servers: Vec<(String, mike_mcp::ServerConfig)>) {
//! use mike_mcp::{Consent, Mcp};
//!
//! let mcp = Mcp::connect(&servers).await;
//! for failure in mcp.failures() {
//!     eprintln!("{failure}");
//! }
//! for tool in mcp.tools() {
//!     println!("{} ({:?})", tool.qualified, tool.policy);
//! }
//! let found = mcp.call("wiki__wiki-search", serde_json::json!({"query": "release"}), Consent::NotAsked, None).await;
//! # }
//! ```
//!
//! - **Policies.** A tool the server marks read-only runs; any other asks the
//!   person first; the settings' `allow`, `ask` and `refuse` lists override
//!   both. [`Mcp::call`] holds to it: a tool that asks runs only with
//!   [`Consent::Given`], and a refused tool never runs.
//! - **Names.** Each tool has a name Anthropic's API takes (`wiki__wiki-search`):
//!   letters, digits, `_` and `-`, at most 64, unique.
//! - **Results** come back as text, cut to a set size with a note of how much
//!   was left out, and say whether the server marked anything sensitive.
//! - **Documents.** What a server offers to read beside its tools (MCP's
//!   resources, often a guide to itself) is listed, and read with
//!   [`Mcp::read`]. The person's own `notes` about a server come along.
//! - **Secrets.** Tokens never appear in an error, a result or `Debug`
//!   output: what a server echoes back is hidden too.
//!
//! Everything here runs on Tokio; drop an [`Mcp`] inside the runtime, or
//! [`Mcp::close`] it.

mod config;
mod connect;
mod names;
mod oauth;
mod secrets;
mod text;

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rmcp::model::{CallToolRequestParams, ReadResourceRequestParams, Resource, Role};
use rmcp::service::ServiceError;
use serde::Serialize;
use serde_json::Value;

pub use config::{DEFAULT_TIMEOUT, ServerConfig};
pub use names::MAX_NAME;
pub use oauth::SIGN_IN_WAIT;
pub use text::Sensitivity;
pub use tokio_util::sync::CancellationToken;

use connect::{Connected, Refusal, Service, Tail};
use secrets::Redactor;

/// Results longer than this many characters are cut, unless
/// [`Options::max_result_chars`] says otherwise: about 5,000 tokens.
pub const MAX_RESULT_CHARS: usize = 20_000;

/// Server instructions longer than this many characters are cut: they go in
/// every request's system prompt.
pub const MAX_INSTRUCTIONS_CHARS: usize = 4_000;

/// More of a server's documents than these aren't listed: they go in every
/// request's system prompt too. One that isn't listed can still be read.
pub const MAX_DOCUMENTS: usize = 20;

/// What applies to every server.
#[derive(Clone, Debug)]
pub struct Options {
    /// Where OAuth tokens are kept, in `mcp/NAME.json`:
    /// `$XDG_STATE_HOME/mike`, or `~/.local/state/mike`.
    pub state_dir: PathBuf,
    /// Results longer than this many characters are cut, with a note.
    pub max_result_chars: usize,
}

impl Default for Options {
    fn default() -> Self {
        let state = std::env::var_os("XDG_STATE_HOME").filter(|s| !s.is_empty()).map(PathBuf::from);
        let state = state.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
        Options { state_dir: state.join("mike"), max_result_chars: MAX_RESULT_CHARS }
    }
}

/// Whether a tool runs at once, asks the person first, or never runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    Allow,
    Ask,
    Refuse,
}

/// What a server says about a tool. These are hints from the server, not
/// guarantees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Hints {
    /// `readOnlyHint`: the tool changes nothing.
    pub read_only: Option<bool>,
    /// `destructiveHint`: the tool may delete or overwrite (when it isn't
    /// read-only; MCP's default is yes).
    pub destructive: Option<bool>,
    /// `idempotentHint`: calling it twice does no more than once.
    pub idempotent: Option<bool>,
    /// `openWorldHint`: it reaches beyond the server (the web, other people).
    pub open_world: Option<bool>,
}

/// One tool of one server.
#[derive(Clone, Debug, Serialize)]
pub struct Tool {
    /// The server's name in the settings.
    pub server: String,
    /// The tool's own name, as the server calls it.
    pub name: String,
    /// The name the model calls it by: see [`MAX_NAME`] and `names.rs`.
    pub qualified: String,
    /// A title for people, when the server gives one.
    pub title: Option<String>,
    pub description: String,
    /// The JSON Schema of its arguments: an object.
    pub input_schema: Value,
    pub hints: Hints,
    pub policy: Policy,
}

/// Something one server has to read: a guide to its tools, a file, a table's
/// layout.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Document {
    /// The server's name in the settings.
    pub server: String,
    /// Its address, by which it is read.
    pub uri: String,
    pub name: String,
    pub description: String,
}

impl Document {
    /// As `server` lists it; None when it says that it is for people alone.
    fn of(server: &Server, r: Resource) -> Option<Document> {
        if r.annotations.and_then(|a| a.audience).is_some_and(|a| !a.is_empty() && !a.contains(&Role::Assistant)) {
            return None;
        }
        let clean = |s: &str| server.redactor.clean(s);
        Some(Document { server: server.name.clone(), uri: r.uri, name: clean(r.title.as_deref().unwrap_or(&r.name)), description: clean(r.description.as_deref().unwrap_or_default()) })
    }
}

/// A server that couldn't be connected to.
#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    pub server: String,
    pub kind: FailureKind,
    /// Why, in plain words. It never holds a token.
    pub reason: String,
}

impl Failure {
    /// The person has to sign in ([`sign_in`]) before Mike can use it.
    pub fn needs_sign_in(&self) -> bool {
        self.kind == FailureKind::NeedsSignIn
    }
}

/// What kind of trouble a server gave, for a program that tells the person in
/// its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The person has to sign in, for the first time or again.
    NeedsSignIn,
    /// It wants a token, and the settings give none.
    WantsToken,
    /// It doesn't take the token the settings give.
    TokenRefused,
    /// Nothing is there, or it gave no answer in time.
    NoAnswer,
    /// Its program can't be started.
    CantStart,
    Other,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.server, self.reason)
    }
}

/// What the person said to a call of a tool that asks first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    /// Nobody asked: only tools that run at once ([`Policy::Allow`]) run.
    NotAsked,
    /// The person said yes to this call.
    Given,
}

/// A finished call.
#[derive(Clone, Debug, Serialize)]
pub struct Outcome {
    pub server: String,
    /// The tool's own name, or the address of the document that was read.
    pub tool: String,
    /// The result as the model reads it, cut to [`Options::max_result_chars`]
    /// with a note of how much was left out.
    pub text: String,
    /// The tool said it failed (the server answered, with an error).
    pub is_error: bool,
    /// Whether the server marked anything in the result sensitive.
    pub sensitivity: Sensitivity,
    /// From sending the call to its answer.
    pub elapsed: Duration,
    /// The whole result's length in characters, before any cut.
    pub chars: usize,
    /// How many of those characters were cut.
    pub left_out: usize,
}

/// Why a call didn't give a result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallErrorKind {
    /// No tool has that qualified name, or no server the name given.
    UnknownTool,
    /// The settings refuse the tool.
    Refused,
    /// The tool asks the person first, and the call came without
    /// [`Consent::Given`].
    NeedsConsent,
    /// The arguments aren't a JSON object.
    BadArguments,
    /// No answer within the server's timeout; the call was cancelled.
    TimedOut,
    /// Stopped by the caller; the server was told.
    Cancelled,
    /// The server refused the call (a JSON-RPC error: unknown tool, bad
    /// arguments, …).
    Server,
    /// The connection to the server failed or is gone.
    Connection,
}

/// A call that gave no result. Its `message` is for the model and the
/// person, and never holds a token.
#[derive(Clone, Debug, Serialize)]
pub struct CallError {
    pub kind: CallErrorKind,
    pub message: String,
    /// The server and tool, when the name was known.
    pub server: Option<String>,
    pub tool: Option<String>,
    /// How long it took to fail: the time Mike waited on the server.
    pub elapsed: Duration,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CallError {}

struct Server {
    name: String,
    service: Service,
    timeout: Duration,
    redactor: Redactor,
    instructions: Option<String>,
    notes: Option<String>,
    stderr: Option<Tail>,
}

/// The connected servers and their tools.
pub struct Mcp {
    servers: Vec<Server>,
    tools: Vec<Tool>,
    documents: Vec<Document>,
    /// Qualified name to (tool, server) indexes.
    by_name: HashMap<String, (usize, usize)>,
    failures: Vec<Failure>,
    warnings: Vec<String>,
    options: Options,
}

impl Mcp {
    /// Connects to every server at once, each within its own timeout, with
    /// the default [`Options`]. A server that fails is in [`Mcp::failures`]
    /// and doesn't hold up the others: this returns once each has connected
    /// or failed.
    pub async fn connect(servers: &[(String, ServerConfig)]) -> Mcp {
        Mcp::connect_with(servers, Options::default()).await
    }

    /// [`Mcp::connect`] with other [`Options`].
    pub async fn connect_with(servers: &[(String, ServerConfig)], options: Options) -> Mcp {
        let attempts = servers.iter().map(|(name, config)| {
            let options = &options;
            async move {
                let redactor = Redactor::default();
                config.add_secrets(&redactor);
                let timeout = config.timeout();
                let result = if name.trim().is_empty() {
                    Err(Refusal::new(FailureKind::Other, "a server needs a name"))
                } else {
                    match tokio::time::timeout(timeout, connect::connect(name, config, &options.state_dir, &redactor)).await {
                        Ok(r) => r,
                        Err(_) => Err(Refusal::new(FailureKind::NoAnswer, format!("gave no answer within {}", seconds(timeout)))),
                    }
                };
                (name, config, redactor, timeout, result)
            }
        });
        let results = futures::future::join_all(attempts).await;

        let mut mcp = Mcp { servers: Vec::new(), tools: Vec::new(), documents: Vec::new(), by_name: HashMap::new(), failures: Vec::new(), warnings: Vec::new(), options };
        let mut seen = std::collections::HashSet::new();
        let mut found: Vec<(usize, rmcp::model::Tool, &ServerConfig)> = Vec::new();
        for (name, config, redactor, timeout, result) in results {
            if !seen.insert(name.clone()) {
                mcp.failures.push(Failure { server: name.clone(), kind: FailureKind::Other, reason: "another server has the same name".into() });
                continue;
            }
            match result {
                Ok(Connected { service, tools, instructions, documents, stderr }) => {
                    let index = mcp.servers.len();
                    let instructions = instructions.map(|i| text::cut(redactor.clean(&i), MAX_INSTRUCTIONS_CHARS).0);
                    let notes = config.notes.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(|n| text::cut(n.to_owned(), MAX_INSTRUCTIONS_CHARS).0);
                    let server = Server { name: name.clone(), service, timeout, redactor, instructions, notes, stderr };
                    mcp.documents.extend(documents.into_iter().filter_map(|d| Document::of(&server, d)).take(MAX_DOCUMENTS));
                    mcp.servers.push(server);
                    for list in [("allow", &config.allow), ("ask", &config.ask), ("refuse", &config.refuse)] {
                        for unknown in list.1.iter().filter(|n| !tools.iter().any(|t| t.name == **n)) {
                            mcp.warnings.push(format!("{name}: `{}` names {unknown}, which {name} doesn't have", list.0));
                        }
                    }
                    found.extend(tools.into_iter().map(|t| (index, t, config)));
                }
                Err(Refusal { kind, reason }) => mcp.failures.push(Failure { server: name.clone(), kind, reason }),
            }
        }

        let qualified = names::qualify(found.iter().map(|(i, t, _)| (mcp.servers[*i].name.as_str(), t.name.as_ref())));
        for ((index, tool, config), qualified) in found.into_iter().zip(qualified) {
            let a = tool.annotations.clone().unwrap_or_default();
            let hints = Hints { read_only: a.read_only_hint, destructive: a.destructive_hint, idempotent: a.idempotent_hint, open_world: a.open_world_hint };
            let policy = policy(&tool.name, hints, config);
            let server = &mcp.servers[index];
            mcp.by_name.insert(qualified.clone(), (mcp.tools.len(), index));
            mcp.tools.push(Tool {
                server: server.name.clone(),
                name: tool.name.to_string(),
                qualified,
                title: tool.title.clone().or_else(|| a.title.clone()),
                description: tool.description.as_deref().unwrap_or_default().to_owned(),
                input_schema: Value::Object((*tool.input_schema).clone()),
                hints,
                policy,
            });
        }
        mcp
    }

    /// Every tool of every connected server, in the settings' order.
    pub fn tools(&self) -> &[Tool] {
        &self.tools
    }

    /// The tool the model calls `qualified`.
    pub fn tool(&self, qualified: &str) -> Option<&Tool> {
        self.by_name.get(qualified).map(|(t, _)| &self.tools[*t])
    }

    /// Each connected server's instructions, for the model's system prompt:
    /// (server, instructions), cut to [`MAX_INSTRUCTIONS_CHARS`].
    pub fn instructions(&self) -> Vec<(&str, &str)> {
        self.servers.iter().filter_map(|s| s.instructions.as_deref().map(|i| (s.name.as_str(), i))).collect()
    }

    /// What the person says of each connected server (`notes` in its
    /// settings), cut to [`MAX_INSTRUCTIONS_CHARS`].
    pub fn notes(&self) -> Vec<(&str, &str)> {
        self.servers.iter().filter_map(|s| s.notes.as_deref().map(|n| (s.name.as_str(), n))).collect()
    }

    /// What there is to read of every connected server, [`MAX_DOCUMENTS`] of
    /// each at most.
    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// The servers that couldn't be connected to, and why.
    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    /// Settings that don't match the servers, such as a `refuse` list naming
    /// a tool the server doesn't have (misspelled, it would refuse nothing).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The names of the connected servers.
    pub fn servers(&self) -> Vec<&str> {
        self.servers.iter().map(|s| s.name.as_str()).collect()
    }

    /// Calls the tool the model calls `qualified` with `args` (a JSON object,
    /// or null for none), within its server's timeout.
    ///
    /// A tool whose policy is [`Policy::Ask`] runs only with
    /// [`Consent::Given`]; a [`Policy::Refuse`] tool never runs. Cancelling
    /// `cancel`, or dropping the future, stops the call and tells the server.
    pub async fn call(&self, qualified: &str, args: Value, consent: Consent, cancel: Option<&CancellationToken>) -> Result<Outcome, CallError> {
        let Some(&(t, s)) = self.by_name.get(qualified) else {
            return Err(fail(CallErrorKind::UnknownTool, format!("No MCP tool is called {qualified}."), None, None, Duration::ZERO));
        };
        let (tool, server) = (&self.tools[t], &self.servers[s]);
        let here = |kind, message| fail(kind, message, Some(server), Some(&tool.name), Duration::ZERO);
        match (tool.policy, consent) {
            (Policy::Refuse, _) => return Err(here(CallErrorKind::Refused, format!("Mike's settings refuse {} on {}.", tool.name, server.name))),
            (Policy::Ask, Consent::NotAsked) => {
                return Err(here(CallErrorKind::NeedsConsent, format!("{} on {} may change things, so the person must say yes to it first.", tool.name, server.name)));
            }
            _ => {}
        }
        let arguments = match args {
            Value::Object(map) => Some(map),
            Value::Null => None,
            _ => return Err(here(CallErrorKind::BadArguments, format!("The arguments for {} must be a JSON object.", tool.name))),
        };
        let mut params = CallToolRequestParams::new(tool.name.clone());
        if let Some(map) = arguments {
            params = params.with_arguments(map);
        }

        let (result, elapsed) = answered(server, &tool.name, cancel, server.service.peer().call_tool(params)).await?;
        let full = text::render(&result);
        Ok(self.outcome(server, &tool.name, full, result.is_error.unwrap_or(false), text::sensitivity(&result), elapsed))
    }

    /// Reads the document at `uri` of the server called `name`, within that
    /// server's timeout; cut like a tool's result. Reading changes nothing, so
    /// nobody is asked.
    pub async fn read(&self, name: &str, uri: &str, cancel: Option<&CancellationToken>) -> Result<Outcome, CallError> {
        let Some(server) = self.servers.iter().find(|s| s.name == name) else {
            return Err(fail(CallErrorKind::UnknownTool, format!("No MCP server is called {name}."), None, None, Duration::ZERO));
        };
        let (result, elapsed) = answered(server, uri, cancel, server.service.peer().read_resource(ReadResourceRequestParams::new(uri))).await?;
        Ok(self.outcome(server, uri, text::read(&result), false, text::marked(&result), elapsed))
    }

    fn outcome(&self, server: &Server, what: &str, full: String, is_error: bool, sensitivity: Sensitivity, elapsed: Duration) -> Outcome {
        let full = server.redactor.clean(&full);
        let chars = full.chars().count();
        let (text, left_out) = text::cut(full, self.options.max_result_chars);
        Outcome { server: server.name.clone(), tool: what.to_owned(), text, is_error, sensitivity, elapsed, chars, left_out }
    }

    /// Closes every connection and stops the servers Mike started, each
    /// within a few seconds.
    pub async fn close(self) {
        let closing = self.servers.into_iter().map(|mut server| async move {
            let _ = server.service.close_with_timeout(Duration::from_secs(3)).await;
        });
        futures::future::join_all(closing).await;
    }
}

/// Signs in to the server `name`, whose settings have `oauth = true`, and
/// keeps the tokens in a file only the person can read
/// (`STATE/mcp/NAME.json`, mode 600).
///
/// `show` is given the address the person opens to sign in; Mike prints it.
/// The browser comes back to a port on this computer. This waits at most
/// [`SIGN_IN_WAIT`]; dropping the future gives up sooner. Then
/// [`Mcp::connect`] reaches the server, and renews the tokens as they run
/// out.
pub async fn sign_in(name: &str, config: &ServerConfig, options: &Options, show: impl FnOnce(&str)) -> Result<(), String> {
    oauth::sign_in(name, config, &options.state_dir, SIGN_IN_WAIT, show).await
}

/// Forgets the sign-in to server `name`: removes the file that keeps its
/// tokens, if there is one. The error names the file.
pub fn forget(name: &str, options: &Options) -> Result<(), (PathBuf, std::io::Error)> {
    let file = oauth::token_path(&options.state_dir, name);
    match std::fs::remove_file(&file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err((file, e)),
        _ => Ok(()),
    }
}

/// A call that gave nothing, its message without `server`'s secrets.
fn fail(kind: CallErrorKind, message: String, server: Option<&Server>, tool: Option<&str>, elapsed: Duration) -> CallError {
    let message = server.map_or_else(|| message.clone(), |s| s.redactor.clean(&message));
    CallError { kind, message, server: server.map(|s| s.name.clone()), tool: tool.map(str::to_owned), elapsed }
}

/// What `server` answers to `call` (of the tool, or the document, `what`), and
/// how long that took; or why it gave nothing, in words for the model and the
/// person.
async fn answered<T>(server: &Server, what: &str, cancel: Option<&CancellationToken>, call: impl Future<Output = Result<T, ServiceError>>) -> Result<(T, Duration), CallError> {
    let started = Instant::now();
    let failed = |kind, message| Err(fail(kind, message, Some(server), Some(what), started.elapsed()));
    let never = CancellationToken::new();
    // Dropping the call's future (a timeout, a cancel) sends the server
    // `notifications/cancelled`.
    let answer = tokio::select! {
        biased;
        _ = cancel.unwrap_or(&never).cancelled() => return failed(CallErrorKind::Cancelled, format!("Stopped before {} answered.", server.name)),
        answer = tokio::time::timeout(server.timeout, call) => answer,
    };
    match answer {
        Err(_) => failed(CallErrorKind::TimedOut, format!("{} gave no answer within {}, so Mike stopped the call.", server.name, seconds(server.timeout))),
        Ok(Err(ServiceError::McpError(e))) => failed(CallErrorKind::Server, format!("{} refused the call: {}", server.name, e.message)),
        Ok(Err(e)) if e.is_authorization_required() || e.auth_challenge().is_some() => {
            failed(CallErrorKind::Connection, format!("{} no longer takes Mike's token: the person has to sign in again, or renew its token file.", server.name))
        }
        Ok(Err(e)) => {
            let said = server.stderr.as_ref().and_then(Tail::last).map(|l| format!("; it said: {l}")).unwrap_or_default();
            failed(CallErrorKind::Connection, format!("The call to {} failed: {}{said}", server.name, connect::describe(&e)))
        }
        Ok(Ok(result)) => Ok((result, started.elapsed())),
    }
}

/// The policy for `tool` of a server with `config`: the settings' lists
/// first (refuse, then ask, then allow), then the server's hints.
fn policy(tool: &str, hints: Hints, config: &ServerConfig) -> Policy {
    let listed = |list: &[String]| list.iter().any(|n| n == tool);
    if listed(&config.refuse) {
        Policy::Refuse
    } else if listed(&config.ask) {
        Policy::Ask
    } else if listed(&config.allow) {
        Policy::Allow
    } else if hints.read_only == Some(true) && hints.destructive != Some(true) {
        // A tool that says it both changes nothing and destroys asks.
        Policy::Allow
    } else {
        Policy::Ask
    }
}

fn seconds(d: Duration) -> String {
    let s = d.as_secs_f64();
    if s.fract() == 0.0 { format!("{s:.0} s") } else { format!("{s:.1} s") }
}

/// Mike connects and calls from spawned tasks, so these futures must stay
/// `Send` and [`Mcp`] `Sync`: this stops the build when they aren't.
#[allow(dead_code)]
fn spawnable(mcp: &'static Mcp, servers: &'static [(String, ServerConfig)], cancel: &'static CancellationToken, options: &'static Options) {
    fn send<T: Send + 'static>(_: T) {}
    send(Mcp::connect(servers));
    send(mcp.call("", Value::Null, Consent::Given, Some(cancel)));
    send(mcp.read("", "", Some(cancel)));
    send(sign_in("", &servers[0].1, options, |_| {}));
}
