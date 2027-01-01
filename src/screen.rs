//! The desktop Mike acts on: an Olo screen, read and driven through
//! `olo-screen`, the interface Olo documents for agents. Reading the screen
//! (windows, the focused window's widgets, its app's menus) takes a few
//! milliseconds; an action answers once the screen has settled, or at once
//! with [`Wait::Quick`].
//!
//! Everything Mike decides is an [`Action`] on a [`Desk`]. The real desk
//! is a [`Screen`]; tests use one of their own.

use crate::arrange::Placed;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// A window, as `olo-screen windows` lists it.
#[derive(Debug, Clone, Deserialize, Default)]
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
    /// All of it, with its tab and border.
    #[serde(default)]
    pub frame: Option<Rect>,
    /// The program it is of.
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub workspace: u32,
    /// How many windows lie over it.
    #[serde(default)]
    pub stack: u32,
    /// Its open menus, dropdowns and tooltips. While a GTK or Qt app's
    /// menu is open, `olo-screen` says no window has the focus.
    #[serde(default)]
    pub popups: Vec<Rect>,
    /// The name in `act.never_in` that keeps Mike out of it: its title is
    /// that name then, and nothing in it is read ([`KeptOut::hide`]).
    #[serde(skip)]
    pub kept_out: Option<String>,
    /// The name in `act.look_only` by which Mike reads it and does nothing
    /// in it.
    #[serde(skip)]
    pub look_only: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Default)]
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
    /// Where its open menus and dropdowns are (their items are nodes of it).
    #[serde(default)]
    pub popups: Vec<Rect>,
    pub nodes: Vec<Node>,
}

/// A widget as Mike lists it and matches what was said against it: a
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
        let inside = self.content.as_ref().is_none_or(within) || self.popups.iter().any(within);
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
#[derive(Default, Debug, Clone, Deserialize)]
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

/// A program that can be started: its name as people say it, its command
/// line, and the desktop entry that has them (`org.gnome.Calculator`; none
/// for Olo's own).
#[derive(Debug, Clone, Default)]
pub struct App {
    pub name: String,
    pub program: Vec<String>,
    pub id: String,
    /// Its name in the languages the person speaks, by its desktop entry.
    pub theirs: Vec<String>,
    /// What the person's standing instructions call it as well (“email”, by
    /// “Use Thunderbird for email”), and what they call another app instead
    /// ([`crate::apps::instructed`]).
    pub also: Vec<String>,
    pub not: Vec<String>,
    /// What its desktop entry says it is for (`GenericName`, `Keywords`), in
    /// English and the languages the person speaks. Many apps may say the
    /// same, and some say much, so these never open an app by themselves.
    pub about: Vec<String>,
    /// What it can do at once (`Actions`).
    pub does: Vec<Does>,
}

/// Something an app does at once when it is started in another way: “Turn
/// Off”, by its desktop entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Does {
    pub name: String,
    /// Its name in the languages the person speaks.
    pub theirs: Vec<String>,
    /// What the person calls it (`told.rs`), as the fast path compares it.
    pub also: Vec<String>,
    pub program: Vec<String>,
}

impl App {
    /// The name of its program, without where it is. Flatpak starts every
    /// app of its own, so there it is the end of the app's id: “Zed” for
    /// `flatpak run … dev.zed.Zed`.
    pub fn bin(&self) -> &str {
        let last = |p: &'_ str, by: char| p.rfind(by).map_or(0, |i| i + 1);
        let Some(first) = self.program.first() else { return "" };
        let bin = &first[last(first, '/')..];
        match self.program.iter().skip(1).filter(|w| !w.starts_with('-')).nth(1) {
            Some(app) if bin == "flatpak" => &app[last(app, '.')..],
            _ => bin,
        }
    }
}

/// What is on the screen when the person speaks: the windows, the focused
/// window's widgets, its app's menus, and the apps there are.
#[derive(Debug, Clone, Default)]
pub struct Context {
    pub windows: Vec<Window>,
    pub focused: Option<WindowTree>,
    pub menus: Menus,
    pub apps: Vec<App>,
    /// The keyboard is in a field of Chrome's own, its address bar or
    /// Find, where Mike's last keys put it ([`crate::guard::follow`]).
    /// `olo-screen` still says that the page's field has it.
    pub own_field: bool,
    /// What the person had in front of them before, newest first.
    pub hand: Vec<crate::hand::Held>,
}

