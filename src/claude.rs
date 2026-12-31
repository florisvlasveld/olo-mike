//! The model path with Claude, through Anthropic's official SDK: the same
//! screen text, tools and actions as the Responses path in `brain.rs`, on
//! the Messages API.
//!
//! The key is the first found of: `ANTHROPIC_API_KEY` (or the SDK's other
//! variables) in Mike's environment, the file `~/.config/mike/anthropic-key`
//! (only its owner may read it), an `ant auth login` sign-in. It never goes
//! in a log or an event.
//!
//! Every reply is counted as it comes, also one that is thrown away or that
//! breaks off: Anthropic asks money for those too.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anthropic::credentials::profiles::{Authentication, ConfigDir};
use anthropic::types::beta::messages::{
    BetaCacheControlEphemeral, BetaContentBlock, BetaContentBlockDelta, BetaContentBlockStartEventContentBlock as Begun, BetaEffortLevel, BetaFallbacksParam, BetaMessage, BetaMessageParam,
    BetaMessageStreamEvent, BetaOutputConfig, BetaServerToolUseBlockName, BetaStopReason, BetaTextBlockParam, BetaThinkingConfigDisabled, BetaTool, BetaToolChoiceAuto, BetaToolInputSchema,
    BetaToolUnion, BetaUsage, MessageCreateParams,
};
use anthropic::types::models::ModelRetrieveParams;
use anthropic::{Client, ClientBuilder, StreamError};

use crate::brain::{self, Acting, Brain, FirstCall, Outcome, Provider};
use crate::cost::Usage;
use crate::journal::ModelCall;
use crate::screen::{Action, Context};
use crate::trouble::{Trouble, What};

/// The file a person saves a Platform API key in.
/// `MIKE_CONFIG_HOME` says where Mike's own settings are when
/// `XDG_CONFIG_HOME` points elsewhere for the apps it starts (as
/// `tools/run-tasks` does, so they don't change the person's settings).
pub fn key_file() -> PathBuf {
    let config = std::env::var_os("MIKE_CONFIG_HOME")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    config.join("mike/anthropic-key")
}

/// Whether Mike has a way to reach Claude: a variable, the file, or a sign-in.
pub fn has_credential() -> bool {
    ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty())) || key_file().is_file() || signed_in()
}

/// Whether there is an `ant auth login` sign-in, where the SDK looks for one.
pub fn signed_in() -> bool {
    ConfigDir::from_env().is_ok_and(|dir| signed_in_at(&dir))
}

/// A profile alone is no sign-in: signing out leaves it there.
fn signed_in_at(dir: &ConfigDir) -> bool {
    let Ok(name) = dir.active_profile() else { return false };
    dir.load(&name).is_ok_and(|profile| match profile.authentication {
        // (The SDK finds the home folder in a path by itself.)
        Authentication::UserOAuth(login) => login.credentials_path.map_or_else(|| dir.path().join(format!("credentials/{name}.json")).is_file(), |p| p.starts_with("~") || p.is_file()),
        Authentication::OidcFederation(_) => true,
        _ => false,
    })
}

/// A client, and where its credential came from (for the person; never the
/// credential itself).
fn client() -> Result<(Client, String), String> {
    // A spoken command waits on every call: give up rather than hang.
    client_with(Duration::from_secs(60))
}

/// A client whose calls may take `timeout`.
fn client_with(timeout: Duration) -> Result<(Client, String), String> {
    let from_env = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()));
    if from_env {
        let c = ClientBuilder::from_env().timeout(timeout).build().map_err(|e| e.to_string())?;
        return Ok((c, "the environment".into()));
    }
    let file = key_file();
    if file.is_file() {
        let c = Client::builder().api_key(crate::settings::secret(&file)?).timeout(timeout).build().map_err(|e| e.to_string())?;
        return Ok((c, file.display().to_string()));
    }
    let c = ClientBuilder::from_env().timeout(timeout).build().map_err(|e| e.to_string())?;
    Ok((c, "the ant sign-in".into()))
}

fn effort(level: &str) -> BetaEffortLevel {
    match level {
        "medium" => BetaEffortLevel::Medium,
        "high" => BetaEffortLevel::High,
        "xhigh" => BetaEffortLevel::XHigh,
        "max" => BetaEffortLevel::Max,
        _ => BetaEffortLevel::Low,
    }
}

