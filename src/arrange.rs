//! Windows put on a part of the screen: “put them side by side”, “zet Mail
//! links”. Olo's own tiling answers to shortcuts, which differ from one
//! keyboard profile to another, so Mike places the windows itself, with the
//! margin a zoomed window has.

use serde::{Deserialize, Serialize};

use crate::screen::{Context, Window, clean};

/// The room Olo leaves round a zoomed window, in points, left between two
/// windows too.
const MARGIN: f64 = 8.0;

/// A part of the screen, as the model names it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    LeftThird,
    MiddleThird,
    RightThird,
    Full,
}

impl Part {
    pub const NAMES: [&str; 12] = ["left", "right", "top", "bottom", "top-left", "top-right", "bottom-left", "bottom-right", "left-third", "middle-third", "right-third", "full"];

    pub fn named(name: &str) -> Option<Part> {
        serde_json::from_value(name.into()).ok()
    }

    /// Its column and row, of how many.
    fn cell(self) -> ((u8, u8), (u8, u8)) {
        match self {
            Part::Left => ((0, 2), (0, 1)),
            Part::Right => ((1, 2), (0, 1)),
            Part::Top => ((0, 1), (0, 2)),
            Part::Bottom => ((0, 1), (1, 2)),
            Part::TopLeft => ((0, 2), (0, 2)),
            Part::TopRight => ((1, 2), (0, 2)),
            Part::BottomLeft => ((0, 2), (1, 2)),
            Part::BottomRight => ((1, 2), (1, 2)),
            Part::LeftThird => ((0, 3), (0, 1)),
            Part::MiddleThird => ((1, 3), (0, 1)),
            Part::RightThird => ((2, 3), (0, 1)),
            Part::Full => ((0, 1), (0, 1)),
        }
    }

    fn said(self) -> &'static str {
        match self {
            Part::Left => "on the left",
            Part::Right => "on the right",
            Part::Top => "at the top",
            Part::Bottom => "at the bottom",
            Part::TopLeft => "at the top left",
            Part::TopRight => "at the top right",
            Part::BottomLeft => "at the bottom left",
            Part::BottomRight => "at the bottom right",
            Part::LeftThird => "on the left third",
            Part::MiddleThird => "in the middle",
            Part::RightThird => "on the right third",
            Part::Full => "over the whole screen",
        }
    }
}

/// Where a window's frame starts, and how large what it holds is, as
/// `olo-screen place` takes them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Spot {
    Part(Part),
    /// Back where it was.
    Was(Place),
}

/// A window and where it goes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Placed {
    pub window: u64,
    pub title: String,
    pub to: Spot,
}

impl Placed {
    pub fn new(w: &Window, part: Part) -> Placed {
        Placed { window: w.id, title: w.title.clone(), to: Spot::Part(part) }
    }

    /// The window as it stands, to put it back there.
    pub fn as_it_is(w: &Window) -> Option<Placed> {
        let (f, c) = (w.frame?, w.content?);
        Some(Placed { window: w.id, title: w.title.clone(), to: Spot::Was(Place { x: f.x, y: f.y, width: c.width, height: c.height }) })
    }
}

/// “Datebook” on the left and “Mailroom” on the right.
pub fn describe(places: &[Placed]) -> String {
    let each: Vec<String> = places
        .iter()
        .map(|p| match p.to {
            Spot::Part(part) => format!("“{}” {}", clean(&p.title), part.said()),
            Spot::Was(_) => format!("“{}” back", clean(&p.title)),
        })
        .collect();
    match each.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => each.concat(),
    }
}

/// Where `spot` is for `w` on a screen of `size`: its tab and border are
/// taken off what it holds.
pub fn place(w: &Window, spot: Spot, size: (f64, f64)) -> Option<Place> {
    let part = match spot {
        Spot::Was(place) => return Some(place),
        Spot::Part(part) => part,
    };
    let (f, c) = (w.frame?, w.content?);
    let along = |(at, of): (u8, u8), whole: f64| {
        let each = ((whole - MARGIN) / f64::from(of) - MARGIN).floor();
        (MARGIN + f64::from(at) * (each + MARGIN), each)
    };
    let (column, row) = part.cell();
    let ((x, width), (y, height)) = (along(column, size.0), along(row, size.1));
    Some(Place { x, y, width: width - (f.width - c.width), height: height - (f.height - c.height) })
}

