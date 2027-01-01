//! The providers as Mike Settings shows them: who there is, with what key,
//! adding a key or an address, taking one away, and trying one. The window
//! asks for these through `mike providers json|add|remove|check|try`; without a
//! word it lists them for a person at a terminal.
//!
//! A key is given on stdin, never on a command line, which other programs can
//! read. It goes in a file only the person can read (`keys/NAME` beside the
//! settings, Claude's in `anthropic-key`) and is never shown again.

use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brain::{Brain, Provider, ToolCall};
use crate::claude;
use crate::cost::{self, Check, Ledger, Week};
use crate::journal::{self, Entry, ModelCall};
use crate::providers::{self, KNOWN, Server};
use crate::screen::{Action, Context};
use crate::settings::{self, Settings};
use crate::tables;
use crate::trouble::{Trouble, What};

/// How long a server on this computer may take to say it is there.
const HERE: Duration = Duration::from_millis(500);
/// The same for one of the person's own elsewhere.
const ELSEWHERE: Duration = Duration::from_millis(1500);

/// What the person gives: a key, an address, or both.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct New {
    key: String,
    /// The address of one of the person's own.
    url: String,
    /// Nothing is paid for each call there.
    free: bool,
}

/// A provider as the window lists it.
#[derive(Debug, Default, Serialize)]
struct Listed {
    name: String,
    /// As people call it (“Ollama, on this computer”), and as a sentence
    /// does (“Ollama”).
    title: String,
    called: String,
    /// Its address, without what may be secret in it.
    place: String,
    /// The person's own, which can be taken away whole.
    own: bool,
    /// Where its key is: `environment`, `file` or `sign-in`; none without.
    key: Option<&'static str>,
    /// What stands in the way of asking it, and the whole of that. None: it
    /// is ready, as far as can be known without asking it something.
    trouble: Option<What>,
    problem: Option<String>,
    /// The models it does commands and jobs with unless others are named; no
    /// `worker`: it does no jobs.
    operator: Option<&'static str>,
    worker: Option<&'static str>,
    /// The models it has, where it runs on this computer or is the person's
    /// own.
    models: Vec<String>,
    /// The model Mike asks it for commands with, and for jobs; none when
    /// Mike asks somebody else.
    commands: Option<String>,
    jobs: Option<String>,
    /// Nothing is paid for a call there.
    free: bool,
    /// How its keys begin, the page for a new one, who sends the bill and
    /// the page to pay it, where it has them.
    begins: Option<&'static str>,
    keys: Option<&'static str>,
    bills: Option<&'static str>,
    billing: Option<&'static str>,
    /// How it did this week; none when it wasn't asked.
    week: Option<Week>,
}

/// `mike providers json`: every provider there is. It asks servers on this
/// computer whether they run, and the person's own which models they have.
pub fn json() -> String {
    serde_json::to_string(&listed(&Settings::load())).unwrap_or_default()
}

/// `mike providers`: the same for a person.
pub fn told() -> String {
    let s = Settings::load();
    let mut out = String::new();
    for l in listed(&s) {
        let state = match (l.trouble, l.key) {
            (Some(What::NoKey), None) => "no key",
            (Some(What::Off), _) => "not running",
            (Some(What::NoAccount), _) => "no account there",
            (Some(_), _) => l.problem.as_deref().unwrap_or(""),
            (None, Some("environment")) => "ready, with the key in the environment",
            (None, Some("sign-in")) => "ready, with your sign-in",
            (None, Some(_)) => "ready, with your key",
            (None, None) => "ready",
        };
        out += &format!("{:<12} {:<26} {state}\n", l.name, if l.own { &l.place } else { &l.title });
    }
    let who = |r: Result<(Provider, String), Trouble>| {
        r.map(|(p, model)| match p {
            Provider::Claude => format!("Claude ({model})"),
            Provider::Responses(server) => format!("{} ({model})", server.title),
        })
    };
    let (commands, jobs) = (who(providers::operator(&s, claude::has_credential())), who(providers::worker(&s, claude::has_credential())));
    out += &match (commands, jobs) {
        (Err(t), _) if t.what == What::Nobody && s.models.provider.is_empty() => "\nMike asks no one, as none is chosen.\n".to_owned(),
        (Err(t), _) => format!("\nMike asks no one: {}.\n", t.why()),
        (Ok(c), Ok(j)) => format!("\nCommands go to {c}, jobs to {j}.\n"),
        (Ok(c), Err(t)) => format!("\nCommands go to {c}, jobs to no one: {}.\n", t.why()),
    };
    out + "\nTo choose:    mike settings set models.provider NAME\nTo add a key: mike providers add NAME\n"
}