/// What an error of the SDK's is, when `model` was asked.
fn trouble(model: &str, e: impl Into<anthropic::Error>) -> Trouble {
    use anthropic::{ApiErrorKind as Kind, Error};
    let e = e.into();
    let why = e.to_string();
    let what = match &e {
        // (Said with a 400, and in words alone.)
        Error::Api(_) if why.contains("credit balance") => What::Credit,
        Error::Api(api) => match api.kind() {
            Kind::Authentication => What::Key,
            Kind::PaymentRequired => What::Credit,
            Kind::NotFound => return Trouble::no_model("Claude", model, why),
            Kind::RateLimit | Kind::ServiceUnavailable | Kind::Overloaded => What::Busy,
            _ => What::Other,
        },
        Error::Event(event) if matches!(event.kind(), Kind::RateLimit | Kind::Overloaded) => What::Busy,
        Error::Timeout(t) if !t.is_connect() => What::Busy,
        Error::Timeout(_) => What::Network,
        Error::Connection(c) if c.is_connect() => What::Network,
        _ => What::Other,
    };
    Trouble::new(what, "Claude", why)
}

/// [`Brain::run`] with Claude: what it does and spends is in `acting`, also
/// when it fails.
pub(crate) fn run(brain: &Brain, said: &str, acting: &mut Acting, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> Result<(), Trouble> {
    let session = session()?;
    session.rt.block_on(run_async(brain, &session.client, &session.source, said, acting, confirm, events))
}

/// Why there is no client: without a way in, that is what is missing.
fn no_key(e: String) -> Trouble {
    if has_credential() && !key_file().is_file() { e.into() } else { Trouble::new(What::NoKey, "Claude", e) }
}

static SESSION: OnceLock<Session> = OnceLock::new();
static WORKER: OnceLock<Client> = OnceLock::new();

/// The worker's client: its calls think and search the web, so they may
/// take minutes where the operator's take a second.
pub(crate) fn worker_client() -> Result<&'static Client, Trouble> {
    if let Some(c) = WORKER.get() {
        return Ok(c);
    }
    let (c, _) = client_with(Duration::from_secs(300)).map_err(no_key)?;
    Ok(WORKER.get_or_init(|| c))
}

/// The client for every command while Mike runs, so its connection to
/// Anthropic stays open between them.
pub fn session() -> Result<&'static Session, Trouble> {
    if let Some(s) = SESSION.get() {
        return Ok(s);
    }
    let s = Session::open().map_err(no_key)?;
    Ok(SESSION.get_or_init(|| s))
}

/// [`Brain::connect`] with Claude.
pub(crate) fn warm(model: &str) -> Result<(), Trouble> {
    let s = session()?;
    s.rt.block_on(async { s.client.models().retrieve(ModelRetrieveParams::new(model)).await.map(|_| ()).map_err(|e| trouble(model, e)) })
}

async fn run_async(
    brain: &Brain,
    client: &Client,
    source: &str,
    said: &str,
    acting: &mut Acting<'_>,
    confirm: &mut dyn FnMut(&Action, &str) -> bool,
    events: &mut dyn FnMut(&str),
) -> Result<(), Trouble> {
    events(&format!("Claude {} at {} effort{}, key from {source}", brain.model, brain.effort, if brain.thinking_off { ", no thinking" } else { "" }));
    // Every tool call goes through `Acting`, as the Responses path's do: the
    // same guard, the same yes from the person, the same events.
    let mut params = request(brain, said, &acting.ctx, true, true);
    let asked = Instant::now();
    let mut steps = 0;
    loop {
        let t = Instant::now();
        let mut reply = ask(client, &params, &brain.model, &mut acting.out).await?;
        let took = t.elapsed().as_millis() as u64;
        acting.out.ms_model.push(took);
        events(&format!("model {took} ms"));
        // Blocks before the last fallback came from a model that refused:
        // the API takes them back only without them.
        if let Some(i) = reply.content.iter().rposition(|b| b.kind() == "fallback") {
            reply.content.drain(..i);
        }
        reply.content.retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));
        if reply.stop_reason != Some(BetaStopReason::ToolUse) {
            let text = reply.text();
            if !text.trim().is_empty() {
                acting.out.said = Some(text.trim().to_owned());
            }
            break;
        }
        acting.out.ms_first_call.get_or_insert(asked.elapsed().as_millis() as u64);
        let mut results = Vec::new();
        let mut finished = false;
        for call in reply.tool_uses() {
            if finished || steps >= brain.max_steps {
                results.push(call.error_result("Not done: the run had ended."));
                continue;
            }
            match acting.call(&call.name, &call.input, confirm, events) {
                None => {
                    results.push(call.result("Done."));
                    finished = true;
                }
                Some(told) => {
                    steps += 1;
                    results.push(call.result(told));
                }
            }
        }
        if finished || steps >= brain.max_steps {
            break;
        }
        params = params.add_message(reply).add_message(BetaMessageParam::user(results));
    }
    Ok(())
}

