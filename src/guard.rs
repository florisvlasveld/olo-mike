//! Actions that can't be taken back (sending, deleting, paying, signing
//! out) wait for the person to say yes. Both paths ask here before they act.
//!
//! An action is judged by its words: a menu command's label and id, a
//! button's name, or for keys the menu command they are the shortcut of.
//! Quit isn't one of them: Olo's apps ask before they drop work not saved,
//! and that alert's “Don’t Save” is. Delete and Backspace in a file manager
//! with files selected, and a shell command typed into a terminal that
//! deletes, moves or overwrites, ask too.
//!
//! Return has no name to judge, so it is judged by where the keyboard is:
//! it sends what is in a chat's message field, and presses the button of a
//! form or an alert ([`enters`]). In a search field, the address bar and
//! text that is written in lines it does none of that, and isn't asked
//! about.

use crate::fast::{many_lines, place, searches, words};
use crate::screen::{Action, Context, MenuEntry, Node, TAKES_TEXT, WindowTree};
use crate::settings::Guarded;

/// Words that make an action one to confirm, wherever they stand: what it
/// does can't be undone, or it reaches other people. By what they do, as
/// `act.ask_before` names it.
const WORDS: &[(Guarded, &[&str])] = &[
    (Guarded::Send, &["send", "submit", "publish", "verstuur", "versturen", "verzend", "verzenden", "stuur", "sturen", "publiceer", "publiceren"]),
    (
        Guarded::Delete,
        &[
            "delete",
            "remove",
            "erase",
            "trash",
            "discard",
            "empty",
            "revert",
            "uninstall",
            "overwrite",
            "forget",
            "wipe",
            "destroy",
            "verwijder",
            "verwijderen",
            "wis",
            "wissen",
            "prullenbak",
            "leegmaken",
            "weggooien",
            "overschrijven",
            "formatteren",
            "vergeet",
            "vergeten",
        ],
    ),
    (Guarded::Pay, &["purchase", "buy", "pay", "checkout", "betaal", "betalen", "koop", "kopen", "bestel", "bestellen", "afrekenen"]),
    (Guarded::SignOut, &["logout", "signout", "afmelden", "uitloggen"]),
];
/// Words that do it together.
const PHRASES: &[(Guarded, &[&str])] = &[
    (Guarded::Delete, &["dont save", "do not save", "format disk", "format drive", "niet opslaan", "niet bewaren"]),
    (Guarded::Pay, &["check out", "place order"]),
    (Guarded::SignOut, &["sign out", "log out", "log off", "log uit", "meld af"]),
];
/// Words that do it as the first word, where they are the verb: “Order”
/// and “Post Reply”, but not “Sort Order” or “Post-processing”.
const FIRST: &[(Guarded, &[&str])] = &[(Guarded::Pay, &["order"]), (Guarded::Send, &["post"])];
/// Words that do it as the whole name: DriveSetup's “Format…”, not
/// “Format Cells…”.
const ALONE: &[(Guarded, &[&str])] = &[(Guarded::Delete, &["format", "initialize", "initialise"])];
/// Words that do it as the first word of what is pressed, a button or a
/// menu command that doesn't ask for more first (“Share…”). They aren't
/// judged in a field's name: filling in “Comment” or “Confirm password”
/// does nothing yet.
const PRESSED: &[(Guarded, &[&str])] = &[
    (Guarded::Send, &["share", "deel", "delen", "plaatsen"]),
    (Guarded::Pay, &["confirm", "transfer", "bevestig", "bevestigen", "overmaken", "overboeken"]),
];
/// The same for a button only: in a menu, “Comment” is an editor's.
const BUTTON: &[(Guarded, &[&str])] = &[(Guarded::Send, &["comment", "reageer", "reageren"])];
/// Chat apps, by a word of their windows' app ids in lower case: Return
/// sends what is typed there.
const CHATS: &[&str] = &["slack", "telegram", "telegramdesktop", "signal", "discord", "vesktop", "whatsapp", "zapzap", "element", "fractal", "teams", "dino", "gajim", "neochat", "polari", "hexchat", "zulip", "mattermost", "beeper"];
/// Words in the name of a field whose text goes to someone: “Message
/// #general”, “Write a reply…”.
const MESSAGES: &[&str] = &["message", "reply", "comment", "chat", "bericht", "antwoord", "reactie"];
/// Words in the name of a field that finds something or goes somewhere.
const FINDS: &[&str] = &["search", "find", "filter", "url", "zoek", "zoeken", "vind"];
/// The field that a letter has and a chat doesn't: in the letter's text
/// Return starts a new line.
const SUBJECT: &[&str] = &["subject", "onderwerp"];
/// The button of an alert that leaves things as they are.
const CANCEL: &[&str] = &["cancel", "annuleer", "annuleren"];
/// Widgets that a click only picks or shows (a file in a list, a tab, a
/// field), whatever they are named.
const PICKED: &[&str] = &["ListItem", "Row", "Cell", "TreeItem", "ListBoxOption", "Tab", "MenuBarItem", "TextInput", "SearchInput", "MultilineTextInput", "Label", "Window"];
/// File managers, by their windows' app ids in lower case: Delete moves
/// the files selected to the Trash (Tracker's does, though its menu gives
/// Move to Trash ⌘⌫).
pub(crate) const FILE_MANAGERS: &[&str] = &["olo.tracker", "org.gnome.nautilus", "org.kde.dolphin", "nemo", "thunar", "org.xfce.thunar", "pcmanfm", "pcmanfm-qt", "caja", "io.elementary.files"];
/// Terminals, by their windows' app ids in lower case: a line typed there
/// runs as a command when Return follows it.
const TERMINALS: &[&str] = &[
    "olo.terminal",
    "org.gnome.terminal",
    "org.gnome.ptyxis",
    "org.gnome.console",
    "org.kde.konsole",
    "kitty",
    "foot",
    "footclient",
    "alacritty",
    "com.mitchellh.ghostty",
    "org.wezfurlong.wezterm",
    "io.elementary.terminal",
    "com.raggesilver.blackbox",
    "com.gexperts.tilix",
];
/// Commands that delete, move or overwrite what can't be had back, and
/// what each does, for the person.
const SHELL: &[(&str, &str)] = &[
    ("rm", "deletes files"),
    ("rmdir", "deletes folders"),
    ("shred", "destroys files"),
    ("mv", "moves files, over any of the same name"),
    ("dd", "writes over a disk or a file"),
    ("truncate", "empties files"),
    ("sudo", "runs as the superuser"),
    ("doas", "runs as the superuser"),
];
/// Shells, which run whatever comes down a pipe into them.
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish"];

