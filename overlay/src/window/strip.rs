//! The strip over Mike's screen when that fills the person's own: whose
//! screen it is, what Mike does, and the buttons.
//!
//! The live picture is put on the display by the compositor, over all that
//! its window draws, and over a full screen window the compositor shows
//! nothing but that window's own menus and tips. So the strip is a tip that
//! takes the pointer (`WindowKind::Tip`), there for as long as `view.rs`
//! wants it. It takes no keys, and is where Mike's window is: on another
//! workspace, or under another window, it isn't in the way.

use olo_kit::{
    Bounds, Cx, Element, InteractiveElement as _, IntoElement as _, LocalWindow, Messenger, ParentElement as _, Styled as _, TipPlace, View, WindowCx, WindowKind, WindowSpec, div, metrics as m,
    palette::Hue, point, px, size, style, theme,
    widgets::{Button, StringView},
};

use crate::view::Msg;

pub const HEIGHT: f32 = m::TOOLBAR_HEIGHT;

/// What it says and offers.
#[derive(Clone, Default, PartialEq)]
pub struct Says {
    pub whose: &'static str,
    pub now: String,
    pub buttons: Vec<Offer>,
}

#[derive(Clone)]
pub struct Offer {
    pub label: &'static str,
    pub enabled: bool,
    pub does: Msg,
}

impl PartialEq for Offer {
    // (A suggestion's buttons are the same words for the next one.)
    fn eq(&self, other: &Offer) -> bool {
        let of = |m: &Msg| if let Msg::Chose(id, _) = m { Some(*id) } else { None };
        self.label == other.label && self.enabled == other.enabled && of(&self.does) == of(&other.does)
    }
}

pub struct Strip {
    says: Says,
    window: Messenger<Msg>,
}

impl Strip {
    pub fn say(&mut self, says: Says, cx: &mut Cx<Self>) {
        self.says = says;
        cx.invalidate();
    }
}

impl View for Strip {
    type Message = ();

    fn message(&mut self, (): (), _: &mut Cx<Self>) {}

    fn body(&mut self, _: &mut Cx<Self>) -> Element {
        let p = theme::palette();
        let colour = p.hue(Hue::Orange);
        let ink = style::c(olo_kit::palette::readable(p.document_text, colour, 4.5));
        let to = |does: Msg| {
            let window = self.window.clone();
            move |_: &_, _: &mut WindowCx| {
                window.send(does.clone());
            }
        };
        let over = self.window.clone();
        div()
            .id("strip")
            .size_full()
            .bg(style::c(colour))
            .on_hover(move |on: &bool, _: &mut WindowCx| {
                over.send(Msg::OverStrip(*on));
            })
            .px(px(m::SPACING))
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().flex_shrink_0().child(StringView::new(self.says.whose).bold(true).color(ink)))
            .child(div().flex_1().min_w_0().children((!self.says.now.is_empty()).then(|| StringView::new(self.says.now.clone()).cut(true).color(ink))))
            .children(self.says.buttons.iter().map(|b| Button::new(b.label).id(format!("full-{}", b.label)).enabled(b.enabled).on_click(to(b.does.clone())).into_element()))
            .into_element()
    }
}

/// Between a tip and what it is beside (`popup_positioner`'s).
const TIP_GAP: f32 = 4.0;

/// Opens it along the top of `cx`'s window, `wide`.
pub fn open(says: Says, wide: f32, window: Messenger<Msg>, cx: &mut WindowCx) -> Option<LocalWindow<Strip>> {
    // (Beside a point the gap to the left of the window's corner.)
    let anchor = Bounds { origin: point(px(-TIP_GAP), px(0.0)), size: size(px(0.0), px(1.0)) };
    let kind = WindowKind::Tip { parent: cx.window_id(), anchor, place: TipPlace::Right, takes_pointer: true };
    cx.open_window_here(WindowSpec { kind, focus: false, ..WindowSpec::new("Mike’s screen", wide, HEIGHT) }, move |_| Strip { says, window })
}
