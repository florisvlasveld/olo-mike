//! “Undo that”: what Mike did last, taken back with the app's own Undo.
//!
//! One thing Mike does can be many steps of the app's (StyledEdit takes
//! back a typed sentence word by word), and many things aren't in its Undo
//! at all (a scroll, a view, a sent mail): choosing Undo then takes back
//! something the person did before. So [`Watched`] keeps, for each action,
//! what the window held before and after it, and what its Undo said it would
//! take back. [`undo`] acts only on a window that is still as Mike left it,
//! goes back until it is as it was before, and when it can't get there it
//! puts back what it undid and says so. Kept in memory only.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::arrange::Placed;
use crate::guard;
use crate::screen::{Acted, Action, Context, Desk, Wait};
use crate::settings::Guarded;

/// Actions kept; older ones are forgotten.
const MOST: usize = 60;
/// Steps of an app's Undo tried for one action that isn't typing. Typing
/// may take one for each letter. (A sentence of six words took StyledEdit
/// eleven.)
const STEPS: usize = 4;
const MOST_STEPS: usize = 300;
/// How long a window may take to show what an Undo did (Tracker's list
/// takes a few tenths of a second), and how often it is looked at.
const SHOWS: Duration = Duration::from_millis(1200);
/// The same for the text of a field.
const FIELD: Duration = Duration::from_millis(100);
const LOOKS: Duration = Duration::from_millis(30);

/// What a window holds that Undo changes: its fields' text, what its lists
/// have in them, and what the app's Undo says it would take back.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    content: Vec<(String, String)>,
    /// The Undo command's label, when it can be chosen; None where it
    /// can't, or the app has no such command.
    undo: Option<String>,
    has_undo: bool,
}

impl Seen {
    fn of(ctx: &Context) -> Option<(u64, Seen)> {
        let tree = ctx.focused.as_ref()?;
        let text = |s: &Option<String>| s.clone().unwrap_or_default();
        let content = tree
            .nodes
            .iter()
            .filter_map(|n| match n.role.as_str() {
                "TextInput" | "MultilineTextInput" | "SearchInput" | "ComboBox" | "SpinButton" => Some((n.role.clone(), text(&n.value))),
                "ListItem" | "Row" | "Cell" | "TreeItem" => Some((n.role.clone(), text(&n.name))),
                _ => None,
            })
            .collect();
        let entry = ctx.menus.entries.iter().find(|e| is_undo(&e.command, &e.label));
        Some((tree.window, Seen { content, undo: entry.filter(|e| e.enabled).map(|e| e.label.clone()), has_undo: entry.is_some() }))
    }
}

fn is_undo(command: &str, label: &str) -> bool {
    command == "undo" || label == "Undo"
}

/// One thing Mike did.
#[derive(Debug, Clone)]
struct Did {
    /// Which command or job did it: “undo that” takes back all of it.
    of: String,
    action: Action,
    /// It in words, to be said: “typing “See you on…””.
    doing: String,
    window: Option<u64>,
    app: String,
    before: Option<Seen>,
    after: Option<Seen>,
    /// Why no Undo takes it back.
    for_good: Option<&'static str>,
    /// Where the windows it moved were.
    was: Vec<Placed>,
}

/// What Mike has done, newest last; shared with the jobs.
#[derive(Debug, Clone, Default)]
pub struct Log(Arc<Mutex<Vec<Did>>>);

impl Log {
    fn add(&self, did: Did) {
        let mut all = self.0.lock().unwrap();
        all.push(did);
        let more = all.len().saturating_sub(MOST);
        all.drain(..more);
    }

    /// The screen as it is after the last thing Mike did.
    pub fn saw(&self, ctx: &Context) {
        let mut all = self.0.lock().unwrap();
        let Some(last) = all.last_mut().filter(|d| d.after.is_none()) else { return };
        if let Some((window, seen)) = Seen::of(ctx)
            && Some(window) == last.window
        {
            last.after = Some(seen);
        }
    }

    /// The command or job that did the last thing Mike did.
    pub fn last_of(&self) -> Option<String> {
        self.0.lock().unwrap().last().map(|d| d.of.clone())
    }

