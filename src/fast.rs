//! The fast path: what was said, matched against what is on the screen
//! (the focused window's menu commands and widgets, Chrome's keys, the
//! windows, the apps) with no model at all. A match it is sure of becomes
//! an [`Action`] (two for a search: the words, then Return); anything else
//! goes to the model path.
//!
//! What was said is a speech model's transcript, in English or Dutch, with
//! capitals and full stops, and names split or run together ("Styled Edit"
//! for StyledEdit). Being right comes before answering. A question, two
//! commands at once, a name that fits two things about as well, or a
//! command that is off now gives None, and the model path decides.

use std::cell::OnceCell;
use std::collections::HashSet;

use crate::point::Mark;
use crate::sayings;
use crate::screen::{Action, App, Context, Does, MenuEntry, Node, TAKES_TEXT, Window};
use crate::tongue;

/// What the fast path is sure of: an action, and any that must follow it.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub action: Action,
    /// What follows it: Return, after the words of a search.
    pub then: Vec<Action>,
    /// 0 to 1: how sure.
    pub score: f32,
    /// What it matched, for the person: `menu File ▸ Save`.
    pub why: String,
}

impl Plan {
    /// Its actions in order. The guard judges each before it is done.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        std::iter::once(&self.action).chain(&self.then)
    }
}

/// How sure a plan must be. A name said as the screen shows it scores 1,
/// the same name with other spaces 0.98. A reading of what was said scores
/// a little less (a number word as its digit, "to" left out of "export to
/// PDF", "file" out of "save the file"), and a name only like what was said
/// (a word misheard) scores as alike as the two are.
pub const SURE: f32 = 0.85;

/// How far the best match must be ahead of one that does something else.
const MARGIN: f32 = 0.08;

/// How sure a name said in part is (“Click Getting started” for “Getting
/// started - Rust Programming Language”): taken only when no name was said
/// whole and only one widget has those words, and below any whole name.
const PART: f32 = 0.86;

/// Words that open a request ("OK, save it"), dropped when more follows.
const OPENERS: &[&str] = &["hey", "hi", "ok", "okay", "oke", "oké", "alright", "so", "well", "um", "uh", "uhm", "er", "erm", "ehm", "euh", "eh", "oh", "nou", "hé", "oeps", "oops", "whoops"];
/// Words that only make a request polite, wherever they stand. Names lose
/// them too, so "not now" still names a button “Not Now”.
const FILLER: &[&str] = &["please", "pls", "plz", "now", "just", "thanks", "alsjeblieft", "alstublieft", "aub", "graag", "even", "nu", "eens", "maar", "effe"];
/// Pairs of words that do the same.
const FILLER2: &[(&str, &str)] = &[
    ("can", "you"),
    ("could", "you"),
    ("would", "you"),
    ("will", "you"),
    ("for", "me"),
    ("thank", "you"),
    ("kun", "je"),
    ("kan", "je"),
    ("kunt", "u"),
    ("wil", "je"),
    ("wilt", "u"),
    ("zou", "je"),
    ("voor", "mij"),
    ("voor", "me"),
];
/// Articles and pointing words, left out of what was said and of names.
const ARTICLES: &[&str] = &["the", "a", "an", "this", "that", "de", "het", "een", "dit", "dat", "deze"];
/// The first word of a question.
const QUESTION: &[&str] = &["what", "whats", "how", "why", "where", "when", "who", "which", "wat", "hoe", "waarom", "waar", "wanneer", "wie", "welke", "welk"];
/// What "write a …" asks to have made up, in both languages.
const COMPOSED: &[&str] = &[
    "paragraph", "sentence", "text", "email", "mail", "message", "reply", "answer", "letter", "note", "summary", "story", "poem", "list", "draft", "introduction", "intro", "conclusion", "speech", "invitation", "alinea", "zin", "tekst", "mailtje", "bericht", "berichtje", "antwoord", "brief", "notitie", "samenvatting",
    "verhaal", "verhaaltje", "gedicht", "lijst", "lijstje", "inleiding", "conclusie", "toespraak", "uitnodiging",
];
/// Words that join two commands: what has one is two actions, unless the
/// name it matched has the word too ("Header & Footer…").
const AND: &[&str] = &["and", "then", "en", "dan", "daarna", "also", "ook"];
/// Words that start a second command after one of those, in what to type.
const COMMANDS: &[&str] = &[
    "press",
    "click",
    "tap",
    "hit",
    "open",
    "close",
    "save",
    "print",
    "send",
    "select",
    "choose",
    "go",
    "switch",
    "scroll",
    "type",
    "write",
    "delete",
    "copy",
    "paste",
    "undo",
    "start",
    "run",
    "show",
    "quit",
    "druk",
    "klik",
    "tik",
    "sla",
    "sluit",
    "ga",
    "wissel",
    "typ",
    "schrijf",
    "verstuur",
    "stuur",
    "kopieer",
    "plak",
    "verwijder",
    "kies",
    "selecteer",
    "toon",
    "bewaar",
];

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Click,
    Double,
    Press,
    Choose,
    Open,
    Switch,
    Close,
    Hide,
    Type,
}

/// Verbs that start a request, a phrase before any it begins.
const VERBS: &[(&str, Verb)] = &[
    ("double click on", Verb::Double),
    ("double click", Verb::Double),
    ("doubleclick", Verb::Double),
    ("dubbelklik op", Verb::Double),
    ("dubbelklik", Verb::Double),
    ("click on", Verb::Click),
    ("click", Verb::Click),
    ("tap on", Verb::Click),
    ("tap", Verb::Click),
    ("klik op", Verb::Click),
    ("klik", Verb::Click),
    ("tik op", Verb::Click),
    ("press", Verb::Press),
    ("push", Verb::Press),
    ("hit", Verb::Press),
    ("druk op", Verb::Press),
    ("druk", Verb::Press),
    ("choose", Verb::Choose),
    ("pick", Verb::Choose),
    ("select", Verb::Choose),
    ("do", Verb::Choose),
    ("kies voor", Verb::Choose),
    ("kies", Verb::Choose),
    ("selecteer", Verb::Choose),
    ("open up", Verb::Open),
    ("open", Verb::Open),
    ("launch", Verb::Open),
    ("start up", Verb::Open),
    ("start", Verb::Open),
    ("run", Verb::Open),
    ("fire up", Verb::Open),
    ("switch over to", Verb::Switch),
    ("switch to", Verb::Switch),
    ("go back to", Verb::Switch),
    ("go to", Verb::Switch),
    ("show me", Verb::Switch),
    ("show", Verb::Switch),
    ("focus on", Verb::Switch),
    ("focus", Verb::Switch),
    ("bring up", Verb::Switch),
    ("ga terug naar", Verb::Switch),
    ("ga naar", Verb::Switch),
    ("wissel naar", Verb::Switch),
    ("schakel naar", Verb::Switch),
    ("naar", Verb::Switch),
    ("toon", Verb::Switch),
    ("close", Verb::Close),
    ("sluit", Verb::Close),
    ("hide", Verb::Hide),
    ("minimize", Verb::Hide),
    ("minimise", Verb::Hide),
    ("verberg", Verb::Hide),
    ("minimaliseer", Verb::Hide),
    ("type", Verb::Type),
    ("write", Verb::Type),
    ("typ", Verb::Type),
    ("tik", Verb::Type),
    ("schrijf", Verb::Type),
];

/// Words for what kind of thing is meant ("the Refresh button", "the
/// Documents folder", "save the file"), left out at either end of what was
/// said for a thing of that kind only: "new tab" is neither File ▸ New nor
/// a button named New.
const KINDS: &[&str] = &[
    "button",
    "knop",
    "icon",
    "icoon",
    "link",
    "item",
    "folder",
    "map",
    "file",
    "bestand",
    "document",
    "page",
    "pagina",
    "it",
    "field",
    "veld",
    "option",
    "optie",
    "checkbox",
    "menu",
    "tab",
    "tabblad",
    "app",
    "application",
    "applicatie",
    "program",
    "programma",
    "window",
    "venster",
];
/// The kind words for a widget, by its role, then for any other role.
const ROLE_KINDS: &[(&[&str], &[&str])] = &[
    (&["Tab"], &["tab", "tabblad"]),
    (&["MenuBarItem"], &["menu"]),
    (&["Link"], &["link"]),
    (&["TextInput", "SearchInput", "MultilineTextInput", "ComboBox"], &["field", "veld"]),
    (&["CheckBox", "Switch", "RadioButton", "MenuItemCheckBox", "MenuItemRadio", "ListBoxOption"], &["checkbox", "option", "optie", "button", "knop"]),
    (&["ListItem", "Row", "Cell", "TreeItem", "MenuItem"], &["item", "file", "bestand", "folder", "map", "document", "icon", "icoon"]),
];
const BUTTON_KINDS: &[&str] = &["button", "knop", "icon", "icoon"];
/// The kind words for a menu command, by its verb: save, print and the
/// like act on the file or page open, close and reload on its window or
/// tab as well, and any other command only on "it".
const VERB_KINDS: &[(&[&str], &[&str])] = &[
    (
        &["close", "reload", "refresh", "sluit", "sluiten", "vernieuw", "vernieuwen", "ververs", "verversen", "herlaad", "herladen"],
        &["file", "document", "bestand", "page", "pagina", "it", "window", "venster", "tab", "tabblad"],
    ),
    (
        &[
            "save",
            "print",
            "export",
            "revert",
            "open",
            "rename",
            "duplicate",
            "share",
            "opslaan",
            "bewaar",
            "bewaren",
            "afdrukken",
            "printen",
            "exporteer",
            "exporteren",
            "openen",
            "hernoem",
            "hernoemen",
            "dupliceer",
            "dupliceren",
            "deel",
            "delen",
        ],
        &["file", "document", "bestand", "page", "pagina", "it"],
    ),
];
const IT: &[&str] = &["it"];
/// The kind words for a window or an app.
const WINDOW_KINDS: &[&str] = &["window", "venster", "app", "application", "applicatie", "program", "programma"];
/// Little words between a menu's name and its command's: "export to PDF"
/// for File ▸ Export ▸ PDF….
const BETWEEN: &[&str] = &["to", "as", "into", "naar", "als"];
/// What "close" closes when that is all there is: the focused window.
const WINDOWISH: &[&str] = &["window", "venster", "it", "app", "application", "program", "programma"];

/// Number words, for names that are digits ("seven" for DeskCalc's 7).
const NUMBERS: &[(&str, &str)] = &[
    ("zero", "0"),
    ("one", "1"),
    ("two", "2"),
    ("three", "3"),
    ("four", "4"),
    ("five", "5"),
    ("six", "6"),
    ("seven", "7"),
    ("eight", "8"),
    ("nine", "9"),
    ("ten", "10"),
    ("nul", "0"),
    ("één", "1"),
    ("eén", "1"),
    ("twee", "2"),
    ("drie", "3"),
    ("vier", "4"),
    ("vijf", "5"),
    ("zes", "6"),
    ("zeven", "7"),
    ("acht", "8"),
    ("negen", "9"),
    ("tien", "10"),
];
/// Words for a calculator's keys, and the names those keys may have. Said
/// alone, "clear" is a key named C: a menu command named Clear said as it
/// is beats that reading, and one that is off now makes it None.
const SYMBOLS: &[(&str, &[&str])] = &[
    ("plus", &["+"]),
    ("minus", &["−", "-"]),
    ("min", &["−", "-"]),
    ("times", &["×", "*"]),
    ("multiplied by", &["×", "*"]),
    ("keer", &["×", "*"]),
    ("maal", &["×", "*"]),
    ("divided by", &["÷", "/"]),
    ("gedeeld door", &["÷", "/"]),
    ("equals", &["="]),
    ("equal", &["="]),
    ("is", &["="]),
    ("is gelijk aan", &["="]),
    ("gelijk aan", &["="]),
    ("point", &["."]),
    ("dot", &["."]),
    ("punt", &["."]),
    ("komma", &[",", "."]),
    ("comma", &[",", "."]),
    ("open bracket", &["("]),
    ("haakje openen", &["("]),
    ("close bracket", &[")"]),
    ("haakje sluiten", &[")"]),
    ("percent", &["%"]),
    ("procent", &["%"]),
    ("clear", &["c", "ac"]),
    ("wis", &["c", "ac"]),
];
/// Keys by their spoken names, as olo-screen's chords name them.
const KEYS: &[(&str, &[&str])] = &[
    ("Enter", &["enter", "return"]),
    ("Esc", &["escape", "esc"]),
    ("Tab", &["tab"]),
    ("Space", &["space", "spacebar", "space bar", "spatie", "spatiebalk"]),
    ("Delete", &["delete", "del", "forward delete"]),
    ("Backspace", &["backspace", "back space"]),
    ("Up", &["up", "up arrow", "arrow up", "omhoog", "pijl omhoog", "pijltje omhoog"]),
    ("Down", &["down", "down arrow", "arrow down", "omlaag", "pijl omlaag", "pijltje omlaag"]),
    ("Left", &["left", "left arrow", "arrow left", "links", "pijl links", "pijltje links", "pijl naar links"]),
    ("Right", &["right", "right arrow", "arrow right", "rechts", "pijl rechts", "pijltje rechts", "pijl naar rechts"]),
    ("PageUp", &["page up", "pageup", "pagina omhoog"]),
    ("PageDown", &["page down", "pagedown", "pagina omlaag"]),
    ("Home", &["home"]),
    ("End", &["end"]),
];
/// What people call Olo's apps besides their names, by program. Matched
/// only as said: "files" is never a misheard "file".
pub(crate) const ALIASES: &[(&str, &[&str])] = &[
    ("olo-deskcalc", &["calculator", "calc", "rekenmachine"]),
    ("olo-styled-edit", &["text editor", "editor", "teksteditor"]),
    ("olo-tracker", &["files", "file manager", "bestanden", "verkenner"]),
    ("olo-browser", &["web browser", "webbrowser"]),
    ("olo-mail", &["email", "e mail"]),
    ("olo-calendar", &["agenda", "kalender"]),
    ("olo-preferences", &["settings", "instellingen", "voorkeuren"]),
    ("olo-todo", &["todo list", "to do list", "takenlijst"]),
    ("olo-weather", &["weer"]),
    ("olo-activity", &["task manager", "taakbeheer"]),
    ("olo-passwords", &["wachtwoorden"]),
];