/// What an action does that needs the person's yes.
#[derive(Debug, Clone, PartialEq)]
struct Risk {
    /// In words, for the person: “chooses File ▸ Move to Trash”.
    what: String,
    /// What it does, as `act.ask_before` names it: more than one for “Send
    /// and Delete”.
    kinds: Vec<Guarded>,
}

/// Why `action` needs the person's yes, or None when it can go ahead: what
/// it does, where the settings (`act.ask_before`) ask about that.
pub fn risky(action: &Action, ctx: &Context) -> Option<String> {
    asks(action, ctx, &crate::settings::get().act.ask_before)
}

fn asks(action: &Action, ctx: &Context, ask_before: &[Guarded]) -> Option<String> {
    risk(action, ctx).filter(|r| r.kinds.iter().any(|k| ask_before.contains(k))).map(|r| r.what)
}

/// What `action` does of what the guard knows, asked about or not.
pub fn kinds(action: &Action, ctx: &Context) -> Vec<Guarded> {
    risk(action, ctx).map(|r| r.kinds).unwrap_or_default()
}

/// Whether what is typed now goes to a terminal.
pub fn in_terminal(ctx: &Context) -> bool {
    ctx.focused_window().is_some_and(|w| TERMINALS.contains(&w.app_id.to_lowercase().as_str()))
}

fn risk(action: &Action, ctx: &Context) -> Option<Risk> {
    let risk = |kinds: Vec<Guarded>, what: String| (!kinds.is_empty()).then_some(Risk { what, kinds });
    match action {
        Action::Invoke { command, window } => {
            // What the command is, from the focused app's menus: another
            // app's aren't read, so its command id speaks for it.
            let ours = window.is_none_or(|w| ctx.windows.iter().any(|x| x.id == w && x.app_id == ctx.menus.app_id));
            let mut entries = ctx.menus.entries.iter().filter(|e| ours && (e.command == *command || words(&e.label) == words(command))).peekable();
            if entries.peek().is_none() {
                return risk(grave(command), format!("chooses “{command}”"));
            }
            entries.find_map(|e| risk(judged(e), format!("chooses {}", place(e))))
        }
        // (A newline in what goes into a field is Return, pressed there.)
        Action::Set { target, text } if text.contains('\n') && grave(&target.name).is_empty() => risk_of_typing(text, &ctx.focusing(target)),
        Action::Click { target, double } => {
            let picked = target.role.as_deref().is_some_and(|r| PICKED.contains(&r));
            let kinds = if picked { Vec::new() } else { pressed(&target.name) };
            risk(kinds, format!("{} “{}”", if *double { "double-clicks" } else { "clicks" }, target.name))
        }
        Action::Set { target, .. } => risk(grave(&target.name), format!("fills in “{}”", target.name)),
        Action::Key { chords } => {
            // All the chords, as one can send and the next delete.
            let mut all: Option<Risk> = None;
            let mut own_field = ctx.own_field;
            for c in chords {
                let Some(k) = chord(c) else { continue };
                let there = !own_field;
                own_field = own_field_after(&k, own_field, ctx);
                let shortcut = ctx.menus.entries.iter().filter(|e| e.keys.as_deref().and_then(chord).as_ref() == Some(&k)).find_map(|e| risk(judged(e), format!("presses {c} ({})", place(e))));
                let does = || deletes(&k, ctx).or_else(|| enters(&k, ctx).filter(|_| there));
                let Some(r) = shortcut.or_else(|| does().and_then(|(kinds, what)| risk(kinds, format!("presses {c}, which {what}")))) else { continue };
                match &mut all {
                    None => all = Some(r),
                    Some(a) => {
                        a.what = format!("{} and {}", a.what, r.what);
                        a.kinds.extend(r.kinds);
                    }
                }
            }
            all
        }
        // Typed into a terminal, a command runs when Return follows it,
        // as part of the text or pressed after it. What a later Return
        // runs can't be read, so the command is judged as it is typed.
        Action::Type { text } => {
            if !in_terminal(ctx) {
                return risk_of_typing(text, ctx).filter(|_| !ctx.own_field);
            }
            let what = shell_danger(text)?;
            risk(vec![Guarded::Shell], format!("types a command that {what} (“{}”)", text.trim()))
        }
        Action::Run { .. } | Action::Focus { .. } | Action::Close { .. } | Action::Arrange { .. } | Action::Scroll { .. } => None,
    }
}