impl Context {
    /// This screen once `target` has the keyboard, as it does after a click
    /// on it or once it is filled in.
    pub fn focusing(&self, target: &Target) -> Context {
        let mut then = Context { own_field: false, ..self.clone() };
        if let Some(t) = &mut then.focused {
            let same = |w: &Widget| target.role.as_deref().is_none_or(|r| r.eq_ignore_ascii_case(&w.node.role)) && w.node.name.as_deref().unwrap_or("") == target.name && target.index.unwrap_or(0) == w.index;
            let id = t.widgets().iter().find(|w| same(w)).map(|w| w.node.id);
            for n in &mut t.nodes {
                n.focused = Some(n.id) == id;
            }
        }
        then
    }

    /// The window a person speaks to: the focused one, or, while a GTK or
    /// Qt app's menu is open (`olo-screen` then says no window has the
    /// focus), the one with the menu.
    pub fn spoken_to(windows: &[Window]) -> Option<&Window> {
        windows.iter().find(|w| w.focused).or_else(|| windows.iter().find(|w| !w.popups.is_empty()))
    }

    pub fn focused_window(&self) -> Option<&Window> {
        Context::spoken_to(&self.windows)
    }

    /// The name in `act.never_in` that keeps Mike out of the window in
    /// front, whose widgets and menus weren't read then.
    pub fn kept_out(&self) -> Option<&str> {
        self.focused_window().and_then(|w| w.kept_out.as_deref())
    }

    /// The name in `act.look_only` by which Mike only reads the window in
    /// front.
    pub fn look_only(&self) -> Option<&str> {
        self.focused_window().and_then(|w| w.look_only.as_deref())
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
        Context::from_texts(&read(windows)?, &read(tree)?, &read(menus)?, apps)
    }

