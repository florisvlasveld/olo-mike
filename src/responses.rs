//! OpenAI's Responses API, as Mike speaks it: a request sent, its answer
//! read as it streams in, what that used, and what goes back with the next
//! request. Commands ([`crate::brain`]) and jobs ([`crate::talk`]) both ask
//! through it.

use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cost::Usage;
use crate::journal::ModelCall;
use crate::providers::Server;
use crate::trouble::{Trouble, What};

/// How long somebody can wait.
pub(crate) struct Patience {
    /// For the whole answer.
    pub answer: Duration,
    /// Before a server that is busy is asked again: longer than this isn't
    /// worth it.
    pub busy: Duration,
}

/// A person waits for a command.
pub(crate) const COMMAND: Patience = Patience { answer: Duration::from_secs(60), busy: Duration::from_secs(3) };

/// A model on this computer reads slower: a small one on a laptop's processor
/// took 37 seconds for the first command and 10 for the next
/// (docs/MEASURED.md).
const COMMAND_HERE: Patience = Patience { answer: Duration::from_secs(180), ..COMMAND };

/// What a command waits for `server`. (Token Manager is here, and the model
/// it asks isn't.)
pub(crate) fn patience(server: &Server) -> &'static Patience {
    if server.here() && server.name != "olo" { &COMMAND_HERE } else { &COMMAND }
}

/// A job has minutes. It ends an answer itself when nothing comes any more.
pub(crate) const JOB: Patience = Patience { answer: Duration::from_secs(1800), busy: Duration::from_secs(30) };

/// Sends a request to `server` and returns its answer, to read as it streams
/// in; else what went wrong, and after how long it may be sent again, if that
/// makes sense.
pub(crate) fn send(server: &Server, model: &str, key: Option<&str>, body: &[u8], patience: &Patience) -> Result<Events, (Trouble, Option<Duration>)> {
    let request = agent(server).post(server.url()).config().timeout_global(Some(patience.answer)).build();
    let mut request = request.header("content-type", "application/json").header("accept", "text/event-stream");
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    match request.send(body) {
        Ok(reply) if reply.status().is_success() => Ok(Events { lines: BufReader::new(reply.into_body().into_reader()), server: server.clone() }),
        Ok(reply) => {
            let (status, wait) = (reply.status().as_u16(), wait(reply.headers(), patience.busy));
            let trouble = Trouble::refused(server, model, status, &reply.into_body().read_to_string().unwrap_or_default());
            let passes = trouble.what == What::Busy || matches!(status, 500 | 502 | 504);
            Err((trouble, wait.filter(|_| passes)))
        }
        // The server had closed the connection: over a new one it goes well.
        Err(e) => Err((Trouble::unreached(server, &e), hung_up(&e).then_some(Duration::ZERO))),
    }
}

/// The HTTP agent for a server: one for those on this computer and one for
/// the rest, as long as Mike runs, so a request can go over the connection the
/// one before it opened. A refusal's status isn't an error here, because its
/// body says why.
pub(crate) fn agent(server: &Server) -> &'static ureq::Agent {
    static HERE: OnceLock<ureq::Agent> = OnceLock::new();
    static AWAY: OnceLock<ureq::Agent> = OnceLock::new();
    let here = server.here();
    if here { &HERE } else { &AWAY }.get_or_init(|| new_agent(here))
}

/// How long a connection nobody uses is kept.
const IDLE: Duration = Duration::from_secs(300);

/// How long to wait before a server that is busy is asked again: what it
/// says itself, if that is no longer than `most`.
fn wait(headers: &ureq::http::HeaderMap, most: Duration) -> Option<Duration> {
    let asked = |name: &str, per_second: f64| headers.get(name)?.to_str().ok()?.trim().parse::<f64>().ok().map(|n| n / per_second);
    let seconds = asked("retry-after-ms", 1000.0).or_else(|| asked("retry-after", 1.0)).unwrap_or(0.5);
    (0.0..=most.as_secs_f64()).contains(&seconds).then(|| Duration::from_secs_f64(seconds))
}