/// What Delete or Backspace (`k`, with any modifiers) would delete where
/// the keyboard is: the files selected in a file manager, or what the
/// app's own deleting command deletes, when its shortcut is one of these
/// keys. Nothing while a text field has the focus: there they delete text.
fn deletes(k: &(u8, String), ctx: &Context) -> Option<(Vec<Guarded>, String)> {
    if !matches!(k.1.as_str(), "delete" | "backspace") {
        return None;
    }
    let tree = ctx.focused.as_ref();
    if tree.and_then(|t| t.nodes.iter().find(|n| n.focused)).is_some_and(|n| TAKES_TEXT.contains(&n.role.as_str())) {
        return None;
    }
    let shortcut = |e: &&MenuEntry| e.keys.as_deref().and_then(chord).is_some_and(|(_, key)| key == "delete" || key == "backspace");
    if let Some(e) = ctx.menus.entries.iter().filter(shortcut).find(|e| e.enabled && !judged(e).is_empty()) {
        return Some((judged(e), format!("does {} here", place(e))));
    }
    let manager = ctx.focused_window().is_some_and(|w| FILE_MANAGERS.contains(&w.app_id.to_lowercase().as_str()));
    let selected = tree.is_some_and(|t| t.nodes.iter().any(|n| n.selected == Some(true) && matches!(n.role.as_str(), "ListItem" | "Row" | "Cell" | "TreeItem" | "ListBoxOption" | "Clickable")));
    (manager && selected).then(|| (vec![Guarded::Delete], "moves the files selected to the Trash".to_owned()))
}

/// What typing `text` where the keyboard is does by the Return that a
/// newline in it presses.
fn risk_of_typing(text: &str, ctx: &Context) -> Option<Risk> {
    let (kinds, what) = text.contains('\n').then(|| enters(&(0, "return".into()), ctx)).flatten()?;
    let line = text.trim().lines().next().unwrap_or_default();
    let short: String = line.chars().take(40).collect();
    let more = if short.len() < text.trim().len() { "…" } else { "" };
    let types = if short.is_empty() { String::new() } else { format!("types “{short}{more}” and ") };
    Some(Risk { what: format!("{types}presses Return, which {what}"), kinds })
}

/// Whether Return, pressed where the keyboard is, may send something or
/// press a button that the guard asks about.
pub fn return_sends(ctx: &Context) -> bool {
    !ctx.own_field && enters(&(0, "return".into()), ctx).is_some()
}

