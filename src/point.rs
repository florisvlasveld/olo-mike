//! Showing where something is, for a person who wants to do it themselves
//! (“Where is Save?”): a [`Mark`] round it on the screen, which stays
//! until they clear it, have done it, or go on to something else. Nothing
//! is clicked.
//!
//! A mark keeps what it is round, not only where: the screen is read again
//! while it stands ([`Mark::look`]), so it moves along when the window
//! moves or the page scrolls. A menu command that isn't open is marked at
//! its menu's title; once the person opens that, the mark goes to the next
//! menu in it, and then to the command.

use crate::fast::words;
use crate::screen::{Context, MenuEntry, Node, Rect, Target, WindowTree};

/// What Mike points at, and where it was when it began.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    window: u64,
    thing: Thing,
    pub at: Rect,
}

#[derive(Debug, Clone, PartialEq)]
enum Thing {
    /// A widget, and how it was: when the person has clicked it, one of
    /// these changes.
    Widget { target: Target, was: State },
    /// A menu command: the menus it is in and its label, and how many of
    /// those are open so far.
    Command { path: Vec<String>, open: usize },
}

/// A widget's focus, tick and selection.
type State = (bool, Option<bool>, Option<bool>);

/// What has become of a mark, now that the screen has been read again.
#[derive(Debug, Clone, PartialEq)]
pub enum Now {
    /// It is there.
    There(Mark),
    /// It was used, or it is no longer to be seen.
    Gone,
}

impl Mark {
    /// Round the widget of the focused window that `target` finds.
    pub fn widget(target: &Target, ctx: &Context) -> Option<Mark> {
        let tree = ctx.focused.as_ref()?;
        let n = found(tree, target)?;
        Some(Mark { window: tree.window, thing: Thing::Widget { target: target.clone(), was: state(n) }, at: place(n)? })
    }

    /// Round the menu command `e` of the focused window, or as much of the
    /// way there as shows.
    pub fn command(e: &MenuEntry, ctx: &Context) -> Option<Mark> {
        let tree = ctx.focused.as_ref()?;
        let path: Vec<String> = e.path.iter().chain([&e.label]).cloned().collect();
        let (open, at) = furthest(tree, &path)?;
        Some(Mark { window: tree.window, thing: Thing::Command { path, open }, at })
    }

    /// The mark on the screen as it is now.
    pub fn look(&self, before: &Context, now: &Context) -> Now {
        // Another window in use: the mark stays as long as its own is where
        // it was, with nothing more over it.
        let window = |c: &Context| c.windows.iter().find(|w| w.id == self.window).map(|w| (w.content, w.minimized, w.workspace, w.stack));
        let Some(tree) = now.focused.as_ref().filter(|t| t.window == self.window) else {
            let same = window(before).is_some_and(|was| window(now) == Some(was));
            return if same { Now::There(self.clone()) } else { Now::Gone };
        };
        match &self.thing {
            Thing::Widget { target, was } => match found(tree, target) {
                Some(n) if state(n) == *was => place(n).map_or(Now::Gone, |at| Now::There(Mark { at, ..self.clone() })),
                _ => Now::Gone,
            },
            Thing::Command { path, open } => match furthest(tree, path) {
                // Its menu has closed again: the person chose it, or left it.
                Some((now, _)) if *open + 1 == path.len() && now < *open => Now::Gone,
                Some((now, at)) => Now::There(Mark { at, thing: Thing::Command { path: path.clone(), open: now }, ..self.clone() }),
                None => Now::Gone,
            },
        }
    }
}

fn state(n: &Node) -> State {
    (n.focused, n.checked, n.selected)
}

/// Where `n` is, if a mark can go round it (Chrome's tabs have no place).
fn place(n: &Node) -> Option<Rect> {
    (n.width > 0.0 && n.height > 0.0).then_some(Rect { x: n.x, y: n.y, width: n.width, height: n.height })
}

/// The widget that shows and that `target` finds, as `olo-screen` counts.
fn found<'t>(tree: &'t WindowTree, target: &Target) -> Option<&'t Node> {
    let named = |n: &Node| n.name.as_deref().unwrap_or("") == target.name && target.role.as_deref().is_none_or(|r| r.eq_ignore_ascii_case(&n.role));
    tree.widgets().into_iter().find(|w| named(w.node) && w.index == target.index.unwrap_or(0)).map(|w| w.node)
}

/// How far `path` (menus, then a command) is open in `tree`, and where the
/// last of it that shows is: 0 for the menu bar's title.
fn furthest(tree: &WindowTree, path: &[String]) -> Option<(usize, Rect)> {
    let same = |n: &Node, name: &str| n.named().is_some_and(|x| words(&x) == words(name));
    // Qt gives a menu bar's titles as MenuItems in a MenuBar.
    let bars: Vec<u64> = tree.nodes.iter().filter(|n| n.role == "MenuBar").map(|n| n.id).collect();
    let title = |n: &Node| n.role == "MenuBarItem" || n.parent.is_some_and(|p| bars.contains(&p));
    // An open menu has its item's name as well: the item, before the whole menu.
    let item = |n: &Node| !title(n) && matches!(n.role.as_str(), "MenuItem" | "MenuItemCheckBox" | "MenuItemRadio");
    let menu = |n: &Node| !title(n) && n.role == "Menu";
    let shown = |name: &str, kind: &dyn Fn(&Node) -> bool| tree.nodes.iter().filter(|n| kind(n) && same(n, name) && tree.shows(n)).find_map(place);
    let open = (1..path.len()).rev().find_map(|i| Some((i, shown(&path[i], &item).or_else(|| shown(&path[i], &menu))?)));
    open.or_else(|| Some((0, shown(path.first()?, &title)?)))
}

