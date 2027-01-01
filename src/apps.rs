//! The programs a person can ask Mike to start: Olo's own (the list in
//! Olo's `crates/xdg/src/apps.rs`, those installed) and every other app
//! with a desktop entry that shows.

use std::path::{Path, PathBuf};

use crate::screen::{App, Does};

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
    listed(&app_dirs())
}

/// Those with an entry in `dirs`, after Olo's own. One program can have
/// several entries (Tickbox and its Quick Add, LibreOffice's Writer and
/// Calc, and all that Flatpak starts), and each of them is an app here. The
/// same entry in a later folder, or Olo's own app in one, isn't another: who
/// hides an app does so with an entry in the first.
fn listed(dirs: &[PathBuf]) -> Vec<App> {
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let on_path = |bin: &str| path.iter().any(|d| d.join(bin).is_file());
    let mut apps: Vec<App> = OLO_APPS.iter().filter(|(bin, _)| on_path(bin)).map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()], ..Default::default() }).collect();
    let mut seen = std::collections::HashSet::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for p in files {
            if p.extension().is_some_and(|x| x == "desktop")
                && seen.insert(p.file_name().map(ToOwned::to_owned))
                && let Some(app) = parse(&p)
                && !in_their_chrome(&app)
            {
                let same = |a: &App| a.bin() == app.bin() && a.program[1..] == app.program[1..];
                match apps.iter_mut().find(|a| a.name.eq_ignore_ascii_case(&app.name) || same(a)) {
                    None => apps.push(app),
                    // What Olo's own say in their entries. (Not what another
                    // program of that name says: Chrome's would start it in
                    // the person's own.)
                    Some(own) if own.id.is_empty() && own.about.is_empty() && own.does.is_empty() && same(own) => (own.about, own.does) = (app.about, app.does),
                    Some(_) => {}
                }
            }
        }
    }
    apps
}

/// Gives `apps` the names that the person's standing instructions have for
/// them: by “Use Thunderbird for email”, “open my email” is Thunderbird, and
/// no longer Mail. Any other instruction is for the models alone.
pub fn instructed(apps: &mut [App], instructions: &str) {
    const SMALL: &[&str] = &["my", "the", "all", "always", "please", "i", "mijn", "de", "het", "alle", "altijd", "ik", "graag"];
    let sentences = instructions.split(['.', ';', '\n', '!', '。', '；']);
    // “Benutze immer Thunderbird für E-Mails” is “use Thunderbird for email”.
    let english = sentences.clone().flat_map(|s| crate::tongue::spoken().flat_map(move |t| t.english(s))).map(|r| r.english).filter(|e| e.starts_with("use ") || e.starts_with("for "));
    for sentence in sentences.map(str::to_owned).chain(english) {
        let sentence = sentence.as_str();
        let said: Vec<String> = crate::fast::words(sentence).into_iter().filter(|w| !SMALL.contains(&w.as_str())).collect();
        let at = |w: &[&str]| said.iter().position(|s| w.contains(&s.as_str()));
        let (Some(uses), Some(goal)) = (at(&["use", "gebruik"]), at(&["for", "voor"])) else { continue };
        // “Use X for Y”, “For Y use X”; “Don't use X for Y” is neither.
        let (app, what) = match (uses, goal) {
            (0, g) => (&said[1..g], &said[g + 1..]),
            (u, 0) => (&said[u + 1..], &said[1..u]),
            _ => continue,
        };
        let Some(chosen) = crate::fast::app_called(apps, &app.join(" ")) else { continue };
        for one in what.split(|w| ["and", "or", "en", "of"].contains(&w.as_str())).filter(|w| (1..=3).contains(&w.len())) {
            goes_by(apps, chosen, &one.join(" "));
        }
    }
}

/// From here on `name`, and what else people say for the same, is the app at
/// `chosen` and no other.
pub(crate) fn goes_by(apps: &mut [App], chosen: usize, name: &str) {
    for name in crate::fast::same_kind(apps, name) {
        for (i, a) in apps.iter_mut().enumerate() {
            let (gets, loses) = if i == chosen { (&mut a.also, &mut a.not) } else { (&mut a.not, &mut a.also) };
            loses.retain(|n| *n != name);
            if !gets.contains(&name) {
                gets.push(name.clone());
            }
        }
    }
}

