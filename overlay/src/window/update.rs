//! A new version of Mike: the line at the foot of the window, and what Check
//! for Updates… answers. `olo-app-update`, which Floris's other apps for Olo
//! use too, finds it, checks it and puts it in place; its SPEC.md says what a
//! person sees. When the program's file has been replaced, from here, by
//! `mike --update` or by `install.sh`, the window goes on as the new one.

use olo_kit::tr;
use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use olo_app_update::{Answer, App, Fault, Offer, Release, Step, Stop, Updates};
use olo_kit::{WindowCx, widgets::open_alert};

use crate::{hub::hub, kept::Kept, version};

pub fn app() -> App {
    App {
        name: "Mike",
        repo: "florisvlasveld/olo-mike",
        program: "mike",
        id: crate::APP_ID,
        release: Some(format!("v{}", version())),
        state: crate::kept::folder(),
        // (41 MB in December 2026, and 160 when it is unpacked.)
        largest: 128 << 20,
        unpacked: 512 << 20,
        standin: "MIKE_UPDATES_FROM",
        clock: olo_app_update::now,
    }
}

/// None for a Mike that was built from source: it never looks.
pub fn updates() -> Option<&'static Updates> {
    static UPDATES: OnceLock<Option<Updates>> = OnceLock::new();
    UPDATES.get_or_init(|| Updates::of(app())).as_ref()
}

/// This program's file. (After an update the new one has its old name.)
pub fn program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(PathBuf::from(exe.to_string_lossy().trim_end_matches(" (deleted)")))
}

/// Goes on as the new version once the program's file was replaced.
pub fn follow() {
    let replaced = std::fs::read_link("/proc/self/exe").is_ok_and(|p| p.to_string_lossy().ends_with(" (deleted)"));
    if replaced && program().is_some_and(|p| p.is_file()) {
        olo_app_update::restart();
    }
}

#[derive(Clone, PartialEq)]
enum Doing {
    Rest,
    Asking,
    Installing(Release, Step),
    Installed(Release),
    Failed(Release, Fault),
}

struct State {
    doing: Doing,
    /// Numbers what is begun: what an older one says is dropped.
    run: u64,
    stop: Option<Stop>,
    /// What the line tells of, unless it is put off.
    offer: Option<Offer>,
    /// Check for Updates Automatically is on.
    unasked: bool,
    /// This program can be replaced where it is.
    replaces: bool,
}

static STATE: Mutex<State> = Mutex::new(State { doing: Doing::Rest, run: 0, stop: None, offer: None, unasked: true, replaces: false });

/// Stops what goes on and begins something else. None: an update goes on
/// that this can't end.
fn begin(doing: Doing) -> Option<(u64, Stop)> {
    let mut s = STATE.lock().unwrap();
    let busy = match s.doing {
        Doing::Installing(_, Step::Installing) | Doing::Installed(_) => true,
        // (Stop ends a download, and asking doesn't.)
        Doing::Installing(..) => doing != Doing::Rest,
        _ => false,
    };
    if busy {
        return None;
    }
    let stop = Stop::default();
    if let Some(old) = s.stop.replace(stop.clone()) {
        old.stop();
    }
    s.run += 1;
    s.doing = doing;
    let run = s.run;
    drop(s);
    hub().changed();
    Some((run, stop))
}

fn went(run: u64, doing: Doing) -> bool {
    let mut s = STATE.lock().unwrap();
    if s.run != run {
        return false;
    }
    s.doing = doing;
    drop(s);
    hub().changed();
    true
}

/// Reads what is kept about new versions. Reads files: not for the window's
/// own thread.
fn read(u: &Updates) {
    let (offer, unasked, replaces) = (u.offer(), Kept::read().updates, u.prefix().is_some());
    let mut s = STATE.lock().unwrap();
    let other = (s.offer, s.unasked, s.replaces) != (offer, unasked, replaces);
    (s.offer, s.unasked, s.replaces) = (offer, unasked, replaces);
    drop(s);
    if other {
        hub().changed();
    }
}

