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

/// Whose voice it sounds like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Woman,
    Man,
    /// Made to be neither.
    Neither,
}

/// A voice Mike can fetch.
pub struct Known {
    pub name: &'static str,
    pub lang: Lang,
    /// What the settings call it.
    pub called: &'static str,
    pub who: Who,
    /// The country it sounds like, in English.
    pub country: &'static str,
    /// How much faster than its recordings it speaks at the normal speed:
    /// for English, about as fast as Mike, unless that made it unclear.
    pub pace: f32,
    /// Where it is in piper-voices.
    folder: &'static str,
    files: [File; 3],
}

#[allow(clippy::too_many_arguments, reason = "a row of the table under it")]
const fn voice(name: &'static str, lang: Lang, called: &'static str, who: Who, country: &'static str, pace: f32, folder: &'static str, sizes: [u64; 3], sums: [&'static str; 3]) -> Known {
    Known {
        name,
        lang,
        called,
        who,
        country,
        pace,
        folder,
        files: [
            File { suffix: ".onnx", size: sizes[0], sha256: sums[0] },
            File { suffix: ".onnx.json", size: sizes[1], sha256: sums[1] },
            File { suffix: ".MODEL_CARD", size: sizes[2], sha256: sums[2] },
        ],
    }
}

/// The voices to choose from, the default of each language first: Piper's
/// with one speaker whose recordings, and those of every voice they were
/// made from, may be used for anything (README.md).
pub const KNOWN: &[Known] = &[
    voice(
        "en_US-mike-medium",
        Lang::En,
        "Mike",
        Who::Man,
        "United States",
        1.2,
        "en/en_US/mike/medium",
        [63221984, 6282, 424],
        [
            "6876866e3dfadc7f044bc5e4fbac16c47b5a1e79eaec04e3bb0c2c6e9da8a857",
            "8c6e040667a91624501e4b30c460ef389ad3c995164788c89dd9522151ecbc4c",
            "ea592884aef014bdb262cd40f8dc1bbdfa34872de4c444b3c3a56c4cdaa8dcb2",
        ],
    ),
    voice(
        "en_US-kathleen-medium",
        Lang::En,
        "Kathleen",
        Who::Woman,
        "United States",
        1.45,
        "en/en_US/kathleen/medium",
        [63221984, 6285, 463],
        [
            "173115e17ff8efb7aa895a4957fb0bccf7c6d9048d82f8c5821902a68f959cc3",
            "9cb87b28715abfe6d73a70df52283fe29849950ecce74d2c36556db91d93c124",
            "d3b55579642e55fede59e8ba0c5c6463d0ce09841fbffad4f657b77db8f11320",
        ],
    ),
    voice(
        "en_US-kristin-medium",
        Lang::En,
        "Kristin",
        Who::Woman,
        "United States",
        1.4,
        "en/en_US/kristin/medium",
        [63531379, 4968, 479],
        [
            "5849957f929cbf720c258f8458692d6103fff2f0e3d3b19c8259474bb06a18d4",
            "5681426d4aead22195de70531eeeeddb46493cfaffc5764b2ea3db73428b651c",
            "8c181b1d5f7d8152b914faab941fcbe6b8f0495e63e5189d6f27b8c68c8393fc",
        ],
    ),
    voice(
        "en_US-ljspeech-medium",
        Lang::En,
        "LJ",
        Who::Woman,
        "United States",
        1.25,
        "en/en_US/ljspeech/medium",
        [63531379, 4972, 517],
        [
            "6f52a751e2349abe7a76735eb09dc1875298c77ea2342ffd2fef79ff81b87f22",
            "141d612cc0a95ed7efc1ca936b845c2364967f2e9217c5dbfcf69fc4d6c65860",
            "fbee1529c89d36b3fe76d7e9f3f832dce17f44900a52d76a9bda735654766b4d",
        ],
    ),
    voice(
        "en_US-joe-medium",
        Lang::En,
        "Joe",
        Who::Man,
        "United States",
        1.3,
        "en/en_US/joe/medium",
        [63221984, 6284, 423],
        [
            "abf4b998e34045cbd00eaf050de2de620f81ded6eb8b85a24b022a1c2b3f08d2",
            "9b91a652090ffa8a49e36569afa9acc8ead2b3a22a950e8e6ca11914f3e85d56",
            "4b319248135916e8f5433ce7a9fe5271026b05cb598bab05807b22cb17fd129b",
        ],
    ),
    voice(
        "en_US-john-medium",
        Lang::En,
        "John",
        Who::Man,
        "United States",
        1.2,
        "en/en_US/john/medium",
        [63531379, 4965, 498],
        [
            "789c6c875726e627ddee93d51d8727859abe9c091c3d141591f4b83c2072e988",
            "af60f177b6b550f3d7a302720c0fb89e7f94a82b5dca464775ef63b1c69ba09a",
            "a056da65cd70dcbda96fc3420fe8d3442dbf3c8b75f49cdf800a715b42e299d1",
        ],
    ),
    voice(
        "en_US-norman-medium",
        Lang::En,
        "Norman",
        Who::Man,
        "United States",
        1.2,
        "en/en_US/norman/medium",
        [63531379, 4968, 528],
        [
            "b9739443232a80a59c7d18810dd856899bf16a7964725f5ab81ea49b1351cb71",
            "6c2db7f558a4a8deb9fe822583c1c5105f6c4e834dd0f9de8ad17a888ee9fe1d",
            "60eaf4d10009d1bd4a1aa555d337dae00f60421d72fee415b9139a021e7cb5d0",
        ],
    ),
    voice(
        "en_US-sam-medium",
        Lang::En,
        "Sam",
        Who::Neither,
        "United States",
        1.25,
        "en/en_US/sam/medium",
        [63221984, 6325, 496],
        [
            "c89f55564302e0d0e7e5baa0f45ab21d932018a334cfe6622abe46cc5713ac00",
            "d46b4a474fbb49e74818f90c1439d453e5203e0306ef6ed6d17319bc03b89cac",
            "d22abf79a44657ce39efecf64730bcabf479b2b430b18ffbcfffb95dd810d248",
        ],
    ),
    voice(
        "en_GB-alba-medium",
        Lang::En,
        "Alba",
        Who::Woman,
        "United Kingdom",
        1.2,
        "en/en_GB/alba/medium",
        [63221984, 6295, 501],
        [
            "1f9da809b6da1ef4190bb5dd6cce4f4af803274539e9cf9e0693085150bac3d7",
            "ed4b1f015a8aae5eb26d4bdeed7b712c660f5698a0dd954aa6df9c8be60b900b",
            "0190e1016a03c46c23f8e920f395a83fc82705ed1b49ba1ded185d7d8357dd6a",
        ],
    ),
    voice(
        "en_GB-cori-medium",
        Lang::En,
        "Cori",
        Who::Woman,
        "United Kingdom",
        1.3,
        "en/en_GB/cori/medium",
        [63221984, 6354, 1171],
        [
            "2e0a55e140de672aa19b182602b407607bd2e6c35fc6020c0b1516053c02e995",
            "7204f5ead17759278419129290e51ebb414f09f7ac6cd0e567532592956bbbac",
            "b1cdf93d1b0586941518677eb69c4ebd2db65573c57daeb7e45d3a658aae6cb8",
        ],
    ),
    voice(
        "en_GB-northern_english_male-medium",
        Lang::En,
        "Northern English",
        Who::Man,
        "United Kingdom",
        1.1,
        "en/en_GB/northern_english_male/medium",
        [63221984, 6267, 447],
        [
            "41199d55776c142c151e018cf77bea80ca5f01b7b834f81cd781df5b751bf2fb",
            "0159d481609238e47e31114496d004b86d7b49d1f95a81adfb6e5ff758d99013",
            "a27eec63b7d43f040b0a691c15a3d9a2aeceab266768290efcb30584a6af832f",
        ],
    ),
    voice(
        "en_GB-jenny_dioco-medium",
        Lang::En,
        "Jenny (Dioco)",
        Who::Woman,
        "Ireland",
        1.35,
        "en/en_GB/jenny_dioco/medium",
        [63221984, 6375, 475],
        [
            "62ba183a504cfcd8816ec1b50ee856ed318ccc9dd22fd0bedd7d839c95dfa20e",
            "2d28804145e37cf6b277d17417769a2c84f6e4157273678dfe495240cc6e00e9",
            "851f5b7ffe4b50ff3235192baef96a1943cda6b4bfa1c9badcf6cf78b6ffc292",
        ],
    ),
    voice(
        "nl_NL-ronnie-medium",
        Lang::Nl,
        "Ronnie",
        Who::Man,
        "Netherlands",
        1.0,
        "nl/nl_NL/ronnie/medium",
        [63221984, 6291, 423],
        [
            "c6b69203247c9ff9aaadf59ec51147fffb16bb2c2892eb92d5b75d2f9d096622",
            "bc75a8810d25fe8e12f44b70f5964913ab7ffbc253cf342d82ed8f112cc527b8",
            "2077f51d464729bea701f602b84dbf364f9ca0b27041b434edd44fddc4e4798e",
        ],
    ),
    voice(
        "nl_NL-pim-medium",
        Lang::Nl,
        "Pim",
        Who::Man,
        "Netherlands",
        1.0,
        "nl/nl_NL/pim/medium",
        [63221984, 6288, 420],
        [
            "1e1ed370c3b60ca734e525bdcd1f05f71b42bfb0a15693f1e89c012d72052d2a",
            "eaf09475a6b62191e2f3045202d63b9eb77d5f9769cf2de2f12d4d3c046bf3ac",
            "3f7439321a995ecd70fdf480d4702147abb06fc9deca6d195fe5b339fb2b6d15",
        ],
    ),
    voice(
        "nl_NL-alex-medium",
        Lang::Nl,
        "Alex",
        Who::Man,
        "Netherlands",
        1.0,
        "nl/nl_NL/alex/medium",
        [63221984, 6289, 420],
        [
            "758fa64ec461545972fc3e509511b48849c6f3f5c821ad55c71d9741d4352bdc",
            "01eb08f80975aa4643c267abed81e6289463bad77be7b5a96d1773385586519b",
            "07138cae7ed81849738f51254f648438f2f3e00bf3133d3b3024de2d04140bdb",
        ],
    ),
    voice(
        "nl_BE-nathalie-medium",
        Lang::Nl,
        "Nathalie",
        Who::Woman,
        "Belgium",
        1.0,
        "nl/nl_BE/nathalie/medium",
        [63221984, 6251, 455],
        [
            "2f12aea027806c24a0e9fb00080d2ee4cb0954604cc74e2fcdfe40b5d1015a09",
            "eb3acc456a61317d72c34a5ca97a047e60a6e7b8b31a9b9cb9318d5217374034",
            "f3a3d03509b055f587999b26a78813859c926a0a7da67dcc42bf02552ee7b9b4",
        ],
    ),
    voice(
        "nl_BE-flemishguy-medium",
        Lang::Nl,
        "Flemish Guy",
        Who::Man,
        "Belgium",
        1.0,
        "nl/nl_BE/flemishguy/medium",
        [63221984, 6253, 422],
        [
            "09bdb83402af60c587dbb672cbca7d60d5c7911e2105d41d5beb9532c2b5e2c4",
            "a7e68c357477390b63ff4690a66ee8e355bde98edbb91c49332943d89e57db43",
            "15308ef2d6d84033a0269cab826191f4776ad6208b4ff7fd9bb80a78283b8af5",
        ],
    ),
    voice(
        "nl_BE-rdh-medium",
        Lang::Nl,
        "RDH",
        Who::Man,
        "Belgium",
        1.0,
        "nl/nl_BE/rdh/medium",
        [63221984, 5457, 462],
        [
            "59fcf2d6037e1c12386e3d2cf6721c727f286cfeec9db5617407d3bfb4c32559",
            "83a5719c3cf138cc5fd4a9ad7d6752982a7fb5ccf94b6b6d4a9637bcee1b5d46",
            "f1d4eccf1292d42057550d5261e4d39959c02a7c509d8516da9f2ffd661ab8d6",
        ],
    ),
    voice(
        "de_DE-thorsten-medium",
        Lang::De,
        "Thorsten",
        Who::Man,
        "Germany",
        1.0,
        "de/de_DE/thorsten/medium",
        [63221984, 6455, 427],
        [
            "fd270eb3d1ebf91d763f8a0f949b1b1bebdfefaea18c3aaf8577dd34536e064f",
            "e5bb7410dcbbcc0be6f4544f6bc66612b315ab5cb3099ec44bb46d860bc7cca9",
            "c638118fb06eb07d59e60270097c250cf2de81a037320a8a6306fec652ad13b0",
        ],
    ),
    voice(
        "de_DE-kerstin-medium",
        Lang::De,
        "Kerstin",
        Who::Woman,
        "Germany",
        1.0,
        "de/de_DE/kerstin/medium",
        [63221984, 6390, 388],
        [
            "c56d70475fb99248a20e60dafbcd107475e60d7e01deec18ba65201d288d015d",
            "cf620f4fa16400f7e49d16b08fda3979d50f12d245870c0657e3b2e7ebf05081",
            "839e83403012b52b1507510f28da2e782654b25d618aa99cabae5ae1a5e1a3b3",
        ],
    ),
    voice(
        "fr_FR-gilles-medium",
        Lang::Fr,
        "Gilles",
        Who::Man,
        "France",
        1.0,
        "fr/fr_FR/gilles/medium",
        [63221984, 6390, 595],
        [
            "a1708d16f17f16739921c50bec68178483f5e345d2b98109e3e7043843825cd5",
            "e52bc9064a48cea72e32c638b43e761b51160a915dd34be3e63057836e576e8b",
            "75519cd6b98076499c31cb95000150ac06a2ccb81de63f3d21d42ceafa08082f",
        ],
    ),
    voice(
        "fr_FR-siwis-medium",
        Lang::Fr,
        "Siwis",
        Who::Woman,
        "France",
        1.0,
        "fr/fr_FR/siwis/medium",
        [63221984, 6369, 502],
        [
            "b1d946fd68d0347155fa59bce0a018924abbef3c1561181db45ca463d83963ef",
            "3b3efdbcdcae930c40d8255527170ec5c87bf05e510b67f53d75fd028df40f43",
            "f75d76ec577b5e7a49a7462883d31ef65383022387818a9a0b75bdaf90b9010c",
        ],
    ),
    voice(
        "es_ES-davefx-medium",
        Lang::Es,
        "Dave",
        Who::Man,
        "Spain",
        1.0,
        "es/es_ES/davefx/medium",
        [63221984, 6175, 418],
        [
            "d2c9224e122321aac3c33343957fff4d0f465226cb74c66b0f520ca3f8c0dd07",
            "7d82d069eccca0f87963bd23c33166fe1ef6d24a6b231543931bfe692397f256",
            "2d55d0d84100cde9d9ed88866c2625c89d333a45507d88aa8bae40f6de94c134",
        ],
    ),
    voice(
        "es_ES-carlfm-medium",
        Lang::Es,
        "Carl",
        Who::Man,
        "Spain",
        1.0,
        "es/es_ES/carlfm/medium",
        [63221984, 6246, 530],
        [
            "3daa45b7a637b68b2e36b4b195febd35ae5abc44388331a0af9bc4c377bb9c66",
            "34db96ea78ea8e9fa087e399bb5900a716bfaa43c7ec084fe6bf85368ea7bcbc",
            "23649a49fa513eae213930d6c9643ed4ee323eb9914a9d913b3bccc0a7723f89",
        ],
    ),
    voice(
        "it_IT-paola-medium",
        Lang::It,
        "Paola",
        Who::Woman,
        "Italy",
        1.0,
        "it/it_IT/paola/medium",
        [63221984, 6114, 452],
        [
            "f9b8658aa8c01f8280aa88488f6e7643a639b6225a81514c40440a01f6364a20",
            "10e46e8534dd2d4051f1534ba6542f189f854454acea44a6d45ff464a83260fa",
            "5213acedfdf04bacd511b8635697741a753aac40b769e64d9c52a58b56f78950",
        ],
    ),
    voice(
        "it_IT-serena-medium",
        Lang::It,
        "Serena",
        Who::Woman,
        "Italy",
        1.0,
        "it/it_IT/serena/medium",
        [63516051, 5254, 266],
        [
            "fe4e26b2c1236e2a44d2e295cad564d94a0d8b0a9fca1ccdfd70dd4af3116eb5",
            "14cb4995874138b2792ae07753b5540942124761af9ae6609f9b520f28837881",
            "1d0dbdc0182d19f6510fd3dcd2893587912a65f8cafe6da57754863f168bbe7e",
        ],
    ),
    voice(
        "pt_BR-cadu-medium",
        Lang::Pt,
        "Cadu",
        Who::Man,
        "Brazil",
        1.0,
        "pt/pt_BR/cadu/medium",
        [63221984, 6256, 420],
        [
            "d5a662e3f606d5a49dd29ba9ce90c304ae45dd9543f8b0c773bcb0de282499de",
            "28c27ae86debf5e304176c5be533bbb3a483e456f42272eeb7dbfede48dae741",
            "ccd97b4369f50e6fba3a4fb730643ef2675f87b43c5d22298404c58f8204a375",
        ],
    ),
    voice(
        "pt_BR-faber-medium",
        Lang::Pt,
        "Faber",
        Who::Man,
        "Brazil",
        1.0,
        "pt/pt_BR/faber/medium",
        [63221984, 6257, 456],
        [
            "75e913eb463db0b6ac7ddf68d3e4c9ac19ace36dc3b710a81039b448352b8ffc",
            "6b6801319e5a70aa4d75c63343515f55d1cd671ecd1ac511586bc16216812261",
            "a99caaa7e04fea58294ba4dea46a7ba07fa1f7902c6dff65b6ea2be0e98c5132",
        ],
    ),
    voice(
        "pt_BR-jeff-medium",
        Lang::Pt,
        "Jeff",
        Who::Man,
        "Brazil",
        1.0,
        "pt/pt_BR/jeff/medium",
        [63221984, 6256, 420],
        [
            "82ddcdb01a0342f078bd89ce2815eda27185818d15e15f06fb9a72ac3bce94e1",
            "8dc6e33760a02bc217ae83f8a8ede973c08b0e46c240f48f7f9fb9f0dbe45e0b",
            "a81ea309434fe2fa23ed89c8ae270bc8aa40908b14e182fae54c021cc368f7a8",
        ],
    ),
    voice(
        "pt_BR-edresson-medium",
        Lang::Pt,
        "Edresson",
        Who::Man,
        "Brazil",
        1.0,
        "pt/pt_BR/edresson/medium",
        [63221984, 6349, 484],
        [
            "823497d58c9af5972a5008a5aed25c25d73e6ad31413342a73993803967c0c6a",
            "44b9910549f9530e924049b8ef659d73f9d2f9ab50fd3a0b220c4a8736030652",
            "2f36d39612908af447222bf4809c1c1c7acec2f4b70dd24db424259e9f3c09b4",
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

/// Whether the voice `name` is in `dir`, whole: one of [`KNOWN`], or one
/// that was put there by hand.
pub fn here(name: &str, dir: &Path) -> bool {
    known(name).map_or_else(|| dir.join(format!("{name}.onnx")).is_file(), |k| k.present(dir))
}

/// The known voice called `name`.
pub fn known(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.name == name)
}

/// Removes what fetches that were stopped halfway left in `dir`: the parts
/// whose program no longer runs.
pub fn clear_parts(dir: &Path) {
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = file.file_name();
        let Some(of) = name.to_str().and_then(|n| n.strip_suffix(".part")) else { continue };
        let fetching = of.rsplit('.').next().and_then(|pid| pid.parse::<u32>().ok()).is_some_and(|pid| Path::new(&format!("/proc/{pid}")).exists());
        if !fetching {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// Fetches the voice `name` into `dir` unless it is there: each file is
/// written beside its place, checked, and only then moved there.
/// `progress` hears the bytes fetched so far and the total.
pub fn fetch(name: &str, dir: &Path, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, String> {
    let voice = known(name).ok_or_else(|| format!("no voice called {name}; known: {}", KNOWN.iter().map(|k| k.name).collect::<Vec<_>>().join(", ")))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    clear_parts(dir);
    let total = voice.size();
    let mut done = 0;
    for file in &voice.files {
        let path = voice.path(dir, file);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == file.size) {
            done += file.size;
            progress(done, total);
            continue;
        }
        let part = PathBuf::from(format!("{}.{}.part", path.display(), std::process::id()));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The first of a language is the one it speaks with unless told
    /// otherwise, so they stand together, and no two share a name or a place.
    #[test]
    fn every_language_has_its_voices_together() {
        let mut langs: Vec<Lang> = KNOWN.iter().map(|k| k.lang).collect();
        langs.dedup();
        assert_eq!(langs.len(), 7, "{langs:?}");
        for (i, k) in KNOWN.iter().enumerate() {
            assert!(k.name.starts_with(k.lang.code()), "{}", k.name);
            assert!((1.0..=1.6).contains(&k.pace), "{}", k.name);
            assert!(KNOWN[..i].iter().all(|o| o.name != k.name && (o.lang != k.lang || o.called != k.called)), "{}", k.name);
        }
        assert_eq!(default_voice(Lang::En), "en_US-mike-medium");
        assert_eq!(default_voice(Lang::Nl), "nl_NL-ronnie-medium");
    }

    /// A fetch that was stopped leaves a part of 63 MB; one that still runs
    /// keeps its own.
    #[test]
    fn parts_of_stopped_fetches_are_cleared() {
        let dir = std::env::temp_dir().join(format!("mike-voice-parts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let running = format!("a.onnx.{}.part", std::process::id());
        for name in ["a.onnx", "a.onnx.part", "b.onnx.4294967294.part", &running] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        clear_parts(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name().into_string().unwrap()).collect();
        left.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, ["a.onnx".to_owned(), running]);
    }
}