    /// [`Context::from_files`], with what is in the files.
    pub fn from_texts(windows: &str, tree: &str, menus: &str, apps: Vec<App>) -> Result<Context, String> {
        let mut windows: Vec<Window> = serde_json::from_str(windows).map_err(|e| e.to_string())?;
        let trees: Vec<WindowTree> = serde_json::from_str(tree).map_err(|e| e.to_string())?;
        let menus: Menus = serde_json::from_str(menus).map_err(|e| e.to_string())?;
        let focused = trees.into_iter().next();
        if let Some(t) = &focused {
            for w in &mut windows {
                w.focused = w.id == t.window;
            }
        }
        Ok(Context { windows, focused, menus, apps, ..Context::default() })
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

/// One thing Mike does on the screen.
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
    /// What an app does at once ([`Does`]), by its own program.
    Does {
        app: String,
        what: String,
        program: Vec<String>,
    },
    Focus {
        window: u64,
    },
    Close {
        window: Option<u64>,
    },
    /// Put a window out of sight, as it is: Olo's Hide Window.
    Hide {
        window: Option<u64>,
    },
    /// Windows put on a part of the screen, or back.
    Arrange {
        places: Vec<Placed>,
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
            Action::Does { app, what, .. } => format!("choose “{}” in {}", clean(what), clean(app)),
            Action::Focus { window } => format!("switch to window {window}"),
            Action::Close { window: Some(w) } => format!("close window {w}"),
            Action::Close { window: None } => "close the window".into(),
            Action::Hide { window: Some(w) } => format!("hide window {w}"),
            Action::Hide { window: None } => "hide the window".into(),
            Action::Arrange { places } => format!("put {}", crate::arrange::describe(places)),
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

/// Where Mike reads and acts.
pub trait Desk {
    fn context(&self) -> Result<Context, String>;
    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String>;
    /// The person went on talking before anything was done: what a model
    /// makes of the first half isn't wanted any more.
    fn went_on(&self) -> bool {
        false
    }
}

/// The apps the person keeps Mike out of (`act.never_in`) and those it may
/// only look in (`act.look_only`), each named by part of its app id or its
/// window's title, in any capitals. [`Screen`] holds to it for everything
/// Mike does, so no path (a command's later steps, a job, a suggestion put
/// in) can go round it.
#[derive(Debug, Clone, Default)]
pub struct KeptOut {
    never: Vec<String>,
    look: Vec<String>,
}

impl KeptOut {
    pub fn new(never_in: &[String], look_only: &[String]) -> KeptOut {
        let named = |all: &[String]| all.iter().filter(|n| !n.trim().is_empty()).cloned().collect();
        KeptOut { never: named(never_in), look: named(look_only) }
    }

    fn is_empty(&self) -> bool {
        self.never.is_empty() && self.look.is_empty()
    }

    pub(crate) fn of(&self, app_id: &str, title: &str) -> Option<&str> {
        KeptOut::among(&self.never, app_id, title)
    }

    fn among<'a>(names: &'a [String], app_id: &str, title: &str) -> Option<&'a str> {
        let (id, title) = (app_id.to_lowercase(), title.to_lowercase());
        names
            .iter()
            .find(|n| {
                let n = n.trim().to_lowercase();
                id.contains(&n) || title.contains(&n)
            })
            .map(String::as_str)
    }

    /// Marks the windows Mike is kept out of, and puts the app's name where
    /// their titles were: a title can say whose password is open. Those it
    /// may only look in are marked too, and keep their titles.
    fn hide(&self, windows: &mut [Window]) {
        for w in windows {
            w.look_only = KeptOut::among(&self.look, &w.app_id, &w.title).map(str::to_owned);
            if let Some(name) = self.of(&w.app_id, &w.title).map(str::to_owned) {
                w.title.clone_from(&name);
                w.kept_out = Some(name);
            }
        }
    }

    /// What `olo-screen` answers after an action, without what is in a
    /// window Mike is kept out of.
    fn clean(&self, mut after: serde_json::Value, windows: &[Window]) -> serde_json::Value {
        let Some(o) = after.as_object_mut() else { return after };
        let front = o.get("window").and_then(|w| self.of(w["app_id"].as_str().unwrap_or(""), w["title"].as_str().unwrap_or("")));
        if let Some(name) = front.map(str::to_owned) {
            for k in ["focused", "tree", "picture"] {
                o.remove(k);
            }
            if let Some(w) = o.get_mut("window") {
                w["title"] = name.into();
            }
        }
        // `olo-screen` writes each window as a line of text, its title in it.
        if o.contains_key("windows") {
            o.insert("windows".into(), windows.iter().map(window_line).collect());
        }
        after
    }
}

/// Why `action` can't be done with `windows` open, if it would act in a
/// window Mike is kept out of or may only look in. Starting such an app and
/// going to or from its window, or hiding it, reads nothing in it and does nothing there;
/// one to look in can be scrolled as well.
pub fn refuses(action: &Action, windows: &[Window]) -> Option<String> {
    let named = match action {
        // (What an app does at once is judged by the app: [`Screen::act`].)
        Action::Run { .. } | Action::Does { .. } | Action::Focus { .. } | Action::Hide { .. } | Action::Arrange { .. } => return None,
        Action::Invoke { window, .. } | Action::Close { window } => *window,
        Action::Click { target, .. } | Action::Set { target, .. } => target.window,
        Action::Type { .. } | Action::Key { .. } | Action::Scroll { .. } => None,
    };
    let w = match named {
        Some(id) => windows.iter().find(|w| w.id == id),
        // With no window in front, `olo-screen` looks for what to click in
        // all of them.
        None if matches!(action, Action::Click { .. } | Action::Set { .. }) => Context::spoken_to(windows).or_else(|| windows.iter().find(|w| w.kept_out.is_some() || w.look_only.is_some())),
        None => Context::spoken_to(windows),
    }?;
    let looks = || w.look_only.as_deref().filter(|_| !matches!(action, Action::Scroll { .. })).map(only_looks);
    w.kept_out.as_deref().map(keeps_out).or_else(looks)
}

/// What the person and the model are told of an app Mike only looks in.
pub fn only_looks(app: &str) -> String {
    format!("Mike only looks in {app} and does nothing there (settings: act.look_only).")
}

/// What the person and the model are told of an app Mike is kept out of.
pub fn keeps_out(app: &str) -> String {
    format!("Mike doesn't read or act in {app} (settings: act.never_in).")
}

/// A window on one line, as `olo-screen` writes it: its id, title and app,
/// and whether it has the focus or is minimized.
pub fn window_line(w: &Window) -> String {
    let mut l = format!("{} {:?} ({})", w.id, w.title, w.app_id);
    for (on, word) in [(w.focused, "focused"), (w.minimized, "minimized")] {
        if on {
            l.push(' ');
            l.push_str(word);
        }
    }
    l
}

/// How long something an app does at once may take before Mike goes on
/// without knowing how it ended.
const AT_ONCE: Duration = Duration::from_secs(4);

/// The variables that `olo-screen env` prints for a shell.
fn exported(env: &str) -> Vec<(String, String)> {
    let plain = |v: &str| v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).map_or_else(|| v.to_owned(), |v| v.replace("'\\''", "'"));
    env.lines().filter_map(|l| l.strip_prefix("export ")?.split_once('=')).map(|(k, v)| (k.to_owned(), plain(v))).collect()
}

