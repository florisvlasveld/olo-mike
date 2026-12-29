//! Actions that can't be taken back (sending, deleting, paying, signing
//! out) wait for the person to say yes. Both paths ask here before they act.
//!
//! An action is judged by its words: a menu command's label and id, a
//! button's name, or for keys the menu command they are the shortcut of.
//! Quit isn't one of them: Olo's apps ask before they drop work not saved,
//! and that alert's “Don’t Save” is.

use crate::fast::{place, words};
use crate::screen::{Action, Context, MenuEntry};

/// Words that make an action one to confirm, wherever they stand: what it
/// does can't be undone, or it reaches other people.
const WORDS: &[&str] = &[
    "send",
    "delete",
    "remove",
    "erase",
    "trash",
    "discard",
    "empty",
    "purchase",
    "buy",
    "pay",
    "checkout",
    "submit",
    "publish",
    "revert",
    "uninstall",
    "overwrite",
    "logout",
    "signout",
    "forget",
    "wipe",
    "destroy",
    "verstuur",
    "versturen",
    "verzend",
    "verzenden",
    "stuur",
    "sturen",
    "verwijder",
    "verwijderen",
    "wis",
    "wissen",
    "prullenbak",
    "betaal",
    "betalen",
    "koop",
    "kopen",
    "bestel",
    "bestellen",
    "afrekenen",
    "afmelden",
    "uitloggen",
    "publiceer",
    "publiceren",
    "leegmaken",
    "weggooien",
    "overschrijven",
    "formatteren",
    "vergeet",
    "vergeten",
];
/// Words that do it together.
const PHRASES: &[&str] =
    &["sign out", "log out", "log off", "check out", "dont save", "do not save", "place order", "format disk", "format drive", "niet opslaan", "niet bewaren", "log uit", "meld af"];
/// Words that do it as the first word, where they are the verb: “Order”
/// and “Post Reply”, but not “Sort Order” or “Post-processing”.
const FIRST: &[&str] = &["order", "post"];
/// Words that do it as the whole name: DriveSetup's “Format…”, not
/// “Format Cells…”.
const ALONE: &[&str] = &["format", "initialize", "initialise"];
/// Widgets that a click only picks or shows (a file in a list, a tab, a
/// field), whatever they are named.
const PICKED: &[&str] = &["ListItem", "Row", "Cell", "TreeItem", "ListBoxOption", "Tab", "MenuBarItem", "TextInput", "SearchInput", "MultilineTextInput", "Label", "Window"];

/// Why `action` needs the person's yes, or None when it can go ahead.
pub fn risky(action: &Action, ctx: &Context) -> Option<String> {
    match action {
        Action::Invoke { command, window } => {
            // What the command is, from the focused app's menus: another
            // app's aren't read, so its command id speaks for it.
            let ours = window.is_none_or(|w| ctx.windows.iter().any(|x| x.id == w && x.app_id == ctx.menus.app_id));
            let mut entries = ctx.menus.entries.iter().filter(|e| ours && (e.command == *command || words(&e.label) == words(command))).peekable();
            if entries.peek().is_none() {
                return grave(command).then(|| format!("chooses “{command}”"));
            }
            entries.find(|e| judged(e)).map(|e| format!("chooses {}", place(e)))
        }
        Action::Click { target, double } => {
            let picked = target.role.as_deref().is_some_and(|r| PICKED.contains(&r));
            (!picked && grave(&target.name)).then(|| format!("{} “{}”", if *double { "double-clicks" } else { "clicks" }, target.name))
        }
        Action::Set { target, .. } => grave(&target.name).then(|| format!("fills in “{}”", target.name)),
        Action::Key { chords } => chords.iter().find_map(|c| {
            let k = chord(c)?;
            let e = ctx.menus.entries.iter().find(|e| e.keys.as_deref().and_then(chord).as_ref() == Some(&k) && judged(e))?;
            Some(format!("presses {c} ({})", place(e)))
        }),
        Action::Type { .. } | Action::Run { .. } | Action::Focus { .. } | Action::Close { .. } | Action::Scroll { .. } => None,
    }
}

/// Whether a menu command needs a yes, by its label, its id or the submenu
/// it is in (Terminal's Forget Saved Group ▸ a group's name). One in the Go
/// menu only goes somewhere: Go ▸ Trash shows the Trash.
fn judged(e: &MenuEntry) -> bool {
    let goes = e.path.first().is_some_and(|m| m.as_str() == "Go" || m.as_str() == "Ga") || e.command.starts_with("go-");
    !goes && (grave(&e.label) || grave(&e.command) || e.path.iter().skip(1).any(|m| grave(m)))
}

/// Whether `text` (a label, a command's id, a name) says that what it does
/// can't be undone or reaches other people.
fn grave(text: &str) -> bool {
    let w = words(text);
    let line = format!(" {} ", w.join(" "));
    let first = text.split_whitespace().next().map(|f| f.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase());
    w.iter().any(|x| WORDS.contains(&x.as_str()))
        || PHRASES.iter().any(|p| line.contains(&format!(" {p} ")))
        || first.is_some_and(|f| FIRST.contains(&f.as_str()))
        || matches!(w.as_slice(), [x] if ALONE.contains(&x.as_str()))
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
}
