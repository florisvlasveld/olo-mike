//! A job done on OpenAI's Responses API, by a model there.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{Call, Ended, Heard, Opening, Outcome, Reply, Replying, Talk, Tool};
use crate::journal::ModelCall;
use crate::providers::Server;
use crate::responses::{self, Count, JOB, echo, tool_call, words_of};
use crate::trouble::{Trouble, What};

/// How long an answer may show nothing of itself before it is given up. A
/// model that thinks hard is silent for minutes where its account gets no
/// summaries of that.
const SILENCE: Duration = Duration::from_secs(300);

pub(super) struct Responses {
    server: Server,
    model: String,
    effort: String,
    instructions: String,
    /// Mike's own tools, in the API's shape.
    tools: Vec<Value>,
    /// The person's services, each a namespace, and the search among them.
    services: Vec<Value>,
    /// The web searches the job has left.
    searches: i64,
    /// The conversation: the server keeps nothing of it.
    input: Vec<Value>,
    /// The size of the last request ([`Count::carried`]).
    before: (i64, usize),
    /// Whether to ask what it is thinking about. OpenAI refuses that to an
    /// account it hasn't verified.
    summaries: bool,
}

/// An answer that broke off, or never came.
struct Broke {
    trouble: Trouble,
    /// How long to wait before asking again, if that makes sense.
    again: Option<Duration>,
    /// It had begun, so asking again is paid for twice.
    begun: bool,
}

impl Broke {
    fn off(why: impl std::fmt::Display) -> Broke {
        Broke { trouble: format!("The model's answer broke off: {why}").into(), again: Some(Duration::ZERO), begun: true }
    }
}

impl From<Trouble> for Broke {
    fn from(trouble: Trouble) -> Broke {
        Broke { trouble, again: None, begun: false }
    }
}

/// Of the web search, which only the reply it is done in sees: OpenAI keeps
/// nothing for Mike, and doesn't read results that are sent back to it.
/// Untold, a model took back what it had answered, as it saw no sources.
const SEARCHES: &str = "\
What a web search finds is there only in the reply you search in, and gone in the next. So in that same reply call answer or \
suggest with everything you need from it, sources included. When you no longer see what you found, it still holds: don't search \
again to confirm it, and don't take it back.";

impl Responses {
    pub(super) fn new(server: Server, opening: Opening) -> Responses {
        Responses {
            effort: responses::effort(&server, &opening.model, &opening.effort).to_owned(),
            server,
            model: opening.model,
            instructions: if opening.searches > 0 { format!("{}\n\n{SEARCHES}", opening.instructions) } else { opening.instructions },
            tools: opening.tools.into_iter().map(|t| json!({"type": "function", "name": t.name, "description": t.description, "strict": true, "parameters": t.schema})).collect(),
            services: services(opening.services),
            searches: opening.searches,
            input: vec![person(opening.first)],
            before: (0, 0),
            summaries: true,
        }
    }

    fn request(&self) -> Value {
        let mut tools = self.tools.clone();
        if self.searches > 0 {
            tools.push(json!({"type": "web_search"}));
        }
        tools.extend(self.services.iter().cloned());
        let mut request = json!({
            "model": self.model,
            "instructions": self.instructions,
            "tools": tools,
            "tool_choice": "auto",
            "parallel_tool_calls": true,
            "reasoning": {"effort": self.effort},
            "input": self.input,
            "include": ["reasoning.encrypted_content"],
            "store": false,
            "stream": true,
            // As much as Claude may say in one reply, its thoughts included.
            "max_output_tokens": 16000,
            "prompt_cache_key": "mike-jobs",
        });
        if self.summaries {
            request["reasoning"]["summary"] = "auto".into();
        }
        // It counts pages opened and searches among the services too, so a
        // reply may get fewer searches than there are left, never more.
        if self.searches > 0 {
            request["max_tool_calls"] = self.searches.into();
        }
        request
    }

