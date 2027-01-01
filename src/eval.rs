//! Comparing models on commands with known right answers
//! (`tests/eval/commands.json`): each model's first tool call on a saved
//! screen, timed and judged, its cost counted from the tokens it used. The
//! models take turns on each command, so a slow minute falls on all of them
//! alike, and each is asked over a connection that is already open, as Mike
//! asks it.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::brain::{Brain, Keep, Provider, ToolCall};
use crate::memo::{self, Memo};
use crate::providers;
use crate::screen::{App, Context};
use crate::settings::{Effort, Named};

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
    /// What the person told Mike before, as it goes along.
    #[serde(default)]
    pub told: Vec<String>,
}

fn one() -> u32 {
    1
}

/// A model as compared: who has it, and how it is asked.
#[derive(Debug, Clone)]
pub struct Contender {
    /// As it was named: `openai:gpt-6-luna/off`.
    pub name: String,
    pub provider: Provider,
    pub model: String,
    pub effort: String,
    pub thinking_off: bool,
    /// The screen is sent ahead and cached before the call
    /// ([`Session::prewarm`](crate::claude::Session::prewarm)).
    pub warm: bool,
}

impl Contender {
    /// `claude-haiku-5-5`, with what follows the last slashes: `/off` for no
    /// thinking, an effort (`/medium`; low unless one is named), `/warm` for
    /// the screen sent ahead (Claude alone). `openai:` before it says whose it
    /// is; without that, a model whose name starts with `claude-` is Claude's
    /// and any other is asked at the settings' `responses_url`.
    pub fn parse(s: &str) -> Result<Contender, String> {
        let name = s.trim();
        let settings = crate::settings::get();
        let (whose, mut model) = providers::split(settings, name);
        let (mut effort, mut thinking_off, mut warm) = ("low", false, false);
        // From the end: a model's own name may have a slash in it.
        while let Some((before, last)) = model.rsplit_once('/') {
            match last {
                "off" => thinking_off = true,
                "warm" => warm = true,
                _ if Effort::ALL.iter().any(|(e, _)| *e == last) => effort = last,
                _ => break,
            }
            model = before;
        }
        if model.is_empty() {
            return Err(format!("“{name}” names no model"));
        }
        let provider = match whose {
            Some(whose) => providers::named(settings, whose).map_err(|t| t.whole())?,
            None if model.starts_with("claude-") => Provider::Claude,
            None => Provider::Responses(providers::Server::at(&settings.models.responses_url)),
        };
        if warm && provider != Provider::Claude {
            return Err(format!("{name}: only Claude is sent the screen ahead"));
        }
        Ok(Contender { name: name.to_owned(), provider, model: model.to_owned(), effort: effort.to_owned(), thinking_off, warm })
    }

    /// The model as Mike would ask it.
    fn brain(&self, notes: &str) -> Brain {
        Brain { provider: self.provider.clone(), model: self.model.clone(), effort: self.effort.clone(), thinking_off: self.thinking_off, max_steps: 1, notes: notes.to_owned() }
    }
}

/// One model's answer to one command.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Result1 {
    pub contender: String,
    pub said: String,
    pub run: u32,
    pub right: bool,
    /// No answer came: the server refused or broke off. That says nothing of
    /// what the model would have chosen.
    pub failed: bool,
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
    let prices = &crate::settings::get().prices;
    // A key that is missing is said before anything is spent.
    for c in contenders {
        match &c.provider {
            Provider::Claude => eprintln!("{}: at Claude, key from {}", c.name, crate::claude::session().map_err(|t| t.whole())?.source),
            Provider::Responses(server) => eprintln!("{}: at {}, {}", c.name, server.base, if server.key().map_err(|t| t.whole())?.is_some() { "with its key" } else { "without a key" }),
        }
    }
    let notes = if cases.overheard { crate::brain::OVERHEARD } else { "" };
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
                let told: Vec<Memo> = case.told.iter().map(|t| Memo { said: t.clone(), ..Memo::default() }).collect();
                let brain = c.brain(&[memo::given(&told).as_deref().unwrap_or(""), notes, &crate::cost::for_a_model(crate::journal::now())].join("\n\n"));
                let mut r = Result1 { contender: c.name.clone(), said: case.said.clone(), run, ..Result1::default() };
                // Sent ahead and finished, as while the person still speaks.
                if c.warm {
                    match crate::claude::session().and_then(|s| s.prewarm(&brain, &ctx)) {
                        Ok((ms, usage)) => (r.warm_ms, r.cost) = (ms, prices.cost(&c.model, &usage)),
                        Err(e) => eprintln!("sending the screen ahead failed: {}", e.whole()),
                    }
                }
                match brain.first_call(&case.said, &ctx, c.warm) {
                    Ok(first) => {
                        r.cost += first.cost;
                        (r.ms, r.first_event, r.first_block) = (first.ms, first.first_event, first.first_block);
                        (r.input_tokens, r.output_tokens) = (first.usage.input, first.usage.output);
                        (r.cache_read, r.cache_write) = (first.usage.cache_read, first.usage.cache_write);
                        (r.right, r.got) = judged(first.call, &first.text, &case.expect);
                        r.failed = first.broke.is_some();
                        r.text = first.text;
                    }
                    Err(t) => (r.failed, r.got) = (true, format!("error: {}", t.whole())),
                }
                spent += r.cost;
                report(&r);
                results.push(r);
            }
        }
    }
    Ok(results)
}

