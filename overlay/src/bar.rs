//! The bar: what Mike does, at the top of the screen it acts on. Panels
//! one under another, each a BeOS panel floating over everything (as the
//! command palette's): a question, suggestions, an answer, the jobs, the
//! budget's warning, and last the status line, so that the line which
//! comes and goes with every command moves nothing above it.
//!
//! It's a layer surface as wide and tall as its panels, centred at the
//! top of the screen. It takes no keys, and only its buttons take clicks:
//! anywhere else a click goes to the window under it (its input region).
//! With nothing to show it shows nothing, a point square and clear.
//!
//! It never stands between Mike and what Mike acts on. A highlight under
//! it moves it to the foot of the screen at once (its panels the other
//! way up there), until 3 s after the last highlight under it; one under
//! it there too lets clicks through its buttons for that time. Both are
//! done as Mike's line is read, before the outline is drawn: Mike clicks
//! within about 50 ms of its highlight, and the next frame may be later.

use olo_kit::tr;
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

use olo_kit::{
    Bounds, Cx, Element, FontWeight, Hsla, LocalWindow, ParentElement as _, Pixels, Point, Size, StrikethroughStyle, Styled as _, TextAlign, TextRun, View, agent, canvas, div, icons, metrics as m,
    palette::{self, Palette, mix},
    para::Para,
    point, px, size,
    style::{self, Align},
    theme,
    widgets::{self, Button, DEFAULT_RING, Light, SMALL_BUTTON_HEIGHT, Tone, button_width},
};

use pulldown_cmark::Alignment;

use crate::{
    columns::{CELL, columns},
    highlight::{self, Highlight},
    markdown::{self, Part, Span, Spans},
    model::{self, Chosen, Model},
    protocol::{Event, JobState, Microphone, Rect, Source, State},
    server::Heard,
};

/// The width of the cards and the jobs' panel (points): a quote's lines
/// at about seventy letters, a job's line with room for its step.
const WIDE: f32 = 480.0;
/// A line's row: a small button's height and room above and below it.
const ROW: f32 = SMALL_BUTTON_HEIGHT + 2.0 * m::TIGHT;
/// A job's row: its title and figures, and under them what it does now.
const JOB_ROW: f32 = 2.0 * JOB_LINE + 2.0 * m::TIGHT;
/// Each of its two lines ([`style::line_row`] of the plain size).
const JOB_LINE: f32 = 18.0;
/// Words in from a panel's sides and top.
const PAD: f32 = m::SPACING;
/// A mark or an icon before a line's words.
const MARK: f32 = 16.0;
/// A job's turning ring, in the mark's square.
const RING: f32 = 14.0;
/// From a panel's right edge to its buttons' faces: a default button's
/// ring in the panel's padding, the faces of the others lined up with it.
const BUTTONS_RIGHT: f32 = PAD + DEFAULT_RING;
/// Where a panel's words start: after the mark.
const TEXT_X: f32 = PAD + MARK + m::MARK_GAP;
/// Between one panel and the next (room for the shadow of the one above).
const GAP: f32 = 8.0;
/// Above a card's quieter lines (its sources, a note).
const DETAIL_GAP: f32 = 4.0;
/// Room round the panels for their shadow (`style::soft_shadow` reaches
/// six points out at the sides, three above and nine below).
const SIDE: f32 = 8.0;
const ABOVE: f32 = 4.0;
const BELOW: f32 = 10.0;
/// From the top of the screen to the surface: the first panel is
/// `MARGIN + ABOVE` under it. (None at the foot, where the room for the
/// last panel's shadow keeps it `BELOW` off the edge.)
pub const MARGIN: i32 = 4;
/// Where the bar sits (the edges it's anchored to: top, bottom, left,
/// right): at the top of the screen, or at its foot while Mike acts
/// under the top.
pub const TOP: (bool, bool, bool, bool) = (true, false, false, false);
const FOOT: (bool, bool, bool, bool) = (false, true, false, false);
/// Placed against the screen's own edges, over whatever another layer
/// keeps along them (Deskbar as a row): where the bar is must be known
/// exactly to get out of Mike's way.
pub const ZONE: i32 = -1;
/// How long the bar stays out of the way after the last highlight
/// under it.
const ASIDE_FOR: Duration = Duration::from_secs(3);
/// The mark of a microphone that stays open while Mike waits, and the
/// room round it in its own panel.
const SMALL_MARK: f32 = 12.0;
const SMALL_PAD: f32 = 4.0;
/// The most lines of a suggestion's or an answer's text; the rest is cut
/// with "…" (agents read it whole).
const TEXT_LINES: usize = 8;
/// The most lines of a question.
const QUESTION_LINES: usize = 3;
/// At most in a card with a table, its rows among them, and in a cell.
const TABLE_LINES: usize = 14;
const CELL_LINES: usize = 2;
/// A job's plan as a bar: its width and height.
const PLAN_BAR: (f32, f32) = (40.0, 8.0);
/// The budget's bar.
const BUDGET_BAR: (f32, f32) = (64.0, 8.0);

#[derive(Clone)]
pub enum Msg {
    Heard(Heard),
    /// The person chose on a card (its connection's, its id).
    Chose(u64, u64, Chosen),
    /// The person pressed a job's Stop (its connection's, its id).
    Stop(u64, u64),
    /// A fade starts or ends, or the bar goes back up or takes clicks
    /// again (by the timer numbered so).
    Due(u64),
}

pub struct Bar {
    model: Model,
    /// Where each connection's clicks go.
    clicks: HashMap<u64, mpsc::Sender<Event>>,
    /// The surface's size and the parts that take clicks, as last asked.
    size: (f32, f32),
    region: Vec<[f32; 4]>,
    /// The timer for the next of those: when, and its number.
    due: (Option<Instant>, u64),
    /// At the foot of the screen until then: Mike acted under the top.
    aside: Option<Instant>,
    /// Clicks go through its buttons until then: Mike acted under the
    /// bar at the foot too.
    through: Option<Instant>,
    /// The panels laid out, by what they show: kept while it doesn't change.
    laid: HashMap<u64, Rc<Panel>>,
    /// Mike's outline round where it acts, and its mark round what it points
    /// at, on a layer of their own.
    highlight: Option<LocalWindow<Highlight>>,
    /// The mark as that layer has it.
    marked: Option<Rect>,
}

impl Bar {
    pub fn new() -> Bar {
        Bar { model: Model::default(), clicks: HashMap::new(), size: (0.0, 0.0), region: Vec::new(), due: (None, 0), aside: None, through: None, laid: HashMap::new(), highlight: None, marked: None }
    }

    /// What the person chose, to the Mike on connection `owner`.
    fn tell(&mut self, owner: u64, event: Event) {
        if let Some(to) = self.clicks.get(&owner)
            && to.send(event).is_err()
        {
            self.clicks.remove(&owner);
        }
    }

