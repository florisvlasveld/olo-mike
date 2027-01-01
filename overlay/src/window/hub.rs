//! What the window's program keeps while its window comes and goes: Mike
//! itself, the shortcut, what was said and done, and the icon in Deskbar.
//! Each is told on a thread of its own; a window is asked to draw again
//! when something changed.

use std::{
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use olo_deskbar_item::{Appearance, DeskbarItem, Placement};
use olo_kit::Messenger;
use serde::{Deserialize, Serialize};

use crate::{
    core::{Core, Said},
    feed::{Entry, Feed, Phase},
    fit,
    keys::{Pressed, Shortcut},
    settings::Values,
    view::Msg,
    wire::Wish,
};

pub struct Hub {
    pub core: Core,
    pub shortcut: Shortcut,
    feed: Mutex<Feed>,
    values: Mutex<Values>,
    window: Mutex<Option<Messenger<Msg>>>,
    /// New settings wait for Mike to have nothing to do.
    restart: Mutex<bool>,
    icon: Option<DeskbarItem>,
    typed: Mutex<Option<String>>,
    /// The reply the person asked to see, until the window shows it.
    asked: Mutex<Option<String>>,
    /// Control of Mike's screen, which they asked for or gave back by voice:
    /// until when the window may still do that.
    wants_control: Mutex<Option<(bool, Instant)>>,
    /// Whether they have it in the window now.
    controls: AtomicBool,
}

/// What the program takes along when it goes on as another version.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Carried {
    /// In the window's field; none when it was closed.
    typed: Option<String>,
    entries: Vec<Entry>,
}

static HUB: OnceLock<Hub> = OnceLock::new();

pub fn hub() -> &'static Hub {
    HUB.get().expect("started before any window")
}

/// For how long the window may take to get ready when the person asks for
/// control: it may have to open first. Less than Mike waits for it.
const READY_IN: Duration = Duration::from_millis(4500);

/// How soon Mike may be found free, when new settings wait for that.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

const ICON: Appearance = Appearance { placement: Placement::Tray, icon: "microphone" };

/// Starts Mike and takes the shortcut.
pub fn start(screen: Option<String>, args: Vec<String>) {
    let values = Values::read();
    let screen = screen.or_else(|| std::env::var("MIKE_SCREEN").ok().filter(|s| !s.is_empty())).unwrap_or_else(|| values.as_ref().map_or("mike".into(), |v| v.text("act.screen")));
    let mut feed = Feed::new();
    let values = values.unwrap_or_else(|why| {
        feed.phase = Phase::Ended(why);
        Values::default()
    });
    feed.key = values.text("listen.key");
    let key = feed.key.clone();
    let failed = matches!(feed.phase, Phase::Ended(_));
    let to = olo_kit::proxy();
    let icon = DeskbarItem::publish("mike", "Mike".into(), ICON, move || to.send(crate::Show)).ok();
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
        typed: Mutex::default(),
        asked: Mutex::default(),
        wants_control: Mutex::default(),
        controls: AtomicBool::new(false),
    };
    if HUB.set(hub).is_ok() {
        self::hub().shortcut.set(&key);
        if !failed {
            self::hub().core.start();
        }
    }
}