/// Words that say two windows go beside each other.
const BESIDE: &[&[&str]] = &[&["side", "by", "side"], &["next", "to", "each", "other"], &["beside", "each", "other"], &["naast", "elkaar"], &["zij", "aan", "zij"]];
const PUT: &[&str] = &["put", "place", "set", "show", "arrange", "tile", "move", "zet", "plaats", "leg", "toon", "verplaats"];
/// Words for windows that name none: the two in front are meant.
const THEM: &[&str] = &["them", "these", "those", "both", "two", "windows", "apps", "ze", "die", "beide", "allebei", "twee", "vensters", "ramen", "programmas"];
const THIS: &[&str] = &["window", "venster", "raam"];
const AND: &[&str] = &["and", "en", "with", "met"];
const LEFT: &[&[&str]] = &[&["on", "left"], &["to", "left"], &["on", "left", "side"], &["on", "left", "half"], &["left"], &["links"], &["naar", "links"], &["aan", "linkerkant"], &["op", "linkerhelft"]];
const RIGHT: &[&[&str]] = &[&["on", "right"], &["to", "right"], &["on", "right", "side"], &["on", "right", "half"], &["right"], &["rechts"], &["naar", "rechts"], &["aan", "rechterkant"], &["op", "rechterhelft"]];
const WHOLE: &[&str] = &["maximize", "maximise", "maximaliseer"];

/// The two windows in front, the one further left first; as far left, the
/// one that was opened first.
fn two_in_front(ctx: &Context) -> Option<[&Window; 2]> {
    let here = ctx.focused_window()?.workspace;
    let mut shown: Vec<&Window> = ctx.windows.iter().filter(|w| !w.minimized && w.workspace == here).collect();
    shown.sort_by_key(|w| w.stack);
    let mut two = [*shown.first()?, *shown.get(1)?];
    let x = |w: &Window| w.frame.map_or(0.0, |f| f.x);
    two.sort_by(|a, b| x(a).total_cmp(&x(b)).then(a.id.cmp(&b.id)));
    Some(two)
}

