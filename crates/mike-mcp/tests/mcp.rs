//! Mike's MCP client against the stand-in server in `mock/`: over HTTP on
//! loopback and over stdio, with a bearer token and with an OAuth sign-in.

mod mock;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mike_mcp::{CallErrorKind, CancellationToken, Consent, FailureKind, MAX_NAME, Mcp, Options, Policy, Sensitivity, ServerConfig};
use mock::{Guard, HttpMock};
use serde_json::json;

fn http(url: String) -> ServerConfig {
    ServerConfig { url: Some(url), ..Default::default() }
}

/// A folder of the test's own in the build tree, empty, removed after.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mike-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn options(dir: &Scratch) -> Options {
    Options { state_dir: dir.0.clone(), ..Options::default() }
}

fn write(path: &Path, text: &str, mode: u32) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// Settings that start this test program again as the stdio mock.
fn stdio_server(timeout_s: f64) -> ServerConfig {
    ServerConfig {
        command: Some(std::env::current_exe().unwrap().display().to_string()),
        args: ["stdio_mock_server", "--exact", "--ignored", "--nocapture", "--test-threads=1", "-q"].map(String::from).to_vec(),
        env: [(mock::STDIO_VAR.to_owned(), "1".to_owned())].into(),
        timeout_s: Some(timeout_s),
        ..Default::default()
    }
}

/// Not a test: the stdio mock server, when the tests start this program as
/// one. Its stdout carries MCP; the lines the test harness prints there
/// aren't JSON, and MCP clients skip them.
#[tokio::test]
#[ignore]
async fn stdio_mock_server() {
    if std::env::var_os(mock::STDIO_VAR).is_some() {
        mock::serve_stdio().await;
    }
}

/// A write runs only after the person said yes, a refused tool never runs,
/// and a misspelled setting is refused rather than ignored.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_changes_things_runs_only_after_a_yes() {
    let server = HttpMock::start(Guard::Open).await;
    let dir = Scratch::new("policy");
    let config = ServerConfig { refuse: vec!["wipe".into(), "wpie".into()], ask: vec!["secret".into()], allow: vec!["note".into()], ..http(server.mcp_url()) };
    let mcp = Mcp::connect_with(&[("notes".into(), config)], options(&dir)).await;
    assert!(mcp.failures().is_empty(), "{:?}", mcp.failures());

    let policy = |name: &str| mcp.tool(&format!("notes__{name}")).unwrap().policy;
    assert_eq!(policy("lookup"), Policy::Allow, "read-only runs");
    assert_eq!(policy("delete"), Policy::Ask, "destructive asks");
    assert_eq!(policy("note"), Policy::Allow, "the settings allow it");
    assert_eq!(policy("secret"), Policy::Ask, "the settings ask, though it reads only");
    assert_eq!(policy("wipe"), Policy::Refuse, "the settings refuse it");
    assert!(mcp.warnings().iter().any(|w| w.contains("wpie")), "a misspelled tool name is pointed out: {:?}", mcp.warnings());

    let e = mcp.call("notes__delete", json!({"query": "groceries"}), Consent::NotAsked, None).await.unwrap_err();
    assert_eq!(e.kind, CallErrorKind::NeedsConsent);
    let e = mcp.call("notes__wipe", json!({}), Consent::Given, None).await.unwrap_err();
    assert_eq!(e.kind, CallErrorKind::Refused);
    assert!(server.seen.calls().is_empty(), "nothing reached the server: {:?}", server.seen.calls());

    let done = mcp.call("notes__delete", json!({"query": "groceries"}), Consent::Given, None).await.unwrap();
    assert_eq!(done.text, "Deleted.");
    mcp.call("notes__lookup", json!({"query": "release"}), Consent::NotAsked, None).await.unwrap();
    assert_eq!(server.seen.calls(), ["delete", "lookup"]);

    // `refuse_tools` for `refuse` would refuse nothing: Mike won't start with it.
    let misspelled = serde_json::from_value::<ServerConfig>(json!({"url": server.mcp_url(), "refuse_tools": ["wipe"]}));
    assert!(misspelled.unwrap_err().to_string().contains("refuse_tools"));
    mcp.close().await;
}

