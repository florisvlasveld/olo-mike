//! A stand-in MCP server for the tests, on rmcp's server side: over HTTP on
//! loopback (open, behind a bearer token, or behind an OAuth sign-in with
//! registration and PKCE) and over stdio (this test program started again
//! as the server).
//!
//! Its tools: `lookup` (read-only), `note` (adds, doesn't destroy), `delete`
//! and `wipe` (destructive), `secret` and `unchecked` (results marked
//! sensitive or unverified, as some servers mark them), `long` (100,000 characters),
//! `fail` (a tool error), `slow` (runs until cancelled), `whoami` (echoes
//! the Authorization header it got), `stats` (what the server saw), and
//! three whose names Anthropic's API wouldn't take as they are.
//!
//! Its documents, over two pages: a guide, one for people alone, a long one
//! and more than Mike lists. It can be asked for a picture too.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use rmcp::model::{
    Annotations, CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListResourcesResult, ListToolsResult, PaginatedRequestParams, ReadResourceRequestParams,
    ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, Role, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};
use sha2::Digest;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// The variable that makes this test program the stdio server.
pub const STDIO_VAR: &str = "MIKE_MCP_MOCK_STDIO";

pub const INSTRUCTIONS: &str = "Call lookup to find things. Nothing here changes without delete or wipe.";

/// A tool name with a dot, a slash, spaces and 90 characters.
pub const ODD_NAME: &str = "notes.search/by title and by the words in each note, newest first, for the person asking";

/// What the server saw.
#[derive(Default)]
pub struct Seen {
    /// The tools called, in order.
    pub calls: Mutex<Vec<String>>,
    /// Calls of `slow` that were cancelled.
    pub cancelled: AtomicUsize,
}

impl Seen {
    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[derive(Clone, Default)]
pub struct Mock {
    pub seen: Arc<Seen>,
}

fn object(v: Value) -> Arc<serde_json::Map<String, Value>> {
    Arc::new(v.as_object().cloned().unwrap())
}

fn tool(name: &str, description: &str, annotations: ToolAnnotations) -> Tool {
    let schema = object(json!({"type": "object", "properties": {"query": {"type": "string"}}}));
    Tool::new(name.to_owned(), description.to_owned(), schema).with_annotations(annotations)
}

pub fn tools() -> Vec<Tool> {
    let read = || ToolAnnotations::new().read_only(true).open_world(false);
    vec![
        tool("lookup", "Finds things.", read()),
        tool("note", "Adds a note.", ToolAnnotations::new().read_only(false).destructive(false)),
        tool("delete", "Deletes a note.", ToolAnnotations::new().read_only(false).destructive(true)),
        tool("wipe", "Deletes every note.", ToolAnnotations::new().read_only(false).destructive(true)),
        tool("secret", "Finds things, some tagged sensitive.", read()),
        tool("unchecked", "Finds things it couldn't check.", read()),
        tool("long", "Returns 100,000 characters.", read()),
        tool("fail", "Always fails.", read()),
        tool("slow", "Runs until cancelled.", read()),
        tool("whoami", "Echoes the Authorization header.", read()),
        tool("stats", "What the server saw.", read()),
        tool("a.b", "A name with a dot.", read()),
        tool("a_b", "The same name with an underscore.", read()),
        tool(ODD_NAME, "A long name.", read()),
    ]
}

/// The text `long` returns: numbered lines, 100,000 characters.
pub fn long_text() -> String {
    let mut text = String::new();
    let mut i = 0;
    while text.len() < 100_000 {
        text.push_str(&format!("line {i:05} of the long result, which goes on for a while\n"));
        i += 1;
    }
    text.truncate(100_000);
    text
}

fn text(s: impl Into<String>) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(s)])
}