/// Widgets that do something when clicked, matched by their name alone
/// ("Refresh", "seven"). (A ButtonMenu is Qt's button with a menu.)
const BUTTONS: &[&str] =
    &["Button", "ToggleButton", "DefaultButton", "MenuButton", "PopupButton", "ButtonMenu", "MenuItem", "MenuItemCheckBox", "MenuItemRadio", "CheckBox", "RadioButton", "Switch", "Link"];
/// Things in a list, opened with a double click ("open quarterly report").
const ITEMS: &[&str] = &["ListItem", "Row", "Cell", "TreeItem", "ListBoxOption"];
/// Other widgets a person clicks after a verb ("click File").
const OTHERS: &[&str] = &["Tab", "MenuBarItem", "Clickable", "ComboBox", "TextInput", "SearchInput", "MultilineTextInput"];

/// What "open" takes besides the things in a list: links, tabs, buttons
/// and the menus of a menu bar, with one click.
const OPENED: &[&str] = &["Link", "Tab", "Button", "ToggleButton", "DefaultButton", "MenuButton", "PopupButton"];
/// The words for a field that searches.
const SEARCH: &[&str] = &["search", "zoek", "zoeken"];
/// What can be in front of a window's content, closed with Esc: "close
/// the dialog".
const FRONT: &[&str] = &["dialog", "dialoog", "popup", "menu"];

/// Which widgets a name may mean: buttons (said alone), what one presses
/// (a button, or a cell of a grid of keys), anything one clicks after a
/// verb, the things in a list, links, tabs, buttons and menus to open, or
/// a window's tabs.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Buttons,
    Press,
    Click,
    Open,
    Tabs,
}

/// When a click on a widget is a double click.
#[derive(Clone, Copy, PartialEq)]
enum Double {
    No,
    /// For the things in a list in an app, which open so; never on a web
    /// page, where one click opens a link.
    Items,
    Yes,
}

/// Something what was said may name: its names, each with how sure a match
/// of it is, the kind words that may be said with them, and what to do
/// with it.
struct Thing {
    names: Vec<(String, f32)>,
    kinds: &'static [&'static str],
    action: Action,
    why: String,
    enabled: bool,
    /// A widget behind what is in front (a dialog on its page, an open
    /// menu): one in front of the same name is meant.
    behind: bool,
}

/// A thing named: how sure, whether its name is only like what was said,
/// and the name.
struct Cand {
    action: Action,
    why: String,
    enabled: bool,
    score: f32,
    fuzzy: bool,
    name: String,
    behind: bool,
}

/// The words of a command that may be a name for something, as they are
/// compared: “turn off the music thing”.
pub(crate) struct Nameable {
    /// What it asks to open or go to.
    pub(crate) opens: Option<String>,
    /// What it asks to put on or off.
    pub(crate) turns: Option<String>,
    /// All of it.
    pub(crate) all: String,
}

/// The [`Nameable`] words of `said`, in English or Dutch.
pub(crate) fn nameable(said: &str) -> Nameable {
    let mut all = words(said);
    while all.len() > 1 && OPENERS.contains(&all[0].as_str()) {
        all.remove(0);
    }
    if let Some(first) = all.first_mut() {
        *first = sayings::imperative(first).to_owned();
    }
    let u = strip(&all, true);
    let opens = match split_verb(&u) {
        (Some(Verb::Open | Verb::Switch), rest) if !rest.is_empty() => Some(rest.join(" ")),
        _ => None,
    };
    Nameable { opens, turns: sayings::put_on_or_off(&u).map(|(_, what)| what.join(" ")), all: u.join(" ") }
}

/// Whether `said` asks, with a verb for it, to open an app or go to a window,
/// and nothing more. A name alone may be an answer to a job's question.
pub fn opens(said: &str, ctx: &Context) -> bool {
    let verb = |said: &str| {
        let mut all = words(said);
        while all.len() > 1 && OPENERS.contains(&all[0].as_str()) {
            all.remove(0);
        }
        matches!(split_verb(&strip(&all, true)).0, Some(Verb::Open | Verb::Switch))
    };
    let only_opens = |p: Option<Plan>| p.is_some_and(|p| p.actions().all(|a| matches!(a, Action::Run { .. } | Action::Focus { .. })));
    // (“Turn off the light” is no answer to a job either.)
    if plan(said, ctx).is_some_and(|p| p.actions().all(|a| matches!(a, Action::Does { .. }))) {
        return true;
    }
    let all = OnceCell::new();
    (verb(said) && only_opens(plan_in(said, ctx, None, &all))) || tongue::spoken().flat_map(|t| t.english(said)).any(|r| verb(&r.english) && only_opens(plan_in(&r.english, ctx, r.joined.as_deref(), &all)))
}

/// The action for `said` (a transcript), if the fast path is sure of one:
/// said in English or Dutch, else in another language the person speaks
/// ([`crate::tongue`]).
pub fn plan(said: &str, ctx: &Context) -> Option<Plan> {
    // What is only a name mustn't turn into an English command: “Write a
    // poem” without its “a” would be words to type.
    let name = |r: &tongue::Reading| !r.bare || (split_verb(&strip(&words(&r.english), true)).0.is_none() && said_after(&r.english, SEARCHES).is_none());
    let all = OnceCell::new();
    if let Some(plan) = plan_in(said, ctx, None, &all) {
        return Some(plan);
    }
    // (Most are the same in many languages: what was said, but for a word.)
    let mut tried = vec![key(said)];
    tongue::spoken().find_map(|t| {
        t.english(said).iter().filter(|r| name(r)).find_map(|r| {
            let k = key(&r.english);
            if tried.contains(&k) {
                return None;
            }
            tried.push(k);
            plan_in(&r.english, ctx, r.joined.as_deref(), &all)
        })
    })
}

/// [`plan`] for words in English or Dutch. `joined` is another language's
/// word for “and”, where what was said has one. `all_commands`
/// keeps the menu commands and their names for the next reading of the same words.
fn plan_in(said: &str, ctx: &Context, joined: Option<&str>, all_commands: &OnceCell<Vec<Thing>>) -> Option<Plan> {
    let commands = || all_commands.get_or_init(|| commands(ctx)).as_slice();
    let mut all = words(said);
    while all.len() > 1 && OPENERS.contains(&all[0].as_str()) {
        all.remove(0);
    }
    // A question isn't a command, but "Can you save it?" is one.
    let asks = all.first().is_some_and(|w| w.as_str() == "please") || (all.len() > 1 && FILLER2.contains(&(all[0].as_str(), all[1].as_str())));
    if all.first().is_some_and(|w| QUESTION.contains(&w.as_str())) || (said.trim_end().ends_with('?') && !asks) {
        return None;
    }
    if let Some(plan) = search(said, ctx) {
        return Some(plan);
    }
    // “Slaat bestand op”, as the speech model may write “sla bestand op”.
    if let Some(first) = all.first_mut() {
        *first = sayings::imperative(first).to_owned();
    }
    // `soft` keeps the articles a key may need ("command A"); names are
    // compared with `u`.
    let (soft, u) = (strip(&all, false), strip(&all, true));
    if let Some(dy) = scroll(&u) {
        return Some(Plan { action: Action::Scroll { dy }, then: Vec::new(), score: 1.0, why: format!("scroll {}", if dy > 0 { "down" } else { "up" }) });
    }
    // “Put them side by side”, “zet Mail links”.
    if let Some(places) = crate::arrange::said(&u, ctx, |name| window_called(name, ctx)) {
        let why = format!("windows: {}", crate::arrange::describe(&places));
        return Some(Plan { action: Action::Arrange { places }, then: Vec::new(), score: 1.0, why });
    }
    if let Some(end) = sayings::end(&u) {
        return to_end(end, ctx);
    }
    // “Go back to that email”: what was in front before. A menu command of
    // that very name goes first (“Go back to Documents”).
    let going_back = if ctx.hand.is_empty() { None } else { crate::hand::back(&u) };
    if let Some(what) = &going_back {
        let mut named = Vec::new();
        find(&readings(&u), commands(), &mut named);
        if !named.iter().any(|c| c.enabled && c.score >= SURE)
            && let Some((held, action)) = crate::hand::find(what, ctx)
        {
            let what = if held.thing.title.is_empty() { &held.thing.app } else { &held.thing.title };
            return Some(Plan { action, then: Vec::new(), score: 0.95, why: format!("back to “{what}”") });
        }
    }
    let (verb, rest) = split_verb(&u);
    if verb == Some(Verb::Type) {
        // Only where the letters go into text: on a page or a list with
        // nothing to type into, they would do something else.
        return typed(said).filter(|_| takes_typing(ctx)).map(|text| Plan { action: Action::Type { text }, then: Vec::new(), score: 1.0, why: "text to type".into() });
    }
    let mut cands = Vec::new();
    // The words as a menu command or Chrome's, verb and all: "Select All",
    // "Open in Terminal", "Go to Documents", "Go back".
    let whole = readings(&u);
    find(&whole, commands(), &mut cands);
    if let Some(rest) = sayings::wished(&u) {
        let before = cands.len();
        find(&readings(rest), commands(), &mut cands);
        let named: Vec<Cand> = cands.drain(before..).filter(|c| !sayings::not_wished(&c.name)).collect();
        cands.extend(named);
    }
    // Or as people say it, in English or Dutch: “sla het bestand op”.
    let saying = meant(&u, ctx, commands());
    // “Sluit het programma af” is Quit, where it is said and not only like
    // Close.
    let quits = saying.as_ref().is_some_and(|c| matches!(&c.action, Action::Invoke { command, .. } if command == "quit"));
    let said_so = saying.is_some();
    cands.extend(saying);
    // A button said by its whole name, or by a verb that is one's
    // ("Start", "Open File…").
    find(&whole, &widget_things(ctx, Pick::Buttons, Double::No, &labels(ctx)), &mut cands);
    match verb {
        Some(Verb::Close) if quits => {}
        Some(Verb::Close) => {
            let window = rest.iter().any(|w| WINDOW_KINDS.contains(&w.as_str()));
            let mut x: Vec<String> = rest.into_iter().filter(|w| !WINDOWISH.contains(&w.as_str())).collect();
            // "Sluit Tracker af."
            if x.last().is_some_and(|w| w.as_str() == "af") {
                x.pop();
            }
            let front = ctx.in_front().filter(|_| !window && x.iter().all(|w| FRONT.contains(&w.as_str())));
            let tab = ctx.key_commands().iter().find(|k| k.label == "Close Tab").filter(|_| !window);
            match (front, tab) {
                // A dialog on a page, or an open menu: Esc puts it away.
                (Some(what), _) => cands.push(Cand {
                    action: Action::Key { chords: vec!["Esc".into()] },
                    why: format!("key Esc, for {what}"),
                    enabled: true,
                    score: 1.0,
                    fuzzy: false,
                    name: String::new(),
                    behind: false,
                }),
                // In Chrome, the tab in front: the window has the others.
                (None, Some(k)) if x.is_empty() => cands.push(Cand {
                    action: Action::Key { chords: vec![k.keys.into()] },
                    why: format!("keys {} ({})", k.keys, k.label),
                    enabled: true,
                    score: 1.0,
                    fuzzy: false,
                    name: String::new(),
                    behind: false,
                }),
                _ if x.is_empty() => close_focused(ctx, &mut cands),
                _ => find(&readings(&x), &window_things(ctx, |w| Action::Close { window: Some(w.id) }), &mut cands),
            }
        }
        // “Hide it” is the window in front, and “hide DeskCalc” that one. What
        // has a name in the window itself (“hide the toolbar”) is a command.
        Some(Verb::Hide) => {
            let x: Vec<String> = rest.into_iter().filter(|w| !WINDOWISH.contains(&w.as_str())).collect();
            match ctx.focused_window() {
                Some(w) if x.is_empty() && !w.minimized => {
                    cands.push(Cand { action: Action::Hide { window: Some(w.id) }, why: "the focused window, hidden".into(), enabled: true, score: 1.0, fuzzy: false, name: String::new(), behind: false });
                }
                _ if x.is_empty() => {}
                _ => find(&readings(&x), &window_things(ctx, |w| Action::Hide { window: Some(w.id) }), &mut cands),
            }
        }
        _ if rest.is_empty() => {}
        Some(v @ (Verb::Click | Verb::Double | Verb::Press | Verb::Choose)) => {
            let read = readings(&rest);
            if v == Verb::Choose {
                find(&read, commands(), &mut cands);
            }
            // One presses a button or a key, never a menu's title or a tab,
            // and a key said by its name beats a button only like it
            // ("press tab" with a “Tabs” button). A button of that very
            // name beats the key.
            let key = (v == Verb::Press).then(|| chord(&split_verb(&soft).1)).flatten();
            let (pick, skip) = match v {
                Verb::Press => (Pick::Press, Vec::new()),
                Verb::Choose => (Pick::Click, labels(ctx)),
                _ => (Pick::Click, Vec::new()),
            };
            let double = if v == Verb::Double { Double::Yes } else { Double::No };
            let before = cands.len();
            let mut named = Vec::new();
            find(&read, &widget_things(ctx, pick, double, &skip), &mut named);
            cands.extend(named.into_iter().filter(|c| key.is_none() || !c.fuzzy));
            // Nothing of that name to click: the key ("press enter"), else
            // the menu command ("click Save").
            if cands.len() == before && v != Verb::Choose {
                match &key {
                    Some(k) => {
                        cands.push(Cand { action: Action::Key { chords: vec![k.clone()] }, why: format!("key {k}"), enabled: true, score: 1.0, fuzzy: false, name: String::new(), behind: false })
                    }
                    None => {
                        find(&read, commands(), &mut cands);
                        for c in &mut cands[before..] {
                            c.score *= 0.92;
                        }
                    }
                }
            }
            if cands.len() == before && key.is_none() {
                find_part(&read, &widget_things(ctx, pick, double, &skip), &mut cands);
            }
        }
        Some(Verb::Open) => {
            let mut x = rest;
            // "Start Tracker op."
            if x.last().is_some_and(|w| w.as_str() == "op") {
                x.pop();
            }
            let read = readings(&x);
            let mut things = window_things(ctx, |w| Action::Focus { window: w.id });
            // “Open a new tab” is the menu's New Tab, not its button too.
            let skip = if said_so { labels(ctx) } else { Vec::new() };
            things.extend(widget_things(ctx, Pick::Open, Double::Items, &skip));
            let before = cands.len();
            find(&read, &things, &mut cands);
            // An app is started only when no window of that name is open:
            // with GNOME Calculator open, "open the calculator" is that
            // window, not DeskCalc.
            if !cands[before..].iter().any(|c| matches!(c.action, Action::Focus { .. })) {
                find(&read, &app_things(ctx), &mut cands);
            }
            if cands.len() == before {
                find_part(&read, &widget_things(ctx, Pick::Open, Double::Items, &[]), &mut cands);
            }
            // Nothing here is called that, and one app sounds like it.
            if cands.is_empty() {
                cands.extend(sounds(&x, ctx));
            }
        }
        Some(Verb::Switch) => {
            // A window, or a tab of the focused one.
            let read = readings(&rest);
            let mut things = window_things(ctx, |w| Action::Focus { window: w.id });
            things.extend(widget_things(ctx, Pick::Tabs, Double::No, &[]));
            let before = cands.len();
            find(&read, &things, &mut cands);
            if cands.len() == before {
                find_part(&read, &widget_things(ctx, Pick::Tabs, Double::No, &[]), &mut cands);
            }
            // (Other languages say “switch to” for going back as well.)
            if cands.is_empty()
                && going_back.is_none()
                && let Some((held, action)) = crate::hand::find(&rest, ctx)
            {
                cands.push(Cand { action, why: format!("back to “{}”", held.thing.title), enabled: true, score: 0.95, fuzzy: false, name: key(&held.thing.title), behind: false });
            }
        }
        _ => {}
    }
    // Nothing here is called that: what an app can do at once, and the app
    // the person always uses.
    if !cands.iter().any(|c| c.score >= SURE) {
        cands.extend(at_once(&u, ctx));
        cands.extend(regular(&u, ctx));
    }
    let joined = joined.or_else(|| u.iter().find(|w| AND.contains(&w.as_str())).map(String::as_str));
    choose(cands, joined)
}