/// Whether it is a web app that the person installed in their Chrome.
/// Started on an Agent Screen it would open in the Chrome that they have
/// running, on their own screen.
fn in_their_chrome(app: &App) -> bool {
    app.program.iter().any(|w| w.starts_with("--app-id="))
}

fn app_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    let data_dirs = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(data_home).chain(data_dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from)).map(|d| d.join("applications")).collect()
}

/// A desktop entry's name and command, what it is for and what it can do at
/// once, unless it hides itself.
fn parse(path: &Path) -> Option<App> {
    let text = std::fs::read_to_string(path).ok()?;
    let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut app = App { id, ..App::default() };
    let (mut hidden, mut acts) = (false, Vec::new());
    // By the id of each action there is a group for.
    let mut does: Vec<(&str, Does)> = Vec::new();
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            group = line.trim_matches(['[', ']']);
            if let Some(id) = group.strip_prefix("Desktop Action ") {
                does.push((id, Does::default()));
            }
            continue;
        }
        let Some((key, v)) = line.split_once('=').map(|(k, v)| (k.trim_end(), v.trim_start())) else { continue };
        // `Name[pt_BR]`, `Name[sr@latin]`: the language is what comes first.
        let (key, theirs) = key.strip_suffix(']').and_then(|k| k.split_once('[')).map_or((key, None), |(k, code)| (k, Some(code)));
        if theirs.is_some_and(|code| !crate::tongue::speaks(code.split(['_', '-', '@']).next().unwrap_or(code))) {
            continue;
        }
        let add = |to: &mut Vec<String>, v: &str| {
            if !v.is_empty() && !to.iter().any(|n| n == v) {
                to.push(v.to_owned());
            }
        };
        if group == "Desktop Entry" {
            match (key, theirs) {
                ("Name", None) => app.name = v.to_owned(),
                ("Name", _) => add(&mut app.theirs, v),
                ("GenericName", _) => add(&mut app.about, v),
                ("Keywords", _) => v.split(';').for_each(|k| add(&mut app.about, k.trim())),
                ("Exec", None) => app.program = program(v),
                ("Actions", None) => acts = v.split(';').collect(),
                ("NoDisplay" | "Hidden" | "Terminal", None) => hidden |= v == "true",
                ("Type", None) => hidden |= v == "Link",
                _ => {}
            }
        } else if let Some((_, one)) = does.last_mut().filter(|(id, _)| group.strip_prefix("Desktop Action ") == Some(id)) {
            match (key, theirs) {
                ("Name", None) => one.name = v.to_owned(),
                ("Name", _) => add(&mut one.theirs, v),
                ("Exec", None) => one.program = program(v),
                _ => {}
            }
        }
    }
    // (A group that `Actions` doesn't name isn't offered.)
    app.does = does.into_iter().filter(|(id, d)| acts.contains(id) && !d.name.is_empty() && !d.program.is_empty()).map(|(_, d)| d).collect();
    (!hidden && !app.name.is_empty() && !app.program.is_empty()).then_some(app)
}

/// The words of an `Exec` line. Its field codes (%U, %f…) stand for files the
/// person opens: none here, nor the marks (@@u … @@) that Flatpak has round
/// them.
fn program(exec: &str) -> Vec<String> {
    exec.split_whitespace().filter(|w| !w.starts_with('%') && !w.starts_with("@@")).map(|w| w.trim_matches('"').to_owned()).collect()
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
    let found = app_dirs().into_iter().find_map(|d| parse(&d.join(format!("{app_id}.desktop")))).map(|a| a.bin().to_owned());
    read.lock().ok()?.insert(app_id.to_owned(), found.clone());
    found
}

