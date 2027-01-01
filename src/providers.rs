//! Who Mike can ask, and who the settings say it does ([`operator`] for
//! commands, [`worker`] for jobs). Claude has an API and keys of its own
//! ([`crate::claude`]); the others speak OpenAI's Responses API, and a
//! [`Server`] says where one is, where its key comes from and whether a call
//! costs money.
//!
//! A key is read when it is needed and kept nowhere, so a [`Server`] can be
//! printed. It goes only over https or to this computer.

use std::path::PathBuf;

use crate::brain::Provider;
use crate::settings::{self, Settings, Source};
use crate::trouble::{Trouble, What};

/// Olo's Token Manager: its gateway for the Responses API. The person's
/// subscription answers there, so a call has no price.
pub const TOKEN_MANAGER: &str = "http://127.0.0.1:17891/codex";

/// A provider Mike knows without the settings saying anything of it.
pub(crate) struct Known {
    pub name: &'static str,
    /// As a list has it, and as a sentence does.
    pub listed: &'static str,
    pub title: &'static str,
    pub base: &'static str,
    /// The variable with its key; none where there is no key.
    pub var: Option<&'static str>,
    free: bool,
    /// The model it does commands with unless the settings name one.
    pub operator: Option<&'static str>,
    /// The same for jobs; none: it can't do those with Mike (yet).
    pub worker: Option<&'static str>,
    /// Where the person gets a key; none where there is no key.
    pub account: Option<Account>,
}

/// The person's account at a provider that is paid.
pub(crate) struct Account {
    /// How its keys begin.
    pub begins: &'static str,
    /// Its page for a new key.
    pub keys: &'static str,
    /// Who sends the bill, and the page to pay it or add credit.
    pub bills: &'static str,
    pub billing: &'static str,
}

/// OpenAI's usual model for commands, also asked at an address without a name.
/// GPT-6 Luna is faster and cheaper and missed too much (docs/MEASURED.md).
const TERRA: &str = "gpt-6.1-terra";

pub(crate) const KNOWN: [Known; 5] = [
    Known {
        name: "claude",
        listed: "Claude",
        title: "Claude",
        base: "https://api.anthropic.com",
        var: Some("ANTHROPIC_API_KEY"),
        free: false,
        operator: Some("claude-haiku-5-5"),
        worker: Some("claude-sonnet-5-6"),
        account: Some(Account { begins: "sk-ant-", keys: "https://platform.claude.com/settings/keys", bills: "Anthropic", billing: "https://platform.claude.com/settings/billing" }),
    },
    Known {
        name: "openai",
        listed: "OpenAI",
        title: "OpenAI",
        base: "https://api.openai.com",
        var: Some("OPENAI_API_KEY"),
        free: false,
        operator: Some(TERRA),
        worker: Some(TERRA),
        account: Some(Account { begins: "sk-", keys: "https://platform.openai.com/api-keys", bills: "OpenAI", billing: "https://platform.openai.com/settings/organization/billing/overview" }),
    },
    Known {
        name: "openrouter",
        listed: "OpenRouter",
        title: "OpenRouter",
        base: "https://openrouter.ai/api",
        var: Some("OPENROUTER_API_KEY"),
        free: false,
        operator: Some("anthropic/claude-haiku-5.5"),
        worker: None,
        account: Some(Account { begins: "sk-or-", keys: "https://openrouter.ai/settings/keys", bills: "OpenRouter", billing: "https://openrouter.ai/settings/credits" }),
    },
    Known { name: "olo", listed: "ChatGPT, in Token Manager", title: "ChatGPT", base: TOKEN_MANAGER, var: None, free: true, operator: Some(TERRA), worker: None, account: None },
    Known { name: "ollama", listed: "Ollama, on this computer", title: "Ollama", base: "http://127.0.0.1:11434", var: None, free: true, operator: None, worker: None, account: None },
];

pub(crate) fn known(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.name == name)
}