    /// The job that did the last thing Mike did, if a job did it.
    pub fn last_job(&self) -> Option<u64> {
        self.0.lock().unwrap().last()?.of.strip_prefix("job ")?.parse().ok()
    }

    /// Takes out what the newest command or job did, newest first.
    fn take_last(&self) -> Vec<Did> {
        let mut all = self.0.lock().unwrap();
        let Some(of) = all.last().map(|d| d.of.clone()) else { return Vec::new() };
        let (mut last, rest): (Vec<Did>, Vec<Did>) = all.drain(..).partition(|d| d.of == of);
        *all = rest;
        last.reverse();
        last
    }
}

/// A desk whose actions are kept in a [`Log`], as those of the command or
/// job `of`.
pub struct Watched<'a> {
    desk: &'a dyn Desk,
    log: Log,
    of: String,
    /// The screen as last read, if nothing was done since.
    last: Mutex<Option<Context>>,
    tell: Option<Box<dyn Fn(String) + 'a>>,
}

impl<'a> Watched<'a> {
    pub fn new(desk: &'a dyn Desk, log: &Log, of: impl Into<String>, now: Option<Context>) -> Watched<'a> {
        Watched { desk, log: log.clone(), of: of.into(), last: Mutex::new(now), tell: None }
    }

    /// `tell` hears of each action as it is done: “Choosing File ▸ Save”.
    pub fn telling(mut self, tell: impl Fn(String) + 'a) -> Watched<'a> {
        self.tell = Some(Box::new(tell));
        self
    }
}

impl Desk for Watched<'_> {
    fn context(&self) -> Result<Context, String> {
        let ctx = self.desk.context()?;
        self.log.saw(&ctx);
        *self.last.lock().unwrap() = Some(ctx.clone());
        Ok(ctx)
    }

    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String> {
        let known = self.last.lock().unwrap().take();
        let ctx = known.or_else(|| self.context().ok());
        *self.last.lock().unwrap() = None;
        if let (Some(tell), Some(ctx)) = (&self.tell, &ctx) {
            tell(now(action, ctx));
        }
        let acted = self.desk.act(action, wait)?;
        if let Some(ctx) = ctx {
            let (window, before) = Seen::of(&ctx).unzip();
            let named = match action {
                Action::Invoke { window, .. } | Action::Close { window } | Action::Hide { window } => *window,
                Action::Click { target, .. } | Action::Set { target, .. } => target.window,
                _ => None,
            };
            // In another window than the one that was read, there is
            // nothing to compare.
            let here = named.is_none() || named == window;
            let was = match action {
                Action::Arrange { places } => places.iter().filter_map(|p| ctx.windows.iter().find(|w| w.id == p.window)).filter_map(Placed::as_it_is).collect(),
                _ => Vec::new(),
            };
            let app = ctx.focused_window().map(|w| crate::screen::clean(&w.title)).unwrap_or_default();
            self.log.add(Did { of: self.of.clone(), action: action.clone(), doing: doing(action, &ctx), window: named.or(window), app, before: before.filter(|_| here), after: None, for_good: for_good(action, &ctx), was });
        }
        Ok(acted)
    }
}

/// `action` as Mike speaks of it afterwards: with a menu command's label,
/// and no more of a long text than tells which it was.
pub fn doing(action: &Action, ctx: &Context) -> String {
    const WORDS: usize = 6;
    let short = |text: &str| {
        let words: Vec<&str> = text.split_whitespace().collect();
        format!("“{}{}”", words[..words.len().min(WORDS)].join(" "), if words.len() > WORDS { "…" } else { "" })
    };
    let name = |t: &crate::screen::Target| match t.name.is_empty() {
        true => format!("the {}", t.role.as_deref().unwrap_or("widget")),
        false => format!("“{}”", crate::screen::clean(&t.name)),
    };
    let title = |id: Option<u64>| {
        let w = id.and_then(|id| ctx.windows.iter().find(|w| w.id == id)).or(ctx.focused_window());
        w.map_or("a window".into(), |w| format!("“{}”", crate::screen::clean(&w.title)))
    };
    match action {
        Action::Invoke { command, .. } => {
            let label = ctx.menus.entries.iter().find(|e| e.command == *command).map_or(command.as_str(), |e| e.label.as_str());
            format!("choosing “{}”", label.trim_end_matches('…'))
        }
        Action::Click { target, .. } => format!("clicking {}", name(target)),
        Action::Set { target, .. } => format!("filling in {}", name(target)),
        Action::Type { text } => format!("typing {}", short(text)),
        Action::Key { chords } => format!("pressing {}", chords.join(" ")),
        Action::Run { program } => format!("starting {}", program.first().map_or("an app", String::as_str)),
        Action::Does { app, what, .. } => format!("choosing “{}” in {}", crate::screen::clean(what), crate::screen::clean(app)),
        Action::Focus { window } => format!("switching to {}", title(Some(*window))),
        Action::Close { window } => format!("closing {}", title(*window)),
        Action::Hide { window } => format!("hiding {}", title(*window)),
        Action::Arrange { places } => format!("putting {}", crate::arrange::describe(places)),
        Action::Scroll { .. } => "scrolling".into(),
    }
}

/// `action` as the line of a job says it while Mike does it: as [`doing`],
/// with the menus a command is in.
fn now(action: &Action, ctx: &Context) -> String {
    let entry = match action {
        Action::Invoke { command, .. } => ctx.menus.entries.iter().find(|e| e.command == *command),
        _ => None,
    };
    let words = match entry {
        Some(e) => format!("choosing {}", e.path.iter().map(String::as_str).chain([e.label.trim_end_matches('…')]).collect::<Vec<_>>().join(" ▸ ")),
        None => doing(action, ctx),
    };
    capital(&words)
}

/// `words` with a capital first.
pub(crate) fn capital(words: &str) -> String {
    let mut rest = words.chars();
    rest.next().map(|c| c.to_uppercase().chain(rest).collect()).unwrap_or_default()
}

/// Why nothing takes `action` back: it reached other people, or a shell ran
/// it.
fn for_good(action: &Action, ctx: &Context) -> Option<&'static str> {
    let kinds = guard::kinds(action, ctx);
    if kinds.contains(&Guarded::Send) {
        Some("it was sent")
    } else if kinds.contains(&Guarded::Pay) {
        Some("it went through")
    } else if kinds.contains(&Guarded::SignOut) {
        Some("you're signed out")
    } else if kinds.contains(&Guarded::Shell) || matches!(action, Action::Type { .. } | Action::Key { .. }) && guard::in_terminal(ctx) {
        Some("it ran in a terminal")
    } else {
        None
    }
}