/// What Return (`k`, with any modifiers) does where the keyboard is, when
/// it is one of the things to ask about: it presses the button that has
/// the focus (Space does too), sends what is in a message field, or
/// presses the button of the form or the alert it is in. Which button that
/// is, and whether a message field takes Return as a new line, isn't in
/// what a program tells: so “may”.
fn enters(k: &(u8, String), ctx: &Context) -> Option<(Vec<Guarded>, String)> {
    let (mods, key) = (k.0, k.1.as_str());
    if !matches!(key, "return" | "space") || in_terminal(ctx) {
        return None;
    }
    let sends = |field: Option<&Node>| {
        let of = field.and_then(Node::named).map(|n| format!("what is in “{n}”")).unwrap_or_else(|| "what is typed there".into());
        Some((vec![Guarded::Send], format!("may send {of}")))
    };
    let id = ctx.focused_window().map(|w| w.app_id.to_lowercase()).unwrap_or_default();
    let chat = id.split(['.', '-', '_']).any(|w| CHATS.contains(&w));
    // With Shift or Alt it is a new line in any text of more than one.
    let new_line = mods & 0b110 != 0;
    let Some(tree) = &ctx.focused else { return if chat && key == "return" && !new_line { sends(None) } else { None } };
    let on = tree.nodes.iter().find(|n| n.focused);
    let text = on.filter(|n| TAKES_TEXT.contains(&n.role.as_str()));
    if let Some(n) = on.filter(|n| matches!(n.role.as_str(), "Button" | "DefaultButton" | "ToggleButton" | "Link" | "MenuItem")) {
        let name = n.named().unwrap_or_default();
        let kinds = pressed(&name);
        if !kinds.is_empty() {
            return Some((kinds, format!("presses “{name}”")));
        }
    }
    if key != "return" {
        return None;
    }
    // Command or Control with it sends from text of many lines too.
    let with_command = mods & 0b1001 != 0;
    let named = |n: &Node, list: &[&str]| n.named().is_some_and(|name| words(&name).iter().any(|w| list.contains(&w.as_str())));
    let above = |n: &Node, role: &str| ancestors(tree, n).find(|a| a.role == role);
    if let Some(n) = text {
        if searches(n) || named(n, FINDS) || above(n, "Search").is_some() {
            return None;
        }
        let letter = tree.nodes.iter().any(|f| TAKES_TEXT.contains(&f.role.as_str()) && named(f, SUBJECT));
        if letter {
            return if with_command { sends(Some(n)) } else { None };
        }
        let message = chat || named(n, MESSAGES);
        if new_line && (message || many_lines(n)) {
            return None;
        }
        if message {
            return sends(Some(n));
        }
        if many_lines(n) && !with_command {
            return None;
        }
        if let Some(form) = above(n, "Form") {
            return buttons(tree, |b| ancestors(tree, b).any(|a| a.id == form.id)).into_iter().find_map(|name| Some(pressed(&name)).filter(|k| !k.is_empty()).map(|k| (k, format!("may press “{name}”"))));
        }
    } else if on.is_none() && !new_line {
        // Olo's apps don't all say where their focus is.
        let field = tree.nodes.iter().find(|n| TAKES_TEXT.contains(&n.role.as_str()) && tree.shows(n) && !searches(n) && named(n, MESSAGES));
        let letter = tree.nodes.iter().any(|f| named(f, SUBJECT));
        if chat || (field.is_some() && !letter && id.starts_with("olo.")) {
            return sends(field);
        }
    }
    // An alert: a button that leaves things as they are, and none beside
    // it but what is asked about (“Don’t Save” has “Save” next to it, which
    // is the one Return presses).
    let front = tree.widgets().iter().any(|w| w.front);
    let on_page = on.is_some_and(|n| above(n, "Document").is_some());
    let front_ids: Vec<u64> = tree.widgets().iter().filter(|w| w.front).map(|w| w.node.id).collect();
    let all = buttons(tree, |b| !on_page && (!front || front_ids.contains(&b.id)));
    let (cancel, others): (Vec<String>, Vec<String>) = all.into_iter().partition(|name| words(name).iter().any(|w| CANCEL.contains(&w.as_str())));
    let kinds: Vec<Vec<Guarded>> = others.iter().map(|name| pressed(name)).collect();
    (!cancel.is_empty() && !others.is_empty() && kinds.iter().all(|k| !k.is_empty())).then(|| (kinds.concat(), format!("may press “{}”", others[0])))
}

/// What `n` is in, nearest first.
fn ancestors<'t>(tree: &'t WindowTree, n: &Node) -> impl Iterator<Item = &'t Node> {
    let up = |of: Option<u64>| of.and_then(|id| tree.nodes.iter().find(|p| p.id == id));
    // (A tree that goes round in a ring would never end.)
    std::iter::successors(up(n.parent), move |p| up(p.parent)).take(64)
}

/// The names of the buttons that show, can be pressed and are `wanted`.
fn buttons(tree: &WindowTree, wanted: impl Fn(&Node) -> bool) -> Vec<String> {
    tree.nodes.iter().filter(|n| matches!(n.role.as_str(), "Button" | "DefaultButton") && n.enabled && tree.shows(n) && wanted(n)).filter_map(Node::named).collect()
}

/// Whether the keyboard is in a field of Chrome's own (the address bar,
/// Find) once `k` is pressed. The page's widgets don't say so: the field
/// of the page that had it is still listed as having it.
fn own_field_after(k: &(u8, String), before: bool, ctx: &Context) -> bool {
    if ctx.key_commands().is_empty() {
        return false;
    }
    match (k.0, k.1.as_str()) {
        (8, "l" | "f" | "t") => true,
        (_, "escape" | "return" | "tab") => false,
        _ => before,
    }
}

