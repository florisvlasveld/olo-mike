//! The programs a person can ask Hark to start: Olo's own (the list in
//! Olo's `crates/xdg/src/apps.rs`, those installed) and every other app
//! with a desktop entry that shows.

use std::path::{Path, PathBuf};

use crate::screen::App;

/// Olo's own applications: program and name, as Olo's `OUR_APPS` has them.
pub const OLO_APPS: &[(&str, &str)] = &[
    ("olo-tracker", "Tracker"),
    ("olo-terminal", "Terminal"),
    ("olo-armada", "Olo Agent Armada"),
    ("olo-rex", "Olo Rex Client"),
    ("olo-chrome", "Google Chrome"),
    ("olo-browser", "Browser"),
    ("olo-styled-edit", "StyledEdit"),
    ("olo-passwords", "Passwords"),
    ("olo-deskcalc", "DeskCalc"),
    ("olo-viewer", "Viewer"),
    ("olo-activity", "Activity Monitor"),
    ("olo-drive-setup", "DriveSetup"),
    ("olo-disk-usage", "DiskUsage"),
    ("olo-diskbackup", "DiskBackup"),
    ("olo-screen", "Agent Screens"),
    ("olo-logs", "Log Viewer"),
    ("olo-screenshot", "Screenshot"),
    ("olo-pool", "Token Manager"),
    ("olo-telegram", "Telegram"),
    ("olo-phone", "Phone"),
    ("olo-slack", "Slack"),
    ("olo-doctor", "Olo Doctor"),
    ("olo-updates", "OS Updates"),
    ("olo-weather", "Weather"),
    ("olo-speedtest", "Speed Test"),
    ("olo-kache", "Kache"),
    ("olo-calendar", "Calendar"),
    ("olo-camera", "Camera"),
    ("olo-todo", "To-Do"),
    ("olo-mail", "Mail"),
    ("olo-preferences", "Preferences"),
];

/// Olo's apps that are installed, then the others with a desktop entry.
pub fn installed() -> Vec<App> {
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let on_path = |bin: &str| path.iter().any(|d| d.join(bin).is_file());
    let mut apps: Vec<App> = OLO_APPS.iter().filter(|(bin, _)| on_path(bin)).map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()] }).collect();
    for dir in app_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "desktop")
                && let Some(app) = parse(&p)
                && !apps.iter().any(|a| a.name.eq_ignore_ascii_case(&app.name) || a.program.first() == app.program.first())
            {
                apps.push(app);
            }
        }
    }
    apps
}

fn app_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(data_home).chain(data_dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from)).map(|d| d.join("applications")).collect()
}

/// A desktop entry's name and command, unless it hides itself.
fn parse(path: &Path) -> Option<App> {
    let text = std::fs::read_to_string(path).ok()?;
    let (mut name, mut exec, mut hidden, mut in_entry) = (None, None, false, false);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = line.strip_prefix("Name=") {
            name = Some(v.to_owned());
        } else if let Some(v) = line.strip_prefix("Exec=") {
            exec = Some(v.to_owned());
        } else if line == "NoDisplay=true" || line == "Hidden=true" || line == "Terminal=true" || line == "Type=Link" {
            hidden = true;
        }
    }
    if hidden {
        return None;
    }
    // Field codes (%U, %f…) stand for files the person opens: none here.
    let program: Vec<String> = exec?.split_whitespace().filter(|w| !w.starts_with('%')).map(|w| w.trim_matches('"').to_owned()).collect();
    let name = name?;
    (!program.is_empty()).then_some(App { name, program })
}

/// The program of the app whose windows go by `app_id`: a GTK or Qt app's
/// window is named for its desktop entry (`org.gnome.Calculator`), and
/// Olo's Chrome, `olo-chrome`, has windows that go by `google-chrome`.
/// Each entry is read once.
pub fn program_of(app_id: &str) -> Option<String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    if let Some((bin, _)) = WINDOW_IDS.iter().find(|(_, id)| *id == app_id) {
        return Some((*bin).to_owned());
    }
    static READ: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let read = READ.get_or_init(Default::default);
    if let Some(known) = read.lock().ok()?.get(app_id) {
        return known.clone();
    }
    let found = app_dirs().into_iter().find_map(|d| parse(&d.join(format!("{app_id}.desktop")))).and_then(|a| a.program.first().map(|p| p.rsplit('/').next().unwrap_or(p).to_owned()));
    read.lock().ok()?.insert(app_id.to_owned(), found.clone());
    found
}

/// Olo's programs whose windows go by another app's id.
const WINDOW_IDS: &[(&str, &str)] = &[("olo-chrome", "google-chrome")];