/// Whose key this is, by how it begins.
pub(crate) fn whose(key: &str) -> Option<&'static Known> {
    let begins = |k: &Known| k.account.as_ref().map(|a| a.begins).filter(|b| key.starts_with(b)).map(str::len);
    KNOWN.iter().filter(|k| begins(k).is_some()).max_by_key(|k| begins(k))
}

/// What `[providers.NAME]` in the settings says: for one Mike knows only what
/// differs, for one of the person's own at least the address.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Given {
    pub url: Option<String>,
    pub key_file: Option<PathBuf>,
    /// Nothing is paid for each call.
    pub free: Option<bool>,
}

/// A server of the Responses API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// As the settings and `mike eval` name it.
    pub name: String,
    /// As Mike calls it in a sentence.
    pub title: String,
    /// Its address, up to `/v1/responses`.
    pub base: String,
    /// The variable with its key, and the file when that isn't set.
    pub(crate) var: Option<&'static str>,
    pub(crate) file: Option<PathBuf>,
    /// It answers nobody without a key.
    pub(crate) needs_key: bool,
    /// Nothing is paid for each call.
    pub free: bool,
}

impl Server {
    /// The server Mike knows as `name`, whatever the settings say.
    pub fn known(name: &str) -> Option<Server> {
        let k = known(name).filter(|k| k.name != "claude")?;
        Some(Server { name: name.into(), title: k.title.into(), base: k.base.into(), var: k.var, file: k.var.map(|_| key_file(name)), needs_key: k.var.is_some(), free: k.free })
    }

    /// The server at `base`, with the key in `MIKE_MODEL_KEY` if there is one.
    pub fn at(base: &str) -> Server {
        let olo = (base.trim_end_matches('/') == TOKEN_MANAGER).then(|| Server::known("olo")).flatten();
        let title = base.parse::<ureq::http::Uri>().ok().and_then(|u| Some(format!("{}{}", u.host()?, u.port().map(|p| format!(":{p}")).unwrap_or_default())));
        let server = olo.unwrap_or_else(|| Server { name: base.into(), title: title.unwrap_or_else(|| base.into()), base: base.into(), var: None, file: None, needs_key: false, free: false });
        Server { var: Some("MIKE_MODEL_KEY"), ..server }
    }

    /// The server `s` calls `name`.
    pub fn named(s: &Settings, name: &str) -> Result<Server, Trouble> {
        let given = match s.providers.get(name) {
            Some(Err(why)) => return Err(Trouble::new(What::Nobody, name, why)),
            Some(Ok(given)) => Some(given),
            None => None,
        };
        let mut server = match (Server::known(name), given.and_then(|g| g.url.as_ref())) {
            (Some(known), _) => known,
            (None, Some(url)) => Server { name: name.into(), title: name.into(), base: url.clone(), var: None, file: Some(key_file(name)), needs_key: false, free: false },
            (None, None) => {
                let names = KNOWN.iter().map(|k| k.name.to_owned()).chain(s.providers.keys().cloned());
                return Err(Trouble::new(What::Nobody, name, format!("there is no provider called {name}{}", settings::suggest(name, names))));
            }
        };
        if let Some(given) = given {
            server.base = given.url.clone().unwrap_or(server.base);
            server.free = given.free.unwrap_or(server.free);
            if let Some(file) = &given.key_file {
                (server.file, server.needs_key) = (settings::path(&file.to_string_lossy()), true);
            }
        }
        Ok(server)
    }

    /// Where a request goes. People paste an address with `/v1` and without.
    pub fn url(&self) -> String {
        self.under("responses")
    }

    /// `what` in its API.
    pub(crate) fn under(&self, what: &str) -> String {
        let base = self.base.trim_end_matches('/');
        format!("{}/v1/{what}", base.strip_suffix("/v1").unwrap_or(base))
    }

    /// Whether it is on this computer.
    pub fn here(&self) -> bool {
        here(&self.base)
    }

