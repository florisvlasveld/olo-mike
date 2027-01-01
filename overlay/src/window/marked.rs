//! Draws a reply's Markdown (`../markdown.rs`) in the conversation and in the
//! window that shows a reply whole: headings, lists, quotes, code and tables,
//! in the size of the text around them. A link opens in the browser when it
//! is pressed, web addresses only, and says where it goes under the pointer.

use std::rc::Rc;

use olo_kit::{
    Bounds, Element, Font, FontWeight, Hsla, InteractiveElement as _, IntoElement as _, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, SharedString, StrikethroughStyle, Styled as _, TextLink, TextRun, WindowCx, div,
    links, metrics as m,
    palette::{Palette, mix},
    px, relative, size, style, styled_text, tip,
};
use pulldown_cmark::Alignment;

use crate::markdown::{self, Block, Span, Spans};

/// A list's level, and what a quote is set in by.
const INDENT: f32 = 16.0;
const QUOTE_BAR: f32 = 3.0;
/// Between blocks, and between what belongs together.
const GAP: f32 = 8.0;
const CLOSE: f32 = 3.0;
const CELL: (f32, f32) = (8.0, 4.0);
const CODE_PAD: f32 = 8.0;
/// A table's narrowest column, when it has more to say than that.
const COLUMN: f32 = 72.0;

/// What the text is drawn in.
#[derive(Clone, Copy)]
struct Inks {
    text: Hsla,
    quiet: Hsla,
    link: Hsla,
    rule: Hsla,
    fill: Hsla,
}

impl Inks {
    fn new(p: &Palette) -> Inks {
        let tint = |t: f32| style::c(mix(p.document_background, p.document_text, t));
        Inks { text: style::c(p.document_text), quiet: tint(0.72), link: style::link_ink(p, p.document_background), rule: tint(0.25), fill: tint(0.06) }
    }
}

/// The size of a heading's text, by its level.
fn heading(level: u8) -> f32 {
    match level {
        1 => style::PLAIN_SIZE + 3.0,
        2 => style::PLAIN_SIZE + 1.5,
        _ => style::PLAIN_SIZE,
    }
}

/// Where in a text its links are, and where they go.
type Links = Vec<(std::ops::Range<usize>, String)>;

/// `text`'s runs, and its links. An address written out is one as well.
fn runs(spans: &[Span], size: f32, bold: bool, ink: Hsla, inks: &Inks) -> (String, Vec<TextRun>, Links) {
    let (mut text, mut runs, mut to) = (String::new(), Vec::new(), Vec::new());
    for s in spans {
        let mut parts: Vec<(&str, Option<String>)> = Vec::new();
        match &s.link {
            Some(link) => parts.push((&s.text, Some(link.clone()))),
            None if s.code => parts.push((&s.text, None)),
            None => {
                let mut at = 0;
                for l in links::find_with_policy(&s.text, links::Policy::WebOnly) {
                    parts.extend([(&s.text[at..l.range.start], None), (&s.text[l.range.clone()], Some(l.target))]);
                    at = l.range.end;
                }
                parts.push((&s.text[at..], None));
            }
        }
        for (part, link) in parts.into_iter().filter(|(p, _)| !p.is_empty()) {
            let link = link.filter(|l| links::Policy::WebOnly.allows(l));
            let weight = if bold || s.bold { FontWeight::BOLD } else { FontWeight::NORMAL };
            let font: Font = if s.code { style::mono_font(weight) } else { style::ui_font(weight) };
            runs.push(TextRun {
                len: part.len(),
                font: if s.italic { font.italic() } else { font },
                color: if link.is_some() { inks.link } else { ink },
                background_color: s.code.then_some(inks.fill),
                underline: None,
                strikethrough: s.strike.then(|| StrikethroughStyle { thickness: px(1.0), color: None }),
                size: s.code.then(|| px(size - 0.5)),
            });
            if let Some(link) = link {
                to.push((text.len()..text.len() + part.len(), link));
            }
            text.push_str(part);
        }
    }
    (text, runs, to)
}

