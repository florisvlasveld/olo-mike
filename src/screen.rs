//! The desktop Hark acts on: an Olo screen, read and driven through
//! `olo-screen`, the interface Olo documents for agents. Reading the screen
//! (windows, the focused window's widgets, its app's menus) takes a few
//! milliseconds; an action answers once the screen has settled, or at once
//! with [`Wait::Quick`].
//!
//! Everything Hark decides is an [`Action`] on a [`Desk`]. The real desk
//! is a [`Screen`]; tests use one of their own.

use std::collections::HashMap;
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
    /// Its open menus, dropdowns and tooltips. While a GTK or Qt app's
    /// menu is open, `olo-screen` says no window has the focus.
    #[serde(default)]
    pub popups: Vec<Rect>,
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
    /// None of it shows: scrolled out of its scroll view, or clipped.
    #[serde(default)]
    pub offscreen: bool,
    /// What a click with no place does (Chrome's tabs: `tab 1234`).
    /// `olo-screen` takes such a click only without `--window`.
    #[serde(default)]
    pub command: Option<String>,
}

impl Node {
    /// Its name as a person reads it (without the marks that only set
    /// the text's direction), if it has one.
    pub fn named(&self) -> Option<String> {
        self.name.as_deref().map(clean).filter(|n| !n.trim().is_empty())
    }

    /// Whether a person acts on it (clicks it, types into it), as against
    /// what only says something: `olo-screen`'s roles for that, and
    /// anything that takes clicks.
    pub fn acted_on(&self) -> bool {
        self.clickable || ACTED_ON.contains(&self.role.as_str())
    }
}

/// The roles `olo-screen` takes as acted on (`find::acted_on`).
const ACTED_ON: &[&str] = &[
    "Button",
    "ToggleButton",
    "CheckBox",
    "RadioButton",
    "TextInput",
    "MultilineTextInput",
    "SearchInput",
    "PasswordInput",
    "SpinButton",
    "ComboBox",
    "MenuItem",
    "Menu",
    "Tab",
    "Link",
    "ListItem",
    "Row",
    "Cell",
    "Slider",
];

/// The roles that take typing, as `olo-screen` has them, but for a page's
/// Document: in Chrome that is the page, which typing doesn't fill in.
pub const TAKES_TEXT: &[&str] = &["TextInput", "MultilineTextInput", "SearchInput", "PasswordInput", "ComboBox", "SpinButton", "Terminal"];

/// What a person sees in front of the rest of a window, and acts on first.
const IN_FRONT: &[&str] = &["Dialog", "AlertDialog", "Menu", "PopupMenu"];

/// An open menu's or dropdown's place, in a window's tree.
#[derive(Debug, Clone, Deserialize)]
pub struct Popup {
    pub frame: Rect,
}

/// A window's widgets: all of them, shown or not, as `olo-screen tree
/// --json` gives them without `--visible-only`.
#[derive(Debug, Clone, Deserialize)]
pub struct WindowTree {
    pub window: u64,
    pub app_id: String,
    pub title: String,
    #[serde(default)]
    pub focused: bool,
    /// Where its content is on the screen.
    #[serde(default)]
    pub content: Option<Rect>,
    #[serde(default)]
    pub popups: Vec<Popup>,
    pub nodes: Vec<Node>,
}

/// A widget as Hark lists it and matches what was said against it: a
/// node that shows, left after [`WindowTree::widgets`] folds the window.
#[derive(Debug, Clone, Copy)]
pub struct Widget<'a> {
    pub node: &'a Node,
    /// What `olo-screen click --index` takes for it: how many come before
    /// it in the window, shown or not, with its role and name (its role
    /// alone, for one with no name). `olo-screen` counts the whole window,
    /// and on a web page that is the whole page.
    pub index: usize,
    /// It has the keyboard: the first node that says it has, as
    /// `olo-screen` reports the focus.
    pub focused: bool,
    /// In a dialog or an open menu.
    pub front: bool,
    /// On a web page: inside a Document.
    pub on_page: bool,
    /// Inside a table row that is listed by its name.
    pub in_row: bool,
}

