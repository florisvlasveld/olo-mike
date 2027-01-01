//! The model path: what was said and what is on the screen go to a model
//! with tools for each kind of [`Action`]; each tool call is done as soon as
//! it has streamed in, and the screen after it goes back to the model,
//! until it says it is done.
//!
//! The model is asked through one of two APIs ([`Provider`]): OpenAI's
//! Responses API, here and in [`crate::responses`], at one of the servers in
//! [`crate::providers`]; or Anthropic's Messages API, in [`crate::claude`].
//! Both give the model the same instructions,
//! screen and tools, and both should act through `Acting`, so the guard and
//! the person's yes work the same whichever model is asked.
//!
//! The Responses API keeps nothing here (`store: false`), so each request
//! carries the run so far: the person's words with the screen, each item
//! the model sent (its reasoning sealed, as it came) and what each of its
//! tool calls did.
//!
//! What a run did and spent is kept however it ends: [`Outcome`] has the
//! failure beside it.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;
use std::sync::Mutex;
use std::time::Instant;

use serde_json::{Value, json};

use crate::arrange::{Part, Placed};
use crate::cost::Usage;
use crate::diary;
use crate::guard;
use crate::hand;
use crate::journal::ModelCall;
use crate::point::Mark;
use crate::providers::Server;
use crate::responses::{self, Count, Events, echo, tool_call, words_of};
use crate::screen::{Acted, Action, CONTROLLED, Context, Desk, KeyCommand, Menus, Node, Target, Wait, Widget, WindowTree, clean, keeps_out, only_looks, refuses, window_line};
use crate::trouble::Trouble;

/// The model's instructions, the same in every request. With the tools,
/// they start each request the same way, so the server reads them from its
/// cache.
pub(crate) const INSTRUCTIONS: &str = "\
You work an Olo desktop for a person, who has said what they want done. Do it with your tools, on the screen their message describes.

- Use only what the screen shows: the apps, the focused app's menu commands, the windows and the focused window's widgets.
- Prefer a menu command (invoke). Else click or fill in a widget by its name as listed. Else press keys.
- Make one tool call at a time. Each answers with the screen after it: check it did what you meant before you go on.
- A widget listed with index=N shares its role and name with others in its window, shown or not: give that role and index. One listed without a name is found by its role (and index), with no name.
- Type what the person dictates as they said it. Never type a password.
- Don't ask the person anything, as they can't answer. If what they want is unclear or can't be done here, don't guess: say so.
- If the person said no to an action, stop. Don't do it another way.
- When they want something found out (on the web, in their mail, notes, calendar, chats or their company's data), text written \
for them (a quote, a paragraph, a reply), or a task of more than about ten actions (a folder for each month, a change to \
every file), call hand_off and nothing else: a worker does it in the background while they go on. Answer a short question \
you know the answer to with done.
- When they ask where something is, or how or where they can do something themselves, show them with point_at and don't do it \
for them. Open the window, page or tab it is in first if you must, but change nothing.
- Words meant for a running job (listed with the screen), such as a correction or more detail, go to it with steer.
- End with done, telling the person in a few words, in the language they spoke, what you did or why you didn't.";

/// Tells the operator which language `said` is in, when there was talk before
/// it: after a command in Dutch, Haiku went on in Dutch with a person who had
/// gone back to English.
pub fn goes_on(said: &str) -> Option<String> {
    let code = crate::tongue::goes_on_in(said)?;
    let (_, name, _) = crate::tongue::LANGUAGES.iter().find(|(c, ..)| *c == code)?;
    Some(format!("What they say now is in {name}: write all that is for them in {name}, whatever language was spoken before."))
}

/// What the operator is told when Mike listens to anything.
pub const OVERHEARD: &str = "Mike listens to everything that is said near it, so these words may have been said to someone else. When they plainly were, do nothing and call done with an empty message.";

/// How many apps, menu commands and widgets the model is told about when
/// the person has spoken, and how many widgets after an action. Every line
/// costs tokens the model reads before it answers.
const MOST_APPS: usize = 150;
const MOST_COMMANDS: usize = 200;
const MOST_WIDGETS: usize = 150;
const MOST_AFTER: usize = 60;
/// How many characters of a name or a value the model is shown, as
/// `olo-screen` cuts a name, and how many it gets of long texts when it asks
/// for them.
const SHOWN: usize = 80;
const MOST_TEXT: usize = 24_000;
/// A scroll, in pixels: a few lines, or most of a window.
const SCROLL: i32 = 400;
const SCROLL_FAR: i32 = 1200;

/// Which API the model is asked through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Provider {
    /// OpenAI's Responses API, at this server.
    Responses(Server),
    /// Anthropic's Messages API, with the person's Anthropic key
    /// ([`crate::claude`]).
    Claude,
}

/// Where the model is and how hard it thinks.
#[derive(Debug, Clone)]
pub struct Brain {
    pub provider: Provider,
    pub model: String,
    pub effort: String,
    /// The model answers without thinking first. Not every model can.
    pub thinking_off: bool,
    /// The most tool calls a run may make, not counting `done`.
    pub max_steps: usize,
    /// What the model is told beside the screen for this command: the
    /// conversation so far and the jobs running. Empty for none.
    pub notes: String,
}

/// How a run went.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// Each action and how it went: its time in ms, or why it failed or
    /// was refused.
    pub steps: Vec<(Action, Result<u64, String>)>,
    /// The model's last words to the person.
    pub said: Option<String>,
    /// From the request to the first tool call streamed in.
    pub ms_first_call: Option<u64>,
    /// For each request to the model, the time until its first tool call
    /// or words came in.
    pub ms_model: Vec<u64>,
    pub ms_total: u64,
    /// What the run's calls read and wrote, where the API says.
    pub tokens: Option<Tokens>,
    /// Work the model handed to the worker; the run ended there.
    pub hand_off: Option<HandOff>,
    /// Words the model passed to a running job; the run ended there.
    pub steer: Option<(u64, String)>,
    /// Where the model points; the run ended there, with what it said.
    pub point: Option<Mark>,
    /// What it wants kept for other days, or forgotten; the run ended there.
    pub keep: Option<Keep>,
    /// What it was last given of the diary.
    pub recalled: Option<diary::Found>,
    /// It wanted to look in the diary, and there is none; the run ended there.
    pub no_diary: bool,
    /// Each model call, with what it cost, for the journal.
    pub calls: Vec<ModelCall>,
    /// Why the run failed, when it did. What it did and spent until then is
    /// in the rest.
    pub error: Option<Trouble>,
}

impl Outcome {
    /// Counts a model call.
    pub(crate) fn count(&mut self, call: ModelCall) {
        self.tokens.get_or_insert_default().add(&call.usage);
        self.calls.push(call);
    }
}

/// What a model's first call did with a command: its first tool call
/// (mapped to an action, or why it couldn't be), any text, how long it took
/// and what it used.
pub struct FirstCall {
    pub call: Option<Result<ToolCall, String>>,
    /// Why the answer broke off, when it did. `call` has it in words.
    pub broke: Option<Trouble>,
    pub text: String,
    /// From the request to the whole answer.
    pub ms: u64,
    pub usage: Usage,
    pub cost: f64,
    /// When the first event came, and the first block of the answer.
    pub first_event: u64,
    pub first_block: u64,
}

/// Work for the worker ([`crate::worker`]), as the operator put it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct HandOff {
    pub task: String,
    pub title: String,
    pub kind: crate::jobs::Kind,
}

/// Tokens a run's model calls used, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct Tokens {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
}

impl Tokens {
    pub(crate) fn add(&mut self, u: &Usage) {
        self.input += u.input;
        self.output += u.output;
        self.cache_read += u.cache_read;
        self.cache_write += u.cache_write;
    }
}

impl Brain {
    /// The operator as the settings have it (their variables win over the
    /// file), or why there is none ([`crate::providers::operator`]). Unless
    /// they say otherwise it is Claude Haiku 5.5: on one-step commands it
    /// chose as well as Sonnet and Opus, as fast, for a 35th of Opus's price
    /// (docs/MEASURED.md).
    pub fn from_env() -> Result<Brain, Trouble> {
        let s = crate::settings::get();
        let (provider, model) = crate::providers::operator(s, crate::claude::has_credential())?;
        Ok(Brain::new(s, provider, model))
    }

    /// `model` of `provider`, asked as `s` says.
    pub fn new(s: &crate::settings::Settings, provider: Provider, model: String) -> Brain {
        use crate::settings::{Named, Source};
        let thinking_off = match provider {
            Provider::Claude => crate::claude::thinking_off(&model),
            // OpenAI's do as well without, Haiku does better so through
            // OpenRouter too, and one on this computer takes seconds more for
            // each command (docs/MEASURED.md). Elsewhere only when the person
            // says so: a server may not know “none”.
            Provider::Responses(ref server) => !s.models.operator_thinking && (matches!(&*server.name, "openai" | "openrouter" | "ollama") || s.source("models.operator_thinking") != Source::Default),
        };
        Brain { provider, model, thinking_off, effort: s.models.operator_effort.name().to_owned(), max_steps: s.limits.command_steps as usize, notes: String::new() }
    }

