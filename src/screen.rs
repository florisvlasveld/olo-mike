//! The desktop Hark acts on: an Olo screen, read and driven through
//! `olo-screen`, the interface Olo documents for agents. Reading the screen
//! (windows, the focused window's widgets, its app's menus) takes a few
//! milliseconds; an action answers once the screen has settled, or at once
//! with [`Wait::Quick`].
//!
//! Everything Hark decides is an [`Action`] on a [`Desk`]. The real desk
//! is a [`Screen`]; tests use one of their own.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// A window, as `olo-screen windows` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct Window {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub minimized: bool,
    /// Where the app draws, inside its tab and border, in screen points.
    #[serde(default)]
    pub content: Option<Rect>,
}

#[derive(Debug, Clone, Copy, Deserialize, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// One widget in a window, as `olo-screen tree --json` gives it: AccessKit's
/// role, its name and value, where it is on the screen, and its state.
#[derive(Debug, Clone, Deserialize)]
pub struct Node {
    pub id: u64,
    #[serde(default)]
    pub parent: Option<u64>,
    pub role: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub clickable: bool,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub checked: Option<bool>,
    #[serde(default)]
    pub selected: Option<bool>,
}

/// A window's widgets.
#[derive(Debug, Clone, Deserialize)]
pub struct WindowTree {
    pub window: u64,
    pub app_id: String,
    pub title: String,
    #[serde(default)]
    pub focused: bool,
    pub nodes: Vec<Node>,
}

/// One menu command of an app, as `olo-screen menus` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct MenuEntry {
    /// The menus it is under: `["File"]`, `["File", "Export"]`.
    pub path: Vec<String>,
    pub label: String,
    /// What `olo-screen invoke` takes: `save`, `export:pdf`.
    pub command: String,
    #[serde(default)]
    pub keys: Option<String>,
    pub enabled: bool,
    #[serde(default)]
    pub checked: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct Menus {
    pub app_id: String,
    pub entries: Vec<MenuEntry>,
}

/// A program that can be started: its name as people say it, and its
/// command line.
#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    pub program: Vec<String>,
}

/// What is on the screen when the person speaks: the windows, the focused
/// window's widgets that show, its app's menus, and the apps there are.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub windows: Vec<Window>,
    pub focused: Option<WindowTree>,
    pub menus: Menus,
    pub apps: Vec<App>,
}

impl Context {
    pub fn focused_window(&self) -> Option<&Window> {
        self.windows.iter().find(|w| w.focused)
    }

    /// A context read from `olo-screen` output saved to files (the
    /// fixtures in `tests/fixtures`): `windows` as `olo-screen windows`
    /// prints it, `tree` as `tree --json --visible-only` for one window,
    /// `menus` as `menus`. The tree's window is taken as the focused one.
    pub fn from_files(windows: &Path, tree: &Path, menus: &Path, apps: Vec<App>) -> Result<Context, String> {
        let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let mut windows: Vec<Window> = serde_json::from_str(&read(windows)?).map_err(|e| e.to_string())?;
        let trees: Vec<WindowTree> = serde_json::from_str(&read(tree)?).map_err(|e| e.to_string())?;
        let menus: Menus = serde_json::from_str(&read(menus)?).map_err(|e| e.to_string())?;
        let focused = trees.into_iter().next();
        if let Some(t) = &focused {
            for w in &mut windows {
                w.focused = w.id == t.window;
            }
        }
        Ok(Context { windows, focused, menus, apps })
    }
}

/// Something on screen, found by what it is rather than where: as
/// `olo-screen click --role ROLE --name NAME --index N --window ID` finds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Target {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<u64>,
}

/// One thing Hark does on the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    /// A menu command of a window's app (the focused one's unless given).
    Invoke {
        command: String,
        window: Option<u64>,
    },
    Click {
        target: Target,
        double: bool,
    },
    /// Click into a field and replace its text.
    Set {
        target: Target,
        text: String,
    },
    /// Type into whatever has the keyboard.
    Type {
        text: String,
    },
    /// Chords as people write them: `Cmd+S`, `Enter`, `Esc`.
    Key {
        chords: Vec<String>,
    },
    Run {
        program: Vec<String>,
    },
    Focus {
        window: u64,
    },
    Close {
        window: Option<u64>,
    },
    /// Pixels, as on a touchpad, over the focused window (positive: down).
    Scroll {
        dy: i32,
    },
}

impl Action {
    /// What it does, in a few words for the person.
    pub fn describe(&self) -> String {
        let target = |t: &Target| match &t.role {
            Some(r) if t.name.is_empty() => format!("the {r}{}", t.index.map(|i| format!(" (index {i})")).unwrap_or_default()),
            Some(r) => format!("{r} “{}”", t.name),
            None => format!("“{}”", t.name),
        };
        match self {
            Action::Invoke { command, .. } => format!("menu command {command}"),
            Action::Click { target: t, double } => format!("{} {}", if *double { "double-click" } else { "click" }, target(t)),
            Action::Set { target: t, text } => format!("set {} to “{text}”", target(t)),
            Action::Type { text } => format!("type “{text}”"),
            Action::Key { chords } => format!("press {}", chords.join(" ")),
            Action::Run { program } => format!("start {}", program.join(" ")),
            Action::Focus { window } => format!("switch to window {window}"),
            Action::Close { window: Some(w) } => format!("close window {w}"),
            Action::Close { window: None } => "close the window".into(),
            Action::Scroll { dy } => format!("scroll {}", if *dy > 0 { "down" } else { "up" }),
        }
    }
}

/// How long an action waits before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    /// At once, with the focus alone (about 80 ms an action).
    Quick,
    /// Once the screen has settled, with the focused window's widgets.
    Settled,
}

