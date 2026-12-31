//! OpenAI's voice. Its models that read a text aloud end on 6 January 2027,
//! and the one it names instead is made to talk with: over a WebSocket, a
//! session with an answer for each text, told to read and add nothing. It
//! may still change a word (docs/MEASURED.md).

use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

use crate::cost::Usage;
use crate::providers::Server;
use crate::trouble::{Trouble, What};

/// How often an open connection is looked after, and how long it stays open
/// when nothing is said.
pub(crate) const TEND: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(120);
/// What opening it may take, and the wait for a next word from it.
const OPENS: Duration = Duration::from_secs(5);
const SILENCE: Duration = Duration::from_secs(10);
/// How long a read of the connection waits, so that a stop is seen.
const LOOK: Duration = Duration::from_millis(50);

/// Dollars a million tokens: what it reads, what it writes, what it says
/// (developers.openai.com/api/docs/pricing, 31 December 2026).
const READS: f64 = 0.6;
const WRITES: f64 = 2.4;
const SAYS: f64 = 20.0;

const READ: &str = "Read the supplied text aloud exactly as written, in its own language. Add nothing, answer nothing.";

trait Stream: std::io::Read + std::io::Write + Send {}
impl<T: std::io::Read + std::io::Write + Send> Stream for T {}

/// A connection that a text can be read over.
pub(crate) struct Line {
    socket: WebSocket<Box<dyn Stream>>,
    server: Server,
    model: String,
    used: Instant,
}

/// How a reading ended.
pub(crate) struct Read {
    /// To the end; false when it was stopped.
    pub whole: bool,
    /// The words it says it read.
    pub words: Option<String>,
    /// What it used and cost.
    pub usage: Option<(Usage, f64)>,
}