fn listed(s: &Settings) -> Vec<Listed> {
    let (commands, jobs) = (providers::operator(s, claude::has_credential()).ok(), providers::worker(s, claude::has_credential()).ok());
    let asked = |by: &Option<(Provider, String)>, name: &str| by.as_ref().filter(|(p, _)| providers::called(p).0 == name).map(|(_, model)| model.clone());
    let mut weeks = cost::week(&journal::path(), &s.prices, journal::now());
    let own = s.providers.keys().filter(|n| providers::known(n).is_none()).map(|n| (n.as_str(), None));
    // (At the same time, as one that hangs would hold up the rest.)
    let mut all: Vec<Listed> = std::thread::scope(|scope| {
        let all: Vec<_> = KNOWN
            .iter()
            .map(|k| (k.name, Some(k)))
            .chain(own)
            .map(|(name, k)| {
                scope.spawn(move || {
                    let (key, state) = state(s, name);
                    let (place, free) = Server::named(s, name).map_or_else(|_| (k.map_or(String::new(), |k| k.base.to_owned()), false), |server| (server.base, server.free));
                    let account = k.and_then(|k| k.account.as_ref());
                    let (trouble, models) = match state {
                        Ok(models) => (None, models),
                        Err(t) => (Some(t), Vec::new()),
                    };
                    Listed {
                        name: name.into(),
                        title: k.map_or(name, |k| k.listed).into(),
                        called: k.map_or(name, |k| k.title).into(),
                        place: without_secrets(&place),
                        own: k.is_none(),
                        key,
                        problem: trouble.as_ref().map(Trouble::whole),
                        trouble: trouble.map(|t| t.what),
                        operator: k.and_then(|k| k.operator),
                        worker: k.and_then(|k| k.worker),
                        models,
                        commands: None,
                        jobs: None,
                        free,
                        begins: account.map(|a| a.begins),
                        keys: account.map(|a| a.keys),
                        bills: account.map(|a| a.bills),
                        billing: account.map(|a| a.billing),
                        week: None,
                    }
                })
            })
            .collect();
        all.into_iter().filter_map(|l| l.join().ok()).collect()
    });
    // An address the settings give without a name (`models.responses_url`).
    if let Some((Provider::Responses(server), _)) = &commands
        && !all.iter().any(|l| l.name == server.name)
    {
        let (title, place) = (server.title.clone(), without_secrets(&server.base));
        all.push(Listed { name: server.name.clone(), called: title.clone(), title, place, free: server.free, ..Listed::default() });
    }
    for l in &mut all {
        (l.commands, l.jobs, l.week) = (asked(&commands, &l.name), asked(&jobs, &l.name), weeks.remove(&l.name));
    }
    all
}

/// An address without a name and password in it, or anything after a `?`.
fn without_secrets(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let rest = rest.split('?').next().unwrap_or(rest);
    let (host, path) = rest.split_once('/').map_or((rest, String::new()), |(h, p)| (h, format!("/{p}")));
    let host = host.rsplit('@').next().unwrap_or(host);
    if scheme.is_empty() { format!("{host}{path}") } else { format!("{scheme}://{host}{path}") }
}