    /// Asks for a reply once.
    async fn ask(&mut self, heard: &UnboundedSender<Heard>, spent: &Mutex<Vec<ModelCall>>) -> Result<Reply, Broke> {
        let key = self.server.key()?;
        let body = serde_json::to_vec(&self.request()).map_err(|e| Trouble::from(e.to_string()))?;
        let mut count = Count::after(self.before, body.len());
        let asked = Instant::now();
        // The answer is read on a thread that may wait. When nobody listens
        // any more, it lets go of the connection at the next event.
        let (tx, mut events) = unbounded_channel();
        let (server, model) = (self.server.clone(), self.model.clone());
        tokio::task::spawn_blocking(move || {
            let mut answer = match responses::send(&server, &model, key.as_deref(), &body, &JOB) {
                Ok(answer) => answer,
                Err((trouble, again)) => {
                    let _ = tx.send(Err(Broke { trouble, again, begun: false }));
                    return;
                }
            };
            while let Some(event) = answer.next().transpose() {
                let last = event.is_err();
                let event = event.map_err(|trouble| Broke { trouble, again: Some(Duration::ZERO), begun: true });
                if tx.send(event).is_err() || last {
                    return;
                }
            }
        });
        let (mut items, mut shown, mut at) = (Vec::new(), Shown::default(), None);
        let ended = loop {
            let event = match tokio::time::timeout(SILENCE, events.recv()).await {
                Ok(Some(Ok(event))) => event,
                Ok(Some(Err(broke))) => break Err(broke),
                Ok(None) => break Err(Broke::off("it has no end")),
                Err(_) => break Err(Broke::off(format!("nothing came for {} minutes", SILENCE.as_secs() / 60))),
            };
            count.take(&event);
            // Counted from its first event, for when nobody waits for its end.
            let made = count.made(&self.server, &self.model, asked, None);
            let mut spent = spent.lock().unwrap();
            match at {
                Some(at) => spent[at] = made,
                None => {
                    at = Some(spent.len());
                    spent.push(made);
                }
            }
            drop(spent);
            for h in shown.by(&event) {
                let _ = heard.send(h);
            }
            match event["type"].as_str().unwrap_or("") {
                "response.output_item.done" => items.push(event["item"].clone()),
                "response.completed" => break Ok(true),
                // Too long, or stopped by a filter.
                "response.incomplete" => break Ok(false),
                _ => {
                    if let Some(trouble) = responses::failed(&self.server, &self.model, &event) {
                        let again = match trouble.what {
                            What::Busy => responses::told_to_wait(trouble.why(), JOB.busy),
                            What::Other => Some(Duration::ZERO),
                            _ => None,
                        };
                        break Err(Broke { trouble, again, begun: true });
                    }
                }
            }
        };
        self.searches -= count.searches;
        match ended {
            Ok(whole) => {
                self.before = count.carried();
                Ok(self.take(items, whole))
            }
            Err(broke) => {
                if let Some(at) = at {
                    spent.lock().unwrap()[at].error = Some(broke.trouble.whole());
                }
                Err(broke)
            }
        }
    }

    /// Takes in the items of a reply, which is `whole` or was cut short: what
    /// a job acts on, with all of it kept for the next request.
    fn take(&mut self, items: Vec<Value>, whole: bool) -> Reply {
        let kind = |i: &Value, kind: &str| i["type"] == kind;
        let calls: Vec<Call> = items
            .iter()
            .filter(|i| kind(i, "function_call"))
            .map(|i| {
                let (name, args) = tool_call(i);
                Call { id: i["call_id"].as_str().unwrap_or_default().to_owned(), name: name.to_owned(), args }
            })
            .collect();
        let messages: Vec<&Value> = items.iter().filter(|i| kind(i, "message")).collect();
        let refusal = messages.iter().find_map(|m| m["content"].as_array()?.iter().find_map(|c| c["refusal"].as_str()));
        // What it says on the way isn't its answer, where it tells them apart.
        let answer: Vec<String> = messages.iter().filter(|m| m["phase"] == "final_answer").map(|m| spoken(m)).collect();
        let answer = if answer.is_empty() { messages.iter().map(|m| spoken(m)).collect() } else { answer };
        let ended = match () {
            () if !whole || refusal.is_some() => Ended::Cut,
            () if !calls.is_empty() => Ended::Calls,
            () => Ended::Said,
        };
        let text = refusal.map_or_else(|| answer.join("\n"), str::to_owned).trim().to_owned();
        self.input.extend(items.into_iter().filter(|i| !kind(i, "message") || !words_of(i).is_empty()).filter_map(echo));
        // (A search is done within the reply that asks for it.)
        Reply { text, calls, ended, searching: false }
    }
}

