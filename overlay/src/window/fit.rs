//! The size of Mike's screen. Filling the person's display, it takes that
//! display's size and scale, less the line round it, so that each of its
//! pixels is one of the display's. At other times it has the size it was
//! started with, which can be read in a window.
//!
//! app_server changes a headless screen's size while it runs, if that screen
//! was started with [`RESIZABLE`] set, as Mike's window starts it.
//! `olo-screen` knows nothing of that: the size it goes by for what can be
//! clicked is in the file it wrote at the start, so the new one is put there.
//!
//! Olo keeps a window's middle on a screen that gets smaller, and no more.
//! What sticks out can't be clicked, by the person or by Mike, so windows are
//! brought in whole here, and put back when the screen is that large again.

use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use olo_protocol::{Frame, Mode, OutputConfig, Reply, Request, WindowId, WindowInfo, updates::write_atomic};
use olo_screen_pane::screens::{self, LaunchIdentity, Screen};

/// Set to "1" for a screen, its size can be changed.
pub const RESIZABLE: &str = "OLO_HEADLESS_RESIZE";
/// What app_server takes at most (`supports_mode` in its headless.rs).
const MOST_PIXELS: f64 = 16_777_216.0;
const ANSWERS_IN: Duration = Duration::from_secs(2);
/// By how much a window's size may differ from what it was asked to have (a
/// terminal's is in whole characters).
const ROUNDS: i32 = 32;

/// A screen's size in points, and its pixels to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    width: i32,
    height: i32,
    scale: f64,
}

impl Fit {
    /// What fills so many points of a display pixel for pixel, or with fewer
    /// pixels where that would be more than a screen can have.
    pub fn filling(wide: f32, tall: f32, scale: f32) -> Fit {
        let (width, height) = ((wide.floor() as i32).max(320), (tall.floor() as i32).max(240));
        let mut scale = f64::from(scale).clamp(1.0, 3.0);
        while scale > 1.0 && f64::from(width) * f64::from(height) * scale * scale > MOST_PIXELS {
            scale = (scale - 0.25).max(1.0);
        }
        Fit { width, height, scale }
    }

    fn of(screen: &Screen) -> Fit {
        Fit { width: screen.width, height: screen.height, scale: screen.scale }
    }

    fn mode(self) -> Mode {
        let pixels = |points: i32| (f64::from(points) * self.scale).round() as i32;
        Mode { width: pixels(self.width), height: pixels(self.height), refresh: 60_000 }
    }
}

/// What the screen should have now (none: what it was started with), and
/// what a screen that can't change has refused.
#[derive(Default)]
struct Wanted {
    fit: Option<Fit>,
    refused: Option<(LaunchIdentity, Fit)>,
}

static WANTED: Mutex<Wanted> = Mutex::new(Wanted { fit: None, refused: None });

fn wanted() -> MutexGuard<'static, Wanted> {
    WANTED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The screen should have this size from now on. Whether that is new, and
/// [`settle`] has to see to it.
pub fn want(fit: Option<Fit>) -> bool {
    std::mem::replace(&mut wanted().fit, fit) != fit
}

/// Whether `screen` fills the display, as it should.
pub fn fills(screen: &Screen) -> bool {
    wanted().fit == Some(Fit::of(screen))
}

/// Whether the screen can't have the size that it should.
pub fn refused() -> bool {
    let w = wanted();
    w.fit.is_some() && w.refused.is_some_and(|(_, fit)| w.fit == Some(fit))
}

/// Gives the screen the size it should have, unless it has that. The screen
/// as it is then; none while it doesn't run. (Not on the window's thread: it
/// waits for app_server.)
pub fn settle(name: &str) -> Option<Screen> {
    // One at a time, and each goes by what is wanted by then: full screen
    // may have ended before its start was seen to.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let screen = screens::get(name).ok()?;
    // (Its own size also after a Mike that was killed in full screen.)
    let own = || screens::kept(name).map(|o| Fit { width: o.width, height: o.height, scale: o.scale });
    let wants = wanted().fit;
    let Some(to) = wants.or_else(own) else { return Some(screen) };
    let this = (screen.launch_identity(), to);
    if Fit::of(&screen) == to || wanted().refused == Some(this) {
        return Some(screen);
    }
    let windows = screen.windows().unwrap_or_default();
    match change(&screen, to) {
        Ok(changed) => {
            move_windows(&changed, Fit::of(&screen), to, &windows);
            Some(changed)
        }
        Err(e) => {
            eprintln!("mike: the screen “{name}” stays {}×{}: {e}", screen.width, screen.height);
            wanted().refused = Some(this);
            Some(screen)
        }
    }
}