    /// The key in its variable, if that is set.
    pub(crate) fn key_in_variable(&self) -> Option<String> {
        self.var.and_then(|v| std::env::var(v).ok()).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
    }

    /// Its key; none when it asks for none.
    pub fn key(&self) -> Result<Option<String>, Trouble> {
        let key = match (self.key_in_variable(), &self.file) {
            (Some(key), _) => Some(key),
            (None, Some(file)) if file.is_file() => Some(settings::secret(file).map_err(|e| Trouble::new(What::NoKey, &self.title, e))?),
            _ => None,
        };
        match key {
            None if self.needs_key => {
                let places: Vec<String> = self.var.map(str::to_owned).into_iter().chain(self.file.as_ref().map(|f| f.display().to_string())).collect();
                Err(Trouble::new(What::NoKey, &self.title, format!("{} needs a key, in {}", self.name, places.join(" or in "))))
            }
            Some(_) if !may_have_a_key(&self.base) => Err(Trouble::new(What::NoKey, &self.title, format!("{} isn't an https address, so Mike sends it no key", self.base))),
            key => Ok(key),
        }
    }
}

/// Whether a key may go to `base`: over https, or to this computer.
pub(crate) fn may_have_a_key(base: &str) -> bool {
    base.starts_with("https://") || here(base)
}

/// The file with the key of the server `name`.
pub fn key_file(name: &str) -> PathBuf {
    settings::dir().join("keys").join(name)
}

/// The variables and files that may hold a key, as `s` has them.
pub(crate) fn may_hold_keys(s: &Settings) -> (Vec<&'static str>, Vec<PathBuf>) {
    let vars: Vec<_> = KNOWN.iter().filter_map(|k| k.var).chain(["MIKE_MODEL_KEY"]).collect();
    let mut files: Vec<PathBuf> = std::fs::read_dir(settings::dir().join("keys")).into_iter().flatten().flatten().map(|f| f.path()).collect();
    files.extend(crate::fetched::key_files());
    files.extend(s.providers.values().flatten().filter_map(|g| settings::path(&g.key_file.as_ref()?.to_string_lossy())));
    (vars, files)
}

/// Whether `base` is on this computer.
pub(crate) fn here(base: &str) -> bool {
    let host = base.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_owned));
    matches!(host.as_deref(), Some("127.0.0.1" | "localhost" | "::1" | "[::1]"))
}

/// Splits `openai:gpt-6-luna` in the provider and the model, where `s` has
/// one of that name. A colon after anything else belongs to the model's name
/// (`qwen3:8b`).
pub fn split<'a>(s: &Settings, name: &'a str) -> (Option<&'a str>, &'a str) {
    match name.split_once(':') {
        Some((whose, model)) if known(whose).is_some() || s.providers.contains_key(whose) => (Some(whose), model),
        _ => (None, name),
    }
}

/// The provider `s` calls `name`.
pub fn named(s: &Settings, name: &str) -> Result<Provider, Trouble> {
    if name == "claude" { Ok(Provider::Claude) } else { Server::named(s, name).map(Provider::Responses) }
}

/// The provider that setting `name` chooses; none when it is empty. One that
/// can't be read isn't taken for none, as another would be asked then.
fn chosen<'a>(s: &Settings, name: &str, value: &'a str) -> Result<Option<&'a str>, Trouble> {
    match s.problems.iter().find(|p| p.setting == name) {
        Some(p) => Err(Trouble::new(What::Nobody, "", p.to_string())),
        None => Ok(Some(value).filter(|v| !v.is_empty())),
    }
}

/// `provider` as the settings name it, and as Mike calls it in a sentence.
pub fn called(provider: &Provider) -> (String, String) {
    match provider {
        Provider::Claude => ("claude".into(), "Claude".into()),
        Provider::Responses(server) => (server.name.clone(), server.title.clone()),
    }
}

/// Whether `provider` has the key it needs; whether it runs is only known by
/// asking it.
pub fn has_key(provider: &Provider, claude: bool) -> bool {
    match provider {
        Provider::Claude => claude,
        Provider::Responses(server) => server.key().is_ok(),
    }
}