/// Servers that never answer, and one whose program isn't there, are
/// reported by name and reason while the good one connects. They wait in
/// parallel: two that hang for 1 s each cost 1 s, not 2.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_hangs_or_fails_does_not_hold_up_the_others() {
    let good = HttpMock::start(Guard::Open).await;
    // Take connections and never answer.
    let mut hung = Vec::new();
    for _ in 0..2 {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        hung.push(format!("http://{}/mcp", listener.local_addr().unwrap()));
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((s, _)) = listener.accept().await {
                held.push(s);
            }
        });
    }
    // Nothing listens there any more.
    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let servers = [
        ("hung".to_owned(), ServerConfig { timeout_s: Some(1.0), ..http(hung[0].clone()) }),
        ("stuck".to_owned(), ServerConfig { timeout_s: Some(1.0), ..http(hung[1].clone()) }),
        ("good".to_owned(), http(good.mcp_url())),
        ("missing".to_owned(), ServerConfig { command: Some("/nonexistent/mike-test-server".into()), ..Default::default() }),
        ("gone".to_owned(), http(format!("http://{gone}/mcp"))),
    ];
    let started = Instant::now();
    let mcp = Mcp::connect_with(&servers, options(&Scratch::new("hang"))).await;
    let took = started.elapsed();
    assert!(took >= Duration::from_secs(1) && took < Duration::from_millis(1800), "took {took:?}");

    assert_eq!(mcp.servers(), ["good"]);
    let reason = |name: &str| mcp.failures().iter().find(|f| f.server == name).map(|f| f.reason.clone()).unwrap_or_default();
    assert!(reason("hung").contains("no answer within 1 s"), "{}", reason("hung"));
    assert!(reason("stuck").contains("no answer within 1 s"), "{}", reason("stuck"));
    assert!(reason("missing").contains("can't start /nonexistent/mike-test-server"), "{}", reason("missing"));
    assert_eq!(reason("gone"), format!("can't reach {gone}"));
    let kinds: Vec<_> = mcp.failures().iter().map(|f| f.kind).collect();
    assert_eq!(kinds, [FailureKind::NoAnswer, FailureKind::NoAnswer, FailureKind::CantStart, FailureKind::NoAnswer]);
    assert_eq!(mcp.instructions(), [("good", mock::INSTRUCTIONS)]);
    let found = mcp.call("good__lookup", json!({"query": "release"}), Consent::NotAsked, None).await.unwrap();
    assert_eq!(found.text, "Found: the release is on Friday.");
    mcp.close().await;
}

/// Every tool gets a name Anthropic's API takes, unique and readable.
#[tokio::test(flavor = "multi_thread")]
async fn every_tool_gets_a_name_the_api_takes() {
    let server = HttpMock::start(Guard::Open).await;
    let mcp = Mcp::connect_with(&[("my notes".into(), http(server.mcp_url()))], options(&Scratch::new("names"))).await;
    let names: Vec<&str> = mcp.tools().iter().map(|t| t.qualified.as_str()).collect();
    assert_eq!(names.len(), mock::tools().len());
    for name in &names {
        assert!(!name.is_empty() && name.len() <= MAX_NAME && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'), "{name}");
    }
    let unique: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "{names:?}");
    assert!(names.contains(&"my_notes__lookup"), "{names:?}");

    // The name the model uses reaches the tool the server knows.
    let odd = mcp.tools().iter().find(|t| t.name == mock::ODD_NAME).unwrap();
    mcp.call(&odd.qualified, json!({}), Consent::NotAsked, None).await.unwrap();
    let dotted = mcp.tools().iter().find(|t| t.name == "a.b").unwrap();
    mcp.call(&dotted.qualified, json!({}), Consent::NotAsked, None).await.unwrap();
    assert_eq!(server.seen.calls(), [mock::ODD_NAME, "a.b"]);
    mcp.close().await;
}

/// A token in a token file never shows in what Mike reports, even when the
/// server echoes it back; a file others can read is refused before it is
/// sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_never_appears_in_an_error_or_a_result() {
    let token = mock::fresh_token("right-");
    let wrong = mock::fresh_token("wrong-");
    let server = HttpMock::start(Guard::Token(token.clone())).await;
    let dir = Scratch::new("token");
    let with_file = |file: &str| ServerConfig { token_file: Some(dir.join(file)), ..http(server.mcp_url()) };
    write(&dir.join("wrong"), &wrong, 0o600);
    write(&dir.join("open"), &token, 0o644);
    write(&dir.join("right"), &format!("{token}\n"), 0o600);

    let mcp = Mcp::connect_with(&[("wrong".into(), with_file("wrong")), ("open".into(), with_file("open"))], options(&dir)).await;
    let reason = |name: &str| mcp.failures().iter().find(|f| f.server == name).map(|f| f.reason.clone()).unwrap_or_default();
    assert!(reason("wrong").contains("refused the token"), "{}", reason("wrong"));
    // The messages below never print what they check: it could be a token.
    assert!(!reason("wrong").contains(&wrong), "the echoed token shows in the failure");
    assert!(reason("open").contains("chmod 600"), "the open token file was taken");
    assert!(!reason("open").contains(&token), "the token shows in the failure");
    assert!(server.bearers().iter().all(|b| *b == wrong), "the token in a file others can read was sent");

    let mcp = Mcp::connect_with(&[("right".into(), with_file("right"))], options(&dir)).await;
    assert!(mcp.failures().is_empty(), "the right token was refused");
    let echoed = mcp.call("right__whoami", json!({}), Consent::NotAsked, None).await.unwrap();
    assert!(echoed.text.starts_with("You sent: Bearer "), "the server didn't echo the header");
    assert!(!echoed.text.contains(&token), "a result that echoes the token isn't cleaned");
    assert!(server.bearers().contains(&token), "the right token wasn't sent");

    // Settings shown or logged keep their secrets.
    let config = ServerConfig { command: Some("server".into()), env: [("API_KEY".to_owned(), token.clone())].into(), ..Default::default() };
    assert!(!format!("{config:?}").contains(&token), "Debug shows an env value");
    assert!(!serde_json::to_string(&config).unwrap().contains(&token), "Serialize shows an env value");
    mcp.close().await;
}