/// Where the key of provider `name` is, and the models it has where that can
/// be asked on this computer, or what stands in the way.
fn state(s: &Settings, name: &str) -> (Option<&'static str>, Result<Vec<String>, Trouble>) {
    if name == "claude" {
        let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
        let file = claude::key_file();
        return if ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE"].into_iter().any(set) {
            (Some("environment"), Ok(Vec::new()))
        } else if file.is_file() {
            (Some("file"), settings::secret(&file).map(|_| Vec::new()).map_err(|e| Trouble::new(What::NoKey, "Claude", e)))
        } else if claude::signed_in() {
            (Some("sign-in"), Ok(Vec::new()))
        } else {
            (None, Err(Trouble::new(What::NoKey, "Claude", "")))
        };
    }
    let server = match Server::named(s, name) {
        Ok(server) => server,
        Err(t) => return (None, Err(t)),
    };
    let key = if server.key_in_variable().is_some() { Some("environment") } else { server.file.as_ref().filter(|f| f.is_file()).map(|_| "file") };
    let state = server.key().and_then(|k| match server.here() {
        true => runs(&server, k, HERE),
        // (Not each server says which it has.)
        false if providers::known(name).is_none() => Ok(runs(&server, k, ELSEWHERE).unwrap_or_default()),
        false => Ok(Vec::new()),
    });
    (key, state)
}