/// Words between what an app is to do and its name: “new window in Firefox”.
const IN: &[&str] = &["in", "with", "of", "from", "on", "for", "van", "met", "bij", "op", "voor"];
/// How what puts an app's thing on or off is called, as a rule.
const TURN_ON: &[&str] = &["turn on", "switch on", "on", "enable"];
const TURN_OFF: &[&str] = &["turn off", "switch off", "off", "disable"];

/// What the words ask of an app that can do it at once, by its desktop entry
/// ([`Does`]): “turn off the light” is Key Light's Turn Off, where no other
/// app that can be put off says it is for light. With an app's own name, or
/// one the person gave it, only that app is meant.
fn at_once(u: &[String], ctx: &Context) -> Vec<Cand> {
    let can = |a: &&App| !a.does.is_empty();
    if !ctx.apps.iter().any(|a| can(&a)) {
        return Vec::new();
    }
    let cand = |a: &App, d: &Does| Cand {
        action: Action::Does { app: a.name.clone(), what: d.name.clone(), program: d.program.clone() },
        why: format!("app {} ▸ {}", a.name, d.name),
        enabled: true,
        score: 0.95,
        fuzzy: false,
        name: key(&format!("{} {}", d.name, a.name)),
        behind: false,
    };
    let said = u.join(" ");
    // A phrase that the person gave it.
    let given: Vec<Cand> = ctx.apps.iter().flat_map(|a| a.does.iter().filter(|d| d.also.contains(&said)).map(move |d| (a, d))).map(|(a, d)| cand(a, d)).collect();
    if !given.is_empty() {
        return given;
    }
    if let Some((on, what)) = sayings::put_on_or_off(u) {
        let turns = |d: &&Does| (if on { TURN_ON } else { TURN_OFF }).contains(&key(&d.name).as_str());
        let what = what.join(" ");
        let mut apps = meant_by(&what, &ctx.apps, |a| a.does.iter().any(|d| turns(&d)));
        // Of two that say they are for it, the one used last.
        if apps.len() > 1
            && let Some(last) = ctx.hand.iter().find_map(|h| apps.iter().find(|a| a.name == h.thing.app).copied())
        {
            apps = vec![last];
        }
        let found: Vec<Cand> = apps.into_iter().filter_map(|a| Some(cand(a, a.does.iter().find(turns)?))).collect();
        if !found.is_empty() {
            return found;
        }
    }
    // By the name of what it does and the app: “new private window in
    // Firefox”, “Firefox, new private window”.
    let asked = match split_verb(u) {
        (Some(Verb::Open | Verb::Choose | Verb::Click), rest) if !rest.is_empty() => vec![u.to_vec(), rest],
        _ => vec![u.to_vec()],
    };
    let mut found = Vec::new();
    for words in asked.iter().map(|w| w.iter().map(String::as_str).collect::<Vec<_>>()) {
        for a in ctx.apps.iter().filter(can) {
            for d in &a.does {
                let app = std::iter::once(&d.name).chain(&d.theirs).find_map(|n| {
                    let name = key(n);
                    let name: Vec<&str> = name.split(' ').collect();
                    let app = match words.strip_prefix(name.as_slice()) {
                        Some([w, app @ ..]) if IN.contains(w) => app,
                        Some(app) => app,
                        None => words.strip_suffix(name.as_slice())?,
                    };
                    (!app.is_empty()).then(|| app.join(" "))
                });
                if let Some(app) = app
                    && meant_by(&app, &ctx.apps, |b| !b.does.is_empty()).iter().any(|b| b.program == a.program)
                {
                    found.push(cand(a, d));
                }
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    found
}

/// Whether `d` puts something on or off.
pub(crate) fn turns(d: &Does) -> bool {
    TURN_ON.iter().chain(TURN_OFF).any(|t| *t == key(&d.name))
}

/// What puts back what an app did at once: Turn On after its Turn Off.
pub(crate) fn opposite(apps: &[App], app: &str, what: &str) -> Option<Action> {
    let what = key(what);
    let other = [(TURN_ON, TURN_OFF), (TURN_OFF, TURN_ON)].iter().find(|(these, _)| these.contains(&what.as_str()))?.1;
    let a = apps.iter().find(|a| a.name == app)?;
    let d = a.does.iter().find(|d| other.contains(&key(&d.name).as_str()))?;
    Some(Action::Does { app: a.name.clone(), what: d.name.clone(), program: d.program.clone() })
}

/// The apps that `what` means: those called that, else those that `can` and
/// say they are for it.
fn meant_by<'a>(what: &str, apps: &'a [App], can: impl Fn(&App) -> bool) -> Vec<&'a App> {
    let named: Vec<&App> = apps.iter().filter(|a| app_names(a, apps).iter().any(|(n, _)| n == what)).collect();
    if !named.is_empty() {
        return named;
    }
    apps.iter().filter(|a| can(a) && is_for(a, what)).collect()
}

/// The apps that go by `what`, or say they are for it.
pub(crate) fn called<'a>(what: &str, apps: &'a [App]) -> Vec<&'a App> {
    meant_by(what, apps, |_| true)
}

/// Whether `app` shows web pages.
pub(crate) fn browses(app: &App) -> bool {
    ["olo-chrome", "olo-browser"].contains(&app.bin()) || BROWSER.iter().any(|b| is_for(app, b))
}

/// A click on the tab of the window in front with this very title.
pub(crate) fn tab_called(title: &str, ctx: &Context) -> Option<Action> {
    let title = key(title);
    widget_things(ctx, Pick::Tabs, Double::No, &[]).into_iter().find(|t| t.enabled && !title.is_empty() && t.names.iter().any(|(n, _)| *n == title)).map(|t| t.action)
}

/// Whether `app` says that it is for `what`, one or more of it: a lamp,
/// lamps.
pub(crate) fn is_for(app: &App, what: &str) -> bool {
    let more = |a: &str, b: &str| a.strip_suffix('s').is_some_and(|a| a == b && a.len() > 2);
    app.about.iter().map(|k| key(k)).any(|k| k == what || more(&k, what) || more(what, &k))
}

/// What people call the one they always use.
const REGULAR: &[&str] = &["regular", "usual", "normal", "default", "standard", "gewone", "vaste", "normale", "standaard", "gebruikelijke"];
const BROWSER: &[&str] = &["browser", "web browser", "webbrowser"];

/// “Open my regular browser”: [`regular_browser`], its window if it has one.
fn regular(u: &[String], ctx: &Context) -> Option<Cand> {
    let (Some(Verb::Open | Verb::Switch), rest) = split_verb(u) else { return None };
    let words: Vec<&str> = rest.iter().map(String::as_str).filter(|w| !["my", "mijn"].contains(w)).collect();
    let [first, what @ ..] = words.as_slice() else { return None };
    if !REGULAR.contains(first) || !BROWSER.contains(&what.join(" ").as_str()) {
        return None;
    }
    let app = regular_browser(ctx)?;
    let window = ctx.windows.iter().find(|w| same_app(w, app, &ctx.apps));
    let action = window.map_or_else(|| Action::Run { program: app.program.clone() }, |w| Action::Focus { window: w.id });
    Some(Cand { action, why: format!("app {}", app.name), enabled: true, score: 0.95, fuzzy: false, name: key(&app.name), behind: false })
}

/// The browser that Mike uses: the one the person calls so, else the one
/// that is open, the one in front first, else Olo's Chrome.
pub(crate) fn regular_browser(ctx: &Context) -> Option<&App> {
    let given = || ctx.apps.iter().find(|a| BROWSER.iter().any(|b| a.also.iter().any(|n| n == b)));
    let open = || {
        let front = ctx.focused_window().into_iter();
        front.chain(&ctx.windows).find_map(|w| ctx.apps.iter().find(|a| browses(a) && same_app(w, a, &ctx.apps)))
    };
    given().or_else(open).or_else(|| ctx.apps.iter().find(|a| a.bin() == "olo-chrome"))
}

/// Whether `said` is about the browser the person always uses.
pub(crate) fn says_regular_browser(said: &str) -> bool {
    let w = words(said);
    w.iter().any(|w| REGULAR.contains(&w.as_str())) && w.iter().any(|w| ["browser", "webbrowser"].contains(&w.as_str()))
}

/// What the person wants shown: where it is in words, and a mark round it
/// when it, or the menu it is in, shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Pointed {
    pub words: String,
    pub mark: Option<Mark>,
}

/// Ways to ask where something is: what comes before its name, what may
/// come after it, and whether it can only mean a thing on the screen. A
/// bare “where is” may be about anything (“Where is Amsterdam?”, with a
/// link of that name on the page).
const WHERE: &[(&str, &str, bool)] = &[
    ("show me where to find", "", true),
    ("show me where i find", "", true),
    ("show me where", "is", true),
    ("point out", "", true),
    ("point me to", "", true),
    ("point at", "", true),
    ("point to", "", true),
    ("where can i find", "", false),
    ("where do i find", "", false),
    ("where is", "", false),
    ("where are", "", false),
    ("wheres", "", false),
    ("laat me zien waar", "is", true),
    ("laat me zien waar", "staat", true),
    ("laat me zien waar", "zit", true),
    ("laat zien waar", "is", true),
    ("laat zien waar", "staat", true),
    ("laat zien waar", "zit", true),
    ("wijs me", "aan", true),
    ("wijs", "aan", true),
    ("waar kan ik", "vinden", false),
    ("waar vind ik", "", false),
    ("waar is", "", false),
    ("waar zijn", "", false),
    ("waar staat", "", false),
    ("waar zit", "", false),
];

/// Where the thing is that `said` asks to be shown (“Where is Save?”, “wijs
/// de prullenbak aan”), when one thing here is called that: a widget that
/// shows, else a menu command or a menu inside a menu. How to do something
/// (“Where do I turn on dark mode?”) names nothing here, and is the model's
/// to answer.
pub fn pointed(said: &str, ctx: &Context) -> Option<Pointed> {
    let mut all = words(said);
    while all.len() > 1 && OPENERS.contains(&all[0].as_str()) {
        all.remove(0);
    }
    let u = strip(&all, true);
    let asked = WHERE.iter().find_map(|(before, after, sure)| {
        let (b, a): (Vec<&str>, Vec<&str>) = (before.split(' ').collect(), after.split_whitespace().collect());
        let rest = u.len().checked_sub(a.len()).and_then(|end| u.get(b.len()..end)).filter(|r| !r.is_empty())?;
        let fits = b.iter().zip(&u).all(|(x, y)| x == y) && a.iter().zip(&u[u.len() - a.len()..]).all(|(x, y)| x == y);
        fits.then_some((rest, *sure))
    });
    match asked {
        Some((name, sure)) => point_out(name, sure, ctx),
        None => tongue::spoken().flat_map(|t| t.pointed(said)).find_map(|(name, sure)| point_out(&strip(&words(&name), true), sure, ctx)),
    }
}

/// The one thing here called `name`, for [`pointed`]. `sure`: it can only be
/// a thing on the screen.
fn point_out(name: &[String], sure: bool, ctx: &Context) -> Option<Pointed> {
    let read = readings(name);
    // What a page or a list holds may be what the question is about, unless
    // they said that it is a link, a file, an item.
    let content = |t: &Thing| match &t.action {
        Action::Click { target, .. } => target.role.as_deref().is_some_and(|r| r == "Link" || ITEMS.contains(&r)) && !name.iter().any(|w| t.kinds.contains(&w.as_str())),
        _ => false,
    };
    let mut cands = Vec::new();
    find(&read, &widget_things(ctx, Pick::Click, Double::No, &[]).into_iter().filter(|t| sure || !content(t)).collect::<Vec<_>>(), &mut cands);
    let menus = submenus(ctx);
    if cands.is_empty() {
        let mut things = commands(ctx);
        things.extend(menus.iter().filter_map(command).map(|t| Thing { kinds: &["menu"], ..t }));
        find(&read, &things, &mut cands);
    }
    // What is off can be pointed at as well.
    cands.iter_mut().for_each(|c| c.enabled = true);
    match choose(cands, None)?.action {
        Action::Click { target, .. } => {
            let mark = Mark::widget(&target, ctx)?;
            Some(Pointed { words: format!("Here is {}.", crate::screen::clean(&target.name)), mark: Some(mark) })
        }
        Action::Invoke { command, .. } => {
            let e = ctx.menus.entries.iter().chain(&menus).find(|e| e.command == command)?;
            Some(Pointed { words: crate::point::way(e), mark: Mark::command(e, ctx) })
        }
        _ => None,
    }
}

/// How sure a command is that was said another way than by its name: less
/// than its own name, and more than a name only like it.
const SAID: f32 = 0.97;