/// Text that wraps, its links to press.
fn text(spans: &[Span], size: f32, bold: bool, ink: Hsla, inks: &Inks) -> Element {
    let (text, runs, to) = runs(spans, size, bold, ink, inks);
    let shown = styled_text(text, runs).links(to.iter().map(|(range, l)| TextLink { range: range.clone(), target: l.clone().into(), underline: Some(inks.link), focus: None }).collect());
    let col = div().w_full().min_w_0().line_height(relative(style::LINE_HEIGHT)).text_size(px(size)).text_color(ink).child(shown);
    if to.is_empty() {
        return col.into_element();
    }
    let to: Rc<[_]> = to.into();
    let over = to.clone();
    let on = move |to: &[(std::ops::Range<usize>, String)], at, cx: &WindowCx| cx.text_hit_at(at).and_then(|i| to.iter().find(|(r, _)| r.contains(&i)).map(|(_, l)| l.clone()));
    col.on_mouse_up(MouseButton::Left, move |e: &MouseUpEvent, cx: &mut WindowCx| {
        if let Some(l) = on(&to, e.position, cx) {
            links::open_with_policy(&l, links::Policy::WebOnly);
        }
    })
    .on_mouse_move(move |e: &MouseMoveEvent, cx: &mut WindowCx| {
        let at = Bounds { origin: e.position, size: size_of_a_line() };
        match on(&over, e.position, cx) {
            Some(l) => tip::hover(cx, LINK_TIP, SharedString::from(l), at, true),
            None => tip::hover(cx, LINK_TIP, "", at, false),
        }
    })
    .on_hover(|hovered, cx| {
        if !hovered {
            tip::hover(cx, LINK_TIP, "", cx.listener_bounds(), false);
        }
    })
    .into_element()
}

const LINK_TIP: &str = "reply-link";

fn size_of_a_line() -> olo_kit::Size<olo_kit::Pixels> {
    size(px(1.0), px(style::line_row(style::PLAIN_SIZE)))
}

/// `spans` laid out `wide` (on lines of their own without): how wide the
/// widest line is, and how many there are.
fn measured(spans: &[Span], size: f32, bold: bool, wide: Option<f32>) -> (f32, usize) {
    let none = olo_kit::transparent_black();
    let (text, runs, _) = runs(spans, size, bold, none, &Inks { text: none, quiet: none, link: none, rule: none, fill: none });
    let lines = olo_kit::thread_text_system().shape_text(text.into(), px(size), &runs, wide.map(|w| px(w.max(1.0))), None).unwrap_or_default();
    (lines.iter().map(|l| f32::from(l.unwrapped_layout.width)).fold(0.0, f32::max), lines.iter().map(|l| l.wrap_boundaries().len() + 1).sum::<usize>().max(1))
}

/// How wide a table's columns are in `wide`: as they need, or else each as
/// near to it as there is room for and no word broken. None in too little
/// room for that.
fn columns(rows: &[Vec<Spans>], wide: f32) -> Option<Vec<f32>> {
    let cell = |s: &Spans, bold: bool| {
        let whole = measured(s, style::PLAIN_SIZE, bold, None).0;
        let word = s.iter().flat_map(|s| s.text.split_whitespace().map(move |w| Span { text: w.to_owned(), ..s.clone() })).map(|w| measured(&[w], style::PLAIN_SIZE, bold, None).0).fold(0.0, f32::max);
        (whole, whole.min(COLUMN).max(word))
    };
    let count = rows.iter().map(Vec::len).max()?;
    let (needs, least): (Vec<f32>, Vec<f32>) = (0..count)
        .map(|c| {
            let cells = rows.iter().enumerate().filter_map(|(r, row)| Some(cell(row.get(c)?, r == 0)));
            let (whole, least) = cells.fold((0.0, 0.0), |a: (f32, f32), b| (a.0.max(b.0), a.1.max(b.1)));
            (whole.ceil() + 1.0 + 2.0 * CELL.0, least.ceil() + 1.0 + 2.0 * CELL.0)
        })
        .unzip();
    let (all, must) = (needs.iter().sum::<f32>(), least.iter().sum::<f32>());
    if all <= wide {
        return Some(needs);
    }
    (must <= wide).then(|| needs.iter().zip(&least).map(|(n, l)| (l + (n - l) * (wide - must) / (all - must)).floor()).collect())
}