impl ServerHandler for Mock {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().enable_resources().build()).with_instructions(INSTRUCTIONS).with_server_info(Implementation::new("mock", "1.0"))
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn list_resources(&self, request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListResourcesResult, ErrorData> {
        let mut page = ListResourcesResult::default();
        if request.and_then(|r| r.cursor).is_none() {
            let people = Resource::new("notes://welcome", "welcome").with_annotations(Annotations::default().with_audience(vec![Role::User]));
            page.resources = vec![Resource::new("notes://guide", "guide").with_title("How to use the notes").with_description("Read this first."), people, Resource::new("notes://long", "long")];
            page.next_cursor = Some("2".into());
        } else {
            page.resources = (0..30).map(|i| Resource::new(format!("notes://note/{i}"), format!("note {i}"))).collect();
        }
        Ok(page)
    }

    async fn read_resource(&self, request: ReadResourceRequestParams, _context: RequestContext<RoleServer>) -> Result<ReadResourceResponse, ErrorData> {
        let words = |s: &str| ResourceContents::text(s, request.uri.clone());
        let contents = match request.uri.as_str() {
            "notes://guide" => vec![words("Look a word up before you add a note.")],
            "notes://long" => vec![words(&long_text())],
            "notes://picture" => vec![words("A plan."), ResourceContents::blob("AAAA", "notes://picture/1").with_mime_type("image/png")],
            _ => return Err(ErrorData::resource_not_found("no such document", None)),
        };
        Ok(ReadResourceResult::new(contents).into())
    }

    async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        if name != "stats" {
            self.seen.calls.lock().unwrap().push(name.clone());
        }
        let result = match name.as_str() {
            "lookup" | "a.b" | "a_b" | ODD_NAME => text("Found: the release is on Friday."),
            "note" => text("Added."),
            "delete" => text("Deleted."),
            "wipe" => text("Deleted every note."),
            "secret" => text(json!({"results": [{"title": "Lunch"}, {"title": "Salary review", "sensitive": true}]}).to_string()),
            "unchecked" => text(json!({"results": [{"title": "Mail", "sensitivity_unverified": true}]}).to_string()),
            "long" => text(long_text()),
            "fail" => CallToolResult::error(vec![ContentBlock::text("The index is offline.")]),
            "slow" => {
                tokio::select! {
                    _ = context.ct.cancelled() => {
                        self.seen.cancelled.fetch_add(1, Ordering::SeqCst);
                        text("cancelled")
                    }
                    _ = tokio::time::sleep(Duration::from_secs(60)) => text("finished"),
                }
            }
            "whoami" => {
                let header = context.extensions.get::<hyper::http::request::Parts>().and_then(|p| p.headers.get("authorization")).and_then(|v| v.to_str().ok()).unwrap_or("none");
                text(format!("You sent: {header}"))
            }
            "stats" => text(json!({"cancelled": self.seen.cancelled.load(Ordering::SeqCst), "calls": self.seen.calls()}).to_string()),
            _ => return Err(ErrorData::invalid_params("no such tool", None)),
        };
        Ok(result.into())
    }
}

/// Serves the mock on this process's stdin and stdout until they close.
pub async fn serve_stdio() {
    // End the line the test harness may have begun ("test name ... "), so
    // the first answer is a line of its own.
    {
        use tokio::io::AsyncWriteExt;
        let mut out = tokio::io::stdout();
        let _ = out.write_all(b"\n").await;
        let _ = out.flush().await;
    }
    let running = Mock::default().serve((tokio::io::stdin(), tokio::io::stdout())).await.expect("the stdio mock starts");
    let _ = running.waiting().await;
}

/// How the HTTP mock lets clients in.
#[derive(Clone)]
pub enum Guard {
    Open,
    /// This bearer token. A wrong one is refused with a 401 whose body
    /// echoes the header it got, as a careless server might.
    Token(String),
    /// An OAuth sign-in: tokens that last this many seconds.
    OAuth {
        expires_in: u64,
    },
}

/// What the mock's sign-in service saw.
#[derive(Default)]
pub struct SignIns {
    /// Clients that registered: (name, redirect addresses).
    pub registered: Mutex<Vec<(String, Vec<String>)>>,
    /// Codes handed out: code to (client, redirect address, PKCE challenge).
    codes: Mutex<HashMap<String, (String, String, String)>>,
    /// Code exchanges whose verifier matched the S256 challenge.
    pub pkce_verified: AtomicUsize,
    /// Code exchanges refused.
    pub refused: AtomicUsize,
    /// Tokens renewed with a refresh token.
    pub refreshed: AtomicUsize,
    access: Mutex<Vec<String>>,
    refresh: Mutex<Vec<String>>,
}

pub struct HttpMock {
    pub base: String,
    pub seen: Arc<Seen>,
    pub sign_ins: Arc<SignIns>,
    /// The bearer tokens requests to /mcp carried, in order.
    pub bearers: Arc<Mutex<Vec<String>>>,
    stop: CancellationToken,
}