/// Whether what the model did fits what was expected, and what it was.
fn judged(call: Option<Result<ToolCall, String>>, text: &str, expect: &[serde_json::Map<String, Value>]) -> (bool, String) {
    let json = match call {
        Some(Ok(ToolCall::Act(action))) => serde_json::to_value(&action).unwrap_or(Value::Null),
        // The routing cases expect these: a question answered at once, work handed on.
        Some(Ok(ToolCall::Done(m))) => return (fits(&json!({"do": "done", "message": m}), expect), format!("done: {m}")),
        Some(Ok(ToolCall::HandOff(h))) => json!({"do": "hand_off", "kind": h.kind, "title": h.title, "task": h.task}),
        Some(Ok(ToolCall::Steer(job, words))) => json!({"do": "steer", "job": job, "words": words}),
        Some(Ok(ToolCall::Keep(Keep::Remember(w), message))) => json!({"do": "remember", "words": w.words, "this": w.this, "about": w.about, "when": w.when, "replaces": w.replaces, "message": message}),
        Some(Ok(ToolCall::Keep(Keep::Forget { told, diary }, message))) => json!({"do": "forget", "numbers": told, "diary": diary, "message": message}),
        Some(Ok(ToolCall::Recall(w))) => json!({"do": "recall", "words": w.words, "from": w.from, "to": w.to}),
        Some(Ok(ToolCall::Point(mark, words))) => json!({"do": "point_at", "message": words, "x": mark.at.x, "y": mark.at.y}),
        Some(Err(e)) => return (false, format!("error: {e}")),
        None => return (false, format!("text: {text}")),
    };
    (fits(&json, expect), json.to_string())
}

