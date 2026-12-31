//! One MCP server's settings, as Mike's settings file holds them under
//! `[mcp.servers.NAME]`.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde::ser::{Serialize, SerializeMap, Serializer};
use url::{Host, Url};

use crate::secrets::{HIDDEN, Redactor};

/// How long a connection or a call may take when `timeout_s` doesn't say.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// One MCP server: where it is, how Mike proves who it is, and which of its
/// tools run without asking.
///
/// ```toml
/// # Vea, over HTTP on this computer, with its bearer token.
/// [mcp.servers.vea]
/// url = "http://127.0.0.1:7486/mcp"
/// token_file = "~/.vea/mcp-http-token"
/// refuse = ["vea-pipeline-run-act"]
/// timeout_s = 120
/// notes = "My calendar is in here too. Dates are day first."
///
/// # A server Mike starts itself and talks to over stdin and stdout.
/// [mcp.servers.notes]
/// command = "notes-mcp"
/// args = ["--stdio"]
/// env = { NOTES_DIR = "/home/me/notes" }
///
/// # A remote server behind a sign-in (`mike_mcp::sign_in`).
/// [mcp.servers.fabric]
/// url = "https://example.fabric.microsoft.com/mcp"
/// oauth = true
/// ```
///
/// A key Mike doesn't know is an error rather than ignored, so a misspelled
/// `refuse` can't let a tool through.
///
/// `Debug` and `Serialize` hide the values of `env` and of the address's
/// query (they can hold keys), so both are for showing settings, not for
/// saving them.
#[derive(Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    /// The server's address, for streamable HTTP. A server has this or
    /// `command`, not both.
    #[serde(default)]
    pub url: Option<String>,
    /// The program to start, for stdio. A leading `~/` is the home folder.
    #[serde(default)]
    pub command: Option<String>,
    /// The program's arguments. They are shown with the settings: a key
    /// belongs in `env`, which isn't.
    #[serde(default)]
    pub args: Vec<String>,
    /// Variables the program gets on top of Mike's environment. Mike's own
    /// variables (`ANTHROPIC_*`, `MIKE_*`, `OPENAI_*`, `OPENROUTER_*`), which
    /// hold its keys, never reach it.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// A file holding the bearer token an HTTP server asks for, sent as
    /// `Authorization: Bearer …`. Only its owner may read it (`chmod 600`):
    /// Mike refuses it otherwise. A leading `~/` is the home folder.
    #[serde(default)]
    pub token_file: Option<PathBuf>,
    /// Sign in with OAuth 2.1 (HTTP servers only). The person signs in once in
    /// their browser ([`crate::sign_in`]); the tokens are kept in a file only
    /// they can read and renewed when they run out.
    #[serde(default)]
    pub oauth: bool,
    /// With `oauth`: a client id registered ahead with the server's sign-in
    /// service, for one that doesn't let Mike register itself (Microsoft's
    /// Entra ID doesn't).
    #[serde(default)]
    pub client_id: Option<String>,
    /// With `oauth`: the scopes to ask for. By default those the server lists.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// With `oauth`: where the sign-in page sends the browser back, such as
    /// `http://localhost:8976/callback`, when the client registration names
    /// one. It must be `http` on this computer, with a port. By default a free
    /// port on 127.0.0.1.
    #[serde(default)]
    pub redirect_uri: Option<String>,
    /// Tools that run without asking, even if the server doesn't mark them
    /// read-only.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Tools that ask the person first, even if the server marks them
    /// read-only.
    #[serde(default)]
    pub ask: Vec<String>,
    /// Tools Mike never calls. `refuse` wins over `ask`, and `ask` over
    /// `allow`.
    #[serde(default)]
    pub refuse: Vec<String>,
    /// What the person says of the server, for the model that uses it: what it
    /// is for and how to go about it, where the server says too little itself.
    #[serde(default)]
    pub notes: Option<String>,
    /// Seconds connecting and each call may take: 30 unless this says.
    #[serde(default)]
    pub timeout_s: Option<f64>,
}

/// How a server is reached.
pub(crate) enum Reach<'a> {
    Http { url: &'a str, auth: HttpAuth<'a> },
    Stdio { command: &'a str, args: &'a [String], env: &'a BTreeMap<String, String> },
}

