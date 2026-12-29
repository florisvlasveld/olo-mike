//! The person's MCP servers, as the worker uses them: `hark-mcp`'s client
//! behind [`Toolbox`]. Hark connects once, in the background, while the
//! person gets ready; a server that fails is reported and left out.

use std::pin::Pin;
use std::sync::Arc;

use hark_mcp::{Consent, Mcp, Policy, ServerConfig};
use serde_json::Value;

use crate::worker::{ExtResult, ExtTool, Toolbox};

pub struct Servers {
    mcp: Mcp,
    tools: Vec<ExtTool>,
}

impl Servers {
    /// Connects to every server; what went wrong with any, for the person.
    pub async fn connect(servers: &[(String, ServerConfig)]) -> (Arc<Servers>, Vec<String>) {
        let mcp = Mcp::connect(servers).await;
        let mut problems: Vec<String> =
            mcp.failures().iter().map(|f| if f.needs_sign_in { format!("{}: needs a sign-in (hark mcp sign-in {})", f.server, f.server) } else { format!("{}: {}", f.server, f.reason) }).collect();
        problems.extend(mcp.warnings().iter().cloned());
        let tools = mcp
            .tools()
            .iter()
            .map(|t| ExtTool { name: t.qualified.clone(), description: t.description.clone(), schema: t.input_schema.clone(), ask_first: t.policy == Policy::Ask, refused: t.policy == Policy::Refuse })
            .collect();
        (Arc::new(Servers { mcp, tools }), problems)
    }

    /// The servers connected, and how many tools each has.
    pub fn summary(&self) -> String {
        self.mcp.servers().iter().map(|s| format!("{s} ({} tools)", self.mcp.tools().iter().filter(|t| t.server == *s).count())).collect::<Vec<_>>().join(", ")
    }
}

impl Toolbox for Servers {
    fn tools(&self) -> Vec<ExtTool> {
        self.tools.clone()
    }

    fn instructions(&self) -> Vec<(String, String)> {
        self.mcp.instructions().into_iter().map(|(s, t)| (s.to_owned(), t.to_owned())).collect()
    }

    fn call<'a>(&'a self, name: &'a str, args: Value, asked: bool) -> Pin<Box<dyn Future<Output = ExtResult> + Send + 'a>> {
        Box::pin(async move {
            let consent = if asked { Consent::Given } else { Consent::NotAsked };
            match self.mcp.call(name, args, consent, None).await {
                Ok(o) => ExtResult { text: o.text, is_error: o.is_error, sensitive: o.sensitivity.is_sensitive(), ms: o.elapsed.as_millis() as u64, bytes: o.chars },
                Err(e) => ExtResult { text: e.to_string(), is_error: true, sensitive: false, ms: e.elapsed.as_millis() as u64, bytes: 0 },
            }
        })
    }
}