/// Whom the settings choose for commands, or for jobs, whether they can be
/// asked or not; empty for no one.
pub fn chosen_for(s: &Settings, jobs: bool, claude: bool) -> String {
    let m = &s.models;
    let named = if jobs && !m.worker_provider.is_empty() { &m.worker_provider } else { &m.provider };
    match named.as_str() {
        "" => operator(s, claude).map(|(p, _)| called(&p).0).unwrap_or_default(),
        name => name.to_owned(),
    }
}

/// `name` for commands (or for `jobs`), whoever is chosen: with the settings'
/// model where they choose it, else with its usual one.
pub fn asking(s: &Settings, name: &str, jobs: bool, claude: bool) -> Result<(Provider, String), Trouble> {
    let theirs = if jobs { worker(s, claude) } else { operator(s, claude) };
    if let Ok(theirs) = theirs
        && called(&theirs.0).0 == name
    {
        return Ok(theirs);
    }
    let (provider, k) = (named(s, name)?, known(name));
    let (title, usual) = (k.map_or(name, |k| k.title), k.and_then(|k| if jobs { k.worker } else { k.operator }));
    match usual {
        Some(model) => Ok((provider, model.into())),
        None if jobs => Err(Trouble::new(What::Jobs, title, "")),
        None => Err(Trouble::new(What::Model, title, format!("{name} has no usual model: name one in models.operator"))),
    }
}

/// Somebody else than `not` whom the person has given Mike a key for, who
/// could do a command (or a job) that `not` can't.
pub fn instead(s: &Settings, not: &str, jobs: bool, claude: bool) -> Option<(&'static str, &'static str)> {
    let has_key = |k: &Known| if k.name == "claude" { claude } else { Server::named(s, k.name).is_ok_and(|s| s.needs_key && s.key().is_ok()) };
    KNOWN.iter().find(|k| k.name != not && k.account.is_some() && (if jobs { k.worker } else { k.operator }).is_some() && has_key(k)).map(|k| (k.name, k.title))
}

/// The page to pay `name`'s bill or add credit, where it has one.
pub fn billing(name: &str) -> Option<&'static str> {
    known(name)?.account.as_ref().map(|a| a.billing)
}

/// The most room a command is sure to need, in tokens: those of
/// `tools/run-tasks` grew to 10,000.
pub(crate) const ROOM: u64 = 16_000;

/// The page that says how to give a model more room.
pub fn more_room(name: &str) -> Option<&'static str> {
    (name == "ollama").then_some("https://docs.ollama.com/context-length")
}

/// Who does commands, and with which model. `claude` says there is a way to
/// reach Claude, which counts as choosing it when nothing else is chosen.
/// Without either Mike asks no one.
pub fn operator(s: &Settings, claude: bool) -> Result<(Provider, String), Trouble> {
    let m = &s.models;
    let given = |setting: &str| s.source(setting) != Source::Default;
    let from_env = |setting: &str| matches!(s.source(setting), Source::Env(_));
    // (An empty name is none.)
    let model = Some(m.operator.clone()).filter(|m| given("models.operator") && !m.is_empty());
    let elsewhere = || Provider::Responses(Server::at(&m.responses_url));
    if let Some(name) = chosen(s, "models.provider", &m.provider)? {
        // An address for this once goes before the file's provider.
        if from_env("models.responses_url") && !from_env("models.provider") {
            return Ok((elsewhere(), model.unwrap_or(TERRA.into())));
        }
        let provider = named(s, name)?;
        let usual = known(name).and_then(|k| k.operator).map(str::to_owned);
        let title = known(name).map_or(name, |k| k.title);
        return Ok((provider, model.or(usual).ok_or_else(|| Trouble::new(What::Model, title, format!("{name} has no usual model: name one in models.operator")))?));
    }
    match model {
        Some(model) if model.starts_with("claude-") => Ok((Provider::Claude, model)),
        Some(model) => Ok((elsewhere(), model)),
        None if claude => Ok((Provider::Claude, KNOWN[0].operator.unwrap_or_default().into())),
        None if given("models.responses_url") => Ok((elsewhere(), TERRA.into())),
        None => Err(Trouble::new(What::Nobody, "", "no provider is chosen; `mike providers` shows which there are")),
    }
}

