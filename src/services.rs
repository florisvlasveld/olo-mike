//! The person's MCP servers as Mike Settings ▸ Services shows them: which
//! there are, adding one, taking one away, what the person notes about one,
//! and whether each answers. The window asks for these through `mike mcp
//! json|add|remove|notes|check`.
//!
//! They stay in the settings file (`[mcp.servers.NAME]`), and what the person
//! wrote there is left as it is ([`crate::tables`]). A token given in the window goes in a file of its own
//! that only the person can read, never in the settings.

use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};

use mike_mcp::{FailureKind, Mcp, ServerConfig};
use serde::{Deserialize, Serialize};

use crate::settings::{self, Settings};
use crate::tables::{self, headers, read, text, write};

/// The longest name a service may have: it begins the name of each of its
/// tools, which are 64 characters at most.
const LONGEST: usize = 32;

/// The most characters the notes about a service may have: every step of a
/// job reads them.
const MOST_NOTES: usize = mike_mcp::MAX_INSTRUCTIONS_CHARS;

/// A server to add, as the window gives it. On stdin, not in the command
/// line: an address can hold a key, and other programs can read those.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct New {
    pub url: String,
    /// The program that is the server, with its arguments, as in a terminal.
    pub command: String,
    /// The token itself; Mike keeps it.
    pub token: String,
    /// A file that has the token already.
    pub token_file: String,
    /// The person signs in, in the browser.
    pub oauth: bool,
}

/// A server as the window lists it.
#[derive(Debug, PartialEq, Serialize)]
struct Listed {
    name: String,
    /// Its address without what may be secret in it, or its program.
    place: String,
    oauth: bool,
    /// What the person says of it.
    notes: String,
    /// Why Mike leaves it out: what is wrong with its table in the file.
    problem: Option<String>,
}

/// Whether a server answers, as the window tells it.
#[derive(Debug, Default, Serialize)]
struct Checked {
    tools: usize,
    /// What kind of trouble there is, for the window's own words, and why.
    trouble: Option<FailureKind>,
    problem: Option<String>,
}

/// `mike mcp json`: every server in the settings, without connecting to any.
pub fn json() -> String {
    let text = std::fs::read_to_string(settings::file()).unwrap_or_default();
    serde_json::to_string(&listed(&text)).unwrap_or_default()
}

fn listed(text: &str) -> Vec<Listed> {
    let s = read(text);
    let mut all: Vec<Listed> = s.mcp.iter().map(|(name, c)| Listed { name: name.clone(), place: c.place(), oauth: c.oauth, notes: c.notes.clone().unwrap_or_default(), problem: None }).collect();
    for (_, name) in servers(text) {
        if all.iter().any(|l| l.name == name) {
            continue;
        }
        let setting = format!("mcp.servers.{name}");
        let why = s.problems.iter().find(|p| p.setting.strip_prefix(&setting).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')));
        all.push(Listed { problem: Some(why.map_or("its settings can't be read".into(), ToString::to_string)), name, place: String::new(), oauth: false, notes: String::new() });
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// `mike mcp check NAME`: connects to one server and says what came of it.
pub async fn check(name: &str) -> Result<String, String> {
    let s = Settings::load();
    let config = s.mcp.get(name).ok_or_else(|| format!("the settings have no service called {name}"))?;
    let mcp = Mcp::connect(&[(name.to_owned(), config.clone())]).await;
    let checked = match mcp.failures().first() {
        Some(f) => Checked { trouble: Some(f.kind), problem: Some(f.reason.clone()), ..Checked::default() },
        None => Checked { tools: mcp.tools().len(), ..Checked::default() },
    };
    mcp.close().await;
    Ok(serde_json::to_string(&checked).unwrap_or_default())
}

/// `mike mcp add NAME`: adds the server that `new` (JSON) describes.
pub fn add(name: &str, new: &str) -> Result<(), String> {
    // (What serde says of JSON it can't read may quote it, a token too.)
    let new: New = serde_json::from_str(new).map_err(|_| "a service to add is JSON, with a url or a command")?;
    let name = name.trim();
    named(name)?;
    let token = Some(new.token.trim()).filter(|t| !t.is_empty());
    if token.is_some_and(|t| t.contains(|c: char| c.is_whitespace() || c.is_control())) {
        return Err("a token is one word, without spaces".into());
    }
    let kept = token_file(name);
    let mut words = split(&new.command)?.into_iter();
    let given = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    let config = ServerConfig {
        url: given(&new.url),
        command: words.next(),
        args: words.collect(),
        token_file: if token.is_some() { Some(under_home(&kept)) } else { given(&new.token_file).map(PathBuf::from) },
        oauth: new.oauth,
        ..ServerConfig::default()
    };
    config.check()?;
    let text = text()?;
    let text = with(&text, name, &config)?;
    if let Some(token) = token {
        let told = |e: io::Error| format!("{}: {e}", kept.display());
        if let Some(dir) = kept.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(told)?;
        }
        // (One left by a service that was taken out by hand.)
        let _ = std::fs::remove_file(&kept);
        settings::put(&kept, &format!("{token}\n")).map_err(told)?;
    }
    write(&text).inspect_err(|_| {
        if token.is_some() {
            let _ = std::fs::remove_file(&kept);
        }
    })
}

/// `mike mcp notes NAME`: keeps `notes`, what the person says of the server, in
/// its settings; without any words, those there are go.
pub fn note(name: &str, notes: &str) -> Result<(), String> {
    write(&noted(&text()?, name, notes)?)
}

/// `mike mcp remove NAME`: takes the server out of the settings, and what
/// Mike kept to get in with it: its sign-in, and a token given in the window.
pub fn remove(name: &str) -> Result<(), String> {
    write(&without(&text()?, name)?)?;
    let told = |what: &Path, e: io::Error| format!("{name} is out of the settings, but {} is still there: {e}", what.display());
    // (Only a name Mike gave out itself says which file is that service's.)
    if named(name).is_ok() {
        let kept = token_file(name);
        match std::fs::remove_file(&kept) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(told(&kept, e)),
            _ => {}
        }
    }
    mike_mcp::forget(name, &mike_mcp::Options::default()).map_err(|(file, e)| told(&file, e))
}

/// Where the token of service `name` is kept when it was given in the window.
fn token_file(name: &str) -> PathBuf {
    settings::dir().join("tokens").join(name)
}

/// `path` as a person writes it, `~/…` when it is in their home folder.
fn under_home(path: &Path) -> PathBuf {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty());
    match home.and_then(|h| path.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rest) => Path::new("~").join(rest),
        None => path.to_owned(),
    }
}

