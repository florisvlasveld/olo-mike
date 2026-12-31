//! A long reply, whole, over the picture of Mike's screen: for when the
//! conversation isn't in sight. In full screen there is no sidebar, and what
//! Mike's own screen shows of it is cut and goes after a while.
//!
//! It is a tip that takes the pointer, for the reason the strip is one
//! (`strip.rs`). It takes no keys: Escape is the window's.

use olo_kit::{
    Bounds, Cx, Element, InteractiveElement as _, IntoElement as _, LocalWindow, Messenger, ParentElement as _, ScrollHandle, Styled as _, TipPlace, View, WindowCx, WindowKind, WindowSpec, div,
    metrics as m, point, px, size, style, theme,
    widgets::{Button, ScrollView, StringView},
};

use crate::feed::{Entry, Kind};
use crate::view::Msg;
use crate::wire;

/// Wide enough for a line to be read with ease.
const WIDE: f32 = 620.0;
/// What is round the text: the insets, the words it answers and the buttons.
const ROUND: f32 = 130.0;
/// At most this much of the window's height.
const MOST: f32 = 0.7;
/// Between a tip and what it is beside (`popup_positioner`'s).
const TIP_GAP: f32 = 4.0;

/// Whether `e` says more than is shown of it elsewhere.
pub fn is_long(e: &Entry) -> bool {
    e.kind != Kind::Failed && wire::is_long(&e.came)
}

/// The last of the conversation, but for what is about a reply itself
/// (“Read the rest.”).
pub fn latest(entries: &[Entry]) -> Option<&Entry> {
    entries.iter().rev().find(|e| !e.on_reply)
}

/// The reply that says `text`, with what it answers where the conversation
/// has that still.
pub fn saying(entries: &[Entry], text: &str) -> Entry {
    entries.iter().rev().find(|e| e.came.trim() == text.trim()).cloned().unwrap_or_else(|| Entry::new(Kind::Answer, text.to_owned(), 0))
}

pub struct Reply {
    said: String,
    came: String,
    scroll: ScrollHandle,
    window: Messenger<Msg>,
}

/// About how many lines `text` takes. (East Asian characters are twice as
/// wide. The text scrolls when it is more after all.)
fn lines(text: &str) -> usize {
    const FIT: usize = 88;
    let wide = |l: &str| l.chars().map(|c| if c >= '\u{2e80}' { 2 } else { 1 }).sum::<usize>();
    text.trim().lines().map(|l| wide(l).div_ceil(FIT).max(1)).sum()
}

impl View for Reply {
    type Message = ();

    fn message(&mut self, (): (), _: &mut Cx<Self>) {}

    fn body(&mut self, _: &mut Cx<Self>) -> Element {
        let p = theme::palette();
        let to = |does: Msg| {
            let window = self.window.clone();
            move |_: &_, _: &mut WindowCx| {
                window.send(does.clone());
            }
        };
        let text = div().p(px(m::SPACING)).child(StringView::new(self.came.trim().to_owned()).wrap(true).color(style::c(p.document_text)));
        div()
            .id("reply")
            .size_full()
            // (A tip has no size of its own for text.)
            .text_size(px(style::PLAIN_SIZE))
            .bg(style::c(p.panel_background))
            .border_1()
            .border_color(style::c(p.panel_text))
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .children((!self.said.is_empty()).then(|| StringView::new(self.said.clone()).bold(true).wrap(true).lines(2)))
            .child(div().flex_1().min_h_0().flex().flex_col().child(ScrollView::new(&self.scroll).background(p.document_background).child(text)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(m::SPACING))
                    .child(Button::new("Copy").id("reply-copy").on_click(to(Msg::Do("copy-reply"))))
                    .child(Button::new("Close").id("reply-close").on_click(to(Msg::Reply))),
            )
            .into_element()
    }
}

/// Opens `e` over `cx`'s window, `wide` and `tall`, from `top`.
pub fn open(e: &Entry, wide: f32, tall: f32, top: f32, window: Messenger<Msg>, cx: &mut WindowCx) -> Option<LocalWindow<Reply>> {
    let line = style::line_row(style::PLAIN_SIZE);
    let w = WIDE.min(wide - 2.0 * m::WINDOW_INSET);
    let h = (ROUND + lines(&e.came) as f32 * line).min((tall - top) * MOST);
    let anchor = Bounds { origin: point(px(((wide - w) / 2.0).round() - TIP_GAP), px(top)), size: size(px(0.0), px(1.0)) };
    let kind = WindowKind::Tip { parent: cx.window_id(), anchor, place: TipPlace::Right, takes_pointer: true };
    let (said, came) = (e.said.clone(), e.came.clone());
    cx.open_window_here(WindowSpec { kind, focus: false, ..WindowSpec::new("Mike’s reply", w, h) }, move |_| Reply { said, came, scroll: ScrollHandle::new(), window })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_that_is_shown_whole_elsewhere_isnt_long() {
        let e = |came: &str| Entry::new(Kind::Answer, came.into(), 0);
        assert!(!is_long(&e("It is 21 degrees.")));
        assert!(is_long(&e(&"word ".repeat(60))));
        assert!(is_long(&e("These three:\n1. One\n2. Two\n3. Three")));
        assert!(!is_long(&Entry { kind: Kind::Failed, ..e(&"word ".repeat(60)) }));
        assert_eq!(lines("one\n\ntwo"), 3);
        let walks = Entry { said: "Which walks?".into(), ..e("These three.") };
        let read = Entry { said: "Read the rest.".into(), on_reply: true, ..e("Reading it out.") };
        let all = [walks.clone(), read];
        assert_eq!(latest(&all), Some(&walks));
        assert_eq!(saying(&all, "These three.\n").said, "Which walks?");
        assert_eq!(saying(&all, "Gone since.").came, "Gone since.");
        assert_eq!(lines(&"字".repeat(100)), 3);
    }
}