/// How one action went back.
#[derive(Debug, PartialEq)]
enum Went {
    Back,
    /// It changed nothing that Undo covers (it opened, scrolled or showed).
    Nothing,
    No(String),
}

/// Takes back what Mike did last, and says what it took back and what it
/// couldn't.
pub fn undo(log: &Log, desk: &dyn Desk) -> String {
    let last = log.take_last();
    if last.is_empty() {
        return "I haven't done anything to undo.".into();
    }
    let (mut back, mut not) = (Vec::new(), Vec::new());
    for did in &last {
        match take_back(did, desk) {
            Went::Back => back.push(did.doing.clone()),
            Went::Nothing => {}
            Went::No(why) => {
                not.push(format!("I can't undo {}: {why}.", did.doing));
                // What came before it lies under it in the app's Undo.
                if did.for_good.is_none() {
                    break;
                }
            }
        }
    }
    back.reverse();
    let undone = (!back.is_empty()).then(|| format!("Undone: {}.", back.join(", then ")));
    if undone.is_none() && not.is_empty() {
        let did: Vec<&str> = last.iter().rev().map(|d| d.doing.as_str()).collect();
        return format!("There is nothing to undo after {}.", did.join(", then "));
    }
    undone.into_iter().chain(not).collect::<Vec<_>>().join(" ")
}

