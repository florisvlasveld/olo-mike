//! OAuth 2.1 for remote servers behind a sign-in, through rmcp's auth support:
//! discovery of the server's sign-in service (RFC 9728 and RFC 8414), dynamic
//! client registration when the service offers it (RFC 7591), the
//! authorization code with PKCE (S256), and tokens renewed when they run out.
//!
//! Signing in ([`crate::sign_in`]) shows the person an address to open, takes
//! the browser's return on a port of this computer, and keeps the tokens in a
//! file only the person can read: `$XDG_STATE_HOME/mike/mcp/NAME.json`
//! (`~/.local/state/mike/mcp` without it), mode 600.

use std::io::Write;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rmcp::transport::auth::{AuthClient, AuthError, AuthorizationManager, AuthorizationRequest, AuthorizationSession, CredentialStore, StoredCredentials};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

use crate::config::{ServerConfig, check_redirect};
use crate::secrets::Redactor;

/// How long Mike waits for the person to finish signing in.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(300);

/// The name Mike registers itself under with a sign-in service.
const CLIENT_NAME: &str = "Mike";

/// The file that keeps the tokens for server `name`.
pub(crate) fn token_path(state_dir: &Path, name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    state_dir.join("mcp").join(format!("{safe}.json"))
}

/// What the token file holds: the server's address (tokens for another
/// address are not used) and rmcp's credentials.
#[derive(Serialize, Deserialize)]
struct Kept {
    url: String,
    credentials: StoredCredentials,
}

/// rmcp's credential store, in a file only the person can read.
pub(crate) struct FileStore {
    path: PathBuf,
    url: String,
    redactor: Redactor,
}

impl FileStore {
    pub(crate) fn new(path: PathBuf, url: &str, redactor: Redactor) -> Self {
        Self { path, url: url.to_owned(), redactor }
    }

    fn read(&self) -> Result<Option<Kept>, String> {
        let meta = match std::fs::metadata(&self.path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("can't read {}: {e}", self.path.display())),
        };
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(format!("{} can be read by others; `chmod 600` it or sign in again", self.path.display()));
        }
        let bytes = std::fs::read(&self.path).map_err(|e| format!("can't read {}: {e}", self.path.display()))?;
        // The file's contents never go in a message: only that it didn't parse.
        let kept: Kept = serde_json::from_slice(&bytes).map_err(|_| format!("{} isn't a token file Mike wrote; sign in again", self.path.display()))?;
        self.remember(&kept.credentials);
        Ok((kept.url == self.url).then_some(kept))
    }

    /// Tells the redactor the tokens in `credentials`.
    fn remember(&self, credentials: &StoredCredentials) {
        let Ok(v) = serde_json::to_value(credentials) else { return };
        for key in ["access_token", "refresh_token", "id_token"] {
            if let Some(token) = v.pointer(&format!("/token_response/{key}")).and_then(Value::as_str) {
                self.redactor.add(token);
            }
        }
    }

    /// The scopes the last sign-in was granted, as the token response named
    /// them.
    pub(crate) fn granted_scopes(&self) -> Vec<String> {
        self.read().ok().flatten().map(|k| k.credentials.granted_scopes).unwrap_or_default()
    }
}

/// Writes `bytes` to `path` so that no one else can read it at any moment:
/// a new file of mode 600 beside it, then renamed over it.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let tmp = path.with_extension(format!("json.{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    // A file left behind by an earlier run keeps its old mode; make sure.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[async_trait::async_trait]
impl CredentialStore for FileStore {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        self.read().map(|k| k.map(|k| k.credentials)).map_err(AuthError::CredentialStoreError)
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        self.remember(&credentials);
        let kept = Kept { url: self.url.clone(), credentials };
        let bytes = serde_json::to_vec_pretty(&kept).map_err(|e| AuthError::CredentialStoreError(e.to_string()))?;
        write_private(&self.path, &bytes).map_err(|e| AuthError::CredentialStoreError(format!("can't write {}: {e}", self.path.display())))
    }

    async fn clear(&self) -> Result<(), AuthError> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AuthError::CredentialStoreError(format!("can't remove {}: {e}", self.path.display()))),
        }
    }
}

/// Why an OAuth server couldn't be reached.
pub(crate) enum NotSignedIn {
    /// No usable tokens: the person has to sign in.
    NeedsSignIn,
    /// Something else, in words without secrets.
    Failed(String),
}

