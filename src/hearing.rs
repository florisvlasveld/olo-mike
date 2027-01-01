//! Which speech model hears: the small one (`quick`) or the larger one
//! (`accurate`), as `listen.hears_with` says. One that was chosen and isn't on this
//! computer is downloaded while the other hears (docs/MEASURED.md, "Hearing
//! people", has what each does).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::ear::{Ear, model_folders};
use crate::settings::{self, HearsWith, Named as _};

/// A speech model a person can choose, and the files it comes in.
pub struct Model {
    pub which: HearsWith,
    /// The best first. The last is the one that is downloaded.
    files: &'static [Kind],
}

/// One file of it, and what it took on the computer Mike was made on.
struct Kind {
    file: &'static str,
    /// Seconds for a command, and GB of memory.
    takes: f64,
    memory: f64,
}

/// What is downloaded.
struct Download {
    /// Where it is, after [`FROM`].
    path: &'static str,
    size: u64,
    sha256: &'static str,
}

const QUICK: Model = Model { which: HearsWith::Quick, files: &[Kind { file: "cohere-transcribe-2.0-nano-Q8_0.gguf", takes: 0.1, memory: 0.6 }] };
/// (The first is another app's, or the person's own: it is a little quicker,
/// and a gigabyte more to download.)
const ACCURATE: Model = Model {
    which: HearsWith::Accurate,
    files: &[Kind { file: "cohere-transcribe-2.0-Q8_0.gguf", takes: 0.3, memory: 2.4 }, Kind { file: "cohere-transcribe-2.0-Q4_K_M.gguf", takes: 0.4, memory: 1.5 }],
};
const MODELS: [&Model; 2] = [&QUICK, &ACCURATE];

const FROM: &str = "https://huggingface.co/handy-computer";
/// Asked for this much at a time: a download that was cut off goes on where it
/// was, and one that hangs is noticed.
const PIECE: u64 = 16 << 20;
/// For a piece: about a megabit a second.
const PATIENCE: Duration = Duration::from_secs(150);
/// What stays free beside it.
const ROOM: u64 = 500 << 20;
/// How long to wait before each new try; the last goes on.
const AGAIN: [u64; 5] = [2, 5, 15, 60, 600];

impl Model {
    pub fn of(which: HearsWith) -> Option<&'static Model> {
        MODELS.into_iter().find(|m| m.which == which)
    }

    fn name(&self) -> &'static str {
        self.which.name()
    }

    /// Its file on this computer.
    pub fn here(&self) -> Option<PathBuf> {
        self.found().map(|(_, path)| path)
    }

    fn found(&self) -> Option<(&'static Kind, PathBuf)> {
        let folders = model_folders();
        self.files.iter().find_map(|k| folders.iter().map(|f| f.join(k.file)).find(|p| p.is_file()).map(|p| (k, p)))
    }

    fn download(&self) -> &'static Download {
        match self.which {
            HearsWith::Accurate => &Download {
                path: "cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q4_K_M.gguf",
                size: 1_404_711_296,
                sha256: "27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890",
            },
            _ => &Download {
                path: "cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",
                size: 527_797_280,
                sha256: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
            },
        }
    }

    /// Where it comes, and where it is until all of it is there.
    fn places(&self) -> (PathBuf, PathBuf) {
        let [mikes, _] = model_folders();
        let file = self.files[self.files.len() - 1].file;
        (mikes.join(file), mikes.join(format!("{file}.part")))
    }

    /// How much of it has come, while a Mike downloads it.
    fn coming(&self) -> Option<u64> {
        let part = File::open(self.places().1).ok()?;
        part.try_lock_shared().is_err().then(|| part.metadata().map_or(0, |m| m.len()))
    }

    /// Downloads it unless it is here. `progress` hears how much there is so
    /// far.
    pub fn fetch(&self, progress: impl FnMut(u64, u64)) -> Result<PathBuf, Trouble> {
        if let Some(path) = self.here() {
            return Ok(path);
        }
        let from = std::env::var("MIKE_MODELS_FROM").ok().filter(|f| crate::providers::here(f));
        let (d, (path, part)) = (self.download(), self.places());
        fetch(&format!("{}/{}", from.as_deref().unwrap_or(FROM), d.path), d.size, d.sha256, &part, &path, progress)?;
        Ok(path)
    }
}

/// Why a model isn't here yet.
#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// It can go better later, and goes on from there.
    Later(String),
    /// Another Mike is at it.
    Busy,
    /// It takes this many bytes more than there are.
    Room,
    /// What came isn't the file that was expected.
    Wrong,
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Trouble::Later(why) => write!(f, "{why}. What came is kept: try it again later"),
            Trouble::Busy => write!(f, "another Mike is downloading it"),
            Trouble::Room => write!(f, "there is no room for it on the disk"),
            Trouble::Wrong => write!(f, "what came isn't the file that was expected"),
        }
    }
}

/// What a person chose that isn't here.
pub fn missing() -> Option<&'static Model> {
    let listen = &settings::get().listen;
    Model::of(listen.hears_with).filter(|m| listen.speech_model.is_none() && m.here().is_none())
}

