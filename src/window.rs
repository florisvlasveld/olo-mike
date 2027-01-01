//! The socket Mike's window steers it by (docs/DESIGN.md, "The window's
//! protocol"): `mike listen` listens on
//! `$XDG_RUNTIME_DIR/mike/listen-SCREEN.sock` while it works on SCREEN.
//! What connects gets what Mike shows, as the overlay does, and what
//! [`Told`] adds; what it writes ([`Wish`]) is the person's: the key,
//! typed words, a button. `mike press` is the smallest of them.
//!
//! The lines are `overlay/src/wire.rs`, which the window builds too.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::fs::DirBuilderExt,
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use crate::overlay::Update;

#[path = "../overlay/src/wire.rs"]
mod wire;

pub use wire::{Change, Did, LONG, Memory, Ready, Somebody, Spent, Told, Trouble, Wish, is_long, socket_path};

/// The windows that follow Mike. Cloned handles share them.
#[derive(Clone, Default)]
pub struct Windows(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    /// Each window's lines, written by a thread of its own.
    to: Vec<mpsc::Sender<String>>,
    /// What a window that connects is told first.
    now: Told,
    /// The socket's file, taken away when Mike ends.
    path: Option<PathBuf>,
}

impl Windows {
    /// Listens on `path` for windows, on a thread of its own, and gives
    /// what they wish to `wished`. An error when another Mike listens there.
    pub fn listen(&self, path: &Path, wished: impl Fn(Wish) + Send + Sync + 'static) -> Result<(), String> {
        let told = |e: std::io::Error| format!("{}: {e}", path.display());
        if UnixStream::connect(path).is_ok() {
            return Err("another Mike already listens for this screen".into());
        }
        if let Some(dir) = path.parent() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(told)?;
        }
        // Left behind by a Mike that was killed.
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(told(e)),
            _ => {}
        }
        let listener = UnixListener::bind(path).map_err(told)?;
        self.0.lock().unwrap().path = Some(path.to_owned());
        let (all, wished) = (self.0.clone(), Arc::new(wished));
        thread::Builder::new()
            .name("mike-windows".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    connected(&all, stream, wished.clone());
                }
            })
            .map(drop)
            .map_err(told)
    }

    /// Mike ends: the socket goes, so nothing finds it any more.
    pub fn close(&self) {
        if let Some(path) = self.0.lock().unwrap().path.take() {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Whether any window follows now.
    pub fn anyone(&self) -> bool {
        !self.0.lock().unwrap().to.is_empty()
    }

    /// Shows `update` in the windows. Never waits.
    pub fn show(&self, update: &Update) {
        self.send(&mut self.0.lock().unwrap(), &update.line());
    }

    /// Tells the windows something. What says how Mike stands now
    /// (`ready`, `listens_to`, `spent`, `diary`) is told to later windows too.
    pub fn tell(&self, told: Told) {
        let mut inner = self.0.lock().unwrap();
        let line = serde_json::to_string(&told).unwrap_or_default();
        inner.now.ready = told.ready.or(inner.now.ready.take());
        inner.now.listens_to = told.listens_to.or(inner.now.listens_to.take());
        inner.now.spent = told.spent.or(inner.now.spent.take());
        inner.now.diary = told.diary.or(inner.now.diary.take());
        self.send(&mut inner, &line);
    }

    fn send(&self, inner: &mut Inner, line: &str) {
        inner.to.retain(|w| w.send(line.to_owned()).is_ok());
    }
}

/// A window connected: its lines are written on one thread and its wishes
/// read on another, so that no window holds Mike up.
fn connected(all: &Arc<Mutex<Inner>>, stream: UnixStream, wished: Arc<impl Fn(Wish) + Send + Sync + 'static>) {
    let Ok(mut writer) = stream.try_clone() else { return };
    // (A window that takes nothing for this long is let go.)
    let _ = writer.set_write_timeout(Some(Duration::from_secs(2)));
    let (to, lines) = mpsc::channel::<String>();
    {
        let mut inner = all.lock().unwrap();
        let _ = to.send(serde_json::to_string(&inner.now).unwrap_or_default());
        inner.to.push(to);
    }
    let _ = thread::Builder::new().name("mike-window-lines".into()).spawn(move || {
        for line in lines {
            if writer.write_all(format!("{line}\n").as_bytes()).is_err() {
                break;
            }
        }
        let _ = writer.shutdown(std::net::Shutdown::Both);
    });
    let _ = thread::Builder::new().name("mike-window-wishes".into()).spawn(move || {
        let mut controls = false;
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str(&line) {
                Ok(wish) => {
                    if let Wish::Control(on) = wish {
                        controls = on;
                    }
                    wished(wish);
                }
                Err(e) => eprintln!("mike: a window's line it can't read: {e}"),
            }
        }
        // (Gone, it controls nothing any more.)
        if controls {
            wished(Wish::Control(false));
        }
    });
}

