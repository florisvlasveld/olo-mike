//! What the window keeps of how the person left it, beside its size (which
//! Olo's kit keeps): the conversation's width, and whether it is put away.
//! In `$XDG_STATE_HOME/hark/window.json`, by Hark's journal.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub sidebar_width: Option<f32>,
    pub sidebar_hidden: bool,
}

fn file() -> PathBuf {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("XDG_STATE_HOME").unwrap_or_else(|| var("HOME").unwrap_or_default().join(".local/state")).join("hark/window.json")
}

impl Kept {
    /// As it was left; as it comes when that can't be read.
    pub fn read() -> Kept {
        fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn write(self) {
        let file = file();
        let new = file.with_extension("json.new");
        let written = fs::create_dir_all(file.parent().unwrap_or(&file)).and_then(|()| fs::write(&new, serde_json::to_vec(&self).unwrap_or_default())).and_then(|()| fs::rename(&new, &file));
        if let Err(e) = written {
            eprintln!("hark-window: {}: {e}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_what_it_does_not_know() {
        let kept = Kept { sidebar_width: Some(410.0), sidebar_hidden: true };
        assert_eq!(serde_json::from_slice::<Kept>(&serde_json::to_vec(&kept).unwrap()).unwrap(), kept);
        assert_eq!(serde_json::from_str::<Kept>("{\"other\": 1}").unwrap(), Kept::default());
    }
}