/// An HTTP client that sends the kept token for `url` and renews it when it
/// runs out. Without kept tokens, [`NotSignedIn::NeedsSignIn`].
pub(crate) async fn authorized_client(name: &str, url: &str, config: &ServerConfig, state_dir: &Path, redactor: &Redactor) -> Result<AuthClient<reqwest::Client>, NotSignedIn> {
    let path = token_path(state_dir, name);
    let mut manager = AuthorizationManager::new(url).await.map_err(|e| NotSignedIn::Failed(redactor.clean(&e.to_string())))?;
    let store = FileStore::new(path.clone(), url, redactor.clone());
    let granted = store.granted_scopes();
    manager.set_credential_store(store);
    match manager.initialize_from_store().await {
        Ok(true) => {}
        Ok(false) => return Err(NotSignedIn::NeedsSignIn),
        Err(AuthError::CredentialStoreError(e)) => return Err(NotSignedIn::Failed(redactor.clean(&e))),
        Err(e) => return Err(NotSignedIn::Failed(format!("its sign-in service: {}", redactor.clean(&e.to_string())))),
    }
    // A service that wants the scopes named again on renewal (Entra ID)
    // gets those it granted.
    if !config.scopes.is_empty() && !granted.is_empty() {
        manager.set_refresh_scopes(granted);
    }
    let http = http_client().map_err(NotSignedIn::Failed)?;
    Ok(AuthClient::new(http, manager))
}

/// The HTTP client for a server with tokens: it follows a redirect only to
/// the same origin, so a token never goes to another host.
pub(crate) fn http_client() -> Result<reqwest::Client, String> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        let same = attempt.previous().first().is_some_and(|first| {
            let next = attempt.url();
            first.scheme() == next.scheme() && first.host_str() == next.host_str() && first.port_or_known_default() == next.port_or_known_default()
        });
        let kept = matches!(attempt.status().as_u16(), 307 | 308);
        if same && kept && attempt.previous().len() < 10 { attempt.follow() } else { attempt.stop() }
    });
    reqwest::Client::builder().pool_max_idle_per_host(0).redirect(policy).build().map_err(|e| e.to_string())
}

/// Signs in to the server `name`: see [`crate::sign_in`].
pub(crate) async fn sign_in(name: &str, config: &ServerConfig, state_dir: &Path, wait: Duration, show: impl FnOnce(&str)) -> Result<(), String> {
    let redactor = Redactor::default();
    config.add_secrets(&redactor);
    let url = match (config.reach().map_err(|e| format!("{name}'s settings: {e}"))?, config.oauth) {
        (crate::config::Reach::Http { url, .. }, true) => url,
        _ => return Err(format!("{name} isn't set to sign in: give it a `url` and `oauth = true`")),
    };
    let clean = |e: AuthError| redactor.clean(&e.to_string());
    let redirect = Redirect::bind(config.redirect_uri.as_deref()).await?;

    let mut manager = AuthorizationManager::new(url).await.map_err(clean)?;
    manager.set_credential_store(FileStore::new(token_path(state_dir, name), url, redactor.clone()));
    let metadata = manager.resolve_metadata().await.map_err(|e| format!("can't find {name}'s sign-in service: {}", clean(e)))?;
    manager.set_metadata(metadata.metadata);

    let mut request = AuthorizationRequest::new(redirect.uri.as_str()).with_client_name(CLIENT_NAME);
    if !config.scopes.is_empty() {
        request = request.with_scopes(config.scopes.iter().cloned());
    }
    if let Some(id) = &config.client_id {
        request = request.with_preregistered_client(id.as_str());
    }
    let session = AuthorizationSession::new(manager, request).await.map_err(|(_, e)| match e {
        AuthError::RegistrationFailed(_) if config.client_id.is_none() => {
            format!("{name}'s sign-in service didn't let Mike register ({}); register an app there and set `client_id`", clean(e))
        }
        e => clean(e),
    })?;

    show(session.get_authorization_url());
    let callback = redirect.wait(name, wait, &redactor).await?;
    session.handle_callback_url(&callback).await.map_err(|e| format!("the sign-in didn't finish: {}", clean(e)))?;
    Ok(())
}

/// The port the browser comes back to after signing in.
struct Redirect {
    listeners: Vec<TcpListener>,
    /// The redirect address the sign-in service is given.
    uri: String,
    /// Its scheme, host and port, to make the callback's full address.
    origin: String,
    path: String,
}