/// The model to hear with; none when it is for [`Ear::find_model`] to find
/// one.
pub fn chosen() -> Option<PathBuf> {
    Model::of(settings::get().listen.hears_with)?.here()
}

/// Downloads what the person chose, for as long as that takes, and loads it.
/// `tell` gets a sentence for them when it can't be had (now).
pub fn come(tell: impl Fn(&str)) -> Option<Ear> {
    clear();
    let model = missing()?;
    let (mut tries, mut had) = (0, 0);
    let path = loop {
        let mut got = had;
        eprintln!("mike: downloading the speech model {}", model.name());
        match model.fetch(|now, _| got = now) {
            Ok(path) => break path,
            // (That one tells how it goes.)
            Err(Trouble::Busy) => {}
            Err(Trouble::Later(why)) => {
                eprintln!("mike: the speech model {} doesn't come: {why}", model.name());
                // (What goes on slowly isn't a try that failed.)
                tries = if got > had { 0 } else { tries + 1 };
                if tries == 3 {
                    tell("The speech model you chose can't be downloaded now. I go on trying, and hear with the one that is here.");
                }
            }
            Err(Trouble::Room) => {
                tell(&format!("There is no room for the speech model you chose. It takes {} GB.", gigabytes(model.download().size)));
                return None;
            }
            Err(Trouble::Wrong) => {
                tell("The speech model you chose can't be used: what was downloaded isn't the right file.");
                return None;
            }
        }
        had = got;
        std::thread::sleep(Duration::from_secs(AGAIN[tries.min(AGAIN.len() - 1)]));
        if model.here().is_some() {
            break model.here()?;
        }
    };
    match Ear::load(&path) {
        Ok(ear) => {
            tell("The speech model you chose is here. I hear with it from now on.");
            Some(ear)
        }
        Err(e) => {
            eprintln!("mike: {e}");
            tell("The speech model you chose can't be used: what was downloaded isn't the right file.");
            None
        }
    }
}

/// What was begun of a model that isn't wanted any more goes.
fn clear() {
    let wanted = missing().map(|m| m.which);
    for m in MODELS.into_iter().filter(|m| Some(m.which) != wanted) {
        let part = m.places().1;
        if File::open(&part).is_ok_and(|f| f.try_lock().is_ok()) {
            let _ = std::fs::remove_file(part);
        }
    }
}

/// `1.4`, as a person reads it.
fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9)
}

/// What Mike's window shows: the two to choose from, which one hears now (or
/// the file that does, when it is neither) and what comes.
pub fn about() -> Value {
    let now = Ear::find_model().ok();
    let which = MODELS.into_iter().find(|m| now.is_some() && m.files.iter().any(|k| now.as_deref().and_then(Path::file_name) == Some(k.file.as_ref())));
    let models = MODELS.map(|m| {
        let kind = m.found().map_or(&m.files[m.files.len() - 1], |(k, _)| k);
        json!({ "name": m.name(), "here": m.here().is_some(), "takes": kind.takes, "memory": kind.memory, "size": m.download().size, "got": m.coming() })
    });
    let own = now.filter(|_| which.is_none()).and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    json!({ "now": which.map(|m| m.name()), "own": own, "models": models })
}

fn later(what: &Path) -> impl Fn(std::io::Error) -> Trouble {
    let what = what.display().to_string();
    move |e| Trouble::Later(format!("{what}: {e}"))
}

/// Gets what is at `url` to `path`, by way of `part`, which is there again
/// when it was cut off.
fn fetch(url: &str, size: u64, sha256: &str, part: &Path, path: &Path, mut progress: impl FnMut(u64, u64)) -> Result<(), Trouble> {
    let folder = part.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(later(folder))?;
    let mut out = File::options().read(true).write(true).create(true).truncate(false).open(part).map_err(later(part))?;
    out.try_lock().map_err(|_| Trouble::Busy)?;
    let mut got = out.metadata().map_err(later(part))?.len();
    if got > size {
        out.set_len(0).map_err(later(part))?;
        got = 0;
    }
    if free(folder).is_some_and(|free| free < size - got + ROOM) {
        return Err(Trouble::Room);
    }
    let here = crate::providers::here(url);
    let mut config =
        ureq::Agent::config_builder().https_only(!here).timeout_connect(Some(Duration::from_secs(10))).timeout_global(Some(PATIENCE)).user_agent(concat!("mike/", env!("CARGO_PKG_VERSION")));
    if here {
        config = config.proxy(None);
    }
    let agent: ureq::Agent = config.build().into();
    progress(got, size);
    while got < size {
        let end = size.min(got + PIECE);
        let mut reply = agent.get(url).header("range", format!("bytes={got}-{}", end - 1)).call().map_err(|e| Trouble::Later(e.to_string()))?;
        // (A server that knows no pieces begins at the beginning.)
        let (from, most) = if reply.status().as_u16() == 206 { (got, end - got) } else { (0, size) };
        out.set_len(from).and_then(|()| out.seek(SeekFrom::Start(from)).map(drop)).map_err(later(part))?;
        got = from;
        let mut body = reply.body_mut().with_config().limit(u64::MAX).reader().take(most);
        let mut buf = vec![0; 1 << 16];
        loop {
            let n = body.read(&mut buf).map_err(|e| Trouble::Later(e.to_string()))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(later(part))?;
            got += n as u64;
            progress(got, size);
        }
        if got < from + most {
            return Err(Trouble::Later("it stopped halfway".into()));
        }
    }
    out.sync_all().map_err(later(part))?;
    out.seek(SeekFrom::Start(0)).map_err(later(part))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 20];
    loop {
        match out.read(&mut buf).map_err(later(part))? {
            0 => break,
            n => hash.update(&buf[..n]),
        }
    }
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sum != sha256 {
        let _ = std::fs::remove_file(part);
        return Err(Trouble::Wrong);
    }
    std::fs::rename(part, path).map_err(later(path))
}

