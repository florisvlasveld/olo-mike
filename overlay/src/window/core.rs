//! Mike itself, run by the window: `mike listen --window` on the screen it
//! acts on, which is started first when it isn't running. The window
//! steers it over its socket (`wire.rs`); Mike quits when its input ends,
//! so it never outlives the window's program.

use olo_kit::tr;
use std::{
    collections::VecDeque,
    io::{BufRead as _, BufReader, Write as _},
    os::unix::net::UnixStream,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::{
    protocol::Line,
    wire::{self, Told, Wish},
};

/// What the window's program learns of Mike.
pub enum Said {
    /// It is being started: what is waited for.
    Starting(String),
    /// The overlay's lines, and what a window needs besides them.
    Line(Box<Line>),
    Told(Box<Told>),
    /// It has ended by itself: why.
    Ended(String),
}

/// Mike's own program: `$MIKE_PROGRAM`, else beside this one (as it is
/// built), else in `../lib/mike` (as it is installed), else on the `PATH`.
pub fn program() -> PathBuf {
    if let Some(named) = std::env::var_os("MIKE_PROGRAM") {
        return named.into();
    }
    let me = std::env::current_exe().unwrap_or_default();
    let beside = me.with_file_name("mike-core");
    let installed = me.parent().and_then(|bin| bin.parent()).map(|prefix| prefix.join("lib/mike/mike-core"));
    [Some(beside), installed].into_iter().flatten().find(|p| p.is_file()).unwrap_or_else(|| "mike-core".into())
}

/// The one Mike this window runs.
#[derive(Clone)]
pub struct Core {
    screen: String,
    /// More for `mike listen` (`--dry-run`, for trying the window).
    args: Vec<String>,
    now: Arc<Mutex<Now>>,
    tell: Arc<dyn Fn(Said) + Send + Sync>,
}

#[derive(Default)]
struct Now {
    child: Option<Child>,
    to: Option<UnixStream>,
    /// Which start this is: what an earlier one still says is old news.
    start: u64,
}

impl Core {
    pub fn new(screen: String, args: Vec<String>, tell: impl Fn(Said) + Send + Sync + 'static) -> Core {
        Core { screen, args, now: Default::default(), tell: Arc::new(tell) }
    }

    /// Starts Mike, ending the one that runs: also how new settings take
    /// effect, which it reads once.
    pub fn start(&self) {
        let (old, start) = {
            let mut now = self.now.lock().unwrap();
            now.start += 1;
            now.to = None;
            (now.child.take(), now.start)
        };
        let me = self.clone();
        let _ = std::thread::Builder::new().name("mike-core".into()).spawn(move || {
            if let Some(old) = old {
                end(old);
            }
            let ended = me.run(start);
            if me.is(start) {
                (me.tell)(Said::Ended(ended));
            }
        });
    }

    /// Ends Mike, and waits for it. Not on a window's thread.
    pub fn stop(&self) {
        let old = {
            let mut now = self.now.lock().unwrap();
            now.start += 1;
            now.to = None;
            now.child.take()
        };
        if let Some(old) = old {
            end(old);
        }
    }

    pub fn screen(&self) -> &str {
        &self.screen
    }

    /// Tells Mike what the person wants; nothing while it isn't running.
    pub fn wish(&self, wish: Wish) {
        let Ok(line) = serde_json::to_string(&wish) else { return };
        if let Some(to) = &mut self.now.lock().unwrap().to {
            let _ = to.write_all(format!("{line}\n").as_bytes());
        }
    }

    /// A tap of the key.
    pub fn tap(&self) {
        self.wish(Wish::Key(true));
        self.wish(Wish::Key(false));
    }

    fn is(&self, start: u64) -> bool {
        self.now.lock().unwrap().start == start
    }

    /// Runs Mike until it ends: why it did.
    fn run(&self, start: u64) -> String {
        let say = |what: &str| (self.tell)(Said::Starting(what.to_owned()));
        say(tr!("Starting its screen…"));
        if let Err(e) = start_screen(&self.screen) {
            return e;
        }
        say(tr!("Loading the speech model…"));
        let mike = program();
        let mut command = Command::new(&mike);
        command.args(["listen", "--window", "--screen", &self.screen]).args(&self.args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return tr!("{} can’t be started: {}.", mike.display(), e),
        };
        // (Its last words say why, when it ends.)
        let last = Arc::new(Mutex::new(VecDeque::new()));
        let reader = child.stderr.take().map(|err| {
            let last = last.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    eprintln!("{line}");
                    let mut last = last.lock().unwrap();
                    last.push_back(line);
                    if last.len() > 20 {
                        last.pop_front();
                    }
                }
            })
        });
        let to = connect(&wire::socket_path(&self.screen), &mut child);
        {
            let mut now = self.now.lock().unwrap();
            if now.start != start {
                drop(now);
                end(child);
                return String::new();
            }
            now.to = to.as_ref().and_then(|t| t.try_clone().ok());
            now.child = Some(child);
        }
        if let Some(from) = to {
            for line in BufReader::new(from).lines().map_while(Result::ok) {
                // (A line is the overlay's, or one of the window's own.)
                if let Ok(told) = serde_json::from_str::<Told>(&line)
                    && told != Told::default()
                {
                    (self.tell)(Said::Told(Box::new(told)));
                } else if let Ok(line) = serde_json::from_str::<Line>(&line) {
                    (self.tell)(Said::Line(Box::new(line)));
                }
                if !self.is(start) {
                    return String::new();
                }
            }
        }
        let child = {
            let mut now = self.now.lock().unwrap();
            if now.start != start {
                return String::new();
            }
            now.to = None;
            now.child.take()
        };
        if let Some(child) = child {
            end(child);
        }
        if let Some(reader) = reader {
            let _ = reader.join();
        }
        let last = last.lock().unwrap();
        let why = last.iter().rev().find_map(|l| l.strip_prefix("mike: ")).or(last.back().map(String::as_str)).unwrap_or("it ended without saying why");
        sentence(why)
    }
}