/// The same for one that says it is busy while it answers, in its words
/// (“Please try again in 11.054s.”).
pub(crate) fn told_to_wait(words: &str, most: Duration) -> Option<Duration> {
    let asked = words.split_once("try again in ").and_then(|(_, rest)| {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let per_second = if rest[end..].starts_with("ms") { 1000.0 } else { 1.0 };
        rest[..end].parse::<f64>().ok().map(|n| n / per_second)
    });
    let seconds = asked.unwrap_or(2.0);
    (0.0..=most.as_secs_f64()).contains(&seconds).then(|| Duration::from_secs_f64(seconds))
}

/// Whether the server let go of the connection before it answered, as one
/// does that was idle for too long just as it is used again.
pub(crate) fn hung_up(e: &ureq::Error) -> bool {
    use std::io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, UnexpectedEof};
    matches!(e, ureq::Error::Io(e) if matches!(e.kind(), BrokenPipe | ConnectionAborted | ConnectionReset | UnexpectedEof))
}

fn new_agent(here: bool) -> ureq::Agent {
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(2)))
        .max_idle_age(IDLE)
        .timeout_global(Some(COMMAND.answer))
        .user_agent(concat!("mike/", env!("CARGO_PKG_VERSION")))
        // Uncompressed: a compressed stream can hold an event back until
        // more comes, and each tool call is acted on the moment it is in.
        .accept_encoding("");
    // A server on this computer is reached directly, never through a proxy
    // the environment names (ureq takes HTTPS_PROXY for every request).
    if here {
        config = config.proxy(None);
    }
    config.build().into()
}

/// An answer as it streams in: server-sent events, each a `data:` line of
/// JSON.
pub(crate) struct Events {
    lines: BufReader<ureq::BodyReader<'static>>,
    server: Server,
}

impl Events {
    /// The next event; None at the end. Read to there, the connection can
    /// carry the next request, and Token Manager sees `response.completed`,
    /// where it counts the tokens used.
    pub fn next(&mut self) -> Result<Option<Value>, Trouble> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.lines.read_line(&mut line).map_err(|e| Trouble::broke(&self.server, &e))? == 0 {
                return Ok(None);
            }
            if let Some(event) = line.strip_prefix("data:").and_then(|data| serde_json::from_str(data.trim()).ok()) {
                return Ok(Some(event));
            }
        }
    }
}

/// What an event says went wrong with the answer.
pub(crate) fn failed(server: &Server, model: &str, event: &Value) -> Option<Trouble> {
    match event["type"].as_str()? {
        "response.failed" => Some(Trouble::failed(server, model, &event["response"]["error"])),
        "error" => Some(Trouble::failed(server, model, event)),
        _ => None,
    }
}

/// What an answer used, as far as it has come in.
#[derive(Debug, Default)]
pub(crate) struct Count {
    /// The API's id for the answer.
    id: Option<String>,
    /// What the server says it used, which comes at the end, and what it
    /// says that cost (OpenRouter does).
    used: Option<Usage>,
    cost: Option<f64>,
    /// The size of the request, and of the items that came, in bytes.
    sent: usize,
    came: usize,
    /// The request before it in the same conversation: its tokens, and its
    /// size.
    before: (i64, usize),
    /// Web searches. (Opening a page it found costs nothing apart.)
    pub searches: i64,
}

impl Count {
    /// Of the answer to a request of `sent` bytes.
    pub fn new(sent: usize) -> Count {
        Count { sent, ..Count::default() }
    }

    /// The same, for one that carries on after `before`.
    pub fn after(before: (i64, usize), sent: usize) -> Count {
        Count { sent, before, ..Count::default() }
    }

    /// What the next request in the conversation carries on after.
    pub fn carried(&self) -> (i64, usize) {
        let u = self.usage();
        (u.input + u.cache_read + u.cache_write, self.sent)
    }

    pub fn take(&mut self, event: &Value) {
        // (An answer that was cut off or failed says it too.)
        let response = &event["response"];
        self.id = response["id"].as_str().map(str::to_owned).or(self.id.take());
        self.used = used(&response["usage"]).or(self.used);
        self.cost = cost(&response["usage"]).or(self.cost);
        match event["type"].as_str() {
            Some("response.output_item.done") => {
                let item = &event["item"];
                self.came += item.to_string().len();
                let searched = item["type"] == "web_search_call" && item["status"] != "failed" && matches!(item["action"]["type"].as_str(), None | Some("search"));
                self.searches += i64::from(searched);
            }
            Some("response.completed" | "response.done") if self.came == 0 => self.came = response["output"].to_string().len(),
            _ => {}
        }
    }

