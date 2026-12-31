//! What can go wrong between Mike and a model: a kind, for the window's
//! button; a sentence for the person, without a status code in it; and the
//! whole of it, for the journal.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::providers::Server;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// Nobody is chosen to ask, or somebody who isn't there.
    Nobody,
    NoKey,
    /// The key is refused.
    Key,
    Credit,
    Busy,
    /// No answer, or not the whole of one, in the time Mike gives it.
    Slow,
    Network,
    /// A server on this computer that isn't running.
    Off,
    /// Token Manager has no account for it.
    NoAccount,
    /// There is no such model there, or none is named.
    Model,
    /// The model has too little room for the conversation, as with Ollama's
    /// usual 4,096 tokens.
    Room,
    /// The one chosen can't do jobs.
    Jobs,
    /// Anything else, and a kind a later Mike wrote.
    #[serde(other)]
    Other,
}

/// Something that went wrong. It is shown as its sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble {
    pub what: What,
    said: String,
    why: String,
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.said)
    }
}

impl From<String> for Trouble {
    fn from(said: String) -> Trouble {
        Trouble { what: What::Other, said, why: String::new() }
    }
}

impl Trouble {
    /// `who` is the provider as people call it (“OpenAI”), and `why` what
    /// there is to know beyond the sentence.
    pub fn new(what: What, who: &str, why: impl Into<String>) -> Trouble {
        let why = why.into();
        let said = match what {
            What::Nobody => "I can't work this one out by myself. Choose who I may ask, and I'll do it.".into(),
            What::NoKey => format!("I have no key for {who}."),
            What::Key => format!("{who} doesn't take this key any more."),
            What::Credit => format!("Your {who} account has no credit left."),
            What::Busy => format!("{who} asks me to wait a little."),
            What::Slow => format!("{who} took too long to answer."),
            What::Network => format!("I can't reach {who}. What I can do by myself still works."),
            What::Off => format!("{who} isn't running on this computer."),
            What::NoAccount => format!("Token Manager has no {who} account that I can ask."),
            What::Model => format!("No model is chosen at {who}."),
            What::Room => format!("{who} gives this model too little room for all I send."),
            What::Jobs => format!("This is a longer job, and {who} can't do those with me."),
            What::Other => why.clone(),
        };
        Trouble { what, said, why }
    }

    /// `who` has no model called `model`.
    pub fn no_model(who: &str, model: &str, why: impl Into<String>) -> Trouble {
        Trouble { what: What::Model, said: format!("{who} has no model called “{model}”."), why: why.into() }
    }

    /// Nobody runs `model` at `who` who leaves alone what they are sent.
    fn no_discreet(who: &str, model: &str, why: impl Into<String>) -> Trouble {
        Trouble { what: What::Model, said: format!("{who} has no company for “{model}” that promises not to keep what I send."), why: why.into() }
    }

    pub(crate) fn why(&self) -> &str {
        &self.why
    }

    /// The sentence, and what is known beyond it.
    pub fn whole(&self) -> String {
        if self.why.is_empty() || self.why == self.said { self.said.clone() } else { format!("{} ({})", self.said, self.why) }
    }

    /// Why `server` turned a request for `model` away: its status, and its
    /// own words where it gave them (`{"error": {"message": …}}`,
    /// `{"detail": …}`), else the start of what it said.
    pub fn refused(server: &Server, model: &str, status: u16, body: &str) -> Trouble {
        let json: Value = serde_json::from_str(body).unwrap_or_default();
        let words = [&json["error"]["message"], &json["detail"], &json["message"], &json["error"]]
            .iter()
            .find_map(|m| m.as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| body.trim().chars().take(200).collect());
        let why = if words.is_empty() { format!("The model's server answered {status}.") } else { format!("The model's server answered {status}: {words}") };
        Trouble::told(server, model, Some(status), code(&json["error"]), why)
    }

    /// What `server` says went wrong while it answered.
    pub fn failed(server: &Server, model: &str, error: &Value) -> Trouble {
        let words = [&error["message"], &error["error"]["message"], &error["code"], &error["error"]].iter().find_map(|m| m.as_str()).unwrap_or("no reason given");
        let code = Some(code(error)).filter(|c| !c.is_empty()).unwrap_or(code(&error["error"]));
        Trouble::told(server, model, None, code, format!("The model failed: {words}"))
    }

    fn told(server: &Server, model: &str, status: Option<u16>, code: &str, why: String) -> Trouble {
        let who = &server.title;
        // (Token Manager says it in words alone. The rest of its 503s pass.)
        if server.name == "olo" && status == Some(503) && why.contains("There are no ") {
            return Trouble::new(What::NoAccount, who, why);
        }
        let what = match (code, status) {
            ("insufficient_quota" | "billing_not_active" | "billing_hard_limit_reached", _) | (_, Some(402)) => What::Credit,
            ("invalid_api_key", _) | (_, Some(401)) => What::Key,
            // (Ollama and llama.cpp say it in words alone.)
            ("context_length_exceeded", _) => What::Room,
            (_, Some(400)) if why.contains("exceeds the available context size") => What::Room,
            (_, Some(404)) if why.contains("matching your data policy") => return Trouble::no_discreet(who, model, why),
            ("model_not_found", _) => return Trouble::no_model(who, model, why),
            // (Not every 404: an address without this API answers that too.)
            (_, Some(400 | 404)) if why.contains(model) && why.to_lowercase().contains("model") => return Trouble::no_model(who, model, why),
            ("rate_limit_exceeded" | "server_is_overloaded" | "slow_down", _) | (_, Some(429 | 503 | 529)) => What::Busy,
            _ => What::Other,
        };
        Trouble::new(what, who, why)
    }

