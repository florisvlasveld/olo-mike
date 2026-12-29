//! The fast path: what was said, matched against what is on the screen
//! (the focused window's menu commands and widgets, the windows, the apps)
//! with no model at all. A match it is sure of becomes one [`Action`];
//! anything else goes to the model path.
//!
//! What was said is a speech model's transcript, in English or Dutch, with
//! capitals and full stops, and names split or run together ("Styled Edit"
//! for StyledEdit). Being right comes before answering. A question, two
//! commands at once, a name that fits two things about as well, or a
//! command that is off now gives None, and the model path decides.

use crate::screen::{Action, App, Context, MenuEntry, Target, Window};

/// One action the fast path is sure of.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub action: Action,
    /// 0 to 1: how sure.
    pub score: f32,
    /// What it matched, for the person: `menu File ▸ Save`.
    pub why: String,
}

/// How sure a plan must be. A name said as the screen shows it scores 1,
/// the same name with other spaces 0.98. A reading of what was said scores
/// a little less (a number word as its digit, "to" left out of "export to
/// PDF", "file" out of "save the file"), and a name only like what was said
/// (a word misheard) scores as alike as the two are.
pub const SURE: f32 = 0.85;

/// How far the best match must be ahead of one that does something else.
const MARGIN: f32 = 0.08;