/// A long result comes back cut, with a note of how much was left out.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_result_is_cut_with_a_note() {
    let server = HttpMock::start(Guard::Open).await;
    let dir = Scratch::new("long");
    let mcp = Mcp::connect_with(&[("notes".into(), http(server.mcp_url()))], Options { max_result_chars: 1000, ..options(&dir) }).await;
    let long = mcp.call("notes__long", json!({}), Consent::NotAsked, None).await.unwrap();
    let full = mock::long_text();
    assert_eq!(long.chars, 100_000);
    let (kept, note) = long.text.rsplit_once('\n').unwrap();
    assert!(kept.len() <= 1000 && kept.len() >= 800, "kept {}", kept.len());
    assert!(full.starts_with(kept));
    assert_eq!(long.left_out, 100_000 - kept.len());
    assert_eq!(note, format!("[Cut here: {} of 100000 characters left out.]", long.left_out));
    mcp.close().await;
}

/// What a server has to read is listed, but not what is for people alone nor
/// more than is of use, and read as a tool's result is: cut, and with a file
/// that isn't text only named. The person's notes come along.
#[tokio::test(flavor = "multi_thread")]
async fn a_servers_documents_are_listed_and_read() {
    let server = HttpMock::start(Guard::Open).await;
    let dir = Scratch::new("documents");
    let config = ServerConfig { notes: Some(" Mine, from school.\n".into()), ..http(server.mcp_url()) };
    let mcp = Mcp::connect_with(&[("notes".into(), config)], Options { max_result_chars: 1000, ..options(&dir) }).await;
    assert_eq!(mcp.notes(), [("notes", "Mine, from school.")]);
    let all = mcp.documents();
    assert_eq!((all.len(), all[0].uri.as_str(), all[0].name.as_str(), all[0].description.as_str()), (mike_mcp::MAX_DOCUMENTS, "notes://guide", "How to use the notes", "Read this first."));
    assert!(all.iter().any(|d| d.uri == "notes://note/0") && !all.iter().any(|d| d.uri == "notes://welcome"));
    let guide = mcp.read("notes", "notes://guide", None).await.unwrap();
    assert_eq!((guide.text.as_str(), guide.tool.as_str(), guide.is_error), ("Look a word up before you add a note.", "notes://guide", false));
    let long = mcp.read("notes", "notes://long", None).await.unwrap();
    assert!(long.chars == 100_000 && long.text.len() < 1100 && long.text.ends_with("characters left out.]"), "{}", long.text.len());
    // (It isn't listed, and can be read: a tool may have named it.)
    let picture = mcp.read("notes", "notes://picture", None).await.unwrap();
    assert!(picture.text.starts_with("[notes://picture]\nA plan.\n[notes://picture/1: image/png, "), "{}", picture.text);
    assert_eq!(mcp.read("notes", "notes://nothing", None).await.unwrap_err().kind, CallErrorKind::Server);
    assert_eq!(mcp.read("other", "notes://guide", None).await.unwrap_err().kind, CallErrorKind::UnknownTool);
    mcp.close().await;
}

/// Results say whether the server marked them sensitive, or failed.
#[tokio::test(flavor = "multi_thread")]
async fn a_sensitive_result_is_flagged() {
    let server = HttpMock::start(Guard::Open).await;
    let mcp = Mcp::connect_with(&[("wiki".into(), http(server.mcp_url()))], options(&Scratch::new("sensitive"))).await;
    let call = |name: &'static str| mcp.call(name, json!({}), Consent::NotAsked, None);
    assert_eq!(call("wiki__secret").await.unwrap().sensitivity, Sensitivity::Sensitive);
    assert_eq!(call("wiki__unchecked").await.unwrap().sensitivity, Sensitivity::Unverified);
    let plain = call("wiki__lookup").await.unwrap();
    assert_eq!((plain.sensitivity, plain.is_error), (Sensitivity::NotMarked, false));
    let failed = call("wiki__fail").await.unwrap();
    assert_eq!((failed.is_error, failed.text.as_str()), (true, "The index is offline."));
    mcp.close().await;
}

