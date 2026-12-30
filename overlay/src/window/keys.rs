//! The shortcut that talks to Hark from anywhere: taken from Olo for as
//! long as the window's program runs (app_server's `GrabKeys`, which tells
//! both when it goes down and when it comes up), and chosen by pressing it
//! (`RecordShortcut`, as Preferences records its own).
//!
//! Olo's own shortcuts come first, and so do the keys for the computer
//! itself: the microphone key of an Apple keyboard (F5) mutes the
//! microphone before any program sees it. With Fn it is F5, which can be
//! taken.

use std::{
    os::unix::net::UnixStream,
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};

use olo_protocol::{Client, Event, EventKind, Reply, Request, shortcuts::Chord};

/// What became of the shortcut.
pub enum Pressed {
    /// It went down, or came up.
    Key(bool),
    /// Olo gave it, or didn't.
    Taken(bool),
}

#[derive(Default)]
struct Now {
    /// The keys wanted, as a [`Chord`] is written; empty for none.
    keys: String,
    /// Counts what was asked for.
    asked: u64,
    /// The connection that holds the keys: shut, it lets them go.
    held: Option<UnixStream>,
}

/// The shortcut, held on a thread of its own.
#[derive(Clone)]
pub struct Shortcut(Arc<(Mutex<Now>, Condvar)>);

impl Shortcut {
    pub fn new(tell: impl Fn(Pressed) + Send + 'static) -> Shortcut {
        let me = Shortcut(Default::default());
        let held = me.clone();
        let _ = std::thread::Builder::new().name("hark-shortcut".into()).spawn(move || held.hold(tell));
        me
    }

    /// Takes `keys` in place of what it had; empty: none.
    pub fn set(&self, keys: &str) {
        let mut now = self.0.0.lock().unwrap();
        keys.clone_into(&mut now.keys);
        now.asked += 1;
        if let Some(held) = now.held.take() {
            let _ = held.shutdown(std::net::Shutdown::Both);
        }
        self.0.1.notify_all();
    }

    fn hold(&self, tell: impl Fn(Pressed)) {
        // The last keys Olo answered for: nothing to do until others are asked.
        let mut done = 0;
        loop {
            let (keys, asked) = {
                let now = self.0.1.wait_while(self.0.0.lock().unwrap(), |n| n.asked == done || n.keys.is_empty()).unwrap();
                (now.keys.clone(), now.asked)
            };
            match self.take(&keys, asked) {
                Some(mut client) => {
                    tell(Pressed::Taken(true));
                    let mut down = false;
                    while let Ok(reply) = client.read() {
                        if let Reply::Event { event: Event::KeyGrab { pressed, .. } } = reply
                            && pressed != down
                        {
                            down = pressed;
                            tell(Pressed::Key(pressed));
                        }
                    }
                    // Let go while down: nobody will say it came up.
                    if down {
                        tell(Pressed::Key(false));
                    }
                }
                None => {
                    if self.0.0.lock().unwrap().asked == asked {
                        tell(Pressed::Taken(false));
                        done = asked;
                    }
                }
            }
            // (app_server started again, for an upgrade: it is back soon.)
            let now = self.0.0.lock().unwrap();
            let _ = self.0.1.wait_timeout_while(now, Duration::from_millis(500), |n| n.asked == asked);
        }
    }

    /// The connection that holds `keys`, if Olo gives them. When Olo can't
    /// be reached it is asked again.
    fn take(&self, keys: &str, asked: u64) -> Option<Client> {
        loop {
            let taken = Client::connect_until(Instant::now() + Duration::from_secs(10)).and_then(|mut client| {
                let reply = client.request(&Request::GrabKeys { keys: vec![("talk".into(), keys.to_owned())] })?;
                client.clear_deadline()?;
                Ok((client, reply))
            });
            let mut now = self.0.0.lock().unwrap();
            if now.asked != asked {
                return None;
            }
            match taken {
                Ok((client, Reply::KeysGrabbed { refused })) => {
                    now.held = client.closer().ok();
                    return refused.is_empty().then_some(client);
                }
                Ok(_) => return None,
                Err(_) => drop(self.0.1.wait_timeout_while(now, Duration::from_secs(2), |n| n.asked == asked)),
            }
        }
    }
}

/// The next shortcut the person presses, wherever the keyboard is; empty
/// for Backspace alone, none when they press Escape or nothing for a while.
/// It waits for them: call it off the UI thread.
fn record() -> Option<String> {
    let mut client = Client::connect().ok()?;
    client.subscribe_to(&[EventKind::ShortcutRecorded]).ok()?;
    if !matches!(client.request(&Request::RecordShortcut { on: true }), Ok(Reply::Ok)) {
        return None;
    }
    loop {
        if let Reply::Event { event: Event::ShortcutRecorded { keys } } = client.read().ok()? {
            return keys;
        }
    }
}

/// Whether Olo would give `keys` now; also when it can't be asked.
fn free(keys: &str) -> bool {
    let asked = Client::connect_until(Instant::now() + Duration::from_secs(3)).and_then(|mut c| c.request(&Request::GrabKeys { keys: vec![("talk".into(), keys.to_owned())] }));
    // (Let go again as the connection closes.)
    !matches!(asked, Ok(Reply::KeysGrabbed { refused }) if !refused.is_empty())
}

/// [`record`], and whether Hark can have what was pressed.
pub fn record_free() -> Option<(String, bool)> {
    let keys = record()?;
    let free = keys.is_empty() || free(&keys);
    Some((keys, free))
}

/// `keys` as the person's keyboard profile writes them (“⌥ Space”).
pub fn label(keys: &str) -> String {
    match (keys.parse::<Chord>(), olo_kit::settings::current()) {
        (Ok(chord), Some(s)) => chord.label_in(&s.keyboard.profile),
        (Ok(chord), None) => chord.symbols(),
        _ => keys.to_owned(),
    }
}