impl HttpMock {
    pub fn bearers(&self) -> Vec<String> {
        self.bearers.lock().unwrap().clone()
    }

    pub async fn start(guard: Guard) -> HttpMock {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let stop = CancellationToken::new();
        let mock = Mock::default();
        let seen = mock.seen.clone();
        let config = StreamableHttpServerConfig::default().with_cancellation_token(stop.child_token());
        let service = Arc::new(StreamableHttpService::new(move || Ok(mock.clone()), Arc::new(LocalSessionManager::default()), config));
        let site = Arc::new(Site { base: base.clone(), guard, service, sign_ins: Default::default(), bearers: Default::default() });
        let out = HttpMock { base, seen, sign_ins: site.sign_ins.clone(), bearers: site.bearers.clone(), stop: stop.clone() };
        tokio::spawn(async move {
            loop {
                let stream = tokio::select! {
                    accepted = listener.accept() => match accepted { Ok((s, _)) => s, Err(_) => continue },
                    _ = stop.cancelled() => break,
                };
                let site = site.clone();
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(move |req| {
                        let site = site.clone();
                        async move { Ok::<_, Infallible>(site.route(req).await) }
                    });
                    let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), service).await;
                });
            }
        });
        out
    }

    pub fn mcp_url(&self) -> String {
        format!("{}/mcp", self.base)
    }
}