/// What `u` (what was said, without articles and politeness) puts where, if
/// it is about windows and plain which are meant. `called` finds the one
/// window of a name.
pub fn said<'c>(u: &[String], ctx: &'c Context, called: impl Fn(&[String]) -> Option<&'c Window>) -> Option<Vec<Placed>> {
    let is = |list: &[&str], w: &String| list.contains(&w.as_str());
    let ends = |words: &[String], with: &[&str]| words.len() >= with.len() && words[words.len() - with.len()..].iter().zip(with).all(|(w, p)| w == p);
    let named = |words: &[String]| match words {
        [w] if is(THIS, w) => ctx.focused_window(),
        _ => called(words),
    };
    let after_put = |words: &[String]| words.first().is_some_and(|w| is(PUT, w)).then(|| words[1..].to_vec());

    if let Some(at) = (0..u.len()).find(|i| BESIDE.iter().any(|b| u[*i..].len() >= b.len() && u[*i..].iter().zip(*b).all(|(w, p)| w == p))) {
        let long = BESIDE.iter().filter(|b| u[at..].iter().zip(**b).all(|(w, p)| w == p) && u[at..].len() >= b.len()).map(|b| b.len()).max()?;
        // “Zou je ze naast elkaar zetten” ends in its verb.
        let last = &u[at + long..];
        if !(last.is_empty() || matches!(last, [w] if matches!(w.as_str(), "zetten" | "plaatsen" | "leggen"))) {
            return None;
        }
        let who = after_put(&u[..at]).unwrap_or_else(|| u[..at].to_vec());
        let [left, right] = if who.iter().all(|w| is(THEM, w)) {
            two_in_front(ctx)?
        } else {
            // (A window's name can hold an “and” itself.)
            let (l, r) = (0..who.len()).filter(|i| is(AND, &who[*i])).find_map(|i| Some((named(&who[..i])?, named(&who[i + 1..])?)))?;
            [l, r]
        };
        return (left.id != right.id).then(|| vec![Placed::new(left, Part::Left), Placed::new(right, Part::Right)]);
    }
    if let Some((first, rest)) = u.split_first()
        && is(WHOLE, first)
    {
        let w = if rest.is_empty() { ctx.focused_window()? } else { named(rest)? };
        return Some(vec![Placed::new(w, Part::Full)]);
    }
    let one = |words: &[String]| {
        let (part, long) = [(Part::Left, LEFT), (Part::Right, RIGHT)].into_iter().flat_map(|(part, ways)| ways.iter().filter(|w| ends(words, w)).map(move |w| (part, w.len()))).max_by_key(|(_, long)| *long)?;
        Some(Placed::new(named(&words[..words.len() - long])?, part))
    };
    let whole = after_put(u)?;
    if let Some(p) = one(&whole) {
        return Some(vec![p]);
    }
    let both = |i: usize| {
        let (a, b) = (one(&whole[..i])?, &whole[i + 1..]);
        let b = one(&after_put(b).unwrap_or_else(|| b.to_vec()))?;
        (a.window != b.window && a.to != b.to).then(|| vec![a, b])
    };
    (0..whole.len()).filter(|i| is(AND, &whole[*i])).find_map(both)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Rect;

    fn window(id: u64, title: &str, x: f64, stack: u32) -> Window {
        let frame = Rect { x, y: 8.0, width: 1000.0, height: 700.0 };
        Window { id, title: title.into(), focused: stack == 0, stack, frame: Some(frame), content: Some(Rect { x: x + 5.0, y: 34.0, width: 990.0, height: 669.0 }), ..Window::default() }
    }

    #[test]
    fn says_which_windows_go_where() {
        let ctx = Context { windows: vec![window(1, "Datebook", 8.0, 1), window(2, "Mailroom", 8.0, 0), window(3, "Salt and Pepper", 0.0, 2)], ..Context::default() };
        let does = |line: &str| {
            let u: Vec<String> = line.split(' ').map(str::to_owned).collect();
            said(&u, &ctx, |name| ctx.windows.iter().find(|w| w.title.to_lowercase() == name.join(" "))).map(|p| describe(&p))
        };
        let both = Some("“Datebook” on the left and “Mailroom” on the right".to_owned());
        for line in ["put them side by side", "zet ze naast elkaar", "put two windows next to each other", "side by side", "ze naast elkaar zetten", "show datebook and mailroom side by side", "put datebook on left and mailroom on right", "zet datebook links en zet mailroom rechts"] {
            assert_eq!(does(line), both, "{line}");
        }
        assert_eq!(does("put mailroom and datebook side by side").as_deref(), Some("“Mailroom” on the left and “Datebook” on the right"));
        assert_eq!(does("put salt and pepper and mailroom side by side").as_deref(), Some("“Salt and Pepper” on the left and “Mailroom” on the right"));
        assert_eq!(does("zet venster rechts").as_deref(), Some("“Mailroom” on the right"));
        assert_eq!(does("move datebook to left half"), None);
        assert_eq!(does("move datebook to left").as_deref(), Some("“Datebook” on the left"));
        assert_eq!(does("maximize").as_deref(), Some("“Mailroom” over the whole screen"));
        // Not about windows, not one that is there, or more than that.
        for line in ["put it on left", "put photos side by side", "put datebook and notes side by side", "put them side by side in slide", "turn left", "put datebook on left and mailroom on left", "put datebook and datebook side by side"] {
            assert_eq!(does(line), None, "{line}");
        }
        let alone = Context { windows: vec![window(1, "Datebook", 8.0, 0)], ..Context::default() };
        assert_eq!(said(&["side", "by", "side"].map(str::to_owned), &alone, |_| None), None, "one window");
    }

    /// As Olo zooms one: 8 points round it, and its tab and border off what
    /// it holds.
    #[test]
    fn parts_fill_the_screen() {
        let w = window(1, "docs", 459.0, 0);
        let at = |part| place(&w, Spot::Part(part), (1440.0, 900.0)).map(|p| (p.x, p.y, p.width, p.height)).unwrap();
        assert_eq!(at(Part::Full), (8.0, 8.0, 1414.0, 853.0));
        assert_eq!(at(Part::Left), (8.0, 8.0, 698.0, 853.0));
        assert_eq!(at(Part::Right), (724.0, 8.0, 698.0, 853.0));
        assert_eq!(at(Part::BottomRight), (724.0, 454.0, 698.0, 407.0));
        for name in Part::NAMES {
            assert!(Part::named(name).is_some(), "{name}");
        }
    }
}