    /// The timer for the next change the bar makes by itself (a fade
    /// starts or ends, the bar goes back up, its buttons take clicks
    /// again), if it isn't set for then. Nothing else wakes the bar: a
    /// fading panel draws its fade.
    fn schedule(&mut self, cx: &mut Cx<Self>) {
        let now = Instant::now();
        let next = [self.model.next_change(now), self.aside, self.through].into_iter().flatten().filter(|t| *t > now).min();
        if next == self.due.0 {
            return;
        }
        self.due.0 = next;
        self.due.1 += 1;
        if let Some(at) = next {
            cx.after(at.saturating_duration_since(Instant::now()) + Duration::from_millis(1), Msg::Due(self.due.1));
        }
    }

    /// Lights where Mike acts, on the highlight's own layer (opened when
    /// it's first wanted, and again once it has closed itself), the bar
    /// out of the way first.
    fn light(&mut self, cx: &mut Cx<Self>) {
        let Some((rect, since)) = self.model.highlight.take() else { return };
        self.step_aside(rect, cx);
        if let Some(window) = &self.highlight
            && window.update(cx, |h, cx| h.light(rect, since, cx)).is_some()
        {
            return;
        }
        self.highlight = highlight::open(cx, move |h, cx| h.light(rect, since, cx));
    }

    /// Puts the mark where Mike points now, or takes it away, the bar out of
    /// its way for as long as it stands.
    fn point(&mut self, cx: &mut Cx<Self>) {
        let mark = self.model.mark.map(|(_, rect)| rect);
        if mark == self.marked {
            return;
        }
        self.marked = mark;
        self.clear_of_mark(cx);
        if let Some(window) = &self.highlight
            && window.update(cx, |h, cx| h.mark(mark, cx)).is_some()
        {
            return;
        }
        if mark.is_some() {
            self.highlight = highlight::open(cx, move |h, cx| h.mark(mark, cx));
        }
    }

    /// Keeps the bar at the foot of the screen while the mark is under where
    /// it is at the top. Its buttons keep their clicks: a mark stands too
    /// long to go without them.
    fn clear_of_mark(&mut self, cx: &mut Cx<Self>) {
        let Some(rect) = self.marked else { return };
        let Some(screen) = cx.display_bounds().or_else(|| olo_kit::displays().first().copied()) else { return };
        if !self.covers(rect, screen.size, false) {
            return;
        }
        if self.aside.is_none() {
            cx.set_layer_place(FOOT, ZONE);
        }
        let until = Instant::now() + ASIDE_FOR;
        self.aside = Some(self.aside.map_or(until, |a| a.max(until)));
    }

    /// Gets out of the way of `rect` (screen points), where Mike is about
    /// to click or type: under the bar at the top, the bar moves to the
    /// foot and stays there until `ASIDE_FOR` after the last highlight
    /// under it; under it there too, its buttons let clicks through for
    /// that time. Each takes effect as it's asked (app_server is told at
    /// once, not with the next frame), and the bar's next frame lays the
    /// panels out for where it is.
    fn step_aside(&mut self, rect: Rect, cx: &mut Cx<Self>) {
        let Some(screen) = cx.display_bounds().or_else(|| olo_kit::displays().first().copied()) else { return };
        let at_foot = self.aside.is_some();
        let under_top = self.covers(rect, screen.size, false);
        let under_foot = self.covers(rect, screen.size, true);
        if !under_top && !(at_foot && under_foot) {
            return;
        }
        let until = Instant::now() + ASIDE_FOR;
        self.aside = Some(until);
        if !at_foot {
            cx.set_layer_place(FOOT, ZONE);
        }
        if under_foot {
            self.through = Some(until);
            if !self.region.is_empty() {
                self.region.clear();
                cx.set_input_region(Some(Vec::new()));
            }
        }
    }

    /// Whether `rect` (screen points), with the outline drawn round it,
    /// falls under one of the bar's panels: the bar at the top of a
    /// screen `screen` big, or at its foot.
    fn covers(&mut self, rect: Rect, screen: Size<Pixels>, foot: bool) -> bool {
        let plan = plan(&self.model, &mut self.laid, foot);
        let (w, h) = (f32::from(screen.width), f32::from(screen.height));
        // (Centred, as app_server places a layer anchored to neither side.)
        let x0 = ((w - plan.size.0) / 2.0).floor();
        let y0 = if foot { h - plan.size.1 } else { MARGIN as f32 };
        let (rx, ry) = highlight::REACH;
        let [left, top, right, bottom] = [rect.x - rx, rect.y - ry, rect.x + rect.w + rx, rect.y + rect.h + ry].map(|v| v as f32);
        plan.panels.iter().any(|p| {
            let r = p.rect;
            x0 + f32::from(r.left()) < right && left < x0 + f32::from(r.right()) && y0 + f32::from(r.top()) < bottom && top < y0 + f32::from(r.bottom())
        })
    }
}

impl View for Bar {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        let now = Instant::now();
        match message {
            Msg::Heard(Heard::Connected(n, to)) => {
                self.clicks.insert(n, to);
                return;
            }
            Msg::Heard(Heard::Line(n, line)) => {
                self.model.apply(*line, now, n);
                self.light(cx);
                self.point(cx);
                // (What the line put in the bar may reach over the mark.)
                self.clear_of_mark(cx);
            }
            Msg::Heard(Heard::Gone(n)) => {
                self.clicks.remove(&n);
                self.model.disconnected(n);
                self.point(cx);
            }
            Msg::Chose(owner, id, chosen) => {
                let event = match chosen {
                    Chosen::Accept => Event::Accept(id),
                    Chosen::Another => Event::Another(id),
                    Chosen::Reject => Event::Reject(id),
                };
                self.tell(owner, event);
                self.model.choose(owner, id, chosen);
            }
            Msg::Stop(owner, id) => {
                self.tell(owner, Event::Stop(id));
                self.model.stop(owner, id);
            }
            Msg::Due(n) => {
                if n != self.due.1 {
                    return;
                }
                self.due.0 = None;
                self.model.expire(now);
                self.clear_of_mark(cx);
                if self.through.is_some_and(|t| t <= now) {
                    self.through = None;
                }
                if self.aside.is_some_and(|t| t <= now) {
                    self.aside = None;
                    cx.set_layer_place(TOP, ZONE);
                }
            }
        }
        self.schedule(cx);
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let plan = plan(&self.model, &mut self.laid, self.aside.is_some());
        // The surface as big as its panels; clicks taken by its buttons
        // alone (none: every click goes through), and by none while Mike
        // acts under them.
        if plan.size != self.size {
            self.size = plan.size;
            cx.resize_window(size(px(plan.size.0), px(plan.size.1)));
        }
        let region: Vec<[f32; 4]> = if self.through.is_some() { Vec::new() } else { plan.buttons.iter().map(|b| b.takes).collect() };
        if region != self.region {
            self.region = region;
            cx.set_input_region(Some(self.region.iter().map(|[x, y, w, h]| Bounds::new(point(px(*x), px(*y)), size(px(*w), px(*h)))).collect()));
        }
        let mut root = div().relative().w(px(plan.size.0)).h(px(plan.size.1));
        let now = Instant::now();
        for placed in &plan.panels {
            let (rect, panel) = (placed.rect, placed.panel.clone());
            // (Drawn again when its fade starts: the timer for it wakes the
            // bar, and the fade draws itself out.)
            let key = key_of((placed.key, panel.until().is_some_and(|u| now >= u)));
            // (Drawn with the room round it for its shadow.)
            let room = Bounds::from_corners(point(rect.left() - px(SIDE), rect.top() - px(ABOVE)), point(rect.right() + px(SIDE), rect.bottom() + px(BELOW)));
            let drawing = canvas(move |g, b| {
                let r = Bounds::new(b.origin + point(px(SIDE), px(ABOVE)), rect.size);
                paint_panel(g, r, &panel);
            })
            .paint_key(key)
            .absolute()
            .left(room.left())
            .top(room.top())
            .w(room.size.width)
            .h(room.size.height);
            root = root.child(drawing);
        }
        for (at, light) in &plan.rings {
            let ring = match light {
                None => widgets::turning_of(RING),
                Some(l) => widgets::ring_of(*l, RING),
            };
            root = root.child(div().absolute().left(px(at.0)).top(px(at.1)).w(px(RING)).h(px(RING)).child(ring));
        }
        for b in &plan.buttons {
            let msg = b.msg.clone();
            let mut button = Button::new(b.label).id(b.id.clone()).small().default(b.default).enabled(b.enabled).on_click(cx.msg(msg));
            if let Some(value) = &b.value {
                button = button.agent_value(value.clone());
            }
            if b.working {
                button = button.working(None);
            }
            root = root.child(div().absolute().left(px(b.at.0)).top(px(b.at.1)).child(button));
        }
        root
    }
}