    /// What it used. Where the server didn't say (it broke off, or never
    /// says), a guess of four bytes a token, so that it isn't counted as
    /// nothing; what the request before it held is then read from the cache.
    fn usage(&self) -> Usage {
        let guess = || Usage { input: self.sent.saturating_sub(self.before.1).div_ceil(4) as i64, output: self.came.div_ceil(4) as i64, cache_read: self.before.0, ..Usage::default() };
        Usage { web_searches: self.searches, ..self.used.unwrap_or_else(guess) }
    }

    /// The call it answers, for the journal.
    pub fn made(&self, server: &Server, model: &str, asked: Instant, error: Option<&Trouble>) -> ModelCall {
        let mut call = ModelCall::new(model, asked.elapsed().as_millis() as u64, self.usage(), &crate::settings::get().prices);
        if server.free {
            (call.cost, call.free) = (0.0, true);
        } else if let Some(cost) = self.cost {
            call.cost = cost;
        }
        ModelCall { request_id: self.id.clone(), error: error.map(Trouble::whole), ..call }
    }
}

/// What an answer used, from its `usage`. The API's `input_tokens` has in it
/// what was read from the cache and what was written to it, which cost
/// otherwise and are counted apart.
fn used(usage: &Value) -> Option<Usage> {
    let count = |v: &Value| v.as_i64().unwrap_or(0).max(0);
    let input = usage["input_tokens"].as_i64()?.max(0);
    let details = &usage["input_tokens_details"];
    let (cache_read, cache_write) = (count(&details["cached_tokens"]), count(&details["cache_write_tokens"]));
    Some(Usage { input: (input - cache_read - cache_write).max(0), output: count(&usage["output_tokens"]), cache_read, cache_write, web_searches: 0 })
}

/// What OpenRouter says an answer cost, in dollars; with a key of the
/// person's own there, what that key's maker asks comes on top.
fn cost(usage: &Value) -> Option<f64> {
    let own = usage["is_byok"].as_bool().unwrap_or(false).then(|| usage["cost_details"]["upstream_inference_cost"].as_f64()).flatten().unwrap_or(0.0);
    Some(usage["cost"].as_f64()? + own).filter(|c| c.is_finite() && *c >= 0.0)
}

/// The effort to ask `model` for. OpenAI's own server takes max for each of
/// these. Elsewhere it isn't known, and Olo's AI features send xhigh through
/// Token Manager.
pub(crate) fn effort<'a>(server: &Server, model: &str, effort: &'a str) -> &'a str {
    match effort {
        "max" if !(server.name == "openai" && model.starts_with("gpt-6")) && model != "gpt-6.3-astra" => "xhigh",
        effort => effort,
    }
}

/// An output item as the next request carries it back. The server keeps
/// nothing (`store: false`), so no item can be looked up by its id; they
/// go back without ids, as Codex sends its own. Reasoning goes back sealed,
/// as it came, or not at all.
pub(crate) fn echo(item: Value) -> Option<Value> {
    // What some have and the API wants back where it was: the service a tool
    // is of, and whether words were the answer or said on the way.
    let with = |mut back: Value, field: &str| {
        if item[field].is_string() {
            back[field] = item[field].clone();
        }
        back
    };
    Some(match item["type"].as_str()? {
        "reasoning" => {
            let sealed = item.get("encrypted_content").filter(|c| c.is_string())?;
            let summary = item.get("summary").cloned().unwrap_or_else(|| json!([]));
            json!({"type": "reasoning", "summary": summary, "encrypted_content": sealed})
        }
        "function_call" => with(json!({"type": "function_call", "call_id": item["call_id"], "name": item["name"], "arguments": item["arguments"]}), "namespace"),
        "message" => with(json!({"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": words_of(&item)}]}), "phase"),
        _ => {
            let mut item = item;
            if let Some(o) = item.as_object_mut() {
                o.remove("id");
            }
            item
        }
    })
}

/// The tool a function call names, and its arguments.
pub(crate) fn tool_call(item: &Value) -> (&str, Value) {
    (item["name"].as_str().unwrap_or(""), serde_json::from_str(item["arguments"].as_str().unwrap_or("")).unwrap_or_default())
}