    /// Opens the connection before the person first speaks, by asking about
    /// the model (which costs nothing), so the first command doesn't wait
    /// for it.
    pub fn connect(&self) -> Result<(), Trouble> {
        let server = match &self.provider {
            Provider::Claude => return crate::claude::warm(&self.model),
            Provider::Responses(server) => server,
        };
        let mut request = responses::agent(server).get(server.under(&format!("models/{}", self.model)));
        if let Some(key) = server.key()? {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let reply = request.call().map_err(|e| Trouble::unreached(server, &e))?;
        let status = reply.status().as_u16();
        // (Read to its end, so the connection is there for the next. Not
        // every server knows this question.)
        let body = reply.into_body().read_to_string().unwrap_or_default();
        if status == 401 { Err(Trouble::refused(server, &self.model, status, &body)) } else { Ok(()) }
    }

    /// Does what `said` asks on `desk`. `confirm` is asked before an
    /// action [`crate::guard::risky`] names (with its reason); `events`
    /// hears what happens, a line at a time.
    pub fn run(&self, said: &str, desk: &dyn Desk, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> Outcome {
        let began = Instant::now();
        let mut acting = match Acting::new(desk) {
            Ok(acting) => acting,
            Err(e) => return Outcome { error: Some(e.into()), ..Outcome::default() },
        };
        let ended = match &self.provider {
            Provider::Claude => crate::claude::run(self, said, &mut acting, confirm, events),
            Provider::Responses(server) => self.respond(server, said, &mut acting, confirm, events),
        };
        Outcome { error: ended.err(), ms_total: ms(began), ..acting.out }
    }

    /// What the model makes of `said` on the screen `ctx`: its first answer,
    /// with nothing done. `warmed` says the screen was sent ahead.
    pub fn first_call(&self, said: &str, ctx: &Context, warmed: bool) -> Result<FirstCall, Trouble> {
        let server = match &self.provider {
            Provider::Claude => return crate::claude::session()?.first_call(self, said, ctx, warmed),
            Provider::Responses(server) => server,
        };
        let asked = Instant::now();
        let mut reply = self.ask(server, &function_tools(), &[self.first_message(ctx, said)])?;
        let (mut call, mut text) = (None, String::new());
        let ended = loop {
            match reply.item() {
                Ok(Some(item)) if item["type"] == "function_call" => {
                    let (name, args) = tool_call(&item);
                    call.get_or_insert_with(|| action_for(name, &args, ctx));
                }
                Ok(Some(item)) if item["type"] == "message" => text += &words_of(&item),
                Ok(Some(_)) => {}
                Ok(None) => break None,
                Err(e) => break Some(e),
            }
        };
        let made = reply.count.made(server, &self.model, asked, ended.as_ref());
        // One that broke off is no answer, but it was paid for.
        let call = ended.as_ref().map(|t| Err(t.whole())).or(call);
        let at = |t: Option<Instant>| t.map_or(made.ms, |t| (t - asked).as_millis() as u64);
        Ok(FirstCall { call, broke: ended, text: text.trim().to_owned(), ms: made.ms, usage: made.usage, cost: made.cost, first_event: at(reply.first_event), first_block: at(reply.first_block) })
    }

    /// The screen and the person's words, which start a run.
    fn first_message(&self, ctx: &Context, said: &str) -> Value {
        json!({"type": "message", "role": "user", "content": [{"type": "input_text", "text": user_text(ctx, said, &self.notes)}]})
    }

    /// [`Brain::run`] through the Responses API.
    fn respond(&self, server: &Server, said: &str, acting: &mut Acting, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> Result<(), Trouble> {
        let mut input = vec![self.first_message(&acting.ctx, said)];
        let tools = function_tools();
        let first = Instant::now();
        let mut calls = 0;
        loop {
            let asked = Instant::now();
            let mut reply = self.ask(server, &tools, &input)?;
            let (mut outputs, mut words) = (Vec::new(), String::new());
            let (mut heard, mut called, mut finished) = (false, false, false);
            let ended = loop {
                let item = match reply.item() {
                    Ok(Some(item)) => item,
                    Ok(None) => break Ok(()),
                    Err(e) => break Err(e),
                };
                let kind = item["type"].as_str().unwrap_or("").to_owned();
                if !heard && (kind == "function_call" || kind == "message") {
                    heard = true;
                    let took = ms(asked);
                    acting.out.ms_model.push(took);
                    events(&format!("model {took} ms"));
                }
                if kind == "message" {
                    words.push_str(&words_of(&item));
                } else if kind == "function_call" {
                    called = true;
                    // Act the moment the call is whole, while the rest of
                    // the answer streams in. The request asks for one call
                    // per answer; a call after done, or past the most
                    // steps, is skipped.
                    if !finished && calls < self.max_steps {
                        if acting.out.ms_first_call.is_none() {
                            acting.out.ms_first_call = Some(ms(first));
                        }
                        let (name, args) = tool_call(&item);
                        match acting.call(name, &args, confirm, events) {
                            Some(told) => {
                                calls += 1;
                                outputs.push(json!({"type": "function_call_output", "call_id": item["call_id"], "output": told}));
                            }
                            None => finished = true,
                        }
                    }
                }
                if let Some(back) = echo(item) {
                    input.push(back);
                }
            };
            acting.out.count(reply.count.made(server, &self.model, asked, ended.as_ref().err()));
            // Once the model has said it is done, how its answer ends
            // changes nothing.
            if finished {
                break;
            }
            ended?;
            if !called {
                acting.out.said = Some(words.trim().to_owned()).filter(|w| !w.is_empty());
                break;
            }
            if calls >= self.max_steps {
                events(&format!("stopped after {calls} steps, the most a run may take"));
                break;
            }
            input.extend(outputs);
        }
        Ok(())
    }

    /// Sends one request to the Responses API and returns its answer, to
    /// read as it streams in. A server that is busy, or that had closed the
    /// connection, is asked once more. So is a model that can't do without
    /// thinking, as Gemini's at OpenRouter, and Mike remembers that.
    fn ask(&self, server: &Server, tools: &Value, input: &[Value]) -> Result<Reply, Trouble> {
        let asked = format!("{} {}", server.name, self.model);
        let mut without = self.thinking_off && !MUST_THINK.lock().unwrap().contains(&asked);
        let effort = |without: bool| if without { "none" } else { responses::effort(server, &self.model, &self.effort) };
        let mut request = json!({
            "model": self.model,
            "instructions": INSTRUCTIONS,
            "tools": tools,
            "tool_choice": "auto",
            "parallel_tool_calls": false,
            "reasoning": {"effort": effort(without)},
            "input": input,
            "include": ["reasoning.encrypted_content"],
            "store": false,
            "stream": true,
            // Requests with the same key go where their shared start is
            // cached.
            "prompt_cache_key": "mike",
        });
        // OpenRouter passes the screen on to whoever runs the model: never to
        // one that trains on it, or that keeps it for more than finding abuse.
        if server.name == "openrouter" {
            request["provider"] = json!({"data_collection": "deny", "zdr": true});
        }
        // Claude keeps what it read only when asked to: up to here, for the
        // next step.
        if server.name == "openrouter" && self.model.starts_with("anthropic/") {
            request["cache_control"] = json!({"type": "ephemeral"});
        }
        let key = server.key()?;
        let mut body = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
        let mut again = true;
        loop {
            let (trouble, wait) = match responses::send(server, &self.model, key.as_deref(), &body, responses::patience(server)) {
                Ok(events) => {
                    let (server, model) = (server.clone(), self.model.clone());
                    return Ok(Reply { events, count: Count::new(body.len()), left: VecDeque::new(), items: 0, completed: false, first_event: None, first_block: None, server, model });
                }
                Err(e) => e,
            };
            if without && trouble.why().contains("easoning is mandatory") {
                MUST_THINK.lock().unwrap().push(asked.clone());
                without = false;
                request["reasoning"]["effort"] = effort(without).into();
                body = serde_json::to_vec(&request).map_err(|e| e.to_string())?;
                continue;
            }
            let Some(wait) = wait.filter(|_| std::mem::take(&mut again)) else { return Err(trouble) };
            std::thread::sleep(wait);
        }
    }
}

/// The models that refused to be asked without thinking, each after its
/// server's name, for as long as Mike runs.
static MUST_THINK: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What a run knows and has done, whichever API it asks: the screen as last
/// read (the guard and `start_app` go by it) and the outcome so far. Every
/// tool call goes through [`Acting::call`], so the guard and the person's
/// yes work the same for both APIs.
pub(crate) struct Acting<'a> {
    desk: &'a dyn Desk,
    pub(crate) ctx: Context,
    pub(crate) out: Outcome,
}

impl<'a> Acting<'a> {
    /// Reads the screen, to start a run on `desk`.
    pub(crate) fn new(desk: &'a dyn Desk) -> Result<Self, String> {
        Ok(Acting { desk, ctx: desk.context()?, out: Outcome::default() })
    }

    /// Carries out the tool call `name` with `args` if the guard and the
    /// person allow it, records it in `out.steps`, and returns what to tell
    /// the model. Returns None for `done`, after putting its words in
    /// `out.said`.
    pub(crate) fn call(&mut self, name: &str, args: &Value, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> Option<String> {
        if self.desk.went_on() {
            return None;
        }
        let told = self.does(name, args, confirm, events)?;
        // While the person has control nothing can be done, whatever the
        // model thinks of next.
        if matches!(self.out.steps.last(), Some((_, Err(why))) if why == CONTROLLED) {
            self.out.said = Some(CONTROLLED.into());
            return None;
        }
        Some(told)
    }

    fn does(&mut self, name: &str, args: &Value, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> Option<String> {
        if name == "start_app"
            && let Some(what) = args["name"].as_str()
        {
            if let Some(n) = what.trim().strip_prefix("diary ").and_then(|n| n.trim().parse::<usize>().ok()) {
                return Some(self.open_line(n, confirm, events));
            }
            match hand::named(what, &self.ctx) {
                Some(Ok(action)) => return Some(self.act(action, confirm, events)),
                Some(Err(why)) => {
                    events(&format!("✗ {why}"));
                    return Some(why);
                }
                None => {}
            }
        }
        let action = match action_for(name, args, &self.ctx) {
            Ok(ToolCall::Act(action)) => action,
            Ok(ToolCall::Done(words)) => {
                self.out.said = Some(words).filter(|w| !w.is_empty());
                return None;
            }
            Ok(ToolCall::HandOff(h)) => {
                events(&format!("→ handed over: {}", h.title));
                self.out.said = Some(h.title.clone());
                self.out.hand_off = Some(h);
                return None;
            }
            Ok(ToolCall::Steer(job, words)) => {
                events(&format!("→ to job {job}: {words}"));
                self.out.steer = Some((job, words));
                return None;
            }
            Ok(ToolCall::Recall(wants)) => {
                if diary::kept() != crate::settings::Diary::On {
                    events("→ asks for the diary, which there isn't");
                    self.out.no_diary = true;
                    return None;
                }
                let lines = match diary::read(&diary::file()) {
                    Ok(lines) => lines,
                    Err(e) => return Some(format!("The diary can't be read: {e}")),
                };
                let found = diary::find(&lines, &wants);
                events(&format!("→ looked in the diary: {} lines", found.lines.len()));
                let told = found.told(&wants);
                self.out.recalled = Some(found);
                return Some(told);
            }
            Ok(ToolCall::Keep(keep, words)) => {
                events(match keep {
                    Keep::Remember(_) => "→ to remember something",
                    Keep::Forget { .. } => "→ to forget something",
                });
                self.out.said = Some(words).filter(|w| !w.is_empty());
                self.out.keep = Some(keep);
                return None;
            }
            Ok(ToolCall::Point(mark, words)) => {
                events(&format!("→ points: {words}"));
                self.out.said = Some(words).filter(|w| !w.is_empty());
                self.out.point = Some(mark);
                return None;
            }
            Err(why) => {
                events(&format!("✗ {why}"));
                return Some(why);
            }
        };
        Some(self.act(action, confirm, events))
    }

    /// Opens again what line `n` of the diary, as the model was given it, was
    /// with, and says what came of each.
    fn open_line(&mut self, n: usize, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> String {
        /// A line may have been with more.
        const MOST: usize = 3;
        let line = self.out.recalled.as_ref().and_then(|found| found.lines.get(n.checked_sub(1)?)).cloned();
        let Some(line) = line else {
            let why = format!("There is no line {n}: recall the diary first.");
            events(&format!("✗ {why}"));
            return why;
        };
        let mut told = Vec::new();
        for thing in line.things.iter().filter(|t| t.opens()).take(MOST) {
            told.push(match hand::open(thing, &self.ctx) {
                Ok(action) => self.act(action, confirm, events),
                Err(why) => {
                    events(&format!("✗ {why}"));
                    why
                }
            });
        }
        if told.is_empty() { format!("Line {n} was with nothing that can be opened again.") } else { told.join("\n\n") }
    }

    /// Does `action` if the guard and the person allow it, and says what to
    /// tell the model.
    fn act(&mut self, action: Action, confirm: &mut dyn FnMut(&Action, &str) -> bool, events: &mut dyn FnMut(&str)) -> String {
        // What can't be done isn't asked about first.
        if let Some(why) = refuses(&action, &self.ctx.windows) {
            events(&format!("✗ {why}"));
            self.out.steps.push((action, Err(why.clone())));
            return why;
        }
        if let Some(reason) = guard::risky(&action, &self.ctx)
            && !confirm(&action, &reason)
        {
            events("✗ the person said no");
            self.out.steps.push((action, Err("the person said no".into())));
            return "The person said no.".into();
        }
        events(&format!("→ {}", action.describe()));
        let acted = match self.desk.act(&action, Wait::Settled) {
            Ok(acted) => acted,
            Err(e) => {
                events(&format!("✗ {e}"));
                let told = format!("That failed: {e}");
                self.out.steps.push((action, Err(e)));
                return told;
            }
        };
        if let Action::Does { app, .. } = &action {
            hand::used(app);
        }
        self.out.steps.push((action, Ok(acted.ms)));
        // The screen read again: the model is told it as the first screen
        // was, its next call is found on it, and the guard judges what is
        // there now (a file the last click selected, before Delete). An
        // app now in front comes with its menu commands, or Chrome's keys.
        let now = self.desk.context();
        let mut told = after_text(&acted, now.as_ref().ok());
        if let Ok(mut ctx) = now {
            guard::follow(&self.out.steps[self.out.steps.len() - 1].0, &self.ctx, &mut ctx);
            if ctx.menus.app_id != self.ctx.menus.app_id && !ctx.menus.entries.is_empty() {
                let _ = write!(told, "\n\n{}", menus_text(&ctx.menus));
            }
            let keys = ctx.key_commands();
            if !keys.is_empty() && keys != self.ctx.key_commands() {
                let _ = write!(told, "\n\n{}", keys_text(&ctx, keys));
            }
            self.ctx = ctx;
        }
        told
    }
}

/// A tool the model can call: its name, what it does, and its arguments as
/// a JSON Schema object that strict modes take (every property required,
/// one that can be left out nullable, nothing else allowed).
#[derive(Debug, Clone)]
pub(crate) struct ToolSpec {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) schema: Value,
}

/// The tools: one for each kind of [`Action`], and `done`.
pub(crate) fn tools() -> Vec<ToolSpec> {
    let text = json!({"type": "string"});
    let role = json!({"type": ["string", "null"], "description": "Its role as listed (Button, ListItem…), when another widget has the same name or it has none"});
    let name = json!({"type": ["string", "null"], "description": "Its name as listed, or null for a widget listed without one"});
    let tool = |name: &'static str, description: &'static str, properties: Value| {
        let required: Vec<String> = properties.as_object().map(|p| p.keys().cloned().collect()).unwrap_or_default();
        ToolSpec { name, description, schema: json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}) }
    };
    let mut tools = vec![
        tool(
            "invoke",
            "Choose one of the focused app's menu commands: what follows = in its list.",
            json!({"command": {"type": "string", "description": "The command's id, as listed after =: for “Save As… = save-as”, save-as"}}),
        ),
        tool(
            "click",
            "Click a widget of the focused window, found by its name as listed (or part of it).",
            json!({
                "name": name,
                "role": role,
                "index": {"type": ["integer", "null"], "description": "Which of the widgets with that role and name, from 0: the index=N listed"},
                "double": {"type": "boolean", "description": "A double-click, as to open a file or folder"},
            }),
        ),
        tool("set_text", "Click into a text field, found by its name, and replace its text.", json!({"name": name, "role": role, "text": text})),
        tool("type_text", "Type text where the keyboard focus is. A newline in it presses Return, which sends in a chat: there, Shift+Enter (press_keys) starts a new line.", json!({"text": text})),
        tool(
            "press_keys",
            "Press keys, one chord after another: Cmd+S, Enter, Esc, Tab, Down. Olo's keys are a Mac's in every app: Cmd+[ goes back in Chrome (never Alt+Left, which moves a word), Cmd+W closes a tab.",
            json!({"chords": {"type": "array", "items": text}}),
        ),
        tool("start_app", "Start an app, by its name under Apps.", json!({"name": text})),
        tool("switch_to", "Bring a window to the front and focus it, by its id.", json!({"window": {"type": "integer"}})),
        tool("close_window", "Close a window, by its id, or the focused one when null.", json!({"window": {"type": ["integer", "null"]}})),
        tool("hide_window", "Hide (minimize) a window, by its id, or the focused one when null; switch_to shows it again.", json!({"window": {"type": ["integer", "null"]}})),
        tool(
            "arrange_windows",
            "Put windows on parts of the screen: two side by side (left and right), one over the whole screen (full), three in thirds. Give all of them in one call.",
            json!({"places": {"type": "array", "items": {
                "type": "object",
                "properties": {"window": {"type": "integer", "description": "Its id"}, "part": {"type": "string", "enum": Part::NAMES}},
                "required": ["window", "part"],
                "additionalProperties": false
            }}}),
        ),
        tool("scroll", "Scroll the focused window: a few lines, or with far, most of a window.", json!({"direction": {"type": "string", "enum": ["up", "down"]}, "far": {"type": "boolean"}})),
        tool(
            "point_at",
            "Show the person where something is: a mark round it that stays until they clear it, and your words. Nothing is clicked. The run ends here.",
            json!({
                "command": {"type": ["string", "null"], "description": "For a menu command: its id, as listed after =. The mark leads them through its menus. Else null"},
                "name": name,
                "role": role,
                "index": {"type": ["integer", "null"], "description": "As for click"},
                "message": {"type": "string", "description": "What to do there, in a few words, in their language; for a menu command, the menus it is in"},
            }),
        ),
        tool(
            "hand_off",
            "Hand work to Mike's worker, which finds things out (the web, the person's own services), writes text for them, or takes many steps, in the background. The run ends here.",
            json!({
                "task": {"type": "string", "description": "The task in a sentence or two, with anything from the screen it needs"},
                "title": {"type": "string", "description": "Three to six words for the person, in their language: what is being done"},
                "kind": {"type": "string", "enum": ["find", "do"], "description": "find: look up or write something, also when the text goes in a mail or document that must be opened, or work in a connected service; do: many steps on the screen"}
            }),
        ),
        tool(
            "steer",
            "Pass the person's words to a running job they are meant for. The run ends here.",
            json!({"job": {"type": "integer"}, "words": {"type": "string", "description": "What they said, for the job"}}),
        ),
        tool("done", "Finish, with a few words for the person.", json!({"message": text})),
    ];
    if crate::settings::get().memory.told {
        tools.push(tool(
            "remember",
            "Finish as done does, and keep something for other days. For what the person asks you to remember; and for what they say in passing about how they like \
things or work, when it should change what you do another day (“I think purple is an ugly color”). Not what is only about now (“I love this song”), and not a thing to do once (“remember to \
call Robin at two”): that goes in their to-do app. Do what else they want first.",
            json!({
                "words": {"type": "string", "description": "Their own words for it, exactly as they said them, without “remember that”"},
                "this": {"type": "string", "description": "What “this” in their words is, when only the screen shows it. Else empty"},
                "about": {"type": "string", "enum": crate::memo::About::NAMES, "description": "private: about their health, beliefs or money; someone: about another person; else them"},
                "when": {"type": "array", "items": text, "description": "Five to ten words that a later command may have when this matters, in English and their language: for a color they dislike color, slide, theme, kleur, dia"},
                "replaces": {"type": "integer", "description": "The number of what they told you before that this changes, as listed. Else 0"},
                "message": {"type": "string", "description": "As in done, about what else you did or what else they asked. Empty when there was nothing else: they are told what is noted"},
            }),
        ));
    }
    tools.push(tool(
        "recall",
        "Look in the diary of what you and the person did on other days, when they ask about that or go back to it (“what did we do last week?”, “did we order that \
present?”, “when did I send that?”, “what was that hotel called?”, “where we left off on Friday”): use this first and not hand_off. You get its lines by day, and go on. Not for what the screen or this conversation has.",
        json!({
            "words": {"type": "array", "items": text, "description": "Two to eight single words that may be in it, in English and in their language, and names. None for all that was done in those days"},
            "from": {"type": "string", "description": "The first day, as 2027-01-31. Empty for any"},
            "to": {"type": "string", "description": "The last day. Empty for any"},
        }),
    ));
    tools.push(tool(
        "forget",
        "Finish as done does, and forget what the person told you before or what is in the diary, when they ask for that or take it back.",
        json!({
            "numbers": {"type": "array", "items": {"type": "integer"}, "description": "Which of what they told you, as listed. None when none of those is meant"},
            "diary": {"type": "array", "items": {"type": "integer"}, "description": "Which lines of the diary, by the numbers that recall gave: recall them first. Else none"},
            "message": {"type": "string", "description": "As in done, about what else you did. Else empty: they are told what is forgotten"},
        }),
    ));
    tools
}

/// The tools in the Responses API's shape: strict functions.
fn function_tools() -> Value {
    tools().into_iter().map(|t| json!({"type": "function", "name": t.name, "description": t.description, "strict": true, "parameters": t.schema})).collect()
}

/// What a model wants kept for other days, or forgotten: whether that is
/// done is decided in [`crate::memo`].
#[derive(Debug, Clone, PartialEq)]
pub enum Keep {
    Remember(crate::memo::Wants),
    /// The numbers of what it was told ([`crate::memo::given`]), and of the
    /// diary's lines it was given ([`crate::diary::Found::told`]).
    Forget { told: Vec<usize>, diary: Vec<usize> },
}

/// What a tool call asks for. (Public, as [`FirstCall`] hands it out.)
#[derive(Debug, Clone, PartialEq)]
pub enum ToolCall {
    Act(Action),
    /// The end, with the model's words for the person.
    Done(String),
    HandOff(HandOff),
    Steer(u64, String),
    /// What to look for in the diary: the model hears what there is.
    Recall(crate::diary::Wants),
    /// The end, and something to keep for other days, or to forget.
    Keep(Keep, String),
    /// Something shown to the person, with the model's words.
    Point(Mark, String),
}

/// Maps the tool call `name` with `args` to what it asks for, or to what
/// to tell the model when it can't be done as asked (an unknown app, a
/// missing argument).
pub(crate) fn action_for(name: &str, args: &Value, ctx: &Context) -> Result<ToolCall, String> {
    let text = |key: &str| args[key].as_str().map(str::to_owned).ok_or_else(|| format!("{name} needs {key}."));
    let target = || -> Result<Target, String> {
        let mut role = args["role"].as_str().map(str::trim).filter(|r| !r.is_empty()).map(str::to_owned);
        let mut called = args["name"].as_str().map(str::trim).unwrap_or("").to_owned();
        // A widget with no name, named by its role (“TextInput”), as every
        // model did before it could leave the name out.
        let nameless = ctx.focused.iter().flat_map(|t| &t.nodes).find(|n| n.name.as_deref().unwrap_or("").is_empty() && n.role.eq_ignore_ascii_case(&called));
        if let Some(n) = nameless
            && role.as_deref().is_none_or(|r| r.eq_ignore_ascii_case(&n.role))
        {
            role = Some(n.role.clone());
            called.clear();
        }
        if called.is_empty() && role.is_none() {
            return Err(format!("{name} needs the widget's name, or its role when it has none."));
        }
        let index = args["index"].as_u64().map(|i| i as usize);
        Ok(listed_target(ctx, role.as_deref(), &called, index).unwrap_or(Target { role, name: called, index, window: None }))
    };
    let action = match name {
        "done" => {
            // Haiku once began its words with the tool's name (“done: Een
            // week heeft 7 dagen.”), which was then said aloud.
            let words = text("message")?.trim().to_owned();
            let words = words.strip_prefix("done:").or_else(|| words.strip_prefix("Done:")).map_or(words.clone(), |w| w.trim_start().to_owned());
            return Ok(ToolCall::Done(words));
        }
        "hand_off" => {
            let kind = if text("kind")? == "do" { crate::jobs::Kind::Do } else { crate::jobs::Kind::Find };
            return Ok(ToolCall::HandOff(HandOff { task: text("task")?.trim().to_owned(), title: text("title")?.trim().to_owned(), kind }));
        }
        "steer" => {
            let job = args["job"].as_u64().ok_or("steer needs the job's number")?;
            return Ok(ToolCall::Steer(job, text("words")?.trim().to_owned()));
        }
        "remember" => return Ok(ToolCall::Keep(Keep::Remember(crate::memo::Wants::read(args)?), args["message"].as_str().unwrap_or("").trim().to_owned())),
        "forget" => {
            let numbers = |of: &str| args[of].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|n| n as usize).collect();
            return Ok(ToolCall::Keep(Keep::Forget { told: numbers("numbers"), diary: numbers("diary") }, args["message"].as_str().unwrap_or("").trim().to_owned()));
        }
        "recall" => return Ok(ToolCall::Recall(crate::diary::Wants::read(args))),
        "point_at" => {
            let words = text("message")?.trim().to_owned();
            let given = args["command"].as_str().map(str::trim).filter(|c| !c.is_empty());
            let mark = match given {
                Some(c) => {
                    // One that is off can be pointed at too.
                    let e = ctx.menus.entries.iter().find(|e| e.command == c || e.label == c).ok_or_else(|| format!("This app has no menu command “{c}”: give its id as listed after =."))?;
                    Mark::command(e, ctx).ok_or("Its menu doesn't show, so there is nothing to mark. Tell them with done where it is.")?
                }
                None => Mark::widget(&target()?, ctx).ok_or("That doesn't show in the focused window. point_at takes a widget's name and role as listed, or a menu command's id.")?,
            };
            return Ok(ToolCall::Point(mark, words));
        }
        "invoke" => Action::Invoke { command: command_for(&text("command")?, ctx)?, window: None },
        "click" => Action::Click { target: target()?, double: args["double"].as_bool().unwrap_or(false) },
        "set_text" => Action::Set { target: target()?, text: text("text")? },
        "type_text" => Action::Type { text: text("text")? },
        "press_keys" => {
            let chords: Vec<String> = args["chords"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
            if chords.is_empty() {
                return Err("press_keys needs chords.".into());
            }
            Action::Key { chords }
        }
        "start_app" => {
            let wanted = text("name")?;
            let called = |name: &str| ctx.apps.iter().find(|a| a.name.to_lowercase() == name.trim().to_lowercase());
            // “Key Light: Turn Off”, as the hint beside the command has it.
            let does = || {
                let (app, what) = wanted.rsplit_once(':')?;
                let app = called(app)?;
                let does = app.does.iter().find(|d| d.name.to_lowercase() == what.trim().to_lowercase())?;
                Some(Action::Does { app: app.name.clone(), what: does.name.clone(), program: does.program.clone() })
            };
            match called(&wanted) {
                Some(app) => Action::Run { program: app.program.clone() },
                None => does().ok_or_else(|| format!("There is no app called “{}”: start_app takes a name under Apps.", wanted.trim()))?,
            }
        }
        "switch_to" => Action::Focus { window: args["window"].as_u64().ok_or("switch_to needs window.")? },
        "close_window" => Action::Close { window: args["window"].as_u64() },
        "hide_window" => Action::Hide { window: args["window"].as_u64() },
        "arrange_windows" => {
            let mut places = Vec::new();
            for p in args["places"].as_array().into_iter().flatten() {
                let w = ctx.windows.iter().find(|w| Some(w.id) == p["window"].as_u64()).ok_or_else(|| format!("There is no window {}: its id is listed under Windows.", p["window"]))?;
                let part = p["part"].as_str().and_then(Part::named).ok_or_else(|| format!("part is one of {}.", Part::NAMES.join(", ")))?;
                places.push(Placed::new(w, part));
            }
            if places.is_empty() {
                return Err("arrange_windows needs places.".into());
            }
            Action::Arrange { places }
        }
        "scroll" => {
            let far = if args["far"].as_bool().unwrap_or(false) { SCROLL_FAR } else { SCROLL };
            Action::Scroll { dy: if args["direction"] == "up" { -far } else { far } }
        }
        _ => return Err(format!("There is no tool called {name}.")),
    };
    Ok(ToolCall::Act(action))
}

/// The widget of the focused window that a model's call names, as the
/// screen listed it: by its role (if given), its name as listed (its
/// direction marks dropped, cut at 80 characters) or with other capitals,
/// and its index. An index that fits none is let go when only one shows with
/// that name: small models name the right button with a wrong number, again
/// and again (docs/MEASURED.md). Found, it is clicked as `olo-screen` finds
/// it: by its name as the program gives it, its index in its window, and its
/// window.
fn listed_target(ctx: &Context, role: Option<&str>, called: &str, index: Option<usize>) -> Option<Target> {
    let tree = ctx.focused.as_ref()?;
    let all = tree.widgets();
    let fits = |w: &&Widget, exact: bool| {
        let shown = w.node.named().map(|n| cut(&n)).unwrap_or_default();
        let named = if exact { shown == called } else { shown.to_lowercase() == called.to_lowercase() };
        role.is_none_or(|r| r.eq_ignore_ascii_case(&w.node.role)) && named && index.is_none_or(|i| i == w.index)
    };
    for exact in [true, false] {
        let found: Vec<&Widget> = all.iter().filter(|w| fits(w, exact)).collect();
        // Without an index, the first of a name is meant; without a role,
        // only one of that name is sure.
        let one = match (role, index) {
            (None, _) if found.len() > 1 => None,
            (_, None) => found.iter().find(|w| w.index == 0).or(found.first()),
            _ => found.first(),
        };
        if let Some(w) = one {
            return Some(w.target(tree.window));
        }
    }
    if index.is_some() && !called.is_empty() {
        let named = |w: &&Widget| {
            let shown = w.node.named().map(|n| cut(&n)).unwrap_or_default();
            role.is_none_or(|r| r.eq_ignore_ascii_case(&w.node.role)) && shown.to_lowercase() == called.to_lowercase()
        };
        let mut only = all.iter().filter(named);
        if let (Some(w), None) = (only.next(), only.next()) {
            return Some(w.target(tree.window));
        }
    }
    None
}

/// The focused app's menu command that `given` names: its id as listed, or
/// what a model makes of the list (the whole `Label = id` line, the id with
/// its menu's name in front, the label alone). A command that is off now or
/// isn't there goes back to the model as an error naming the nearest ids,
/// so it can choose again. With no menus known, `given` goes as it is.
fn command_for(given: &str, ctx: &Context) -> Result<String, String> {
    let entries: Vec<&crate::screen::MenuEntry> = ctx.menus.entries.iter().filter(|e| e.command != "none").collect();
    if entries.is_empty() {
        return Ok(given.trim().to_owned());
    }
    // “Paragraph ▸ Numbered List = list-number”, or the path and label alone.
    let given = given.rsplit('=').next().unwrap_or(given);
    let given = given.rsplit('▸').next().unwrap_or(given).trim();
    let bare = |l: &str| l.trim_end_matches(['…', '.']).trim().to_lowercase();
    let found = entries.iter().find(|e| e.command == given).copied().or_else(|| {
        // “view-bigger” for “bigger”: one id that ends the given one after a
        // dash, colon or dot.
        let mut ends = entries.iter().filter(|e| given.len() > e.command.len() && given.ends_with(&e.command) && given[..given.len() - e.command.len()].ends_with(['-', ':', '.']));
        match (ends.next(), ends.next()) {
            (Some(e), None) => Some(*e),
            _ => {
                let mut labels = entries.iter().filter(|e| bare(&e.label) == bare(given));
                match (labels.next(), labels.next()) {
                    (Some(e), None) => Some(*e),
                    _ => None,
                }
            }
        }
    });
    match found {
        Some(e) if e.enabled => Ok(e.command.clone()),
        Some(e) => Err(format!("{} ▸ {} is off now, so it can't be chosen.", e.path.join(" ▸ "), e.label)),
        None => {
            let lower = given.to_lowercase();
            let mut near: Vec<(f64, &str)> =
                entries.iter().filter(|e| e.enabled).map(|e| (strsim::jaro_winkler(&lower, &e.command).max(strsim::jaro_winkler(&lower, &bare(&e.label))), e.command.as_str())).collect();
            near.sort_by(|a, b| b.0.total_cmp(&a.0));
            let names: Vec<String> = near.iter().take(3).map(|(_, c)| format!("“{c}”")).collect();
            Err(format!("This app has no menu command “{given}”. invoke takes an id as listed after =, such as {}.", names.join(", ")))
        }
    }
}

/// What the model is told after an action, from `olo-screen`'s `after`:
/// the focus, whether the screen had settled, the windows and the focused
/// window's widgets, listed from the screen as Mike read it again (`now`)
/// as the first screen was, else as `olo-screen` gave them.
pub(crate) fn after_text(acted: &Acted, now: Option<&Context>) -> String {
    let after = &acted.after;
    let mut s = String::from("Done.");
    if let Some(w) = after.get("window").filter(|w| w.is_object()) {
        let _ = write!(s, "\nFocused window: {} {:?} ({})", w["id"], w["title"].as_str().unwrap_or(""), w["app_id"].as_str().unwrap_or(""));
    }
    if let Some(f) = after.get("focused").filter(|f| f.is_object()) {
        let _ = write!(s, "\nFocus: {}", widget(f["role"].as_str().unwrap_or("?"), f["name"].as_str(), f["value"].as_str()));
    }
    if after["settled"] == false {
        s.push_str("\nIt was still changing when this was read.");
    }
    if after["shown"] == false {
        s.push_str("\nNothing has shown yet.");
    }
    if let Some(e) = after["error"].as_str() {
        let _ = write!(s, "\n{e}");
    }
    let windows: Vec<&str> = after["windows"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !windows.is_empty() {
        let _ = write!(s, "\nWindows:\n{}", windows.join("\n"));
    }
    if let Some(app) = now.and_then(Context::kept_out) {
        let _ = write!(s, "\n{} Its window is in front now.", keeps_out(app));
    } else if let Some(app) = now.and_then(Context::look_only) {
        let _ = write!(s, "\n{} Its window is in front now: read, scroll or point_at.", only_looks(app));
    }
    if let Some(ctx) = now
        && let Some(tree) = &ctx.focused
    {
        let lines = widgets(tree, !ctx.menus.entries.is_empty());
        if !lines.is_empty() {
            let _ = write!(s, "\nWidgets of the focused window:\n{}", listed(lines, MOST_AFTER));
        }
        return s;
    }
    // The tree's first line repeats the focused window, so it is dropped.
    let widgets: Vec<String> = after["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|l| without_places(l.trim_start()))
        .filter(|l| !(l.starts_with("window ") || l.starts_with('…') || noise_line(l)))
        .collect();
    if !widgets.is_empty() {
        let _ = write!(s, "\nWidgets of the focused window:\n{}", listed(numbered(widgets), MOST_AFTER));
    }
    s
}

/// The screen as the model reads it when the person has spoken: the apps,
/// the focused app's menu commands, the windows and the focused window's
/// widgets. What changes least comes first, so more of each request
/// matches an earlier one and the server reads it from its cache.
pub fn screen_text(ctx: &Context) -> String {
    let mut s = String::new();
    let apps: Vec<&str> = ctx.apps.iter().take(MOST_APPS).map(|a| a.name.as_str()).collect();
    if !apps.is_empty() {
        let _ = writeln!(s, "Apps (start_app): {}\n", apps.join(", "));
    }
    if !ctx.menus.entries.is_empty() {
        let _ = writeln!(s, "{}\n", menus_text(&ctx.menus));
    }
    let keys = ctx.key_commands();
    if !keys.is_empty() {
        let _ = writeln!(s, "{}\n", keys_text(ctx, keys));
    }
    s.push_str("Windows (id \"title\" (app)):\n");
    for w in &ctx.windows {
        let _ = writeln!(s, "{}", window_line(w));
    }
    if let Some(app) = ctx.look_only() {
        let _ = writeln!(s, "\n{} Its window is in front: read, scroll or point_at.", only_looks(app));
    }
    match &ctx.focused {
        Some(tree) => {
            let _ = write!(s, "\nWidgets of the focused window:\n{}", listed(widgets(tree, !ctx.menus.entries.is_empty()), MOST_WIDGETS));
            // A page whose tree Chrome couldn't give: only its tabs show.
            let page = tree.nodes.iter().any(|n| n.role == "Document" && (n.width <= 0.0 || n.height <= 0.0));
            if page && !tree.widgets().iter().any(|w| w.on_page) {
                let reload = keys.iter().find(|k| k.label == "Reload").map(|k| format!(" Reloading it ({}) brings them back.", k.keys)).unwrap_or_default();
                let _ = write!(s, "\nThe page's widgets can't be read now: its document has no size.{reload}");
            }
        }
        None => match ctx.kept_out() {
            Some(app) => {
                let _ = write!(s, "\n{} Its window is in front, so its widgets aren't listed.", keeps_out(app));
            }
            None => s.push_str("\nNo window has the focus."),
        },
    }
    s
}

/// The texts of the focused window that [`screen_text`] shows only the
/// beginning of, whole: a document, a mail, a paragraph of a page. For a job
/// that has to read them.
pub fn long_texts(ctx: &Context) -> String {
    let Some(tree) = &ctx.focused else {
        return ctx.kept_out().map_or_else(|| "No window has the focus.".into(), |app| format!("{} Its window is in front.", keeps_out(app)));
    };
    let mut texts: Vec<String> = Vec::new();
    // (Chrome gives a paragraph's text again in the runs it is made of.)
    for n in tree.nodes.iter().filter(|n| !matches!(n.role.as_str(), "PasswordInput" | "TextRun" | "Window")) {
        for t in [&n.name, &n.value].into_iter().flatten().map(|t| clean(t)) {
            if t.chars().count() > SHOWN && !texts.contains(&t) {
                texts.push(t);
            }
        }
    }
    if texts.is_empty() {
        return "The focused window has no text longer than the screen shows it.".into();
    }
    let all = texts.join("\n\n");
    match all.char_indices().nth(MOST_TEXT) {
        Some((i, _)) => format!("{}…\n({} more characters are left out.)", &all[..i], all[i..].chars().count()),
        None => all,
    }
}

/// The apps there are and the windows open, for a job that may need the
/// screen later: what is in the windows will have changed by then.
pub fn apps_and_windows(ctx: &Context) -> String {
    let apps: Vec<&str> = ctx.apps.iter().take(MOST_APPS).map(|a| a.name.as_str()).collect();
    let windows: Vec<String> = ctx.windows.iter().map(window_line).collect();
    format!("Apps (start_app): {}\n\nWindows (id \"title\" (app)):\n{}", apps.join(", "), if windows.is_empty() { "none".to_owned() } else { windows.join("\n") })
}

/// The keys of the focused app's commands, for an app with no menus to
/// read (Chrome), listed as menu commands are.
fn keys_text(ctx: &Context, keys: &[KeyCommand]) -> String {
    let app = ctx.focused_window().map_or("", |w| w.app_id.as_str());
    let mut s = format!("Commands of the focused app, {app}, by their keys (press_keys takes what follows =):");
    for k in keys {
        let _ = write!(s, "\n  {} = {}", k.label, k.keys);
    }
    s
}

/// The person's message as the model reads it: the screen, then their
/// words.
pub(crate) fn user_text(ctx: &Context, said: &str, notes: &str) -> String {
    format!("{}\n\n{}", screen_text(ctx), said_text(said, notes))
}

/// The person's words, after anything the model should know beside the
/// screen (the conversation so far, the jobs running).
pub(crate) fn said_text(said: &str, notes: &str) -> String {
    if notes.trim().is_empty() { format!("The person said: “{}”", said.trim()) } else { format!("{}\n\nThe person said: “{}”", notes.trim(), said.trim()) }
}

/// An app's enabled menu commands, under the path of the menu each is in.
fn menus_text(menus: &Menus) -> String {
    let shown = menus.entries.iter().filter(|e| e.enabled && e.command != "none");
    let total = shown.clone().count();
    let mut s = format!("Menu commands of the focused app, {} (invoke takes what follows =):", menus.app_id);
    let mut under: &[String] = &[];
    for e in shown.take(MOST_COMMANDS) {
        if e.path != under {
            let _ = write!(s, "\n{} ▸", e.path.join(" ▸ "));
            under = &e.path;
        }
        let _ = write!(s, "\n  {}{} = {}", e.label, if e.checked { " (checked)" } else { "" }, e.command);
    }
    if total > MOST_COMMANDS {
        let _ = write!(s, "\n… {} more not shown", total - MOST_COMMANDS);
    }
    s
}

/// The focused window's widgets, a line each as `olo-screen tree` writes
/// them (`Button "Save" disabled`) but without their places, folded as
/// [`WindowTree::widgets`] folds them, and without what gives the model
/// nothing to act on. What is in front (a dialog, an open menu) comes
/// first. Many things of one kind with no name under one parent (the
/// cells of a grid) are one line. A widget whose role and name others in
/// the window share, shown or not, has the index `olo-screen` finds it by.
fn widgets(tree: &WindowTree, menus_known: bool) -> Vec<String> {
    let all = tree.widgets();
    let listed: Vec<&Widget> = all
        .iter()
        .filter(|w| {
            let n = w.node;
            // What has no name and isn't acted on says nothing to act on:
            // a list, a page's main part, a panel.
            let silent = n.named().is_none() && n.value.as_deref().is_none_or(|v| v.trim().is_empty()) && !n.acted_on() && !w.focused;
            // The menu bar's menus are already listed as their commands.
            let menu_bar = menus_known && n.role == "MenuBarItem";
            // A table row is listed by its name, as `olo-screen tree` lists
            // it: what is in it only to say something is in that name.
            let in_row = w.in_row && (matches!(n.role.as_str(), "Cell" | "Unknown") || !n.acted_on());
            !(silent || menu_bar || in_row || n.role == "TextRun" || noise(&n.role, n.name.as_deref()))
        })
        .collect();
    let nameless = |n: &Node| n.named().is_none() && n.value.as_deref().is_none_or(|v| v.trim().is_empty());
    let mut runs: HashMap<(Option<u64>, &str), usize> = HashMap::new();
    for w in listed.iter().filter(|w| nameless(w.node)) {
        *runs.entry((w.node.parent, w.node.role.as_str())).or_default() += 1;
    }
    let mut said: HashSet<(Option<u64>, &str)> = HashSet::new();
    let (mut front, mut rest) = (Vec::new(), Vec::new());
    for w in listed {
        let n = w.node;
        let run = (n.parent, n.role.as_str());
        let l = match runs.get(&run) {
            Some(&count) if count >= 3 && nameless(n) => {
                if !said.insert(run) {
                    continue;
                }
                format!("{} ×{count}, without names", n.role)
            }
            _ => {
                let mut l = widget(&n.role, n.name.as_deref(), n.value.as_deref());
                let clickable = n.clickable && !matches!(n.role.as_str(), "Clickable" | "Button" | "Link" | "MenuItem" | "Row");
                for (on, word) in [(!n.enabled, "disabled"), (clickable, "clickable"), (w.focused, "focused"), (n.checked == Some(true), "checked"), (n.selected == Some(true), "selected")] {
                    if on {
                        l.push(' ');
                        l.push_str(word);
                    }
                }
                if w.index > 0 {
                    let _ = write!(l, " index={}", w.index);
                }
                l
            }
        };
        if w.front { front.push(l) } else { rest.push(l) }
    }
    front.extend(rest);
    front
}

/// A widget as `olo-screen tree` writes one (`TextInput "To" value="Ann"`),
/// its name and value cut short, without marks that only set the text's
/// direction (written as escapes, they mean nothing to the model).
fn widget(role: &str, name: Option<&str>, value: Option<&str>) -> String {
    let mut l = role.to_owned();
    if let Some(n) = name {
        let _ = write!(l, " {:?}", cut(&clean(n)));
    }
    // A password never leaves the computer, nor how long it is.
    match value {
        Some(v) if role == "PasswordInput" && !v.is_empty() => l.push_str(" (filled in)"),
        Some(_) if role == "PasswordInput" => {}
        Some(v) => {
            let _ = write!(l, " value={:?}", cut(&clean(v)));
        }
        None => {}
    }
    l
}

/// What only holds or moves what is shown: the window itself, scroll bars
/// and their buttons, splitters. (The model scrolls with a tool of its own.)
fn noise(role: &str, name: Option<&str>) -> bool {
    matches!(role, "Window" | "ScrollBar" | "Splitter") || (role == "Button" && matches!(name, Some("Scroll Up" | "Scroll Down" | "Scroll Left" | "Scroll Right")))
}

/// [`noise`], for a line of `olo-screen`'s tree.
fn noise_line(line: &str) -> bool {
    let role = line.split(' ').next().unwrap_or("");
    noise(role, named(line).map(|key| &key[role.len() + 2..key.len() - 1]))
}

/// The role and name a line starts with (`Button "OK"`), if it names one.
fn named(line: &str) -> Option<&str> {
    let (role, rest) = line.split_once(' ')?;
    let mut escaped = false;
    for (i, c) in rest.strip_prefix('"')?.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(&line[..role.len() + i + 3]),
            _ => {}
        }
    }
    None
}

/// Lines for the model, at most `most` of them.
fn listed(mut lines: Vec<String>, most: usize) -> String {
    let more = lines.len().saturating_sub(most);
    lines.truncate(most);
    if more > 0 {
        lines.push(format!("… {more} more not shown"));
    }
    lines.join("\n")
}

/// Lines of `olo-screen`'s tree with an index where a widget has the role
/// and name of one before it: what `olo-screen` finds it by when what it
/// counts shows (the after of an action, when the screen couldn't be read
/// again).
fn numbered(mut lines: Vec<String>) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    // olo-screen finds a widget with no name by its role alone, counting
    // every widget of that role.
    let mut of_role: HashMap<String, usize> = HashMap::new();
    for line in &mut lines {
        let role = line.split(' ').next().unwrap_or("").to_owned();
        let before = *of_role.get(&role).unwrap_or(&0);
        *of_role.entry(role).or_default() += 1;
        let Some(key) = named(line) else {
            if before > 0 && !line.starts_with('…') {
                let _ = write!(line, " index={before}");
            }
            continue;
        };
        let n = seen.entry(key.to_owned()).or_default();
        if *n > 0 {
            let _ = write!(line, " index={n}");
        }
        *n += 1;
    }
    lines
}

/// A line of `olo-screen`'s tree without the places in it
/// (` at 908,326 22x20`, ` content 376,294 560x380`). The model acts by
/// name, and every number is a token it reads before it answers.
fn without_places(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let (mut quoted, mut escaped) = (false, false);
    let mut i = 0;
    while let Some(c) = line[i..].chars().next() {
        if !quoted && let Some(n) = [" at ", " content "].into_iter().find_map(|w| line[i..].strip_prefix(w).and_then(place_len).map(|n| w.len() + n)) {
            i += n;
            continue;
        }
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ => {}
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// How long the place at the start of `s` is (`908,326 22x20`), if one is.
fn place_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    for (signed, then) in [(true, Some(b',')), (true, Some(b' ')), (false, Some(b'x')), (false, None)] {
        if signed && b.get(i) == Some(&b'-') {
            i += 1;
        }
        let from = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == from {
            return None;
        }
        if let Some(then) = then {
            if b.get(i) != Some(&then) {
                return None;
            }
            i += 1;
        }
    }
    (i == b.len() || b[i] == b' ').then_some(i)
}

/// At most [`SHOWN`] characters of `s`.
fn cut(s: &str) -> String {
    match s.char_indices().nth(SHOWN) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}

/// An answer through the Responses API, item by item.
struct Reply {
    events: Events,
    count: Count,
    /// Output items still to hand out that came whole in
    /// `response.completed`, from a server that sends no
    /// `response.output_item.done`.
    left: VecDeque<Value>,
    /// Output items handed out so far.
    items: usize,
    completed: bool,
    /// When the first event came, and the first block of the answer.
    first_event: Option<Instant>,
    first_block: Option<Instant>,
    /// Who answers, for what may go wrong.
    server: Server,
    model: String,
}

impl Reply {
    /// The next output item, once it is whole; None at the end.
    fn item(&mut self) -> Result<Option<Value>, Trouble> {
        if let Some(item) = self.left.pop_front() {
            return Ok(Some(item));
        }
        loop {
            let Some(event) = self.events.next()? else {
                if !self.completed && self.items == 0 {
                    return Err("The model's server ended its answer before it began.".to_owned().into());
                }
                return Ok(None);
            };
            self.first_event.get_or_insert_with(Instant::now);
            if event["type"] == "response.output_item.added" {
                self.first_block.get_or_insert_with(Instant::now);
            }
            self.count.take(&event);
            let response = &event["response"];
            match event["type"].as_str().unwrap_or("") {
                "response.output_item.done" => {
                    self.items += 1;
                    return Ok(Some(event["item"].clone()));
                }
                "response.completed" | "response.done" => {
                    self.completed = true;
                    if self.items == 0 {
                        self.left.extend(response["output"].as_array().into_iter().flatten().cloned());
                        self.items = self.left.len();
                        if let Some(item) = self.left.pop_front() {
                            return Ok(Some(item));
                        }
                    }
                }
                "response.incomplete" => {
                    let why = response["incomplete_details"]["reason"].as_str().unwrap_or("no reason given");
                    return Err(format!("The model's answer was cut off ({why}).").into());
                }
                _ => {
                    if let Some(trouble) = responses::failed(&self.server, &self.model, &event) {
                        return Err(trouble);
                    }
                }
            }
        }
    }
}

fn ms(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::screen::App;
    use crate::trouble::What;

    /// The language is that of the words now said; a name, or a yes alone,
    /// says nothing about it.
    #[test]
    fn says_which_language_it_goes_on_in() {
        assert!(goes_on("Alright, can you open the first article?").unwrap().contains("is in English: "));
        assert!(goes_on("Kan je het eerste artikel voor mij openen?").unwrap().contains("is in Nederlands: "));
        assert_eq!((goes_on("Mailroom."), goes_on("Yes.")), (None, None));
    }

    /// A desk showing the fixtures' screen with `app` in front. It keeps
    /// what it is asked to do and answers each with a small `after`. A
    /// click on a list item selects it, as in Tracker.
    struct Fake {
        ctx: RefCell<Context>,
        done: RefCell<Vec<Action>>,
        /// From which action on the person has control of the screen.
        controlled: usize,
    }

    impl Fake {
        fn new(app: &str) -> Fake {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
            let apps = vec![App { name: "StyledEdit".into(), program: vec!["olo-styled-edit".into()], ..Default::default() }];
            let ctx = Context::from_files(&dir.join("windows-all.json"), &dir.join(format!("tree-{app}.json")), &dir.join(format!("menus-{app}.json")), apps).unwrap();
            Fake { ctx: RefCell::new(ctx), done: RefCell::new(Vec::new()), controlled: usize::MAX }
        }
    }

    impl Desk for Fake {
        fn context(&self) -> Result<Context, String> {
            Ok(self.ctx.borrow().clone())
        }

        fn act(&self, action: &Action, _: Wait) -> Result<Acted, String> {
            if self.done.borrow().len() >= self.controlled {
                return Err(CONTROLLED.into());
            }
            self.done.borrow_mut().push(action.clone());
            if let Action::Click { target, .. } = action
                && target.role.as_deref() == Some("ListItem")
            {
                for n in &mut self.ctx.borrow_mut().focused.as_mut().unwrap().nodes {
                    n.selected = Some(n.name.as_deref() == Some(target.name.as_str()));
                }
            }
            let ctx = self.ctx.borrow();
            let w = ctx.focused.as_ref().unwrap();
            let tree = [format!("window {} {:?} ({}) focused content 211,34 842x853", w.window, w.title, w.app_id), "  Label \"Saved\" at 219,872 190x14".into()];
            Ok(Acted { ms: 120, after: json!({"window": {"id": w.window, "app_id": w.app_id, "title": w.title}, "settled": true, "tree": tree}) })
        }
    }

    fn brain(base: String) -> Brain {
        Brain { provider: Provider::Responses(Server::at(&base)), model: "gpt-6-luna".into(), effort: "low".into(), thinking_off: false, max_steps: 8, notes: String::new() }
    }

    /// A Responses API on loopback: it answers each request with the next
    /// of `replies` (a status, and a body: events for 200) and keeps the
    /// body of each request.
    pub(crate) fn server(replies: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<Value>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let kept = requests.clone();
        std::thread::spawn(move || {
            let mut replies = replies.into_iter();
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                kept.lock().unwrap().push(serde_json::from_slice(&body).unwrap_or(Value::Null));
                let (status, reply) = replies.next().unwrap_or((500, r#"{"error": {"message": "the test's server has no more replies"}}"#.into()));
                let kind = if status == 200 { "text/event-stream" } else { "application/json" };
                let _ = write!(stream, "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
            }
        });
        (base, requests)
    }

    /// An answer streamed as the Responses API streams one: each item
    /// added, then done, then the response completed.
    pub(crate) fn streamed(items: &[Value]) -> String {
        let mut events = vec![json!({"type": "response.created", "response": {"status": "in_progress"}})];
        for (i, item) in items.iter().enumerate() {
            events.push(json!({"type": "response.output_item.added", "output_index": i, "item": item}));
            events.push(json!({"type": "response.output_item.done", "output_index": i, "item": item}));
        }
        events.push(json!({"type": "response.completed", "response": {"status": "completed", "output": items}}));
        events.iter().map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap_or_default())).collect()
    }

    pub(crate) fn call(id: &str, name: &str, arguments: Value) -> Value {
        json!({"type": "function_call", "id": format!("fc_{id}"), "call_id": format!("call_{id}"), "name": name, "arguments": arguments.to_string(), "status": "completed"})
    }

    /// “Save this.” with StyledEdit in front: the menu command the model
    /// calls is done once, as it streams in, and the next request carries
    /// the run back (the reasoning sealed, since the server keeps nothing)
    /// with what the command did, until the model says it is done.
    #[test]
    fn acts_as_calls_stream_in_and_carries_the_run_back() {
        let reasoning = json!({"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "sealed"});
        let (base, requests) = server(vec![(200, streamed(&[reasoning, call("1", "invoke", json!({"command": "save"}))])), (200, streamed(&[call("2", "done", json!({"message": "Saved."}))]))]);
        let desk = Fake::new("styled-edit");
        let out = brain(base).run("Save this.", &desk, &mut |_, _| panic!("saving needs no yes"), &mut |_| {});
        assert_eq!(*desk.done.borrow(), [Action::Invoke { command: "save".into(), window: None }]);
        assert_eq!(out.said.as_deref(), Some("Saved."));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0]["store"] == false && requests[0]["include"] == json!(["reasoning.encrypted_content"]), "{}", requests[0]);
        let said = requests[0]["input"][0]["content"][0]["text"].as_str().unwrap();
        assert!(said.contains("save-as") && said.ends_with("The person said: “Save this.”"), "{said}");
        let input = requests[1]["input"].as_array().unwrap();
        assert_eq!(input.len(), 4, "{input:?}");
        assert_eq!(input[0], requests[0]["input"][0]);
        assert_eq!((&input[1]["type"], &input[1]["encrypted_content"]), (&json!("reasoning"), &json!("sealed")));
        assert_eq!((&input[2]["type"], &input[2]["call_id"], &input[2]["name"]), (&json!("function_call"), &json!("call_1"), &json!("invoke")));
        assert_eq!((&input[3]["type"], &input[3]["call_id"]), (&json!("function_call_output"), &json!("call_1")));
        assert!(input[3]["output"].as_str().is_some_and(|o| o.starts_with("Done.")), "{}", input[3]);
    }

    /// What the screen cuts short a job can read whole, but for passwords.
    #[test]
    fn long_texts_are_read_whole() {
        let node = |role: &str, value: &str| -> Node { serde_json::from_value(json!({"id": 1, "role": role, "value": value})).unwrap() };
        let long = "A line of the report. ".repeat(20);
        let read = |nodes: Vec<Node>| {
            let mut ctx = Fake::new("styled-edit").ctx.into_inner();
            ctx.focused.as_mut().unwrap().nodes = nodes;
            long_texts(&ctx)
        };
        assert_eq!(read(vec![node("TextInput", &long), node("TextRun", &format!("{long}!")), node("ComboBox", "System Font"), node("PasswordInput", &long.repeat(2))]), long);
        assert!(read(vec![node("ComboBox", "System Font")]).contains("no text longer"));
        let more = read(vec![node("TextInput", &"é".repeat(MOST_TEXT + 7))]);
        assert!(more.ends_with("é…\n(7 more characters are left out.)"), "{}", &more[more.len() - 60..]);
        assert!(long_texts(&Context::default()).contains("No window"));
    }

    /// StyledEdit's text field has no name, and models call it by its role:
    /// Mike finds it by its role alone, as olo-screen can.
    #[test]
    fn windows_go_where_the_model_says() {
        let window = |id: u64, title: &str| crate::screen::Window { id, title: title.into(), ..Default::default() };
        let ctx = Context { windows: vec![window(7, "Datebook"), window(8, "Mailroom")], ..Default::default() };
        let asks = |places: Value| action_for("arrange_windows", &json!({ "places": places }), &ctx);
        match asks(json!([{"window": 8, "part": "left"}, {"window": 7, "part": "bottom-right"}])) {
            Ok(ToolCall::Act(a)) => assert_eq!(a.describe(), "put “Mailroom” on the left and “Datebook” at the bottom right"),
            other => panic!("{other:?}"),
        }
        assert!(asks(json!([{"window": 9, "part": "left"}])).unwrap_err().contains("no window 9"));
        assert!(asks(json!([{"window": 7, "part": "here"}])).unwrap_err().contains("top-left"));
        assert!(asks(json!([])).is_err());
    }

    #[test]
    fn finds_a_field_without_a_name_by_its_role() {
        let ctx = Fake::new("styled-edit").ctx.into_inner();
        let called = action_for("click", &json!({"name": "TextInput", "role": null, "index": null, "double": false}), &ctx);
        let Ok(ToolCall::Act(Action::Click { target, .. })) = called else { panic!("{called:?}") };
        assert_eq!((target.role.as_deref(), target.name.as_str()), (Some("TextInput"), ""));
    }

    /// The only button called Save is meant whatever number stands beside it.
    /// With two of them, or without a name, the number counts.
    #[test]
    fn a_wrong_number_is_let_go_beside_a_name_there_is_one_of() {
        let node = |id: u64, name: &str| -> Node { serde_json::from_value(json!({"id": id, "role": "Button", "name": name, "x": 10.0 * id as f64, "y": 10.0, "width": 8.0, "height": 8.0})).unwrap() };
        let index = |nodes: Vec<Node>, name: &str, index: u64| {
            let mut ctx = Fake::new("styled-edit").ctx.into_inner();
            let window = ctx.focused.as_mut().unwrap();
            (window.nodes, window.content) = (nodes, None);
            match action_for("click", &json!({"name": name, "role": "Button", "index": index, "double": false}), &ctx) {
                Ok(ToolCall::Act(Action::Click { target, .. })) => (target.name, target.index),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(index(vec![node(1, "Cancel"), node(2, "Save")], "save", 3), ("Save".into(), None));
        assert_eq!(index(vec![node(1, "Save"), node(2, "Save")], "Save", 1), ("Save".into(), Some(1)));
        assert_eq!(index(vec![node(1, "Save"), node(2, "Save")], "Save", 3), ("Save".into(), Some(3)));
        assert_eq!(index(vec![node(1, "Cancel")], "", 3), ("".into(), Some(3)));
    }

    /// Tracker's Move to Trash, with a file selected, waits for the person's
    /// yes. Refused, it isn't done, and the model hears that the person said
    /// no.
    #[test]
    fn asks_the_person_first_and_tells_the_model_their_no() {
        let (base, requests) = server(vec![(200, streamed(&[call("1", "invoke", json!({"command": "trash"}))])), (200, streamed(&[call("2", "done", json!({"message": "Left it."}))]))]);
        let desk = Fake::new("tracker");
        // The saved screen has nothing selected, so Move to Trash is off.
        desk.ctx.borrow_mut().menus.entries.iter_mut().filter(|e| e.command == "trash").for_each(|e| e.enabled = true);
        let mut asked = Vec::new();
        let mut confirm = |action: &Action, why: &str| {
            asked.push((action.clone(), why.to_owned()));
            false
        };
        let out = brain(base).run("Throw this away.", &desk, &mut confirm, &mut |_| {});
        assert!(desk.done.borrow().is_empty());
        assert!(matches!(&asked[..], [(Action::Invoke { command, .. }, why)] if command == "trash" && !why.is_empty()), "{asked:?}");
        let requests = requests.lock().unwrap();
        let told = &requests[1]["input"][2];
        assert_eq!((&told["type"], &told["call_id"]), (&json!("function_call_output"), &json!("call_1")));
        assert!(told["output"].as_str().is_some_and(|o| o.contains("said no")), "{told}");
        assert_eq!(out.said.as_deref(), Some("Left it."));
    }

    /// The person takes control halfway: no model is asked any more, and
    /// they hear how to give it back.
    #[test]
    fn a_command_ends_when_the_person_has_control() {
        let bold = |id: &str| call(id, "invoke", json!({"command": "bold"}));
        let (base, requests) = server(vec![(200, streamed(&[bold("1")])), (200, streamed(&[bold("2"), bold("3")])), (200, streamed(&[call("4", "done", json!({"message": "Hm."}))]))]);
        let desk = Fake { controlled: 1, ..Fake::new("styled-edit") };
        let out = brain(base).run("Make this bold, twice.", &desk, &mut |_, _| true, &mut |_| {});
        assert_eq!((out.error, out.said.as_deref()), (None, Some(CONTROLLED)));
        assert_eq!((desk.done.borrow().len(), out.steps.len(), requests.lock().unwrap().len()), (1, 2, 2));
    }

    /// A command's second request, and the next command's first, go over the
    /// connection the first one opened.
    #[test]
    fn one_connection_carries_every_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let opened = Arc::new(Mutex::new(0));
        let count = opened.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                *count.lock().unwrap() += 1;
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let (mut length, mut line) = (0, String::new());
                    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                            length = v.trim().parse().unwrap();
                        }
                        if line == "\r\n" {
                            reader.read_exact(&mut vec![0u8; length]).unwrap();
                            let reply = streamed(&[call("1", "done", json!({"message": "Hm."}))]);
                            write!(&stream, "HTTP/1.1 200 X\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\n\r\n{reply}", reply.len()).unwrap();
                        }
                        line.clear();
                    }
                });
            }
        });
        for _ in 0..3 {
            let out = brain(base.clone()).run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
            assert_eq!(out.error, None);
        }
        assert_eq!(*opened.lock().unwrap(), 1);
    }

    /// Token Manager with no account to use turns the request away (503):
    /// the person hears its reason, not a broken stream.
    #[test]
    fn says_why_the_server_turned_the_request_away() {
        let why = "There are no Codex accounts in the pool to use (open Token Pool to add one).";
        let (base, requests) = server(vec![(503, json!({"error": {"type": "server_error", "message": why}}).to_string())]);
        let olo = Provider::Responses(Server { name: "olo".into(), title: "ChatGPT".into(), ..Server::at(&base) });
        let err = Brain { provider: olo, ..brain(base) }.run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {}).error.unwrap();
        assert!(err.whole().contains("503") && err.whole().contains(why), "{err:?}");
        assert_eq!((err.what, err.to_string().as_str()), (What::NoAccount, "Token Manager has no ChatGPT account that I can ask."));
        assert_eq!(requests.lock().unwrap().len(), 1);
    }

    /// A server that is busy is asked once more, and no more than that; one
    /// that says no for good isn't.
    #[test]
    fn a_busy_server_is_asked_once_more() {
        let done = || streamed(&[call("1", "done", json!({"message": "Hm."}))]);
        let error = |code: &str| json!({"error": {"message": "not now", "code": code}}).to_string();
        for (replies, what, asked) in [
            (vec![(503, error("")), (200, done())], None, 2),
            (vec![(500, error("")), (200, done())], None, 2),
            (vec![(429, error("rate_limit_exceeded")), (429, error("rate_limit_exceeded")), (200, done())], Some(What::Busy), 2),
            (vec![(429, error("insufficient_quota")), (200, done())], Some(What::Credit), 1),
            (vec![(401, error("invalid_api_key")), (200, done())], Some(What::Key), 1),
        ] {
            let (base, requests) = server(replies);
            let out = brain(base).run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
            assert_eq!((out.error.as_ref().map(|t| t.what), requests.lock().unwrap().len()), (what, asked), "{:?}", out.error);
        }
        // Nobody there: not running on this computer.
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let out = brain(format!("http://{gone}")).run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
        assert_eq!(out.error.map(|t| t.what), Some(What::Off));
    }

    /// A model that can't do without thinking says so once. Claude's models
    /// at OpenRouter are asked to keep what they read, and no others. Whoever
    /// runs a model there may not train on the screen, nor keep it.
    #[test]
    fn a_model_that_must_think_is_asked_again() {
        let must = json!({"error": {"message": "Reasoning is mandatory for this endpoint and cannot be disabled.", "code": 400}}).to_string();
        let done = || (200, streamed(&[call("1", "done", json!({"message": "Hm."}))]));
        let (base, requests) = server(vec![(400, must), done(), done(), done()]);
        let run = |model: &str| {
            let openrouter = Provider::Responses(Server { name: "openrouter".into(), ..Server::at(&base) });
            let out = Brain { provider: openrouter, model: model.into(), thinking_off: true, effort: "low".into(), ..brain(base.clone()) }.run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
            assert!(out.error.is_none(), "{:?}", out.error);
        };
        for model in ["google/gemini-test", "google/gemini-test", "anthropic/claude-test"] {
            run(model);
        }
        let asked: Vec<_> = requests.lock().unwrap().iter().map(|r| (r["reasoning"]["effort"].as_str().unwrap().to_owned(), !r["cache_control"].is_null())).collect();
        assert!(requests.lock().unwrap().iter().all(|r| r["provider"] == json!({"data_collection": "deny", "zdr": true})));
        assert_eq!(asked, [("none", false), ("low", false), ("low", false), ("none", true)].map(|(e, c)| (e.to_owned(), c)));
    }

    /// OpenAI, OpenRouter and a model on this computer are asked without
    /// thinking unless the person turns it on, and another server only when they turn it off.
    #[test]
    fn who_is_asked_without_thinking() {
        use crate::settings::Settings;
        let off = |name: &str, text: &str| {
            let s = Settings::read(Some(text), std::path::Path::new("settings.toml"), &|_| None);
            Brain::new(&s, Provider::Responses(Server { name: name.into(), ..Server::at("http://127.0.0.1:9") }), "m".into()).thinking_off
        };
        let given = |on: bool| format!("[models]\noperator_thinking = {on}\n");
        assert_eq!((off("openai", ""), off("openai", &given(true)), off("openai", &given(false))), (true, false, true));
        assert_eq!((off("ollama", ""), off("ollama", &given(true)), off("openrouter", "")), (true, false, true));
        assert_eq!((off("desk", ""), off("desk", &given(true)), off("desk", &given(false))), (false, false, true));
    }

    /// What a reply says it cost goes before any table; `max` goes only to
    /// a server that takes it.
    #[test]
    fn what_a_reply_says_it_cost_counts() {
        let done = streamed(&[call("1", "done", json!({"message": "Hm."}))]);
        let usage = json!({"type": "response.completed", "response": {"usage": {"input_tokens": 1_000_000, "output_tokens": 0, "cost": 0.03}}});
        let priced = done.clone() + &format!("data: {usage}\n\n");
        let (base, requests) = server(vec![(200, priced.clone()), (200, priced), (200, done)]);
        let (desk, scr) = (Fake::new("styled-edit"), "Save this.");
        let max = |server: Server| Brain { provider: Provider::Responses(server), effort: "max".into(), ..brain(base.clone()) }.run(scr, &desk, &mut |_, _| true, &mut |_| {});
        assert_eq!(max(Server::at(&base)).calls[0].cost, 0.03);
        assert_eq!(max(Server { name: "openai".into(), ..Server::at(&base) }).calls.len(), 1);
        // Free stays free, whatever the reply says.
        assert_eq!(max(Server { free: true, ..Server::at(&base) }).calls[0].cost, 0.0);
        let efforts: Vec<_> = requests.lock().unwrap().iter().map(|r| r["reasoning"]["effort"].clone()).collect();
        assert_eq!(efforts, ["xhigh", "max", "xhigh"]);
    }

    /// The end of an answer that used this much, `cached` of the input read
    /// from the cache and `written` to it.
    fn ends(kind: &str, input: i64, cached: i64, written: i64, output: i64) -> String {
        let usage = json!({"input_tokens": input, "input_tokens_details": {"cached_tokens": cached, "cache_write_tokens": written}, "output_tokens": output});
        let end = json!({"type": kind, "response": {"id": "resp_1", "usage": usage, "error": {"message": "the server fell over"}}});
        format!("event: {kind}\ndata: {end}\n\n")
    }

    /// An answer with one call, then `end` as it comes.
    fn calls_then(call: Value, end: &str) -> String {
        format!("event: response.output_item.done\ndata: {}\n\n{end}", json!({"type": "response.output_item.done", "output_index": 0, "item": call}))
    }

    /// What a run through the Responses API spends is in the journal, each
    /// kind of token at its own price, and a budget it spends refuses the
    /// next call.
    #[test]
    fn what_the_responses_path_spends_counts_for_the_budgets() {
        use crate::cost::{Check, Ledger, Prices, check};
        let (base, _) = server(vec![
            (200, calls_then(call("1", "invoke", json!({"command": "save"})), &ends("response.completed", 1_000_000, 600_000, 300_000, 10_000))),
            (200, calls_then(call("2", "done", json!({"message": "Saved."})), &ends("response.completed", 1_000_000, 0, 0, 0))),
        ]);
        let out = brain(base).run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
        assert_eq!((&out.error, out.calls.len()), (&None, 2));
        assert_eq!(out.calls[0].usage, Usage { input: 100_000, output: 10_000, cache_read: 600_000, cache_write: 300_000, web_searches: 0 });
        assert_eq!(out.calls[0].request_id.as_deref(), Some("resp_1"));
        // 0.1 million at $0.10, 0.6 at $0.01, 0.3 at $0.125, 0.01 at $0.50.
        assert!((out.calls[0].cost - 0.0585).abs() < 1e-9 && (out.calls[1].cost - 0.1).abs() < 1e-9, "{:?}", out.calls);
        assert_eq!(out.tokens.map(|t| (t.input, t.cache_read)), Some((1_100_000, 600_000)));

        let scratch = crate::journal::tests::Scratch::new("responses-budget");
        let journal = crate::journal::Journal { file: scratch.0.join("commands.jsonl"), log_contents: false, secrets: Vec::new() };
        let mut entry = crate::journal::Entry::default();
        entry.ran("gpt-6-luna", &out);
        journal.add(entry).unwrap();
        let spent = Ledger::new(journal.file.clone(), Prices::default()).spent(crate::journal::now());
        assert!((spent.day - 0.1585).abs() < 1e-9, "{spent:?}");
        let day = |day| crate::settings::Budget { day, month: 20.0, job: 0.5 };
        assert!(matches!(check(&day(0.15), &spent), Check::Refuse(_)));
        assert_eq!(check(&day(1.0), &spent), Check::Fine);
    }

    /// The second answer fails: what the first did and both cost is kept,
    /// beside why it failed.
    #[test]
    fn a_run_that_fails_halfway_keeps_what_it_did_and_spent() {
        let saves = calls_then(call("1", "invoke", json!({"command": "save"})), &ends("response.completed", 1000, 0, 0, 10));
        let (base, _) = server(vec![(200, saves), (200, ends("response.failed", 2000, 0, 0, 0))]);
        let desk = Fake::new("styled-edit");
        let out = brain(base).run("Save this, then close it.", &desk, &mut |_, _| true, &mut |_| {});
        assert!(out.error.as_ref().is_some_and(|e| e.whole().contains("the server fell over")), "{:?}", out.error);
        assert!(matches!(&out.steps[..], [(Action::Invoke { .. }, Ok(_))]) && desk.done.borrow().len() == 1, "{:?}", out.steps);
        assert_eq!(out.calls.iter().map(|c| (c.usage.input, c.error.is_some())).collect::<Vec<_>>(), [(1000, false), (2000, true)]);
        let mut entry = crate::journal::Entry::default();
        entry.ran("gpt-6-luna", &out);
        assert_eq!((entry.actions.len(), entry.calls.len(), entry.error), (1, 2, out.error.map(|t| t.whole())));
    }

    /// A model that has said it is done is done, whatever becomes of the
    /// rest of its answer. That answer never said what it used, so it is
    /// counted at a guess; through Token Manager nothing is paid for it.
    #[test]
    fn an_answer_that_breaks_off_is_still_counted() {
        let broken = || (200, calls_then(call("1", "done", json!({"message": "Nothing to do."})), "event: error\ndata: {\"type\": \"error\", \"message\": \"gone\"}\n\n"));
        let (base, _) = server(vec![broken()]);
        let asked = brain(base);
        let out = asked.run("Save this.", &Fake::new("styled-edit"), &mut |_, _| true, &mut |_| {});
        assert_eq!((&out.error, out.said.as_deref()), (&None, Some("Nothing to do.")));
        let [made] = &out.calls[..] else { panic!("{:?}", out.calls) };
        assert!(made.usage.input > 1000 && made.usage.output > 0 && made.cost > 0.0 && !made.free && made.error.is_some(), "{made:?}");

        let olos = Count::new(4000).made(&Server::known("olo").unwrap(), "gpt-6-luna", Instant::now(), None);
        assert!(olos.free && olos.cost == 0.0 && olos.usage.input == 1000, "{olos:?}");
        let entry = crate::journal::Entry { calls: vec![olos], ..Default::default() };
        assert_eq!(crate::cost::entry_cost(&entry, &Default::default()), 0.0);
        assert_eq!(crate::cost::entry_cost(&entry.numbers_only(), &Default::default()), 0.0);
    }

    /// The models clicked a file in Tracker, then pressed Delete. Each
    /// call is judged on the screen after the one before, where the file
    /// is selected: the person is asked before Delete, and their no holds.
    #[test]
    fn judges_each_call_on_the_screen_after_the_last() {
        let (base, _) = server(vec![
            (200, streamed(&[call("1", "click", json!({"name": "notes.md", "role": "ListItem", "index": null, "double": false}))])),
            (200, streamed(&[call("2", "press_keys", json!({"chords": ["Delete"]}))])),
            (200, streamed(&[call("3", "done", json!({"message": "Left it."}))])),
        ]);
        let desk = Fake::new("tracker");
        let mut asked = Vec::new();
        let mut confirm = |action: &Action, why: &str| {
            asked.push((action.clone(), why.to_owned()));
            false
        };
        brain(base).run("Delete notes.md.", &desk, &mut confirm, &mut |_| {});
        assert!(matches!(&asked[..], [(Action::Key { .. }, why)] if why.contains("Trash")), "{asked:?}");
        assert!(matches!(&desk.done.borrow()[..], [Action::Click { .. }]), "{:?}", desk.done.borrow());
    }

    /// What the model reads of web pages and GTK and Qt apps: a thing and
    /// the same-named thing inside it once, no nameless option around its
    /// link, a dialog before the page behind it, Chrome's commands with
    /// Olo's keys, no direction marks written as escapes, and one focus.
    #[test]
    fn lists_each_thing_once_and_what_is_in_front_first() {
        use crate::fast::tests::saved;
        let widgets = |name: &str| screen_text(&saved(name)).split("Widgets of the focused window:\n").nth(1).unwrap().to_owned();
        let page = screen_text(&saved("web-wikipedia"));
        assert!(page.contains("Link \"Talk\"") && !page.contains("ListItem \"Talk\"") && page.contains("Back = Cmd+["), "{page}");
        let dialog = widgets("web-wikipedia-languages");
        assert!(dialog.starts_with("Dialog \"Languages\"") && !dialog.contains("ListBoxOption"), "{dialog}");
        let calc = widgets("gtk-calculator");
        assert!(calc.contains("Button \"( )\"") && !calc.contains("\\u{200e}") && !calc.contains("\nButton \"Main Menu\""), "{calc}");
        assert_eq!(widgets("qt-kwrite").matches(" focused").count(), 1);
        let menu = widgets("qt-kwrite-menu");
        assert!(menu.starts_with("PopupMenu \"KWrite\"\nMenuItem \"New\""), "{menu}");
    }
}