/// Per contender: right / judged (and how many of those gave no answer), the middle and the slowest-in-ten time to
/// the first tool call, output tokens per call, and dollars.
pub fn summary(results: &[Result1], contenders: &[Contender]) -> String {
    let mut out = String::from("| Model | Right | Middle time | Slowest 1 in 10 | Output tokens per call | Cost | Per command |\n| --- | --- | --- | --- | --- | --- | --- |\n");
    for c in contenders {
        let mine: Vec<&Result1> = results.iter().filter(|r| r.contender == c.name).collect();
        if mine.is_empty() {
            continue;
        }
        let mut ms: Vec<u64> = mine.iter().filter(|r| r.ms > 0).map(|r| r.ms).collect();
        ms.sort();
        let at = |q: f64| ms.get(((ms.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0);
        let right = mine.iter().filter(|r| r.right).count();
        let failed = match mine.iter().filter(|r| r.failed).count() {
            0 => String::new(),
            n => format!(" ({n} without an answer)"),
        };
        let tokens = mine.iter().map(|r| r.output_tokens).sum::<i64>() as f64 / mine.len() as f64;
        let dollars: f64 = mine.iter().map(|r| r.cost).sum();
        out += &format!("| {} | {right} of {}{failed} | {} ms | {} ms | {tokens:.0} | ${dollars:.3} | ${:.5} |\n", c.name, mine.len(), at(0.5), at(0.9), dollars / mine.len() as f64);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::tests::{call, server, streamed};
    use crate::providers::Server;

    #[test]
    fn a_contender_says_whose_it_is_and_how_it_is_asked() {
        let parse = |s: &str| Contender::parse(s).unwrap();
        let whose = |c: &Contender| match &c.provider {
            Provider::Claude => "claude".to_owned(),
            Provider::Responses(s) => s.name.clone(),
        };
        let c = parse("claude-haiku-5-5/off/warm");
        assert_eq!((whose(&c).as_str(), c.model.as_str(), c.thinking_off, c.warm, c.effort.as_str()), ("claude", "claude-haiku-5-5", true, true, "low"));
        let c = parse("openai:gpt-6.1-terra/medium");
        assert_eq!((whose(&c).as_str(), c.model.as_str(), c.thinking_off, c.effort.as_str()), ("openai", "gpt-6.1-terra", false, "medium"));
        // A slash and a colon of the model's own stay in its name.
        let c = parse("openrouter:anthropic/claude-haiku-5.5/off");
        assert_eq!((whose(&c).as_str(), c.model.as_str(), c.thinking_off), ("openrouter", "anthropic/claude-haiku-5.5", true));
        let c = parse(" ollama:qwen3:8b ");
        assert_eq!((whose(&c).as_str(), c.model.as_str(), c.name.as_str()), ("ollama", "qwen3:8b", "ollama:qwen3:8b"));
        assert!(Contender::parse("openai:gpt-6-luna/warm").is_err() && Contender::parse("openai:/off").is_err());
    }

    /// Two models of the Responses API, compared without a Claude session:
    /// each gets the case in turn, asked as it was named, and one that gives
    /// no answer isn't taken for one that chose wrong.
    #[test]
    fn compares_without_claude() {
        let usage = json!({"type": "response.completed", "response": {"usage": {"input_tokens": 1_000_000, "output_tokens": 0}}});
        let saves = streamed(&[call("1", "invoke", json!({"command": "save"}))]).replace("event: response.completed", &format!("data: {usage}\n\nevent: response.completed"));
        let closes = streamed(&[call("1", "close_window", json!({"window": null}))]);
        let (base, requests) = server(vec![(200, saves.clone()), (200, closes), (200, saves), (429, json!({"error": {"message": "slow down", "code": "insufficient_quota"}}).to_string())]);
        let scratch = crate::journal::tests::Scratch::new("eval");
        std::fs::create_dir(scratch.0.join("eval")).unwrap();
        std::os::unix::fs::symlink(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"), scratch.0.join("fixtures")).unwrap();
        let cases = scratch.0.join("eval/cases.json");
        std::fs::write(&cases, r#"{"cases": [{"app": "styled-edit", "said": "Save this.", "expect": [{"do": "invoke", "command": "save"}]}]}"#).unwrap();
        let contender = |s: &str| Contender { provider: Provider::Responses(Server::at(&base)), ..Contender::parse(s).unwrap() };
        let both = [contender("openai:gpt-6-luna/off"), contender("openai:gpt-6.1-terra/medium")];
        let mut heard = 0;
        let results = run(&cases, &both, 2, 1.0, &mut |_| heard += 1).unwrap();
        assert_eq!(results.iter().map(|r| (r.right, r.failed)).collect::<Vec<_>>(), [(true, false), (false, false), (true, false), (false, true)], "{results:?}");
        assert_eq!(heard, 4);
        // A million tokens of Luna's cost $0.10.
        assert!((results[0].cost - 0.1).abs() < 1e-9, "{}", results[0].cost);
        assert!(results[3].got.starts_with("error: ") && results[3].got.contains("The model's server answered 429: slow down"), "{}", results[3].got);
        let asked: Vec<_> = requests.lock().unwrap().iter().map(|r| (r["model"].clone(), r["reasoning"]["effort"].clone())).collect();
        assert_eq!(asked[..2], [(json!("gpt-6-luna"), json!("none")), (json!("gpt-6.1-terra"), json!("medium"))]);
        let table = summary(&results, &both);
        assert!(table.contains("| openai:gpt-6-luna/off | 2 of 2 |") && table.contains("0 of 2 (1 without an answer)"), "{table}");
    }
}