/// Olo's programs whose windows go by another app's id.
const WINDOW_IDS: &[(&str, &str)] = &[("olo-chrome", "google-chrome")];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every entry is an app, also where several start one program, and
    /// whichever the folder happens to give first.
    #[test]
    fn each_entry_is_an_app() {
        let dir = std::env::temp_dir().join(format!("apps-{}", std::process::id()));
        let own = dir.join("own");
        let all = dir.join("all");
        for d in [&own, &all] {
            std::fs::create_dir_all(d).unwrap();
        }
        let entry = |dir: &Path, id: &str, name: &str, exec: &str| std::fs::write(dir.join(format!("{id}.desktop")), format!("[Desktop Entry]\nName={name}\nExec={exec}\n[Desktop Action New]\nName=New\nExec=x\n")).unwrap();
        entry(&own, "me.Tickbox", "Tickbox", "/opt/bin/tickbox");
        entry(&own, "me.Tickbox.QuickAdd", "Tickbox Quick Add", "/opt/bin/tickbox --quick");
        entry(&own, "chrome-abc-Default", "Gmail", "/opt/google/chrome/google-chrome --profile-directory=Default --app-id=abc");
        entry(&all, "me.Tickbox", "Tickbox", "/usr/bin/tickbox");
        entry(&all, "tickbox-old", "Tickbox Classic", "tickbox %U");
        entry(&all, "dev.zed.Zed", "Zed", "/usr/bin/flatpak run --branch=stable --command=zed-wrapper --file-forwarding dev.zed.Zed @@u %U @@");
        entry(&all, "org.x.Length", "Length", "/usr/bin/flatpak run --branch=stable org.x.Length");
        entry(&all, "calc", "LibreOffice Calc", "libreoffice --calc %U");
        entry(&all, "writer", "LibreOffice Writer", "libreoffice --writer %U");
        // One that the person hides.
        entry(&all, "org.x.Heater", "Heater", "heater");
        std::fs::write(own.join("org.x.Heater.desktop"), "[Desktop Entry]\nName=Heater\nHidden=true\n").unwrap();
        let apps: Vec<App> = listed(&[own, all]).into_iter().filter(|a| !a.id.is_empty()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        let found: Vec<(&str, &str, usize)> = apps.iter().map(|a| (a.name.as_str(), a.bin(), a.program.len())).collect();
        // The group of an action that `Actions` doesn't name isn't offered.
        assert!(apps.iter().all(|a| a.does.is_empty()));
        assert_eq!(
            found,
            [("Tickbox Quick Add", "tickbox", 2), ("Tickbox", "tickbox", 1), ("LibreOffice Calc", "libreoffice", 2), ("Zed", "Zed", 6), ("Length", "Length", 4), ("LibreOffice Writer", "libreoffice", 2)]
        );
    }

    /// What an entry says it is for and can do, in English and a language the
    /// person speaks.
    #[test]
    fn an_entry_says_what_it_can_do() {
        let dir = std::env::temp_dir().join(format!("does-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "[Desktop Entry]\nName=Desk Lamp\nGenericName=Light\nKeywords=lamp;brightness;\nKeywords[nl]=licht;lamp;\nExec=\"desklamp\" %U\nActions=on;off;gone;\n\n\
            [Desktop Action on]\nName=Turn On\nName[nl]=Zet aan\nExec=desklamp on\n\n[Desktop Action off]\nName=Turn Off\nExec=desklamp off\n\n[Desktop Action other]\nName=Other\nExec=x\n";
        std::fs::write(dir.join("desk.lamp.desktop"), text).unwrap();
        let app = parse(&dir.join("desk.lamp.desktop"));
        std::fs::remove_dir_all(&dir).unwrap();
        let app = app.unwrap();
        assert_eq!((app.name.as_str(), app.program.join(" ")), ("Desk Lamp", "desklamp".to_owned()));
        assert_eq!(app.about, ["Light", "lamp", "brightness", "licht"]);
        let does: Vec<(&str, String, usize)> = app.does.iter().map(|d| (d.name.as_str(), d.program.join(" "), d.theirs.len())).collect();
        assert_eq!(does, [("Turn On", "desklamp on".to_owned(), 1), ("Turn Off", "desklamp off".to_owned(), 0)]);
    }
}