/// `why` as a sentence of its own.
pub fn sentence(why: &str) -> String {
    let why = why.trim().trim_end_matches('.');
    let mut c = why.chars();
    c.next().map(|f| f.to_uppercase().chain(c).chain(['.']).collect()).unwrap_or_default()
}

/// Ends Mike as its own quit does: its input ends. One that is busy for
/// longer than a few seconds is killed.
fn end(mut child: Child) {
    drop(child.stdin.take());
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Mike's socket, once it listens there; none when it ended first.
fn connect(path: &std::path::Path, child: &mut Child) -> Option<UnixStream> {
    let until = Instant::now() + Duration::from_secs(20);
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        if let Ok(stream) = UnixStream::connect(path) {
            return Some(stream);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Starts Agent Screen `name` unless it runs.
fn start_screen(name: &str) -> Result<(), String> {
    if olo_screen_pane::screens::get(name).is_ok() {
        return Ok(());
    }
    let out = Command::new("olo-screen").args(["start", name]).stdin(Stdio::null()).output().map_err(|e| tr!("{} can’t be started: {}.", "olo-screen", e))?;
    if out.status.success() { Ok(()) } else { Err(tr!("The screen “{}” didn’t start. {}", name, sentence(&String::from_utf8_lossy(&out.stderr)))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Mike says as it ends reads as a sentence in the window.
    #[test]
    fn why_it_ended_reads_as_a_sentence() {
        assert_eq!(sentence("another Mike already listens for this screen"), "Another Mike already listens for this screen.");
        assert_eq!(sentence("PipeWire didn't answer in 5 s.\n"), "PipeWire didn't answer in 5 s.");
        assert_eq!(sentence(""), "");
    }
}