fn table(align: &[Alignment], rows: &[Vec<Spans>], wide: f32, ink: Hsla, inks: &Inks) -> Element {
    let Some(columns) = columns(rows, wide) else { return listed(rows, wide, ink, inks) };
    let empty = Spans::new();
    let last = rows.len().saturating_sub(1);
    let rows = rows.iter().enumerate().map(|(r, row)| {
        let cells = columns.iter().enumerate().map(|(c, w)| {
            let cell = div().flex_shrink_0().w(px(*w)).px(px(CELL.0)).py(px(CELL.1)).child(text(row.get(c).unwrap_or(&empty), style::PLAIN_SIZE, r == 0, ink, inks));
            match align.get(c) {
                Some(Alignment::Right) => cell.text_right(),
                Some(Alignment::Center) => cell.text_center(),
                _ => cell,
            }
        });
        let line = div().flex().w(px(columns.iter().sum())).border_color(inks.rule).children(cells);
        if r == 0 { line.bg(inks.fill).border_b_1() } else if r < last { line.border_b_1() } else { line }
    });
    div().w_full().flex().flex_col().children(rows).into_element()
}

/// How wide the names of a table's columns are beside what a row has in
/// them, when it is a list.
fn named(rows: &[Vec<Spans>], wide: f32) -> f32 {
    let names = rows.first().into_iter().flatten().skip(1).map(|s| measured(s, style::PLAIN_SIZE, false, None).0).fold(0.0, f32::max);
    names.ceil().min(wide * 0.4) + m::SPACING
}

/// A table in too little room for its columns: each row a list, what it has
/// in each column under what it is.
fn listed(rows: &[Vec<Spans>], wide: f32, ink: Hsla, inks: &Inks) -> Element {
    let Some((head, rows)) = rows.split_first() else { return div().into_element() };
    let names = named(std::slice::from_ref(head), wide);
    let rows = rows.iter().enumerate().map(|(r, row)| {
        let what = row.first().map(|s| text(s, style::PLAIN_SIZE, true, ink, inks));
        let rest = head.iter().zip(row).skip(1).filter(|(_, s)| !s.is_empty()).map(|(name, s)| {
            div()
                .flex()
                .child(div().flex_shrink_0().w(px(names)).pr(px(m::SPACING)).child(text(name, style::PLAIN_SIZE, false, inks.quiet, inks)))
                .child(div().flex_1().min_w_0().child(text(s, style::PLAIN_SIZE, false, ink, inks)))
        });
        let list = div().w_full().py(px(CELL.1)).flex().flex_col().border_color(inks.rule).children(what).children(rest);
        if r == 0 { list } else { list.border_t_1() }
    });
    div().w_full().flex().flex_col().children(rows).into_element()
}

fn block(b: &Block, wide: f32, ink: Hsla, inks: &Inks) -> Element {
    match b {
        Block::Heading(level, s) => text(s, heading(*level), true, ink, inks),
        Block::Para(s) => text(s, style::PLAIN_SIZE, false, ink, inks),
        Block::Item(deep, mark, s) => {
            let own = f32::from(style::text_width(mark.clone(), style::PLAIN_SIZE, style::ui_font(FontWeight::NORMAL))).ceil() + 6.0;
            div()
                .flex()
                .pl(px(*deep as f32 * INDENT))
                .child(div().flex_shrink_0().w(px(own.max(INDENT))).child(text(&[Span { text: mark.clone(), ..Span::default() }], style::PLAIN_SIZE, false, ink, inks)))
                .child(div().flex_1().min_w_0().child(text(s, style::PLAIN_SIZE, false, ink, inks)))
                .into_element()
        }
        Block::Code(code) => div().w_full().p(px(CODE_PAD)).bg(inks.fill).border_1().border_color(inks.rule).child(text(&[Span { text: code.clone(), code: true, ..Span::default() }], style::PLAIN_SIZE, false, ink, &Inks { fill: olo_kit::transparent_black(), ..*inks })).into_element(),
        Block::Quote(blocks) => div().flex().gap(px(m::SPACING)).child(div().flex_shrink_0().w(px(QUOTE_BAR)).bg(inks.rule)).child(div().flex_1().min_w_0().child(column(blocks, wide - QUOTE_BAR - m::SPACING, inks.quiet, inks))).into_element(),
        Block::Table(align, rows) => table(align, rows, wide, ink, inks),
        Block::Rule => div().w_full().h(px(1.0)).bg(inks.rule).into_element(),
    }
}