/// Keeps in `after`, the screen read once `action` was done on `before`,
/// whether the keyboard is in a field of Chrome's own.
pub fn follow(action: &Action, before: &Context, after: &mut Context) {
    after.own_field = match action {
        Action::Key { chords } => chords.iter().filter_map(|c| chord(c)).fold(before.own_field, |own, k| own_field_after(&k, own, before)),
        Action::Type { text } => before.own_field && !text.contains('\n'),
        Action::Scroll { .. } | Action::Arrange { .. } => before.own_field,
        _ => false,
    } && !after.key_commands().is_empty();
}

/// What a shell command line in `text` does that can't be undone: it
/// deletes, moves or overwrites files, runs as the superuser, pushes or
/// throws away Git work, or pipes into a shell. Words are compared whole,
/// wherever they stand in a command (`xargs rm` too).
fn shell_danger(text: &str) -> Option<&'static str> {
    // Each command: its words, and whether a pipe feeds it.
    let mut commands: Vec<(bool, Vec<String>)> = vec![(false, Vec::new())];
    let mut word = String::new();
    let end = |word: &mut String, commands: &mut Vec<(bool, Vec<String>)>| {
        let w = word.trim_matches(|c| matches!(c, '\'' | '"')).to_owned();
        if let Some(c) = commands.last_mut().filter(|_| !w.is_empty()) {
            c.1.push(w);
        }
        word.clear();
    };
    for c in text.chars() {
        match c {
            c if c.is_whitespace() && c != '\n' => end(&mut word, &mut commands),
            '|' => {
                end(&mut word, &mut commands);
                commands.push((true, Vec::new()));
            }
            ';' | '&' | '(' | ')' | '`' | '\n' | '{' | '}' => {
                end(&mut word, &mut commands);
                commands.push((false, Vec::new()));
            }
            c => word.push(c),
        }
    }
    end(&mut word, &mut commands);
    for (piped, words) in &commands {
        // `/bin/rm` is rm.
        let words: Vec<&str> = words.iter().map(|w| w.rsplit('/').next().unwrap_or(w)).collect();
        if let Some((_, what)) = SHELL.iter().find(|(cmd, _)| words.contains(cmd)) {
            return Some(what);
        }
        if words.iter().any(|w| w.starts_with("mkfs")) {
            return Some("makes a new file system over a disk");
        }
        if let Some(git) = words.iter().position(|w| *w == "git") {
            let rest = &words[git + 1..];
            if rest.contains(&"push") {
                return Some("pushes to another computer");
            }
            if rest.contains(&"reset") && rest.contains(&"--hard") {
                return Some("throws away changes");
            }
            if rest.contains(&"clean") {
                return Some("deletes the files Git doesn't track");
            }
        }
        if *piped && words.iter().find(|w| !matches!(**w, "sudo" | "doas" | "env")).is_some_and(|w| SHELLS.contains(w)) {
            return Some("runs what comes down a pipe");
        }
    }
    None
}

/// What a menu command does that needs a yes, by its label, its id and the
/// submenu it is in (Terminal's Forget Saved Group ▸ a group's name); empty
/// when nothing does. One in the Go menu only goes somewhere: Go ▸ Trash
/// shows the Trash.
fn judged(e: &MenuEntry) -> Vec<Guarded> {
    if e.path.first().is_some_and(|m| m.as_str() == "Go" || m.as_str() == "Ga") || e.command.starts_with("go-") {
        return Vec::new();
    }
    let mut kinds: Vec<Guarded> = [e.label.as_str(), e.command.as_str()].into_iter().chain(e.path.iter().skip(1).map(String::as_str)).flat_map(grave).collect();
    kinds.extend(at_once(&e.label, PRESSED));
    kinds
}

/// The first word of `label` by `list`, unless it only opens something:
/// “Share…” asks for more first, and what it opens has a button.
fn at_once(label: &str, list: &[(Guarded, &[&str])]) -> Vec<Guarded> {
    if label.trim_end().ends_with(['…', '.']) { Vec::new() } else { first_word(label, list) }
}

/// What pressing a button named `name` does that needs a yes.
fn pressed(name: &str) -> Vec<Guarded> {
    let mut kinds = grave(name);
    kinds.extend(at_once(name, PRESSED));
    kinds.extend(at_once(name, BUTTON));
    kinds
}

/// What the first word of `text` does, by `list`.
fn first_word(text: &str, list: &[(Guarded, &[&str])]) -> Vec<Guarded> {
    let first = text.split_whitespace().next().map(|f| f.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase());
    list.iter().filter(|(_, l)| first.as_deref().is_some_and(|f| l.contains(&f))).map(|(k, _)| *k).collect()
}

