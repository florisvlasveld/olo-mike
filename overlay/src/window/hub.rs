//! What the window's program keeps while its window comes and goes: Hark
//! itself, the shortcut, what was said and done, and the icon in Deskbar.
//! Each is told on a thread of its own; a window is asked to draw again
//! when something changed.

use std::{
    sync::{Mutex, MutexGuard, OnceLock},
    time::Instant,
};

use olo_deskbar_item::{Appearance, DeskbarItem, Placement};
use olo_kit::Messenger;

use crate::{
    core::{Core, Said},
    feed::{Feed, Phase},
    keys::{Pressed, Shortcut},
    settings::Values,
    view::Msg,
};

pub struct Hub {
    pub core: Core,
    pub shortcut: Shortcut,
    feed: Mutex<Feed>,
    values: Mutex<Values>,
    window: Mutex<Option<Messenger<Msg>>>,
    /// New settings wait for Hark to have nothing to do.
    restart: Mutex<bool>,
    icon: Option<DeskbarItem>,
}

static HUB: OnceLock<Hub> = OnceLock::new();

pub fn hub() -> &'static Hub {
    HUB.get().expect("started before any window")
}

const ICON: Appearance = Appearance { placement: Placement::Tray, icon: "microphone" };

/// Starts Hark and takes the shortcut.
pub fn start(screen: Option<String>, args: Vec<String>) {
    let values = Values::read();
    let screen = screen.or_else(|| std::env::var("HARK_SCREEN").ok().filter(|s| !s.is_empty())).unwrap_or_else(|| values.as_ref().map_or("hark".into(), |v| v.text("act.screen")));
    let mut feed = Feed::new();
    let values = values.unwrap_or_else(|why| {
        feed.phase = Phase::Ended(why);
        Values::default()
    });
    feed.key = values.text("listen.key");
    let key = feed.key.clone();
    let failed = matches!(feed.phase, Phase::Ended(_));
    let to = olo_kit::proxy();
    let icon = DeskbarItem::publish("olo-hark", "Hark".into(), ICON, move || to.send(crate::Show)).ok();
    let hub = Hub {
        core: Core::new(screen, args, |said| {
            if let Some(h) = HUB.get() {
                h.hear(said);
            }
        }),
        shortcut: Shortcut::new(|pressed| {
            if let Some(h) = HUB.get() {
                h.pressed(pressed);
            }
        }),
        feed: Mutex::new(feed),
        values: Mutex::new(values),
        window: Mutex::default(),
        restart: Mutex::new(false),
        icon,
    };
    if HUB.set(hub).is_ok() {
        self::hub().shortcut.set(&key);
        if !failed {
            self::hub().core.start();
        }
    }
}

/// The program is quitting: Hark ends first.
pub fn end() {
    if let Some(hub) = HUB.get() {
        if let Some(icon) = &hub.icon {
            icon.withdraw();
        }
        hub.shortcut.set("");
        hub.core.stop();
    }
}

impl Hub {
    pub fn feed(&self) -> MutexGuard<'_, Feed> {
        self.feed.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn values(&self) -> Values {
        self.values.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The window that shows all this, from now on.
    pub fn shown_by(&self, window: Messenger<Msg>) {
        *self.window.lock().unwrap() = Some(window);
    }

    pub fn changed(&self) {
        if let Some(window) = &*self.window.lock().unwrap() {
            let _ = window.send(Msg::Changed);
        }
    }

    fn hear(&self, said: Said) {
        let free = {
            let mut feed = self.feed();
            feed.hear(said, Instant::now(), olo_kit::when::now());
            feed.phase != Phase::Ready || (feed.now.status.is_none() && feed.now.jobs.is_empty() && feed.now.ask.is_none() && feed.now.suggestions.is_empty())
        };
        if free && std::mem::take(&mut *self.restart.lock().unwrap()) {
            self.core.start();
        }
        self.changed();
    }

    fn pressed(&self, pressed: Pressed) {
        match pressed {
            Pressed::Key(down) => self.core.wish(crate::wire::Wish::Key(down)),
            Pressed::Taken(taken) => {
                self.feed().key_taken = Some(taken);
                self.changed();
            }
        }
    }

    /// Writes `changes` to the person's settings and has them take
    /// effect: the shortcut at once, the rest when Hark, started again,
    /// reads them. Off the UI thread: it runs `hark settings`.
    pub fn set(&self, changes: &[(&str, String)]) -> Result<(), String> {
        for (name, value) in changes {
            crate::settings::set(name, value)?;
        }
        let values = Values::read()?;
        let key = values.text("listen.key");
        *self.values.lock().unwrap() = values;
        let other_key = {
            let mut feed = self.feed();
            let other = feed.key != key;
            if other {
                feed.key.clone_from(&key);
                feed.key_taken = None;
            }
            other
        };
        if other_key {
            self.shortcut.set(&key);
        }
        // (Hark takes these as they are, told over its socket.)
        if changes.iter().any(|(name, _)| !matches!(*name, "listen.key" | "listen.to")) {
            *self.restart.lock().unwrap() = true;
            // (Tells it now when nothing goes on.)
            let idle = {
                let feed = self.feed();
                feed.now.status.is_none() && feed.now.jobs.is_empty() && feed.now.ask.is_none() && feed.now.suggestions.is_empty()
            };
            if idle && std::mem::take(&mut *self.restart.lock().unwrap()) {
                self.core.start();
            }
        }
        self.changed();
        Ok(())
    }
}
