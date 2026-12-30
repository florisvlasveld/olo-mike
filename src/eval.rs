//! Comparing models on commands with known right answers
//! (`tests/eval/commands.json`): each model's first tool call on a saved
//! screen, timed and judged, its cost counted from the tokens it used. The
//! models take turns on each command, so a slow minute of the service falls
//! on all of them alike.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brain::{Brain, ToolCall};
use crate::claude::{Session, Usage};
use crate::screen::{App, Context};

#[derive(Debug, Deserialize)]
struct Cases {
    /// The words may have been said to someone else, as when Mike listens to
    /// anything.
    #[serde(default)]
    overheard: bool,
    cases: Vec<Case>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Case {
    pub app: String,
    pub said: String,
    pub expect: Vec<serde_json::Map<String, Value>>,
    #[serde(default = "one")]
    pub steps: u32,
}

fn one() -> u32 {
    1
}

/// A model as compared: its id, and whether it may think.
#[derive(Debug, Clone)]
pub struct Contender {
    pub model: String,
    pub thinking_off: bool,
    /// The screen is sent ahead and cached before the call
    /// ([`Session::prewarm`](crate::claude::Session::prewarm)).
    pub warm: bool,
}

impl Contender {
    /// `claude-haiku-5-5`, with `/off` for no thinking and `/warm` for the
    /// screen sent ahead: `claude-haiku-5-5/off/warm`.
    pub fn parse(s: &str) -> Contender {
        let mut parts = s.split('/');
        let model = parts.next().unwrap_or("").to_owned();
        let rest: Vec<&str> = parts.collect();
        Contender { model, thinking_off: rest.contains(&"off"), warm: rest.contains(&"warm") }
    }

    pub fn label(&self) -> String {
        format!("{}{}{}", self.model, if self.thinking_off { " (no thinking)" } else { "" }, if self.warm { " warmed" } else { "" })
    }
}

/// Dollars per million tokens: input, output, cache read, 5-minute cache
/// write. From Anthropic's pricing page as read on 29 December 2026.
fn prices(model: &str) -> (f64, f64, f64, f64) {
    match model {
        m if m.starts_with("claude-opus-5-6") => (4.0, 20.0, 0.20, 5.0),
        m if m.starts_with("claude-sonnet-5-6") => (2.0, 10.0, 0.10, 2.50),
        m if m.starts_with("claude-haiku-5-5") => (0.10, 0.50, 0.01, 0.125),
        _ => (5.0, 25.0, 0.50, 6.25),
    }
}

pub fn cost(model: &str, u: &Usage) -> f64 {
    let (i, o, r, w) = prices(model);
    (u.input as f64 * i + u.output as f64 * o + u.cache_read as f64 * r + u.cache_write as f64 * w) / 1e6
}

/// One model's answer to one command.
#[derive(Debug, Clone, Serialize)]
pub struct Result1 {
    pub contender: String,
    pub said: String,
    pub run: u32,
    pub right: bool,
    /// The action as JSON, `done: …`, `text: …` or `error: …`.
    pub got: String,
    pub ms: u64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read: i64,
    pub cache_write: i64,
    pub cost: f64,
    /// How long sending the screen ahead took, when it was.
    pub warm_ms: u64,
    /// Any words the reply had beside its tool call.
    pub text: String,
    /// When the first event came (Claude began to answer) and the first
    /// block of its answer.
    pub first_event: u64,
    pub first_block: u64,
}

/// Whether `action` (as JSON) fits one of `expect`'s patterns.
pub fn fits(action: &Value, expect: &[serde_json::Map<String, Value>]) -> bool {
    expect.iter().any(|pattern| {
        pattern.iter().all(|(key, want)| {
            let got = key.split('.').try_fold(action, |v, k| v.get(k));
            match (got, want) {
                (Some(Value::String(g)), Value::String(w)) if w.starts_with('~') => g.to_lowercase().contains(&w[1..].to_lowercase()),
                (Some(g), w) => g == w,
                (None, _) => false,
            }
        })
    })
}

fn context(fixtures: &Path, app: &str) -> Result<Context, String> {
    // Every Olo app, the same on every computer: the answers don't depend on
    // what this one has installed.
    let apps = crate::apps::OLO_APPS.iter().map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()], ..Default::default() }).collect();
    Context::from_files(&fixtures.join("windows-all.json"), &fixtures.join(format!("tree-{app}.json")), &fixtures.join(format!("menus-{app}.json")), apps)
}