/// An Olo screen, by name: an Agent Screen (`olo-screen start NAME`).
pub struct Screen {
    pub name: String,
    apps: Vec<App>,
    /// The same, by the names the person gave them (`told.rs`).
    named: Mutex<Option<(Arc<crate::told::Told>, Vec<App>)>>,
    kept_out: KeptOut,
}

impl Screen {
    pub fn new(name: &str) -> Screen {
        let act = &crate::settings::get().act;
        let mut apps = crate::apps::installed();
        crate::apps::instructed(&mut apps, &act.instructions);
        Screen { name: name.to_owned(), apps, named: Mutex::default(), kept_out: KeptOut::new(&act.never_in, &act.look_only) }
    }

    /// The apps, by the names the person gives them now.
    pub fn apps(&self) -> Vec<App> {
        let told = crate::told::now();
        if told.names.is_empty() && !told.memos.iter().any(|m| m.always) {
            return self.apps.clone();
        }
        let mut named = self.named.lock().unwrap();
        if let Some((_, apps)) = named.as_ref().filter(|(was, _)| Arc::ptr_eq(was, &told)) {
            return apps.clone();
        }
        let mut apps = self.apps.clone();
        told.apply(&mut apps);
        *named = Some((told, apps.clone()));
        apps
    }

    /// The windows open, those Mike is kept out of without their titles.
    fn windows(&self) -> Result<Vec<Window>, String> {
        let mut windows: Vec<Window> = serde_json::from_str(&self.read(&["windows"])?).map_err(|e| format!("windows: {e}"))?;
        self.kept_out.hide(&mut windows);
        Ok(windows)
    }

    /// How large the screen is, in points.
    fn size(&self) -> Result<(f64, f64), String> {
        #[derive(Deserialize)]
        struct Listed {
            name: String,
            width: f64,
            height: f64,
        }
        let all: Vec<Listed> = serde_json::from_str(&self.olo_screen(&["list".into()], None, Wait::Quick)?).map_err(|e| format!("list: {e}"))?;
        all.iter().find(|s| s.name == self.name).map(|s| (s.width, s.height)).ok_or_else(|| format!("there is no screen “{}”", self.name))
    }