impl Drop for HttpMock {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

type Body = BoxBody<Bytes, Infallible>;

struct Site {
    base: String,
    guard: Guard,
    service: Arc<StreamableHttpService<Mock, LocalSessionManager>>,
    sign_ins: Arc<SignIns>,
    bearers: Arc<Mutex<Vec<String>>>,
}

fn respond(status: StatusCode, content_type: &str, body: impl Into<Bytes>) -> Response<Body> {
    Response::builder().status(status).header("content-type", content_type).body(Full::new(body.into()).boxed()).unwrap()
}

fn json_response(status: StatusCode, v: Value) -> Response<Body> {
    respond(status, "application/json", v.to_string())
}

/// A token nobody could guess, made without a crate for it.
pub fn fresh_token(prefix: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::from(prefix);
    for _ in 0..2 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

impl Site {
    async fn route(&self, req: Request<Incoming>) -> Response<Body> {
        let path = req.uri().path().to_owned();
        match (&self.guard, path.as_str()) {
            (_, "/mcp") => self.mcp(req).await,
            (Guard::OAuth { .. }, "/.well-known/oauth-protected-resource" | "/.well-known/oauth-protected-resource/mcp") => json_response(
                StatusCode::OK,
                json!({"resource": format!("{}/mcp", self.base), "authorization_servers": [self.base], "scopes_supported": ["notes"], "bearer_methods_supported": ["header"]}),
            ),
            (Guard::OAuth { .. }, "/.well-known/oauth-authorization-server") => json_response(
                StatusCode::OK,
                json!({
                    "issuer": self.base,
                    "authorization_endpoint": format!("{}/authorize", self.base),
                    "token_endpoint": format!("{}/token", self.base),
                    "registration_endpoint": format!("{}/register", self.base),
                    "response_types_supported": ["code"],
                    "grant_types_supported": ["authorization_code", "refresh_token"],
                    "code_challenge_methods_supported": ["S256"],
                    "token_endpoint_auth_methods_supported": ["none"],
                    "scopes_supported": ["notes"],
                }),
            ),
            (Guard::OAuth { .. }, "/register") => self.register(req).await,
            (Guard::OAuth { .. }, "/authorize") => self.authorize(req),
            (Guard::OAuth { expires_in }, "/token") => self.token(req, *expires_in).await,
            _ => respond(StatusCode::NOT_FOUND, "text/plain", "not found"),
        }
    }

    async fn mcp(&self, req: Request<Incoming>) -> Response<Body> {
        let header = req.headers().get("authorization").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let given = header.as_deref().and_then(|h| h.strip_prefix("Bearer ")).map(str::to_owned);
        if let Some(g) = &given {
            self.bearers.lock().unwrap().push(g.clone());
        }
        match &self.guard {
            Guard::Open => {}
            Guard::Token(token) => {
                if given.as_deref() != Some(token.as_str()) {
                    // No challenge, and the token echoed back in the body.
                    let echoed = header.unwrap_or_default();
                    return respond(StatusCode::UNAUTHORIZED, "text/plain", format!("invalid token: {echoed}"));
                }
            }
            Guard::OAuth { .. } => {
                let known = given.is_some_and(|g| self.sign_ins.access.lock().unwrap().contains(&g));
                if !known {
                    let challenge = format!("Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\", scope=\"notes\"", self.base);
                    return Response::builder()
                        .status(StatusCode::UNAUTHORIZED)
                        .header("www-authenticate", challenge)
                        .body(Full::new(Bytes::from_static(b"{\"error\":\"invalid_token\"}")).boxed())
                        .unwrap();
                }
            }
        }
        self.service.handle(req).await
    }

    async fn register(&self, req: Request<Incoming>) -> Response<Body> {
        let body = req.into_body().collect().await.unwrap().to_bytes();
        let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
        let name = asked["client_name"].as_str().unwrap_or_default().to_owned();
        let uris: Vec<String> = asked["redirect_uris"].as_array().map(|a| a.iter().filter_map(|u| u.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        let mut registered = self.sign_ins.registered.lock().unwrap();
        registered.push((name.clone(), uris.clone()));
        let id = format!("client-{}", registered.len());
        json_response(
            StatusCode::CREATED,
            json!({"client_id": id, "client_name": name, "redirect_uris": uris, "token_endpoint_auth_method": "none", "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"]}),
        )
    }

    /// The person "signs in" at once: the browser goes straight back with a code.
    fn authorize(&self, req: Request<Incoming>) -> Response<Body> {
        let query: HashMap<String, String> = url::form_urlencoded::parse(req.uri().query().unwrap_or_default().as_bytes()).into_owned().collect();
        let get = |k: &str| query.get(k).cloned().unwrap_or_default();
        let registered = self.sign_ins.registered.lock().unwrap().iter().enumerate().any(|(i, (_, uris))| get("client_id") == format!("client-{}", i + 1) && uris.contains(&get("redirect_uri")));
        if !registered || get("code_challenge_method") != "S256" || get("code_challenge").is_empty() || get("response_type") != "code" {
            return respond(StatusCode::BAD_REQUEST, "text/plain", "bad authorization request");
        }
        let code = fresh_token("code-");
        self.sign_ins.codes.lock().unwrap().insert(code.clone(), (get("client_id"), get("redirect_uri"), get("code_challenge")));
        let mut back = url::Url::parse(&get("redirect_uri")).unwrap();
        back.query_pairs_mut().append_pair("code", &code).append_pair("state", &get("state"));
        Response::builder().status(StatusCode::FOUND).header("location", back.as_str()).body(Full::new(Bytes::new()).boxed()).unwrap()
    }

    async fn token(&self, req: Request<Incoming>, expires_in: u64) -> Response<Body> {
        let body = req.into_body().collect().await.unwrap().to_bytes();
        let form: HashMap<String, String> = url::form_urlencoded::parse(&body).into_owned().collect();
        let get = |k: &str| form.get(k).cloned().unwrap_or_default();
        let refuse = |why: &str| {
            self.sign_ins.refused.fetch_add(1, Ordering::SeqCst);
            json_response(StatusCode::BAD_REQUEST, json!({"error": "invalid_grant", "error_description": why}))
        };
        match get("grant_type").as_str() {
            "authorization_code" => {
                let Some((client, redirect, challenge)) = self.sign_ins.codes.lock().unwrap().remove(&get("code")) else {
                    return refuse("unknown code");
                };
                let verifier = get("code_verifier");
                let s256 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
                if client != get("client_id") || redirect != get("redirect_uri") || verifier.is_empty() || s256 != challenge {
                    return refuse("the code, client, address or verifier doesn't match");
                }
                self.sign_ins.pkce_verified.fetch_add(1, Ordering::SeqCst);
            }
            "refresh_token" => {
                if !self.sign_ins.refresh.lock().unwrap().contains(&get("refresh_token")) {
                    return refuse("unknown refresh token");
                }
                self.sign_ins.refreshed.fetch_add(1, Ordering::SeqCst);
            }
            _ => return refuse("unsupported grant"),
        }
        let access = fresh_token("access-");
        let refresh = fresh_token("refresh-");
        self.sign_ins.access.lock().unwrap().push(access.clone());
        self.sign_ins.refresh.lock().unwrap().push(refresh.clone());
        json_response(StatusCode::OK, json!({"access_token": access, "token_type": "Bearer", "expires_in": expires_in, "refresh_token": refresh, "scope": "notes"}))
    }
}