/// Whether a service can be called `name`: it begins its tools' names, which
/// Anthropic's API takes in these characters only, with `__` after it.
fn named(name: &str) -> Result<(), String> {
    let fits = name.len() <= LONGEST && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') && !name.contains("__") && !name.ends_with('_');
    if fits { Ok(()) } else { Err(format!("a service's name is letters, digits, - and _, {LONGEST} at most, such as notes")) }
}

/// The words of a command as a shell would take them: quotes keep what is
/// between them together, and a backslash the character after it.
fn split(command: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = command.trim().chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None | Some('"'), '\\') => word.get_or_insert_default().push(chars.next().ok_or("the command ends in a backslash")?),
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err("a quote in the command isn't closed".into());
    }
    words.extend(word);
    Ok(words)
}

/// The tables of servers in `text`: the line each header is on, from 0, and
/// the server's name. A server with a table of its own under it
/// (`[mcp.servers.notes.env]`) is there for each.
fn servers(text: &str) -> Vec<(usize, String)> {
    headers(text)
        .into_iter()
        .filter_map(|(line, path)| match path.as_slice() {
            [mcp, servers, name, ..] if mcp == "mcp" && servers == "servers" => Some((line, name.clone())),
            _ => None,
        })
        .collect()
}

/// `text` with server `name` at its end.
fn with(text: &str, name: &str, config: &ServerConfig) -> Result<String, String> {
    let was = read(text);
    if was.mcp.contains_key(name) || servers(text).iter().any(|(_, n)| n == name) {
        return Err(format!("there is a service called {name} already"));
    }
    let q = settings::quote;
    let mut table = format!("[mcp.servers.{name}]\n");
    let mut line = |key: &str, value: String| table.push_str(&format!("{key} = {value}\n"));
    if let Some(url) = &config.url {
        line("url", q(url));
    }
    if let Some(command) = &config.command {
        line("command", q(command));
    }
    if !config.args.is_empty() {
        line("args", format!("[{}]", config.args.iter().map(|a| q(a)).collect::<Vec<_>>().join(", ")));
    }
    if let Some(file) = &config.token_file {
        line("token_file", q(&file.to_string_lossy()));
    }
    if config.oauth {
        line("oauth", "true".into());
    }
    let new = tables::added(text, &table);
    let mut is = read(&new);
    let stayed = is.mcp.remove(name).as_ref() == Some(config) && tables::same(&is, &was);
    if stayed { Ok(new) } else { Err(format!("{name} can't be added to this settings file for you; add it by hand")) }
}