fn change(screen: &Screen, to: Fit) -> Result<Screen, String> {
    let ask = |request: &Request| match screen.request_timeout(request, ANSWERS_IN)? {
        Reply::Error { message } => Err(message),
        reply => Ok(reply),
    };
    let Reply::Outputs { outputs } = ask(&Request::Outputs)? else { return Err("app_server names no display".into()) };
    let output = outputs.into_iter().next().ok_or("it has no display")?;
    let set = |mode: Option<Mode>, scale: f64| ask(&configure(&output.name, OutputConfig { mode, scale: Some(scale), ..Default::default() })?);
    set(Some(to.mode()), to.scale)?;
    tell_olo_screen(screen, to).inspect_err(|_| drop(set(output.current_mode.clone(), output.scale)))?;
    Ok(Screen { width: to.width, height: to.height, scale: to.scale, ..screen.clone() })
}

/// The request that gives a display another mode and scale. It is read from
/// what goes over the socket, as Olo 2027.01.01 has a field in it that
/// 2026.12.29 doesn't know, and Mike is built for both. Left out, it says
/// that this is a choice and no preview.
fn configure(name: &str, config: OutputConfig) -> Result<Request, String> {
    serde_json::from_value(serde_json::json!({ "type": "configure_output", "name": name, "config": config })).map_err(|e| e.to_string())
}

/// A window that was brought in: where it was, on which start of the screen
/// and at what size of that, and where it was put.
struct Moved {
    window: WindowId,
    on: (LaunchIdentity, Fit),
    was: Frame,
    put: Frame,
}

/// Brings in the `windows` that would stick out of the screen, or puts back
/// those that were brought in and have not been moved since.
fn move_windows(screen: &Screen, from: Fit, to: Fit, windows: &[WindowInfo]) {
    static MOVED: Mutex<Vec<Moved>> = Mutex::new(Vec::new());
    let mut moved = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let place = |window: WindowId, frame: Frame| drop(screen.request_timeout(&Request::Place { id: window, frame }, ANSWERS_IN));
    let launch = screen.launch_identity();
    // (Zoomed or full screen, Olo gives them the screen's new size.)
    let own = windows.iter().filter(|w| !w.zoomed && !w.fullscreen && !w.minimized && !w.rolled);
    let framed = own.filter_map(|w| Some((w.id, w.frame?)));
    let smaller = to.width < from.width || to.height < from.height;
    let back: Vec<Moved> = moved.extract_if(.., |m| m.on == (launch, to)).collect();
    for (id, now) in framed {
        if let Some(m) = back.iter().find(|m| m.window == id && still_at(&now, &m.put)) {
            place(id, m.was);
        } else if smaller && let Some(put) = inside(&now, from, to) {
            place(id, put);
            moved.retain(|m| m.window != id);
            moved.push(Moved { window: id, on: (launch, from), was: now, put });
        }
    }
}

fn still_at(now: &Frame, put: &Frame) -> bool {
    (now.x, now.y) == (put.x, put.y) && (now.width - put.width).abs() <= ROUNDS && (now.height - put.height).abs() <= ROUNDS
}

/// Where a window goes that sticks out of the smaller screen `to` and was
/// inside `from`. One of at most half the screen's width and height keeps
/// its size; a larger one gets smaller along with the screen, so that two
/// halves stay halves.
fn inside(f: &Frame, from: Fit, to: Fit) -> Option<Frame> {
    let within = |s: Fit| f.x >= 0 && f.y >= 0 && f.x + f.width <= s.width && f.y + f.height <= s.height;
    if within(to) || !within(from) {
        return None;
    }
    if 2 * f.width <= to.width && 2 * f.height <= to.height {
        return Some(Frame { x: f.x.min(to.width - f.width), y: f.y.min(to.height - f.height), ..*f });
    }
    let along = |v: i32, to: i32, from: i32| (i64::from(v) * i64::from(to) / i64::from(from)) as i32;
    let (across, down) = (|v| along(v, to.width, from.width), |v| along(v, to.height, from.height));
    Some(Frame { x: across(f.x), y: down(f.y), width: across(f.width), height: down(f.height) })
}

/// Puts the size in the file that `olo-screen` keeps of a running screen.
fn tell_olo_screen(screen: &Screen, to: Fit) -> Result<(), String> {
    let path = screens::dir().join(format!("{}.json", screen.name));
    let file = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file = resized(&file, screen, to)?;
    write_atomic(&path, &file).map_err(|e| format!("{}: {e}", path.display()))
}