/// The command that `said` means by one of the [`sayings`], if the app in
/// front has it, off or not.
fn meant(said: &[String], ctx: &Context, things: &[Thing]) -> Option<Cand> {
    let all = sayings::meant(said);
    if all.is_empty() {
        return None;
    }
    let manager = ctx.focused_window().is_some_and(|w| crate::guard::FILE_MANAGERS.contains(&w.app_id.to_lowercase().as_str()));
    // Copy is on while something is selected.
    let selected = ctx.menus.entries.iter().any(|e| e.enabled && e.command == "copy");
    for m in all {
        let Some(t) = m.labels.iter().find_map(|l| things.iter().find(|t| t.names.iter().any(|(n, _)| n == l))) else { continue };
        let on = ctx.menus.entries.iter().any(|e| e.checked && matches!(&t.action, Action::Invoke { command, .. } if *command == e.command));
        if (m.selected && !selected) || m.to == Some(on) || (m.files && !manager) {
            return None;
        }
        // Its name here is what was said, so that a word like “en” in it
        // (“zoek en vervang”) joins no second command.
        return Some(Cand { action: t.action.clone(), why: t.why.clone(), enabled: t.enabled, score: SAID, fuzzy: false, name: said.join(" "), behind: false });
    }
    None
}

/// To the end (or the start) of the text the keyboard is in, else of the
/// page or the list in front. Neither in a field of one line or in a
/// terminal, where the keys do something else.
fn to_end(end: bool, ctx: &Context) -> Option<Plan> {
    let tree = ctx.focused.as_ref()?;
    let has = |roles: &[&str]| tree.nodes.iter().any(|n| roles.contains(&n.role.as_str()));
    let text = match tree.nodes.iter().find(|n| n.focused) {
        Some(n) if many_lines(n) => true,
        Some(n) if TAKES_TEXT.contains(&n.role.as_str()) => return None,
        Some(_) => false,
        // Olo's apps don't all say where their focus is.
        None => tree.app_id.starts_with("olo.") && tree.nodes.iter().any(many_lines),
    };
    if crate::guard::in_terminal(ctx) || !(text || !ctx.key_commands().is_empty() || has(&["ListItem", "Row", "TreeItem"])) {
        return None;
    }
    let key = match (text, end) {
        (true, true) => "Cmd+Down",
        (true, false) => "Cmd+Up",
        (false, true) => "End",
        (false, false) => "Home",
    };
    Some(Plan { action: Action::Key { chords: vec![key.into()] }, then: Vec::new(), score: 1.0, why: format!("key {key}, to the {}", if end { "end" } else { "start" }) })
}

/// Whether `n` is text of more than one line. StyledEdit doesn't say so:
/// its text is high, then.
pub(crate) fn many_lines(n: &Node) -> bool {
    n.role == "MultilineTextInput" || (n.role == "TextInput" && n.height >= 100.0)
}

/// The one app whose name sounds like the one word said (“open meal” for
/// Mail): its window if it has one, else the app itself. Only to open it,
/// which does no harm when it was another word after all.
///
/// Two words may be one name (“open meal room” for Mailroom), where they
/// sound like more of it.
fn sounds(said: &[String], ctx: &Context) -> Option<Cand> {
    if said.is_empty() || said.len() > 2 || said.iter().any(|w| KINDS.contains(&w.as_str())) {
        return None;
    }
    let word = &said.concat();
    let like = consonants(word);
    if like.len() < 2 * said.len() {
        return None;
    }
    let one_word = |names: &[(String, f32)]| names.iter().any(|(n, fit)| *fit >= 0.96 && !n.contains(' ') && consonants(n) == like && n.chars().count().abs_diff(word.chars().count()) <= 1);
    let mut apps = ctx.apps.iter().filter(|a| one_word(&app_names(a, &ctx.apps)));
    let app = apps.next().filter(|_| apps.next().is_none())?;
    let mut windows = ctx.windows.iter().filter(|w| same_app(w, app, &ctx.apps));
    let action = match (windows.next(), windows.next()) {
        (None, _) => Action::Run { program: app.program.clone() },
        (Some(w), None) => Action::Focus { window: w.id },
        // Which of its windows isn't said.
        _ => return None,
    };
    Some(Cand { action, why: format!("app {}, which “{word}” sounds like", app.name), enabled: true, score: PART, fuzzy: true, name: word.clone(), behind: false })
}

/// The consonants of `word` in order, for words that differ in a vowel's
/// sound alone: “meal” and “mail” are both “ml”.
fn consonants(word: &str) -> String {
    let w = word.replace("wh", "w").replace("ck", "k");
    let mut out = String::new();
    for c in w.chars().filter(|c| !"aeiouyàáâäèéêëìíîïòóôöùúûü".contains(*c)) {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    // A word that starts with a vowel isn't like one that doesn't.
    if w.starts_with(|c| "aeiou".contains(c)) { format!("a{out}") } else { out }
}

const SEARCHES: &[&str] = &["search for", "search", "zoek naar", "zoek op", "zoek", "look up"];

/// "Search for X", where the window has one field to search with: X in
/// that field, then Return. With none, or several, the model chooses.
fn search(said: &str, ctx: &Context) -> Option<Plan> {
    let (phrase, mut text) = said_after(said, SEARCHES)?;
    // "Search Wikipedia for Haiku": the field searches it.
    if matches!(phrase, "search" | "zoek")
        && let Some((_, x)) = text.split_once(" for ").or_else(|| text.split_once(" naar "))
    {
        text = x.trim().to_owned();
    }
    let w = words(&text);
    if w.is_empty() || w.windows(2).any(|p| AND.contains(&p[0].as_str()) && COMMANDS.contains(&p[1].as_str())) {
        return None;
    }
    let tree = ctx.focused.as_ref()?;
    let fields: Vec<_> = tree.widgets().into_iter().filter(|f| searches(f.node)).collect();
    let [field] = fields.as_slice() else { return None };
    let name = field.node.named().unwrap_or_default();
    Some(Plan {
        action: Action::Set { target: field.target(tree.window), text: text.clone() },
        then: vec![Action::Key { chords: vec!["Enter".into()] }],
        score: 1.0,
        why: format!("search for “{text}” in {} “{name}”", role_words(&field.node.role)),
    })
}

/// Whether `n` is a field to search with: a search field, or a field
/// whose name says it searches.
pub(crate) fn searches(n: &Node) -> bool {
    n.enabled
        && match n.role.as_str() {
            "SearchInput" => true,
            "TextInput" | "ComboBox" => n.named().is_some_and(|name| words(&name).iter().any(|w| SEARCH.contains(&w.as_str()))),
            _ => false,
        }
}

/// Whether letters typed now go into text: the focus is in a field, or
/// in one of Olo's apps, which don't all say where their focus is
/// (StyledEdit's text, Terminal). Elsewhere nothing focused means the page
/// or the window itself, where letters do something else (a web page's
/// keys, a list's search by first letter).
fn takes_typing(ctx: &Context) -> bool {
    let Some(tree) = &ctx.focused else { return false };
    match tree.nodes.iter().find(|n| n.focused) {
        Some(n) => TAKES_TEXT.contains(&n.role.as_str()),
        None => tree.app_id.starts_with("olo."),
    }
}

/// The plan, if one candidate stands out: it can be done, nothing that
/// can't was named better, nothing that does something else was named
/// about as well (a name only like what was said never stands against one
/// said as it is), and no second command is joined to it.
fn choose(mut cands: Vec<Cand>, joined: Option<&str>) -> Option<Plan> {
    cands.retain(|c| c.score >= SURE);
    cands.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.enabled.cmp(&a.enabled)).then(a.fuzzy.cmp(&b.fuzzy)).then(a.behind.cmp(&b.behind)));
    let best = cands.iter().find(|c| c.enabled)?;
    if cands.iter().any(|c| !c.enabled && c.score > best.score) {
        return None;
    }
    // (What is behind a dialog or an open menu never stands against what
    // is in front of it.)
    if cands.iter().any(|c| c.enabled && c.action != best.action && c.score >= best.score - MARGIN && (!c.fuzzy || best.fuzzy) && (!c.behind || best.behind)) {
        return None;
    }
    if joined.is_some_and(|j| !best.name.split(' ').any(|w| w == j)) {
        return None;
    }
    Some(Plan { action: best.action.clone(), then: Vec::new(), score: best.score, why: best.why.clone() })
}

/// What `readings` name among `things`, into `out`, a reading at a time:
/// once a reading names something as it is, readings further from what
/// was said aren't tried. A kind word is left out only for a thing of that
/// kind, and not when a name has it with the rest of what was said: with
/// “Save Tab Group…” there, "save the tab" isn't Save.
fn find(readings: &[Reading], things: &[Thing], out: &mut Vec<Cand>) {
    let whole: Vec<&str> = readings.first().map_or_else(Vec::new, |r| r.0.split(' ').collect());
    let told = things.iter().any(|t| t.names.iter().any(|(n, _)| within(&whole, n)));
    let mut best: Vec<Option<(f32, bool, String)>> = vec![None; things.len()];
    for (said, sure, kind) in readings {
        let mut exact = false;
        for (thing, best) in things.iter().zip(best.iter_mut()) {
            if let Some(k) = kind
                && (told || !thing.kinds.contains(k))
            {
                continue;
            }
            for (name, fit) in &thing.names {
                // Only a thing's own name may be misheard, not another way
                // to say it (an alias, a file name without its extension),
                // and not as a word that only says what kind of thing is
                // meant: "click tab" doesn't click the “Tabs” menu.
                let Some((like, fuzzy)) = alike(said, name).filter(|&(_, fuzzy)| !fuzzy || (*fit >= 1.0 && !KINDS.contains(&said.as_str()))) else { continue };
                let score = like * sure * fit;
                if score < SURE {
                    continue;
                }
                exact |= !fuzzy;
                if best.as_ref().is_none_or(|b| score > b.0) {
                    *best = Some((score, fuzzy, name.clone()));
                }
            }
        }
        if exact {
            break;
        }
    }
    for (thing, best) in things.iter().zip(best) {
        if let Some((score, fuzzy, name)) = best {
            out.push(Cand { action: thing.action.clone(), why: thing.why.clone(), enabled: thing.enabled, score, fuzzy, name, behind: thing.behind });
        }
    }
}

/// What `readings` name in part among `things` (widgets), into `out`,
/// when none had its whole name said: a name holding every word said, in
/// order (“Getting started” in “Getting started - Rust Programming
/// Language”), if only one thing has such a name. The first reading that
/// any name holds decides: with several, none is sure.
fn find_part(readings: &[Reading], things: &[Thing], out: &mut Vec<Cand>) {
    for (said, _, kind) in readings {
        let words: Vec<&str> = said.split(' ').collect();
        // A word that only says what kind of thing is meant names none of
        // them: "click tab" isn't the “New Tab” button.
        if words.iter().all(|w| KINDS.contains(w)) {
            continue;
        }
        let hits: Vec<&Thing> = things.iter().filter(|t| kind.is_none_or(|k| t.kinds.contains(&k)) && t.names.iter().any(|(n, _)| within(&words, n))).collect();
        if hits.is_empty() {
            continue;
        }
        // What holds another's whole name is around it (a search result's
        // list item around its link): the one inside is meant.
        let whole = |t: &Thing| t.names[0].0.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let inner: Vec<&Thing> = hits
            .iter()
            .filter(|t| !hits.iter().any(|o| o.action != t.action && o.names[0].0 != t.names[0].0 && within(&whole(o).iter().map(String::as_str).collect::<Vec<_>>(), &t.names[0].0)))
            .copied()
            .collect();
        // Behind what is in front, only if nothing in front has the words.
        let front: Vec<&Thing> = inner.iter().filter(|t| !t.behind).copied().collect();
        let meant = if front.is_empty() { inner } else { front };
        if let Some(first) = meant.first()
            && meant.iter().all(|t| t.action == first.action)
        {
            out.push(Cand {
                action: first.action.clone(),
                why: format!("{}, said in part", first.why),
                enabled: first.enabled,
                score: PART,
                fuzzy: true,
                name: first.names[0].0.clone(),
                behind: first.behind,
            });
        }
        return;
    }
}

/// Whether the words of `said` are all in `name`, in that order.
fn within(said: &[&str], name: &str) -> bool {
    let mut words = name.split(' ');
    said.iter().all(|w| words.any(|x| x == *w))
}

/// How well `said` names `name` (both as [`key`] gives them): 1 the same,
/// 0.98 the same but for spaces, else how alike they are when that is near
/// enough (a word misheard). Numbers must agree ("Heading 2" is never
/// "Heading 1"), and so must short words ("on", "off") and how long ones
/// start ("increase", "decrease").
fn alike(said: &str, name: &str) -> Option<(f32, bool)> {
    if said.is_empty() || name.is_empty() {
        return None;
    }
    if said == name {
        return Some((1.0, false));
    }
    let (a, b) = (said.replace(' ', ""), name.replace(' ', ""));
    if a == b {
        return Some((0.98, false));
    }
    if a.chars().filter(char::is_ascii_digit).ne(b.chars().filter(char::is_ascii_digit)) {
        return None;
    }
    let (sw, nw): (Vec<&str>, Vec<&str>) = (said.split(' ').collect(), name.split(' ').collect());
    let (like, need) = if sw.len() == nw.len() {
        (sw.iter().zip(&nw).map(|(x, y)| word_alike(x, y)).fold(1.0, f64::min), SURE)
    } else if a.chars().count() >= 6 && a.chars().take(3).eq(b.chars().take(3)) {
        // Run together another way ("style edit" for "StyledEdit"): alike
        // as a whole, and more so.
        (strsim::normalized_damerau_levenshtein(&a, &b), 0.9)
    } else {
        return None;
    };
    let like = like as f32;
    (like >= need).then_some((like, true))
}

/// How alike two words are: a plural for its singular, or a long word
/// with a letter or two wrong.
fn word_alike(x: &str, y: &str) -> f64 {
    if x == y {
        return 1.0;
    }
    let (nx, ny) = (x.chars().count(), y.chars().count());
    if nx.max(ny) >= 4 && (x.strip_suffix('s') == Some(y) || y.strip_suffix('s') == Some(x)) {
        return 0.95;
    }
    if nx < 5 || ny < 5 || x.chars().next() != y.chars().next() {
        return 0.0;
    }
    strsim::normalized_damerau_levenshtein(x, y)
}