/// How many bytes can still be written in `folder`.
fn free(folder: &Path) -> Option<u64> {
    let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` ends in a zero, and `stat` is read only when it was
    // filled in.
    let stat = unsafe { (libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) == 0).then(|| stat.assume_init())? };
    Some(stat.f_bavail as u64 * stat.f_frsize as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A server with `file`, which knows pieces or doesn't, and hangs up after
    /// `breaks` bytes of its first answer. It keeps the ranges it was asked for.
    fn serves(file: &'static [u8], pieces: bool, breaks: usize) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.gguf", server.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let ranges = asked.clone();
        std::thread::spawn(move || {
            for stream in server.incoming() {
                let mut stream = stream.unwrap();
                let lines: Vec<String> = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
                let range = lines.iter().find_map(|l| Some(l.to_lowercase().strip_prefix("range: bytes=")?.to_owned())).unwrap();
                let (from, to) = range.split_once('-').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
                let first = {
                    let mut r = ranges.lock().unwrap();
                    r.push(range);
                    r.len() == 1
                };
                let (status, body) = if pieces { ("206 Partial Content", &file[from..=to]) } else { ("200 OK", file) };
                let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body[..if first { breaks.min(body.len()) } else { body.len() }]);
            }
        });
        (url, asked)
    }

    fn folder(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mike-hearing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (dir.join("m.gguf.part"), dir.join("m.gguf"), dir)
    }

    const FILE: &[u8] = b"every word of it";
    const SUM: &str = "8953a1cefb528a58cad204497325009a18854364bfabf4293defb5e54768cce3";

    #[test]
    fn a_download_goes_on_where_it_was_cut_off() {
        for (name, pieces, ranges) in [("pieces", true, ["0-15", "6-15"]), ("whole", false, ["0-15", "6-15"])] {
            let (url, asked) = serves(FILE, pieces, 6);
            let (part, path, dir) = folder(name);
            let size = FILE.len() as u64;
            assert!(matches!(fetch(&url, size, SUM, &part, &path, |_, _| ()), Err(Trouble::Later(_))), "{name}");
            assert_eq!(std::fs::read(&part).unwrap(), FILE[..6], "{name}: what came is kept");
            let mut seen = Vec::new();
            fetch(&url, size, SUM, &part, &path, |got, of| seen.push((got, of))).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), FILE, "{name}");
            assert!(!part.exists(), "{name}");
            assert_eq!((seen[0], *seen.last().unwrap()), ((6, size), (size, size)), "{name}");
            assert_eq!(*asked.lock().unwrap(), ranges, "{name}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn another_file_than_the_one_expected_is_not_kept() {
        let (url, _) = serves(b"some other words", true, usize::MAX);
        let (part, path, dir) = folder("wrong");
        assert_eq!(fetch(&url, FILE.len() as u64, SUM, &part, &path, |_, _| ()), Err(Trouble::Wrong));
        assert!(!part.exists() && !path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn one_mike_downloads_it_and_none_without_room() {
        let (url, asked) = serves(FILE, true, usize::MAX);
        let (part, path, dir) = folder("busy");
        std::fs::create_dir_all(&dir).unwrap();
        let other = File::create(&part).unwrap();
        other.lock().unwrap();
        assert_eq!(fetch(&url, FILE.len() as u64, SUM, &part, &path, |_, _| ()), Err(Trouble::Busy));
        drop(other);
        assert_eq!(fetch(&url, 1 << 60, SUM, &part, &path, |_, _| ()), Err(Trouble::Room));
        assert!(asked.lock().unwrap().is_empty(), "neither asks for anything");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What is downloaded is one of the files the model is known by.
    #[test]
    fn each_model_downloads_its_last_file() {
        for m in MODELS {
            let d = m.download();
            assert_eq!(Path::new(d.path).file_name().unwrap(), m.files[m.files.len() - 1].file);
            assert!(d.sha256.len() == 64 && Model::of(m.which).is_some_and(|o| o.which == m.which), "{}", m.name());
            assert!((d.size as f64 / 1e9) < m.files[m.files.len() - 1].memory, "{}", m.name());
        }
        assert!(Model::of(HearsWith::Any).is_none());
        assert_eq!(gigabytes(1_404_711_296), "1.4");
    }
}