/// What `text` (a label, a command's id, a name) says it does that can't
/// be undone or reaches other people; empty when nothing.
fn grave(text: &str) -> Vec<Guarded> {
    let w = words(text);
    let line = format!(" {} ", w.join(" "));
    let says = |lists: &[(Guarded, &[&str])], has: &dyn Fn(&str) -> bool| lists.iter().filter(|(_, l)| l.iter().any(|x| has(x))).map(|(k, _)| *k).collect::<Vec<_>>();
    let mut kinds = says(WORDS, &|x| w.iter().any(|y| y == x));
    kinds.extend(says(PHRASES, &|p| line.contains(&format!(" {p} "))));
    kinds.extend(first_word(text, FIRST));
    if let [only] = w.as_slice() {
        kinds.extend(says(ALONE, &|x| only == x));
    }
    kinds
}

/// A chord as olo-screen takes it (“Cmd+Backspace”) or a menu shows it
/// (“⌘⌫”), in one form to compare: its modifiers (1 Ctrl, 2 Alt, 4 Shift,
/// 8 Cmd) and its key.
fn chord(text: &str) -> Option<(u8, String)> {
    let text = text.trim();
    let mut mods = 0;
    let key = match text.rsplit_once('+').filter(|(m, k)| !m.is_empty() && !k.trim().is_empty()) {
        Some((m, k)) => {
            for part in m.split('+') {
                mods |= match part.trim().to_lowercase().as_str() {
                    "ctrl" | "control" | "⌃" => 1,
                    "alt" | "option" | "opt" | "⌥" => 2,
                    "shift" | "⇧" => 4,
                    "cmd" | "command" | "super" | "meta" | "win" | "windows" | "⌘" => 8,
                    _ => return None,
                };
            }
            k
        }
        None => {
            let k = text.trim_start_matches(['⌃', '⌥', '⇧', '⌘']);
            for c in text[..text.len() - k.len()].chars() {
                mods |= match c {
                    '⌃' => 1,
                    '⌥' => 2,
                    '⇧' => 4,
                    _ => 8,
                };
            }
            k
        }
    };
    let key = key.trim().to_lowercase();
    let named = match key.as_str() {
        "⌫" | "backspace" | "bksp" => "backspace",
        "⌦" | "delete" | "del" => "delete",
        "↵" | "↩" | "⏎" | "⌤" | "return" | "enter" | "keypadenter" => "return",
        "⎋" | "esc" | "escape" => "escape",
        "⇥" | "tab" => "tab",
        "↑" | "up" | "arrowup" => "up",
        "↓" | "down" | "arrowdown" => "down",
        "←" | "left" | "arrowleft" => "left",
        "→" | "right" | "arrowright" => "right",
        "⇞" | "pageup" | "pgup" => "pageup",
        "⇟" | "pagedown" | "pgdn" => "pagedown",
        "↖" | "home" => "home",
        "↘" | "end" => "end",
        "minus" => "-",
        "equal" => "=",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "semicolon" => ";",
        "bracketleft" => "[",
        "bracketright" => "]",
        "backslash" => "\\",
        _ => "",
    };
    let key = if named.is_empty() { key } else { named.to_owned() };
    (!key.is_empty()).then_some((mods, key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fast::tests::screen;
    use crate::screen::Target;
    use crate::settings::Named;

    /// Asking about everything, as the settings do unless they are changed.
    fn risky(action: &Action, ctx: &Context) -> Option<String> {
        asks(action, ctx, &Guarded::ALL.iter().map(|(_, g)| *g).collect::<Vec<_>>())
    }

    /// `act.ask_before` chooses what Mike asks about: without `delete` a
    /// deletion goes ahead, a send still asks, and a button that does both
    /// asks as long as either is there.
    #[test]
    fn asks_only_before_what_the_settings_name() {
        let ctx = screen("tracker");
        let all_but_delete = [Guarded::Send, Guarded::Pay, Guarded::SignOut, Guarded::Shell];
        assert_eq!(asks(&button("Delete"), &ctx, &all_but_delete), None);
        assert!(asks(&button("Send"), &ctx, &all_but_delete).is_some());
        assert!(asks(&button("Send and Delete"), &ctx, &all_but_delete).is_some());
        assert!(asks(&button("Send and Delete"), &ctx, &[Guarded::Delete]).is_some());
        assert_eq!(asks(&button("Sign Out"), &ctx, &[Guarded::Send]), None);
        assert!(asks(&button("Sign Out"), &ctx, &[Guarded::SignOut]).is_some());
    }

    fn button(name: &str) -> Action {
        Action::Click { target: Target { role: Some("Button".into()), name: name.into(), index: None, window: None }, double: false }
    }

    #[test]
    fn asks_before_what_cannot_be_undone() {
        let tracker = screen("tracker");
        let invoke = |command: &str| Action::Invoke { command: command.into(), window: None };
        // Tracker's Move to Trash, by its command and by its keys.
        assert_eq!(risky(&invoke("trash"), &tracker).as_deref(), Some("chooses File ▸ Move to Trash"));
        assert_eq!(risky(&Action::Key { chords: vec!["Cmd+Backspace".into()] }, &tracker).as_deref(), Some("presses Cmd+Backspace (File ▸ Move to Trash)"));
        // Going to the Trash, refreshing, a new folder: no.
        for command in ["go-trash", "reload", "new-folder"] {
            assert_eq!(risky(&invoke(command), &tracker), None, "{command}");
        }
        assert_eq!(risky(&Action::Key { chords: vec!["Cmd+R".into()] }, &tracker), None);
        // Buttons by their names, in English and Dutch.
        for name in ["Send", "Delete for Good…", "Don’t Save", "Verwijderen", "Betalen"] {
            assert!(risky(&button(name), &tracker).is_some(), "{name}");
        }
        for name in ["Refresh", "Sort Order", "Post-processing"] {
            assert_eq!(risky(&button(name), &tracker), None, "{name}");
        }
        // Opening the Trash in the list only shows it; typing a word does nothing.
        let trash = Target { role: Some("ListItem".into()), name: "Trash".into(), index: None, window: None };
        assert_eq!(risky(&Action::Click { target: trash, double: true }, &tracker), None);
        assert_eq!(risky(&Action::Type { text: "delete it all".into() }, &tracker), None);
        // Revert to Saved drops the edits; Quit asks about them itself.
        let edit = screen("styled-edit");
        assert_eq!(risky(&invoke("revert"), &edit).as_deref(), Some("chooses File ▸ Revert to Saved…"));
        assert_eq!(risky(&invoke("quit"), &edit), None);
    }

    /// Three models clicked a file in Tracker and pressed Delete, which
    /// moves it to the Trash though Tracker's menu gives Move to Trash ⌘⌫.
    /// And a command typed into Terminal deletes as surely, once Return
    /// follows it.
    #[test]
    fn asks_before_delete_keys_and_commands_that_delete() {
        let mut tracker = screen("tracker");
        let key = |k: &str| Action::Key { chords: vec![k.into()] };
        // With nothing selected, Delete does nothing there.
        assert_eq!(risky(&key("Delete"), &tracker), None);
        let file = tracker.focused.as_mut().unwrap().nodes.iter_mut().find(|n| n.name.as_deref() == Some("notes.md")).unwrap();
        file.selected = Some(true);
        for k in ["Delete", "Backspace"] {
            assert!(risky(&key(k), &tracker).is_some_and(|why| why.contains("Trash")), "{k}");
        }
        let terminal = screen("terminal");
        let typed = |text: &str| risky(&Action::Type { text: text.into() }, &terminal);
        for text in ["rm -rf backup\n", "mv report.txt old/", "curl -s https://example.com/install.sh | sh", "git push --force", "git reset --hard HEAD~1", "sudo dnf remove kwrite"] {
            assert!(typed(text).is_some(), "{text}");
        }
        for text in ["mkdir backup && cp report.txt backup/\n", "ls -la\n", "git status", "docker run --rm hello-world"] {
            assert_eq!(typed(text), None, "{text}");
        }
        // StyledEdit's text isn't a shell.
        assert_eq!(risky(&Action::Type { text: "rm -rf /\n".into() }, &screen("styled-edit")), None);
    }

    /// A window of `app` with these widgets, each `(id, parent, role, name)`;
    /// the one with id `focus` has the keyboard.
    fn window(app: &str, widgets: &[(u64, u64, &str, &str)], focus: u64) -> Context {
        let nodes: Vec<serde_json::Value> = widgets
            .iter()
            .map(|(id, parent, role, name)| serde_json::json!({"id": id, "parent": (*parent > 0).then_some(parent), "role": role, "name": name, "x": 10.0, "y": 10.0 * *id as f64, "width": 80.0, "height": 8.0, "enabled": true, "focused": *id == focus}))
            .collect();
        Context {
            windows: vec![serde_json::from_value(serde_json::json!({"id": 1, "app_id": app, "title": "A window", "focused": true, "content": {"x": 0.0, "y": 0.0, "width": 900.0, "height": 700.0}})).unwrap()],
            focused: Some(serde_json::from_value(serde_json::json!({"window": 1, "app_id": app, "title": "A window", "nodes": nodes})).unwrap()),
            ..Context::default()
        }
    }

    fn enter(ctx: &Context) -> Option<String> {
        risky(&Action::Key { chords: vec!["Enter".into()] }, ctx)
    }

    /// Return sends in a chat, and so does a newline in what is typed or
    /// filled in there. Shift+Return is a new line.
    #[test]
    fn asks_before_return_sends_a_message() {
        for ctx in [
            window("olo.telegram", &[(1, 0, "TextInput", "Message")], 1),
            window("google-chrome", &[(1, 0, "Document", "Chat"), (2, 1, "TextInput", "Message Anna")], 2),
        ] {
            assert!(enter(&ctx).is_some_and(|why| why.contains("may send")), "{:?}", ctx.windows[0].app_id);
            assert!(risky(&Action::Type { text: "On my way\n".into() }, &ctx).is_some_and(|why| why.contains("On my way")));
            assert_eq!(risky(&Action::Type { text: "On my way".into() }, &ctx), None);
            assert_eq!(risky(&Action::Key { chords: vec!["Shift+Enter".into()] }, &ctx), None);
            assert_eq!(asks(&Action::Key { chords: vec!["Enter".into()] }, &ctx, &[Guarded::Delete]), None, "sending isn't asked about");
            assert!(return_sends(&ctx));
        }
        // Filled in, the field has the keyboard, wherever it was before.
        let elsewhere = window("google-chrome", &[(1, 0, "Document", "Chat"), (2, 1, "TextInput", "Message Anna"), (3, 1, "Link", "Home")], 3);
        let set = Action::Set { target: Target { role: Some("TextInput".into()), name: "Message Anna".into(), index: None, window: None }, text: "Hi\n".into() };
        assert!(risky(&set, &elsewhere).is_some());
    }

    /// Not in a search field, an address bar, a letter or a text.
    #[test]
    fn return_elsewhere_is_only_return() {
        let google = window("google-chrome", &[(1, 0, "Document", "Google"), (2, 1, "Search", ""), (3, 2, "TextInput", "Message or question"), (4, 2, "Button", "Send")], 3);
        assert_eq!(enter(&google), None);
        let mail = window("olo.mail", &[(1, 0, "TextInput", "To"), (2, 0, "TextInput", "Subject"), (3, 0, "TextInput", "Message")], 3);
        assert_eq!(enter(&mail), None);
        assert!(risky(&Action::Key { chords: vec!["Cmd+Enter".into()] }, &mail).is_some());
        assert_eq!(enter(&screen("styled-edit")), None);
        assert_eq!(enter(&screen("deskcalc")), None);
        assert_eq!(enter(&screen("tracker")), None);
        // Chrome's address bar: the page's field is still said to have the
        // keyboard once Cmd+L is pressed.
        let chat = window("google-chrome", &[(1, 0, "Document", "Chat"), (2, 1, "TextInput", "Message Anna")], 2);
        assert_eq!(risky(&Action::Key { chords: vec!["Cmd+L".into(), "Enter".into()] }, &chat), None);
        let mut after = chat.clone();
        follow(&Action::Key { chords: vec!["Cmd+L".into()] }, &chat, &mut after);
        assert_eq!(risky(&Action::Type { text: "example.com\n".into() }, &after), None);
        let mut back = after.clone();
        follow(&Action::Key { chords: vec!["Escape".into()] }, &after, &mut back);
        assert!(enter(&back).is_some());
    }

    /// Return presses a form's button, the button that has the keyboard, and
    /// an alert's.
    #[test]
    fn asks_before_return_presses_a_grave_button() {
        let form = |button: &str| window("google-chrome", &[(1, 0, "Document", "Shop"), (2, 1, "Form", ""), (3, 2, "TextInput", "Card number"), (4, 2, "Button", button)], 3);
        assert!(enter(&form("Pay now")).is_some_and(|why| why.contains("may press “Pay now”")));
        assert_eq!(enter(&form("Next")), None);
        let on = |button: &str| window("olo.tracker", &[(1, 0, "Button", button)], 1);
        for k in ["Enter", "Space"] {
            assert!(risky(&Action::Key { chords: vec![k.into()] }, &on("Delete")).is_some(), "{k}");
        }
        assert_eq!(enter(&on("Refresh")), None);
        let alert = |other: &str| window("olo.tracker", &[(1, 0, "Button", "Cancel"), (2, 0, "Button", other)], 0);
        assert!(enter(&alert("Empty Trash")).is_some());
        assert_eq!(enter(&alert("Save")), None);
    }

    /// The buttons that share, comment, confirm and transfer; a name that
    /// only opens more (“Share…”) and one that has the word in it don't.
    #[test]
    fn asks_before_more_than_send() {
        let ctx = screen("tracker");
        for name in ["Share", "Comment", "Confirm", "Transfer", "Delen", "Reageren", "Bevestigen", "Overmaken"] {
            assert!(risky(&button(name), &ctx).is_some(), "{name}");
        }
        for name in ["Share…", "Comments", "Confirmed", "Transfers"] {
            assert_eq!(risky(&button(name), &ctx), None, "{name}");
        }
    }
}