/// Runs `cases` on every contender `runs` times, stopping before the spend
/// passes `budget` dollars. `report` hears each result as it comes.
pub fn run(file: &Path, contenders: &[Contender], runs: u32, budget: f64, report: &mut dyn FnMut(&Result1)) -> Result<Vec<Result1>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let cases: Cases = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let fixtures = file.parent().and_then(Path::parent).map(|t| t.join("fixtures")).ok_or("no fixtures folder")?;
    let session = Session::open()?;
    eprintln!("key from {}", session.source);
    let mut results = Vec::new();
    let mut spent = 0.0;
    for run in 1..=runs {
        for case in &cases.cases {
            let ctx = context(&fixtures, &case.app)?;
            for c in contenders {
                if spent >= budget {
                    eprintln!("stopped: ${spent:.2} spent of a ${budget:.2} budget");
                    return Ok(results);
                }
                let brain = Brain { model: c.model.clone(), effort: "low".into(), notes: if cases.overheard { crate::brain::OVERHEARD.into() } else { String::new() }, ..Brain::from_env() };
                // Sent ahead and finished, as while the person still speaks.
                let warmed = if c.warm { Some(session.prewarm(&brain, c.thinking_off, &ctx)) } else { None };
                let (warm_ms, warm_cost) = match &warmed {
                    Some(Ok((ms, usage))) => (*ms, cost(&c.model, usage)),
                    Some(Err(e)) => {
                        eprintln!("sending the screen ahead failed: {e}");
                        (0, 0.0)
                    }
                    None => (0, 0.0),
                };
                spent += warm_cost;
                let r = match session.first_call(&brain, c.thinking_off, &case.said, &ctx, c.warm) {
                    Ok(first) => {
                        let money = cost(&c.model, &first.usage) + warm_cost;
                        spent += money;
                        let (right, got) = match first.call {
                            Some(Ok(ToolCall::Act(action))) => {
                                let json = serde_json::to_value(&action).unwrap_or(Value::Null);
                                (fits(&json, &case.expect), json.to_string())
                            }
                            // The routing cases expect these: a question answered at once, work handed on.
                            Some(Ok(ToolCall::Done(m))) => {
                                let json = serde_json::json!({"do": "done", "message": m});
                                (fits(&json, &case.expect), format!("done: {m}"))
                            }
                            Some(Ok(ToolCall::HandOff(h))) => {
                                let json = serde_json::json!({"do": "hand_off", "kind": h.kind, "title": h.title, "task": h.task});
                                (fits(&json, &case.expect), json.to_string())
                            }
                            Some(Ok(ToolCall::Steer(job, words))) => {
                                let json = serde_json::json!({"do": "steer", "job": job, "words": words});
                                (fits(&json, &case.expect), json.to_string())
                            }
                            Some(Ok(ToolCall::Point(mark, words))) => {
                                let json = serde_json::json!({"do": "point_at", "message": words, "x": mark.at.x, "y": mark.at.y});
                                (fits(&json, &case.expect), json.to_string())
                            }
                            Some(Err(e)) => (false, format!("error: {e}")),
                            None => (false, format!("text: {}", first.text)),
                        };
                        Result1 {
                            contender: c.label(),
                            said: case.said.clone(),
                            run,
                            right,
                            got,
                            ms: first.ms,
                            input_tokens: first.usage.input,
                            output_tokens: first.usage.output,
                            cache_read: first.usage.cache_read,
                            cache_write: first.usage.cache_write,
                            cost: money,
                            warm_ms,
                            text: first.text.clone(),
                            first_event: first.first_event,
                            first_block: first.first_block,
                        }
                    }
                    Err(e) => Result1 {
                        contender: c.label(),
                        said: case.said.clone(),
                        run,
                        right: false,
                        got: format!("error: {e}"),
                        ms: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read: 0,
                        cache_write: 0,
                        cost: warm_cost,
                        warm_ms,
                        text: String::new(),
                        first_event: 0,
                        first_block: 0,
                    },
                };
                report(&r);
                results.push(r);
            }
        }
    }
    Ok(results)
}

/// Per contender: right / judged, the middle and the slowest-in-ten time to
/// the first tool call, output tokens per call, and dollars.
pub fn summary(results: &[Result1], contenders: &[Contender]) -> String {
    let mut out = String::from("| Model | Right | Middle time | Slowest 1 in 10 | Output tokens per call | Cost | Per command |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for c in contenders {
        let mine: Vec<&Result1> = results.iter().filter(|r| r.contender == c.label()).collect();
        if mine.is_empty() {
            continue;
        }
        let mut ms: Vec<u64> = mine.iter().filter(|r| r.ms > 0).map(|r| r.ms).collect();
        ms.sort();
        let at = |q: f64| ms.get(((ms.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0);
        let right = mine.iter().filter(|r| r.right).count();
        let tokens = mine.iter().map(|r| r.output_tokens).sum::<i64>() as f64 / mine.len() as f64;
        let dollars: f64 = mine.iter().map(|r| r.cost).sum();
        out += &format!("| {} | {right} of {} | {} ms | {} ms | {tokens:.0} | ${dollars:.3} | ${:.4} |\n", c.label(), mine.len(), at(0.5), at(0.9), dollars / mine.len() as f64);
    }
    out
}