/// The words of a message item.
pub(crate) fn words_of(item: &Value) -> String {
    item["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "output_text").filter_map(|c| c["text"].as_str()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn waits_as_long_as_it_is_told() {
        let headers = |name: &'static str, value: &'static str| ureq::http::HeaderMap::from_iter([(ureq::http::HeaderName::from_static(name), ureq::http::HeaderValue::from_static(value))]);
        let (command, job) = (COMMAND.busy, JOB.busy);
        assert_eq!(wait(&headers("retry-after", "2"), command), Some(Duration::from_secs(2)));
        assert_eq!(wait(&headers("retry-after-ms", "250"), command), Some(Duration::from_millis(250)));
        assert_eq!((wait(&headers("retry-after", "3600"), job), wait(&headers("retry-after", "-1"), command)), (None, None));
        assert_eq!((wait(&headers("retry-after", "20"), command), wait(&headers("retry-after", "20"), job)), (None, Some(Duration::from_secs(20))));
        assert_eq!(wait(&ureq::http::HeaderMap::new(), command), Some(Duration::from_millis(500)));
        assert_eq!(told_to_wait("Rate limit reached. Please try again in 11.054s. Visit", job), Some(Duration::from_secs_f64(11.054)));
        assert_eq!((told_to_wait("Please try again in 120ms.", job), told_to_wait("Please try again in 90s.", job)), (Some(Duration::from_millis(120)), None));
        assert_eq!(told_to_wait("Slow down.", job), Some(Duration::from_secs(2)));
    }

    /// A model on this computer gets longer. Token Manager's is elsewhere.
    #[test]
    fn a_model_here_gets_longer() {
        let answer = |name: &str| patience(&Server::known(name).unwrap()).answer.as_secs();
        assert_eq!((answer("ollama"), answer("olo"), answer("openai")), (180, 60, 60));
    }

    #[test]
    fn a_reply_may_say_what_it_cost() {
        assert_eq!(cost(&json!({"input_tokens": 9, "cost": 0.0012})), Some(0.0012));
        assert_eq!(cost(&json!({"cost": 0.25, "is_byok": true, "cost_details": {"upstream_inference_cost": 1.0}})), Some(1.25));
        assert_eq!(cost(&json!({"cost": 0.25, "is_byok": false, "cost_details": {"upstream_inference_cost": 0.25}})), Some(0.25));
        assert_eq!((cost(&json!({"input_tokens": 9})), cost(&json!({"cost": -1.0}))), (None, None));
    }

    /// Each kind of item goes back as the API wants it: without its id, with
    /// what belongs to it.
    #[test]
    fn items_go_back_without_their_ids() {
        let back = |item: Value| echo(item).unwrap();
        assert_eq!(echo(json!({"type": "reasoning", "id": "rs_1", "summary": []})), None);
        let call = json!({"type": "function_call", "call_id": "c", "name": "notes__lookup", "arguments": "{}", "namespace": "notes"});
        let came = |mut item: Value| {
            (item["id"], item["status"]) = (json!("x_1"), json!("completed"));
            item
        };
        assert_eq!(back(came(call.clone())), call);
        let said = json!({"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Hm."}], "phase": "commentary"});
        assert_eq!(back(came(said.clone())), said);
        let search = json!({"type": "web_search_call", "status": "completed", "action": {"type": "search", "query": "patience"}});
        assert_eq!(back(came(search.clone())), search);
    }

    /// An answer nobody waits for any more is counted at a guess: what the
    /// one before it held comes from the cache, and its searches cost.
    #[test]
    fn what_never_ended_is_guessed() {
        let mut count = Count::after((10_000, 50_000), 54_000);
        for action in ["search", "open_page"] {
            count.take(&json!({"type": "response.output_item.done", "item": {"type": "web_search_call", "status": "completed", "action": {"type": action}}}));
        }
        let u = count.usage();
        assert_eq!((u.input, u.cache_read, u.web_searches), (1000, 10_000, 1));
        count.take(&json!({"type": "response.completed", "response": {"usage": {"input_tokens": 12_000, "input_tokens_details": {"cached_tokens": 9000}, "output_tokens": 5}}}));
        assert_eq!(count.usage(), Usage { input: 3000, output: 5, cache_read: 9000, cache_write: 0, web_searches: 1 });
        assert_eq!(count.carried(), (12_000, 54_000));
    }
}