/// Who does jobs, and with which model: `worker_provider`, else whoever does
/// commands, if they can. Another is never asked instead.
pub fn worker(s: &Settings, claude: bool) -> Result<(Provider, String), Trouble> {
    let m = &s.models;
    let name = if let Some(name) = chosen(s, "models.worker_provider", &m.worker_provider)? {
        name
    } else if let Some(name) = chosen(s, "models.provider", &m.provider)? {
        name
    } else if claude {
        "claude"
    } else {
        return Err(match operator(s, claude)?.0 {
            Provider::Claude => Trouble::new(What::NoKey, "Claude", ""),
            Provider::Responses(server) => Trouble::new(What::Jobs, &server.title, ""),
        });
    };
    let provider = named(s, name)?;
    let k = known(name);
    let Some(usual) = k.and_then(|k| k.worker) else {
        return Err(Trouble::new(What::Jobs, k.map_or(name, |k| k.title), format!("{name} does no jobs with Mike yet: models.worker_provider can name another")));
    };
    let model = if s.source("models.worker") == Source::Default || m.worker.is_empty() { usual.into() } else { m.worker.clone() };
    Ok((provider, model))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, env: &'static [(&'static str, &'static str)]) -> Settings {
        Settings::read(Some(text), std::path::Path::new("settings.toml"), &move |k| env.iter().find(|(n, _)| *n == k).map(|(_, v)| (*v).to_owned()))
    }

    /// Who does commands and jobs, in a few words.
    fn who(text: &str, env: &'static [(&'static str, &'static str)], claude: bool) -> (String, String) {
        let s = read(text, env);
        let told = |r: Result<(Provider, String), Trouble>| match r {
            Ok((Provider::Claude, model)) => format!("claude {model}"),
            Ok((Provider::Responses(server), model)) => format!("{} {model}", server.name),
            Err(t) => format!("{:?}", t.what),
        };
        (told(operator(&s, claude)), told(worker(&s, claude)))
    }

    #[test]
    fn the_settings_say_who_is_asked() {
        let (haiku, sonnet) = ("claude claude-haiku-5-5", "claude claude-sonnet-5-6");
        let empty = "[models]\noperator = \"\"\nworker = \"\"\n";
        assert_eq!(who(empty, &[], true), (haiku.into(), sonnet.into()));
        assert_eq!(who(empty, &[], false).0, "Nobody");
        for (text, env, claude, commands, jobs) in [
            // As it always was: a Claude key is a choice.
            ("", &[][..], true, haiku, sonnet),
            ("[models]\noperator = \"claude-opus-5-6\"", &[], true, "claude claude-opus-5-6", sonnet),
            ("[models]\noperator = \"gpt-6-luna\"", &[], true, "olo gpt-6-luna", sonnet),
            ("[models]\nresponses_url = \"http://10.0.0.2:8080\"", &[], true, haiku, sonnet),
            // Without one and without a choice, nobody.
            ("", &[], false, "Nobody", "Nobody"),
            ("[models]\noperator = \"gpt-6-luna\"", &[], false, "olo gpt-6-luna", "Jobs"),
            ("[models]\nresponses_url = \"http://10.0.0.2:8080\"", &[], false, "http://10.0.0.2:8080 gpt-6.1-terra", "Jobs"),
            // One choice for both, with its usual models; jobs never go to
            // somebody who wasn't chosen.
            ("[models]\nprovider = \"claude\"", &[], false, haiku, sonnet),
            ("[models]\nprovider = \"openai\"", &[], true, "openai gpt-6.1-terra", "openai gpt-6.1-terra"),
            ("[models]\nprovider = \"claude\"\nworker_provider = \"openai\"\nworker = \"gpt-6.1-sol\"", &[], true, haiku, "openai gpt-6.1-sol"),
            ("[models]\nprovider = \"openai\"\nworker_provider = \"claude\"", &[], true, "openai gpt-6.1-terra", sonnet),
            ("[models]\nprovider = \"openrouter\"\noperator = \"claude-like\"", &[], true, "openrouter claude-like", "Jobs"),
            ("[models]\nprovider = \"ollama\"", &[], true, "Model", "Jobs"),
            ("[models]\nprovider = \"ollama\"\noperator = \"qwen3:8b\"", &[], true, "ollama qwen3:8b", "Jobs"),
            ("[models]\nprovider = \"desk\"\noperator = \"mine\"\n[providers.desk]\nurl = \"http://10.0.0.2:8080\"", &[], true, "desk mine", "Jobs"),
            // A slip never becomes a choice for another.
            ("[models]\nprovider = \"opnai\"", &[], true, "Nobody", "Nobody"),
            ("[models]\nprovider = 5", &[], true, "Nobody", "Nobody"),
            ("[models]\nprovider = \"desk\"\noperator = \"mine\"\n[providers.desk]\nurl = \"desk\"", &[], true, "Nobody", "Nobody"),
            ("[models]\nprovider = \"openai\"\n[providers.openai]\nurll = \"https://eu.example\"", &[], true, "Nobody", "Nobody"),
            // The environment goes before the file.
            ("[models]\nprovider = \"openai\"", &[("MIKE_PROVIDER", "claude")], true, haiku, sonnet),
            ("[models]\nprovider = \"claude\"", &[("MIKE_MODEL_BASE", "http://127.0.0.1:9"), ("MIKE_MODEL", "mine")], true, "http://127.0.0.1:9 mine", sonnet),
        ] {
            assert_eq!(who(text, env, claude), (commands.to_owned(), jobs.to_owned()), "{text} {env:?} {claude}");
        }
        let s = read("[models]\nprovider = \"opnai\"", &[]);
        assert!(operator(&s, true).unwrap_err().whole().contains("did you mean openai?"));
    }

    /// For one command somebody else can be asked, with the model they are
    /// asked with if they are the one chosen, and nobody without a key is
    /// offered.
    #[test]
    fn another_can_be_asked_for_once() {
        let s = read("[models]\nprovider = \"openai\"\noperator = \"gpt-6-luna\"", &[]);
        let who = |name: &str, jobs: bool| asking(&s, name, jobs, true).map(|(p, model)| (called(&p).0, model)).map_err(|t| t.what);
        assert_eq!(who("openai", false), Ok(("openai".into(), "gpt-6-luna".into())));
        assert_eq!(who("openai", true), Ok(("openai".into(), TERRA.into())));
        assert_eq!(who("claude", false), Ok(("claude".into(), "claude-haiku-5-5".into())));
        assert_eq!((who("ollama", false), who("olo", true), who("opnai", false)), (Err(What::Model), Err(What::Jobs), Err(What::Nobody)));
        assert_eq!((instead(&s, "openai", false, true), instead(&s, "openai", true, true)), (Some(("claude", "Claude")), Some(("claude", "Claude"))));
        assert_eq!((chosen_for(&s, true, true), chosen_for(&read("", &[]), false, true), chosen_for(&read("", &[]), false, false)), ("openai".into(), "claude".into(), String::new()));
        assert!(billing("openai").is_some_and(|b| b.starts_with("https://platform.openai.com/")) && billing("ollama").is_none());
    }

    #[test]
    fn a_provider_in_the_settings_changes_what_it_names() {
        let s = read("[providers.openai]\nurl = \"https://eu.api.openai.com/v1\"\nkey_file = \"/k/openai\"\n[providers.desk]\nurl = \"http://10.0.0.2:8080\"\nfree = true\n", &[]);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        let openai = Server::named(&s, "openai").unwrap();
        assert_eq!((openai.url().as_str(), openai.free, openai.file), ("https://eu.api.openai.com/v1/responses", false, Some("/k/openai".into())));
        let desk = Server::named(&s, "desk").unwrap();
        assert_eq!((desk.url().as_str(), desk.free, desk.needs_key), ("http://10.0.0.2:8080/v1/responses", true, false));
        // One that Mike can't use isn't used the way it knows either.
        for (table, says) in [
            ("[providers.claude]\nurl = \"https://x.example\"", "anthropic-key"),
            ("[providers.desk]\nfree = true", "url"),
            ("[providers.desk]\nurl = \"desk:8080\"", "http"),
            ("[providers.\"my desk\"]\nurl = \"http://10.0.0.2\"", "letters"),
            ("[providers.openai]\nkeyfile = \"/k\"", "key_file"),
            ("[providers]\nopenai = 1", "table"),
        ] {
            let s = read(table, &[]);
            assert!(s.problems.len() == 1 && s.problems[0].to_string().contains(says), "{table}: {:?}", s.problems);
        }
    }

    #[test]
    fn a_model_may_name_its_server() {
        let s = read("[providers.desk]\nurl = \"http://10.0.0.2:8080\"", &[]);
        assert_eq!(split(&s, "openai:gpt-6-luna"), (Some("openai"), "gpt-6-luna"));
        assert_eq!(split(&s, "ollama:qwen3:8b"), (Some("ollama"), "qwen3:8b"));
        assert_eq!(split(&s, "desk:qwen3:8b"), (Some("desk"), "qwen3:8b"));
        assert_eq!(split(&s, "qwen3:8b"), (None, "qwen3:8b"));
        assert_eq!(split(&s, "openai/gpt-oss:20b"), (None, "openai/gpt-oss:20b"));
        assert_eq!(split(&s, "claude:claude-haiku-5-5"), (Some("claude"), "claude-haiku-5-5"));
    }

    #[test]
    fn an_address_is_taken_as_people_paste_it() {
        for base in ["http://10.0.0.2:8080", "http://10.0.0.2:8080/", "http://10.0.0.2:8080/v1", "http://10.0.0.2:8080/v1/"] {
            let s = Server::at(base);
            assert_eq!((s.url().as_str(), s.title.as_str()), ("http://10.0.0.2:8080/v1/responses", "10.0.0.2:8080"));
        }
        assert_eq!(Server::known("openai").unwrap().url(), "https://api.openai.com/v1/responses");
        assert_eq!(Server::at(TOKEN_MANAGER).url(), "http://127.0.0.1:17891/codex/v1/responses");
        assert!(Server::at(&format!("{TOKEN_MANAGER}/")).free && !Server::at("http://127.0.0.1:8080").free);
        assert!(Server::known("claude").is_none());
    }

    /// A key is taken from a file only the person can read, never travels
    /// in the clear, and one that is missing is named by where it goes.
    #[test]
    fn a_key_stays_a_secret() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = crate::journal::tests::Scratch::new("keys");
        let file = scratch.0.join("desk");
        let desk = |base: &str| Server { name: "desk".into(), title: "desk".into(), base: base.into(), var: None, file: Some(file.clone()), needs_key: true, free: false };
        assert!(desk("https://desk.example").key().unwrap_err().whole().contains(&file.display().to_string()));
        std::fs::write(&file, "sk-0123456789\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(desk("https://desk.example").key().unwrap_err().whole().contains("chmod 600"));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        for good in ["https://desk.example", "http://127.0.0.1:9", "http://localhost:9/v1"] {
            assert_eq!(desk(good).key().unwrap().as_deref(), Some("sk-0123456789"));
        }
        for bad in ["http://desk.example", "http://127.0.0.1.example", "http://192.168.1.20:8080"] {
            let why = desk(bad).key().unwrap_err().whole();
            assert!(why.contains("https") && !why.contains("sk-"), "{why}");
        }
    }
}