/// Asks GitHub when that is due and the person wants it, and reads what is
/// known.
pub fn wake() {
    static LOOKING: AtomicBool = AtomicBool::new(false);
    let Some(u) = updates() else { return };
    if !LOOKING.swap(true, Ordering::Relaxed) {
        std::thread::spawn(move || {
            u.wake(Kept::read().updates);
            read(u);
            LOOKING.store(false, Ordering::Relaxed);
        });
    }
}

/// Words of a button, and the window's command it does.
pub type Buttons = Vec<(&'static str, &'static str)>;

/// What the foot of the window says about a new version, and its buttons:
/// what goes on is at the right, as in an alert.
pub fn line() -> Option<(String, Buttons)> {
    let s = STATE.lock().unwrap();
    Some(match &s.doing {
        Doing::Asking => (tr!("Asking GitHub…").into(), vec![(tr!("Stop"), "stop-update")]),
        Doing::Installing(v, Step::Getting(part)) => (tr!("Getting Mike {}… {}%", v, part), vec![(tr!("Stop"), "stop-update")]),
        Doing::Installing(v, _) => (tr!("Installing Mike {}…", v), Vec::new()),
        Doing::Installed(v) if !olo_app_update::restarts() => (tr!("Mike {} is installed. Quit Mike and start it again.", v), Vec::new()),
        Doing::Installed(v) if hub().busy() => (tr!("Mike {} is installed. It starts when Mike is done with what it is doing.", v), Vec::new()),
        Doing::Installed(v) => (tr!("Installing Mike {}…", v), Vec::new()),
        Doing::Failed(v, why) => (tr!("Mike {} couldn’t be installed: {}. Nothing was changed.", v, reason(why)), vec![(tr!("Later"), "later-update"), (tr!("Try Again"), "install-update")]),
        Doing::Rest => {
            let (Offer::New(v) | Offer::NewerOlo(v)) = s.offer.filter(|_| s.unasked)?;
            let mut buttons = vec![(tr!("Later"), "later-update"), (tr!("What’s New"), "update-page")];
            if s.replaces {
                buttons.push((tr!("Install"), "install-update"));
            }
            (tr!("Mike {} is available.", v), buttons)
        }
    })
}

/// Why there is no new version, as a part of a sentence.
fn reason(why: &Fault) -> String {
    match why {
        Fault::Network(_) => tr!("GitHub couldn’t be reached").into(),
        Fault::Damaged(_) => tr!("the download was damaged").into(),
        Fault::Contents(_) => tr!("the archive doesn’t hold what it should").into(),
        Fault::WontStart(_) => tr!("the new version didn’t start on this computer").into(),
        Fault::DiskFull(_) => tr!("the disk is full").into(),
        Fault::CantWrite(folder, _) => tr!("it couldn’t write to {}", folder),
        Fault::Stopped => String::new(),
    }
}

/// Asks GitHub, whatever is known. `then` hears the answer, unless it was
/// stopped.
pub fn ask(then: impl FnOnce(Result<Answer, Fault>) + Send + 'static) {
    let (Some(u), Some((run, stop))) = (updates(), begin(Doing::Asking)) else { return };
    std::thread::spawn(move || {
        let said = u.ask(&stop);
        read(u);
        if let Err(e) = &said {
            eprintln!("mike: asking for new versions: {e}");
        }
        if went(run, Doing::Rest) {
            then(said);
        }
    });
}