/// A way to read what was said as a name: its words, how sure it leaves a
/// match, and the kind word it leaves out.
type Reading = (String, f32, Option<&'static str>);

/// The ways to read `said` as a name, best first: as said; number words as
/// digits; without the little words between ("export to PDF"); without a
/// kind word at either end ("the Refresh button"); without “my” before it;
/// and a calculator key's name.
fn readings(said: &[String]) -> Vec<Reading> {
    let mut out = Vec::new();
    push(&mut out, said, 1.0, None);
    let digits: Vec<String> = said.iter().map(|w| digit(w).map_or_else(|| w.clone(), str::to_owned)).collect();
    push(&mut out, &digits, 0.96, None);
    let tight: Vec<String> = digits.iter().filter(|w| !BETWEEN.contains(&w.as_str())).cloned().collect();
    push(&mut out, &tight, 0.96, None);
    // “Open my email”.
    if let [my, rest @ ..] = digits.as_slice()
        && ["my", "mijn"].contains(&my.as_str())
    {
        push(&mut out, rest, 0.96, None);
    }
    if let [first, .., last] = digits.as_slice() {
        if let Some(k) = KINDS.iter().copied().find(|k| *k == last.as_str()) {
            push(&mut out, &digits[..digits.len() - 1], 0.94, Some(k));
        }
        if let Some(k) = KINDS.iter().copied().find(|k| *k == first.as_str()) {
            push(&mut out, &digits[1..], 0.94, Some(k));
        }
    }
    let phrase = said.join(" ");
    if let Some((_, keys)) = SYMBOLS.iter().find(|(w, _)| *w == phrase) {
        for k in keys.iter() {
            push(&mut out, &[(*k).to_owned()], 0.9, None);
        }
    }
    out
}

fn push(out: &mut Vec<Reading>, words: &[String], sure: f32, kind: Option<&'static str>) {
    let s = words.join(" ");
    if !s.is_empty() && !out.iter().any(|(o, ..)| *o == s) {
        out.push((s, sure, kind));
    }
}

/// Whether `w` is a number word.
pub(crate) fn is_number(w: &str) -> bool {
    digit(w).is_some()
}

fn digit(w: &str) -> Option<&'static str> {
    NUMBERS.iter().find(|n| n.0 == w).map(|n| n.1)
}

/// The verb that starts `u` and the words after it. Dutch may put the verb
/// last: "Tracker openen", "op Refresh klikken".
fn split_verb(u: &[String]) -> (Option<Verb>, Vec<String>) {
    for (phrase, v) in VERBS {
        let n = phrase.split(' ').count();
        if u.len() >= n && phrase.split(' ').zip(u).all(|(p, w)| p == w.as_str()) {
            return (Some(*v), u[n..].to_vec());
        }
    }
    let verb = match u.last().map(String::as_str) {
        Some("openen" | "starten" | "opstarten") => Verb::Open,
        Some("sluiten" | "afsluiten") => Verb::Close,
        Some("verbergen" | "minimaliseren") => Verb::Hide,
        Some("klikken") => Verb::Click,
        Some("kiezen") => Verb::Choose,
        _ => return (None, u.to_vec()),
    };
    let head = &u[..u.len() - 1];
    let head = if head.first().is_some_and(|w| w.as_str() == "op") { &head[1..] } else { head };
    (Some(verb), head.to_vec())
}

/// "Scroll down", "scroll up a lot", "naar beneden": how far, in pixels.
fn scroll(u: &[String]) -> Option<i32> {
    let (mut verb, mut naar, mut dir, mut far) = (false, false, 0, false);
    for w in u {
        match w.as_str() {
            "scroll" | "scrol" | "scrollen" | "scrolling" => verb = true,
            "naar" => naar = true,
            "ga" | "bit" | "little" | "beetje" | "wat" | "some" => {}
            "down" | "downward" | "downwards" | "omlaag" | "beneden" if dir >= 0 => dir = 1,
            "up" | "upward" | "upwards" | "omhoog" | "boven" if dir <= 0 => dir = -1,
            "lot" | "more" | "much" | "far" | "further" | "way" | "veel" | "flink" | "stuk" | "verder" => far = true,
            _ => return None,
        }
    }
    (dir != 0 && (verb || naar)).then_some(dir * if far { 1200 } else { 400 })
}

/// What to type: the words after the verb as said, their case and
/// punctuation kept, without the full stop that ends the sentence or
/// quotes around it all. None for nothing, or for two commands ("type
/// hello and press enter").
fn typed(said: &str) -> Option<String> {
    let verbs: Vec<&str> = VERBS.iter().filter(|(p, v)| *v == Verb::Type && !p.contains(' ')).map(|(p, _)| *p).collect();
    let (verb, text) = said_after(said, &verbs)?;
    let w = words(&text);
    let two = w.windows(2).any(|p| AND.contains(&p[0].as_str()) && COMMANDS.contains(&p[1].as_str()));
    // "Write a short paragraph thanking Ben" asks for words, and doesn't
    // say them.
    let composed = matches!(verb, "write" | "schrijf") && ARTICLES.contains(&w.first().map_or("", String::as_str)) && w.iter().take(5).any(|x| COMPOSED.contains(&x.as_str()));
    // "Type in the search field …" names a place as well: the model's.
    let into = w.first().is_some_and(|x| x.as_str() == "in" || x.as_str() == "into");
    (!text.is_empty() && !two && !into && !composed).then_some(text)
}

/// The words said after one of `phrases` that opens what was said (after
/// any words that only make it polite), as said: their case and
/// punctuation kept, without the full stop that ends the sentence or
/// quotes around them all. Also which phrase it was.
fn said_after<'p>(said: &str, phrases: &[&'p str]) -> Option<(&'p str, String)> {
    let mut end = 0;
    let spans: Vec<(Vec<String>, usize)> = said
        .split_inclusive(char::is_whitespace)
        .map(|p| {
            end += p.len();
            (words(p), end)
        })
        .collect();
    let mut i = 0;
    while let Some((w, _)) = spans.get(i) {
        if spans.get(i + 1).is_some_and(|(n, _)| w.len() == 1 && n.len() == 1 && FILLER2.contains(&(w[0].as_str(), n[0].as_str()))) {
            i += 2;
        } else if w.iter().all(|x| FILLER.contains(&x.as_str()) || OPENERS.contains(&x.as_str())) {
            i += 1;
        } else {
            break;
        }
    }
    // The longest phrase first: "search for" before "search".
    let mut phrases = phrases.to_vec();
    phrases.sort_by_key(|p| std::cmp::Reverse(p.split(' ').count()));
    let (phrase, last) = phrases.iter().find_map(|p| {
        let n = p.split(' ').count();
        let fits = p.split(' ').enumerate().all(|(j, w)| spans.get(i + j).is_some_and(|(s, _)| s.len() == 1 && s[0] == w));
        fits.then(|| (*p, spans[i + n - 1].1))
    })?;
    let mut text = said[last..].trim().trim_start_matches([':', ',']).trim();
    if let Some(t) = text.strip_suffix(['.', '?']).filter(|t| !t.ends_with('.')) {
        text = t.trim_end();
    }
    for (open, close) in [('"', '"'), ('“', '”'), ('„', '”'), ('\'', '\''), ('‘', '’')] {
        if let Some(t) = text.strip_prefix(open).and_then(|t| t.strip_suffix(close)) {
            text = t.trim();
            break;
        }
    }
    Some((phrase, text.to_owned()))
}

/// A key and its modifiers as said ("command S", "control shift T", "the
/// enter key"), in olo-screen's chord syntax: `Cmd+S`, `Enter`.
fn chord(said: &[String]) -> Option<String> {
    let mut w: Vec<&str> = said.iter().flat_map(|w| w.split('+')).filter(|w| !w.is_empty()).collect();
    if w.first().is_some_and(|x| ["the", "de", "het"].contains(x)) {
        w.remove(0);
    }
    if w.last().is_some_and(|x| ["key", "toets", "knop", "button"].contains(x)) {
        w.pop();
    }
    let mods: Vec<&str> = w.iter().map_while(|x| modifier(x)).collect();
    let rest = w[mods.len()..].join(" ");
    let key = match KEYS.iter().find(|(_, names)| names.contains(&rest.as_str())) {
        Some((key, _)) => (*key).to_owned(),
        None => {
            let f = rest.strip_prefix('f').and_then(|n| n.trim().parse::<u8>().ok()).filter(|n| (1..=12).contains(n));
            let one: &str = match digit(&rest) {
                Some(d) => d,
                None => &rest,
            };
            match f {
                Some(n) => format!("F{n}"),
                // A letter or a digit only with a modifier: "command S".
                None if !mods.is_empty() && one.chars().count() == 1 && one.chars().all(|c| c.is_ascii_alphanumeric()) => one.to_uppercase(),
                None => return None,
            }
        }
    };
    let mut chord: Vec<String> = Vec::new();
    for m in mods {
        if !chord.iter().any(|c| c.as_str() == m) {
            chord.push(m.to_owned());
        }
    }
    chord.push(key);
    Some(chord.join("+"))
}

fn modifier(w: &str) -> Option<&'static str> {
    Some(match w {
        "command" | "cmd" | "super" | "windows" | "win" | "meta" | "commando" => "Cmd",
        "control" | "ctrl" | "controle" => "Ctrl",
        "shift" => "Shift",
        "alt" | "option" | "opt" => "Alt",
        _ => return None,
    })
}

/// "Close" said alone: the app's own Close command, which asks about work
/// not saved, else the window's close box. (A window with a menu open
/// isn't the focused one to `olo-screen`, so it is named.)
fn close_focused(ctx: &Context, cands: &mut Vec<Cand>) {
    let close = ctx.menus.entries.iter().find(|e| e.command == "close" || ["close", "sluit", "sluiten"].contains(&key(&e.label).as_str()));
    let (action, why, enabled) = match close {
        Some(e) => (Action::Invoke { command: e.command.clone(), window: None }, format!("menu {}", place(e)), e.enabled),
        None => (Action::Close { window: ctx.focused_window().filter(|w| !w.popups.is_empty()).map(|w| w.id) }, "the focused window".to_owned(), true),
    };
    cands.push(Cand { action, why, enabled, score: 1.0, fuzzy: false, name: String::new(), behind: false });
}

/// The focused app's menu commands, then Chrome's keys where it is in
/// front (it has no menus to read).
fn commands(ctx: &Context) -> Vec<Thing> {
    let mut things: Vec<Thing> = ctx.menus.entries.iter().filter_map(command).collect();
    for k in ctx.key_commands() {
        let label = key(k.label);
        let kinds = kinds_for(&label);
        let mut names = vec![(label, 1.0)];
        names.extend(k.also.iter().map(|a| (key(a), 0.96)));
        things.push(Thing { names, kinds, action: Action::Key { chords: vec![k.keys.to_owned()] }, why: format!("keys {} ({})", k.keys, k.label), enabled: true, behind: false });
    }
    things
}

/// The menu command `e`, by its names.
fn command(e: &MenuEntry) -> Option<Thing> {
    let label = key(&e.label);
    if label.is_empty() {
        return None;
    }
    // A place in the Go menu is gone to, never done to something:
    // "trash it" with a file selected isn't Go ▸ Trash.
    let goes = e.path.first().is_some_and(|m| crate::guard::GO.contains(&m.as_str())) || e.command.starts_with("go-");
    // In English too, which the sayings go by, where Olo is in another
    // language.
    let english = tongue::in_english(&label);
    let kinds = if goes { &[] } else { english.iter().map(|l| kinds_for(l)).find(|k| *k != IT).unwrap_or(IT) };
    // Also with the menus it is under, nearest first: "export PDF"
    // for File ▸ Export ▸ PDF….
    let mut names: Vec<(String, f32)> = (0..e.path.len()).rev().map(|i| (format!("{} {label}", key(&e.path[i..].join(" "))), 1.0)).collect();
    if english.len() > 1 {
        for i in 0..e.path.len() {
            let under = e.path[i..].iter().map(|m| tongue::in_english(&key(m)).pop().unwrap_or_default()).collect::<Vec<_>>().join(" ");
            names.extend(english[1..].iter().map(|l| (format!("{under} {l}"), ELSEWHERE)));
        }
        // (“Exportieren ▸ PDF …”: only the menu's name is another.)
    } else if let Some(m) = e.path.last() {
        names.extend(tongue::in_english(&key(m)).into_iter().skip(1).map(|m| (format!("{m} {label}"), ELSEWHERE)));
    }
    names.extend(elsewhere(&label));
    names.push((label, 1.0));
    Some(Thing { names, kinds, action: Action::Invoke { command: e.command.clone(), window: None }, why: format!("menu {}", place(e)), enabled: e.enabled, behind: false })
}

/// The menus inside the focused app's menus (File ▸ Export), as entries of
/// their own: they are only in their commands' paths. Nothing chooses one, so
/// `command` is only what it is found by; it can be opened, so it is on.
fn submenus(ctx: &Context) -> Vec<MenuEntry> {
    let mut found: Vec<MenuEntry> = Vec::new();
    for e in &ctx.menus.entries {
        for n in 2..=e.path.len() {
            let command = e.path[..n].join(" ▸ ");
            if found.iter().all(|f| f.command != command) {
                found.push(MenuEntry { path: e.path[..n - 1].to_vec(), label: e.path[n - 1].clone(), command, keys: None, enabled: true, checked: false });
            }
        }
    }
    found
}

/// How sure a match is of a label's name in another language than the
/// screen's.
const ELSEWHERE: f32 = 0.97;

/// What `name` is called in the languages the person speaks, and in English
/// where Olo is in another language.
fn elsewhere(name: &str) -> impl Iterator<Item = (String, f32)> {
    tongue::also_called(name).into_iter().map(|n| (n, ELSEWHERE))
}

/// The kind words a command's name may be said with, by its verb.
fn kinds_for(label: &str) -> &'static [&'static str] {
    let verb = label.split(' ').next().unwrap_or_default();
    VERB_KINDS.iter().find(|(verbs, _)| verbs.contains(&verb)).map_or(IT, |(_, k)| *k)
}

/// The labels of the menu commands one can choose now: a button of the
/// same name does the same, and the command is the surer way to do it.
fn labels(ctx: &Context) -> Vec<String> {
    ctx.menus.entries.iter().filter(|e| e.enabled).map(|e| key(&e.label)).collect()
}