/// That file with another size, and all else in it as it was.
fn resized(file: &[u8], screen: &Screen, to: Fit) -> Result<Vec<u8>, String> {
    let mut all: serde_json::Value = serde_json::from_slice(file).map_err(|e| e.to_string())?;
    // (Stopped and started meanwhile, it is another one's.)
    if all["pid"] != screen.pid || all["started"] != screen.started {
        return Err("it was started again".into());
    }
    if !["width", "height", "scale"].iter().all(|k| all[k].is_number()) {
        return Err("its file has no size".into());
    }
    (all["width"], all["height"], all["scale"]) = (to.width.into(), to.height.into(), to.scale.into());
    serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On displays as they are, the size inside the line is whole pixels.
    #[test]
    fn a_display_is_filled_pixel_for_pixel() {
        for (wide, tall, scale, pixels) in [(2552.0, 1432.0, 1.5, (3828, 2148)), (1720.0, 1072.0, 1.75, (3010, 1876)), (1912.0, 1072.0, 1.0, (1912, 1072)), (1504.0, 937.0, 2.0, (3008, 1874))] {
            let fit = Fit::filling(wide, tall, scale);
            assert_eq!((fit.scale as f32, fit.width as f32, fit.height as f32), (scale, wide, tall));
            assert_eq!((fit.mode().width, fit.mode().height), pixels);
        }
    }

    /// Whatever fields Olo has added to it, the request is the one that is
    /// meant, with all that was asked for.
    #[test]
    fn a_size_is_asked_for_in_olos_words() {
        let fit = Fit::filling(1720.0, 1072.0, 1.75);
        let asked = OutputConfig { mode: Some(fit.mode()), scale: Some(fit.scale), ..Default::default() };
        match configure("HEADLESS-1", asked.clone()) {
            Ok(Request::ConfigureOutput { name, config, .. }) => assert_eq!((name.as_str(), config), ("HEADLESS-1", asked)),
            other => panic!("{other:?}"),
        }
    }

    /// A display with more pixels than a screen can have is filled with
    /// fewer.
    #[test]
    fn a_very_large_display_gets_fewer_pixels() {
        let fit = Fit::filling(3008.0, 1692.0, 2.0);
        assert_eq!((fit.width, fit.height, fit.scale), (3008, 1692, 1.75));
        assert!(f64::from(fit.mode().width) * f64::from(fit.mode().height) <= MOST_PIXELS);
    }

    /// On a smaller screen halves stay halves, a small window keeps its size,
    /// and what fits, or already stuck out, stays where it is.
    #[test]
    fn what_would_stick_out_is_brought_in() {
        let at = |x, y, width, height| Frame { x, y, width, height };
        let (large, small) = (Fit { width: 2552, height: 1432, scale: 1.5 }, Fit { width: 1440, height: 900, scale: 1.0 });
        let left = inside(&at(8, 8, 1264, 1416), large, small).unwrap();
        let right = inside(&at(1280, 8, 1264, 1416), large, small).unwrap();
        assert!(left.x + left.width <= right.x && right.x + right.width <= 1440 && right.y + right.height <= 900, "{left:?} {right:?}");
        assert_eq!(inside(&at(1900, 950, 610, 431), large, small), Some(at(830, 469, 610, 431)));
        assert_eq!(inside(&at(968, 520, 610, 431), large, small), Some(at(830, 469, 610, 431)));
        // (From a laptop's display, not much larger.)
        assert_eq!(inside(&at(968, 520, 610, 431), Fit { width: 1720, height: 1072, scale: 1.75 }, small), Some(at(830, 469, 610, 431)));
        assert_eq!(inside(&at(294, 8, 852, 884), large, small), None);
        assert_eq!(inside(&at(2300, 100, 600, 400), large, small), None);
    }

    /// `olo-screen`'s file gets the size and keeps the rest, also what Mike
    /// doesn't know; another start's is left alone.
    #[test]
    fn only_the_size_changes_in_olo_screens_file() {
        let file = br#"{"name": "mike", "wayland_display": "wayland-3", "olo_socket": "/x", "pid": 7, "width": 1440, "height": 900, "scale": 1.0, "sound": false, "started": 5, "launch_token": [1, 2], "start_ticks": 99, "later": true}"#;
        let screen: Screen = serde_json::from_str(r#"{"name": "mike", "wayland_display": "wayland-3", "olo_socket": "/x", "pid": 7, "width": 1440, "height": 900, "scale": 1.0, "sound": false, "started": 5}"#).unwrap();
        let to = Fit { width: 2552, height: 1432, scale: 1.5 };
        let mut was: serde_json::Value = serde_json::from_slice(file).unwrap();
        (was["width"], was["height"], was["scale"]) = (2552.into(), 1432.into(), 1.5.into());
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&resized(file, &screen, to).unwrap()).unwrap(), was);
        assert!(resized(file, &Screen { started: 6, ..screen }, to).is_err());
    }
}
