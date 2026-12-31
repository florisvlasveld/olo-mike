//! The servers Mike can ask through OpenAI's Responses API: where each is,
//! where its key comes from and whether a call costs money. Claude has an API
//! and keys of its own ([`crate::claude`]).
//!
//! A key is read when it is needed and kept nowhere, so a [`Server`] can be
//! printed. It goes only over https or to this computer.

use std::path::PathBuf;

use crate::settings;

/// Olo's Token Manager: its gateway for the Responses API. The person's
/// subscription answers there, so a call has no price.
pub const TOKEN_MANAGER: &str = "http://127.0.0.1:17891/codex";

/// A server of the Responses API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// As the settings and `mike eval` name it.
    pub name: String,
    /// Its address, up to `/v1/responses`.
    pub base: String,
    /// The variable with its key, and the file when that isn't set.
    var: Option<&'static str>,
    file: Option<PathBuf>,
    /// It answers nobody without a key.
    needs_key: bool,
    /// Nothing is paid for each call.
    pub free: bool,
}

/// The servers Mike knows by name: the name, the address, the variable with
/// the key (none where there is no key), and whether calls are free.
const KNOWN: [(&str, &str, Option<&str>, bool); 4] = [
    ("openai", "https://api.openai.com", Some("OPENAI_API_KEY"), false),
    ("openrouter", "https://openrouter.ai/api", Some("OPENROUTER_API_KEY"), false),
    ("olo", TOKEN_MANAGER, None, true),
    ("ollama", "http://127.0.0.1:11434", None, true),
];

impl Server {
    /// The server Mike knows as `name`.
    pub fn known(name: &str) -> Option<Server> {
        let (name, base, var, free) = *KNOWN.iter().find(|k| k.0 == name)?;
        Some(Server { name: name.into(), base: base.into(), var, file: var.map(|_| key_file(name)), needs_key: var.is_some(), free })
    }

    /// The server at `base`, with the key in `MIKE_MODEL_KEY` if there is one.
    pub fn at(base: &str) -> Server {
        let free = base.trim_end_matches('/') == TOKEN_MANAGER;
        Server { name: base.into(), base: base.into(), var: Some("MIKE_MODEL_KEY"), file: None, needs_key: false, free }
    }

    /// Where a request goes. People paste an address with `/v1` and without.
    pub fn url(&self) -> String {
        let base = self.base.trim_end_matches('/');
        format!("{}/v1/responses", base.strip_suffix("/v1").unwrap_or(base))
    }

    /// Its key; none when it asks for none.
    pub fn key(&self) -> Result<Option<String>, String> {
        let from_var = self.var.and_then(|v| std::env::var(v).ok()).map(|k| k.trim().to_owned()).filter(|k| !k.is_empty());
        let key = match (from_var, &self.file) {
            (Some(key), _) => Some(key),
            (None, Some(file)) if file.is_file() => Some(settings::secret(file)?),
            _ => None,
        };
        match key {
            None if self.needs_key => {
                let file = self.file.as_ref().map(|f| format!(" or in {}", f.display())).unwrap_or_default();
                Err(format!("{} needs a key, in {}{file}", self.name, self.var.unwrap_or("its variable")))
            }
            Some(_) if !self.base.starts_with("https://") && !here(&self.base) => Err(format!("{} isn't an https address, so Mike sends it no key", self.base)),
            key => Ok(key),
        }
    }
}

/// The file with the key of the server `name`.
pub fn key_file(name: &str) -> PathBuf {
    settings::dir().join("keys").join(name)
}

/// The variables and files that may hold a key.
pub(crate) fn may_hold_keys() -> (Vec<&'static str>, Vec<PathBuf>) {
    let vars: Vec<_> = KNOWN.iter().filter_map(|k| k.2).chain(["MIKE_MODEL_KEY"]).collect();
    let files = std::fs::read_dir(settings::dir().join("keys")).into_iter().flatten().flatten().map(|f| f.path()).collect();
    (vars, files)
}

/// Whether `base` is on this computer.
pub(crate) fn here(base: &str) -> bool {
    let host = base.parse::<ureq::http::Uri>().ok().and_then(|u| u.host().map(str::to_owned));
    matches!(host.as_deref(), Some("127.0.0.1" | "localhost" | "::1" | "[::1]"))
}

/// Splits `openai:gpt-6-luna` in the server and the model. A colon after
/// anything else belongs to the model's name (`qwen3:8b`).
pub fn split(name: &str) -> (Option<&str>, &str) {
    match name.split_once(':') {
        Some((server, model)) if server == "claude" || KNOWN.iter().any(|k| k.0 == server) => (Some(server), model),
        _ => (None, name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_may_name_its_server() {
        assert_eq!(split("openai:gpt-6-luna"), (Some("openai"), "gpt-6-luna"));
        assert_eq!(split("ollama:qwen3:8b"), (Some("ollama"), "qwen3:8b"));
        assert_eq!(split("qwen3:8b"), (None, "qwen3:8b"));
        assert_eq!(split("openai/gpt-oss:20b"), (None, "openai/gpt-oss:20b"));
        assert_eq!(split("claude:claude-haiku-5-5"), (Some("claude"), "claude-haiku-5-5"));
    }

    #[test]
    fn an_address_is_taken_as_people_paste_it() {
        for base in ["http://10.0.0.2:8080", "http://10.0.0.2:8080/", "http://10.0.0.2:8080/v1", "http://10.0.0.2:8080/v1/"] {
            assert_eq!(Server::at(base).url(), "http://10.0.0.2:8080/v1/responses");
        }
        assert_eq!(Server::known("openai").unwrap().url(), "https://api.openai.com/v1/responses");
        assert_eq!(Server::at(TOKEN_MANAGER).url(), "http://127.0.0.1:17891/codex/v1/responses");
        assert!(Server::at(&format!("{TOKEN_MANAGER}/")).free && !Server::at("http://127.0.0.1:8080").free);
    }

    /// A key is taken from a file only the person can read, never travels
    /// in the clear, and one that is missing is named by where it goes.
    #[test]
    fn a_key_stays_a_secret() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = crate::journal::tests::Scratch::new("keys");
        let file = scratch.0.join("desk");
        let desk = |base: &str| Server { name: "desk".into(), base: base.into(), var: None, file: Some(file.clone()), needs_key: true, free: false };
        assert!(desk("https://desk.example").key().unwrap_err().contains(&file.display().to_string()));
        std::fs::write(&file, "sk-0123456789\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(desk("https://desk.example").key().unwrap_err().contains("chmod 600"));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        for good in ["https://desk.example", "http://127.0.0.1:9", "http://localhost:9/v1"] {
            assert_eq!(desk(good).key().unwrap().as_deref(), Some("sk-0123456789"));
        }
        for bad in ["http://desk.example", "http://127.0.0.1.example", "http://192.168.1.20:8080"] {
            let why = desk(bad).key().unwrap_err();
            assert!(why.contains("https") && !why.contains("sk-"), "{why}");
        }
    }
}