fn take_back(did: &Did, desk: &dyn Desk) -> Went {
    if let Some(why) = did.for_good {
        return Went::No(why.into());
    }
    if matches!(did.action, Action::Arrange { .. }) {
        let open = desk.context().map(|c| c.windows).unwrap_or_default();
        let places: Vec<Placed> = did.was.iter().filter(|p| open.iter().any(|w| w.id == p.window)).cloned().collect();
        if places.is_empty() {
            return Went::No("those windows are closed".into());
        }
        return desk.act(&Action::Arrange { places }, Wait::Quick).map_or_else(Went::No, |_| Went::Back);
    }
    if matches!(did.action, Action::Hide { .. }) {
        let open = desk.context().map(|c| c.windows).unwrap_or_default();
        return match open.iter().find(|w| Some(w.id) == did.window) {
            Some(w) => desk.act(&Action::Focus { window: w.id }, Wait::Quick).map_or_else(Went::No, |_| Went::Back),
            None => Went::No(format!("“{}” is closed", did.app)),
        };
    }
    if let Action::Does { app, what, .. } = &did.action {
        let apps = desk.context().map(|c| c.apps).unwrap_or_default();
        return match crate::fast::opposite(&apps, app, what) {
            Some(back) => desk.act(&back, Wait::Quick).map_or_else(Went::No, |_| Went::Back),
            None => Went::No("Undo doesn't cover it".into()),
        };
    }
    let harmless = matches!(did.action, Action::Run { .. } | Action::Focus { .. } | Action::Scroll { .. });
    if harmless {
        return Went::Nothing;
    }
    let is_there = |w: &crate::screen::Window| Some(w.id) == did.window;
    let screen = desk.context();
    if matches!(did.action, Action::Close { .. }) || screen.as_ref().is_ok_and(|c| !c.windows.iter().any(is_there)) {
        return Went::No(format!("“{}” is closed", did.app));
    }
    let (Some(window), Some(before), Some(after)) = (did.window, &did.before, &did.after) else {
        return Went::No("I didn't see what it changed".into());
    };
    if before == after {
        // “Save” changes nothing that shows, and can't be taken back.
        return if matches!(did.action, Action::Click { .. } | Action::Key { .. }) { Went::Nothing } else { Went::No("Undo doesn't cover it".into()) };
    }
    let now = |desk: &dyn Desk| desk.context().ok().and_then(|c| Seen::of(&c)).filter(|(w, _)| *w == window).map(|(_, s)| s);
    match screen {
        Ok(ctx) if !ctx.focused_window().is_some_and(is_there) => {
            if let Err(e) = desk.act(&Action::Focus { window }, Wait::Settled) {
                return Went::No(e);
            }
        }
        _ => {}
    }
    if now(desk).as_ref() != Some(after) {
        return Went::No(format!("“{}” has changed since", did.app));
    }
    // Text that changed is proof enough where the app has no Undo in a
    // menu (GTK and Qt programs): the key does it there. Else its Undo must
    // have come to say something new, or it would take back what was done
    // before.
    let typed = match &did.action {
        Action::Type { text } | Action::Set { text, .. } => Some(text.chars().count()),
        _ => None,
    };
    let (undo, redo) = if after.has_undo {
        (Action::Invoke { command: "undo".into(), window: Some(window) }, Action::Invoke { command: "redo".into(), window: Some(window) })
    } else {
        (Action::Key { chords: vec!["Cmd+Z".into()] }, Action::Key { chords: vec!["Shift+Cmd+Z".into()] })
    };
    let covered = if after.has_undo { after.undo.is_some() && (typed.is_some() || after.undo != before.undo) } else { typed.is_some() };
    if !covered {
        return Went::No("Undo doesn't cover it".into());
    }
    // The window once it is as `there` wants it; None when it doesn't get so
    // in `time`.
    let until = |time: Duration, there: &dyn Fn(&Seen) -> bool| {
        let start = Instant::now();
        loop {
            if let Some(s) = now(desk).filter(|s| there(s)) {
                return Some(s);
            }
            if start.elapsed() > time {
                return None;
            }
            std::thread::sleep(LOOKS);
        }
    };
    let same_text = before.content == after.content;
    // Typing is back when the text is; anything else when Undo says what it
    // said before (a list may show it later) or the window holds what it did.
    let back = |s: &Seen| !same_text && s.content == before.content || (same_text || typed.is_none()) && s.undo == before.undo;
    let most = (typed.unwrap_or(0) + STEPS).min(MOST_STEPS);
    // Going back over typing only makes the text shorter: shorter than it
    // was, and the app took it back together with what stood before it.
    let length = |s: &Seen| s.content.iter().map(|(_, t)| t.chars().count()).sum::<usize>();
    let grew = length(after) > length(before);
    let mut steps = 0;
    let mut seen = after.clone();
    let failed = loop {
        if seen.has_undo && seen.undo.is_none() {
            // Nothing is left to take back; the window may still be catching up.
            break until(SHOWS, &back).is_none();
        }
        if steps == most || grew && length(&seen) < length(before) || desk.act(&undo, Wait::Quick).is_err() {
            break true;
        }
        steps += 1;
        // A field shows its text at once, and StyledEdit has steps for
        // spaces, which don't show. Elsewhere Undo isn't chosen again before
        // the last one shows: it would take back something else.
        let hidden = typed.is_some() && seen.has_undo;
        match until(if hidden { FIELD } else { SHOWS }, &|s| *s != seen) {
            Some(next) => seen = next,
            None if hidden => {}
            None => break true,
        }
        if back(&seen) {
            break false;
        }
    };
    if !failed {
        // A space it began with doesn't show at the end of the text.
        if matches!(&did.action, Action::Type { text } if text.starts_with(' ')) && seen.undo.is_some() && seen.undo == after.undo && desk.act(&undo, Wait::Quick).is_ok() && until(FIELD, &|s| s.content != before.content).is_some() {
            let _ = desk.act(&redo, Wait::Quick);
        }
        return Went::Back;
    }
    let too_far = grew && length(&seen) < length(before);
    for _ in 0..steps {
        let _ = desk.act(&redo, Wait::Quick);
    }
    let put_back = until(SHOWS, &|s| s.content == after.content).is_some();
    Went::No(if put_back && too_far {
        "the app only takes it back together with what was typed before it, so I left it. Say “undo” to take back both".into()
    } else if put_back {
        "Undo didn't bring back what was there, so I left it".into()
    } else { format!("Undo didn't bring back what was there; look at “{}”", did.app) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    /// An app with one text field, which takes typing back word by word, as
    /// StyledEdit does. Each step: Undo's label and the text before it.
    #[derive(Default)]
    struct App {
        text: String,
        steps: Vec<(String, String)>,
        undone: Vec<(String, String)>,
        view: bool,
        undos: usize,
        /// The windows brought to the front.
        shown: Vec<u64>,
    }

    struct Pretend(RefCell<App>);

    impl Pretend {
        /// Someone does something themselves.
        fn step(&self, label: &str, text: &str) {
            let mut a = self.0.borrow_mut();
            let before = std::mem::replace(&mut a.text, text.to_owned());
            a.steps.push((label.to_owned(), before));
        }

        fn text(&self) -> String {
            self.0.borrow().text.clone()
        }
    }

    impl Desk for Pretend {
        fn context(&self) -> Result<Context, String> {
            let a = self.0.borrow();
            let label = a.steps.last().map_or("Undo".to_owned(), |(l, _)| format!("Undo {l}"));
            let mut nodes = vec![json!({"id": 1, "role": "TextInput", "value": a.text})];
            if a.view {
                nodes.push(json!({"id": 2, "role": "Row", "name": "a list"}));
            }
            Ok(Context {
                windows: vec![serde_json::from_value(json!({"id": 7, "app_id": "olo.styled-edit", "title": "letter.txt", "focused": true})).unwrap()],
                focused: Some(serde_json::from_value(json!({"window": 7, "app_id": "olo.styled-edit", "title": "letter.txt", "nodes": nodes})).unwrap()),
                menus: serde_json::from_value(json!({"app_id": "olo.styled-edit", "entries": [
                    {"path": ["Edit"], "label": label, "command": "undo", "enabled": !a.steps.is_empty()},
                    {"path": ["File"], "label": "Send…", "command": "send", "enabled": true},
                ]}))
                .unwrap(),
                ..Context::default()
            })
        }

        fn act(&self, action: &Action, _: Wait) -> Result<Acted, String> {
            match action {
                Action::Type { text } => {
                    for word in text.split_inclusive(' ') {
                        let now = self.text() + word;
                        self.step("Typing", &now);
                    }
                }
                Action::Invoke { command, .. } => match command.as_str() {
                    "bold" => self.step("Bold", &self.text()),
                    "view-list" => self.0.borrow_mut().view = true,
                    "undo" => {
                        let mut a = self.0.borrow_mut();
                        a.undos += 1;
                        if let Some((l, before)) = a.steps.pop() {
                            let after = std::mem::replace(&mut a.text, before);
                            a.undone.push((l, after));
                        }
                    }
                    "redo" => {
                        let mut a = self.0.borrow_mut();
                        if let Some((l, after)) = a.undone.pop() {
                            let before = std::mem::replace(&mut a.text, after);
                            a.steps.push((l, before));
                        }
                    }
                    _ => {}
                },
                Action::Focus { window } => self.0.borrow_mut().shown.push(*window),
                _ => {}
            }
            Ok(Acted { ms: 1, after: json!(null) })
        }
    }

    fn typing(text: &str) -> Action {
        Action::Type { text: text.into() }
    }

    fn choose(command: &str) -> Action {
        Action::Invoke { command: command.into(), window: None }
    }

    /// Mike does `actions` as one command.
    fn does(app: &Pretend, log: &Log, of: &str, actions: &[Action]) {
        let desk = Watched::new(app, log, of, None);
        for a in actions {
            desk.act(a, Wait::Quick).unwrap();
            desk.context().unwrap();
        }
    }

    /// All of what one command did goes, however many steps the app makes
    /// of it, and nothing the person did before; “undo that” again takes
    /// back the command before.
    #[test]
    fn takes_back_all_of_the_last_command_and_no_more() {
        let (app, log) = (Pretend(Default::default()), Log::default());
        app.step("Typing", "Dear Anna, ");
        does(&app, &log, "1", &[typing("the report is ready. ")]);
        does(&app, &log, "2", &[choose("bold"), typing("See you on Monday.")]);
        assert_eq!(undo(&log, &app), "Undone: choosing “bold”, then typing “See you on Monday.”.");
        assert_eq!(app.text(), "Dear Anna, the report is ready. ");
        assert_eq!(undo(&log, &app), "Undone: typing “the report is ready.”.");
        assert_eq!((app.text().as_str(), app.0.borrow().steps.len()), ("Dear Anna, ", 1));
        assert_eq!(undo(&log, &app), "I haven't done anything to undo.");
    }

    /// Where Undo would take back something else, it isn't chosen: after a
    /// change of view, after something was sent, and when the person went
    /// on in the window.
    #[test]
    fn a_hidden_window_comes_back() {
        for window in [Some(7), None] {
            let (app, log) = (Pretend(RefCell::default()), Log::default());
            does(&app, &log, "Hide it", &[Action::Hide { window }]);
            undo(&log, &app);
            assert_eq!(app.0.borrow().shown, [7]);
            assert_eq!(app.0.borrow().undos, 0);
        }
    }

    #[test]
    fn leaves_what_isnt_its_own() {
        let (app, log) = (Pretend(Default::default()), Log::default());
        app.step("Typing", "Mine. ");
        does(&app, &log, "1", &[choose("view-list")]);
        assert_eq!(undo(&log, &app), "I can't undo choosing “view-list”: Undo doesn't cover it.");
        does(&app, &log, "2", &[choose("send")]);
        assert_eq!(undo(&log, &app), "I can't undo choosing “Send”: it was sent.");
        does(&app, &log, "3", &[Action::Scroll { dy: 100 }]);
        assert_eq!(undo(&log, &app), "There is nothing to undo after scrolling.");
        does(&app, &log, "4", &[typing("Mikes.")]);
        app.step("Typing", "Mine. Mikes. Mine too.");
        assert_eq!(undo(&log, &app), "I can't undo typing “Mikes.”: “letter.txt” has changed since.");
        assert_eq!((app.text().as_str(), app.0.borrow().undos), ("Mine. Mikes. Mine too.", 0));
    }

    /// An app that takes back Mike's words and the person's in one step
    /// gets them back.
    #[test]
    fn puts_back_what_went_too_far() {
        let (app, log) = (Pretend(Default::default()), Log::default());
        app.step("Typing", "Mine. ");
        does(&app, &log, "1", &[typing("Mikes.")]);
        // As one step.
        let whole = app.text();
        app.0.borrow_mut().steps = vec![("Typing".into(), String::new())];
        assert_eq!(undo(&log, &app), "I can't undo typing “Mikes.”: the app only takes it back together with what was typed before it, so I left it. Say “undo” to take back both.");
        assert_eq!(app.text(), whole);
    }
}