/// Over stdio: a call that takes too long is stopped at the timeout, a call
/// the person stops ends at once, and the server hears of both.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_call_times_out_and_a_stopped_call_ends_at_once() {
    let mcp = Mcp::connect_with(&[("local".into(), stdio_server(1.5))], options(&Scratch::new("slow"))).await;
    assert!(mcp.failures().is_empty(), "{:?}", mcp.failures());

    let started = Instant::now();
    let e = mcp.call("local__slow", json!({}), Consent::NotAsked, None).await.unwrap_err();
    assert_eq!(e.kind, CallErrorKind::TimedOut, "{e}");
    assert!(started.elapsed() >= Duration::from_millis(1500) && started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());

    let stop = CancellationToken::new();
    let stopper = stop.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        stopper.cancel();
    });
    let started = Instant::now();
    let e = mcp.call("local__slow", json!({}), Consent::NotAsked, Some(&stop)).await.unwrap_err();
    assert_eq!(e.kind, CallErrorKind::Cancelled, "{e}");
    assert!(started.elapsed() < Duration::from_millis(1000), "{:?}", started.elapsed());

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let stats = mcp.call("local__stats", json!({}), Consent::NotAsked, None).await.unwrap();
        let stats: serde_json::Value = serde_json::from_str(&stats.text).unwrap();
        if stats["cancelled"] == 2 {
            break;
        }
        assert!(Instant::now() < deadline, "the server heard of {} cancellations", stats["cancelled"]);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    mcp.close().await;
}

/// The person signs in once (registration, PKCE), the tokens are kept where
/// only they can read them, and renewed when they run out.
#[tokio::test(flavor = "multi_thread")]
async fn oauth_sign_in_registers_uses_pkce_and_renews_tokens() {
    let server = HttpMock::start(Guard::OAuth { expires_in: 2 }).await;
    let dir = Scratch::new("oauth");
    let config = ServerConfig { oauth: true, ..http(server.mcp_url()) };
    let servers = [("remote".to_owned(), config.clone())];

    let mcp = Mcp::connect_with(&servers, options(&dir)).await;
    assert!(mcp.failures().first().is_some_and(|f| f.needs_sign_in()), "{:?}", mcp.failures());

    // The person opens the address; here a client that follows the redirects.
    let (page_tx, page_rx) = tokio::sync::oneshot::channel();
    mike_mcp::sign_in("remote", &config, &options(&dir), move |address| {
        let address = address.to_owned();
        tokio::spawn(async move {
            let page = reqwest::get(address).await.unwrap().text().await.unwrap();
            let _ = page_tx.send(page);
        });
    })
    .await
    .unwrap();
    assert!(page_rx.await.unwrap().contains("Mike is signed in to remote"));
    let registered = server.sign_ins.registered.lock().unwrap().clone();
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0].0, "Mike");
    assert!(registered[0].1[0].starts_with("http://127.0.0.1:"), "{:?}", registered[0].1);
    assert_eq!(server.sign_ins.pkce_verified.load(std::sync::atomic::Ordering::SeqCst), 1);
    let kept = dir.join("mcp/remote.json");
    assert_eq!(std::fs::metadata(&kept).unwrap().permissions().mode() & 0o777, 0o600);

    let mcp = Mcp::connect_with(&servers, options(&dir)).await;
    assert!(mcp.failures().is_empty(), "{:?}", mcp.failures());
    mcp.call("remote__lookup", json!({}), Consent::NotAsked, None).await.unwrap();

    // The token lasts 2 s: Mike renews it without a new sign-in.
    tokio::time::sleep(Duration::from_millis(2100)).await;
    mcp.call("remote__lookup", json!({}), Consent::NotAsked, None).await.unwrap();
    assert!(server.sign_ins.refreshed.load(std::sync::atomic::Ordering::SeqCst) >= 1);
    assert_eq!(server.sign_ins.refused.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(std::fs::metadata(&kept).unwrap().permissions().mode() & 0o777, 0o600);
    mcp.close().await;

    // Forgotten, it has to sign in again; twice is no mistake.
    mike_mcp::forget("remote", &options(&dir)).unwrap();
    mike_mcp::forget("remote", &options(&dir)).unwrap();
    assert!(!kept.exists());
    let mcp = Mcp::connect_with(&servers, options(&dir)).await;
    assert!(mcp.failures().first().is_some_and(|f| f.needs_sign_in()), "{:?}", mcp.failures());
}