/// The program is quitting: Mike ends first.
pub fn end() {
    if let Some(hub) = HUB.get() {
        if let Some(icon) = &hub.icon {
            icon.withdraw();
        }
        hub.shortcut.set("");
        hub.core.stop();
        if fit::want(None) {
            fit::settle(hub.core.screen());
        }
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

    pub fn busy(&self) -> bool {
        !self.feed().idle(Instant::now())
    }

    /// The program is about to go on as another version of itself: Mike ends
    /// first, or the next one would find it on its screen. What the next one
    /// needs to go on where this one was; `windows` is what they keep.
    pub fn leave(&self, windows: Vec<String>) -> String {
        self.shortcut.set("");
        self.core.stop();
        serde_json::to_string(&Carried { typed: windows.into_iter().next(), entries: self.feed().entries.clone() }).unwrap_or_default()
    }

    /// It stays this version after all.
    pub fn stay(&self) {
        self.shortcut.set(&self.feed().key.clone());
        self.core.start();
    }

    /// Goes on where the version before this one was: whether its window
    /// was open.
    pub fn go_on(&self, state: &str) -> bool {
        let Ok(carried) = serde_json::from_str::<Carried>(state) else { return true };
        self.feed().go_on(carried.entries);
        let shown = carried.typed.is_some();
        *self.typed.lock().unwrap() = carried.typed;
        shown
    }

    /// What was typed in the window of the version before this one, once.
    pub fn typed(&self) -> Option<String> {
        self.typed.lock().unwrap().take()
    }

    /// The reply the person asked to see, once.
    pub fn asked(&self) -> Option<String> {
        self.asked.lock().unwrap().take()
    }

    /// What the person asked about control of Mike's screen, until the window
    /// has tried it.
    pub fn wants_control(&self) -> Option<bool> {
        self.wants_control.lock().unwrap().filter(|(_, until)| Instant::now() < *until).map(|(on, _)| on)
    }

    /// It has: a second try would only show Olo's dialog again.
    pub fn tried_control(&self) {
        *self.wants_control.lock().unwrap() = None;
    }

    /// The person has control of Mike's screen in the window from now on, or
    /// has it no longer. Mike is told, as Olo refuses what it does meanwhile.
    pub fn controls(&self, on: bool) {
        if self.controls.swap(on, Ordering::AcqRel) != on {
            self.core.wish(Wish::Control(on));
        }
    }

    fn hear(&self, said: Said) {
        if let Said::Told(told) = &said
            && let Some(reply) = &told.reply
        {
            *self.asked.lock().unwrap() = Some(reply.clone());
            // (It may be closed, or behind another.)
            olo_kit::proxy().send(crate::Show);
        }
        if let Said::Told(told) = &said {
            if let Some(on) = told.control {
                *self.wants_control.lock().unwrap() = Some((on, Instant::now() + READY_IN));
                // (Given back, a window that is closed needn't open.)
                if on {
                    olo_kit::proxy().send(crate::Show);
                }
            }
            // (Mike was started again meanwhile.)
            if told.ready.is_some() && self.controls.load(Ordering::Acquire) {
                self.core.wish(Wish::Control(true));
            }
        }
        let diary = matches!(&said, Said::Told(told) if told.diary.is_some());
        let free = {
            let mut feed = self.feed();
            feed.hear(said, Instant::now(), olo_kit::when::now());
            feed.idle(Instant::now())
        };
        if free {
            self.restart();
            olo_kit::upgrade_may_be_free();
        }
        if diary {
            crate::memory::look();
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
    /// effect: the shortcut at once, the rest when Mike, started again,
    /// reads them. Off the UI thread: it runs `mike settings`.
    pub fn set(&'static self, changes: &[(&str, String)]) -> Result<(), String> {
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
        // (Mike takes these as they are, told over its socket.)
        if changes.iter().any(|(name, _)| !matches!(*name, "listen.key" | "listen.to")) {
            self.again();
        }
        self.changed();
        Ok(())
    }

    /// Mike starts again, to read its settings: now, or once it has nothing
    /// to do.
    pub fn again(&'static self) {
        if std::mem::replace(&mut *self.restart.lock().unwrap(), true) {
            return;
        }
        if !self.busy() {
            return self.restart();
        }
        // (Nothing is heard when the last command has had its time.)
        std::thread::spawn(move || {
            while *self.restart.lock().unwrap() && self.busy() {
                std::thread::sleep(LOOK_AGAIN);
            }
            self.restart();
        });
    }

    /// Starts Mike again if that is still to be done.
    fn restart(&self) {
        if std::mem::take(&mut *self.restart.lock().unwrap()) {
            self.core.start();
        }
    }
}