impl Widget<'_> {
    /// A click on it, as `olo-screen` finds it: by role, name and index
    /// in its window. One done by a command (Chrome's tabs) goes without
    /// the window, which `olo-screen` refuses for those.
    pub fn target(&self, window: u64) -> Target {
        let n = self.node;
        let by_command = n.command.is_some() && (n.width <= 0.0 || n.height <= 0.0);
        Target {
            role: Some(n.role.clone()),
            name: n.name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_default(),
            index: (self.index > 0).then_some(self.index),
            window: (!by_command).then_some(window),
        }
    }
}

impl WindowTree {
    /// Whether `n` shows, as `olo-screen tree --visible-only` decides:
    /// some of it inside the window's content or an open menu, or a
    /// command doing what a click would (Chrome's tabs), and not scrolled
    /// or clipped away.
    pub fn shows(&self, n: &Node) -> bool {
        if n.offscreen {
            return false;
        }
        let within = |c: &Rect| n.x < c.x + c.width && n.y < c.y + c.height && n.x + n.width > c.x && n.y + n.height > c.y;
        let inside = self.content.as_ref().is_none_or(within) || self.popups.iter().any(|p| within(&p.frame));
        (n.width > 0.0 && n.height > 0.0 && inside) || n.command.is_some()
    }

    /// The widgets that show, in tree order, each said once. A widget
    /// with another of the same name inside it is one thing (a list item
    /// and its link, a button and its toggle, a cell and its link): the
    /// inner one is kept, as a click needs it, unless only the outer one
    /// is acted on (a button and its label). A widget with no name around
    /// one named thing to act on (a web list's option around its link)
    /// is left out too. The same folding serves the fast path and the
    /// model's screen, so both mean the same widgets.
    pub fn widgets(&self) -> Vec<Widget<'_>> {
        let nodes = &self.nodes;
        let at: HashMap<u64, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let parent: Vec<Option<usize>> = nodes.iter().enumerate().map(|(i, n)| n.parent.and_then(|p| at.get(&p).copied()).filter(|&p| p < i)).collect();
        let shown: Vec<bool> = nodes.iter().map(|n| self.shows(n)).collect();
        let names: Vec<Option<String>> = nodes.iter().map(|n| n.named().map(|s| same_words(&s))).collect();
        let first_focus = nodes.iter().position(|n| n.focused);
        // `olo-screen`'s index: in tree order, over every node but one
        // repeating the one before it and one with nowhere to click; by
        // name or value, or by role alone.
        let mut index = vec![0; nodes.len()];
        let mut repeat = vec![false; nodes.len()];
        let mut by_text: HashMap<(String, &str), usize> = HashMap::new();
        let mut by_role: HashMap<String, usize> = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            repeat[i] = i > 0 && same_place(&nodes[i - 1], n);
            let role = n.role.to_ascii_lowercase();
            index[i] = match n.name.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(name) => by_text.get(&(role.clone(), name)).copied().unwrap_or(0),
                None => by_role.get(&role).copied().unwrap_or(0),
            };
            if !repeat[i] && ((n.width > 0.0 && n.height > 0.0) || n.command.is_some()) {
                *by_role.entry(role.clone()).or_default() += 1;
                let (name, value) = (n.name.as_deref(), n.value.as_deref().filter(|v| Some(*v) != n.name.as_deref()));
                for text in [name, value].into_iter().flatten() {
                    *by_text.entry((role.clone(), text)).or_default() += 1;
                }
            }
        }
        // The nearest named node that shows above each, and how many
        // nodes that show each has right under it.
        let mut above: Vec<Option<usize>> = vec![None; nodes.len()];
        let mut kids: Vec<(usize, Option<usize>)> = vec![(0, None); nodes.len()];
        for i in 0..nodes.len() {
            if let Some(p) = parent[i] {
                above[i] = if names[p].is_some() && shown[p] { Some(p) } else { above[p] };
                if shown[i] {
                    kids[p].0 += 1;
                    kids[p].1 = Some(i);
                }
            }
        }
        let mut gone = vec![false; nodes.len()];
        for i in 0..nodes.len() {
            if !shown[i] {
                continue;
            }
            // A named thing inside one of the same name: the nearest still
            // listed, so that a Cell dropped between two Rows of one name
            // (Hacker News's top bar) leaves the inner Row to the outer.
            let mut o = above[i];
            while let Some(x) = o
                && gone[x]
            {
                o = above[x];
            }
            if let (Some(o), Some(name)) = (o, &names[i])
                && names[o].as_ref() == Some(name)
            {
                let (outer, inner) = (&nodes[o], &nodes[i]);
                let row_cell = outer.role == "Row" && !matches!(inner.role.as_str(), "Link" | "Button" | "CheckBox");
                if !row_cell && (inner.acted_on() || !outer.acted_on()) {
                    gone[o] = true;
                } else {
                    gone[i] = true;
                }
            }
            // Something with no name around one named thing to act on.
            let n = &nodes[i];
            if names[i].is_none()
                && n.value.as_deref().is_none_or(|v| v.trim().is_empty())
                && let (1, Some(only)) = kids[i]
                && names[only].is_some()
                && nodes[only].acted_on()
            {
                gone[i] = true;
            }
        }
        let mut front = vec![false; nodes.len()];
        let mut on_page = vec![false; nodes.len()];
        let mut in_row = vec![false; nodes.len()];
        let mut out = Vec::new();
        for (i, n) in nodes.iter().enumerate() {
            if let Some(p) = parent[i] {
                front[i] = front[p];
                on_page[i] = on_page[p] || nodes[p].role == "Document";
                in_row[i] = in_row[p] || (nodes[p].role == "Row" && names[p].is_some() && shown[p] && !gone[p]);
            }
            front[i] |= shown[i] && IN_FRONT.contains(&n.role.as_str());
            if shown[i] && !gone[i] && !repeat[i] {
                out.push(Widget { node: n, index: index[i], focused: first_focus == Some(i), front: front[i], on_page: on_page[i], in_row: in_row[i] });
            }
        }
        out
    }
}