pub(crate) enum HttpAuth<'a> {
    None,
    TokenFile(&'a Path),
    OAuth,
}

impl ServerConfig {
    /// The checked settings: how to reach the server. The error says what is
    /// wrong in plain words, and never holds a value from `env`.
    pub(crate) fn reach(&self) -> Result<Reach<'_>, String> {
        let oauth_only = [("client_id", self.client_id.is_some()), ("scopes", !self.scopes.is_empty()), ("redirect_uri", self.redirect_uri.is_some())];
        if !self.oauth
            && let Some((key, _)) = oauth_only.iter().find(|(_, set)| *set)
        {
            return Err(format!("`{key}` is for `oauth = true`"));
        }
        if let Some(t) = self.timeout_s
            && !(t.is_finite() && t > 0.0 && t <= 3600.0)
        {
            return Err("`timeout_s` must be more than 0 and at most 3600".into());
        }
        for (list, names) in [("allow", &self.allow), ("ask", &self.ask), ("refuse", &self.refuse)] {
            if names.iter().any(|n| n.trim().is_empty()) {
                return Err(format!("`{list}` holds an empty name"));
            }
        }
        match (&self.url, &self.command) {
            (Some(_), Some(_)) => Err("give `url` or `command`, not both".into()),
            (None, None) => Err("give the server's `url` or the `command` that starts it".into()),
            (None, Some(command)) => {
                if command.trim().is_empty() {
                    return Err("`command` is empty".into());
                }
                if self.token_file.is_some() || self.oauth {
                    return Err("`token_file` and `oauth` are for a server with a `url`".into());
                }
                Ok(Reach::Stdio { command, args: &self.args, env: &self.env })
            }
            (Some(url), None) => {
                if !self.args.is_empty() || !self.env.is_empty() {
                    return Err("`args` and `env` are for a server started with `command`".into());
                }
                let parsed = Url::parse(url).map_err(|e| format!("`url` isn't an address: {e}"))?;
                if !matches!(parsed.scheme(), "http" | "https") || parsed.host().is_none() {
                    return Err("`url` must start with http:// or https://".into());
                }
                let auth = match (&self.token_file, self.oauth) {
                    (Some(_), true) => return Err("give `token_file` or `oauth`, not both".into()),
                    (Some(file), false) => HttpAuth::TokenFile(file),
                    (None, true) => HttpAuth::OAuth,
                    (None, false) => HttpAuth::None,
                };
                // A token sent in the clear to another computer can be read on the way.
                if !matches!(auth, HttpAuth::None) && parsed.scheme() == "http" && !is_loopback(&parsed) {
                    return Err("a token goes only over https, or to this computer".into());
                }
                if let Some(uri) = &self.redirect_uri {
                    check_redirect(uri)?;
                }
                Ok(Reach::Http { url, auth })
            }
        }
    }

    /// Whether these settings can be used; else what is wrong with them.
    /// It connects to nothing.
    pub fn check(&self) -> Result<(), String> {
        self.reach().map(drop)
    }

    /// Where the server is, in a word or two: its address's host, or its
    /// program. The rest of either may hold a key.
    pub fn place(&self) -> String {
        match (self.url.as_deref().map(Url::parse), &self.command) {
            (Some(Ok(url)), _) => {
                let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
                format!("{}{port}", url.host_str().unwrap_or_default())
            }
            (_, Some(command)) => command.clone(),
            _ => String::new(),
        }
    }

    /// How long connecting and each call may take.
    pub fn timeout(&self) -> Duration {
        self.timeout_s.filter(|t| t.is_finite() && *t > 0.0).map_or(DEFAULT_TIMEOUT, |t| Duration::from_secs_f64(t.min(3600.0)))
    }

    /// Tells `redactor` the secrets these settings hold: the values of `env`,
    /// and the query and password of the address.
    pub(crate) fn add_secrets(&self, redactor: &Redactor) {
        for value in self.env.values() {
            redactor.add(value);
        }
        if let Some(url) = self.url.as_deref().and_then(|u| Url::parse(u).ok()) {
            for (_, value) in url.query_pairs() {
                redactor.add(&value);
            }
            if let Some(password) = url.password() {
                redactor.add(password);
            }
        }
    }
}