/// What an action did: how long it took, and how the screen was after it
/// (`olo-screen`'s `after`).
#[derive(Debug, Clone)]
pub struct Acted {
    pub ms: u64,
    pub after: serde_json::Value,
}

/// Where Hark reads and acts.
pub trait Desk {
    fn context(&self) -> Result<Context, String>;
    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String>;
}

/// An Olo screen, by name: an Agent Screen (`olo-screen start NAME`).
pub struct Screen {
    pub name: String,
    apps: Vec<App>,
}

impl Screen {
    pub fn new(name: &str) -> Screen {
        Screen { name: name.to_owned(), apps: crate::apps::installed() }
    }

    fn olo_screen(&self, args: &[String], stdin: Option<&str>, wait: Wait) -> Result<String, String> {
        let mut cmd = Command::new("olo-screen");
        cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
        if wait == Wait::Quick {
            cmd.env("OLO_SCREEN_QUICK", "1");
        }
        if stdin.is_some() {
            cmd.stdin(Stdio::piped());
        }
        let mut child = cmd.spawn().map_err(|e| format!("olo-screen: {e}"))?;
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(text.as_bytes()).map_err(|e| format!("olo-screen: {e}"))?;
        }
        let out = child.wait_with_output().map_err(|e| format!("olo-screen: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let msg = err.trim();
            Err(if msg.is_empty() { format!("olo-screen {} failed", args.first().map_or("", String::as_str)) } else { msg.to_owned() })
        }
    }

    fn read(&self, args: &[&str]) -> Result<String, String> {
        let mut all = vec![args[0].to_owned(), self.name.clone()];
        all.extend(args[1..].iter().map(|s| s.to_string()));
        self.olo_screen(&all, None, Wait::Quick)
    }
}

impl Desk for Screen {
    fn context(&self) -> Result<Context, String> {
        let windows: Vec<Window> = serde_json::from_str(&self.read(&["windows"])?).map_err(|e| format!("windows: {e}"))?;
        let Some(focused) = windows.iter().find(|w| w.focused).map(|w| w.id.to_string()) else {
            return Ok(Context { windows, focused: None, menus: Menus::default(), apps: self.apps.clone() });
        };
        // The tree and the menus side by side: each is a process of its own.
        let (tree, menus) = std::thread::scope(|s| {
            let tree = s.spawn(|| self.read(&["tree", "--window", &focused, "--json", "--visible-only"]));
            let menus = self.read(&["menus", "--window", &focused]);
            (tree.join().unwrap_or_else(|_| Err("tree: panicked".into())), menus)
        });
        let trees: Vec<WindowTree> = serde_json::from_str(&tree?).map_err(|e| format!("tree: {e}"))?;
        // An app with no menu bar has none: not an error.
        let menus = menus.ok().and_then(|m| serde_json::from_str(&m).ok()).unwrap_or_default();
        Ok(Context { windows, focused: trees.into_iter().next(), menus, apps: self.apps.clone() })
    }

    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String> {
        let name = self.name.clone();
        let find = |t: &Target| {
            let mut a = Vec::new();
            if let Some(r) = &t.role {
                a.extend(["--role".to_owned(), r.clone()]);
            }
            if !t.name.is_empty() {
                a.extend(["--name".to_owned(), t.name.clone()]);
            }
            if let Some(i) = t.index {
                a.extend(["--index".to_owned(), i.to_string()]);
            }
            if let Some(w) = t.window {
                a.extend(["--window".to_owned(), w.to_string()]);
            }
            a
        };
        let mut stdin = None;
        let args: Vec<String> = match action {
            Action::Invoke { command, window } => {
                let mut a = vec!["invoke".into(), name, command.clone()];
                if let Some(w) = window {
                    a.extend(["--window".into(), w.to_string()]);
                }
                a
            }
            Action::Click { target, double } => {
                let mut a = vec!["click".into(), name];
                a.extend(find(target));
                if *double {
                    a.push("--double".into());
                }
                a
            }
            Action::Set { target, text } => {
                let mut a = vec!["set".into(), name];
                a.extend(find(target));
                a.push(text.clone());
                a
            }
            Action::Type { text } => {
                stdin = Some(text.as_str());
                vec!["type".into(), name, "--stdin".into()]
            }
            Action::Key { chords } => {
                let mut a = vec!["key".into(), name];
                a.extend(chords.iter().cloned());
                a
            }
            Action::Run { program } => {
                let mut a = vec!["run".into(), name];
                if wait == Wait::Quick {
                    a.push("--quick".into());
                }
                a.push("--".into());
                a.extend(program.iter().cloned());
                a
            }
            Action::Focus { window } => vec!["focus".into(), name, "--window".into(), window.to_string()],
            Action::Close { window } => {
                let mut a = vec!["close".into(), name];
                if let Some(w) = window {
                    a.extend(["--window".into(), w.to_string()]);
                }
                a
            }
            Action::Scroll { dy } => {
                let mut a = vec!["scroll".into(), name, "0".into(), dy.to_string()];
                // Over the focused window's middle, wherever the pointer is.
                let windows: Vec<Window> = serde_json::from_str(&self.read(&["windows"])?).map_err(|e| format!("windows: {e}"))?;
                if let Some(c) = windows.iter().find(|w| w.focused).and_then(|w| w.content) {
                    a.extend(["--at".into(), format!("{},{}", (c.x + c.width / 2.0).round(), (c.y + c.height / 2.0).round())]);
                }
                a
            }
        };
        let start = Instant::now();
        let out = self.olo_screen(&args, stdin, wait)?;
        let ms = start.elapsed().as_millis() as u64;
        let json: serde_json::Value = serde_json::from_str(&out).unwrap_or(serde_json::Value::Null);
        Ok(Acted { ms, after: json.get("after").cloned().unwrap_or(json) })
    }
}
