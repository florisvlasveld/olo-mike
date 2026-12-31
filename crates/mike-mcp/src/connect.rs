//! Connecting to one server: starting it (stdio) or reaching it (HTTP), the
//! MCP handshake, and its lists of tools and documents.

use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rmcp::model::{ClientCapabilities, ClientConfig, Implementation, PaginatedRequestParams, ProtocolVersion, Resource};
use rmcp::service::{ClientInitializeError, RoleClient, RunningService};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::{IntoTransport, StreamableHttpClientTransport, TokioChildProcess};
use rmcp::{ClientLifecycleMode, ClientServiceExt};
use tokio::io::AsyncReadExt;

use crate::FailureKind;
use crate::config::{HttpAuth, Reach, ServerConfig, expand_home, read_token, shown_url};
use crate::oauth::{self, NotSignedIn};
use crate::secrets::Redactor;

pub(crate) type Service = RunningService<RoleClient, ClientConfig>;

/// A server Mike is connected to.
pub(crate) struct Connected {
    pub service: Service,
    pub tools: Vec<rmcp::model::Tool>,
    pub instructions: Option<String>,
    pub documents: Vec<Resource>,
    pub stderr: Option<Tail>,
}

/// Why a server couldn't be connected to, in words without secrets.
pub(crate) struct Refusal {
    pub kind: FailureKind,
    pub reason: String,
}

impl Refusal {
    pub(crate) fn new(kind: FailureKind, reason: impl Into<String>) -> Refusal {
        Refusal { kind, reason: reason.into() }
    }
}

/// How long a server may take to list its documents, and how many are enough.
const DOCUMENTS_WITHIN: Duration = Duration::from_secs(5);
const DOCUMENTS: usize = 100;

/// The documents a server has to read (MCP's resources), page by page. Its
/// tools are there without them, so when it fails or is slow, those it had
/// listed by then are all.
async fn documents(service: &Service) -> Vec<Resource> {
    let mut all: Vec<Resource> = Vec::new();
    let _ = tokio::time::timeout(DOCUMENTS_WITHIN, async {
        let mut page = None;
        while let Ok(more) = service.peer().list_resources(page.take()).await {
            all.extend(more.resources);
            match more.next_cursor {
                Some(next) if all.len() < DOCUMENTS => page = Some(PaginatedRequestParams::default().with_cursor(Some(next))),
                _ => break,
            }
        }
    })
    .await;
    all
}

/// Mike's environment variables that hold its keys: a server Mike starts
/// never sees them.
const KEPT_FROM_SERVERS: [&str; 4] = ["ANTHROPIC_", "MIKE_", "OPENAI_", "OPENROUTER_"];

pub(crate) async fn connect(name: &str, config: &ServerConfig, state_dir: &Path, redactor: &Redactor) -> Result<Connected, Refusal> {
    let refusal = |kind, why: String| Refusal::new(kind, redactor.clean(&why));
    let failed = |why: String| refusal(FailureKind::Other, why);
    let reach = config.reach().map_err(|e| failed(format!("its settings: {e}")))?;
    let (service, stderr) = match reach {
        Reach::Stdio { command, args, env } => {
            let program = expand_home(Path::new(command));
            let mut cmd = tokio::process::Command::new(&program);
            cmd.args(args);
            for (key, _) in std::env::vars_os() {
                if KEPT_FROM_SERVERS.iter().any(|p| key.to_string_lossy().starts_with(p)) {
                    cmd.env_remove(key);
                }
            }
            cmd.envs(env);
            let (transport, stderr) = TokioChildProcess::builder(cmd).stderr(Stdio::piped()).spawn().map_err(|e| refusal(FailureKind::CantStart, format!("can't start {command}: {e}")))?;
            let tail = stderr.map(|s| Tail::follow(s, redactor.clone()));
            match start(transport).await {
                Ok(service) => (service, tail),
                Err(e) => {
                    // A server that stopped usually said why on stderr.
                    let said = match &tail {
                        Some(t) => t.settle().await,
                        None => None,
                    };
                    let why = said.map_or_else(|| describe(&*e), |line| format!("{}; it said: {line}", describe(&*e)));
                    return Err(failed(why));
                }
            }
        }
        Reach::Http { url, auth } => {
            let transport_config = StreamableHttpClientTransportConfig::with_uri(url);
            let started = match auth {
                HttpAuth::None => start(StreamableHttpClientTransport::from_config(transport_config)).await,
                HttpAuth::TokenFile(file) => {
                    let token = read_token(file).map_err(failed)?;
                    redactor.add(&token);
                    let http = oauth::http_client().map_err(failed)?;
                    start(StreamableHttpClientTransport::with_client(http, transport_config.auth_header(token))).await
                }
                HttpAuth::OAuth => {
                    let client = match oauth::authorized_client(name, url, config, state_dir, redactor).await {
                        Ok(c) => c,
                        Err(NotSignedIn::NeedsSignIn) => return Err(refusal(FailureKind::NeedsSignIn, "the person hasn't signed in to it yet".into())),
                        Err(NotSignedIn::Failed(why)) => return Err(failed(why)),
                    };
                    start(StreamableHttpClientTransport::with_client(client, transport_config)).await
                }
            };
            match started {
                Ok(service) => (service, None),
                Err(e) if refused_credentials(&e) => {
                    return Err(match auth {
                        HttpAuth::None => refusal(FailureKind::WantsToken, format!("{} asks for a token (HTTP 401): set `token_file`, or `oauth = true` if it has a sign-in", shown_url(url))),
                        HttpAuth::TokenFile(file) => refusal(FailureKind::TokenRefused, format!("{} refused the token in {}", shown_url(url), file.display())),
                        HttpAuth::OAuth => refusal(FailureKind::NeedsSignIn, "its sign-in has run out; the person has to sign in again".into()),
                    });
                }
                Err(e) => {
                    let why = describe(&*e);
                    // (What reqwest says when it got no connection, whatever
                    // kept it: the name, the port or the certificate. The
                    // rest is rmcp's own types.)
                    if why.contains("error sending request") {
                        return Err(refusal(FailureKind::NoAnswer, format!("can't reach {}", config.place())));
                    }
                    return Err(failed(format!("{}: {why}", shown_url(url))));
                }
            }
        }
    };
    let tools = match service.peer().list_all_tools().await {
        Ok(tools) => tools,
        Err(e) => return Err(failed(format!("it didn't list its tools: {e}"))),
    };
    let info = service.peer().peer_info();
    let instructions = info.as_ref().and_then(|info| info.instructions.clone()).filter(|i| !i.trim().is_empty());
    let documents = if info.is_some_and(|info| info.capabilities.resources.is_some()) { documents(&service).await } else { Vec::new() };
    Ok(Connected { service, tools, instructions, documents, stderr })
}