/// Whether `server`, on this computer or the person's own, runs, and the
/// models it says it has, in at most `within`. Token Manager says instead
/// which accounts it has.
fn runs(server: &Server, key: Option<String>, within: Duration) -> Result<Vec<String>, Trouble> {
    let http: ureq::Agent = ureq::Agent::config_builder().proxy(None).http_status_as_error(false).timeout_global(Some(within)).build().into();
    let ask = |url: String| -> Result<Value, Trouble> {
        let mut request = http.get(url);
        if let Some(key) = &key {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let mut reply = request.call().map_err(|e| Trouble::unreached(server, &e))?;
        Ok(reply.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
    };
    if server.name == "olo" {
        let root = server.base.trim_end_matches('/').trim_end_matches("/codex");
        let said = ask(format!("{root}/pool/status"))?;
        let theirs = said["accounts"].as_array().into_iter().flatten().filter(|a| a["provider"].as_str().is_some_and(|p| p.eq_ignore_ascii_case("codex")));
        let ready = theirs.filter(|a| a["enabled"] != Value::Bool(false) && a["signed_out"].is_null()).count();
        return if ready > 0 { Ok(Vec::new()) } else { Err(Trouble::new(What::NoAccount, &server.title, "")) };
    }
    let said = ask(server.under("models"))?;
    Ok(said["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(str::to_owned)).collect())
}

/// `mike providers add NAME`: keeps the key, and for one of the person's own
/// the address, that `new` (JSON, or the key alone) gives.
pub fn add(name: &str, new: &str) -> Result<(), String> {
    let new: New = match new.trim() {
        // (What serde says of JSON it can't read may quote it, a key too.)
        json if json.starts_with('{') => serde_json::from_str(json).map_err(|_| "what to add is JSON, with a key, a url, or both")?,
        key => New { key: key.into(), ..New::default() },
    };
    let (name, key, url) = (name.trim(), new.key.trim(), new.url.trim());
    settings::provider_name(name)?;
    let s = Settings::load();
    let known = providers::known(name);
    if let Some(k) = known.filter(|_| !url.is_empty()) {
        return Err(format!("{} has its address; give another one a name of its own", k.title));
    }
    if let Some(k) = known.filter(|k| k.name != "claude" && Server::known(k.name).is_some_and(|s| !s.needs_key)) {
        return Err(format!("{} needs no key", k.title));
    }
    if key.is_empty() && url.is_empty() {
        return Err("there is no key in what was given".into());
    }
    if key.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err("a key is one word, without spaces".into());
    }
    if let (Some(k), Some(whose)) = (known, providers::whose(key))
        && k.name != whose.name
    {
        return Err(format!("this looks like a key for {}, not for {}", whose.title, k.title));
    }
    // Where the key goes: where Mike looks for it.
    let file = if name == "claude" {
        claude::key_file()
    } else {
        let server = Server::named(&s, name);
        if known.is_none() && url.is_empty() {
            server.as_ref().map_err(|t| t.why().to_owned())?;
        }
        if let Some(Ok(given)) = s.providers.get(name)
            && let (Some(file), false) = (&given.key_file, key.is_empty())
        {
            return Err(format!("the settings say its key is in {}; change it there", file.display()));
        }
        let base = if url.is_empty() { server.map(|s| s.base).unwrap_or_default() } else { url.to_owned() };
        if !key.is_empty() && !providers::may_have_a_key(&base) {
            return Err(format!("{base} isn't an https address, so Mike sends it no key"));
        }
        providers::key_file(name)
    };
    let text = if url.is_empty() { None } else { Some(with(&tables::text()?, name, url, new.free)?) };
    if !key.is_empty() {
        keep(&file, key).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    match text {
        // (Not left behind for an address that isn't there.)
        Some(text) => tables::write(&text).inspect_err(|_| drop(std::fs::remove_file(&file))),
        None => Ok(()),
    }
}

/// Writes `key` to `file`, for the person's eyes alone.
pub(crate) fn keep(file: &Path, key: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    // (One that others could read would keep its permissions.)
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    settings::put(file, &format!("{key}\n"))
}

/// `mike providers remove NAME`: forgets its key, and one of the person's own
/// whole. The choice stays: Mike says then that it can't ask it, rather than
/// ask another.
pub fn remove(name: &str) -> Result<(), String> {
    let s = Settings::load();
    let own = providers::known(name).is_none();
    if own && !s.providers.contains_key(name) {
        return Err(format!("the settings have no provider called {name}"));
    }
    let text = if own { Some(without(&tables::text()?, name)?) } else { None };
    // Only the file Mike keeps keys in: one the settings name is the person's.
    let kept: Option<PathBuf> = if name == "claude" { Some(claude::key_file()) } else { settings::provider_name(name).ok().map(|()| providers::key_file(name)) };
    if let Some(text) = &text {
        tables::write(text)?;
    }
    match kept.as_ref().map(|f| (f, std::fs::remove_file(f))) {
        None | Some((_, Ok(()))) => Ok(()),
        Some((_, Err(e))) if e.kind() == io::ErrorKind::NotFound && text.is_some() => Ok(()),
        Some((_, Err(e))) if e.kind() == io::ErrorKind::NotFound => Err(match state(&s, name).0 {
            Some("environment") => "its key is in the environment, where Mike can't take it away".into(),
            Some("sign-in") => "Mike has no key for it but your sign-in: `ant auth logout` ends that".into(),
            Some(_) => "its key is in a file the settings name, which is yours to remove".into(),
            None => "there is no key for it".into(),
        }),
        Some((f, Err(e))) => Err(format!("{}: {e}", f.display())),
    }
}

/// `text` with the person's own provider `name` at its end.
fn with(text: &str, name: &str, url: &str, free: bool) -> Result<String, String> {
    settings::url(url)?;
    let was = tables::read(text);
    if was.providers.contains_key(name) || !tables::of(text, &["providers", name]).is_empty() {
        return Err(format!("there is a provider called {name} already"));
    }
    let free = if free { "free = true\n" } else { "" };
    let new = tables::added(text, &format!("[providers.{name}]\nurl = {}\n{free}", settings::quote(url)));
    let mut is = tables::read(&new);
    let there = is.providers.remove(name).is_some_and(|g| g.is_ok());
    if there && tables::same(&is, &was) { Ok(new) } else { Err(format!("{name} can't be added to this settings file for you; add it by hand")) }
}

/// `text` without the person's own provider `name`.
fn without(text: &str, name: &str) -> Result<String, String> {
    let new = tables::without(text, &tables::of(text, &["providers", name]));
    let (is, mut was) = (tables::read(&new), tables::read(text));
    was.providers.remove(name);
    // (That it is chosen and isn't there any more is a problem of its own.)
    let same = is.providers == was.providers && is.clone().json() == was.clone().json() && is.mcp == was.mcp && is.prices == was.prices;
    if same { Ok(new) } else { Err(format!("{name} can't be taken out of this settings file for you; do it by hand")) }
}

/// What came of trying a provider, as the window tells it.
#[derive(Debug, Default, Serialize)]
struct Tried {
    model: String,
    /// It chose what was asked for, with one of Mike's tools.
    right: bool,
    /// What it chose (“Font ▸ Bold”), or said instead.
    did: String,
    ms: u64,
    cost: f64,
    /// Nothing is paid for a call there.
    free: bool,
    trouble: Option<What>,
    problem: Option<String>,
}

/// What a provider is asked when it is tried, on a made-up screen.
const TRY: &str = "Make this bold.";

/// `mike providers try NAME`: [`check`] with a key that isn't kept, before it
/// is added.
pub fn try_key(name: &str, key: &str) -> Result<String, String> {
    let key = key.trim();
    let var = providers::known(name).and_then(|k| k.var).ok_or_else(|| format!("{name} has no key to try"))?;
    if key.is_empty() || key.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err("a key is one word, without spaces".into());
    }
    // SAFETY: this program does nothing but this, and nothing else runs yet
    // that reads the environment.
    unsafe { std::env::set_var(var, key) };
    check(name, None)
}

/// `mike providers check NAME [MODEL]`: has it do [`TRY`] on a screen that
/// isn't the person's, with nothing done. A real call, which costs what one
/// does and is counted as one.
pub fn check(name: &str, model: Option<&str>) -> Result<String, String> {
    let s = settings::get();
    let provider = providers::named(s, name).map_err(|t| t.whole())?;
    // With the model it would be asked with, unless another is named.
    let model = model.map_or_else(|| providers::asking(s, name, false, claude::has_credential()).map(|(_, model)| model), |m| Ok(m.to_owned()));
    let mut ledger = Ledger::open(s);
    let over = match cost::check(&s.budget, &ledger.spent(journal::now())) {
        refused @ Check::Refuse(_) => Err(Trouble::from(refused.to_string())),
        _ => Ok(()),
    };
    let server = if let Provider::Responses(server) = &provider { Some(server.clone()) } else { None };
    let free = server.as_ref().is_some_and(|s| s.free);
    let ctx = made_up()?;
    let tried = match over.and(model.clone()).and_then(|model| Brain::new(s, provider, model).first_call(TRY, &ctx, false)) {
        Ok(first) => {
            let (mut entry, model) = (Entry { kind: journal::Kind::Tried, path: "model".into(), ..Entry::default() }, model.clone().unwrap_or_default());
            (entry.model, entry.who) = (Some(model.clone()), Some(name.to_owned()));
            entry.calls = vec![ModelCall { model: model.clone(), ms: first.ms, usage: first.usage, cost: first.cost, free, ..ModelCall::default() }];
            journal::add(entry);
            if let Some(t) = first.broke {
                return Ok(serde_json::to_string(&Tried { model, ms: first.ms, cost: first.cost, free, trouble: Some(t.what), problem: Some(t.whole()), ..Tried::default() }).unwrap_or_default());
            }
            // (This one call fits. A command of a few steps wouldn't.)
            if let Some(Trouble { what, .. }) = short_of_room(server.as_ref(), &model) {
                let why = format!("it has less than {} tokens of context", providers::ROOM);
                return Ok(serde_json::to_string(&Tried { model, ms: first.ms, cost: first.cost, free, trouble: Some(what), problem: Some(why), ..Tried::default() }).unwrap_or_default());
            }
            let (right, did) = match &first.call {
                Some(Ok(ToolCall::Act(action))) => (is_bold(action, &ctx), chose(action, &ctx)),
                Some(Ok(_)) => (false, String::new()),
                Some(Err(e)) => (false, e.clone()),
                None => (false, first.text.clone()),
            };
            Tried { model, right, did, ms: first.ms, cost: first.cost, free, ..Tried::default() }
        }
        Err(t) => Tried { model: model.unwrap_or_default(), free, trouble: Some(t.what), problem: Some(t.whole()), ..Tried::default() },
    };
    Ok(serde_json::to_string(&tried).unwrap_or_default())
}

/// Whether Ollama runs `model` with too little room for a command of
/// several steps. It says how much once the model is loaded.
fn short_of_room(server: Option<&Server>, model: &str) -> Option<Trouble> {
    let server = server.filter(|s| s.name == "ollama")?;
    let root = server.base.trim_end_matches('/').trim_end_matches("/v1");
    let said: Value = serde_json::from_str(&crate::responses::agent(server).get(format!("{root}/api/ps")).config().timeout_global(Some(HERE)).build().call().ok()?.body_mut().read_to_string().ok()?).ok()?;
    let named = |m: &&Value| ["name", "model"].iter().any(|k| m[k].as_str().is_some_and(|n| n == model || n.strip_suffix(":latest") == Some(model)));
    let room = said["models"].as_array()?.iter().find(named)?["context_length"].as_u64()?;
    (room < providers::ROOM).then(|| Trouble::new(What::Room, &server.title, format!("{room} tokens")))
}

/// The menu command `action` chooses on `ctx`, if it is one.
fn command<'a>(action: &Action, ctx: &'a Context) -> Option<&'a crate::screen::MenuEntry> {
    ctx.menus.entries.iter().find(|e| match action {
        Action::Invoke { command, .. } => e.command == *command,
        _ => false,
    })
}

/// Whether `action` makes text bold, by the menu or its keys.
fn is_bold(action: &Action, ctx: &Context) -> bool {
    command(action, ctx).is_some_and(|e| e.command == "bold") || matches!(action, Action::Key { chords } if matches!(&chords[..], [one] if one.eq_ignore_ascii_case("cmd+b")))
}

/// What `action` does, as a person sees it: “Font ▸ Bold”.
fn chose(action: &Action, ctx: &Context) -> String {
    command(action, ctx).map_or_else(|| action.describe(), |e| e.path.iter().chain([&e.label]).cloned().collect::<Vec<_>>().join(" ▸ "))
}

/// The screen a provider is tried on: a made-up letter in StyledEdit, the
/// one `mike eval` measures with.
fn made_up() -> Result<Context, String> {
    Context::from_texts(
        include_str!("../tests/fixtures/windows-all.json"),
        include_str!("../tests/fixtures/tree-styled-edit.json"),
        include_str!("../tests/fixtures/menus-styled-edit.json"),
        Vec::new(),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const FILE: &str = "# Mine.\n[models]\nprovider = \"openai\" # as at work\n\n[mcp.servers.wiki]\nurl = \"http://127.0.0.1:1/mcp\"\n";

    /// One added is at the end and the rest is as it was; taken away again,
    /// the file is what it was, also when it is the one Mike asks.
    #[test]
    fn a_provider_is_added_and_taken_away_and_the_rest_stays() {
        let new = with(FILE, "desk", "http://10.0.0.2:8080/v1", true).unwrap();
        assert_eq!(new, format!("{FILE}\n[providers.desk]\nurl = \"http://10.0.0.2:8080/v1\"\nfree = true\n"));
        assert_eq!(without(&new, "desk").unwrap(), FILE);
        assert!(with(&new, "desk", "http://10.0.0.3", false).unwrap_err().contains("already"));
        assert!(with(FILE, "desk", "10.0.0.2:8080", false).unwrap_err().contains("http"));
        let chosen = new.replace("\"openai\"", "\"desk\"");
        assert_eq!(without(&chosen, "desk").unwrap(), FILE.replace("\"openai\"", "\"desk\""));
        assert!(without("providers.desk.url = \"http://10.0.0.2\"\n", "desk").unwrap_err().contains("by hand"));
    }

    /// Nothing secret is in the list, and one that can't be used says why.
    #[test]
    fn lists_every_provider() {
        let s = tables::read(
            "[models]\nprovider = \"desk\"\noperator = \"mine\"\nworker_provider = \"claude\"\n[providers.desk]\nurl = \"http://me:hunter2@127.0.0.2:9/v1?key=0123456789\"\n[providers.old]\nfree = true\n",
        );
        // (Token Manager and Ollama may run here or not.)
        let all = listed(&s);
        assert_eq!(
            all.iter().map(|l| (l.name.as_str(), l.own, l.commands.as_deref(), l.jobs.as_deref())).collect::<Vec<_>>(),
            [
                ("claude", false, None, Some("claude-sonnet-5-6")),
                ("openai", false, None, None),
                ("openrouter", false, None, None),
                ("olo", false, None, None),
                ("ollama", false, None, None),
                ("desk", true, Some("mine"), None),
                ("old", true, None, None),
            ]
        );
        assert_eq!((all[5].place.as_str(), all[5].trouble), ("http://127.0.0.2:9/v1", None));
        assert!(all[6].trouble == Some(What::Nobody) && all[6].problem.as_ref().unwrap().contains("url"), "{:?}", all[6]);
        let told = serde_json::to_string(&all).unwrap();
        assert!(!told.contains("hunter2") && !told.contains("0123456789"), "{told}");
        // One the settings name by its address alone is there while it is asked.
        let all = listed(&tables::read("[models]\noperator = \"mine\"\nresponses_url = \"http://127.0.0.2:9\"\n"));
        assert_eq!(all.last().map(|l| (l.called.as_str(), l.own, l.commands.as_deref())), Some(("127.0.0.2:9", false, Some("mine"))));
    }

    /// Token Manager says which accounts it has, others which models.
    #[test]
    fn a_server_here_says_whether_it_can_be_asked() {
        use crate::brain::tests::server;
        let account = |provider: &str, enabled: bool, out: Value| json!({"provider": provider, "enabled": enabled, "signed_out": out, "email": "me@example.com"});
        let accounts = |all: &[Value]| (200, json!({"accounts": all}).to_string());
        let (base, _) = server(vec![
            accounts(&[account("Claude", true, Value::Null), account("Codex", true, Value::Null)]),
            accounts(&[account("claude", true, Value::Null), account("codex", false, Value::Null), account("codex", true, json!("yesterday"))]),
            (200, json!({"object": "list", "data": [{"id": "qwen3:8b"}, {"id": "gemma4"}]}).to_string()),
        ]);
        let olo = Server { base: format!("{base}/codex"), ..Server::known("olo").unwrap() };
        assert_eq!(runs(&olo, None, HERE), Ok(Vec::new()));
        assert_eq!(runs(&olo, None, HERE).unwrap_err().what, What::NoAccount);
        assert_eq!(runs(&Server::at(&base), None, HERE).unwrap(), ["qwen3:8b", "gemma4"]);
        let gone = Server { base: "http://127.0.0.1:9".into(), ..Server::known("ollama").unwrap() };
        assert_eq!(runs(&gone, None, HERE).unwrap_err().to_string(), "Ollama isn't running on this computer.");
    }

    #[test]
    fn knows_whose_a_key_is_and_what_was_chosen() {
        let whose = |key| providers::whose(key).map(|k| k.name);
        assert_eq!((whose("sk-ant-api03-x"), whose("sk-or-v1-x"), whose("sk-proj-x"), whose("abc")), (Some("claude"), Some("openrouter"), Some("openai"), None));
        assert_eq!(without_secrets("http://127.0.0.1:17891/codex"), "http://127.0.0.1:17891/codex");
        let ctx = made_up().unwrap();
        let bold = Action::Invoke { command: "bold".into(), window: None };
        assert!(is_bold(&bold, &ctx) && is_bold(&Action::Key { chords: vec!["Cmd+B".into()] }, &ctx));
        assert!(!is_bold(&Action::Invoke { command: "italic".into(), window: None }, &ctx) && !is_bold(&Action::Key { chords: vec!["Cmd+A".into(), "Cmd+B".into()] }, &ctx));
        assert_eq!((chose(&bold, &ctx).as_str(), chose(&Action::Focus { window: 3 }, &ctx).as_str()), ("Font ▸ Bold", "switch to window 3"));
    }
}