/// Words that open a request ("OK, save it"), dropped when more follows.
const OPENERS: &[&str] = &["hey", "hi", "ok", "okay", "oke", "oké", "alright", "so", "well", "um", "uh", "uhm", "er", "erm", "ehm", "euh", "eh", "oh", "nou", "hé"];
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
const ALIASES: &[(&str, &[&str])] = &[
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
/// ("Refresh", "seven").
const BUTTONS: &[&str] = &["Button", "ToggleButton", "DefaultButton", "MenuButton", "PopupButton", "MenuItem", "MenuItemCheckBox", "MenuItemRadio", "CheckBox", "RadioButton", "Switch", "Link"];
/// Things in a list, opened with a double click ("open quarterly report").
const ITEMS: &[&str] = &["ListItem", "Row", "Cell", "TreeItem", "ListBoxOption"];
/// Other widgets a person clicks after a verb ("click File").
const OTHERS: &[&str] = &["Tab", "MenuBarItem", "Clickable", "ComboBox", "TextInput", "SearchInput", "MultilineTextInput"];

/// Which widgets a name may mean: buttons (said alone, or pressed),
/// anything one clicks after a verb, or the things in a list to open.
#[derive(Clone, Copy)]
enum Pick {
    Buttons,
    Click,
    Open,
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
}

/// The action for `said` (a transcript), if the fast path is sure of one.
pub fn plan(said: &str, ctx: &Context) -> Option<Plan> {
    let mut all = words(said);
    while all.len() > 1 && OPENERS.contains(&all[0].as_str()) {
        all.remove(0);
    }
    // A question isn't a command, but "Can you save it?" is one.
    let asks = all.first().is_some_and(|w| w.as_str() == "please") || (all.len() > 1 && FILLER2.contains(&(all[0].as_str(), all[1].as_str())));
    if all.first().is_some_and(|w| QUESTION.contains(&w.as_str())) || (said.trim_end().ends_with('?') && !asks) {
        return None;
    }
    // `soft` keeps the articles a key may need ("command A"); names are
    // compared with `u`.
    let (soft, u) = (strip(&all, false), strip(&all, true));
    if let Some(dy) = scroll(&u) {
        return Some(Plan { action: Action::Scroll { dy }, score: 1.0, why: format!("scroll {}", if dy > 0 { "down" } else { "up" }) });
    }
    let (verb, rest) = split_verb(&u);
    if verb == Some(Verb::Type) {
        return typed(said).map(|text| Plan { action: Action::Type { text }, score: 1.0, why: "text to type".into() });
    }
    let mut cands = Vec::new();
    // The words as a menu command, verb and all: "Select All", "Open in
    // Terminal", "Go to Documents".
    let whole = readings(&u);
    find(&whole, menu_things(ctx), &mut cands);
    // A button said by its name, or a verb that is one's ("Start").
    if verb.is_none() || rest.is_empty() {
        find(&whole, widget_things(ctx, Pick::Buttons, false, &labels(ctx)), &mut cands);
    }
    match verb {
        Some(Verb::Close) => {
            let mut x: Vec<String> = rest.into_iter().filter(|w| !WINDOWISH.contains(&w.as_str())).collect();
            // "Sluit Tracker af."
            if x.last().is_some_and(|w| w.as_str() == "af") {
                x.pop();
            }
            if x.is_empty() {
                close_focused(ctx, &mut cands);
            } else {
                find(&readings(&x), window_things(ctx, |w| Action::Close { window: Some(w.id) }), &mut cands);
            }
        }
        _ if rest.is_empty() => {}
        Some(v @ (Verb::Click | Verb::Double | Verb::Press | Verb::Choose)) => {
            let read = readings(&rest);
            if v == Verb::Choose {
                find(&read, menu_things(ctx), &mut cands);
            }
            // One presses a button or a key, never a menu's title or a tab,
            // and a key said by its name beats a button only like it
            // ("press tab" with a “Tabs” button). A button of that very
            // name beats the key.
            let key = (v == Verb::Press).then(|| chord(&split_verb(&soft).1)).flatten();
            let (pick, skip) = match v {
                Verb::Press => (Pick::Buttons, Vec::new()),
                Verb::Choose => (Pick::Click, labels(ctx)),
                _ => (Pick::Click, Vec::new()),
            };
            let before = cands.len();
            let mut named = Vec::new();
            find(&read, widget_things(ctx, pick, v == Verb::Double, &skip), &mut named);
            cands.extend(named.into_iter().filter(|c| key.is_none() || !c.fuzzy));
            // Nothing of that name to click: the key ("press enter"), else
            // the menu command ("click Save").
            if cands.len() == before && v != Verb::Choose {
                match key {
                    Some(k) => cands.push(Cand { action: Action::Key { chords: vec![k.clone()] }, why: format!("key {k}"), enabled: true, score: 1.0, fuzzy: false, name: String::new() }),
                    None => {
                        find(&read, menu_things(ctx), &mut cands);
                        for c in &mut cands[before..] {
                            c.score *= 0.92;
                        }
                    }
                }
            }
        }
        Some(Verb::Open) => {
            let mut x = rest;
            // "Start Tracker op."
            if x.last().is_some_and(|w| w.as_str() == "op") {
                x.pop();
            }
            let mut things = window_things(ctx, |w| Action::Focus { window: w.id });
            things.extend(app_things(ctx));
            things.extend(widget_things(ctx, Pick::Open, true, &[]));
            find(&readings(&x), things, &mut cands);
        }
        Some(Verb::Switch) => find(&readings(&rest), window_things(ctx, |w| Action::Focus { window: w.id }), &mut cands),
        _ => {}
    }
    let joined = u.iter().find(|w| AND.contains(&w.as_str()));
    let plan = choose(cands, joined.map(String::as_str))?;
    // Two widgets of one kind and name: which was meant isn't known, and
    // olo-screen's index counts ones scrolled out of sight too.
    (!matches!(plan.action, Action::Click { target: Target { index: Some(_), .. }, .. })).then_some(plan)
}

/// The plan, if one candidate stands out: it can be done, nothing that
/// can't was named better, nothing that does something else was named
/// about as well (a name only like what was said never stands against one
/// said as it is), and no second command is joined to it.
fn choose(mut cands: Vec<Cand>, joined: Option<&str>) -> Option<Plan> {
    cands.retain(|c| c.score >= SURE);
    cands.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.enabled.cmp(&a.enabled)).then(a.fuzzy.cmp(&b.fuzzy)));
    let best = cands.iter().find(|c| c.enabled)?;
    if cands.iter().any(|c| !c.enabled && c.score > best.score) {
        return None;
    }
    if cands.iter().any(|c| c.enabled && c.action != best.action && c.score >= best.score - MARGIN && (!c.fuzzy || best.fuzzy)) {
        return None;
    }
    if joined.is_some_and(|j| !best.name.split(' ').any(|w| w == j)) {
        return None;
    }
    Some(Plan { action: best.action.clone(), score: best.score, why: best.why.clone() })
}