    fn olo_screen(&self, args: &[String], stdin: Option<&str>, wait: Wait) -> Result<String, String> {
        let _turn = TURNS.turn();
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
            // (Its own sentence is for a program.)
            if msg.contains("is controlling screen") {
                return Err(CONTROLLED.into());
            }
            Err(if msg.is_empty() { format!("olo-screen {} failed", args.first().map_or("", String::as_str)) } else { msg.to_owned() })
        }
    }

    /// Whether `action` clicks a tab of the Chrome in front that can't be
    /// another window's: none is closed to Mike, and those it may only look
    /// in have no tab called that.
    fn only_tab(&self, action: &Action, windows: &[Window]) -> bool {
        let Action::Click { target, .. } = action else { return false };
        let chrome = Context::spoken_to(windows).is_some_and(|w| CHROMIUM.contains(&w.app_id.as_str()));
        if !chrome || target.window.is_some() || target.role.as_deref() != Some("Tab") || windows.iter().any(|w| w.kept_out.is_some()) {
            return false;
        }
        let name = target.name.to_lowercase();
        let has_it = |w: &Window| {
            let trees: Option<Vec<WindowTree>> = self.read(&["tree", "--window", &w.id.to_string(), "--json"]).ok().and_then(|t| serde_json::from_str(&t).ok());
            trees.is_none_or(|t| t.iter().flat_map(|t| &t.nodes).any(|n| n.role == "Tab" && n.name.as_deref().unwrap_or("").to_lowercase().contains(&name)))
        };
        !windows.iter().filter(|w| w.look_only.is_some()).any(has_it)
    }

    /// Starts `program`, which does `what` and ends, or opens a window. Mike
    /// starts it itself, with the screen's environment: `olo-screen run` waits
    /// five seconds for a window that never comes, and doesn't tell whether
    /// it failed (1 January 2027).
    fn does(&self, app: &str, what: &str, program: &[String]) -> Result<Acted, String> {
        use std::os::unix::process::CommandExt as _;
        let start = Instant::now();
        let env = self.read(&["env"])?;
        let [first, rest @ ..] = program else { return Err(format!("{app} doesn't say how.")) };
        let mut cmd = Command::new(first);
        // (In a group of its own: one that stays is the screen's, not Mike's.)
        cmd.args(rest).envs(exported(&env)).env_remove("DISPLAY").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).process_group(0);
        let mut child = cmd.spawn().map_err(|e| format!("{app} can't be started: {e}"))?;
        // What it says is read beside it, so it never waits for a reader.
        let said = child.stderr.take().map(|pipe| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut lines = Vec::new();
                for line in BufReader::new(pipe).split(b'\n').map_while(Result::ok).take(200) {
                    lines.push(String::from_utf8_lossy(&line).trim().to_owned());
                }
                _ = tx.send(lines.into_iter().rfind(|l| !l.is_empty()));
            });
            rx
        });
        let ended = loop {
            match child.try_wait().map_err(|e| format!("{app}: {e}"))? {
                Some(status) => break Some(status),
                None if start.elapsed() > AT_ONCE => break None,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        match ended {
            Some(status) if !status.success() => {
                let why = said.and_then(|rx| rx.recv_timeout(Duration::from_millis(200)).ok().flatten()).unwrap_or_default();
                let why: String = clean(&why).chars().take(160).collect();
                Err(format!("{app} can't do “{what}”. {why}").trim_end().to_owned())
            }
            Some(_) => Ok(Acted { ms: start.elapsed().as_millis() as u64, after: serde_json::Value::Null }),
            // It goes on: a window, or a light that takes its time. Waited
            // for in the background, so nothing is left of it when it ends.
            None => {
                std::thread::spawn(move || child.wait());
                Ok(Acted { ms: start.elapsed().as_millis() as u64, after: serde_json::Value::Null })
            }
        }
    }

    fn read(&self, args: &[&str]) -> Result<String, String> {
        let mut all = vec![args[0].to_owned(), self.name.clone()];
        all.extend(args[1..].iter().map(|s| s.to_string()));
        self.olo_screen(&all, None, Wait::Quick)
    }
}

/// What an action comes to while the person controls the screen: Olo does
/// none of it. Nothing is wrong, and nothing was done.
pub const CONTROLLED: &str = "You have control of my screen. Say “your turn again” when I may go on.";

/// Mike's turns on the screen: how many run now, and whether the next ones
/// wait. Olo gives the person control only between two commands of
/// `olo-screen`, and shows a dialog when one is under way.
struct Turns {
    now: Mutex<(usize, bool)>,
    changed: Condvar,
}

static TURNS: Turns = Turns::new();

/// A command of `olo-screen` that runs.
struct Turn<'a>(&'a Turns);

/// While this is there, Mike leaves the screen alone.
pub struct Still<'a>(&'a Turns);

/// Waits until Mike does nothing on the screen, for `most`, and keeps it so.
/// Whoever holds it can't use the screen either.
pub fn still(most: Duration) -> Option<Still<'static>> {
    TURNS.still(most)
}

impl Turns {
    const fn new() -> Turns {
        Turns { now: Mutex::new((0, false)), changed: Condvar::new() }
    }