impl Line {
    /// Connects to `server`, and has `model` speak as `voice`.
    pub fn open(server: &Server, model: &str, voice: &str) -> Result<Line, Trouble> {
        let key = server.key()?;
        let away = |why: String| Trouble::new(What::Network, &server.title, why);
        let url = format!("ws{}?model={model}", server.under("realtime").trim_start_matches("http"));
        let mut request = url.as_str().into_client_request().map_err(|e| away(e.to_string()))?;
        if let Some(key) = key {
            let bearer = format!("Bearer {key}").parse().map_err(|_| Trouble::new(What::Key, &server.title, "the key has a sign in it that none has"))?;
            request.headers_mut().insert("authorization", bearer);
        }
        let tcp = connect(server).map_err(|e| away(format!("{}: {e}", server.base)))?;
        let timeout = |within| tcp.set_read_timeout(Some(within)).and_then(|()| tcp.set_write_timeout(Some(OPENS))).map_err(|e| away(e.to_string()));
        timeout(OPENS)?;
        let host = request.uri().host().unwrap_or_default().trim_matches(['[', ']']).to_owned();
        let plain = tcp.try_clone().map_err(|e| away(e.to_string()))?;
        let stream: Box<dyn Stream> = if url.starts_with("wss:") { Box::new(secure(plain, &host).map_err(away)?) } else { Box::new(plain) };
        let (socket, _) = tungstenite::client(request, stream).map_err(|e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(reply)) => {
                Trouble::refused(server, model, reply.status().as_u16(), &String::from_utf8_lossy(reply.body().as_deref().unwrap_or_default()))
            }
            e => away(e.to_string()),
        })?;
        timeout(LOOK)?;
        let mut line = Line { socket, server: server.clone(), model: model.into(), used: Instant::now() };
        line.send(&json!({"type": "session.update", "session": {"type": "realtime", "output_modalities": ["audio"], "audio": {"output": {"format": {"type": "audio/pcm", "rate": mike_voice::ELSEWHERE_RATE}, "voice": voice}}}}))?;
        let asked = Instant::now();
        loop {
            match line.next()? {
                Some(e) if e["type"] == "session.updated" => return Ok(line),
                Some(e) if e["type"] == "error" => return Err(Trouble::failed(server, model, &e["error"])),
                _ if asked.elapsed() > OPENS => return Err(Trouble::new(What::Slow, &server.title, "the session didn't begin")),
                _ => {}
            }
        }
    }

    /// Answers its pings; whether it is still open. One that is long unused
    /// is let go.
    pub fn tend(&mut self) -> bool {
        if self.used.elapsed() > IDLE {
            let _ = self.socket.close(None);
            return false;
        }
        while let Some(_said) = match self.next() {
            Ok(said) => said,
            Err(_) => return false,
        } {}
        self.socket.flush().is_ok()
    }

    /// Has `text` read, the way `how` says. Its sound goes to `sound`, 16-bit
    /// at [`mike_voice::ELSEWHERE_RATE`], until that says nobody listens.
    pub fn read(&mut self, text: &str, how: &str, sound: &mut dyn FnMut(&[u8]) -> bool) -> Result<Read, Trouble> {
        let input = json!([{"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}]);
        self.send(&json!({"type": "response.create", "response": {"conversation": "none", "output_modalities": ["audio"], "instructions": format!("{READ} {how}"), "input": input}}))?;
        let mut read = Read { whole: true, words: None, usage: None };
        let mut heard = Instant::now();
        loop {
            let event = self.next()?;
            if event.is_some() {
                heard = Instant::now();
            } else if heard.elapsed() > SILENCE {
                return Err(Trouble::new(What::Slow, &self.server.title, "nothing more came"));
            }
            let event = event.unwrap_or_default();
            let listens = match event["type"].as_str().unwrap_or("") {
                "response.output_audio.delta" if read.whole => {
                    let some = base64::prelude::BASE64_STANDARD.decode(event["delta"].as_str().unwrap_or("")).map_err(|e| format!("its sound couldn't be read: {e}"))?;
                    sound(&some)
                }
                "response.output_audio_transcript.done" => {
                    read.words = event["transcript"].as_str().map(str::to_owned);
                    true
                }
                // (A stop can cross the end.)
                "error" if read.whole => return Err(Trouble::failed(&self.server, &self.model, &event["error"])),
                "response.done" => {
                    self.used = Instant::now();
                    let reply = &event["response"];
                    if reply["status"] == "failed" {
                        return Err(Trouble::failed(&self.server, &self.model, &reply["status_details"]["error"]));
                    }
                    read.usage = used(&reply["usage"]);
                    return Ok(read);
                }
                _ => !read.whole || sound(&[]),
            };
            if read.whole && !listens {
                read.whole = false;
                self.send(&json!({"type": "response.cancel"}))?;
            }
        }
    }

    fn send(&mut self, what: &Value) -> Result<(), Trouble> {
        self.socket.send(Message::text(what.to_string())).map_err(|e| self.lost(&e))
    }

    /// The next event; none when there is none within [`LOOK`].
    fn next(&mut self) -> Result<Option<Value>, Trouble> {
        loop {
            match self.socket.read() {
                Ok(Message::Text(t)) => return Ok(serde_json::from_str(t.as_str()).ok()),
                Ok(Message::Close(_)) => return Err(self.lost(&tungstenite::Error::ConnectionClosed)),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                Err(e) => return Err(self.lost(&e)),
            }
        }
    }

    fn lost(&self, e: &tungstenite::Error) -> Trouble {
        Trouble::new(What::Network, &self.server.title, format!("the connection for its voice was lost: {e}"))
    }
}

/// The tokens of `usage`, and their cost.
fn used(usage: &Value) -> Option<(Usage, f64)> {
    let count = |v: &Value| v.as_i64().unwrap_or(0);
    let (input, output) = (count(&usage["input_tokens"]), count(&usage["output_tokens"]));
    let said = count(&usage["output_token_details"]["audio_tokens"]);
    let cost = (input as f64 * READS + (output - said).max(0) as f64 * WRITES + said as f64 * SAYS) / 1e6;
    (cost > 0.0).then_some((Usage { input, output, ..Usage::default() }, cost))
}

/// A connection to `server`, through the proxy that the environment names, as
/// Mike's other requests go.
fn connect(server: &Server) -> std::io::Result<TcpStream> {
    let odd = |why: &str| std::io::Error::new(ErrorKind::InvalidInput, why.to_owned());
    let uri: ureq::http::Uri = server.base.parse().map_err(|_| odd("that is no address"))?;
    let host = uri.host().ok_or_else(|| odd("the address names no computer"))?;
    let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("http") { 80 } else { 443 });
    let proxy = ureq::Proxy::try_from_env().filter(|p| !server.here() && !p.is_no_proxy(&uri));
    let to = proxy.as_ref().map_or((host, port), |p| (p.host(), p.port()));
    let mut failed = odd("the name leads nowhere");
    for at in (to.0.trim_matches(['[', ']']), to.1).to_socket_addrs()? {
        match TcpStream::connect_timeout(&at, OPENS) {
            Ok(mut tcp) => {
                tcp.set_nodelay(true)?;
                if let Some(p) = &proxy {
                    tcp.set_read_timeout(Some(OPENS))?;
                    through(&mut tcp, p, &format!("{host}:{port}"))?;
                }
                return Ok(tcp);
            }
            Err(e) => failed = e,
        }
    }
    Err(failed)
}

/// Has the proxy at the other end of `tcp` connect it to `to`.
fn through(tcp: &mut TcpStream, proxy: &ureq::Proxy, to: &str) -> std::io::Result<()> {
    let mut ask = format!("CONNECT {to} HTTP/1.1\r\nHost: {to}\r\n");
    if let (Some(user), password) = (proxy.username(), proxy.password().unwrap_or("")) {
        ask += &format!("Proxy-Authorization: Basic {}\r\n", base64::prelude::BASE64_STANDARD.encode(format!("{user}:{password}")));
    }
    tcp.write_all((ask + "\r\n").as_bytes())?;
    // (A byte at a time: what comes after the empty line isn't the proxy's.)
    let (mut said, mut byte) = (Vec::new(), [0]);
    while !said.ends_with(b"\r\n\r\n") {
        if tcp.read(&mut byte)? == 0 || said.len() > 8192 {
            return Err(std::io::Error::new(ErrorKind::ConnectionAborted, "the proxy hung up"));
        }
        said.push(byte[0]);
    }
    let first = String::from_utf8_lossy(&said).lines().next().unwrap_or("").to_owned();
    if first.split(' ').nth(1) == Some("200") { Ok(()) } else { Err(std::io::Error::new(ErrorKind::ConnectionRefused, format!("the proxy said {first}"))) }
}

/// TLS over `tcp`, with the certificates that Mike's other requests trust.
fn secure(tcp: TcpStream, host: &str) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host.to_owned()).map_err(|e| e.to_string())?;
    let client = rustls::ClientConnection::new(Arc::new(config), name).map_err(|e| e.to_string())?;
    Ok(rustls::StreamOwned::new(client, tcp))
}