/// Whether `b` repeats `a` where it is, as `olo-screen` folds such a node.
fn same_place(a: &Node, b: &Node) -> bool {
    a.role == b.role && a.name == b.name && a.value == b.value && a.x == b.x && a.y == b.y
}

/// A name as names are compared for being the same: its words, in lower
/// case, single spaced.
fn same_words(s: &str) -> String {
    s.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>().join(" ")
}

/// `s` without the marks that only set the text's direction (GNOME
/// Calculator's brackets key is “\u{200e}( )”).
pub fn clean(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect()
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

/// A command a program takes only as keys: Chrome has no menus that
/// `olo-screen` can read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyCommand {
    pub label: &'static str,
    /// As `olo-screen key` takes them. Olo's keys are a Mac's, whatever
    /// the program: ⌘[ goes back in Chrome, where Alt+Left moves a word.
    pub keys: &'static str,
    /// Other ways to say it.
    pub also: &'static [&'static str],
}

/// The programs that are Chrome underneath (`CHROMIUM_APPS` in Olo's
/// `app_keys.rs`).
const CHROMIUM: &[&str] = &["google-chrome", "google-chrome-beta", "google-chrome-unstable", "chromium", "chromium-browser", "brave-browser", "microsoft-edge"];

const fn k(label: &'static str, keys: &'static str, also: &'static [&'static str]) -> KeyCommand {
    KeyCommand { label, keys, also }
}

