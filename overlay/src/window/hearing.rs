//! The speech models a person can choose from in Mike's settings, as `mike
//! hearing` tells of them: which hears now, which are here, and what comes.

use olo_kit::{SharedString, menu::DetailText, tr};
use std::process::Command;

use crate::core;

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Hearing {
    /// Which hears now, or the file that does when it is none of these.
    pub now: Option<String>,
    pub own: Option<String>,
    pub models: Vec<Model>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Model {
    /// As the settings name it.
    pub name: String,
    pub here: bool,
    /// Seconds for a command, and GB of memory.
    takes: f64,
    memory: f64,
    /// Bytes to download, and how many have come while that goes on.
    size: u64,
    pub got: Option<u64>,
}

/// What the menu has for a file of the person's own.
pub const OWN: &str = "own";

/// What there is; nothing when Mike can't say.
pub fn read() -> Hearing {
    Command::new(core::program()).args(["hearing", "json"]).output().ok().and_then(|out| serde_json::from_slice(&out.stdout).ok()).unwrap_or_default()
}

fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9)
}

impl Model {
    pub fn title(&self) -> SharedString {
        if self.name == "accurate" { tr!("Accurate").into() } else { tr!("Quick").into() }
    }

    fn detail(&self) -> DetailText {
        DetailText { prefix: tr!("{} s a command, {} GB of memory", self.takes, self.memory).into(), status: None }
    }

    /// How far it is, from 0 to 1.
    pub fn done(&self) -> Option<f32> {
        Some(self.got? as f32 / self.size.max(1) as f32)
    }
}

impl Hearing {
    /// What the menu shows as chosen when nothing else is.
    pub fn now(&self) -> &str {
        self.now.as_deref().unwrap_or(if self.own.is_some() { OWN } else { "" })
    }

    pub fn of(&self, name: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.name == name)
    }

    /// The menu: what each choice is for the settings, what it shows, and
    /// beside that.
    pub fn choices(&self) -> Vec<(String, SharedString, Option<DetailText>)> {
        let own = self.own.iter().map(|file| (OWN.to_owned(), file.clone().into(), None));
        self.models.iter().map(|m| (m.name.clone(), m.title(), Some(m.detail()))).chain(own).collect()
    }

    /// What is said under the menu with `name` chosen in it, where the settings
    /// have `saved`.
    pub fn about(&self, name: &str, saved: &str) -> String {
        let Some(m) = self.of(name) else { return tr!("This is a file of your own, which the settings file names.").to_owned() };
        if m.here {
            return match name {
                "accurate" => tr!("Accurate misheard about a quarter fewer commands in a test in Dutch and English. It takes {} seconds a command and {} GB of memory.", m.takes, m.memory),
                _ => tr!("Quick takes {} seconds a command and {} GB of memory.", m.takes, m.memory),
            };
        }
        let comes = match m.got {
            Some(got) => tr!("Downloading {}: {} of {} GB.", m.title(), gigabytes(got), gigabytes(m.size)),
            None if name == saved => tr!("{} isn’t here yet ({} GB).", m.title(), gigabytes(m.size)),
            None => tr!("{} is downloaded when you save ({} GB).", m.title(), gigabytes(m.size)),
        };
        match self.of(self.now()).map(Model::title).or(self.own.clone().map(Into::into)) {
            Some(now) => format!("{comes} {}", tr!("Until it is here, Mike hears with {}.", now)),
            None => comes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hearing(now: &str, got: Option<u64>) -> Hearing {
        let text = format!(
            r#"{{"now": "{now}", "own": null, "models": [{{"name": "quick", "here": true, "takes": 0.1, "memory": 0.6, "size": 527797280, "got": null}}, {{"name": "accurate", "here": false, "takes": 0.4, "memory": 1.5, "size": 1404711296, "got": {}}}]}}"#,
            got.map_or("null".to_owned(), |g| g.to_string())
        );
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn it_says_what_comes_and_who_hears_until_then() {
        let h = hearing("quick", None);
        assert_eq!(h.about("quick", "any"), "Quick takes 0.1 seconds a command and 0.6 GB of memory.");
        assert_eq!(h.about("accurate", "any"), "Accurate is downloaded when you save (1.4 GB). Until it is here, Mike hears with Quick.");
        assert_eq!(h.about("accurate", "accurate"), "Accurate isn’t here yet (1.4 GB). Until it is here, Mike hears with Quick.");
        let h = hearing("quick", Some(702_355_648));
        assert_eq!(h.about("accurate", "accurate"), "Downloading Accurate: 0.7 of 1.4 GB. Until it is here, Mike hears with Quick.");
        assert_eq!(h.of("accurate").unwrap().done(), Some(0.5));
    }

    #[test]
    fn a_file_of_the_persons_own_is_a_choice_too() {
        let h = Hearing { now: None, own: Some("parakeet.gguf".into()), ..hearing("quick", None) };
        assert_eq!(h.now(), OWN);
        assert_eq!(h.choices().iter().map(|(name, shown, _)| (name.as_str(), shown.as_ref())).collect::<Vec<_>>(), [("quick", "Quick"), ("accurate", "Accurate"), (OWN, "parakeet.gguf")]);
        assert!(h.about("accurate", "any").ends_with("Mike hears with parakeet.gguf."));
    }
}
