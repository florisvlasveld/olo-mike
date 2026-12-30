//! The voices Mike knows, where they come from, and fetching them once into
//! `~/.local/share/mike/voices`, each file checked against its SHA-256.
//! Every URL names a fixed revision of rhasspy/piper-voices, so a file
//! can't change under its hash. README.md has each voice's licence.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::Lang;

/// The revision of https://huggingface.co/rhasspy/piper-voices the files
/// come from (28 December 2026).
const REVISION: &str = "b35e8d70c72a6e090b48d2886a80bce91d8a9593";

/// A file of a voice, kept as the voice's name and this suffix: the model,
/// its settings, and its card (the only record of its licence, which Piper
/// asks to be kept with it).
struct File {
    suffix: &'static str,
    size: u64,
    sha256: &'static str,
}

/// A voice Mike can fetch.
pub struct Known {
    pub name: &'static str,
    pub lang: Lang,
    /// Where it is in piper-voices.
    folder: &'static str,
    files: [File; 3],
}

const fn voice(name: &'static str, lang: Lang, folder: &'static str, sizes: [u64; 3], sums: [&'static str; 3]) -> Known {
    Known {
        name,
        lang,
        folder,
        files: [
            File { suffix: ".onnx", size: sizes[0], sha256: sums[0] },
            File { suffix: ".onnx.json", size: sizes[1], sha256: sums[1] },
            File { suffix: ".MODEL_CARD", size: sizes[2], sha256: sums[2] },
        ],
    }
}

/// The voices measured for Mike (README.md), the default of each language first.
pub const KNOWN: &[Known] = &[
    voice(
        "en_GB-cori-medium",
        Lang::En,
        "en/en_GB/cori/medium",
        [63221984, 6354, 1171],
        [
            "2e0a55e140de672aa19b182602b407607bd2e6c35fc6020c0b1516053c02e995",
            "7204f5ead17759278419129290e51ebb414f09f7ac6cd0e567532592956bbbac",
            "b1cdf93d1b0586941518677eb69c4ebd2db65573c57daeb7e45d3a658aae6cb8",
        ],
    ),
    voice(
        "nl_NL-ronnie-medium",
        Lang::Nl,
        "nl/nl_NL/ronnie/medium",
        [63221984, 6291, 423],
        [
            "c6b69203247c9ff9aaadf59ec51147fffb16bb2c2892eb92d5b75d2f9d096622",
            "bc75a8810d25fe8e12f44b70f5964913ab7ffbc253cf342d82ed8f112cc527b8",
            "2077f51d464729bea701f602b84dbf364f9ca0b27041b434edd44fddc4e4798e",
        ],
    ),
    voice(
        "en_GB-alba-medium",
        Lang::En,
        "en/en_GB/alba/medium",
        [63221984, 6295, 501],
        [
            "1f9da809b6da1ef4190bb5dd6cce4f4af803274539e9cf9e0693085150bac3d7",
            "ed4b1f015a8aae5eb26d4bdeed7b712c660f5698a0dd954aa6df9c8be60b900b",
            "0190e1016a03c46c23f8e920f395a83fc82705ed1b49ba1ded185d7d8357dd6a",
        ],
    ),
    voice(
        "nl_NL-pim-medium",
        Lang::Nl,
        "nl/nl_NL/pim/medium",
        [63221984, 6288, 420],
        [
            "1e1ed370c3b60ca734e525bdcd1f05f71b42bfb0a15693f1e89c012d72052d2a",
            "eaf09475a6b62191e2f3045202d63b9eb77d5f9769cf2de2f12d4d3c046bf3ac",
            "3f7439321a995ecd70fdf480d4702147abb06fc9deca6d195fe5b339fb2b6d15",
        ],
    ),
    voice(
        "nl_BE-nathalie-medium",
        Lang::Nl,
        "nl/nl_BE/nathalie/medium",
        [63221984, 6251, 455],
        [
            "2f12aea027806c24a0e9fb00080d2ee4cb0954604cc74e2fcdfe40b5d1015a09",
            "eb3acc456a61317d72c34a5ca97a047e60a6e7b8b31a9b9cb9318d5217374034",
            "f3a3d03509b055f587999b26a78813859c926a0a7da67dcc42bf02552ee7b9b4",
        ],
    ),
];

/// The voice Mike uses for `lang` unless told otherwise.
pub fn default_voice(lang: Lang) -> &'static str {
    KNOWN.iter().find(|k| k.lang == lang).map(|k| k.name).expect("a voice for each language")
}

/// `~/.local/share/mike/voices`, or `MIKE_VOICES`.
pub fn folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("MIKE_VOICES") {
        return PathBuf::from(dir);
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    data.join("mike/voices")
}

impl Known {
    fn path(&self, dir: &Path, file: &File) -> PathBuf {
        dir.join(format!("{}{}", self.name, file.suffix))
    }

    fn url(&self, file: &File) -> String {
        let name = if file.suffix == ".MODEL_CARD" { "MODEL_CARD".to_owned() } else { format!("{}{}", self.name, file.suffix) };
        format!("https://huggingface.co/rhasspy/piper-voices/resolve/{REVISION}/{}/{name}", self.folder)
    }

    /// Whether its files are in `dir` at their sizes (the hashes were checked
    /// when they were fetched).
    pub fn present(&self, dir: &Path) -> bool {
        self.files.iter().all(|f| std::fs::metadata(self.path(dir, f)).is_ok_and(|m| m.len() == f.size))
    }

    /// The model's path in `dir`.
    pub fn model(&self, dir: &Path) -> PathBuf {
        self.path(dir, &self.files[0])
    }

    /// Its size in bytes, all files together.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// The known voice called `name`.
pub fn known(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.name == name)
}

/// Fetches the voice `name` into `dir` unless it is there: each file is
/// written beside its place, checked, and only then moved there.
/// `progress` hears the bytes fetched so far and the total.
pub fn fetch(name: &str, dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let voice = known(name).ok_or_else(|| format!("no voice called {name}; known: {}", KNOWN.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let total = voice.size();
    let mut done = 0;
    for file in &voice.files {
        let path = voice.path(dir, file);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == file.size) {
            done += file.size;
            progress(done, total);
            continue;
        }
        let part = PathBuf::from(format!("{}.part", path.display()));
        let result = download(&voice.url(file), &part, file, |n| progress(done + n, total));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name}: {e}"));
        }
        std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        done += file.size;
    }
    Ok(voice.model(dir))
}

fn download(url: &str, to: &Path, file: &File, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let response = ureq::get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let mut body = response.into_body().into_with_config().limit(file.size + 1).reader();
    let mut out = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    let mut got = 0u64;
    loop {
        let n = body.read(&mut buf).map_err(|e| format!("{url}: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| format!("{}: {e}", to.display()))?;
        got += n as u64;
        progress(got);
    }
    out.sync_all().map_err(|e| format!("{}: {e}", to.display()))?;
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != file.size || sum != file.sha256 {
        return Err(format!("{url} isn't the file expected: {got} bytes, SHA-256 {sum}"));
    }
    Ok(())
}