/// How far a block is from the one before: an item is close to its list, and
/// what follows a heading to that.
fn above(before: &Block, b: &Block) -> f32 {
    match (before, b) {
        (Block::Item(..), Block::Item(..)) | (Block::Heading(..), _) => CLOSE,
        (_, Block::Heading(..)) => GAP + CLOSE,
        _ => GAP,
    }
}

fn column(blocks: &[Block], wide: f32, ink: Hsla, inks: &Inks) -> Element {
    let spaced = blocks.iter().enumerate().map(|(i, b)| {
        let top = if i == 0 { 0.0 } else { above(&blocks[i - 1], b) };
        div().w_full().pt(px(top)).child(block(b, wide, ink, inks))
    });
    div().w_full().flex().flex_col().children(spaced).into_element()
}

/// `reply` on the document's ground, in a column this `wide`.
pub fn draw(reply: &str, wide: f32, p: &Palette) -> Element {
    let inks = Inks::new(p);
    column(&markdown::blocks(reply), wide, inks.text, &inks)
}

/// Whether `reply` begins with a heading.
pub fn is_headed(reply: &str) -> bool {
    matches!(markdown::blocks(reply).first(), Some(Block::Heading(..)))
}

/// How tall that is.
pub fn height(reply: &str, wide: f32) -> f32 {
    tall(&markdown::blocks(reply), wide).ceil()
}

fn tall(blocks: &[Block], wide: f32) -> f32 {
    let line = |size: f32| size * style::LINE_HEIGHT;
    let rows = |s: &[Span], size: f32, bold: bool, wide: f32| measured(s, size, bold, Some(wide)).1 as f32 * line(size);
    let plain = |s: &[Span], bold: bool, wide: f32| rows(s, style::PLAIN_SIZE, bold, wide);
    let own = |b: &Block| match b {
        Block::Heading(level, s) => rows(s, heading(*level), true, wide),
        Block::Para(s) => plain(s, false, wide),
        Block::Item(deep, _, s) => plain(s, false, wide - (*deep as f32 + 1.0) * INDENT),
        Block::Code(code) => plain(&[Span { text: code.clone(), code: true, ..Span::default() }], false, wide - 2.0 * CODE_PAD - 2.0) + 2.0 * CODE_PAD + 2.0,
        Block::Quote(blocks) => tall(blocks, wide - QUOTE_BAR - m::SPACING),
        Block::Table(_, r) => match columns(r, wide) {
            Some(w) => r.iter().enumerate().map(|(i, row)| row.iter().zip(&w).map(|(s, w)| plain(s, i == 0, w - 2.0 * CELL.0)).fold(line(style::PLAIN_SIZE), f32::max) + 2.0 * CELL.1 + 1.0).sum(),
            None => {
                let beside = wide - named(r, wide);
                r.iter().skip(1).map(|row| row.iter().enumerate().filter(|(_, s)| !s.is_empty()).map(|(c, s)| plain(s, c == 0, if c == 0 { wide } else { beside })).sum::<f32>() + 2.0 * CELL.1 + 1.0).sum()
            }
        },
        Block::Rule => 1.0,
    };
    blocks.iter().map(own).sum::<f32>() + blocks.windows(2).map(|w| above(&w[0], &w[1])).sum::<f32>()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&[&str]]) -> Vec<Vec<Spans>> {
        rows.iter().map(|r| r.iter().map(|c| vec![Span { text: (*c).into(), ..Span::default() }]).collect()).collect()
    }

    /// “Weight” was broken in four in the sidebar.
    #[test]
    fn a_tables_columns_never_break_a_word() {
        let t = rows(&[&["Laptop", "Weight", "What people say of it"], &["Thirteen inches, the cheapest", "1.34 kg", "Good keys, but the fan is loud under load"]]);
        let needs = columns(&t, 2000.0).unwrap();
        let fits = columns(&t, 320.0).unwrap();
        assert!(fits.iter().sum::<f32>() <= 320.0 && fits.iter().zip(&needs).all(|(f, n)| f <= n), "{fits:?} of {needs:?}");
        assert!(fits[1] >= measured(&t[0][1], style::PLAIN_SIZE, true, None).0 + 2.0 * CELL.0, "{fits:?}");
        assert_eq!(columns(&t, 150.0), None, "a list then");
    }
}