/// Sends `ctx`'s screen ahead for `brain`'s model, when that helps: Opus
/// and Sonnet answered about 220 ms sooner with the screen cached, Haiku
/// no sooner (docs/MEASURED.md). Returns the call, for the journal, if it
/// sent it.
pub fn prewarm_if_it_helps(brain: &Brain, ctx: &Context) -> Result<Option<ModelCall>, Trouble> {
    if brain.provider != Provider::Claude || brain.model.starts_with("claude-haiku") {
        return Ok(None);
    }
    let (ms, usage) = session()?.prewarm(brain, ctx)?;
    Ok(Some(ModelCall::new(&brain.model, ms, usage, &crate::settings::get().prices)))
}

/// Whether the model answers without thinking: Haiku doesn't, unless
/// `MIKE_THINKING=on`, as it was right as often that way and its slowest
/// answers came sooner. Only Haiku can be asked not to think.
pub(crate) fn thinking_off(model: &str) -> bool {
    model.starts_with("claude-haiku") && !crate::settings::get().models.operator_thinking
}

/// The first request for `said` on the screen `ctx`. What stays the same
/// from call to call comes first (tools, then the instructions), so the
/// prompt cache holds it.
fn request(brain: &Brain, said: &str, ctx: &Context, run_cache: bool, screen_cache: bool) -> MessageCreateParams {
    let tools: Vec<BetaToolUnion> = brain::tools().into_iter().map(|t| BetaTool::new(t.name, BetaToolInputSchema::from_raw(t.schema)).description(t.description).strict(true).into()).collect();
    // The screen before the words. With a breakpoint after it, a screen
    // sent ahead ([`Session::prewarm`]) is read from the cache.
    let first = if screen_cache {
        BetaMessageParam::user(vec![BetaTextBlockParam::new(brain::screen_text(ctx)).cache_control(BetaCacheControlEphemeral::new()), BetaTextBlockParam::new(brain::said_text(said, &brain.notes))])
    } else {
        BetaMessageParam::user(brain::user_text(ctx, said, &brain.notes))
    };
    let mut params = MessageCreateParams::new(brain.model.as_str(), [first], 8000)
        // A breakpoint on the instructions caches them and the tools before
        // them: the same in every request Mike makes. The one at the top
        // level follows the end of the run, for its next call.
        .system([BetaTextBlockParam::new(brain::INSTRUCTIONS).cache_control(BetaCacheControlEphemeral::new())])
        .tools(tools)
        .tool_choice(BetaToolChoiceAuto::new().disable_parallel_tool_use(true))
        .output_config(BetaOutputConfig::new().effort(effort(&brain.effort)));
    if run_cache {
        params = params.cache_control(BetaCacheControlEphemeral::new());
    }
    // Only Haiku can think not at all (at high effort or below).
    if brain.thinking_off && brain.model.starts_with("claude-haiku") {
        params = params.thinking(BetaThinkingConfigDisabled::new());
    }
    // If the model refuses, another one answers (Haiku has no fallback).
    if !brain.model.starts_with("claude-haiku") {
        params = params.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default);
    }
    params
}

impl From<&BetaUsage> for Usage {
    fn from(u: &BetaUsage) -> Usage {
        Usage {
            input: u.input_tokens,
            output: u.output_tokens,
            cache_read: u.cache_read_input_tokens.unwrap_or(0),
            cache_write: u.cache_creation_input_tokens.unwrap_or(0),
            web_searches: u.server_tool_use.as_ref().map_or(0, |s| s.web_search_requests),
        }
    }
}

