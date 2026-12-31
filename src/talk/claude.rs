//! A job done by Claude, on Anthropic's Messages API.

use std::sync::Mutex;

use anthropic::Client;
use anthropic::types::beta::messages::{
    BetaCacheControlEphemeral, BetaContentBlock, BetaContentBlockParam, BetaFallbacksParam, BetaMessage, BetaMessageParam, BetaOutputConfig, BetaStopReason, BetaTextBlockParam,
    BetaThinkingConfigAdaptive, BetaThinkingDisplayMode, BetaTool, BetaToolInputSchema, BetaToolSearchToolBm25_20251119, BetaToolSearchToolBm25_20251119Type, BetaToolUnion, BetaWebSearchTool20250305,
    BetaWebSearchTool20260318, MessageCreateParams,
};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::{Call, Ended, Heard, Opening, Outcome, Reply, Replying, Talk, Tool};
use crate::claude::{effort, follow};
use crate::journal::ModelCall;

pub(super) struct Claude {
    client: &'static Client,
    model: String,
    /// The next request: the conversation up to the last reply.
    params: MessageCreateParams,
    /// The last reply, until it is answered.
    last: Option<BetaMessage>,
}

impl Claude {
    pub(super) fn new(client: &'static Client, opening: Opening) -> Claude {
        Claude { client, model: opening.model.clone(), params: request(opening), last: None }
    }

    fn add(&mut self, message: impl Into<BetaMessageParam>) {
        self.params = self.params.clone().add_message(message);
    }

    /// Takes in a whole reply: what a job acts on, with the rest kept for the
    /// next request.
    fn take(&mut self, mut reply: BetaMessage) -> Reply {
        // Blocks before the last fallback came from a model that refused.
        if let Some(i) = reply.content.iter().rposition(|b| b.kind() == "fallback") {
            reply.content.drain(..i);
        }
        reply.content.retain(|b| !matches!(b, BetaContentBlock::Text(t) if t.text.is_empty()));
        let ended = match reply.stop_reason {
            // A server tool (web search) ran long: sent back, it goes on.
            Some(BetaStopReason::PauseTurn) => Ended::Paused,
            Some(BetaStopReason::ToolUse) => Ended::Calls,
            Some(BetaStopReason::EndTurn) => Ended::Said,
            _ => Ended::Cut,
        };
        let told = Reply {
            text: reply.text().trim().to_owned(),
            calls: reply.tool_uses().map(|c| Call { id: c.id.clone(), name: c.name.clone(), args: c.input.clone() }).collect(),
            ended,
            searching: open_search(&reply.content),
        };
        if ended == Ended::Paused {
            self.add(reply)
        } else {
            self.last = Some(reply)
        }
        told
    }
}

impl Talk for Claude {
    fn reply<'a>(&'a mut self, heard: UnboundedSender<Heard>, spent: &'a Mutex<Vec<ModelCall>>) -> Replying<'a> {
        Box::pin(async move {
            let reply = follow(self.client, &self.params, &self.model, spent, move |h| {
                let _ = heard.send(h);
            })
            .await?;
            Ok(self.take(reply))
        })
    }

    fn answer(&mut self, results: Vec<Outcome>, words: Vec<String>) {
        let Some(last) = self.last.take() else { return };
        let mut said: Vec<BetaContentBlockParam> = Vec::new();
        for r in results {
            if let Some(call) = last.tool_uses().find(|c| c.id == r.id) {
                said.push(if r.ok { call.result(r.told).into() } else { call.error_result(r.told).into() });
            }
        }
        said.extend(words.into_iter().map(|w| BetaTextBlockParam::new(w).into()));
        if !last.content.is_empty() {
            self.add(last);
        }
        self.add(BetaMessageParam::user(said));
    }
}

/// The first request: tools, instructions and the task.
fn request(opening: Opening) -> MessageCreateParams {
    let tool = |t: Tool| BetaTool::new(t.name, BetaToolInputSchema::from_raw(t.schema)).description(t.description);
    let mut tools: Vec<BetaToolUnion> = opening.tools.into_iter().map(|t| tool(t).strict(true).into()).collect();
    if opening.searches > 0 {
        // The search without the code that filters its results answered
        // in about 5.5 s with one search, where the newer one took 13 to
        // 17 s and three to five (docs/MEASURED.md, “Searching the
        // web”). `MIKE_WEB_SEARCH=filtered` takes the newer one.
        if std::env::var("MIKE_WEB_SEARCH").as_deref() == Ok("filtered") {
            tools.push(BetaWebSearchTool20260318::new().max_uses(opening.searches).into());
        } else {
            tools.push(BetaWebSearchTool20250305::new().max_uses(opening.searches).into());
        }
    }
    if !opening.services.is_empty() {
        tools.push(BetaToolSearchToolBm25_20251119::new(BetaToolSearchToolBm25_20251119Type::ToolSearchToolBm25).into());
        tools.extend(opening.services.into_iter().map(|t| tool(t).defer_loading(true).into()));
    }
    let mut params = MessageCreateParams::new(opening.model.as_str(), [BetaMessageParam::user(opening.first)], 16000)
        .system([BetaTextBlockParam::new(opening.instructions).cache_control(BetaCacheControlEphemeral::new())])
        .tools(tools)
        // The newer web search filters its results in code, which can't
        // be combined with one tool call at a time; a job runs several in
        // order either way.
        .output_config(BetaOutputConfig::new().effort(effort(&opening.effort)))
        // The conversation grows call by call: cache it as it goes.
        .cache_control(BetaCacheControlEphemeral::new());
    if !opening.model.starts_with("claude-haiku") {
        params = params.add_beta("server-side-fallback-2026-07-01").fallbacks(BetaFallbacksParam::Default);
    }
    // Short titles of what it is thinking about, for the line. Only from
    // models that think unless told not to: asking changes nothing else.
    if ["claude-sonnet-5", "claude-opus-5", "claude-haiku-5", "claude-fable-5"].iter().any(|m| opening.model.starts_with(m)) {
        params = params.add_beta("thinking-display-titles-2026-12-01").thinking(BetaThinkingConfigAdaptive::new().display(BetaThinkingDisplayMode::Titles));
    }
    params
}

