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
    voice(
        "de_DE-thorsten-medium",
        Lang::De,
        "de/de_DE/thorsten/medium",
        [63221984, 6455, 427],
        [
            "fd270eb3d1ebf91d763f8a0f949b1b1bebdfefaea18c3aaf8577dd34536e064f",
            "e5bb7410dcbbcc0be6f4544f6bc66612b315ab5cb3099ec44bb46d860bc7cca9",
            "c638118fb06eb07d59e60270097c250cf2de81a037320a8a6306fec652ad13b0",
        ],
    ),
    voice(
        "fr_FR-gilles-medium",
        Lang::Fr,
        "fr/fr_FR/gilles/medium",
        [63221984, 6390, 595],
        [
            "a1708d16f17f16739921c50bec68178483f5e345d2b98109e3e7043843825cd5",
            "e52bc9064a48cea72e32c638b43e761b51160a915dd34be3e63057836e576e8b",
            "75519cd6b98076499c31cb95000150ac06a2ccb81de63f3d21d42ceafa08082f",
        ],
    ),
    voice(
        "es_ES-davefx-medium",
        Lang::Es,
        "es/es_ES/davefx/medium",
        [63221984, 6175, 418],
        [
            "d2c9224e122321aac3c33343957fff4d0f465226cb74c66b0f520ca3f8c0dd07",
            "7d82d069eccca0f87963bd23c33166fe1ef6d24a6b231543931bfe692397f256",
            "2d55d0d84100cde9d9ed88866c2625c89d333a45507d88aa8bae40f6de94c134",
        ],
    ),
    voice(
        "it_IT-paola-medium",
        Lang::It,
        "it/it_IT/paola/medium",
        [63221984, 6114, 452],
        [
            "f9b8658aa8c01f8280aa88488f6e7643a639b6225a81514c40440a01f6364a20",
            "10e46e8534dd2d4051f1534ba6542f189f854454acea44a6d45ff464a83260fa",
            "5213acedfdf04bacd511b8635697741a753aac40b769e64d9c52a58b56f78950",
        ],
    ),
    voice(
        "pt_BR-cadu-medium",
        Lang::Pt,
        "pt/pt_BR/cadu/medium",
        [63221984, 6256, 420],
        [
            "d5a662e3f606d5a49dd29ba9ce90c304ae45dd9543f8b0c773bcb0de282499de",
            "28c27ae86debf5e304176c5be533bbb3a483e456f42272eeb7dbfede48dae741",
            "ccd97b4369f50e6fba3a4fb730643ef2675f87b43c5d22298404c58f8204a375",
        ],
    ),
    voice(
        "de_DE-kerstin-medium",
        Lang::De,
        "de/de_DE/kerstin/medium",
        [63221984, 6390, 388],
        [
            "c56d70475fb99248a20e60dafbcd107475e60d7e01deec18ba65201d288d015d",
            "cf620f4fa16400f7e49d16b08fda3979d50f12d245870c0657e3b2e7ebf05081",
            "839e83403012b52b1507510f28da2e782654b25d618aa99cabae5ae1a5e1a3b3",
        ],
    ),
    voice(
        "fr_FR-siwis-medium",
        Lang::Fr,
        "fr/fr_FR/siwis/medium",
        [63221984, 6369, 502],
        [
            "b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef",
            "3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43",
            "f75d76ec577b5e7a49a7462883d31ef65383022387818a9a0b75bdaf90b9010c",
        ],
    ),
    voice(
        "pt_BR-faber-medium",
        Lang::Pt,
        "pt/pt_BR/faber/medium",
        [63221984, 6257, 456],
        [
            "75e913eb463db0b6ac7ddf68d3e4c9ac19ace36dc3b710a81039b448352b8ffc",
            "6b6801319e5a70aa4d75c63343515f55d1cd671ecd1ac511586bc16216812261",
            "a99caaa7e04fea58294ba4dea46a7ba07fa1f7902c6dff65b6ea2be0e98c5132",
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