/// The call `reply` answered (as far as it came), for the journal.
fn made(model: &str, since: Instant, reply: &BetaMessage) -> ModelCall {
    let call = ModelCall::new(model, since.elapsed().as_millis() as u64, (&reply.usage).into(), &crate::settings::get().prices);
    ModelCall { request_id: Some(reply.id.clone()), ..call }
}

/// One client and one connection for many calls, as Mike keeps them while it
/// runs, for comparing models on the same commands.
pub struct Session {
    rt: tokio::runtime::Runtime,
    client: Client,
    pub source: String,
}

impl Session {
    /// The runtime jobs run on, beside the operator's calls.
    pub fn runtime(&self) -> &tokio::runtime::Runtime {
        &self.rt
    }

    pub fn open() -> Result<Session, String> {
        // Two threads of its own, so a screen can be sent ahead from one
        // thread while another waits on the speech model.
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
        let (client, source) = client()?;
        Ok(Session { rt, client, source })
    }

    /// Sends the screen ahead of the person's words (`max_tokens: 0`: read
    /// and cached, not answered), so the call that follows reads it from
    /// the cache. Its time, and the tokens it used.
    pub fn prewarm(&self, brain: &Brain, ctx: &Context) -> Result<(u64, Usage), Trouble> {
        let full = request(brain, "", ctx, false, true);
        // The same request, but for the screen alone and with nothing to
        // write: the tools, instructions and settings must match the real
        // one's for its cache to be read.
        let screen = BetaMessageParam::user(vec![BetaTextBlockParam::new(brain::screen_text(ctx)).cache_control(BetaCacheControlEphemeral::new())]);
        let params = full.messages([screen]).max_tokens(0);
        self.rt.block_on(async {
            let t = Instant::now();
            let reply = self.client.beta().messages().create(&params).await.map_err(|e| trouble(&brain.model, e))?;
            Ok((t.elapsed().as_millis() as u64, (&reply.usage).into()))
        })
    }

    /// [`Brain::first_call`] with Claude.
    pub(crate) fn first_call(&self, brain: &Brain, said: &str, ctx: &Context, screen_cache: bool) -> Result<FirstCall, Trouble> {
        // One call only: nothing follows to read the run's cache, and a later
        // run of the same command would read all of this one's.
        let params = request(brain, said, ctx, false, screen_cache);
        self.rt.block_on(async {
            // Streamed, to see when Claude began to answer (the first event,
            // once the prompt is read) and when its first block began.
            let t = Instant::now();
            let mut stream = self.client.beta().messages().create_stream(&params).accumulate().await.map_err(|e| trouble(&brain.model, e))?;
            let (mut first_event, mut first_block) = (None, None);
            while let Some(event) = stream.try_next().await.map_err(|e| trouble(&brain.model, e))? {
                first_event.get_or_insert(t.elapsed().as_millis() as u64);
                if matches!(event, BetaMessageStreamEvent::ContentBlockStart(_)) {
                    first_block.get_or_insert(t.elapsed().as_millis() as u64);
                }
            }
            let reply = stream.final_message().await.map_err(|e| trouble(&brain.model, e))?;
            let ms = t.elapsed().as_millis() as u64;
            let made = made(&brain.model, t, &reply);
            let call = if reply.stop_reason == Some(BetaStopReason::ToolUse) { reply.tool_uses().next().map(|c| brain::action_for(&c.name, &c.input, ctx)) } else { None };
            let (first_event, first_block) = (first_event.unwrap_or(ms), first_block.unwrap_or(ms));
            Ok(FirstCall { call, broke: false, text: reply.text().trim().to_owned(), ms, usage: made.usage, cost: made.cost, first_event, first_block })
        })
    }
}

/// One call. A strict tool call that didn't match its schema is thrown away
/// and asked again once, as the API advises; none of its calls are run. Each
/// reply is counted in `out`.
async fn ask(client: &Client, params: &MessageCreateParams, model: &str, out: &mut Outcome) -> Result<BetaMessage, Trouble> {
    let mut tries = 0;
    loop {
        let t = Instant::now();
        let reply = client.beta().messages().create(params).await.map_err(|e| trouble(model, e))?;
        out.count(made(model, t, &reply));
        if !unmatched(&reply) || tries == 1 {
            return Ok(reply);
        }
        tries += 1;
    }
}

fn unmatched(reply: &BetaMessage) -> bool {
    reply.stop_details.as_ref().is_some_and(|d| d.kind() == "schema_enforcement_failed")
}