/// Whether a reply asks for a search (or another tool of Anthropic's) whose
/// result isn't in it. That happens when it also calls a tool of Mike's.
fn open_search(reply: &[BetaContentBlock]) -> bool {
    let blocks: Vec<Value> = reply.iter().filter_map(|b| serde_json::to_value(b).ok()).collect();
    blocks.iter().any(|b| b["type"] == "server_tool_use" && !blocks.iter().any(|r| r["tool_use_id"] == b["id"]))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn claude(model: &str, searches: i64, services: Vec<Tool>) -> Claude {
        let client = Box::leak(Box::new(Client::builder().api_key("stand-in").build().unwrap()));
        let tool = Tool { name: "done".into(), description: "Ends it.".into(), schema: json!({"type": "object", "properties": {}, "required": [], "additionalProperties": false}) };
        Claude::new(client, Opening { model: model.into(), effort: "high".into(), instructions: "Do it.".into(), tools: vec![tool], services, searches, first: "Find a quote.".into() })
    }

    fn reply(stop: &str, content: Value) -> BetaMessage {
        let usage = json!({"input_tokens": 1, "output_tokens": 1});
        serde_json::from_value(
            json!({"id": "msg_1", "type": "message", "role": "assistant", "model": "claude-sonnet-5-6", "content": content, "stop_reason": stop, "stop_sequence": null, "usage": usage}),
        )
        .unwrap()
    }

    fn messages(c: &Claude) -> Vec<Value> {
        serde_json::to_value(&c.params).unwrap()["messages"].as_array().unwrap().clone()
    }

    fn search(id: &str) -> Value {
        json!({"type": "server_tool_use", "id": id, "name": "web_search", "input": {"query": "patience"}})
    }

    /// Mike's tools come first, then the web search, then the services' tools
    /// behind a search of their own; what isn't there isn't asked for.
    #[test]
    fn asks_for_what_the_job_may_use() {
        let kinds = |c: &Claude| serde_json::to_value(&c.params).unwrap()["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
        let service = Tool { name: "todo__add".into(), description: "Adds.".into(), schema: json!({"type": "object"}) };
        let all = claude("claude-sonnet-5-6", 3, vec![service]);
        assert_eq!(kinds(&all), ["done", "web_search", "tool_search_tool_bm25", "todo__add"]);
        let asked = serde_json::to_value(&all.params).unwrap();
        assert_eq!((&asked["tools"][1]["max_uses"], &asked["tools"][3]["defer_loading"], &asked["output_config"]["effort"]), (&json!(3), &json!(true), &json!("high")));
        assert_eq!(kinds(&claude("claude-sonnet-5-6", 0, Vec::new())), ["done"]);
    }

    /// The results of the calls come first and then the person's words, after
    /// the reply they answer; empty text, and what a model that refused had
    /// said, don't go back.
    #[test]
    fn a_reply_is_answered() {
        let mut c = claude("claude-sonnet-5-6", 3, Vec::new());
        let call = |id: &str| json!({"type": "tool_use", "id": id, "name": "plan", "input": {"steps": []}});
        let told = c.take(reply("tool_use", json!([{"type": "text", "text": ""}, {"type": "text", "text": " Looking. "}, call("a"), call("b")])));
        assert_eq!((told.text.as_str(), told.ended, told.searching, told.calls.len()), ("Looking.", Ended::Calls, false, 2));
        assert_eq!(messages(&c).len(), 1);
        let outcome = |id: &str, ok| Outcome { id: id.into(), told: format!("{id} went"), ok };
        c.answer(vec![outcome("a", true), outcome("b", false)], vec!["Shorter.".into()]);
        let all = messages(&c);
        assert_eq!((all.len(), all[1]["content"].as_array().unwrap().len()), (3, 3));
        let said: Vec<_> = all[2]["content"].as_array().unwrap().iter().map(|b| (b["type"].as_str().unwrap(), b["tool_use_id"].as_str(), b["is_error"].as_bool().unwrap_or(false))).collect();
        assert_eq!(said, [("tool_result", Some("a"), false), ("tool_result", Some("b"), true), ("text", None, false)]);

        // Nothing said, and words that came as it ended.
        assert_eq!(c.take(reply("end_turn", json!([]))).ended, Ended::Said);
        c.answer(Vec::new(), vec!["And the year.".into()]);
        assert_eq!(messages(&c).len(), 4);
        assert_eq!(c.take(reply("max_tokens", json!([{"type": "text", "text": "Half"}]))).ended, Ended::Cut);
    }

    /// A search without its result is open; one that ran long goes back as it
    /// is, to be gone on with.
    #[test]
    fn a_search_may_still_be_open() {
        let mut c = claude("claude-sonnet-5-6", 3, Vec::new());
        assert!(c.take(reply("tool_use", json!([search("s1"), {"type": "tool_use", "id": "a", "name": "plan", "input": {}}]))).searching);
        let found = json!({"type": "web_search_tool_result", "tool_use_id": "s1", "content": []});
        assert!(!c.take(reply("end_turn", json!([search("s1"), found]))).searching);
        let before = messages(&c).len();
        assert_eq!(c.take(reply("pause_turn", json!([search("s2")]))).ended, Ended::Paused);
        assert_eq!(messages(&c).len(), before + 1);
    }
}