/// The focused window's widgets that `pick` takes, as clicks in that
/// window, but none named as in `skip`. They are the window's widgets as
/// [`crate::screen::WindowTree::widgets`] folds them, and each is found as
/// `olo-screen` counts: by its index in the whole window, shown or not, so
/// a name the person sees once is never taken for one that is first
/// somewhere out of sight.
fn widget_things(ctx: &Context, pick: Pick, double: Double, skip: &[String]) -> Vec<Thing> {
    let Some(tree) = &ctx.focused else { return Vec::new() };
    // A menu bar's menus, which Qt gives as MenuItems: "the Edit menu".
    let bars: HashSet<u64> = tree.nodes.iter().filter(|n| n.role == "MenuBar").map(|n| n.id).collect();
    let all = tree.widgets();
    // With a dialog or a menu in front, what is behind it on its page or
    // in its window (not Chrome's tabs, which are Chrome's own).
    let fronted = all.iter().any(|w| w.front);
    let mut things = Vec::new();
    for w in all {
        let n = w.node;
        let Some(name) = n.named() else { continue };
        let behind = fronted && !w.front && n.command.is_none();
        let role = n.role.as_str();
        // A radio button that is on does nothing when clicked: "Search."
        // beside a search field means the search, not its mode.
        if matches!(role, "RadioButton" | "MenuItemRadio") && (n.checked == Some(true) || n.selected == Some(true)) {
            continue;
        }
        let menu = role == "MenuBarItem" || (role == "MenuItem" && n.parent.is_some_and(|p| bars.contains(&p)));
        let fit = match pick {
            Pick::Buttons if BUTTONS.contains(&role) => 1.0,
            Pick::Press if BUTTONS.contains(&role) || role == "Cell" => 1.0,
            Pick::Click if BUTTONS.contains(&role) || ITEMS.contains(&role) || OTHERS.contains(&role) => 1.0,
            Pick::Click if n.clickable && role != "Window" => 0.92,
            Pick::Open if menu || ITEMS.contains(&role) || OPENED.contains(&role) => 1.0,
            Pick::Tabs if role == "Tab" => 1.0,
            _ => continue,
        };
        let k = key(&name);
        if skip.contains(&k) {
            continue;
        }
        // A name of symbols has no words ("=", "."): itself, then.
        let k = if k.is_empty() { name.trim().to_lowercase() } else { k };
        // A menu is opened by its name with "menu" ("open the Edit menu"):
        // "open file" is File ▸ Open, not the File menu.
        let mut names = if pick == Pick::Open && menu { vec![(format!("{k} menu"), fit)] } else { vec![(k.clone(), fit)] };
        // (Its own name stays the first.)
        if k.chars().count() > 1 {
            let menu = if pick == Pick::Open && menu { " menu" } else { "" };
            names.extend(elsewhere(&k).map(|(n, f)| (format!("{n}{menu}"), fit * f)));
        }
        if let Some(s) = stem(&name) {
            names.push((key(s), fit * 0.94));
        }
        let kinds = if menu { &["menu"] } else { ROLE_KINDS.iter().find(|(roles, _)| roles.contains(&role)).map_or(BUTTON_KINDS, |(_, k)| *k) };
        let double = match double {
            Double::Yes => true,
            Double::Items => ITEMS.contains(&role) && !w.on_page,
            Double::No => false,
        };
        things.push(Thing { names, kinds, action: Action::Click { target: w.target(tree.window), double }, why: format!("{} “{name}”", role_words(role)), enabled: n.enabled, behind });
    }
    things
}

/// The windows, each as `act` on it.
fn window_things(ctx: &Context, act: impl Fn(&Window) -> Action) -> Vec<Thing> {
    ctx.windows.iter().map(|w| Thing { names: window_names(w, &ctx.apps), kinds: WINDOW_KINDS, action: act(w), why: format!("window “{}”", w.title), enabled: true, behind: false }).collect()
}

/// The one window with this very name.
fn window_called<'c>(name: &[String], ctx: &'c Context) -> Option<&'c Window> {
    let mut all = Vec::new();
    find(&readings(name), &window_things(ctx, |w| Action::Focus { window: w.id }), &mut all);
    all.retain(|c| !c.fuzzy);
    let Action::Focus { window } = choose(all, None)?.action else { return None };
    ctx.windows.iter().find(|w| w.id == window)
}

/// The apps with no window, as started.
fn app_things(ctx: &Context) -> Vec<Thing> {
    ctx.apps
        .iter()
        .filter(|a| !ctx.windows.iter().any(|w| same_app(w, a, &ctx.apps)))
        .map(|a| Thing { names: app_names(a, &ctx.apps), kinds: WINDOW_KINDS, action: Action::Run { program: a.program.clone() }, why: format!("app {}", a.name), enabled: true, behind: false })
        .collect()
}

/// The other names of Olo's program `bin`, in every language spoken.
fn aliases(bin: &str) -> impl Iterator<Item = (String, f32)> + '_ {
    let all = ALIASES.iter().filter(move |(p, _)| *p == bin).flat_map(|(_, a)| a.iter().copied());
    all.flat_map(|a| std::iter::once(a.to_owned()).chain(tongue::words_for(a))).map(|a| (a, 0.94))
}

/// A window by its title, by its app's id ("styled-edit") and by its app.
/// Quick Add's goes by Tickbox's id, and isn't what “Tickbox” means.
fn window_names(w: &Window, apps: &[App]) -> Vec<(String, f32)> {
    let mut names = vec![(key(&w.title), 1.0)];
    if let Some(s) = stem(&w.title) {
        names.push((key(s), 0.94));
    }
    if !apps.iter().any(|a| says(w, a) == 3 && same_program(w, a)) {
        names.push((key(w.app_id.rsplit('.').next().unwrap_or(&w.app_id)), 1.0));
    }
    let bin = w.app_id.replace('.', "-");
    names.extend(aliases(&bin));
    for a in apps.iter().filter(|a| same_app(w, a, apps)) {
        names.extend(app_names(a, apps));
        names.retain(|(n, _)| !a.not.contains(n));
    }
    names
}

/// Which of `apps` is called exactly `name`.
pub(crate) fn app_called(apps: &[App], name: &str) -> Option<usize> {
    let name = key(name);
    apps.iter().position(|a| key(&a.name) == name).or_else(|| apps.iter().position(|a| app_names(a, apps).iter().any(|(n, _)| *n == name)))
}

/// `name`, and what else people say for the same kind of app: “email” is “e
/// mail” too, and with an app's own name go the words for what it does.
pub(crate) fn same_kind(apps: &[App], name: &str) -> Vec<String> {
    let name = key(name);
    let own = |bin: &str| apps.iter().any(|a| a.bin() == bin && key(&a.name) == name);
    let mut all: Vec<String> = ALIASES.iter().filter(|(bin, others)| others.contains(&name.as_str()) || own(bin)).flat_map(|(_, others)| others.iter().map(|o| (*o).to_owned())).collect();
    if !all.contains(&name) {
        all.push(name);
    }
    all
}

/// An app by its name, its program's ("olo-deskcalc" is "deskcalc"), its
/// name without "Olo", and what people call it. Of several that start one
/// program, its name is only that of the one it starts by itself: “tickbox”
/// is Tickbox and not its Quick Add.
fn app_names(a: &App, apps: &[App]) -> Vec<(String, f32)> {
    let name = key(&a.name);
    let bin = a.bin();
    let mut names = Vec::new();
    if a.program.len() == 1 || !apps.iter().any(|b| b.bin() == bin && b.program != a.program) {
        names.push((key(bin.strip_prefix("olo-").unwrap_or(bin)), 0.96));
    }
    // “Quick Add”, of Tickbox Quick Add beside Tickbox.
    names.extend(apps.iter().filter(|b| b.bin() == bin && b.program != a.program).filter_map(|b| name.strip_prefix(&key(&b.name))?.strip_prefix(' ')).map(|rest| (rest.to_owned(), 0.9)));
    if let Some(short) = name.strip_prefix("olo ") {
        names.push((short.to_owned(), 0.96));
    }
    names.extend(aliases(bin));
    names.extend(elsewhere(&name));
    // Not the word for one of Olo's own: “rekenmachine” stays DeskCalc
    // where GNOME's Calculator, which goes by that in Dutch, is here too.
    let olos = |n: &str| ALIASES.iter().any(|(_, a)| a.contains(&n) || tongue::word(n).any(|w| a.contains(&w)));
    names.extend(a.theirs.iter().map(|n| (key(n), ELSEWHERE)).filter(|(n, _)| !n.is_empty() && *n != name && !olos(n)));
    names.push((name, 1.0));
    names.retain(|(n, _)| !a.not.contains(n));
    names.extend(a.also.iter().map(|n| (n.clone(), 0.97)));
    names
}

/// Whether window `w` is app `a`'s: Olo's `olo.styled-edit` is
/// `olo-styled-edit`; another's app id is its program or names it, or
/// names the desktop entry that starts it (GNOME Calculator's windows go
/// by `org.gnome.Calculator`, Olo's Chrome's by `google-chrome`). Where
/// several of `apps` start that program, it is the one that it says most
/// surely.
pub(crate) fn same_app(w: &Window, a: &App, apps: &[App]) -> bool {
    same_program(w, a) && !apps.iter().any(|b| b.program != a.program && says(w, b) > says(w, a) && same_program(w, b))
}

/// How surely `w` says that it is `a`'s: its title has the name of what was
/// started in another way than usual (Quick Add), it goes by the desktop
/// entry, or `a` is the program without more.
fn says(w: &Window, a: &App) -> u8 {
    let (title, name) = (key(&w.title), key(&a.name));
    let titled = !title.is_empty() && (name == title || name.ends_with(&format!(" {title}")));
    match a.program.len() {
        2.. if titled => 3,
        _ if a.id.eq_ignore_ascii_case(&w.app_id) => 2,
        1 => 1,
        _ => 0,
    }
}

fn same_program(w: &Window, a: &App) -> bool {
    let id = w.app_id.to_lowercase();
    let bin = a.bin().to_lowercase();
    if bin.is_empty() {
        return false;
    }
    bin == id.replace('.', "-")
        || bin == id
        || id.rsplit('.').next() == Some(bin.as_str())
        || a.program.iter().any(|p| p.eq_ignore_ascii_case(&w.app_id))
        || crate::apps::program_of(&w.app_id).is_some_and(|p| p.to_lowercase() == bin)
}

/// A menu command's place: `File ▸ Export ▸ PDF…`.
pub(crate) fn place(e: &MenuEntry) -> String {
    e.path.iter().chain([&e.label]).map(String::as_str).collect::<Vec<_>>().join(" ▸ ")
}

/// What was said, or a name, as compared: lower case words without
/// punctuation ("Don’t" is "dont", "&" is "and"), with a calculator's
/// symbols kept.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\'' | '‘' | '’' | 'ʼ' => {}
            '&' => s.push_str(" and "),
            c if c.is_alphanumeric() || "+#×÷−=⌫%".contains(c) => s.extend(c.to_lowercase()),
            _ => s.push(' '),
        }
    }
    s.split_whitespace().map(str::to_owned).collect()
}

/// `w` without the words that only make it polite, and without articles
/// too when `articles`.
pub(crate) fn strip(w: &[String], articles: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if i + 1 < w.len() && FILLER2.contains(&(w[i].as_str(), w[i + 1].as_str())) {
            i += 2;
            continue;
        }
        let x = w[i].as_str();
        if !FILLER.contains(&x) && !(articles && ARTICLES.contains(&x)) {
            out.push(w[i].clone());
        }
        i += 1;
    }
    out
}

/// A name as it is compared with what was said.
pub(crate) fn key(name: &str) -> String {
    strip(&words(name), true).join(" ")
}

/// A file name without its extension: "Quarterly report" for "Quarterly
/// report.txt".
pub(crate) fn stem(name: &str) -> Option<&str> {
    let (stem, ext) = name.trim().rsplit_once('.')?;
    (!stem.trim().is_empty() && (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric())).then_some(stem)
}

