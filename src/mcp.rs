//! The person's MCP servers, as the worker uses them: `mike-mcp`'s client
//! behind [`Toolbox`]. Mike connects once, in the background, while the
//! person gets ready; a server that fails is reported and left out.

use std::pin::Pin;
use std::sync::Arc;

use mike_mcp::{CallError, Consent, Mcp, Outcome, Policy, ServerConfig};
use serde_json::Value;

use crate::settings::Guarded;
use crate::worker::{ExtDocument, ExtResult, ExtTool, Toolbox};

pub struct Servers {
    mcp: Mcp,
    tools: Vec<ExtTool>,
}

impl Servers {
    /// Connects to every server; what went wrong with any, for the person.
    pub async fn connect(servers: &[(String, ServerConfig)]) -> (Arc<Servers>, Vec<String>) {
        let mcp = Mcp::connect(servers).await;
        let mut problems: Vec<String> =
            mcp.failures().iter().map(|f| if f.needs_sign_in() { format!("{}: needs a sign-in (mike mcp sign-in {})", f.server, f.server) } else { format!("{}: {}", f.server, f.reason) }).collect();
        problems.extend(mcp.warnings().iter().cloned());
        // Without `mcp-write` in `act.ask_before`, only the tools a server's
        // own `ask` list names wait for a yes.
        let writes_ask = crate::settings::get().act.ask_before.contains(&Guarded::McpWrite);
        let listed = |server: &str, tool: &str| servers.iter().any(|(name, c)| name == server && c.ask.iter().any(|a| a == tool));
        let tools = mcp
            .tools()
            .iter()
            .map(|t| ExtTool {
                name: t.qualified.clone(),
                description: t.description.clone(),
                schema: t.input_schema.clone(),
                ask_first: t.policy == Policy::Ask && (writes_ask || listed(&t.server, &t.name)),
                refused: t.policy == Policy::Refuse,
            })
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

    fn notes(&self) -> Vec<(String, String)> {
        self.mcp.notes().into_iter().map(|(s, t)| (s.to_owned(), t.to_owned())).collect()
    }

    fn documents(&self) -> Vec<ExtDocument> {
        self.mcp.documents().iter().map(|d| ExtDocument { service: d.server.clone(), address: d.uri.clone(), name: d.name.clone(), about: d.description.clone() }).collect()
    }

    fn read<'a>(&'a self, service: &'a str, address: &'a str) -> Pin<Box<dyn Future<Output = ExtResult> + Send + 'a>> {
        Box::pin(async move { result(self.mcp.read(service, address, None).await) })
    }

    fn call<'a>(&'a self, name: &'a str, args: Value, asked: bool) -> Pin<Box<dyn Future<Output = ExtResult> + Send + 'a>> {
        Box::pin(async move {
            // A tool the settings don't ask about has the person's yes in them.
            let settled = self.tools.iter().any(|t| t.name == name && !t.ask_first && !t.refused);
            let consent = if asked || settled { Consent::Given } else { Consent::NotAsked };
            result(self.mcp.call(name, args, consent, None).await)
        })
    }
}

fn result(came: Result<Outcome, CallError>) -> ExtResult {
    match came {
        Ok(o) => ExtResult { text: o.text, is_error: o.is_error, sensitive: o.sensitivity.is_sensitive(), ms: o.elapsed.as_millis() as u64, bytes: o.chars },
        Err(e) => ExtResult { text: e.to_string(), is_error: true, sensitive: false, ms: e.elapsed.as_millis() as u64, bytes: 0 },
    }
}