/// Chrome's commands, with the keys Olo's keyboard profile gives them
/// (Olo's `app_keys`, a Mac's), and a page's own editing keys.
pub const CHROME_KEYS: &[KeyCommand] = &[
    k("Back", "Cmd+[", &["go back", "previous page", "terug", "ga terug", "vorige pagina"]),
    k("Forward", "Cmd+]", &["go forward", "next page", "vooruit", "ga vooruit", "volgende pagina"]),
    k("Reload", "Cmd+R", &["refresh", "reload page", "refresh page", "vernieuw", "ververs", "herlaad", "opnieuw laden"]),
    k("New Tab", "Cmd+T", &["nieuw tabblad"]),
    k("Close Tab", "Cmd+W", &["sluit tabblad", "tabblad sluiten"]),
    k("Reopen Closed Tab", "Shift+Cmd+T", &["reopen tab", "heropen tabblad"]),
    k("New Window", "Cmd+N", &["nieuw venster"]),
    k("Open Location", "Cmd+L", &["address bar", "location bar", "adresbalk"]),
    k("Find", "Cmd+F", &["find on page", "find in page", "zoek op pagina"]),
    k("Find Next", "Cmd+G", &[]),
    k("Find Previous", "Shift+Cmd+G", &[]),
    k("Zoom In", "Cmd+=", &["bigger", "larger", "groter", "inzoomen"]),
    k("Zoom Out", "Cmd+-", &["smaller", "kleiner", "uitzoomen"]),
    k("Actual Size", "Cmd+0", &["reset zoom", "normal size", "werkelijke grootte"]),
    k("Bookmark This Tab", "Cmd+D", &["bookmark this page", "add bookmark", "bladwijzer toevoegen"]),
    k("History", "Cmd+Y", &["show history", "geschiedenis"]),
    k("Downloads", "Alt+Cmd+L", &["show downloads"]),
    k("Enter Full Screen", "Ctrl+Cmd+F", &["full screen", "volledig scherm"]),
    k("Select All", "Cmd+A", &["selecteer alles", "alles selecteren"]),
    k("Copy", "Cmd+C", &["kopieer", "kopiëren"]),
    k("Cut", "Cmd+X", &["knip", "knippen"]),
    k("Paste", "Cmd+V", &["plak", "plakken"]),
    k("Undo", "Cmd+Z", &["ongedaan maken"]),
    k("Redo", "Shift+Cmd+Z", &["opnieuw doen"]),
];

/// A program that can be started: its name as people say it, and its
/// command line.
#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    pub program: Vec<String>,
}

/// What is on the screen when the person speaks: the windows, the focused
/// window's widgets, its app's menus, and the apps there are.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub windows: Vec<Window>,
    pub focused: Option<WindowTree>,
    pub menus: Menus,
    pub apps: Vec<App>,
}

impl Context {
    /// The window a person speaks to: the focused one, or, while a GTK or
    /// Qt app's menu is open (`olo-screen` then says no window has the
    /// focus), the one with the menu.
    pub fn spoken_to(windows: &[Window]) -> Option<&Window> {
        windows.iter().find(|w| w.focused).or_else(|| windows.iter().find(|w| !w.popups.is_empty()))
    }

    pub fn focused_window(&self) -> Option<&Window> {
        Context::spoken_to(&self.windows)
    }