/// "ListItem" as "list item".
fn role_words(role: &str) -> String {
    let mut s = String::new();
    for c in role.chars() {
        if c.is_uppercase() && !s.is_empty() {
            s.push(' ');
        }
        s.extend(c.to_lowercase());
    }
    s
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::apps::OLO_APPS;
    use crate::screen::Target;

    /// The screen in the fixtures, with `app`'s window focused, and Olo's
    /// apps to start.
    pub(crate) fn screen(app: &str) -> Context {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        Context::from_files(&dir.join("windows-all.json"), &dir.join(format!("tree-{app}.json")), &dir.join(format!("menus-{app}.json")), olo_apps()).unwrap()
    }

    /// A screen saved from an Agent Screen as `{name}-windows.json`,
    /// `-tree.json` and `-menus.json`, with Olo's apps to start.
    pub(crate) fn saved(name: &str) -> Context {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let file = |part: &str| dir.join(format!("{name}-{part}.json"));
        Context::from_files(&file("windows"), &file("tree"), &file("menus"), olo_apps()).unwrap()
    }

    fn olo_apps() -> Vec<App> {
        OLO_APPS.iter().map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()], ..Default::default() }).collect()
    }

    fn hide(window: u64) -> Option<Action> {
        Some(Action::Hide { window: Some(window) })
    }

    fn invoke(command: &str) -> Option<Action> {
        Some(Action::Invoke { command: command.into(), window: None })
    }

    fn click(role: &str, name: &str, window: u64, double: bool) -> Option<Action> {
        Some(Action::Click { target: Target { role: Some(role.into()), name: name.into(), index: None, window: Some(window) }, double })
    }

    fn press(chord: &str) -> Option<Action> {
        Some(Action::Key { chords: vec![chord.into()] })
    }

    /// A Chrome tab, switched to by its command: `olo-screen` takes that
    /// click only without the window.
    fn tab(name: &str) -> Option<Action> {
        Some(Action::Click { target: Target { role: Some("Tab".into()), name: name.into(), index: None, window: None }, double: false })
    }

    /// Says each line with `app`'s window focused, and checks what the
    /// fast path does (None: it leaves it to the model).
    fn check(app: &str, cases: &[(&str, Option<Action>)]) {
        check_on(app, &screen(app), cases);
    }

    fn check_on(app: &str, ctx: &Context, cases: &[(&str, Option<Action>)]) {
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(said, want)| {
                let got = plan(said, ctx).map(|p| p.action);
                (got != *want).then(|| format!("{said:?}: {got:?}, not {want:?}"))
            })
            .collect();
        assert!(wrong.is_empty(), "{app}:\n{}", wrong.join("\n"));
    }

    #[test]
    fn styled_edit() {
        check(
            "styled-edit",
            &[
                ("Save.", invoke("save")),
                ("Save the file.", invoke("save")),
                ("Export to PDF.", invoke("export:pdf")),
                ("Can you print this document?", invoke("print")),
                // Off now: never something else in its place.
                ("Undo.", None),
                ("Clear.", None),
                ("Close.", invoke("close")),
                ("Open Tracker.", Some(Action::Focus { window: 5 })),
                ("Open Mail.", Some(Action::Run { program: vec!["olo-mail".into()] })),
                ("Switch to the calculator.", Some(Action::Focus { window: 3 })),
                ("Ga naar Terminal.", Some(Action::Focus { window: 4 })),
                ("Close DeskCalc.", Some(Action::Close { window: Some(3) })),
                ("Hide DeskCalc.", hide(3)),
                ("Hide it.", hide(1)),
                ("Hide the window.", hide(1)),
                ("Can you hide this window?", hide(1)),
                ("Minimize.", hide(1)),
                ("Minimise this window.", hide(1)),
                ("Verberg het venster.", hide(1)),
                ("Verberg dit.", hide(1)),
                ("Minimaliseer DeskCalc.", hide(3)),
                ("Kun je dit venster minimaliseren?", hide(1)),
                ("Hide everything.", None),
                ("Hide the second paragraph.", None),
                ("Minimize the lights.", None),
                ("Type hello world.", Some(Action::Type { text: "hello world".into() })),
                ("Typ “Hallo, wereld!”", Some(Action::Type { text: "Hallo, wereld!".into() })),
                // No tabs here, and New makes a document, not a tab.
                ("New tab.", None),
                ("Press command S.", press("Cmd+S")),
                ("Press control shift T.", press("Ctrl+Shift+T")),
                ("Scroll down a lot.", Some(Action::Scroll { dy: 1200 })),
                ("Naar boven scrollen.", Some(Action::Scroll { dy: -400 })),
                ("What's the weather like?", None),
                ("Type hello and press enter.", None),
            ],
        );
    }

    #[test]
    fn tracker() {
        check(
            "tracker",
            &[
                ("Click refresh.", click("Button", "Refresh", 5, false)),
                ("Klik op Refresh", click("Button", "Refresh", 5, false)),
                ("Refresh.", invoke("reload")),
                ("Show hidden files.", invoke("hidden")),
                ("Go to Documents.", invoke("go-place:/home/person/Documents")),
                ("Open quarterly report.", click("ListItem", "Quarterly report.txt", 5, true)),
                ("Open Styled Edit.", Some(Action::Focus { window: 1 })),
                ("Press up.", click("Button", "Up", 5, false)),
                ("Sluit het venster.", invoke("close")),
                // Nothing is selected and there is nowhere to go back to.
                ("Move to trash.", None),
                // A place in the Go menu is gone to, not done to a file.
                ("Trash it.", None),
                ("Go back.", None),
                ("Click the button.", None),
                ("Open the report and print it.", None),
            ],
        );
    }

    #[test]
    fn deskcalc() {
        check(
            "deskcalc",
            &[
                ("Press seven.", click("Button", "7", 3, false)),
                ("Druk op zeven.", click("Button", "7", 3, false)),
                ("Times.", click("Button", "×", 3, false)),
                ("Equals!", click("Button", "=", 3, false)),
                ("Clear.", click("Button", "C", 3, false)),
                ("Press enter.", press("Enter")),
                ("Seven plus three.", None),
            ],
        );
    }

    #[test]
    fn terminal() {
        check(
            "terminal",
            &[
                ("New tab.", invoke("new-tab")),
                ("Click new tab.", click("Button", "New Tab", 4, false)),
                ("Bigger text.", invoke("bigger")),
                // Close Window is off with one tab; Close does it.
                ("Close window.", invoke("close")),
                // “Tabs” is the menu's title, only like the key's name.
                ("Press tab.", press("Tab")),
                ("Click tab.", None),
                ("Copy.", None),
            ],
        );
    }

    /// The commands of Floris's test on 30 December 2026 that the fast path
    /// left to the model, as said and as the speech model wrote them.
    #[test]
    fn everyday_dutch_and_english() {
        let mut ctx = screen("styled-edit");
        let app = |bin: &str| Some(Action::Run { program: vec![bin.into()] });
        let said: &[(&str, Option<Action>)] = &[
            ("Sla het bestand op.", invoke("save")),
            ("slaat bestand op.", invoke("save")),
            ("Selecteer alles.", invoke("select-all")),
            ("Ga naar het einde van de tekst.", press("Cmd+Down")),
            ("Go to the top.", press("Cmd+Up")),
            ("Zoek en vervang.", invoke("replace")),
            ("Open meal.", app("olo-mail")),
            // Two words sound like nothing, nor does a word like no app's.
                ("Open another file.", None),
                ("Open een ander bestand.", None),
                ("Open a new file.", invoke("new")),
                ("Maak nog een document.", invoke("new")),
            ("Open meal plan.", None),
            ("Open mouth.", None),
            // Only opened, never closed, by a sound.
            ("Close meal.", None),
            // Two actions, or none.
            ("Sla het bestand op en sluit het.", None),
            ("Ik heb het bestand al opgeslagen.", None),
            ("Doe het raam dicht.", None),
            // Said to someone in the room as well as not.
            ("I want to close the window.", None),
            ("I want to print this.", invoke("print")),
            ("Vet!", None),
            ("Write a short poem about snow.", None),
            ("Kopieer het bestand.", None),
        ];
        check_on("styled-edit", &ctx, said);
        // With nothing selected, what is to be bold is the model's to say.
        let bold = ["Make this bold.", "Make this bolt.", "Maak dit vet.", "maakt het vet.", "Kun je dit vet maken?"];
        check_on("nothing selected", &ctx, &bold.map(|b| (b, None)));
        let set = |ctx: &mut Context, command: &str, checked: bool| {
            let e = ctx.menus.entries.iter_mut().find(|e| e.command == command).unwrap();
            (e.enabled, e.checked) = (true, checked);
        };
        set(&mut ctx, "copy", false);
        check_on("some text selected", &ctx, &bold.map(|b| (b, invoke("bold"))));
        // What is bold already would lose it.
        set(&mut ctx, "bold", true);
        check_on("bold text selected", &ctx, &bold.map(|b| (b, None)));
        // A switch only goes the way that was said.
        set(&mut ctx, "wrap", true);
        check_on("lines wrapped", &ctx, &[("Zet regelafbreking uit.", invoke("wrap")), ("Zet regelafbreking aan.", None)]);
    }

    /// In a list the end is a key of its own, “Open terminal” is Terminal,
    /// and a terminal has no end to go to.
    #[test]
    fn everyday_in_other_apps() {
        check("tracker", &[
            ("Ga naar het einde.", press("End")),
            ("Scroll helemaal naar boven.", press("Home")),
            ("Open terminal.", Some(Action::Focus { window: 4 })),
            ("Open hier een terminal.", invoke("terminal")),
            ("Nieuwe map maken.", invoke("new-folder")),
            ("Take pictures.", None),
            ("Put it on the list.", None),
        ]);
        // A Dutch way to say it is asked about like the command's name.
        let mut ctx = screen("tracker");
        ctx.menus.entries.iter_mut().find(|e| e.command == "trash").unwrap().enabled = true;
        for said in ["Move to trash.", "Gooi dit weg.", "Verwijder dit bestand.", "Naar de prullenbak ermee."] {
            let plan = plan(said, &ctx).unwrap_or_else(|| panic!("{said:?}"));
            assert_eq!(Some(plan.action.clone()), invoke("trash"), "{said:?}");
            assert!(crate::guard::risky(&plan.action, &ctx).is_some(), "{said:?}");
        }
        check("terminal", &[("Ga naar het einde.", None), ("Open a new tab.", invoke("new-tab")), ("Sluit het tabblad.", invoke("close"))]);
    }

    /// Wikipedia's BeOS article in Olo's Chrome: links inside list items
    /// of the same name, Chrome's commands as Olo's keys (a Mac's: ⌘[ goes
    /// back), a page that takes no typing, and "Close." for the tab.
    #[test]
    fn web_page() {
        check_on(
            "Wikipedia",
            &saved("web-wikipedia"),
            &[
                ("Click Talk.", click("Link", "Talk", 1, false)),
                ("Click View history.", click("Link", "View history", 1, false)),
                ("Go back.", press("Cmd+[")),
                ("Reload the page.", press("Cmd+R")),
                ("Close.", press("Cmd+W")),
                // Nothing has the focus: the letters would go to the page.
                ("Type hello.", None),
                // Two links of that name show.
                ("Click Be Inc.", None),
            ],
        );
    }

    /// The same page with its Languages dialog open, and four tabs: Esc
    /// for the dialog, tabs by part of their titles, the open Chrome for
    /// "Open Chrome", and a search in the one search field.
    #[test]
    fn web_dialog_and_tabs() {
        let ctx = saved("web-wikipedia-languages");
        check_on(
            "the Languages dialog",
            &ctx,
            &[
                ("Close.", press("Esc")),
                ("Close the dialog.", press("Esc")),
                ("Click Español.", click("Link", "Español", 1, false)),
                ("Type Dutch.", Some(Action::Type { text: "Dutch".into() })),
                ("Switch to the Hacker News tab.", tab("Hacker News")),
                ("Go to the DuckDuckGo tab.", tab("rust programming language at DuckDuckGo")),
                ("Open Chrome.", Some(Action::Focus { window: 1 })),
            ],
        );
        let field = Target { role: Some("ComboBox".into()), name: "Search languages".into(), index: None, window: Some(1) };
        let plan = plan("Search for Nederlands.", &ctx).map(|p| p.actions().cloned().collect::<Vec<_>>());
        assert_eq!(plan, Some(vec![Action::Set { target: field, text: "Nederlands".into() }, Action::Key { chords: vec!["Enter".into()] }]));
    }

    /// GNOME Calculator (GTK 4), whose buttons hold toggles of the same
    /// name, and KWrite (Qt 6), with its status bar's menu buttons and a
    /// menu bar of MenuItems.
    #[test]
    fn gtk_and_qt_apps() {
        check_on(
            "GNOME Calculator",
            &saved("gtk-calculator"),
            &[("Click main menu.", click("ToggleButton", "Main Menu", 2, false)), ("Comma.", click("Button", ",", 2, false)), ("Type 12 times 8.", Some(Action::Type { text: "12 times 8".into() }))],
        );
        check_on(
            "KWrite",
            &saved("qt-kwrite"),
            &[("Click UTF-8.", click("ButtonMenu", "UTF-8", 3, false)), ("Open the Edit menu.", click("MenuItem", "Edit", 3, false)), ("Type hello.", Some(Action::Type { text: "hello".into() }))],
        );
    }

    /// Wikipedia's article scrolled down: the “edit” and “PowerPC” links
    /// in view each have others of their name above, which `olo-screen`
    /// counts, so each goes with its index in the whole page. (With none,
    /// the first on the page was meant, and `olo-screen` refused to scroll
    /// to it.)
    #[test]
    fn counts_what_is_out_of_sight() {
        let link = |name: &str, index| Some(Action::Click { target: Target { role: Some("Link".into()), name: name.into(), index: Some(index), window: Some(1) }, double: false });
        check_on("Wikipedia scrolled", &saved("web-wikipedia-scrolled"), &[("Click edit.", link("edit", 1)), ("Click PowerPC.", link("PowerPC", 3))]);
    }

    /// KWrite with its File menu open: `olo-screen` says no window has the
    /// focus, and the window with the menu is the one spoken to. The
    /// menu's New comes before the toolbar's New behind it.
    #[test]
    fn open_menu() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let windows: Vec<Window> = serde_json::from_str(&std::fs::read_to_string(dir.join("qt-kwrite-menu-windows.json")).unwrap()).unwrap();
        assert!(windows.iter().all(|w| !w.focused));
        assert_eq!(Context::spoken_to(&windows).map(|w| w.id), Some(3));
        check_on("KWrite's File menu", &saved("qt-kwrite-menu"), &[("Click New.", click("MenuItem", "New", 3, false)), ("Save all.", click("MenuItem", "Save All", 3, false))]);
    }

    /// One program with an entry for each way to start it: Tickbox and its
    /// Quick Add (whose window has Tickbox's app id), and what Flatpak
    /// starts. On 30 December 2026 “Open Tickbox” started Quick Add.
    #[test]
    fn apps_that_share_a_program() {
        let app = |name: &str, id: &str, program: &[&str]| App { name: name.into(), id: id.into(), program: program.iter().map(|p| (*p).to_owned()).collect(), ..Default::default() };
        let apps = vec![
            app("Tickbox Quick Add", "me.Tickbox.QuickAdd", &["/opt/bin/tickbox", "--quick"]),
            app("Tickbox", "me.Tickbox", &["/opt/bin/tickbox"]),
            app("Zed", "dev.zed.Zed", &["/usr/bin/flatpak", "run", "--branch=stable", "dev.zed.Zed"]),
            app("Length", "org.x.Length", &["/usr/bin/flatpak", "run", "org.x.Length"]),
        ];
        let run = |i: usize| Some(Action::Run { program: apps[i].program.clone() });
        let window = |id: u64, title: &str, app_id: &str| Window { id, title: title.into(), app_id: app_id.into(), focused: id == 1, ..Default::default() };
        let on = |windows: Vec<Window>| Context { apps: apps.clone(), windows, ..Default::default() };
        let focus = |window| Some(Action::Focus { window });
        check_on("nothing open", &on(vec![]), &[("Open Tickbox.", run(1)), ("Open Tickbox Quick Add.", run(0)), ("Open Quick Add.", run(0)), ("Open Zed.", run(2)), ("Open Length.", run(3))]);
        for title in ["Quick Add", "Tickbox Quick Add"] {
            check_on("Quick Add open", &on(vec![window(1, title, "me.Tickbox")]), &[("Open Tickbox.", run(1)), ("Close Quick Add.", Some(Action::Close { window: Some(1) }))]);
        }
        let mut office = olo_apps();
        office.extend([app("LibreOffice", "startcenter", &["libreoffice"]), app("LibreOffice Calc", "calc", &["libreoffice", "--calc"]), app("LibreOffice Writer", "writer", &["libreoffice", "--writer"])]);
        let start = |p: &[&str]| Some(Action::Run { program: p.iter().map(|p| (*p).to_owned()).collect() });
        check_on(
            "LibreOffice",
            &Context { apps: office, ..Default::default() },
            &[("Open LibreOffice.", start(&["libreoffice"])), ("Open LibreOffice Calc.", start(&["libreoffice", "--calc"])), ("Open Writer.", start(&["libreoffice", "--writer"])), ("Open the calculator.", start(&["olo-deskcalc"]))],
        );
        check_on("Tickbox and Zed open", &on(vec![window(1, "Inbox", "me.Tickbox"), window(2, "main.rs", "dev.zed.Zed")]), &[("Open Tickbox.", focus(1)), ("Open Quick Add.", run(0)), ("Open Zed.", focus(2)), ("Open Length.", run(3))]);
    }

    /// “Where is …” is answered with where it is, for a widget that shows
    /// and for a menu command, and without doing it.
    #[test]
    fn points_at_what_is_asked_for() {
        let edit = screen("styled-edit");
        let words = |said: &str, ctx: &Context| pointed(said, ctx).map(|p| (p.words, p.mark.is_some()));
        for said in ["Where is Save?", "Where can I find Save?", "Show me where Save is.", "Point at Save.", "Waar is Save?", "Waar vind ik Save?", "Laat me zien waar Save zit.", "Wijs Save aan."] {
            assert_eq!(words(said, &edit), Some(("Save is in the File menu.".to_owned(), true)), "{said}");
        }
        assert_eq!(words("Where is the 7?", &screen("deskcalc")), Some(("Here is 7.".to_owned(), true)));
        // A menu inside a menu, which is no command itself.
        for said in ["Where is Export?", "Where is the Export menu?", "Waar zit Export?", "Waar zit Exporteren?", "Show me where Export is."] {
            assert_eq!(words(said, &edit), Some(("Export is in the File menu.".to_owned(), true)), "{said}");
        }
        assert_eq!(words("Where is Export to PDF?", &edit), Some(("PDF is in the File menu, under Export.".to_owned(), true)));
        assert_eq!(words("Where is Add Tab to Group?", &screen("terminal")).map(|w| w.0), Some("Add Tab to Group is in the Tabs menu, under Group.".to_owned()));
        // Not a thing here, or how to do something: the model's to answer.
        for said in ["Where is Amsterdam?", "Where do I turn on dark mode?", "Save.", "Where is it?"] {
            assert_eq!(words(said, &edit), None, "{said}");
        }
        // What is in a list may be what they ask about, unless they point.
        let files = screen("tracker");
        assert_eq!(words("Where is notes.md?", &files), None);
        assert!(words("Point at notes.md.", &files).is_some());
    }

    /// What is said to Mike while a job waits for an answer: to open an app or
    /// go to a window, by a verb. The rest is the answer.
    #[test]
    fn opening_an_app_is_no_answer() {
        let ctx = screen("tracker");
        for said in ["Open StyledEdit.", "Can you open Mail?", "Go to StyledEdit.", "Start de rekenmachine."] {
            assert!(opens(said, &ctx), "{said}");
        }
        for said in ["StyledEdit", "Mail.", "The second one.", "Ready.", "Open the second one.", "Close StyledEdit."] {
            assert!(!opens(said, &ctx), "{said}");
        }
    }

    /// The person's standing instructions say which app a word is for.
    #[test]
    fn opens_the_app_the_instructions_name() {
        let with = |instructions: &str| {
            let mut ctx = screen("tracker");
            ctx.apps.push(App { name: "Thunderbird".into(), program: vec!["thunderbird".into()], ..Default::default() });
            crate::apps::instructed(&mut ctx.apps, instructions);
            ctx
        };
        let opens = |said: &str, ctx: &Context| match plan(said, ctx).map(|p| p.actions().cloned().collect::<Vec<_>>()).as_deref() {
            Some([Action::Run { program }]) => Some(program[0].clone()),
            _ => None,
        };
        assert_eq!(opens("Open email.", &with("")).as_deref(), Some("olo-mail"));
        for told in ["Use Thunderbird for email.", "For email, use Thunderbird", "Be brief. Always use Thunderbird for my email!", "Gebruik Thunderbird voor email.", "Voor email gebruik ik altijd Thunderbird."] {
            let ctx = with(told);
            assert_eq!(opens("Open email.", &ctx).as_deref(), Some("thunderbird"), "{told}");
            assert_eq!(opens("Open my email.", &ctx).as_deref(), Some("thunderbird"), "{told}");
            assert_eq!(opens("Open Mail.", &ctx).as_deref(), Some("olo-mail"), "{told}");
        }
        assert_eq!(opens("Open Mail.", &with("Use Thunderbird for mail")).as_deref(), Some("thunderbird"));
        for told in ["Don't use Thunderbird for email.", "Use Dutch for my email.", "Never use Thunderbird for email"] {
            assert_eq!(opens("Open email.", &with(told)).as_deref(), Some("olo-mail"), "{told}");
        }
    }

    /// An app from elsewhere goes by its name in the languages spoken, but
    /// takes no word that means one of Olo's.
    #[test]
    fn an_app_goes_by_its_names_in_other_languages() {
        let mut ctx = screen("tracker");
        let app = |name: &str, bin: &str, theirs: &[&str]| App { name: name.into(), program: vec![bin.into()], theirs: theirs.iter().map(|n| (*n).into()).collect(), ..Default::default() };
        ctx.apps.extend([app("Calculator", "gnome-calculator", &["Rekenmachine", "Taschenrechner", "計算機"]), app("Disks", "gnome-disks", &["Schijven", "Laufwerke", "ディスク"])]);
        ctx.windows.retain(|w| w.app_id == "olo.tracker");
        let (calc, disks) = (Some(Action::Run { program: vec!["olo-deskcalc".into()] }), Some(Action::Run { program: vec!["gnome-disks".into()] }));
        check_on(
            "tracker",
            &ctx,
            &[
                ("Open de rekenmachine.", calc.clone()),
                ("Öffne den Taschenrechner.", calc.clone()),
                ("計算機を開いて。", calc),
                ("Open Schijven.", disks.clone()),
                ("Öffne Laufwerke.", disks.clone()),
                ("ディスクを開いて。", disks),
            ],
        );
    }

    /// Two words that are one app's name together, as the speech model hears
    /// it (30 December 2026: “Open meal room.”).
    #[test]
    fn two_words_may_sound_like_one_app() {
        let mut ctx = screen("tracker");
        ctx.apps.push(App { name: "Mailroom".into(), program: vec!["mailroom".into()], ..Default::default() });
        let mailroom = Some(Action::Run { program: vec!["mailroom".into()] });
        check_on(
            "tracker",
            &ctx,
            &[
                ("Open meal room.", mailroom.clone()),
                ("Open mail room.", mailroom.clone()),
                ("Open Mailroom.", mailroom),
                ("Open meal.", Some(Action::Run { program: vec!["olo-mail".into()] })),
                ("Open the meal menu.", None),
                ("Open my living room.", None),
                ("Open the door.", None),
                ("Meal room.", None),
            ],
        );
    }

    /// An app that can be put on and off at once, by its desktop entry.
    fn lamp() -> App {
        let does = |name: &str| Does { name: name.into(), program: vec!["desklamp".into(), name.to_lowercase()], ..Does::default() };
        let about = ["Light", "lamp", "brightness", "licht", "Lampe", "lumière", "lampe", "luz", "lámpara", "luce", "lampada", "lâmpada", "灯", "電気", "ライト", "조명", "불"];
        App { name: "Desk Lamp".into(), program: vec!["desklamp".into()], id: "desk.lamp".into(), about: about.map(str::to_owned).into(), does: vec![does("Turn On"), does("Turn Off")], ..App::default() }
    }

    /// What an app can do at once, by its name, a name the person gave it, or
    /// what it says it is for, if nothing on the screen is called that.
    #[test]
    fn does_what_an_app_can_do_at_once() {
        let mut ctx = screen("styled-edit");
        ctx.menus.entries.iter_mut().for_each(|e| e.enabled = true);
        let window = |name: &str| Does { name: name.into(), program: vec!["fox".into(), name.to_lowercase()], ..Does::default() };
        ctx.apps.push(lamp());
        ctx.apps.push(App { name: "Fox".into(), program: vec!["fox".into()], about: vec!["Web Browser".into(), "image".into()], does: vec![window("New Window"), window("New Private Window")], ..App::default() });
        let does = |ctx: &Context, said: &str| match plan(said, ctx)?.action {
            Action::Does { app, what, .. } => Some(format!("{app} ▸ {what}")),
            other => Some(other.describe()),
        };
        for (said, want) in [
            ("Turn off the light.", "Desk Lamp ▸ Turn Off"),
            ("Turn the lights on, please", "Desk Lamp ▸ Turn On"),
            ("Can you switch off the lamp?", "Desk Lamp ▸ Turn Off"),
            ("I want to turn off the light", "Desk Lamp ▸ Turn Off"),
            ("Doe het licht maar weer uit.", "Desk Lamp ▸ Turn Off"),
            ("Lamp aan", "Desk Lamp ▸ Turn On"),
            ("Turn off Desk Lamp", "Desk Lamp ▸ Turn Off"),
            ("Open a new private window in Fox", "Fox ▸ New Private Window"),
            ("Fox new window", "Fox ▸ New Window"),
        ] {
            assert_eq!(does(&ctx, said).as_deref(), Some(want), "{said:?}");
        }
        // What is on the screen comes first, and what an app says it is for
        // doesn't open it.
        assert!(matches!(plan("Turn off wrap", &ctx).map(|p| p.action), None | Some(Action::Invoke { .. })));
        for said in ["Open the light", "Open the image", "Turn off the radio", "Turn off the light in the hall", "Turn off the light and open my mail", "Is the light off?", "The light", "Show the light", "New window"] {
            assert!(!matches!(plan(said, &ctx).map(|p| p.action), Some(Action::Does { .. } | Action::Run { .. })), "{said:?}");
        }
        // Two apps for light: neither is sure, unless it is named, or the
        // person said which.
        ctx.apps.push(App { name: "Shelf Light".into(), program: vec!["shelf".into()], ..lamp() });
        assert_eq!(does(&ctx, "Turn off the light"), None);
        assert_eq!(does(&ctx, "Turn off the shelf light").as_deref(), Some("Shelf Light ▸ Turn Off"));
        let last = ctx.apps.len() - 1;
        crate::apps::goes_by(&mut ctx.apps, last, "light");
        assert_eq!(does(&ctx, "Turn off the light").as_deref(), Some("Shelf Light ▸ Turn Off"));
        // A job that waits for an answer doesn't get it.
        assert!(opens("Turn off the light", &ctx) && !opens("The light", &ctx));
    }

    /// “My regular browser” is the one that is open, else Olo's Chrome, and
    /// the one the person calls so before both.
    #[test]
    fn opens_the_regular_browser() {
        let mut ctx = screen("styled-edit");
        ctx.windows.retain(|w| w.app_id == "olo.styled-edit");
        ctx.apps.push(App { name: "Google Chrome".into(), program: vec!["olo-chrome".into()], ..App::default() });
        ctx.apps.push(App { name: "Fox".into(), program: vec!["fox".into()], about: vec!["Web Browser".into()], ..App::default() });
        let program = |ctx: &Context| match plan("Open my regular browser", ctx)?.action {
            Action::Run { program } => Some(program.join(" ")),
            other => Some(other.describe()),
        };
        assert_eq!(program(&ctx).as_deref(), Some("olo-chrome"));
        ctx.windows.push(Window { id: 90, app_id: "fox".into(), title: "News".into(), ..Window::default() });
        assert_eq!(program(&ctx).as_deref(), Some("switch to window 90"));
        ctx.windows.pop();
        let fox = ctx.apps.len() - 1;
        crate::apps::goes_by(&mut ctx.apps, fox, "browser");
        assert_eq!(program(&ctx).as_deref(), Some("fox"));
        assert!(plan("Open my regular mail", &ctx).is_none() && says_regular_browser("use my usual browser for this") && !says_regular_browser("use the browser"));
    }

    /// The sentences in `tests/said`, with every language on.
    #[test]
    fn what_people_say_in_every_language() {
        let mut wrong = Vec::new();
        for t in tongue::all() {
            let text = std::fs::read_to_string(format!("{}/tests/said/{}.txt", env!("CARGO_MANIFEST_DIR"), t.code)).unwrap();
            let mut ctx = None;
            for line in text.lines() {
                if let Some(app) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                    let mut c = screen(app);
                    c.menus.entries.iter_mut().for_each(|e| e.enabled = true);
                    c.apps.push(lamp());
                    ctx = Some(c);
                    continue;
                }
                let (said, want) = line.rsplit_once(" = ").unwrap();
                let ctx = ctx.as_ref().unwrap();
                let got = plan(said, ctx).map_or("-".to_owned(), |p| match p.action {
                    Action::Invoke { command, .. } => command,
                    Action::Run { program } => format!("open {}", ctx.apps.iter().find(|a| a.program == program).map_or("?", |a| &a.name)),
                    Action::Focus { window } => format!("show {}", ctx.windows.iter().find(|w| w.id == window).map_or("?", |w| if w.app_id == "olo.terminal" { "Terminal" } else { &w.title })),
                    Action::Key { chords } => format!("press {}", chords.join(" ")),
                    Action::Click { target, .. } => format!("click {}", target.name),
                    Action::Type { text } => format!("type {text}"),
                    Action::Does { app, what, .. } => format!("{app} ▸ {what}"),
                    other => format!("{other:?}"),
                });
                if got != want {
                    wrong.push(format!("{} {said}: {got}, not {want}", t.code));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    /// Every way the language files have to say something is English that
    /// does something somewhere: a menu command, a key, a window, or a job's
    /// limits.
    #[test]
    fn the_languages_say_what_english_knows() {
        let screens = ["styled-edit", "tracker", "terminal", "deskcalc"].map(|a| {
            let mut ctx = screen(a);
            ctx.menus.entries.iter_mut().for_each(|e| e.enabled = true);
            ctx
        });
        let mail = {
            let mut ctx = screen("tracker");
            let entry = |label: &str| MenuEntry { path: vec!["Message".into()], label: label.into(), command: label.to_lowercase(), enabled: true, ..Default::default() };
            ctx.menus.entries = ["New Message", "Reply", "Reply to All", "Send", "Archive", "Empty Trash", "Show Sidebar", "Wrap Lines", "Underline"].map(entry).into();
            ctx
        };
        // What can be put on is off in one, and on in the other.
        let on = |on: bool| {
            let mut all: Vec<Context> = screens.iter().chain([&mail]).cloned().collect();
            all.iter_mut().flat_map(|c| &mut c.menus.entries).for_each(|e| e.checked = on);
            all
        };
        let all = [on(false), on(true)].concat();
        let known = |line: &str| all.iter().any(|ctx| plan_in(line, ctx, None, &OnceCell::new()).is_some()) || crate::limits::whole(line).is_some();
        let lost: Vec<&str> = tongue::all()[0].known().into_iter().filter(|e| !e.contains('*') && !known(e)).collect();
        assert!(lost.is_empty(), "{lost:?}");
        for line in ["take 20 minutes for this", "take * hours", "take 10 more minutes", "spend 2 dollars"] {
            assert!(crate::limits::whole(&line.replace('*', "3")).is_some(), "{line}");
        }
    }

}