impl Redirect {
    async fn bind(configured: Option<&str>) -> Result<Self, String> {
        let Some(uri) = configured else {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(|e| format!("can't open a port for the sign-in: {e}"))?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            let origin = format!("http://127.0.0.1:{port}");
            return Ok(Self { listeners: vec![listener], uri: format!("{origin}/callback"), origin, path: "/callback".into() });
        };
        let url: Url = check_redirect(uri)?;
        let port = url.port().unwrap_or(80);
        let host = url.host_str().unwrap_or_default().trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
        // A browser may reach "localhost" on either address.
        let addrs: Vec<SocketAddr> = match host.as_str() {
            "localhost" => vec![(Ipv4Addr::LOCALHOST, port).into(), (Ipv6Addr::LOCALHOST, port).into()],
            h => vec![SocketAddr::new(h.parse().map_err(|_| "`redirect_uri`'s host isn't this computer".to_string())?, port)],
        };
        let mut listeners = Vec::new();
        let mut last = None;
        for addr in addrs {
            match TcpListener::bind(addr).await {
                Ok(l) => listeners.push(l),
                Err(e) => last = Some(e),
            }
        }
        if listeners.is_empty() {
            return Err(format!("can't open port {port} for the sign-in: {}", last.map_or_else(String::new, |e| e.to_string())));
        }
        let origin = format!("{}://{}", url.scheme(), url.host_str().unwrap_or_default()) + &format!(":{port}");
        Ok(Self { listeners, uri: uri.to_owned(), origin, path: url.path().to_owned() })
    }

    /// Waits for the browser to come back with the sign-in's answer, and
    /// returns the full address it came back to. Each connection is read on
    /// its own task: a browser opens some it never uses.
    async fn wait(self, name: &str, within: Duration, redactor: &Redactor) -> Result<String, String> {
        let deadline = tokio::time::Instant::now() + within;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        loop {
            let accepts = futures::future::select_all(self.listeners.iter().map(|l| Box::pin(l.accept())));
            tokio::select! {
                (accepted, _, _) = accepts => match accepted {
                    Ok((stream, _)) => {
                        let (tx, path, name, redactor) = (tx.clone(), self.path.clone(), name.to_owned(), redactor.clone());
                        tokio::spawn(async move {
                            if let Some(answer) = answer(stream, &path, &name, &redactor).await {
                                let _ = tx.send(answer);
                            }
                        });
                    }
                    // Out of file handles, say: try again shortly, not at once.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                },
                Some(answer) = rx.recv() => return answer.map(|target| format!("{}{target}", self.origin)),
                _ = tokio::time::sleep_until(deadline) => {
                    return Err(format!("no sign-in to {name} within {} minutes", within.as_secs().div_ceil(60)));
                }
            }
        }
    }
}

/// Reads one request to the redirect address `path`. `Some` when it is the
/// sign-in's answer: the request's target, or why the sign-in failed. `None`
/// for anything else (a browser asking for an icon, say).
async fn answer(mut stream: TcpStream, path: &str, name: &str, redactor: &Redactor) -> Option<Result<String, String>> {
    let mut head = Vec::new();
    let mut buf = [0u8; 4096];
    let read = tokio::time::timeout(Duration::from_secs(10), async {
        while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16 * 1024 {
            match stream.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => head.extend_from_slice(&buf[..n]),
            }
        }
    })
    .await;
    if read.is_err() {
        return None;
    }
    let line = String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_owned();
    let mut parts = line.split(' ');
    let (Some("GET"), Some(target)) = (parts.next(), parts.next()) else {
        reply(&mut stream, "405 Method Not Allowed", "Mike", "Mike only takes the sign-in's answer here.").await;
        return None;
    };
    let Ok(url) = Url::parse(&format!("http://callback{target}")) else {
        reply(&mut stream, "400 Bad Request", "Mike", "That isn't an address Mike knows.").await;
        return None;
    };
    if url.path() != path {
        reply(&mut stream, "404 Not Found", "Mike", "Nothing here.").await;
        return None;
    }
    let get = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    for secret in ["code", "state"].into_iter().filter_map(get) {
        redactor.add(&secret);
    }
    if let Some(error) = get("error") {
        let about = get("error_description").map(|d| format!(": {d}")).unwrap_or_default();
        let why = redactor.clean(&format!("{error}{about}"));
        reply(&mut stream, "200 OK", "Mike didn't sign in", &format!("The sign-in to {name} said {why}. You can close this tab.")).await;
        return Some(Err(format!("the sign-in to {name} said {why}")));
    }
    if get("code").is_none() || get("state").is_none() {
        reply(&mut stream, "400 Bad Request", "Mike", "The sign-in's answer is missing its code.").await;
        return None;
    }
    reply(&mut stream, "200 OK", "Mike is signed in", &format!("Mike is signed in to {name}. You can close this tab.")).await;
    Some(Ok(target.to_owned()))
}

/// Answers the browser with a short page.
async fn reply(stream: &mut TcpStream, status: &str, title: &str, text: &str) {
    let body = format!("<!doctype html><meta charset=\"utf-8\"><title>{}</title><body style=\"font: 16px system-ui, sans-serif; margin: 3em\"><p>{}</p></body>", escape(title), escape(text));
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