/// The MCP handshake. Mike asks for the 2026-07-28 protocol and falls back
/// to 2025-11-25 for a server that doesn't know it.
async fn start<T, E, A>(transport: T) -> Result<Service, Box<ClientInitializeError>>
where
    T: IntoTransport<RoleClient, E, A>,
    E: std::error::Error + Send + Sync + 'static,
{
    let me = ClientConfig::new(ClientCapabilities::default(), Implementation::new("mike", env!("CARGO_PKG_VERSION")));
    let lifecycle = ClientLifecycleMode::Auto { preferred_versions: vec![ProtocolVersion::V_2026_07_28], legacy_version: Some(ProtocolVersion::V_2025_11_25) };
    me.serve_with_lifecycle(transport, lifecycle).await.map_err(Box::new)
}

/// Whether the handshake failed because the server refused Mike's
/// credentials, or wanted some.
fn refused_credentials(e: &ClientInitializeError) -> bool {
    if e.is_authorization_required() || e.auth_challenge().is_some() {
        return true;
    }
    // A 401 or 403 without a challenge comes as text.
    let text = describe(e);
    ["HTTP 401", "HTTP 403", "401 Unauthorized", "403 Forbidden"].iter().any(|s| text.contains(s))
}

/// `e` with the errors under it, as one line.
pub(crate) fn describe(e: &(dyn std::error::Error + 'static)) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        let more = s.to_string();
        if !text.contains(&more) {
            text.push_str(": ");
            text.push_str(&more);
        }
        source = s.source();
    }
    text
}

/// The last lines a server started by Mike wrote to stderr, kept to say why
/// it stopped. Reading them all also keeps the server from stalling on a
/// full pipe.
#[derive(Clone)]
pub(crate) struct Tail {
    lines: Arc<Mutex<VecDeque<String>>>,
    done: Arc<tokio::sync::Notify>,
    ended: Arc<std::sync::atomic::AtomicBool>,
}

impl Tail {
    const LINES: usize = 20;
    /// Characters kept of a line.
    const LINE: usize = 400;
    /// Bytes read of a line before its secrets are hidden and it is cut to
    /// [`Tail::LINE`]: room for a token that straddles the cut.
    const RAW: usize = 4096;

    fn follow(mut stderr: tokio::process::ChildStderr, redactor: Redactor) -> Self {
        let tail = Tail { lines: Default::default(), done: Default::default(), ended: Default::default() };
        let t = tail.clone();
        tokio::spawn(async move {
            // Lines are read in pieces and cut, so a server that writes
            // without end on one line can't fill Mike's memory.
            let mut chunk = [0u8; 8192];
            let mut line = Vec::new();
            while let Ok(n) = stderr.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                for piece in chunk[..n].split_inclusive(|b| *b == b'\n') {
                    let room = Self::RAW.saturating_sub(line.len());
                    line.extend_from_slice(&piece[..piece.len().min(room)]);
                    if piece.ends_with(b"\n") {
                        t.keep(&redactor, &line);
                        line.clear();
                    }
                }
            }
            t.keep(&redactor, &line);
            t.ended.store(true, std::sync::atomic::Ordering::Release);
            t.done.notify_waiters();
        });
        tail
    }

    fn keep(&self, redactor: &Redactor, line: &[u8]) {
        let line = redactor.clean(String::from_utf8_lossy(line).trim());
        if line.is_empty() {
            return;
        }
        let line: String = line.chars().take(Self::LINE).collect();
        let mut kept = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if kept.len() == Self::LINES {
            kept.pop_front();
        }
        kept.push_back(line);
    }

    /// The last line, once the server has stopped writing (at most a moment).
    pub(crate) async fn settle(&self) -> Option<String> {
        if !self.ended.load(std::sync::atomic::Ordering::Acquire) {
            let _ = tokio::time::timeout(std::time::Duration::from_millis(300), self.done.notified()).await;
        }
        self.last()
    }

    pub(crate) fn last(&self) -> Option<String> {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).back().cloned()
    }
}