/// What `readings` name among `things`, into `out`, a reading at a time:
/// once a reading names something as it is, readings further from what
/// was said aren't tried. A kind word is left out only for a thing of that
/// kind, and not when a name has it with the rest of what was said: with
/// “Save Tab Group…” there, "save the tab" isn't Save.
fn find(readings: &[Reading], things: Vec<Thing>, out: &mut Vec<Cand>) {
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
    for (thing, best) in things.into_iter().zip(best) {
        if let Some((score, fuzzy, name)) = best {
            out.push(Cand { action: thing.action, why: thing.why, enabled: thing.enabled, score, fuzzy, name });
        }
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
/// kind word at either end ("the Refresh button"); and a calculator key's
/// name.
fn readings(said: &[String]) -> Vec<Reading> {
    let mut out = Vec::new();
    push(&mut out, said, 1.0, None);
    let digits: Vec<String> = said.iter().map(|w| digit(w).map_or_else(|| w.clone(), str::to_owned)).collect();
    push(&mut out, &digits, 0.96, None);
    let tight: Vec<String> = digits.iter().filter(|w| !BETWEEN.contains(&w.as_str())).cloned().collect();
    push(&mut out, &tight, 0.96, None);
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
    let (verb, end) = spans.get(i)?;
    if verb.len() != 1 || !VERBS.iter().any(|(p, v)| *v == Verb::Type && *p == verb[0].as_str()) {
        return None;
    }
    let mut text = said[*end..].trim().trim_start_matches([':', ',']).trim();
    if let Some(t) = text.strip_suffix(['.', '?']).filter(|t| !t.ends_with('.')) {
        text = t.trim_end();
    }
    for (open, close) in [('"', '"'), ('“', '”'), ('„', '”'), ('\'', '\''), ('‘', '’')] {
        if let Some(t) = text.strip_prefix(open).and_then(|t| t.strip_suffix(close)) {
            text = t.trim();
            break;
        }
    }
    let w = words(text);
    let two = w.windows(2).any(|p| AND.contains(&p[0].as_str()) && COMMANDS.contains(&p[1].as_str()));
    // "Type in the search field …" names a place as well: the model's.
    let into = w.first().is_some_and(|x| x.as_str() == "in" || x.as_str() == "into");
    (!text.is_empty() && !two && !into).then(|| text.to_owned())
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
/// not saved, else the window's close box.
fn close_focused(ctx: &Context, cands: &mut Vec<Cand>) {
    let close = ctx.menus.entries.iter().find(|e| ["close", "sluit", "sluiten"].contains(&key(&e.label).as_str()));
    let (action, why, enabled) = match close {
        Some(e) => (Action::Invoke { command: e.command.clone(), window: None }, format!("menu {}", place(e)), e.enabled),
        None => (Action::Close { window: None }, "the focused window".to_owned(), true),
    };
    cands.push(Cand { action, why, enabled, score: 1.0, fuzzy: false, name: String::new() });
}

/// The focused app's menu commands.
fn menu_things(ctx: &Context) -> Vec<Thing> {
    let mut things = Vec::new();
    for e in &ctx.menus.entries {
        let label = key(&e.label);
        if label.is_empty() {
            continue;
        }
        let verb = label.split(' ').next().unwrap_or_default();
        let kinds = VERB_KINDS.iter().find(|(verbs, _)| verbs.contains(&verb)).map_or(IT, |(_, k)| *k);
        // Also with the menus it is under, nearest first: "export PDF"
        // for File ▸ Export ▸ PDF….
        let mut names: Vec<(String, f32)> = (0..e.path.len()).rev().map(|i| (format!("{} {label}", key(&e.path[i..].join(" "))), 1.0)).collect();
        names.push((label, 1.0));
        things.push(Thing { names, kinds, action: Action::Invoke { command: e.command.clone(), window: None }, why: format!("menu {}", place(e)), enabled: e.enabled });
    }
    things
}

/// The labels of the menu commands one can choose now: a button of the
/// same name does the same, and the command is the surer way to do it.
fn labels(ctx: &Context) -> Vec<String> {
    ctx.menus.entries.iter().filter(|e| e.enabled).map(|e| key(&e.label)).collect()
}

/// The focused window's widgets that `pick` takes, as clicks in that window
/// (olo-screen looks in every window when it isn't given one), but none
/// named as in `skip`.
fn widget_things(ctx: &Context, pick: Pick, double: bool, skip: &[String]) -> Vec<Thing> {
    let Some(tree) = &ctx.focused else { return Vec::new() };
    let mut things = Vec::new();
    for n in &tree.nodes {
        let Some(name) = n.name.as_ref().filter(|s| !s.trim().is_empty()) else { continue };
        let role = n.role.as_str();
        let fit = match pick {
            Pick::Buttons if BUTTONS.contains(&role) => 1.0,
            Pick::Click if BUTTONS.contains(&role) || ITEMS.contains(&role) || OTHERS.contains(&role) => 1.0,
            Pick::Click if n.clickable && role != "Window" => 0.92,
            Pick::Open if ITEMS.contains(&role) => 1.0,
            _ => continue,
        };
        let k = key(name);
        if skip.contains(&k) {
            continue;
        }
        // A name of symbols has no words ("=", "."): itself, then.
        let mut names = vec![(if k.is_empty() { name.trim().to_lowercase() } else { k }, fit)];
        if let Some(s) = stem(name) {
            names.push((key(s), fit * 0.94));
        }
        let same: Vec<u64> = tree.nodes.iter().filter(|m| m.role == n.role && m.name == n.name).map(|m| m.id).collect();
        let index = (same.len() > 1).then(|| same.iter().position(|&id| id == n.id).unwrap_or(0));
        let target = Target { role: Some(n.role.clone()), name: name.clone(), index, window: Some(tree.window) };
        let kinds = ROLE_KINDS.iter().find(|(roles, _)| roles.contains(&role)).map_or(BUTTON_KINDS, |(_, k)| *k);
        things.push(Thing { names, kinds, action: Action::Click { target, double }, why: format!("{} “{name}”", role_words(role)), enabled: n.enabled });
    }
    things
}

/// The windows, each as `act` on it.
fn window_things(ctx: &Context, act: impl Fn(&Window) -> Action) -> Vec<Thing> {
    ctx.windows.iter().map(|w| Thing { names: window_names(w, &ctx.apps), kinds: WINDOW_KINDS, action: act(w), why: format!("window “{}”", w.title), enabled: true }).collect()
}

/// The apps with no window, as started.
fn app_things(ctx: &Context) -> Vec<Thing> {
    ctx.apps
        .iter()
        .filter(|a| !ctx.windows.iter().any(|w| same_app(w, a)))
        .map(|a| Thing { names: app_names(a), kinds: WINDOW_KINDS, action: Action::Run { program: a.program.clone() }, why: format!("app {}", a.name), enabled: true })
        .collect()
}

/// A window by its title, by its app's id ("styled-edit") and by its app.
fn window_names(w: &Window, apps: &[App]) -> Vec<(String, f32)> {
    let mut names = vec![(key(&w.title), 1.0)];
    if let Some(s) = stem(&w.title) {
        names.push((key(s), 0.94));
    }
    names.push((key(w.app_id.rsplit('.').next().unwrap_or(&w.app_id)), 1.0));
    let bin = w.app_id.replace('.', "-");
    names.extend(ALIASES.iter().filter(|(p, _)| *p == bin).flat_map(|(_, a)| a.iter().map(|a| ((*a).to_owned(), 0.94))));
    for a in apps.iter().filter(|a| same_app(w, a)) {
        names.extend(app_names(a));
    }
    names
}

/// An app by its name, its program's ("olo-deskcalc" is "deskcalc"), its
/// name without "Olo", and what people call it.
fn app_names(a: &App) -> Vec<(String, f32)> {
    let name = key(&a.name);
    let bin = a.program.first().map_or("", |p| p.rsplit('/').next().unwrap_or(p));
    let mut names = vec![(key(bin.strip_prefix("olo-").unwrap_or(bin)), 0.96)];
    if let Some(short) = name.strip_prefix("olo ") {
        names.push((short.to_owned(), 0.96));
    }
    names.extend(ALIASES.iter().filter(|(p, _)| *p == bin).flat_map(|(_, a)| a.iter().map(|a| ((*a).to_owned(), 0.94))));
    names.push((name, 1.0));
    names
}

/// Whether window `w` is app `a`'s: Olo's `olo.styled-edit` is
/// `olo-styled-edit`; another's app id is its program or names it.
fn same_app(w: &Window, a: &App) -> bool {
    let id = w.app_id.to_lowercase();
    let bin = a.program.first().map(|p| p.rsplit('/').next().unwrap_or(p).to_lowercase());
    bin.is_some_and(|b| b == id.replace('.', "-") || b == id || id.rsplit('.').next() == Some(b.as_str())) || a.program.iter().any(|p| p.eq_ignore_ascii_case(&w.app_id))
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
fn strip(w: &[String], articles: bool) -> Vec<String> {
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
fn key(name: &str) -> String {
    strip(&words(name), true).join(" ")
}

/// A file name without its extension: "Quarterly report" for "Quarterly
/// report.txt".
fn stem(name: &str) -> Option<&str> {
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

    /// The screen in the fixtures, with `app`'s window focused, and Olo's
    /// apps to start.
    pub(crate) fn screen(app: &str) -> Context {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let apps = OLO_APPS.iter().map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()] }).collect();
        Context::from_files(&dir.join("windows-all.json"), &dir.join(format!("tree-{app}.json")), &dir.join(format!("menus-{app}.json")), apps).unwrap()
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

    /// Says each line with `app`'s window focused, and checks what the
    /// fast path does (None: it leaves it to the model).
    fn check(app: &str, cases: &[(&str, Option<Action>)]) {
        let ctx = screen(app);
        let wrong: Vec<String> = cases
            .iter()
            .filter_map(|(said, want)| {
                let got = plan(said, &ctx).map(|p| p.action);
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
}