/// `text` with `notes` about server `name`.
fn noted(text: &str, name: &str, notes: &str) -> Result<String, String> {
    let notes = Some(notes.trim()).filter(|n| !n.is_empty());
    if notes.is_some_and(|n| n.chars().count() > MOST_NOTES) {
        return Err(format!("the notes about a service can be {MOST_NOTES} characters at most"));
    }
    let mut want = read(text);
    let Some(config) = want.mcp.get_mut(name) else {
        return Err(if servers(text).iter().any(|(_, n)| n == name) { format!("something else is wrong with {name} in the settings; put that right first") } else { format!("the settings have no service called {name}") });
    };
    config.notes = notes.map(str::to_owned);
    let new = tables::put(text, &["mcp", "servers", name], "notes", notes.map(settings::quote).as_deref());
    new.filter(|new| tables::same(&read(new), &want)).ok_or_else(|| format!("the notes about {name} can't be put in this settings file for you; do it by hand"))
}

/// `text` without server `name`. A comment above its table, or between it and
/// the next one, stays.
fn without(text: &str, name: &str) -> Result<String, String> {
    let was = read(text);
    let theirs: Vec<usize> = servers(text).into_iter().filter(|(_, n)| n == name).map(|(line, _)| line).collect();
    if theirs.is_empty() && !was.mcp.contains_key(name) {
        return Err(format!("the settings have no service called {name}"));
    }
    let new = tables::without(text, &theirs);
    let (is, mut left) = (read(&new), was);
    left.mcp.remove(name);
    let gone = servers(&new).iter().all(|(_, n)| n != name);
    if gone && tables::same(&is, &left) {
        Ok(new)
    } else {
        Err(format!("{name} can't be taken out of this settings file for you; do it by hand"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# Mine.\n[listen]\nname = \"Robin\" # as at home\n\n# The graph.\n[mcp.servers.wiki]\nurl = \"http://127.0.0.1:1/mcp\"\nrefuse = [\n  \"wipe\",\n]\n\n# What it may cost.\n[budget]\nday = 1.0\n\n[mcp.servers.notes]\ncommand = \"notes-mcp\"\n[mcp.servers.notes.env]\nNOTES_HOME = \"/home/robin/notes\"\n";

    fn web(url: &str) -> ServerConfig {
        ServerConfig { url: Some(url.into()), ..ServerConfig::default() }
    }

    /// One added is at the end and the rest is as it was, letter for letter;
    /// taken away again, the file is what it was.
    #[test]
    fn a_service_is_added_and_taken_away_and_the_rest_stays() {
        let config = ServerConfig { token_file: Some("~/a \"b\"".into()), ..web("https://example.com/mcp?x=1") };
        let new = with(FILE, "tasks", &config).unwrap();
        assert!(new.starts_with(FILE), "{new}");
        assert!(new.ends_with("\n\n[mcp.servers.tasks]\nurl = \"https://example.com/mcp?x=1\"\ntoken_file = \"~/a \\\"b\\\"\"\n"), "{new}");
        assert_eq!(read(&new).mcp["tasks"], config);
        assert_eq!(without(&new, "tasks").unwrap(), FILE);

        let program = ServerConfig { command: Some("npx".into()), args: vec!["-y".into(), "a b".into()], ..ServerConfig::default() };
        assert_eq!(with("", "files", &program).unwrap(), "[mcp.servers.files]\ncommand = \"npx\"\nargs = [\"-y\", \"a b\"]\n");
        assert_eq!(without("[mcp.servers.files]\ncommand = \"npx\"\n", "files").unwrap(), "");
        assert!(with(FILE, "wiki", &config).unwrap_err().contains("already"));
    }

    /// Notes are the last of the server's own lines, are replaced where they
    /// are, in one line or more, and leave the file as it was when they go.
    #[test]
    fn the_person_says_what_a_service_is_for() {
        let new = noted(FILE, "wiki", " Dates are \"day first\".\nMy calendar is in here. ").unwrap();
        assert!(new.contains("  \"wipe\",\n]\nnotes = \"Dates are \\\"day first\\\".\\nMy calendar is in here.\"\n\n# What it may cost.\n"), "{new}");
        assert_eq!(read(&new).mcp["wiki"].notes.as_deref(), Some("Dates are \"day first\".\nMy calendar is in here."));
        assert_eq!(noted(&new, "wiki", "").unwrap(), FILE);
        assert_eq!(noted(FILE, "wiki", " ").unwrap(), FILE);
        // Over its own table and not in the one under it.
        let new = noted(FILE, "notes", "From school.").unwrap();
        assert!(new.contains("command = \"notes-mcp\"\nnotes = \"From school.\"\n[mcp.servers.notes.env]\n"), "{new}");
        assert_eq!(noted(&new, "notes", "Ours.").unwrap(), new.replace("From school.", "Ours."));
        let long = "[mcp.servers.a]\nnotes = \"\"\"\nOne.\nTwo.\"\"\" # as I see it\ncommand = \"a\"\n";
        assert_eq!(noted(long, "a", "Three.").unwrap(), "[mcp.servers.a]\nnotes = \"Three.\" # as I see it\ncommand = \"a\"\n");
        assert_eq!(noted(long, "a", "").unwrap(), "[mcp.servers.a]\ncommand = \"a\"\n");
        assert!(noted(FILE, "tasks", "Mine.").unwrap_err().contains("no service"));
        assert!(noted(FILE, "wiki", &"a".repeat(4001)).unwrap_err().contains("4000"));
        assert!(noted("mcp.servers.a.command = \"a\"\n", "a", "Mine.").unwrap_err().contains("by hand"));
        assert!(noted("[mcp.servers.a]\ncomand = \"a\"\n", "a", "Mine.").unwrap_err().contains("right first"));
    }

    /// The person's comments stay, those over the next table too, and a table
    /// under the server's goes along with it.
    #[test]
    fn taking_one_away_leaves_the_persons_words() {
        let new = without(FILE, "wiki").unwrap();
        assert!(new.contains("# as at home\n\n# The graph.\n\n# What it may cost.\n[budget]\nday = 1.0\n"), "{new}");
        assert_eq!(read(&new).mcp.keys().collect::<Vec<_>>(), ["notes"]);
        let new = without(FILE, "notes").unwrap();
        assert!(new.ends_with("[budget]\nday = 1.0\n") && !new.contains("NOTES_HOME"), "{new}");
        assert!(without(FILE, "tasks").unwrap_err().contains("no service"));
        // Quotes and spaces round a name, and one that begins as another does.
        let new = without("[ mcp . servers . \"my notes\" ] # here\nurl = \"http://127.0.0.1:1/\"\n[mcp.servers.my]\nurl = \"http://127.0.0.1:2/\"\n", "my notes").unwrap();
        assert_eq!(new, "[mcp.servers.my]\nurl = \"http://127.0.0.1:2/\"\n");
    }

    /// What Mike can't change without a doubt is left to the person.
    #[test]
    fn a_file_written_another_way_is_left_alone() {
        for file in ["[mcp]\nservers = { wiki = { url = \"http://127.0.0.1:1/\" } }\n", "mcp.servers.wiki.url = \"http://127.0.0.1:1/\"\n"] {
            assert_eq!(read(file).mcp.len(), 1, "{file}");
            assert!(without(file, "wiki").unwrap_err().contains("by hand"), "{file}");
        }
        assert!(with("[mcp]\nservers = { wiki = { url = \"http://127.0.0.1:1/\" } }\n", "tasks", &web("https://example.com/")).unwrap_err().contains("by hand"));
    }

    /// One that Mike leaves out is listed with why, can be taken away, and
    /// nothing secret is in the list.
    #[test]
    fn lists_every_service_the_file_has() {
        let file = "[mcp.servers.wiki]\nurl = \"http://me:hunter2@127.0.0.1:1/mcp?key=0123456789\"\nrefuze = [\"wipe\"]\n[mcp.servers.tasks]\nurl = \"https://me:hunter2@example.com/mcp?key=0123456789\"\noauth = true\n[mcp.servers.files]\ncommand = \"files-mcp\"\nargs = [\"--token\", \"0123456789\"]\n";
        let all = listed(file);
        assert_eq!(all.iter().map(|l| (l.name.as_str(), l.oauth, l.problem.is_some())).collect::<Vec<_>>(), [("files", false, false), ("tasks", true, false), ("wiki", false, true)]);
        assert_eq!(all[0].place, "files-mcp");
        assert_eq!(all[1].place, "example.com");
        assert!(all[2].problem.as_ref().unwrap().contains("refuse?"), "{:?}", all[2]);
        let told = serde_json::to_string(&all).unwrap();
        assert!(!told.contains("hunter2") && !told.contains("0123456789"), "{told}");
        assert_eq!(listed(&without(file, "wiki").unwrap()).len(), 2);
    }

    #[test]
    fn names_and_commands_as_a_person_gives_them() {
        for good in ["wiki", "my-notes", "fabric_iq", "7"] {
            assert!(named(good).is_ok(), "{good}");
        }
        for wrong in ["", "my notes", "a__b", "a_", "-a", "../a", "a.b", "é", "a123456789012345678901234567890123"] {
            assert!(named(wrong).is_err(), "{wrong}");
        }
        assert_eq!(split(" npx -y 'a b' \"c \\\" d\" e\\ f '' ").unwrap(), ["npx", "-y", "a b", "c \" d", "e f", ""]);
        assert!(split("").unwrap().is_empty());
        assert!(split("say 'hi").is_err() && split("say \\").is_err());
    }
}