/// A panel, laid out: what it shows and where its parts go, relative to
/// its top left.
enum Panel {
    /// What Mike does now; at its end a small mark while the microphone
    /// stays open (a listening line has its own).
    Status { state: State, words: String, until: Option<Instant>, open: bool },
    /// The microphone stays open and there's no line to say so.
    Microphone(Microphone),
    Jobs { rows: Vec<JobRow>, more: usize },
    Card(Card),
    Budget { spent: f64, day: f64, until: Instant },
}

impl Panel {
    /// When it starts to fade, for what fades by itself.
    fn until(&self) -> Option<Instant> {
        match self {
            Panel::Status { until, .. } => *until,
            Panel::Card(c) => c.until,
            Panel::Budget { until, .. } => Some(*until),
            Panel::Jobs { .. } | Panel::Microphone(_) => None,
        }
    }
}

struct JobRow {
    title: String,
    /// What it does now, or what it waits for.
    line: String,
    plan: (usize, usize),
    seconds: u64,
    at: Instant,
    counting: bool,
    cost: f64,
}

/// A card: an icon and its first words (a heading, a question, an
/// answer), words under them, and quieter lines under those.
struct Card {
    icon: &'static str,
    /// What it is, for agents: "Suggestion", "Answer", "Question".
    role: &'static str,
    /// None when its body comes at once (an answer).
    first: Option<Block>,
    /// Under the first, a suggestion's text, or an answer.
    body: Vec<Body>,
    /// Lines in the detail size: its sources, a note on what it is, and
    /// what to do (“Say your answer.”).
    sources: String,
    note: Option<String>,
    hint: Option<String>,
    height: f32,
    /// Shown until then, then faded (an answer).
    until: Option<Instant>,
}

/// Words beside a card's icon: one line in bold (a heading), or wrapped
/// to `lines` at most.
struct Block {
    text: Spans,
    lines: usize,
}

/// Of a card's text: words, wrapped to so many lines at most, or a table.
enum Body {
    Words(Spans, usize),
    Table(Table),
}

/// A table on a card: as many of its rows as there is room for, the first its
/// header, how high each is, and how wide each column.
struct Table {
    align: Vec<Alignment>,
    columns: Vec<f32>,
    rows: Vec<(Vec<Spans>, f32)>,
}

impl Block {
    fn heading(text: String) -> Block {
        Block::bold(text, 1)
    }

    fn bold(text: String, lines: usize) -> Block {
        Block { text: vec![Span { text, bold: true, ..Span::default() }], lines }
    }
}

/// A panel placed on the surface.
struct Placed {
    rect: Bounds<Pixels>,
    panel: Rc<Panel>,
    key: u64,
}

/// A kit button placed on the surface.
struct ButtonAt {
    label: &'static str,
    id: String,
    at: (f32, f32),
    /// Where it takes clicks (its face, and its ring if it's the default).
    takes: [f32; 4],
    default: bool,
    enabled: bool,
    working: bool,
    value: Option<String>,
    msg: Msg,
}

/// A panel in the stack, before it's placed: its width and height, and
/// its buttons and rings relative to it.
struct Stacked {
    key: u64,
    panel: Rc<Panel>,
    w: f32,
    h: f32,
    buttons: Vec<ButtonAt>,
    rings: Vec<((f32, f32), Option<Light>)>,
}

/// What the bar shows, laid out.
struct Plan {
    size: (f32, f32),
    panels: Vec<Placed>,
    /// Rings that turn (None) or stand in a light's colour, by their top left.
    rings: Vec<((f32, f32), Option<Light>)>,
    buttons: Vec<ButtonAt>,
}

