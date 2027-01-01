//! What the person said, in the conversation. A word of it that Mike put
//! right has a line under it, and says on a click what was heard. Any other
//! word can be put right from there: that is where a mistake is seen.

use std::ops::Range;

use olo_kit::{
    Cx, Element, FontWeight, InteractiveElement as _, IntoElement as _, Menu, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement as _, Pixels, Point, SharedString, Styled as _, TextLink, TextRun, UnderlineStyle, WindowCx, div,
    palette::Palette,
    px, relative, style, styled_text, tip, tr,
};

use crate::{
    feed::Entry,
    view::{Mike, Msg},
    wire::Change,
};

/// What the person wants with a word of what they said.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// It was no mistake.
    Off(Change),
    /// The corrections, at this word.
    Edit(String),
    /// What Mike heard is wrong: what is meant?
    Correct(String),
    Copy(String),
}

/// Where the corrected words are in what was said.
fn marks(e: &Entry) -> Vec<(Range<usize>, &Change)> {
    let mut end = 0;
    let marks = e.corrected.iter().map(|c| (c.at..c.at + c.meant.len(), c));
    marks.filter(|(r, c)| r.start >= std::mem::replace(&mut end, r.end) && e.said.get(r.clone()) == Some(c.meant.as_str())).collect()
}

/// The word at byte `at` of `said`, without what comes after an apostrophe
/// (“Kalska’s”); none between words.
fn word(said: &str, at: usize) -> Option<&str> {
    let part = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-');
    said.get(at..)?.chars().next().filter(|c| part(*c))?;
    let start = said[..at].char_indices().rev().take_while(|(_, c)| part(*c)).last().map_or(at, |(i, _)| i);
    let end = at + said[at..].find(|c| !part(c)).unwrap_or(said.len() - at);
    let word = said[start..end].trim_matches(['\'', '’', '-']);
    let bare = ["'s", "’s"].iter().find_map(|s| word.strip_suffix(s)).unwrap_or(word);
    Some(bare).filter(|w| w.chars().any(char::is_alphabetic))
}

/// The menu for the word at `at`, and what its commands do.
fn menu(e: &Entry, at: usize) -> Option<(Menu, Vec<(&'static str, Do)>)> {
    let copy = ("copy", Do::Copy(e.said.clone()));
    if let Some((_, c)) = marks(e).into_iter().find(|(r, _)| r.contains(&at)) {
        let menu = Menu::new("").note(tr!("Heard “{}”", c.heard)).separator().item("Don’t Correct This", "off").item("Edit Corrections…", "edit").separator().item("Copy", "copy");
        return Some((menu, vec![("off", Do::Off(c.clone())), ("edit", Do::Edit(c.meant.clone())), copy]));
    }
    let word = word(&e.said, at)?;
    let menu = Menu::new("").item(tr!("Correct “{}”…", word), "correct").separator().item("Copy", "copy");
    Some((menu, vec![("correct", Do::Correct(word.to_owned())), copy]))
}

/// What was said in `e`, each of its words to click.
pub fn draw(e: &Entry, p: &Palette, cx: &Cx<Mike>) -> Element {
    let (ink, line) = (style::c(p.document_text), style::link_ink(p, p.document_background));
    let run = |len: usize, marked: bool| TextRun {
        len,
        font: style::ui_font(FontWeight::BOLD),
        color: ink,
        background_color: None,
        underline: marked.then(|| UnderlineStyle { thickness: px(1.0), color: Some(line), wavy: false }),
        strikethrough: None,
        size: None,
    };
    let (mut runs, mut links, mut at) = (Vec::new(), Vec::new(), 0);
    for (range, c) in marks(e) {
        runs.extend([run(range.start - at, false), run(range.len(), true)]);
        at = range.end;
        links.push(TextLink { range, target: SharedString::from(tr!("Heard “{}”", c.heard)), underline: None, focus: None });
    }
    runs.push(run(e.said.len() - at, false));
    runs.retain(|r| r.len > 0);
    let to = cx.messenger();
    let of = std::rc::Rc::new(e.clone());
    let open = std::rc::Rc::new(move |position: Point<Pixels>, cx: &mut WindowCx| {
        let Some((menu, does)) = cx.text_hit_at(position).and_then(|at| menu(&of, at)) else { return };
        let to = to.clone();
        _ = olo_kit::menu::context_menu(cx, menu, position, move |command, _| {
            if let Some((_, what)) = does.iter().find(|(c, _)| *c == command) {
                to.send(Msg::Word(what.clone()));
            }
        });
    });
    let right = open.clone();
    let said = div()
        .w_full()
        .min_w_0()
        .line_height(relative(style::LINE_HEIGHT))
        .text_size(px(style::PLAIN_SIZE))
        .child(styled_text(e.said.clone(), runs).links(links))
        .on_mouse_up(MouseButton::Left, move |e: &MouseUpEvent, cx: &mut WindowCx| open(e.position, cx))
        .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, cx: &mut WindowCx| right(e.position, cx))
        .into_element();
    tip::on_row(said, format!("said-{}", e.id), "Click a word that is wrong to correct it.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::Kind;

    fn said(said: &str, corrected: &[(&str, &str, usize)]) -> Entry {
        let corrected = corrected.iter().map(|(h, m, at)| Change { heard: (*h).into(), meant: (*m).into(), at: *at }).collect();
        Entry { said: said.into(), spoken: true, corrected, ..Entry::new(Kind::Done, "Done.".into(), 0) }
    }

    #[test]
    fn finds_the_word_that_was_clicked() {
        let s = "Mail Zoë’s notes to Le-Roux, 24.";
        let found: Vec<Option<&str>> = ["ail", "oë", "’s", " notes", "Roux", ", 24", "24", "."].iter().map(|w| word(s, s.find(w).unwrap())).collect();
        assert_eq!(found, [Some("Mail"), Some("Zoë"), Some("Zoë"), None, Some("Le-Roux"), None, None, None]);
        assert_eq!(word(s, s.len()), None);
    }

    /// A corrected word has what was heard, the others can be corrected; and
    /// a mark that isn't where it says is none.
    #[test]
    fn the_menu_goes_by_the_word() {
        let e = said("Mail Anna Kowalska about Shaw.", &[("Anna Kalska", "Anna Kowalska", 5), ("Show", "Shaw", 24)]);
        assert_eq!(marks(&e).len(), 1);
        let does = |at: usize| menu(&e, at).map(|(_, does)| does[0].1.clone());
        assert!(matches!(does(12), Some(Do::Off(c)) if c.heard == "Anna Kalska"));
        assert_eq!(does(26), Some(Do::Correct("Shaw".into())));
        assert_eq!(does(4), None);
    }
}