/// Sends `wishes` to the Mike that listens for `screen`.
pub fn wish(screen: &str, wishes: &[Wish]) -> Result<(), String> {
    let mut stream = UnixStream::connect(socket_path(screen)).map_err(|_| format!("no Mike listens for screen “{screen}”"))?;
    let lines: String = wishes.iter().map(|w| serde_json::to_string(w).unwrap_or_default() + "\n").collect();
    stream.write_all(lines.as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(stream: &UnixStream) -> impl Iterator<Item = String> + use<> {
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok)
    }

    /// A window that connects late learns how Mike stands, sees what it
    /// does from then on, and what it wishes arrives; a second Mike is
    /// refused, and one that was killed leaves nothing in the way.
    #[test]
    fn a_window_follows_mike_and_steers_it() {
        let dir = std::env::temp_dir().join(format!("mike-window-{}", std::process::id()));
        let path = dir.join("listen-x.sock");
        std::fs::create_dir_all(&dir).unwrap();
        drop(UnixListener::bind(&path).unwrap());
        assert!(path.exists(), "a socket left behind");
        let (tx, wished) = mpsc::channel();
        let windows = Windows::default();
        windows.listen(&path, move |w| drop(tx.send(w))).unwrap();
        assert!(Windows::default().listen(&path, |_| {}).is_err(), "one Mike a screen");

        windows.tell(Told { ready: Some(Ready { screen: "x".into(), name: "Mike".into(), ends_by_itself: true, ..Ready::default() }), listens_to: Some("key".into()), ..Told::default() });
        windows.tell(Told { listens_to: Some("name".into()), ..Told::default() });
        let mut window = UnixStream::connect(&path).unwrap();
        let mut told = lines(&window);
        let first: Told = serde_json::from_str(&told.next().unwrap()).unwrap();
        assert_eq!((first.ready.map(|r| r.name).as_deref(), first.listens_to.as_deref()), (Some("Mike"), Some("name")));

        windows.show(&Update::Listening { words: String::new() });
        assert_eq!(told.next().unwrap(), r#"{"state":"listening","words":""}"#);
        window.write_all(b"{\"key\":true}\nnonsense\n\"cancel\"\n{\"say\":\"stop\"}\n").unwrap();
        let got: Vec<Wish> = (0..3).map(|_| wished.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert_eq!(got, [Wish::Key(true), Wish::Cancel, Wish::Say("stop".into())]);
        // One that goes while the person has control there has it no longer.
        window.write_all(b"{\"control\":true}\n").unwrap();
        assert_eq!(wished.recv_timeout(Duration::from_secs(5)).unwrap(), Wish::Control(true));
        // (What was asked of one window isn't for the next.)
        windows.tell(Told { control: Some(true), ..Told::default() });
        assert_eq!(told.next().unwrap(), r#"{"control":true}"#);
        window.shutdown(std::net::Shutdown::Both).unwrap();
        assert_eq!(wished.recv_timeout(Duration::from_secs(5)).unwrap(), Wish::Control(false));
        let first: Told = serde_json::from_str(&lines(&UnixStream::connect(&path).unwrap()).next().unwrap()).unwrap();
        assert_eq!(first.control, None);
        windows.close();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