/// Whether `url` names this computer.
pub(crate) fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Checks an OAuth redirect address: `http`, on this computer, with a port.
pub(crate) fn check_redirect(uri: &str) -> Result<Url, String> {
    let parsed = Url::parse(uri).map_err(|e| format!("`redirect_uri` isn't an address: {e}"))?;
    if parsed.scheme() != "http" || !is_loopback(&parsed) || parsed.port().is_none() {
        return Err("`redirect_uri` must be http://127.0.0.1:PORT/… or http://localhost:PORT/…".into());
    }
    Ok(parsed)
}

/// `path` with a leading `~/` made the home folder.
pub(crate) fn expand_home(path: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) if path.starts_with("~/") || path == Path::new("~") => std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(rest),
        _ => path.to_path_buf(),
    }
}

/// Reads the bearer token in `file`, which only its owner may read, as
/// Mike's own key file. The error names the file, never its contents.
pub(crate) fn read_token(file: &Path) -> Result<String, String> {
    let file = expand_home(file);
    let shown = file.display();
    let meta = std::fs::metadata(&file).map_err(|e| format!("can't read the token file {shown}: {e}"))?;
    if meta.permissions().mode() & 0o077 != 0 {
        return Err(format!("the token file {shown} can be read by others; `chmod 600` it first"));
    }
    let token = std::fs::read_to_string(&file).map_err(|e| format!("can't read the token file {shown}: {e}"))?;
    let token = token.trim();
    if token.is_empty() {
        return Err(format!("the token file {shown} is empty"));
    }
    if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("the token file {shown} holds more than one word"));
    }
    Ok(token.to_owned())
}

/// The address without its query: what Mike shows of it.
pub(crate) fn shown_url(url: &str) -> String {
    match Url::parse(url) {
        Ok(mut u) => {
            if u.query().is_some() {
                u.set_query(Some(HIDDEN));
            }
            let _ = u.set_password(None);
            u.to_string()
        }
        Err(_) => "(an address that doesn't parse)".into(),
    }
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("ServerConfig");
        if let Some(url) = &self.url {
            d.field("url", &shown_url(url));
        }
        if let Some(command) = &self.command {
            d.field("command", command).field("args", &self.args);
        }
        if !self.env.is_empty() {
            d.field("env", &self.env.keys().map(|k| (k.as_str(), HIDDEN)).collect::<BTreeMap<_, _>>());
        }
        d.field("token_file", &self.token_file)
            .field("oauth", &self.oauth)
            .field("client_id", &self.client_id)
            .field("scopes", &self.scopes)
            .field("redirect_uri", &self.redirect_uri)
            .field("allow", &self.allow)
            .field("ask", &self.ask)
            .field("refuse", &self.refuse)
            .field("notes", &self.notes)
            .field("timeout_s", &self.timeout_s)
            .finish()
    }
}

impl Serialize for ServerConfig {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(None)?;
        if let Some(url) = &self.url {
            m.serialize_entry("url", &shown_url(url))?;
        }
        if let Some(command) = &self.command {
            m.serialize_entry("command", command)?;
        }
        if !self.args.is_empty() {
            m.serialize_entry("args", &self.args)?;
        }
        if !self.env.is_empty() {
            m.serialize_entry("env", &self.env.keys().map(|k| (k.as_str(), HIDDEN)).collect::<BTreeMap<_, _>>())?;
        }
        if let Some(file) = &self.token_file {
            m.serialize_entry("token_file", file)?;
        }
        if self.oauth {
            m.serialize_entry("oauth", &true)?;
        }
        if let Some(id) = &self.client_id {
            m.serialize_entry("client_id", id)?;
        }
        if !self.scopes.is_empty() {
            m.serialize_entry("scopes", &self.scopes)?;
        }
        if let Some(uri) = &self.redirect_uri {
            m.serialize_entry("redirect_uri", uri)?;
        }
        for (key, list) in [("allow", &self.allow), ("ask", &self.ask), ("refuse", &self.refuse)] {
            if !list.is_empty() {
                m.serialize_entry(key, list)?;
            }
        }
        if let Some(notes) = &self.notes {
            m.serialize_entry("notes", notes)?;
        }
        if let Some(t) = self.timeout_s {
            m.serialize_entry("timeout_s", &t)?;
        }
        m.end()
    }
}