/// What the person is told of a menu command: where it is, in words.
pub fn way(e: &MenuEntry) -> String {
    let label = e.label.trim_end_matches(['…', '.', ' ']);
    let off = if e.enabled { "" } else { " It is off now." };
    match e.path.as_slice() {
        [] => format!("{label} is in the menus.{off}"),
        [menu] => format!("{label} is in the {menu} menu.{off}"),
        [menu, under @ ..] => format!("{label} is in the {menu} menu, under {}.{off}", under.join(", then ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fast::tests::screen;

    fn button(name: &str) -> Target {
        Target { role: Some("Button".into()), name: name.into(), index: None, window: None }
    }

    fn menu_item(name: &str, y: f64) -> Node {
        serde_json::from_value(serde_json::json!({"id": 9000 + y as u64, "role": "MenuItem", "name": name, "x": 220.0, "y": y, "width": 180.0, "height": 20.0, "enabled": true})).unwrap()
    }

    /// A command in a closed menu is marked at the menu's title, and the
    /// mark goes along as the person opens it, until the command is chosen.
    #[test]
    fn a_mark_leads_through_the_menus() {
        let before = screen("styled-edit");
        let e = before.menus.entries.iter().find(|e| e.command == "save").unwrap().clone();
        let mark = Mark::command(&e, &before).unwrap();
        assert_eq!(mark.at.x, 219.0, "the File menu's title");
        assert_eq!(way(&e), "Save is in the File menu.");
        assert_eq!(mark.look(&before, &before), Now::There(mark.clone()));
        let mut open = before.clone();
        open.focused.as_mut().unwrap().nodes.push(menu_item("Save", 120.0));
        let Now::There(at_command) = mark.look(&before, &open) else { panic!("it went when the menu opened") };
        assert_eq!(at_command.at.y, 120.0);
        assert_eq!(at_command.look(&open, &before), Now::Gone);
        // Only its menu's title, closed again, before it got there.
        assert_eq!(mark.look(&open, &before), Now::There(mark.clone()));
    }

    /// A menu inside a menu is marked at the menu it is in, then itself,
    /// until something in it is chosen.
    #[test]
    fn a_mark_leads_to_a_submenu() {
        let before = screen("styled-edit");
        let export = MenuEntry { path: vec!["File".into()], label: "Export".into(), command: "File ▸ Export".into(), keys: None, enabled: true, checked: false };
        let mark = Mark::command(&export, &before).unwrap();
        assert_eq!(mark.at.x, 219.0, "the File menu's title");
        let mut open = before.clone();
        open.focused.as_mut().unwrap().nodes.push(menu_item("Export", 320.0));
        let Now::There(at_menu) = mark.look(&before, &open) else { panic!("it went when the menu opened") };
        assert_eq!(at_menu.at.y, 320.0);
        // Open itself, the mark stays round its item.
        let mut further = open.clone();
        let nodes = &mut further.focused.as_mut().unwrap().nodes;
        nodes.insert(0, Node { role: "Menu".into(), ..menu_item("Export", 330.0) });
        nodes.push(menu_item("PDF…", 340.0));
        assert_eq!(at_menu.look(&open, &further), Now::There(at_menu.clone()));
        assert_eq!(at_menu.look(&further, &before), Now::Gone);
    }

    /// Round a widget, it goes along when the widget moves, and goes when
    /// the person has clicked it, when it isn't there any more, or when
    /// another window covers it.
    #[test]
    fn a_mark_goes_along_and_goes_when_it_is_done() {
        let ctx = screen("deskcalc");
        let mark = Mark::widget(&button("7"), &ctx).unwrap();
        let change = |f: &dyn Fn(&mut Node)| {
            let mut c = ctx.clone();
            f(c.focused.as_mut().unwrap().nodes.iter_mut().find(|n| n.name.as_deref() == Some("7")).unwrap());
            c
        };
        let Now::There(moved) = mark.look(&ctx, &change(&|n| n.y += 30.0)) else { panic!("it went when the key moved") };
        assert_eq!(moved.at.y, mark.at.y + 30.0);
        assert_eq!(mark.look(&ctx, &change(&|n| n.focused = true)), Now::Gone);
        assert_eq!(mark.look(&ctx, &change(&|n| n.name = Some("8".into()))), Now::Gone);
        let elsewhere = |stack: u32| {
            let mut c = Context { focused: None, ..ctx.clone() };
            c.windows.iter_mut().for_each(|w| w.stack = if Some(w.id) == ctx.focused.as_ref().map(|t| t.window) { w.stack + stack } else { w.stack });
            c
        };
        assert_eq!(mark.look(&ctx, &elsewhere(0)), Now::There(mark.clone()));
        assert_eq!(mark.look(&ctx, &elsewhere(1)), Now::Gone);
        assert_eq!(Mark::widget(&button("Print"), &ctx), None);
    }
}