/// Says in an alert what GitHub answered. `to` does a command of the window.
pub fn answer(said: Result<Answer, Fault>, to: impl Fn(&'static str) + 'static, cx: &mut WindowCx) {
    let title = tr!("Check for Updates");
    let Some(u) = updates() else { return };
    let tell = |icon: &str, words: String, cx: &mut WindowCx| _ = open_alert(cx, title, icon, &words, &["OK"], |_, _| {});
    match said {
        // (By the answer, and not by the offer: that has nothing for a version
        // that is put off.)
        Ok(which @ (Answer::New(r) | Answer::Beyond(r))) => {
            let mut buttons = vec![tr!("Later"), tr!("What’s New")];
            if STATE.lock().unwrap().replaces {
                buttons.push(tr!("Install"));
            }
            open_alert(cx, title, "info", &tr!("Mike {} is available.", r), &buttons, move |c, cx| match c {
                Some(0) => to("later-update"),
                Some(1) => open(r),
                Some(2) if matches!(which, Answer::Beyond(_)) => sure(r, cx),
                Some(2) => get(r),
                _ => {}
            });
        }
        Ok(Answer::Newest) => tell("info", tr!("You have the newest Mike for your Olo ({}).", u.own()), cx),
        Ok(Answer::NotYet(olo)) => tell("info", tr!("There is no Mike for Olo {} yet. The one you have was made for Olo {}.", olo, u.own().olo), cx),
        Err(e) => tell("warning", tr!("Mike couldn’t look for a new version: {}.", reason(&e)), cx),
    }
}

/// Install and Try Again, at the foot of the window.
pub fn install(cx: &mut WindowCx) {
    let (offer, failed) = {
        let s = STATE.lock().unwrap();
        (s.offer, if let Doing::Failed(r, _) = &s.doing { Some(*r) } else { None })
    };
    match (offer, failed) {
        // (Who tries again has answered already.)
        (Some(Offer::New(r)), _) | (_, Some(r)) => get(r),
        (Some(Offer::NewerOlo(r)), None) => sure(r, cx),
        (None, None) => {}
    }
}

/// Nothing tells whether the Olo here is the one that `r` was made for: only
/// the person knows. With another one it may not work, so everything but
/// Install is Cancel, also closing the alert from its tab.
fn sure(r: Release, cx: &mut WindowCx) {
    let asks = tr!("Does your Olo include release {}?", r.olo);
    let why = tr!("Mike {} is made for it. Mike can’t tell, because your Olo was built from source. Without that release, Mike may not work properly.", r);
    open_alert(cx, tr!("Check for Updates"), "warning", &format!("{asks}\n\n{why}"), &[tr!("Install"), tr!("Cancel")], move |c, _| {
        if *c == Some(0) {
            get(r);
        }
    });
}

/// Gets that version and puts it in place, away from the window.
fn get(r: Release) {
    let Some(u) = updates() else { return };
    let Some((run, stop)) = begin(Doing::Installing(r, Step::Getting(0))) else { return };
    std::thread::spawn(move || {
        let done = u.prepare(r, &stop, &mut |s| _ = went(run, Doing::Installing(r, s))).and_then(|new| new.place());
        let now = match done {
            Ok(()) => Doing::Installed(r),
            Err(Fault::Stopped) => Doing::Rest,
            Err(e) => {
                eprintln!("mike: {r} couldn't be installed: {e}");
                Doing::Failed(r, e)
            }
        };
        went(run, now);
    });
}

/// Ends the asking or the download.
pub fn stop() {
    begin(Doing::Rest);
}

/// Its page in the browser.
fn open(r: Release) {
    if let Some(u) = updates() {
        olo_kit::links::open_with_policy(&u.page(r), olo_kit::links::Policy::WebOnly);
    }
}

/// The page of the version that the line tells of.
pub fn page() {
    let offer = STATE.lock().unwrap().offer;
    if let Some(Offer::New(r) | Offer::NewerOlo(r)) = offer {
        open(r);
    }
}

/// What is still being written of what the person said to a new version.
static NOTES: Mutex<Vec<std::thread::JoinHandle<()>>> = Mutex::new(Vec::new());

/// Nothing is said until the next day.
pub fn later() {
    begin(Doing::Rest);
    let Some(u) = updates() else { return };
    let writes = std::thread::spawn(move || {
        u.later();
        read(u);
    });
    NOTES.lock().unwrap().push(writes);
}

/// Waits for that before the program ends.
pub fn written() {
    for n in std::mem::take(&mut *NOTES.lock().unwrap()) {
        let _ = n.join();
    }
}