    fn turn(&self) -> Turn<'_> {
        let mut now = self.changed.wait_while(self.now.lock().unwrap(), |(_, still)| *still).unwrap();
        now.0 += 1;
        Turn(self)
    }

    fn still(&self, most: Duration) -> Option<Still<'_>> {
        let until = Instant::now() + most;
        let mut now = self.changed.wait_while(self.now.lock().unwrap(), |(_, still)| *still).unwrap();
        now.1 = true;
        // (Gone again when it isn't still in time.)
        let held = Still(self);
        let (now, _) = self.changed.wait_timeout_while(now, until.saturating_duration_since(Instant::now()), |(running, _)| *running > 0).unwrap();
        let none = now.0 == 0;
        drop(now);
        none.then_some(held)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.now.lock().unwrap().0 -= 1;
        self.0.changed.notify_all();
    }
}

impl Drop for Still<'_> {
    fn drop(&mut self) {
        self.0.now.lock().unwrap().1 = false;
        self.0.changed.notify_all();
    }
}

impl Screen {
    /// Whether someone controls it in a program of Olo's own (Agent Screens,
    /// Rex). Of Mike's window `olo-screen` doesn't know: that says it itself
    /// (`Wish::Control`).
    pub fn is_controlled(&self) -> bool {
        self.read(&["wait", "--free", "--timeout", "0"]).is_err_and(|e| e.contains("still controlling"))
    }
}