impl Talk for Responses {
    fn reply<'a>(&'a mut self, heard: UnboundedSender<Heard>, spent: &'a Mutex<Vec<ModelCall>>) -> Replying<'a> {
        Box::pin(async move {
            // Asked again twice where that costs nothing, once where it does.
            let mut left = 2;
            loop {
                let Broke { trouble, again, begun } = match self.ask(&heard, spent).await {
                    Ok(reply) => return Ok(reply),
                    Err(broke) => broke,
                };
                if self.summaries && !begun && trouble.why().to_lowercase().contains("summar") {
                    self.summaries = false;
                    continue;
                }
                let Some(wait) = again.filter(|_| left > 0) else { return Err(trouble) };
                left -= if begun { 2 } else { 1 };
                tokio::time::sleep(wait).await;
            }
        })
    }

    fn answer(&mut self, results: Vec<Outcome>, words: Vec<String>) {
        // The API has no mark for a call that failed.
        self.input.extend(results.into_iter().map(|r| json!({"type": "function_call_output", "call_id": r.id, "output": if r.ok { r.told } else { format!("Error: {}", r.told) }})));
        self.input.extend(words.into_iter().map(person));
    }
}

/// Something the person says, as an input item.
fn person(text: String) -> Value {
    json!({"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]})
}

/// The tools of the person's services: a namespace for each service, of
/// which the model sees the name and what it has until it looks further, and
/// the search that lets it.
fn services(tools: Vec<Tool>) -> Vec<Value> {
    let mut services: Vec<(String, Vec<String>, Vec<Value>)> = Vec::new();
    for t in tools {
        let (service, short) = t.name.split_once("__").unwrap_or((&t.name, &t.name));
        let at = services.iter().position(|(name, ..)| name == service).unwrap_or_else(|| {
            services.push((service.to_owned(), Vec::new(), Vec::new()));
            services.len() - 1
        });
        services[at].1.push(short.to_owned());
        services[at].2.push(json!({"type": "function", "name": t.name, "description": t.description, "strict": false, "defer_loading": true, "parameters": plain(t.schema)}));
    }
    if services.is_empty() {
        return Vec::new();
    }
    let spaces = services.into_iter().map(|(name, has, tools)| {
        let about: String = format!("The person's own service {name}. Its tools: {}", has.join(", ")).chars().take(1000).collect();
        json!({"type": "namespace", "name": name, "description": about, "tools": tools})
    });
    [json!({"type": "tool_search"})].into_iter().chain(spaces).collect()
}

/// A tool's schema as OpenAI takes it: an object with properties, and at its
/// top nothing that chooses between shapes. One that isn't has the whole
/// request refused, and the service checks what it gets itself.
fn plain(schema: Value) -> Value {
    let mut schema = if let Value::Object(o) = schema { o } else { serde_json::Map::new() };
    for choice in ["oneOf", "anyOf", "allOf", "enum", "not"] {
        schema.remove(choice);
    }
    schema.insert("type".into(), "object".into());
    schema.entry("properties").or_insert_with(|| json!({}));
    schema.into()
}

/// The words of a message, for a person to hear: without the links that
/// stand in them for the pages it used.
fn spoken(message: &Value) -> String {
    let mut said = String::new();
    for part in message["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "output_text") {
        let mut text: Vec<char> = part["text"].as_str().unwrap_or("").chars().collect();
        let mut links: Vec<(usize, usize, &str)> = part["annotations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some((usize::try_from(a["start_index"].as_u64()?).ok()?, usize::try_from(a["end_index"].as_u64()?).ok()?, a["url"].as_str()?)))
            .collect();
        links.sort_unstable();
        for (from, to, url) in links.into_iter().rev() {
            // Only the link itself: were the words it is about marked, they
            // would have to stay.
            if text.get(from..to).is_some_and(|marked| marked.iter().collect::<String>().contains(url)) {
                let from = from - text[..from].iter().rev().take_while(|c| **c == ' ').count();
                text.drain(from..to);
            }
        }
        said.extend(text);
    }
    said
}

/// What an answer has shown of itself so far.
#[derive(Default)]
struct Shown {
    /// The summary of its thoughts that is coming in, until its title is
    /// known.
    summary: Option<String>,
}

impl Shown {
    /// What `event` shows.
    fn by(&mut self, event: &Value) -> Vec<Heard> {
        let item = &event["item"];
        let search = item["type"] == "web_search_call";
        let query = || {
            let action = &item["action"];
            let looks = matches!(action["type"].as_str(), None | Some("search"));
            looks.then(|| action["query"].as_str().or(action["queries"][0].as_str()).unwrap_or("").trim().to_owned())
        };
        match event["type"].as_str().unwrap_or("") {
            "response.reasoning_summary_part.added" => self.summary = Some(String::new()),
            "response.reasoning_summary_text.delta" => {
                if let Some(summary) = &mut self.summary {
                    summary.push_str(event["delta"].as_str().unwrap_or(""));
                    if let Some(title) = title(summary) {
                        self.summary = None;
                        return vec![Heard::Title(title)];
                    }
                }
            }
            // What it searches for is mostly known only when it has.
            "response.output_item.added" if search => return query().map(Heard::Search).into_iter().collect(),
            "response.output_item.done" if search => return query().filter(|q| !q.is_empty()).map(Heard::Search).into_iter().chain([Heard::Found]).collect(),
            _ => {}
        }
        Vec::new()
    }
}

/// The title a summary begins with, in bold, once it has come in.
fn title(summary: &str) -> Option<String> {
    let (title, _) = summary.trim_start().strip_prefix("**")?.split_once("**")?;
    Some(title.trim().trim_end_matches('.').to_owned()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brain::tests::{call, server, streamed};

    fn openai(base: &str, searches: i64, services: Vec<Tool>) -> Responses {
        let tool = Tool { name: "done".into(), description: "Ends it.".into(), schema: json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}) };
        let opening = Opening { model: "gpt-6.1-terra".into(), effort: "medium".into(), instructions: "Do it.".into(), tools: vec![tool], services, searches, first: "Find a quote.".into() };
        Responses::new(Server::at(base), opening)
    }

    /// Asks for a reply; what it showed of itself, and the calls it took.
    fn asked(talk: &mut Responses) -> (Result<Reply, Trouble>, Vec<Heard>, Vec<ModelCall>) {
        let (tx, mut rx) = unbounded_channel();
        let spent = Mutex::default();
        let reply = crate::worker::runtime().unwrap().block_on(talk.reply(tx, &spent));
        (reply, std::iter::from_fn(|| rx.try_recv().ok()).collect(), spent.into_inner().unwrap())
    }

    fn events(all: &[Value]) -> String {
        all.iter().map(|e| format!("data: {e}\n\n")).collect()
    }

    fn done(item: Value) -> Value {
        json!({"type": "response.output_item.done", "item": item})
    }

    fn service(name: &str) -> Tool {
        Tool { name: name.into(), description: "Finds.".into(), schema: json!({"type": "object", "anyOf": []}) }
    }

    /// Mike's own tools are strict, the web search is there while there are
    /// searches left, and each service is a namespace that opens on demand.
    #[test]
    fn asks_for_what_the_job_may_use() {
        let all = openai("http://127.0.0.1:9", 3, ["notes__lookup", "todo__add", "notes__write"].map(service).into()).request();
        let kinds: Vec<_> = all["tools"].as_array().unwrap().iter().map(|t| (t["type"].as_str().unwrap(), t["name"].as_str().unwrap_or(""))).collect();
        assert_eq!(kinds, [("function", "done"), ("web_search", ""), ("tool_search", ""), ("namespace", "notes"), ("namespace", "todo")]);
        let notes = &all["tools"][3];
        assert_eq!(notes["description"], "The person's own service notes. Its tools: lookup, write");
        let lookup = json!({"type": "function", "name": "notes__lookup", "description": "Finds.", "strict": false, "defer_loading": true, "parameters": {"type": "object", "properties": {}}});
        assert_eq!((&notes["tools"][0], &all["tools"][0]["strict"]), (&lookup, &json!(true)));
        assert_eq!((&all["max_tool_calls"], &all["store"], &all["reasoning"]), (&json!(3), &json!(false), &json!({"effort": "medium", "summary": "auto"})));
        let none = openai("http://127.0.0.1:9", 0, Vec::new()).request();
        assert_eq!((none["tools"].as_array().unwrap().len(), none.get("max_tool_calls"), &none["instructions"]), (1, None, &json!("Do it.")));
        assert!(all["instructions"].as_str().is_some_and(|i| i.starts_with("Do it.\n\nWhat a web search finds")), "{}", all["instructions"]);
    }

    /// The whole conversation goes along each time: the reply as it came,
    /// the results of its calls, then the person's words.
    #[test]
    fn a_reply_is_answered() {
        let thought = json!({"type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "sealed"});
        let search = json!({"type": "web_search_call", "id": "ws_1", "status": "completed", "action": {"type": "search", "query": "patience"}});
        let first = streamed(&[thought, search, call("a", "plan", json!({"steps": []})), call("b", "plan", json!({}))]);
        let (base, requests) = server(vec![(200, first), (200, streamed(&[]))]);
        let mut talk = openai(&base, 1, Vec::new());
        let (reply, heard, spent) = asked(&mut talk);
        let reply = reply.unwrap();
        assert_eq!((reply.ended, reply.searching, reply.calls[0].id.as_str(), &reply.calls[0].args), (Ended::Calls, false, "call_a", &json!({"steps": []})));
        assert_eq!(heard, [Heard::Search("patience".into()), Heard::Search("patience".into()), Heard::Found]);
        assert_eq!((spent.len(), spent[0].usage.web_searches), (1, 1));
        let outcome = |id: &str, ok| Outcome { id: id.into(), told: "It went.".into(), ok };
        talk.answer(vec![outcome("call_a", true), outcome("call_b", false)], vec!["Shorter.".into()]);
        assert_eq!(asked(&mut talk).0.unwrap().ended, Ended::Said);
        let second = &requests.lock().unwrap()[1];
        let input = second["input"].as_array().unwrap();
        assert_eq!(
            input.iter().map(|i| i["type"].as_str().unwrap()).collect::<Vec<_>>(),
            ["message", "reasoning", "web_search_call", "function_call", "function_call", "function_call_output", "function_call_output", "message"]
        );
        assert_eq!((&input[5]["output"], &input[6]["output"]), (&json!("It went."), &json!("Error: It went.")));
        assert!(input.iter().all(|i| i.get("id").is_none()));
        // The one search it had is used up.
        assert_eq!((second["tools"].as_array().unwrap().len(), second.get("max_tool_calls")), (1, None));
    }

    /// The answer without what was said on the way and without its links;
    /// a refusal, and an answer that was too long, end the job.
    #[test]
    fn what_it_says_is_for_the_ear() {
        let mut talk = openai("http://127.0.0.1:9", 0, Vec::new());
        let message = |phase: &str, text: &str, annotations: Value| json!({"type": "message", "phase": phase, "content": [{"type": "output_text", "text": text, "annotations": annotations}]});
        let text = "Één bron: geduld ([a.example](https://a.example/x)). Dat was het.";
        let from = text.chars().position(|c| c == '(').unwrap();
        let to = text.chars().position(|c| c == ')').unwrap() + 2;
        let link = json!([{"type": "url_citation", "url": "https://a.example/x", "start_index": from, "end_index": to}, {"type": "url_citation", "url": "https://b.example", "start_index": 0, "end_index": 3}]);
        let reply = talk.take(vec![message("commentary", "Looking.", json!([])), message("final_answer", text, link)], true);
        assert_eq!((reply.text.as_str(), reply.ended), ("Één bron: geduld. Dat was het.", Ended::Said));
        assert_eq!((talk.input.len(), &talk.input[1]["phase"]), (3, &json!("commentary")));
        assert_eq!(talk.take(vec![message("", "Half", json!([]))], false).ended, Ended::Cut);
        let no = json!({"type": "message", "content": [{"type": "refusal", "refusal": "I can't help with that."}]});
        let reply = talk.take(vec![no], true);
        assert_eq!((reply.text.as_str(), reply.ended, talk.input.len()), ("I can't help with that.", Ended::Cut, 4));
    }

    /// The titles of its thoughts, each once it is whole; no title, nothing.
    #[test]
    fn shows_what_it_thinks_about() {
        let mut shown = Shown::default();
        let mut hear = |kind: &str, delta: &str| shown.by(&json!({"type": format!("response.reasoning_summary_{kind}"), "delta": delta}));
        assert_eq!(hear("part.added", ""), []);
        assert_eq!((hear("text.delta", "**Comparing the"), hear("text.delta", " sources.**\n\nI ")), (vec![], vec![Heard::Title("Comparing the sources".into())]));
        assert_eq!((hear("text.delta", "**will** look"), hear("part.added", ""), hear("text.delta", "No title **here**")), (vec![], vec![], vec![]));
    }

    /// An answer that breaks off is asked for again once, and both are
    /// counted; a busy server twice; summaries that an account doesn't get
    /// aren't asked for again.
    #[test]
    fn is_asked_again_where_that_helps() {
        let good = || (200, streamed(&[call("a", "done", json!({}))]));
        let halfway = || (200, events(&[done(call("a", "plan", json!({})))]));
        let error = |status, code: &str, message: &str| (status, json!({"error": {"message": message, "code": code}}).to_string());
        let slow = json!({"type": "response.failed", "response": {"error": {"code": "rate_limit_exceeded", "message": "Please try again in 1ms."}}});
        for (replies, asks, counted, what) in [
            (vec![halfway(), good()], 2, 2, None),
            (vec![halfway(), halfway(), good()], 2, 2, Some(What::Other)),
            (vec![(200, events(&[slow])), good()], 2, 2, None),
            (vec![error(503, "", ""), error(503, "", ""), good()], 3, 1, None),
            (vec![error(401, "invalid_api_key", ""), good()], 1, 0, Some(What::Key)),
            (vec![error(400, "unsupported_value", "Your organization must be verified to generate reasoning summaries."), good()], 2, 1, None),
        ] {
            let (base, requests) = server(replies);
            let mut talk = openai(&base, 0, Vec::new());
            let (reply, _, spent) = asked(&mut talk);
            assert_eq!((reply.as_ref().err().map(|t| t.what), requests.lock().unwrap().len(), spent.len()), (what, asks, counted), "{reply:?}");
            // Of one that broke off, nothing goes back.
            assert_eq!(talk.input.len(), if what.is_none() { 2 } else { 1 });
            assert_eq!(talk.summaries, !requests.lock().unwrap()[0].to_string().is_empty() && !requests.lock().unwrap().last().unwrap()["reasoning"]["summary"].is_null());
        }
    }
}