/// What a reply tells of itself while it streams in, for the line that says
/// what a job does now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Heard {
    /// What Claude is thinking about, in a few words.
    Title(String),
    /// It searches the web for this.
    Search(String),
    /// A search has its result.
    Found,
}

/// [`ask`], streamed: `hear` is told what the reply shows as it comes in. A
/// reply that breaks off halfway is asked for again once too: the SDK only
/// does that for one that never began. `spent` has each reply's call as far
/// as it has come, for when nobody waits for its end.
pub(crate) async fn follow(client: &Client, params: &MessageCreateParams, model: &str, spent: &Mutex<Vec<ModelCall>>, hear: impl Fn(Heard)) -> Result<BetaMessage, Trouble> {
    let mut tries = 0;
    loop {
        let (t, mut counted) = (Instant::now(), None);
        // What a reply has used comes at its start, and again at its end.
        let mut count = |so_far: &BetaMessage| {
            let mut spent = spent.lock().unwrap();
            let at = *counted.get_or_insert(spent.len());
            spent.truncate(at);
            spent.push(made(model, t, so_far));
        };
        let mut stream = client.beta().messages().create_stream(params).accumulate().await.map_err(|e| trouble(model, e))?;
        let ended = loop {
            match stream.try_next().await {
                Ok(Some(event)) => {
                    if let Some(h) = heard(&event, stream.message_so_far()) {
                        hear(h);
                    }
                    if let (BetaMessageStreamEvent::MessageStart(_) | BetaMessageStreamEvent::MessageDelta(_), Some(so_far)) = (&event, stream.message_so_far()) {
                        count(so_far);
                    }
                }
                Ok(None) => break stream.final_message().await,
                Err(e) => break Err(e),
            }
        };
        if let (Some(at), Err(e)) = (counted, &ended) {
            spent.lock().unwrap()[at].error = Some(e.to_string());
        }
        let again = match &ended {
            Ok(reply) => unmatched(reply),
            Err(e) => matches!(e, StreamError::Event(_) | StreamError::Timeout(_) | StreamError::Connection(_)),
        };
        if !again || tries == 1 {
            return ended.map_err(|e| trouble(model, e));
        }
        tries += 1;
    }
}

fn heard(event: &BetaMessageStreamEvent, so_far: Option<&BetaMessage>) -> Option<Heard> {
    match event {
        // Each title comes whole, and ends in a new line; the empty ones
        // only keep the stream open.
        BetaMessageStreamEvent::ContentBlockDelta(e) => match &e.delta {
            BetaContentBlockDelta::Thinking(t) => Some(t.thinking.trim().trim_end_matches('.')).filter(|t| !t.is_empty()).map(|t| Heard::Title(t.to_owned())),
            _ => None,
        },
        // What it searches for is known once the call has come in.
        BetaMessageStreamEvent::ContentBlockStop(e) => match so_far?.content.get(usize::try_from(e.index).ok()?)? {
            BetaContentBlock::ServerToolUse(call) if call.name == BetaServerToolUseBlockName::WebSearch => Some(Heard::Search(call.input.get("query")?.as_str()?.trim().to_owned())),
            _ => None,
        },
        BetaMessageStreamEvent::ContentBlockStart(e) => matches!(e.content_block, Begun::WebSearchToolResult(_) | Begun::ToolSearchToolResult(_)).then_some(Heard::Found),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// `ant auth login` leaves a profile and, beside it, the sign-in, which
    /// signing out takes away again.
    #[test]
    fn an_ant_sign_in_is_noticed() {
        let scratch = crate::journal::tests::Scratch::new("ant");
        let dir = ConfigDir::new(&scratch.0);
        let put = |file: &str, text: &str| {
            let file = scratch.0.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        };
        assert!(!signed_in_at(&dir));
        put("configs/default.json", r#"{"version": "1.0", "authentication": {"type": "user_oauth"}}"#);
        assert!(!signed_in_at(&dir), "a profile without a sign-in");
        put("credentials/default.json", "{}");
        assert!(signed_in_at(&dir));
        put("active_config", "work");
        assert!(!signed_in_at(&dir), "another profile is the active one");
        put("configs/work.json", r#"{"version": "1.0", "authentication": {"type": "oidc_federation"}}"#);
        assert!(signed_in_at(&dir));
    }
}