fn key_of(parts: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

fn font(bold: bool) -> olo_kit::Font {
    style::ui_font(if bold { FontWeight::BOLD } else { FontWeight::NORMAL })
}

fn width_of(text: &str, size: f32, bold: bool) -> f32 {
    f32::from(style::text_width(text.to_owned(), size, font(bold))).ceil()
}

/// On the two-point grid, up.
fn even(v: f32) -> f32 {
    (v / 2.0).ceil() * 2.0
}

/// What Mike heard, in quotes, cut at its start (the newest words are
/// what matters) to fit `room`.
fn heard(words: &str, room: f32) -> String {
    let whole = format!("“{}”", words.trim());
    if width_of(&whole, style::PLAIN_SIZE, false) <= room {
        return whole;
    }
    let words: Vec<&str> = words.split_whitespace().collect();
    for from in 1..words.len() {
        let cut = format!("“…{}”", words[from..].join(" "));
        if width_of(&cut, style::PLAIN_SIZE, false) <= room {
            return cut;
        }
    }
    format!("“…{}”", words.last().copied().unwrap_or_default())
}

/// `m:ss`, or `h:mm:ss` past an hour (as a recording's clock).
fn clock(s: u64) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Dollars: to a tenth of a cent under ten cents, else to a cent (and
/// nothing spent as $0.00).
fn dollars(v: f64) -> String {
    if v > 0.0 && v < 0.1 { format!("${v:.3}") } else { format!("${v:.2}") }
}

/// A source as a person reads it on a card: the site it's from, else its title.
fn source_name(s: &Source) -> String {
    let host = s.url.split("://").nth(1).and_then(|rest| rest.split(['/', '?', '#']).next()).map(|h| h.trim_start_matches("www.").to_owned());
    host.filter(|h| !h.is_empty()).unwrap_or_else(|| s.title.trim().to_owned())
}

fn sources_line(sources: &[Source]) -> String {
    let names: Vec<String> = sources.iter().map(source_name).filter(|n| !n.is_empty()).collect();
    if names.is_empty() { String::new() } else { tr!("Sources: {}", names.join(" · ")) }
}

/// The room a card's words have.
const TEXT_W: f32 = WIDE - TEXT_X - PAD;

/// `text` in `ink`, wrapped to `wide`, `lines` at most.
fn wrapped(text: &[Span], wide: f32, lines: usize, ink: Hsla) -> Para {
    let runs: Vec<TextRun> = text
        .iter()
        .filter(|s| !s.text.is_empty())
        .map(|s| {
            let weight = if s.bold { FontWeight::BOLD } else { FontWeight::NORMAL };
            let font = if s.code { style::mono_font(weight) } else { style::ui_font(weight) };
            TextRun {
                len: s.text.len(),
                font: if s.italic { font.italic() } else { font },
                color: ink,
                background_color: None,
                underline: None,
                strikethrough: s.strike.then(|| StrikethroughStyle { thickness: px(1.0), color: None }),
                size: s.code.then(|| px(style::PLAIN_SIZE - 0.5)),
            }
        })
        .collect();
    let whole: String = text.iter().map(|s| s.text.as_str()).collect();
    Para::new(&whole, style::PLAIN_SIZE, &runs, wide, Some(lines))
}

fn plainly(text: &str) -> Spans {
    vec![Span { text: text.to_owned(), ..Span::default() }]
}

/// A header's words are bold.
fn in_bold(text: &[Span]) -> Spans {
    text.iter().map(|s| Span { bold: true, ..s.clone() }).collect()
}

/// `parts` as a card has room for them, and whether a table, or some of its
/// rows, had to be left out.
fn fitted(parts: Vec<Part>) -> (Vec<Body>, bool) {
    let line = style::line_row(style::PLAIN_SIZE);
    let clear = Hsla::default();
    let mut left = if parts.iter().any(|p| matches!(p, Part::Table(..))) { TABLE_LINES } else { TEXT_LINES };
    let (mut body, mut cut) = (Vec::new(), false);
    for part in parts {
        match part {
            Part::Words(_) if left == 0 => {}
            Part::Words(text) => {
                let most = left.min(TEXT_LINES);
                left = left.saturating_sub((wrapped(&text, TEXT_W, most, clear).h / line).round() as usize);
                body.push(Body::Words(text, most));
            }
            Part::Table(align, rows) => {
                let Some(columns) = columns(&rows, TEXT_W, |s, bold| wrapped(&if bold { in_bold(s) } else { s.to_vec() }, WIDE * 100.0, 1, clear).w) else {
                    cut = true;
                    continue;
                };
                let all = rows.len();
                let mut shown: Vec<(Vec<Spans>, f32)> = Vec::new();
                for row in rows {
                    let high = row.iter().zip(&columns).map(|(s, w)| wrapped(s, w - 2.0 * CELL.0, CELL_LINES, clear).h).fold(line, f32::max);
                    let lines = (high / line).round() as usize;
                    if lines > left {
                        break;
                    }
                    left -= lines;
                    shown.push((row, high + 2.0 * CELL.1));
                }
                cut |= shown.len() < all;
                // (A header alone says nothing.)
                if shown.len() > 1 {
                    body.push(Body::Table(Table { align, columns, rows: shown }));
                }
            }
        }
    }
    (body, cut)
}

/// How high that is, with what is between it.
fn body_height(body: &[Body]) -> f32 {
    let own = |b: &Body| match b {
        Body::Words(text, lines) => wrapped(text, TEXT_W, *lines, Hsla::default()).h.max(style::line_row(style::PLAIN_SIZE)),
        Body::Table(t) => t.rows.iter().map(|(_, h)| h).sum(),
    };
    body.iter().map(own).sum::<f32>() + m::TIGHT * body.len().saturating_sub(1) as f32
}

fn card_height(c: &Card) -> f32 {
    let line = style::line_row(style::PLAIN_SIZE);
    let detail = style::line_row(style::DETAIL_SIZE);
    let first = c.first.as_ref().map_or(0.0, |f| if f.lines > 1 { wrapped(&f.text, TEXT_W, f.lines, Hsla::default()).h.max(line) } else { line });
    let between = if c.first.is_some() && !c.body.is_empty() { m::TIGHT } else { 0.0 };
    let mut h = PAD + first + between + body_height(&c.body);
    let details = [!c.sources.is_empty(), c.note.is_some(), c.hint.is_some()].into_iter().filter(|d| *d).count();
    if details > 0 {
        h += DETAIL_GAP + detail * details as f32;
    }
    even(h + PAD)
}

/// The panels for what the model shows, in their order, reusing those
/// laid out before whose contents are the same. At the foot of the
/// screen (`foot`) the order is the other way up, so that there too the
/// status line, which comes and goes, moves nothing else.
fn plan(model: &Model, laid: &mut HashMap<u64, Rc<Panel>>, foot: bool) -> Plan {
    let mut kept = HashMap::new();
    let mut lay = |key: u64, make: &mut dyn FnMut() -> Panel| -> (u64, Rc<Panel>) {
        let panel = laid.remove(&key).unwrap_or_else(|| Rc::new(make()));
        kept.insert(key, panel.clone());
        (key, panel)
    };
    let mut stack: Vec<Stacked> = Vec::new();

    if let Some((_, ask)) = &model.ask {
        let (key, panel) = lay(key_of(("ask", &ask.question)), &mut || {
            let mut c = Card {
                icon: "message-reply",
                role: "Question",
                first: Some(Block::bold(markdown::plain(&ask.question), QUESTION_LINES)),
                body: Vec::new(),
                sources: String::new(),
                note: None,
                hint: Some(tr!("Say your answer.").to_owned()),
                height: 0.0,
                until: None,
            };
            c.height = card_height(&c);
            Panel::Card(c)
        });
        let h = if let Panel::Card(c) = &*panel { c.height } else { 0.0 };
        stack.push(Stacked { key, panel, w: WIDE, h, buttons: Vec::new(), rings: Vec::new() });
    }

    for s in &model.suggestions {
        let heading = s.job.and_then(|j| model.jobs.iter().find(|k| k.owner == s.owner && k.id == j)).map(|j| j.name()).unwrap_or_else(|| tr!("Suggestion").to_owned());
        let sources = sources_line(&s.sources);
        let key = key_of(("suggestion", &heading, &s.text, &sources, &s.note));
        let (key, panel) = lay(key, &mut || {
            // What goes in the document is shown as it is. Only a table
            // can't be read that way, and it is drawn.
            let text = s.text.trim();
            let table = markdown::has_table(text);
            let (body, cut) = fitted(if table { markdown::parts(text) } else { vec![Part::Words(plainly(text))] });
            let hint = [table.then(|| tr!("It goes in as Markdown.")), cut.then(|| tr!("The rest is in Mike’s window."))];
            let mut c = Card {
                icon: "idea",
                role: "Suggestion",
                first: Some(Block::heading(heading.clone())),
                body,
                sources: sources.clone(),
                note: s.note.clone().filter(|n| !n.trim().is_empty()),
                hint: table.then(|| hint.into_iter().flatten().collect::<Vec<_>>().join(" ")),
                height: 0.0,
                until: None,
            };
            c.height = card_height(&c) + m::TIGHT + SMALL_BUTTON_HEIGHT;
            Panel::Card(c)
        });
        let h = if let Panel::Card(c) = &*panel { c.height } else { 0.0 };
        // Its buttons along its foot, at the right, the default last (as
        // BeOS sets an alert's), lined up by its ring.
        let choices = [(tr!("No"), Chosen::Reject), (tr!("Another One"), Chosen::Another), (tr!("Put It In"), Chosen::Accept)];
        let top = h - PAD - SMALL_BUTTON_HEIGHT;
        let mut right = WIDE - BUTTONS_RIGHT;
        let mut buttons = Vec::new();
        for &(label, chosen) in choices.iter().rev() {
            let w = button_width(label, true);
            let x = right - w;
            let default = chosen == Chosen::Accept;
            let ring = if default { DEFAULT_RING } else { 0.0 };
            buttons.push(ButtonAt {
                label,
                id: format!("{label}-{}-{}", s.owner, s.id),
                at: (x, top),
                takes: [x - ring, top - ring, w + 2.0 * ring, SMALL_BUTTON_HEIGHT + 2.0 * ring],
                default,
                enabled: s.chosen.is_none(),
                working: s.chosen == Some(Chosen::Another) && chosen == Chosen::Another,
                value: Some(heading.clone()),
                msg: Msg::Chose(s.owner, s.id, chosen),
            });
            right = x - m::TIGHT - ring;
        }
        buttons.reverse();
        stack.push(Stacked { key, panel, w: WIDE, h, buttons, rings: Vec::new() });
    }

    if let Some(a) = &model.answer {
        let sources = sources_line(&a.sources);
        let (key, panel) = lay(key_of(("answer", &a.text, &sources, a.until)), &mut || {
            let (mut body, cut) = fitted(markdown::parts(&a.text));
            if body.is_empty() {
                body.push(Body::Words(plainly(tr!("A table")), 1));
            }
            let mut c = Card {
                icon: "message",
                role: "Answer",
                first: None,
                body,
                sources: sources.clone(),
                note: None,
                hint: cut.then(|| tr!("Say “show me the rest” for the table.").to_owned()),
                height: 0.0,
                until: Some(a.until),
            };
            c.height = card_height(&c);
            Panel::Card(c)
        });
        let h = if let Panel::Card(c) = &*panel { c.height } else { 0.0 };
        stack.push(Stacked { key, panel, w: WIDE, h, buttons: Vec::new(), rings: Vec::new() });
    }

    if !model.jobs.is_empty() {
        // (Those waiting for the person first, an answer or a “go on”, so
        // that they show; the rest in the order they came.)
        let mut shown: Vec<&model::Job> = model.jobs.iter().collect();
        shown.sort_by_key(|j| !matches!(j.state, JobState::Asking | JobState::Paused));
        shown.truncate(model::JOBS_SHOWN);
        let more = model.jobs.len() - shown.len();
        let stop_w = button_width(tr!("Stop"), true);
        let key = key_of((
            "jobs",
            shown.iter().map(|j| (j.owner, j.id, &j.title, &j.now, &j.plan, j.done, j.seconds, j.at, j.cost.to_bits(), format!("{:?}", j.state), j.stopping)).collect::<Vec<_>>(),
            more,
        ));
        let (key, panel) = lay(key, &mut || {
            let rows = shown
                .iter()
                .map(|j| JobRow {
                    title: j.name(),
                    line: j.line(),
                    plan: (j.done.min(j.plan.len()), j.plan.len()),
                    seconds: j.seconds,
                    at: j.at,
                    counting: j.running(),
                    cost: j.cost,
                })
                .collect();
            Panel::Jobs { rows, more }
        });
        let h = JOB_ROW * shown.len() as f32 + if more > 0 { ROW } else { 0.0 };
        let mut buttons = Vec::new();
        let mut rings = Vec::new();
        for (k, j) in shown.iter().enumerate() {
            let top = JOB_ROW * k as f32;
            let at = (WIDE - BUTTONS_RIGHT - stop_w, top + (JOB_ROW - SMALL_BUTTON_HEIGHT) / 2.0);
            buttons.push(ButtonAt {
                label: tr!("Stop"),
                id: format!("stop-{}-{}", j.owner, j.id),
                at,
                takes: [at.0, at.1, stop_w, SMALL_BUTTON_HEIGHT],
                default: false,
                enabled: !j.stopping,
                working: false,
                value: Some(j.name()),
                msg: Msg::Stop(j.owner, j.id),
            });
            let light = match j.state {
                JobState::Paused => Some(Light::Off),
                JobState::Asking => Some(Light::Waiting),
                _ if j.stopping => Some(Light::Off),
                _ => None,
            };
            rings.push(((PAD + (MARK - RING) / 2.0, top + m::TIGHT + (JOB_LINE - RING) / 2.0), light));
        }
        stack.push(Stacked { key, panel, w: WIDE, h, buttons, rings });
    }

    if let Some(b) = &model.budget {
        let words = budget_words(b.spent, b.day);
        let width =
            even(PAD + MARK + m::MARK_GAP + width_of(&words, style::PLAIN_SIZE, false) + m::LABEL_GAP + BUDGET_BAR.0 + m::MARK_GAP + width_of("100%", style::DETAIL_SIZE, false) + PAD).min(WIDE);
        let (key, panel) = lay(key_of(("budget", b.spent.to_bits(), b.day.to_bits(), b.until, width.to_bits())), &mut || Panel::Budget { spent: b.spent, day: b.day, until: b.until });
        stack.push(Stacked { key, panel, w: width, h: ROW, buttons: Vec::new(), rings: Vec::new() });
    }

    if let Some(s) = &model.status {
        let room = WIDE - TEXT_X - PAD;
        let words = match s.state {
            State::Listening if s.text.trim().is_empty() => tr!("Listening…").to_owned(),
            State::Listening | State::Deciding => heard(&s.text, room),
            _ => s.text.trim().to_owned(),
        };
        let open = model.microphone.is_some() && s.state != State::Listening;
        let mark = if open { m::MARK_GAP + SMALL_MARK } else { 0.0 };
        let width = even(TEXT_X + width_of(&words, style::PLAIN_SIZE, false) + mark + PAD).min(WIDE);
        let (key, panel) = lay(key_of(("status", format!("{:?}", s.state), &words, width.to_bits(), s.until, open)), &mut || Panel::Status { state: s.state, words: words.clone(), until: s.until, open });
        let rings = if matches!(s.state, State::Deciding | State::Acting) { vec![((PAD + (MARK - RING) / 2.0, (ROW - RING) / 2.0), None)] } else { Vec::new() };
        stack.push(Stacked { key, panel, w: width, h: ROW, buttons: Vec::new(), rings });
    } else if let Some((_, mark)) = model.microphone {
        // (In the status line's place, so that the line comes and goes
        // without moving anything.)
        let side = if mark == Microphone::Waiting { SMALL_MARK + 2.0 * SMALL_PAD } else { ROW };
        let (key, panel) = lay(key_of(("microphone", format!("{mark:?}"))), &mut || Panel::Microphone(mark));
        stack.push(Stacked { key, panel, w: side, h: side, buttons: Vec::new(), rings: Vec::new() });
    }

    *laid = kept;
    if foot {
        stack.reverse();
    }
    if stack.is_empty() {
        return Plan { size: (1.0, 1.0), panels: Vec::new(), rings: Vec::new(), buttons: Vec::new() };
    }
    let widest = stack.iter().map(|s| s.w).fold(0.0, f32::max);
    let width = widest + 2.0 * SIDE;
    let mut y = ABOVE;
    let mut plan = Plan { size: (0.0, 0.0), panels: Vec::new(), rings: Vec::new(), buttons: Vec::new() };
    for Stacked { key, panel, w, h, buttons, rings } in stack {
        // (Centred, on a whole point.)
        let x = ((width - w) / 2.0).floor();
        plan.panels.push(Placed { rect: Bounds::new(point(px(x), px(y)), size(px(w), px(h))), panel, key });
        for mut b in buttons {
            b.at = (x + b.at.0, y + b.at.1);
            b.takes = [x + b.takes[0], y + b.takes[1], b.takes[2], b.takes[3]];
            plan.buttons.push(b);
        }
        for ((rx, ry), light) in rings {
            plan.rings.push(((x + rx, y + ry), light));
        }
        y += h + GAP;
    }
    plan.size = (width, even(y - GAP + BELOW));
    plan
}

fn budget_words(spent: f64, day: f64) -> String {
    if spent >= day { tr!("Today’s budget is spent: {} of {}", dollars(spent), dollars(day)) } else { tr!("Today: {} of {} spent", dollars(spent), dollars(day)) }
}

/// A BeOS panel floating over everything, as the command palette's: a
/// soft shadow, the panel, its frame and its bevel.
fn panel_back(g: &mut olo_kit::Painter, r: Bounds<Pixels>, p: &Palette) {
    style::soft_shadow(g, r, p);
    style::fill_rect(g, r, style::c(p.panel_background));
    style::frame_rect(g, r, style::tint(p.panel_background, 1.6));
    style::raised(g, style::inset(g, r, 1.0), p);
}

/// Draws a panel at `r`, faded as its time runs out.
fn paint_panel(g: &mut olo_kit::Painter, r: Bounds<Pixels>, panel: &Panel) {
    let now = Instant::now();
    let until = panel.until();
    let alpha = model::alpha(until, now);
    if alpha <= 0.0 {
        return;
    }
    // (Each step of its fade, once it has begun.)
    if until.is_some_and(|u| now >= u) {
        g.paint_again_within(1.0 / 60.0);
    }
    let draw = |g: &mut olo_kit::Painter| {
        let p = theme::palette();
        panel_back(g, r, &p);
        match panel {
            Panel::Status { state, words, open, .. } => paint_status(g, r, *state, words, *open, &p),
            Panel::Microphone(mark) => paint_microphone(g, r, *mark, &p),
            Panel::Jobs { rows, more } => paint_jobs(g, r, rows, *more, &p, now),
            Panel::Card(c) => paint_card(g, r, c, &p),
            Panel::Budget { spent, day, .. } => paint_budget(g, r, *spent, *day, &p),
        }
    };
    if alpha < 1.0 {
        g.with_element_opacity(Some(alpha), draw);
    } else {
        draw(g);
    }
}

/// The square of a line's mark, its middle on the line's.
fn mark_at(g: &olo_kit::Painter, r: Bounds<Pixels>, mid: Pixels) -> Bounds<Pixels> {
    style::snap_centred(g, point(r.left() + px(PAD + MARK / 2.0), mid), MARK, MARK)
}

/// The mark of a microphone that stays open: small and quiet while Mike
/// waits, as a listening line's while the next words are for it.
fn paint_microphone(g: &mut olo_kit::Painter, r: Bounds<Pixels>, mark: Microphone, p: &Palette) {
    let (side, ink, value) = match mark {
        Microphone::Waiting => (SMALL_MARK, style::secondary_text(p), "Waiting"),
        Microphone::Open => (MARK, style::c(p.panel_text), "Open"),
    };
    let b = style::snap_centred(g, r.center(), side, side);
    microphone(g, b, ink);
    agent::record(g, agent::Node { role: "Status", name: Some("Microphone".into()), value: Some(value.into()), bounds: r, enabled: true, ..Default::default() });
}

fn paint_status(g: &mut olo_kit::Painter, r: Bounds<Pixels>, state: State, words: &str, open: bool, p: &Palette) {
    let mid = style::snap_coord(g, r.center().y);
    let mark = mark_at(g, r, mid);
    let (name, ink) = match state {
        State::Listening => ("Listening", if words == tr!("Listening…") { style::secondary_text(p) } else { style::c(p.panel_text) }),
        State::Deciding => ("Deciding", style::c(p.panel_text)),
        State::Acting => ("Acting", style::c(p.panel_text)),
        State::Done => ("Done", style::c(p.panel_text)),
        State::Failed => ("Failed", style::c(p.panel_text)),
        State::Idle => ("Idle", style::c(p.panel_text)),
    };
    match state {
        State::Listening => microphone(g, mark, style::c(p.panel_text)),
        State::Done => widgets::verdict_mark(g, mark, Tone::Success, RING, p),
        State::Failed => style::stop_mark(g, style::snap_centred(g, mark.center(), RING, RING), p),
        // (Deciding and acting: the turning ring is its own element.)
        _ => {}
    }
    let x = r.left() + px(TEXT_X);
    let mut right = r.right() - px(PAD);
    if open {
        let b = style::snap_centred(g, point(right - px(SMALL_MARK / 2.0), mid), SMALL_MARK, SMALL_MARK);
        microphone(g, b, style::secondary_text(p));
        right -= px(SMALL_MARK + m::MARK_GAP);
    }
    style::label_fit(g, x, mid, Align::Left, words.to_owned(), style::PLAIN_SIZE, font(false), ink, right - x);
    agent::record(g, agent::Node { role: "Status", name: Some(name.into()), value: Some(words.to_owned().into()), bounds: r, enabled: true, ..Default::default() });
}

/// A microphone filling the square `b` (`MARK` or `SMALL_MARK` wide), in `ink`: a round-ended head in
/// a cradle on a stand. Laid out in device pixels, every straight edge on
/// one, at every scale. (Olo's microphone icon is an illustration: at 16
/// pixels it read as a smudge, and as less in the dark look.)
fn microphone(g: &mut olo_kit::Painter, b: Bounds<Pixels>, ink: Hsla) {
    let s = g.scale_factor();
    let dev = |v: f32| (v * s).round();
    let side = dev(f32::from(b.size.width));
    // A stroke; the head's width (the stroke-wide stem centred under it:
    // the difference even) and height; the gap round the head; the stem.
    let k = f32::from(b.size.width) / MARK;
    let t = (1.25 * k * s + 0.25).floor().max(1.0);
    let mut hw = dev(6.0 * k);
    if (hw - t) % 2.0 != 0.0 {
        hw += 1.0;
    }
    let (hh, gap, stem) = (dev(9.0 * k), dev(k).max(1.0), dev(1.5 * k).max(1.0));
    // All of it, from the head's top to the base's foot, centred.
    let tall = hh + gap + t + stem + t;
    let (x0, y0) = ((f32::from(b.left()) * s).round(), (f32::from(b.top()) * s).round());
    let hx = x0 + ((side - hw) / 2.0).floor();
    let hy = y0 + ((side - tall) / 2.0).floor();
    let cx = hx + hw / 2.0;
    let at = |x: f32, y: f32| point(px(x / s), px(y / s));
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(at(x, y), size(px(w / s), px(h / s)));
    g.paint_quad(olo_kit::fill(rect(hx, hy, hw, hh), ink).corner_radii(px(hw / 2.0 / s)));
    // The cradle: from the head's middle down round its foot and up.
    let r = hw / 2.0 + gap + t / 2.0;
    let (top, round) = ((hy + hh / 2.0).floor(), hy + hh - hw / 2.0);
    let mut cradle = olo_kit::PathBuilder::stroke(px(t / s));
    cradle.move_to(at(cx - r, top));
    cradle.line_to(at(cx - r, round));
    cradle.arc_to(point(px(r / s), px(r / s)), px(0.0), false, false, at(cx + r, round));
    cradle.line_to(at(cx + r, top));
    if let Ok(path) = cradle.build() {
        g.paint_path(path, ink);
    }
    // The stand: a stem from the cradle's foot (into its stroke, so no
    // seam shows) and a base as wide as the head.
    let foot = hy + hh + gap + t;
    let into = (t / 2.0).ceil();
    g.paint_quad(olo_kit::fill(rect(cx - t / 2.0, foot - into, t, stem + into), ink));
    g.paint_quad(olo_kit::fill(rect(hx, foot + stem, hw, t), ink));
}

fn paint_jobs(g: &mut olo_kit::Painter, r: Bounds<Pixels>, rows: &[JobRow], more: usize, p: &Palette, now: Instant) {
    let secondary = style::secondary_text(p);
    // The figures' columns, right-aligned before the Stop buttons: each as
    // wide as its widest figure (a clock past an hour, a dollar's cost),
    // never narrower than a short one's, so that words don't move as a
    // clock counts. The plan's bars before them.
    let seconds: Vec<u64> = rows.iter().map(|row| if row.counting { row.seconds + now.saturating_duration_since(row.at).as_secs() } else { row.seconds }).collect();
    let figure = |text: &str| width_of(text, style::DETAIL_SIZE, false);
    let time_w = seconds.iter().map(|s| figure(&clock(*s))).fold(figure("00:00"), f32::max);
    let cost_w = rows.iter().map(|row| figure(&dollars(row.cost))).fold(figure("$0.000"), f32::max);
    let cost_right = WIDE - BUTTONS_RIGHT - button_width(tr!("Stop"), true) - m::LABEL_GAP;
    let time_right = cost_right - cost_w - m::LABEL_GAP;
    let bar_right = time_right - time_w - m::LABEL_GAP;
    let rule = |g: &mut olo_kit::Painter, y: Pixels| {
        // (Between rows, as between a banner's cards: a shade and a shine.)
        style::hline(g, r.left() + px(PAD), r.right() - px(PAD), y, style::tint(p.panel_background, 1.18));
        let under = style::snap_coord(g, y) + style::hairline(g);
        style::hline(g, r.left() + px(PAD), r.right() - px(PAD), under, style::c(p.shine));
    };
    let mut next_second: Option<Duration> = None;
    for (k, (row, seconds)) in rows.iter().zip(seconds).enumerate() {
        let top = r.top() + px(JOB_ROW * k as f32);
        if k > 0 {
            rule(g, top);
        }
        // Its title, bold, up to its plan's bar (or the clock where it has
        // none); under it what it does now, quieter, up to its Stop.
        let mid = style::snap_coord(g, top + px(m::TIGHT + JOB_LINE / 2.0));
        let base = style::baseline_at(g, mid, style::PLAIN_SIZE);
        let x = r.left() + px(TEXT_X);
        let title_end = if row.plan.1 > 0 { bar_right - PLAN_BAR.0 - m::LABEL_GAP } else { bar_right };
        style::label_on_baseline_fit(g, x, base, Align::Left, row.title.clone(), style::PLAIN_SIZE, font(true), style::c(p.panel_text), px(title_end - TEXT_X));
        let under = style::baseline_at(g, style::snap_coord(g, top + px(m::TIGHT + JOB_LINE * 1.5)), style::PLAIN_SIZE);
        style::label_on_baseline_fit(g, x, under, Align::Left, row.line.clone(), style::PLAIN_SIZE, font(false), secondary, px(cost_right - TEXT_X));
        if row.counting {
            let into = now.saturating_duration_since(row.at).subsec_nanos();
            let wait = Duration::from_nanos(1_000_000_000 - u64::from(into)) + Duration::from_millis(5);
            next_second = Some(next_second.map_or(wait, |w| w.min(wait)));
        }
        style::label_on_baseline(g, r.left() + px(cost_right), base, Align::Right, dollars(row.cost), style::DETAIL_SIZE, font(false), secondary);
        style::label_on_baseline(g, r.left() + px(time_right), base, Align::Right, clock(seconds), style::DETAIL_SIZE, font(false), secondary);
        let mut value = format!("{} · {}", clock(seconds), dollars(row.cost));
        if row.plan.1 > 0 {
            let at = point(r.left() + px(bar_right - PLAN_BAR.0), mid - px(PLAN_BAR.1 / 2.0));
            let bar = style::snap(g, Bounds::new(at, size(px(PLAN_BAR.0), px(PLAN_BAR.1))));
            widgets::level_bar(g, bar, row.plan.0 as f32 / row.plan.1 as f32, Some(style::neutral_bar(p)), p);
            value = format!("{} of {} steps · {value}", row.plan.0, row.plan.1);
            agent::record(
                g,
                agent::Node { role: "ProgressIndicator", name: Some(format!("{}: {} of {} steps", row.title, row.plan.0, row.plan.1).into()), bounds: bar, enabled: true, ..Default::default() },
            );
        }
        let row_rect = Bounds::new(point(r.left(), top), size(r.size.width, px(JOB_ROW)));
        let said = format!("{} · {value}", row.line);
        agent::record(g, agent::Node { role: "Row", name: Some(row.title.clone().into()), value: Some(said.into()), bounds: row_rect, enabled: true, ..Default::default() });
    }
    if more > 0 {
        let top = r.top() + px(JOB_ROW * rows.len() as f32);
        rule(g, top);
        let mid = style::snap_coord(g, top + px(ROW / 2.0));
        let said = olo_kit::words::count(more as u64, "1 more job", "{n} more jobs");
        let at = style::label(g, r.left() + px(TEXT_X), mid, Align::Left, said.clone(), style::DETAIL_SIZE, font(false), secondary);
        agent::record(g, agent::Node { role: "Label", name: Some(said.into()), bounds: at, enabled: true, ..Default::default() });
    }
    if let Some(wait) = next_second {
        g.paint_again_within(wait.as_secs_f64());
    }
}

/// A table's rows, a line between them and the header on a ground of its own,
/// as the window draws it. Gives how high it is.
fn paint_table(g: &mut olo_kit::Painter, at: Point<Pixels>, t: &Table, p: &Palette) -> f32 {
    let (ink, tint) = (style::c(p.panel_text), |by: f32| style::c(mix(p.panel_background, p.panel_text, by)));
    let wide: f32 = t.columns.iter().sum();
    let mut y = at.y;
    for (r, (row, high)) in t.rows.iter().enumerate() {
        let all = Bounds::new(point(at.x, y), size(px(wide), px(*high)));
        if r == 0 {
            style::fill_rect(g, all, tint(0.06));
        }
        if r + 1 < t.rows.len() {
            style::fill_rect(g, Bounds::new(point(at.x, y + px(high - 1.0)), size(px(wide), px(1.0))), tint(0.25));
        }
        let mut x = at.x;
        for (c, (cell, w)) in row.iter().zip(&t.columns).enumerate() {
            let room = w - 2.0 * CELL.0;
            let mut laid = wrapped(&if r == 0 { in_bold(cell) } else { cell.clone() }, room, CELL_LINES, ink);
            laid.align = match t.align.get(c) {
                Some(Alignment::Right) => TextAlign::Right,
                Some(Alignment::Center) => TextAlign::Center,
                _ => TextAlign::Left,
            };
            laid.w = room;
            let to = point(x + px(CELL.0), y + px(CELL.1));
            laid.paint(g, to);
            agent::record(g, agent::Node { role: "Label", name: Some(markdown::words(cell).into()), bounds: Bounds::new(to, size(px(room), px(laid.h))), enabled: true, ..Default::default() });
            x += px(*w);
        }
        y += px(*high);
    }
    f32::from(y - at.y)
}

impl Body {
    /// Its words, for agents.
    fn said(&self) -> String {
        match self {
            Body::Words(text, _) => markdown::words(text),
            Body::Table(t) => t.rows.iter().map(|(row, _)| row.iter().map(|c| markdown::words(c)).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join("\n"),
        }
    }
}

fn paint_card(g: &mut olo_kit::Painter, r: Bounds<Pixels>, c: &Card, p: &Palette) {
    let line = style::line_row(style::PLAIN_SIZE);
    let detail = style::line_row(style::DETAIL_SIZE);
    let x = r.left() + px(TEXT_X);
    let ink = style::c(p.panel_text);
    let mut y = r.top() + px(PAD);
    // The icon, its middle on the first line's.
    let in_cell = if c.first.is_none() && matches!(c.body.first(), Some(Body::Table(_))) { CELL.1 } else { 0.0 };
    let first_mid = style::snap_coord(g, y + px(in_cell + line / 2.0));
    icons::paint(g, mark_at(g, r, first_mid), c.icon);
    let words = |g: &mut olo_kit::Painter, text: &[Span], lines: usize, y: Pixels| -> f32 {
        let laid = wrapped(text, TEXT_W, lines, ink);
        laid.paint(g, point(x, y));
        agent::record(g, agent::Node { role: "Label", name: Some(markdown::words(text).into()), bounds: Bounds::new(point(x, y), size(px(laid.w), px(laid.h))), enabled: true, ..Default::default() });
        laid.h.max(line)
    };
    if let Some(first) = c.first.as_ref().filter(|f| f.lines > 1) {
        y += px(words(g, &first.text, first.lines, y));
    } else if let Some(first) = &c.first {
        let text = markdown::words(&first.text);
        let at = style::label_fit(g, x, first_mid, Align::Left, text.clone(), style::PLAIN_SIZE, font(true), ink, px(TEXT_W));
        agent::record(g, agent::Node { role: "Label", name: Some(text.into()), bounds: at, enabled: true, ..Default::default() });
        y += px(line);
    }
    for (i, body) in c.body.iter().enumerate() {
        if i > 0 || c.first.is_some() {
            y += px(m::TIGHT);
        }
        y += px(match body {
            Body::Words(text, lines) => words(g, text, *lines, y),
            Body::Table(t) => paint_table(g, point(x, y), t, p),
        });
    }
    let details = [(Some(c.sources.as_str()).filter(|s| !s.is_empty()), style::secondary_text(p)), (c.note.as_deref(), style::warning_text(p)), (c.hint.as_deref(), style::secondary_text(p))];
    if details.iter().any(|(said, _)| said.is_some()) {
        y += px(DETAIL_GAP);
    }
    for (said, ink) in details {
        if let Some(said) = said {
            style::label_fit(g, x, y + px(detail / 2.0), Align::Left, said.to_owned(), style::DETAIL_SIZE, font(false), ink, px(TEXT_W));
            y += px(detail);
        }
    }
    let value = if c.body.is_empty() { c.first.iter().map(|f| markdown::words(&f.text)).collect() } else { c.body.iter().map(Body::said).collect::<Vec<_>>().join("\n") };
    agent::record(g, agent::Node { role: "Group", name: Some(c.role.into()), value: Some(value.into()), bounds: r, enabled: true, ..Default::default() });
}

fn paint_budget(g: &mut olo_kit::Painter, r: Bounds<Pixels>, spent: f64, day: f64, p: &Palette) {
    let mid = style::snap_coord(g, r.center().y);
    let over = spent >= day;
    let base = style::baseline_at(g, mid, style::PLAIN_SIZE);
    // A warning's mark, and its words in the warning's ink: never told by
    // the colour alone. Spent: a failure's.
    if over {
        style::stop_mark(g, style::snap_centred(g, mark_at(g, r, mid).center(), RING, RING), p);
    } else {
        widgets::warning_mark(g, r.left() + px(PAD + (MARK - 12.0) / 2.0), base);
    }
    let ink = if over { style::c(palette::readable(p.failure, p.panel_background, 4.5)) } else { style::warning_text(p) };
    let words = budget_words(spent, day);
    let x = r.left() + px(TEXT_X);
    let said = style::label_on_baseline(g, x, base, Align::Left, words.clone(), style::PLAIN_SIZE, font(false), ink);
    let share = if day > 0.0 { (spent / day) as f32 } else { 1.0 };
    let bar_x = said.right() + px(m::LABEL_GAP);
    let bar = style::snap(g, Bounds::new(point(bar_x, mid - px(BUDGET_BAR.1 / 2.0)), size(px(BUDGET_BAR.0), px(BUDGET_BAR.1))));
    let fill = if over { style::c(p.failure) } else { style::c(widgets::WARNING_AMBER) };
    widgets::level_bar(g, bar, share.min(1.0), Some(fill), p);
    let percent = format!("{}%", (share * 100.0).round() as i64);
    style::label_on_baseline(g, bar.right() + px(m::MARK_GAP), base, Align::Left, percent.clone(), style::DETAIL_SIZE, font(true), ink);
    agent::record(g, agent::Node { role: "Status", name: Some("Budget".into()), value: Some(format!("{words} ({percent})").into()), bounds: r, enabled: true, ..Default::default() });
}