    /// Why an answer of `server`'s broke off halfway.
    pub fn broke(server: &Server, e: &std::io::Error) -> Trouble {
        let why = format!("The model's answer broke off: {e}");
        match e.get_ref().and_then(|e| e.downcast_ref::<ureq::Error>()) {
            Some(e) if too_long(e) => Trouble::new(What::Slow, &server.title, why),
            _ => why.into(),
        }
    }

    /// Why `server` couldn't be reached.
    pub fn unreached(server: &Server, e: &ureq::Error) -> Trouble {
        let why = format!("{} couldn't be reached: {e}", server.base);
        let refused = matches!(e, ureq::Error::ConnectionFailed) || matches!(e, ureq::Error::Io(e) if e.kind() == std::io::ErrorKind::ConnectionRefused);
        let slow = too_long(e);
        match () {
            () if slow => Trouble::new(What::Slow, &server.title, why),
            () if refused && server.here() => Trouble::new(What::Off, if server.name == "olo" { "Token Manager" } else { &server.title }, why),
            () => Trouble::new(What::Network, &server.title, why),
        }
    }
}

/// Whether the time for the whole of an answer was up.
fn too_long(e: &ureq::Error) -> bool {
    matches!(e, ureq::Error::Timeout(t) if !matches!(t, ureq::Timeout::Connect | ureq::Timeout::Resolve))
}

/// An error's code, or its type where it has none.
fn code(error: &Value) -> &str {
    error["code"].as_str().or(error["type"].as_str()).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_refusal_is_told_by_its_kind() {
        let (openai, olo, desk) = (Server::known("openai").unwrap(), Server::known("olo").unwrap(), Server::at("http://127.0.0.1:9"));
        let error = |code: &str, message: &str| json!({"error": {"message": message, "type": "some_error", "code": code}}).to_string();
        for (server, status, body, what, said) in [
            (&openai, 401, error("invalid_api_key", "Incorrect API key provided"), What::Key, "OpenAI doesn't take this key any more."),
            (&openai, 429, error("insufficient_quota", "You exceeded your current quota"), What::Credit, "Your OpenAI account has no credit left."),
            (&openai, 429, error("rate_limit_exceeded", "Rate limit reached for gpt-7 model"), What::Busy, "OpenAI asks me to wait a little."),
            (&openai, 404, error("model_not_found", "The model `gpt-7` does not exist"), What::Model, "OpenAI has no model called “gpt-7”."),
            (&desk, 404, json!({"error": "model \"gpt-7\" not found, try pulling it first"}).to_string(), What::Model, "127.0.0.1:9 has no model called “gpt-7”."),
            (&desk, 400, error("", "request (4461 tokens) exceeds the available context size (4096 tokens), try increasing it"), What::Room, "127.0.0.1:9 gives this model too little room for all I send."),
            (&desk, 404, error("", "No endpoints found matching your data policy (Zero data retention). Configure: https://openrouter.ai/settings/privacy"), What::Model, "127.0.0.1:9 has no company for “gpt-7” that promises not to keep what I send."),
            (&desk, 404, "404 page not found".into(), What::Other, "The model's server answered 404: 404 page not found"),
            (&desk, 402, String::new(), What::Credit, "Your 127.0.0.1:9 account has no credit left."),
            (&olo, 503, error("", "There are no Codex accounts in the pool to use (open Token Pool to add one)."), What::NoAccount, "Token Manager has no ChatGPT account that I can ask."),
            (&olo, 503, error("", "In a moment."), What::Busy, "ChatGPT asks me to wait a little."),
        ] {
            let t = Trouble::refused(server, "gpt-7", status, &body);
            assert_eq!((t.what, t.to_string().as_str()), (what, said));
            assert!(t.whole().contains(&status.to_string()), "{}", t.whole());
        }
        let t = Trouble::failed(&openai, "gpt-7", &json!({"code": "server_is_overloaded", "message": "try later"}));
        assert_eq!((t.what, t.whole().as_str()), (What::Busy, "OpenAI asks me to wait a little. (The model failed: try later)"));
    }

    /// An answer whose time was up halfway is told so, and one that broke off
    /// for another reason keeps that.
    #[test]
    fn an_answer_can_take_too_long() {
        let ollama = Server::known("ollama").unwrap();
        let t = Trouble::broke(&ollama, &std::io::Error::other(ureq::Error::Timeout(ureq::Timeout::Global)));
        assert_eq!((t.what, t.to_string().as_str()), (What::Slow, "Ollama took too long to answer."));
        assert!(t.whole().contains("broke off"), "{}", t.whole());
        assert_eq!(Trouble::unreached(&ollama, &ureq::Error::Timeout(ureq::Timeout::Global)).what, What::Slow);
        let t = Trouble::broke(&ollama, &std::io::Error::from(std::io::ErrorKind::ConnectionReset));
        assert_eq!((t.what, t.to_string().starts_with("The model's answer broke off: ")), (What::Other, true));
    }

    #[test]
    fn a_later_kind_is_read_as_another() {
        assert_eq!(serde_json::to_string(&What::NoKey).unwrap(), "\"no_key\"");
        assert_eq!(serde_json::from_str::<What>("\"moon\"").unwrap(), What::Other);
    }
}