impl Desk for Screen {
    fn context(&self) -> Result<Context, String> {
        let mut windows = self.windows()?;
        let Some((id, kept_out)) = Context::spoken_to(&windows).map(|w| (w.id, w.kept_out.is_some())) else {
            return Ok(Context { windows, apps: self.apps(), hand: crate::hand::now(), ..Context::default() });
        };
        // The window with an open menu has the keyboard: for Mike, the
        // focus.
        for w in &mut windows {
            w.focused = w.id == id;
        }
        if kept_out {
            return Ok(Context { windows, apps: self.apps(), hand: crate::hand::now(), ..Context::default() });
        }
        let window = id.to_string();
        // The whole tree, not only what shows: `olo-screen` counts every
        // node in `--index`, so Mike can only number what shows as it does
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
        Ok(Context { windows, focused: trees.into_iter().next(), menus, apps: self.apps(), hand: crate::hand::now(), ..Context::default() })
    }

    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String> {
        // With such an app open, what is in front is looked at before each
        // key too: Cmd+Tab can bring it there halfway. And what to click is
        // looked for in the window in front alone, as `olo-screen` looks in
        // every window otherwise, and names what they hold when it finds
        // nothing. (Chrome's tabs, which it finds only without a window,
        // can't be clicked then, unless the others may be looked in and have
        // no tab of that name.)
        let (mut careful, mut front) = (false, None);
        if !self.kept_out.is_empty() {
            let windows = self.windows()?;
            if let Some(why) = refuses(action, &windows) {
                return Err(why);
            }
            careful = windows.iter().any(|w| w.kept_out.is_some() || w.look_only.is_some());
            front = Context::spoken_to(&windows).map(|w| w.id).filter(|_| careful && !self.only_tab(action, &windows));
        }
        if let Action::Does { app, what, program } = action {
            let closed = KeptOut::among(&self.kept_out.never, &program.join(" "), app).map(keeps_out);
            if let Some(why) = closed.or_else(|| KeptOut::among(&self.kept_out.look, &program.join(" "), app).map(only_looks)) {
                return Err(why);
            }
            return self.does(app, what, program);
        }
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
            if let Some(w) = t.window.or(front) {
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
            Action::Key { chords } if careful => runs.extend(chords.iter().map(|c| (vec!["key".into(), name.clone(), c.clone()], None))),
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
            Action::Does { .. } => unreachable!("done above"),
            Action::Focus { window } => runs.push((vec!["focus".into(), name, "--window".into(), window.to_string()], None)),
            Action::Close { window } | Action::Hide { window } => {
                let verb = if matches!(action, Action::Hide { .. }) { "minimize" } else { "close" };
                let mut a = vec![verb.into(), name];
                if let Some(w) = window {
                    a.extend(["--window".into(), w.to_string()]);
                }
                runs.push((a, None));
            }
            Action::Arrange { places } => {
                let windows = self.windows()?;
                let size = self.size()?;
                let there = |p: &Placed| windows.iter().find(|w| w.id == p.window).ok_or(format!("There is no window {} (“{}”) any more.", p.window, clean(&p.title)));
                let front = Context::spoken_to(&windows).map(|w| w.id);
                for p in places {
                    let at = crate::arrange::place(there(p)?, p.to, size).ok_or("olo-screen doesn't say where that window is")?;
                    runs.push((vec!["place".into(), name.clone(), at.x.to_string(), at.y.to_string(), format!("{}x{}", at.width, at.height), "--window".into(), p.window.to_string()], None));
                }
                // One that is put away, or that another window lies over,
                // comes to the front; the one in use stays the one in use.
                let over = |w: &Window| w.minimized || windows.iter().any(|o| !o.minimized && o.workspace == w.workspace && o.stack < w.stack && !places.iter().any(|p| p.window == o.id));
                if places.iter().any(|p| there(p).is_ok_and(over)) {
                    let mut raise: Vec<u64> = places.iter().map(|p| p.window).collect();
                    raise.sort_by_key(|id| Some(*id) == front);
                    runs.extend(raise.into_iter().map(|id| (vec!["focus".into(), name.clone(), "--window".into(), id.to_string()], None)));
                }
            }
            Action::Scroll { dy } => {
                let mut a = vec!["scroll".into(), name, "0".into(), dy.to_string()];
                // Over the focused window's middle, wherever the pointer is.
                let windows = self.windows()?;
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
            if careful
                && i > 0
                && let Some(why) = refuses(action, &self.windows()?)
            {
                return Err(why);
            }
            out = self.olo_screen(args, *stdin, if i == last { wait } else { Wait::Quick })?;
        }
        let ms = start.elapsed().as_millis() as u64;
        let json: serde_json::Value = serde_json::from_str(&out).unwrap_or(serde_json::Value::Null);
        let mut after = json.get("after").cloned().unwrap_or(json);
        if !self.kept_out.is_empty() {
            let windows = if after.get("windows").is_some() { self.windows()? } else { Vec::new() };
            after = self.kept_out.clean(after, &windows);
        }
        Ok(Acted { ms, after })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, app_id: &str, title: &str, focused: bool) -> Window {
        serde_json::from_value(serde_json::json!({"id": id, "app_id": app_id, "title": title, "focused": focused})).unwrap()
    }

    /// Mike stands still once the step it is in has ended, the next one waits
    /// until it may go on, and a step that takes too long isn't waited for.
    #[test]
    fn mike_stands_still_between_two_steps() {
        static TURNS: Turns = Turns::new();
        let short = Duration::from_millis(40);
        let step = TURNS.turn();
        assert!(TURNS.still(short).is_none(), "a step was under way");
        drop(TURNS.turn());
        let began = Instant::now();
        let ends = std::thread::spawn(move || {
            std::thread::sleep(short);
            drop(step);
        });
        let still = TURNS.still(Duration::from_secs(5)).unwrap();
        assert!(began.elapsed() >= short);
        let next = std::thread::spawn(move || {
            drop(TURNS.turn());
            began.elapsed()
        });
        std::thread::sleep(short);
        let gone_on = began.elapsed();
        drop(still);
        assert!(next.join().unwrap() >= gone_on);
        ends.join().unwrap();
    }

    /// A window with a menu open is read, and the menu's items show where
    /// they hang outside it. (As `olo-screen` wrote it with StyledEdit's
    /// Edit menu open, 30 December 2026: no command could be done then.)
    #[test]
    fn a_window_with_a_menu_open_is_read() {
        let item = |id: u64, name: &str, y: f64| serde_json::json!({"id": id, "parent": 1, "role": "MenuItem", "name": name, "x": 343.0, "y": y, "width": 254.0, "height": 20.0, "enabled": true, "clickable": true});
        let tree: WindowTree = serde_json::from_value(serde_json::json!({
            "window": 1, "app_id": "olo.styled-edit", "title": "notes.md", "focused": true,
            "content": {"x": 299, "y": 34, "width": 842, "height": 300},
            "nodes": [item(2, "Undo Typing", 60.0), item(3, "Check Spelling While Typing", 415.0), item(4, "Elsewhere", 700.0)],
            "popups": [{"x": 342, "y": 59, "width": 256, "height": 382}]
        }))
        .unwrap();
        assert_eq!(tree.nodes.iter().map(|n| tree.shows(n)).collect::<Vec<_>>(), [true, true, false]);
    }

    /// An app to look in is read, scrolled and left, and nothing is done in
    /// it; one that is closed as well stays closed.
    #[test]
    fn only_looks_in_an_app_it_may_look_in() {
        let rules = KeptOut::new(&["Passwords".into()], &["mail".into(), "Passwords".into()]);
        let mut windows = vec![window(1, "olo.mail", "Inbox", true), window(2, "olo.tracker", "Documents", false), window(3, "olo.passwords", "Bank", false)];
        rules.hide(&mut windows);
        assert_eq!((windows[0].title.as_str(), windows[0].look_only.as_deref(), windows[0].kept_out.as_deref()), ("Inbox", Some("mail"), None));
        let click = |window| Action::Click { target: Target { role: None, name: "Send".into(), index: None, window }, double: false };
        for a in [click(None), click(Some(1)), Action::Type { text: "a".into() }, Action::Key { chords: vec!["Delete".into()] }, Action::Close { window: None }, Action::Invoke { command: "send".into(), window: Some(1) }] {
            assert!(refuses(&a, &windows).is_some_and(|why| why.contains("only looks in mail")), "{a:?}");
        }
        for a in [Action::Scroll { dy: 400 }, Action::Focus { window: 2 }, Action::Run { program: vec!["olo-mail".into()] }, click(Some(2))] {
            assert_eq!(refuses(&a, &windows), None, "{a:?}");
        }
        assert!(refuses(&click(Some(3)), &windows).is_some_and(|why| why.contains("doesn't read")));
    }

    /// Kept out of Passwords, Mike can start it and go to and from its
    /// window, and nothing else: not in it by its id from another window,
    /// not with keys while it is in front.
    #[test]
    fn does_nothing_in_an_app_it_is_kept_out_of() {
        let kept_out = KeptOut::new(&["Passwords".into()], &[]);
        let mut windows = vec![window(1, "olo.styled-edit", "notes.md", true), window(2, "olo.passwords", "bank, Ann", false)];
        kept_out.hide(&mut windows);
        assert_eq!((windows[0].title.as_str(), windows[1].title.as_str()), ("notes.md", "Passwords"));
        let click = |window| Action::Click { target: Target { role: None, name: "Copy".into(), index: None, window }, double: false };
        let keys = Action::Key { chords: vec!["Cmd+C".into()] };
        for a in [click(Some(2)), Action::Invoke { command: "copy".into(), window: Some(2) }, Action::Close { window: Some(2) }] {
            assert!(refuses(&a, &windows).is_some_and(|why| why.contains("Passwords")), "{a:?}");
        }
        for a in [click(None), click(Some(1)), keys.clone(), Action::Focus { window: 2 }, Action::Run { program: vec!["olo-passwords".into()] }] {
            assert_eq!(refuses(&a, &windows), None, "{a:?}");
        }
        windows.iter_mut().for_each(|w| w.focused = w.id == 2);
        for a in [click(None), keys, Action::Type { text: "x".into() }, Action::Scroll { dy: 100 }, Action::Close { window: None }] {
            assert!(refuses(&a, &windows).is_some(), "{a:?}");
        }
        assert_eq!(refuses(&Action::Focus { window: 1 }, &windows), None);
        windows.iter_mut().for_each(|w| w.focused = false);
        assert!(refuses(&click(None), &windows).is_some());
    }

    /// An action that brings such an app to the front answers without its
    /// titles, its widgets or what has its focus.
    #[test]
    fn tells_nothing_of_what_is_in_it() {
        let kept_out = KeptOut::new(&["passwords".into()], &[]);
        let mut windows = vec![window(2, "olo.passwords", "bank, Ann", true)];
        kept_out.hide(&mut windows);
        let after = serde_json::json!({
            "window": {"id": 2, "app_id": "olo.passwords", "title": "bank, Ann"},
            "focused": {"role": "TextInput", "name": "Password", "value": "hunter2"},
            "windows": ["2 \"bank, Ann\" (olo.passwords) focused"],
            "tree": ["TextInput \"Password\" value=\"hunter2\""],
            "picture": "/x.png",
        });
        let told = kept_out.clean(after, &windows).to_string();
        assert!(!told.contains("Ann") && !told.contains("hunter2") && !told.contains("x.png") && told.contains("focused"), "{told}");
    }
}
