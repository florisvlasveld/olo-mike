//! Where Mike acts: an outline round the widget it is about to click or
//! type into, for about 600 ms, in the look of Olo's own “here” (the
//! kit's `spotlight`: a ring in the keyboard-navigation colour, two lines
//! wide on device pixels, over a faint wash).
//!
//! It is drawn on a layer of its own over the whole screen that takes no
//! input at all (an empty input region: every click and every move goes
//! to what is under it), so it never stands between the person, or Mike,
//! and a window. It opens when the first outline is wanted and closes a
//! little while after the last, so that the screen-sized buffer it draws
//! into is held only while Mike acts.
//!
//! The mark round what Mike points at (“Where is Save?”) is drawn on the
//! same layer, a heavier ring that draws in on its place as it comes and
//! then stands still, with no frame drawn, until Mike takes it away.

use std::time::{Duration, Instant};

use olo_kit::{
    BorderStyle, Bounds, Cx, Element, IntoElement, LayerKeyboard, LayerShellLayer, LocalWindow, ParentElement as _, Styled, View, WindowCx, WindowOptions, canvas, div, point, px, quad, style, theme,
};

use crate::{model::HIGHLIGHT_FOR, protocol::Rect};

/// How far the outline stands out from the widget's rectangle (points):
/// four at the sides and three above and below, as the kit's spotlight.
const OUT: (f32, f32) = (4.0, 3.0);
/// How far its drawing reaches out of the rectangle: that and its line
/// (two device pixels, two points at most).
pub const REACH: (f64, f64) = (OUT.0 as f64 + 2.0, OUT.1 as f64 + 2.0);
/// How long the outline takes to come, and to go at the end of its time.
const COMING: f32 = 0.08;
const GOING: f32 = 0.2;
/// How long the layer stays open, clear, after an outline has gone, for
/// the next one in a run of actions.
const LINGER: Duration = Duration::from_secs(3);

/// How the mark comes: from how far out, and in how long. (Something small
/// on a large screen is found by the ring closing in on it.)
const FROM: f32 = 40.0;
const CLOSING_IN: f32 = 0.35;

pub struct Highlight {
    lit: Option<(Rect, Instant)>,
    /// What Mike points at, and since when.
    mark: Option<(Rect, Instant)>,
    /// The outline's number: a timer for an older one is dropped.
    n: u64,
}

#[derive(Clone, Copy)]
pub enum Msg {
    /// Outline `n` has had its time.
    Out(u64),
    /// Nothing has been lit since outline `n`: the layer closes.
    Close(u64),
}

impl Highlight {
    /// Lights `rect` (screen points) from `since`.
    pub fn light(&mut self, rect: Rect, since: Instant, cx: &mut Cx<Self>) {
        self.lit = Some((rect, since));
        self.n += 1;
        cx.after((since + HIGHLIGHT_FOR).saturating_duration_since(Instant::now()), Msg::Out(self.n));
        cx.invalidate();
    }

    /// Points at `rect` (screen points), or at nothing. One that moves on
    /// (a page scrolled) goes there without coming in again.
    pub fn mark(&mut self, rect: Option<Rect>, cx: &mut Cx<Self>) {
        let since = self.mark.map(|(_, since)| since).unwrap_or_else(Instant::now);
        self.mark = rect.map(|r| (r, since));
        if self.mark.is_none() && self.lit.is_none() {
            self.n += 1;
            cx.after(LINGER, Msg::Close(self.n));
        }
        cx.invalidate();
    }
}

impl View for Highlight {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Out(n) if n == self.n => {
                self.lit = None;
                cx.after(LINGER, Msg::Close(n));
                cx.invalidate();
            }
            Msg::Close(n) if n == self.n && self.mark.is_none() => cx.close_window(),
            _ => {}
        }
    }

    fn body(&mut self, _: &mut Cx<Self>) -> Element {
        let root = div().relative().size_full();
        let root = match self.mark {
            Some((rect, since)) => root.child(pointing(rect, since).absolute().left(px(0.0)).top(px(0.0)).size_full()),
            None => root,
        };
        let Some((rect, since)) = self.lit else { return root };
        let ring = canvas(move |g, _| {
            let t = since.elapsed().as_secs_f32();
            let total = HIGHLIGHT_FOR.as_secs_f32();
            if t >= total {
                return;
            }
            // In, held, out.
            let a = if t < COMING {
                t / COMING
            } else if t > total - GOING {
                (total - t) / GOING
            } else {
                1.0
            };
            let p = theme::palette();
            let mut ring = style::c(p.navigation_base);
            let mut wash = ring;
            ring.a *= a;
            wash.a *= 0.12 * a;
            let (x, y, w, h) = (rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32);
            // (As the kit's spotlight: out from the widget, round its
            // corners, on device pixels.)
            let r = style::snap(g, Bounds::from_corners(point(px(x - OUT.0), px(y - OUT.1)), point(px(x + w + OUT.0), px(y + h + OUT.1))));
            let line = style::hairline(g) * 2.0;
            g.paint_quad(quad(r, px(5.0), wash, line, ring, BorderStyle::Solid));
            let held = t >= COMING && t < total - GOING;
            g.paint_again_within(if held { f64::from(total - GOING - t) } else { 1.0 / 120.0 });
        })
        .paint_key(style::key((since, [rect.x, rect.y, rect.w, rect.h].map(f64::to_bits))));
        root.child(ring.absolute().left(px(0.0)).top(px(0.0)).size_full())
    }
}

/// The ring round what Mike points at.
fn pointing(rect: Rect, since: Instant) -> impl IntoElement + Styled {
    canvas(move |g, _| {
        let t = (since.elapsed().as_secs_f32() / CLOSING_IN).min(1.0);
        // (Fast at first, slow as it arrives.)
        let left = (1.0 - t).powi(3);
        let mut ring = style::c(theme::palette().navigation_base);
        let mut wash = ring;
        ring.a *= 1.0 - left;
        wash.a *= 0.18 * (1.0 - left);
        let (x, y, w, h) = (rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32);
        let (out_x, out_y) = (OUT.0 + 1.0 + FROM * left, OUT.1 + 1.0 + FROM * left);
        let r = style::snap(g, Bounds::from_corners(point(px(x - out_x), px(y - out_y)), point(px(x + w + out_x), px(y + h + out_y))));
        g.paint_quad(quad(r, px(6.0), wash, style::hairline(g) * 4.0, ring, BorderStyle::Solid));
        if t < 1.0 {
            g.paint_again_within(1.0 / 120.0);
        }
    })
    .paint_key(style::key((since, [rect.x, rect.y, rect.w, rect.h].map(f64::to_bits))))
}

/// Opens the layer over the whole screen, as `begin` has it: lighting
/// where Mike acts, or pointing at something.
pub fn open(cx: &mut WindowCx, begin: impl FnOnce(&mut Highlight, &mut Cx<Highlight>) + 'static) -> Option<LocalWindow<Highlight>> {
    // (Over everything, the whole of the screen whatever keeps room along
    // its edges: its points are the screen's, as `olo-screen` gives them.)
    let options = WindowOptions::new("Mike’s highlight", 1.0, 1.0).no_panel().layer("mike-highlight", LayerShellLayer::Overlay, (true, true, true, true)).layer_options(|l| {
        l.exclusive_zone = -1;
        l.keyboard = LayerKeyboard::None;
    });
    olo_kit::open_window_here(cx, options, move |cx| {
        // No input at all: every click goes to what is under it.
        cx.set_input_region(Some(Vec::new()));
        let mut h = Highlight { lit: None, mark: None, n: 0 };
        begin(&mut h, cx);
        h
    })
}