    /// The focused app's commands that are keys alone: Chrome's, which has
    /// no menus to read.
    pub fn key_commands(&self) -> &'static [KeyCommand] {
        match self.focused_window() {
            Some(w) if self.menus.entries.is_empty() && CHROMIUM.contains(&w.app_id.as_str()) => CHROME_KEYS,
            _ => &[],
        }
    }

    /// What is in front in the focused window, which Esc puts away: a
    /// dialog on a page, or an open menu.
    pub fn in_front(&self) -> Option<String> {
        let tree = self.focused.as_ref()?;
        let n = tree.nodes.iter().find(|n| IN_FRONT.contains(&n.role.as_str()) && tree.shows(n))?;
        Some(match n.role.as_str() {
            "Dialog" | "AlertDialog" => n.named().map_or_else(|| "the dialog".to_owned(), |name| format!("the dialog “{name}”")),
            _ => "the open menu".to_owned(),
        })
    }

    /// A context read from `olo-screen` output saved to files (the
    /// fixtures in `tests/fixtures`): `windows` as `olo-screen windows`
    /// prints it, `tree` as `tree --json` for one window, `menus` as
    /// `menus`. The tree's window is taken as the focused one.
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
    /// Type into whatever has the keyboard. A newline presses Return.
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
            Some(r) => format!("{r} “{}”", clean(&t.name)),
            None => format!("“{}”", clean(&t.name)),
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
        let mut windows: Vec<Window> = serde_json::from_str(&self.read(&["windows"])?).map_err(|e| format!("windows: {e}"))?;
        let Some(id) = Context::spoken_to(&windows).map(|w| w.id) else {
            return Ok(Context { windows, focused: None, menus: Menus::default(), apps: self.apps.clone() });
        };
        // The window with an open menu has the keyboard: for Hark, the
        // focus.
        for w in &mut windows {
            w.focused = w.id == id;
        }
        let window = id.to_string();
        // The whole tree, not only what shows: `olo-screen` counts every
        // node in `--index`, so Hark can only number what shows as it does
        // with all of them. (It reads them all either way.) The tree and
        // the menus side by side: each is a process of its own.
        let (tree, menus) = std::thread::scope(|s| {
            let tree = s.spawn(|| self.read(&["tree", "--window", &window, "--json"]));
            let menus = self.read(&["menus", "--window", &window]);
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
        // Each a run of `olo-screen`: its arguments, and what it reads.
        let mut runs: Vec<(Vec<String>, Option<&str>)> = Vec::new();
        match action {
            Action::Invoke { command, window } => {
                let mut a = vec!["invoke".into(), name, command.clone()];
                if let Some(w) = window {
                    a.extend(["--window".into(), w.to_string()]);
                }
                runs.push((a, None));
            }
            Action::Click { target, double } => {
                let mut a = vec!["click".into(), name];
                a.extend(find(target));
                if *double {
                    a.push("--double".into());
                }
                runs.push((a, None));
            }
            Action::Set { target, text } => {
                let mut a = vec!["set".into(), name];
                a.extend(find(target));
                a.push(text.clone());
                runs.push((a, None));
            }
            Action::Type { text } => {
                // A newline is Return, pressed: typed, it doesn't run a
                // command in Terminal.
                for (i, line) in text.split('\n').enumerate() {
                    if i > 0 {
                        runs.push((vec!["key".into(), name.clone(), "Enter".into()], None));
                    }
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    if !line.is_empty() || text.is_empty() {
                        runs.push((vec!["type".into(), name.clone(), "--stdin".into()], Some(line)));
                    }
                }
            }
            Action::Key { chords } => {
                let mut a = vec!["key".into(), name];
                a.extend(chords.iter().cloned());
                runs.push((a, None));
            }
            Action::Run { program } => {
                let mut a = vec!["run".into(), name];
                if wait == Wait::Quick {
                    a.push("--quick".into());
                }
                a.push("--".into());
                a.extend(program.iter().cloned());
                runs.push((a, None));
            }
            Action::Focus { window } => runs.push((vec!["focus".into(), name, "--window".into(), window.to_string()], None)),
            Action::Close { window } => {
                let mut a = vec!["close".into(), name];
                if let Some(w) = window {
                    a.extend(["--window".into(), w.to_string()]);
                }
                runs.push((a, None));
            }
            Action::Scroll { dy } => {
                let mut a = vec!["scroll".into(), name, "0".into(), dy.to_string()];
                // Over the focused window's middle, wherever the pointer is.
                let windows: Vec<Window> = serde_json::from_str(&self.read(&["windows"])?).map_err(|e| format!("windows: {e}"))?;
                if let Some(c) = Context::spoken_to(&windows).and_then(|w| w.content) {
                    a.extend(["--at".into(), format!("{},{}", (c.x + c.width / 2.0).round(), (c.y + c.height / 2.0).round())]);
                }
                runs.push((a, None));
            }
        }
        let start = Instant::now();
        let mut out = String::new();
        let last = runs.len().saturating_sub(1);
        for (i, (args, stdin)) in runs.iter().enumerate() {
            out = self.olo_screen(args, *stdin, if i == last { wait } else { Wait::Quick })?;
        }
        let ms = start.elapsed().as_millis() as u64;
        let json: serde_json::Value = serde_json::from_str(&out).unwrap_or(serde_json::Value::Null);
        Ok(Acted { ms, after: json.get("after").cloned().unwrap_or(json) })
    }
}
