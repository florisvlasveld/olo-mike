//! The overlay's socket: Hark connects to it and writes one JSON object a
//! line; the person's clicks go back on the same connection. Each
//! connection is a Hark of its own (`hark listen`, a `hark say` beside
//! it), numbered from 1: what it shows is its own (`model`).
//!
//! A thread waits for connections and one reads each; what they read
//! goes to the window as a message, so the window's looper never waits on
//! the socket. Clicks are written by a thread of each connection's own.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::mpsc,
};

use crate::protocol::{Event, Line};

/// What the socket tells the window.
#[derive(Clone)]
pub enum Heard {
    /// Hark connected (connection `n`): its clicks go to `to`.
    Connected(u64, mpsc::Sender<Event>),
    /// A line from connection `n`.
    Line(u64, Box<Line>),
    /// Connection `n` ended.
    Gone(u64),
}

/// Listens on `path`, or says why it can't. A socket there that answers
/// is another overlay's, which Hark is already using: `Ok(None)`. One
/// that doesn't is left over from an overlay that ended, and is replaced.
pub fn bind(path: &Path) -> std::io::Result<Option<UnixListener>> {
    if UnixStream::connect(path).is_ok() {
        return Ok(None);
    }
    if let Some(dir) = path.parent() {
        use std::os::unix::fs::DirBuilderExt as _;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    UnixListener::bind(path).map(Some)
}

/// Serves `listener` on threads of its own, telling `tell` what it hears,
/// until `tell` says the window has gone.
pub fn serve(listener: UnixListener, path: PathBuf, tell: impl Fn(Heard) -> bool + Send + Sync + Clone + 'static) {
    let spawned = std::thread::Builder::new().name("hark-socket".into()).spawn(move || {
        for (n, stream) in (1u64..).zip(listener.incoming()) {
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("hark-overlay: a connection failed: {e}");
                    continue;
                }
            };
            let writer = match stream.try_clone() {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("hark-overlay: can't answer on {}: {e}", path.display());
                    continue;
                }
            };
            let (clicks, clicked) = mpsc::channel::<Event>();
            let _ = std::thread::Builder::new().name("hark-clicks".into()).spawn(move || write_events(writer, clicked));
            if !tell(Heard::Connected(n, clicks)) {
                break;
            }
            let tell = tell.clone();
            let _ = std::thread::Builder::new().name("hark-lines".into()).spawn(move || {
                read_lines(n, stream, &tell);
                tell(Heard::Gone(n));
            });
        }
    });
    if let Err(e) = spawned {
        eprintln!("hark-overlay: can't listen: {e}");
    }
}

/// Reads connection `n`'s lines until it ends, each one that reads as a
/// [`Line`] told; one that doesn't is said on stderr and passed over.
fn read_lines(n: u64, stream: UnixStream, tell: &impl Fn(Heard) -> bool) {
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Line>(&line) {
            Ok(l) => {
                if !tell(Heard::Line(n, Box::new(l))) {
                    return;
                }
            }
            Err(e) => eprintln!("hark-overlay: a line it can't read ({e}): {}", line.chars().take(200).collect::<String>()),
        }
    }
}

/// Writes each click back, a line each, until the connection or the
/// window goes.
fn write_events(mut stream: UnixStream, clicked: mpsc::Receiver<Event>) {
    for event in clicked {
        let Ok(mut line) = serde_json::to_string(&event) else { continue };
        line.push('\n');
        if stream.write_all(line.as_bytes()).is_err() {
            return;
        }
    }
}
