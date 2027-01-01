//! Mike's window: how it listens and what it hears at the top, what it
//! asks and offers, the jobs it works on, and what was said and done,
//! newest last, with a field to type a command in. Beside it, where there
//! is room, the screen Mike acts on, live, which the person can take over.
//! The person can put all but that screen away: what it holds that has to
//! stay at hand is in a bar under the screen then.
//!
//! That screen can fill the person's own. It is an Olo desktop like theirs,
//! so a line in a colour of its own stays round it, and a strip over its top
//! says whose screen it is, what Mike does, and how to get back. The strip
//! goes away by itself, and comes back when the pointer moves, or once the
//! person has taken control, when it is at the top of the display.

use olo_kit::tr;
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use olo_kit::{
    Child, Cx, Element, FocusHandle, IntoElement as _, KeyDownEvent, InteractiveElement as _, LocalWindow, Menu, MenuBar, MouseMoveEvent, ParentElement as _, Pixels, Point, ScrollHandle, SharedString, Styled as _, View, WindowCx, WindowHandle, WindowOptions, app_menu, black, div, metrics as m, palette::Hue, px, scale_factor, style, theme,
    widgets::{ArrowButton, BBox, Button, Front, LinkButton, MenuField, Panes, ScrollView, SidePane, StringView, TextControl, TextField, TextFieldEvent, inline_error, inline_warning, open_alert, side_divider_within, text_field, turning_of},
    when,
};
use olo_screen_pane::{LocalScreenSource, ScreenInfo, ScreenPane, ScreenPaneEvent, ScreenSource, Tab, screens};

use crate::{
    corrections::{self, Saved},
    diary,
    feed::{Entry, Help, Kind, ListensTo, Phase, dollars},
    fit::{self, Fit},
    hub::hub,
    kept::Kept,
    keys, markdown, marked, memory,
    model::{Chosen, Job, Suggestion, one_line},
    protocol::State,
    reply::{self, Reply},
    said, settings,
    strip::{self, Offer, Says, Strip},
    update,
    wire::{Change, Memory, Wish},
};

/// The sidebar, with the conversation: as wide as it comes, and at least.
const SIDEBAR: f32 = 360.0;
const SIDEBAR_LEAST: f32 = 330.0;
/// What is beside the conversation's text in it: the insets, the well's and
/// the scroll bar.
const BESIDE: f32 = 74.0;
/// What the screen beside it needs. In a window too narrow for both, one of
/// them shows.
const SCREEN_LEAST: f32 = 460.0;
/// The bar under the screen, the sidebar put away: this wide, all of it is
/// in one row.
const ONE_ROW: f32 = 1000.0;
const BAR_FIELD: f32 = 260.0;
/// A question, suggestion or job in it, at least.
const CARD_LEAST: f32 = 280.0;
/// What is beside the text Mike suggests in its card: the card's insets, the
/// well's and the scroll bar. And how tall that well is at most.
const BESIDE_OFFER: f32 = 2.0 * (m::SPACING + 2.0) + 2.0 * m::SPACING + 18.0;
const OFFER: f32 = 230.0;
/// How long after the sidebar was last sized or put away that is kept.
const KEEP_AFTER: Duration = Duration::from_millis(400);
/// A turning ring before a line.
const RING: f32 = 14.0;
/// Full screen: the line round it that says it isn't the person's own
/// screen, and the room the pane keeps round its picture, which is cut off
/// there (`PictureWell::paint`).
/// (4 points are whole pixels at 100, 125, 150, 175 and 200%.)
const EDGE: f32 = 4.0;
const PANE_KEEPS: f32 = 2.0 + m::SPACING;
/// How long the strip stays: as full screen starts, after the pointer last
/// moved, and after it left the strip while the person controls the screen.
const STRIP_FIRST: Duration = Duration::from_secs(4);
const STRIP_AFTER: Duration = Duration::from_millis(2500);
const STRIP_LEFT: Duration = Duration::from_millis(600);
/// And after a long reply, which it has a button for: about as long as Mike's
/// screen shows the beginning of it.
const STRIP_REPLY: Duration = Duration::from_secs(20);
/// How often the screen is looked for: it may be started or stopped
/// elsewhere.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// A new version of Mike is asked about at one look in so many, when that is
/// due (once a day).
const NEWS_EVERY: u32 = 300;

pub fn options() -> WindowOptions {
    WindowOptions::new("Mike", 1120.0, 700.0).min_size(320.0, 300.0).keep_size("main")
}

#[derive(Clone)]
pub enum Msg {
    /// The hub has something new.
    Changed,
    /// Something shown has had its time.
    Expire,
    /// The screen as it is now, or none while it doesn't run.
    Screen(Option<Box<screens::Screen>>),
    Look,
    Talk,
    ListenTo(ListensTo),
    Type,
    Chose(u64, Chosen),
    Answer(&'static str),
    /// Whether Mike may keep a diary.
    Diary(bool),
    /// Show it.
    Past,
    Stop(u64),
    TryAgain,
    Settings,
    /// A button of the entry with this id.
    Help(u64, Help),
    /// What the person wants with a word of what they said.
    Word(said::Do),
    /// It is no longer corrected.
    Left(Result<Change, String>),
    /// The window to correct one closed: what it changed.
    Corrected(Option<Saved>),
    /// Undo (or else Forget) under the entry with this id, for which of what
    /// was noted there.
    Memory(u64, usize, bool),
    /// What that came to.
    Remembered(u64, usize, Result<Memory, String>),
    /// The screen Mike acts on fills the person's own, or stops doing so.
    FullScreen,
    /// The person's pointer and keys go to it, or come back.
    Control,
    /// What the person asked Mike about its screen, once it can be done.
    HandOver,
    /// The pointer came over the strip, or left it.
    OverStrip(bool),
    /// The strip may have had its time.
    HideStrip,
    /// The last reply shows whole over the picture, or goes again.
    Reply,
    /// The sidebar goes away, or comes back.
    Sidebar,
    /// Its divider was dragged, or clicked twice.
    Sized,
    Keep,
    /// A command of the menus'.
    Do(&'static str),
    /// What GitHub answered to Check for Updates….
    Newer(Result<olo_app_update::Answer, olo_app_update::Fault>),
}

pub struct Mike {
    field: Child<TextField>,
    scroll: ScrollHandle,
    /// How far the texts it suggests are scrolled, by their number.
    offers: HashMap<u64, ScrollHandle>,
    pane: Child<ScreenPane>,
    /// The screen the pane shows: which start of it.
    bound: Option<screens::LaunchIdentity>,
    /// The person wants to see the screen.
    screen_shown: bool,
    side: SidePane,
    kept: Kept,
    /// What shows, as the last body found it.
    shows: Panes,
    /// How many entries were there when it was last drawn.
    entries: usize,
    settings: Option<WindowHandle<settings::Dialog>>,
    /// The window to correct a word is open.
    correcting: bool,
    /// Full screen, as the last body found it, and what has the keyboard
    /// then: there is no field to have it.
    full: bool,
    /// Mike's screen has the display's size then, and so its shape.
    fills: bool,
    focus: FocusHandle,
    /// The strip while it shows, what it says, and until when it stays; a
    /// timer for that runs.
    strip: Option<LocalWindow<Strip>>,
    says: Says,
    strip_wide: f32,
    /// A reply, whole, while it shows; which one that is, and the last of the
    /// conversation then.
    reply: Option<LocalWindow<Reply>>,
    replied: Option<(Entry, u64)>,
    strip_until: Instant,
    strip_timed: bool,
    over_strip: bool,
    /// Where the pointer was last.
    pointer: Option<Point<Pixels>>,
    looks: u32,
    /// The window was in front when it was last drawn.
    front: bool,
}

impl Mike {
    pub fn new(cx: &mut Cx<Mike>) -> Mike {
        let field = text_field(cx, |f| f.name("Command").hint("Or type what Mike should do").no_controls());
        cx.subscribe(&field, |_, e: &TextFieldEvent, cx| {
            if matches!(e, TextFieldEvent::Entered) {
                cx.send(Msg::Type);
            }
        });
        let to = cx.messenger();
        let pane = cx.new_view(|cx| {
            let mut p = ScreenPane::new(Tab::Live, cx);
            p.set_host_lifecycle(true);
            p.set_host_overflow(vec![(tr!("Enter Full Screen").into(), "fullscreen".into())], move |_, _| _ = to.send(Msg::FullScreen), cx);
            p
        });
        cx.subscribe(&pane, |v, e: &ScreenPaneEvent, cx| match e {
            ScreenPaneEvent::StartRequested(_) => cx.send(Msg::TryAgain),
            // (It comes a moment after the button; the strip says whose
            // pointer it is, and Escape is ours again once given back.)
            ScreenPaneEvent::Controlling(_, on) => {
                hub().controls(*on);
                if v.full {
                    v.keep_strip(STRIP_AFTER, cx);
                    if !on {
                        v.focus.focus(cx);
                    }
                }
                cx.invalidate();
            }
            // (Which tab it is says whether the picture has all the room.)
            ScreenPaneEvent::TabChanged(_) => cx.invalidate(),
            // (Mike can do nothing without it: it ends first.)
            ScreenPaneEvent::StopRequested(id) => {
                let name = id.name.clone();
                cx.work(
                    move || {
                        hub().core.stop();
                        let _ = screens::stop(&name);
                        hub().feed().phase = Phase::Ended(tr!("The screen Mike acts on was stopped.").into());
                    },
                    |()| Msg::Changed,
                );
            }
            _ => {}
        });
        hub().shown_by(cx.messenger());
        olo_kit::app_menu::on_about(cx, about);
        if let Some(typed) = hub().typed().filter(|t| !t.is_empty()) {
            field.update(cx, |f, cx| f.set_text(&typed, cx));
        }
        field.focus(cx);
        cx.send(Msg::Look);
        // (It may have been opened to show a reply.)
        cx.send(Msg::Changed);
        cx.every(LOOK_EVERY, || Msg::Look);
        let kept = Kept::read();
        let side = SidePane::new(SIDEBAR, SIDEBAR_LEAST).restored(kept.sidebar_width, kept.sidebar_hidden).first(if kept.sidebar_hidden { Front::Rest } else { Front::Pane });
        Mike { field, scroll: ScrollHandle::new(), offers: HashMap::new(), pane, bound: None, screen_shown: true, side, kept, shows: Panes::Pane, entries: 0, settings: None, correcting: false, full: false, fills: false, focus: FocusHandle::new(), strip: None, says: Says::default(), strip_wide: 0.0, strip_until: Instant::now(), strip_timed: false, over_strip: false, pointer: None, looks: 0, front: false, reply: None, replied: None }
    }

    fn menus(&self) -> Vec<Menu> {
        let feed = hub().feed();
        let ready = feed.phase == Phase::Ready;
        let listening = feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening);
        let to = feed.listens_to;
        let app = Menu::new("File").item("About Mike", app_menu::ABOUT);
        // (One that was built from source never looks.)
        let app = if update::updates().is_some() {
            app.separator().item("Check for Updates…", "check-updates").item("Check for Updates Automatically", "updates").checked(self.kept.updates)
        } else {
            app
        };
        vec![
            app.separator().item("Keyboard Shortcuts…", app_menu::SHORTCUTS).separator().item("Mike Settings…", "settings").key(",").close_quit(),
            Menu::new("Edit").item("Copy Conversation", "copy").enabled(!feed.entries.is_empty()).item("Clear Conversation", "clear").enabled(!feed.entries.is_empty()),
            Menu::new("Mike")
                .item(if listening { "Done Talking" } else { "Talk" }, "talk")
                .enabled(ready)
                .item("Never Mind", "cancel")
                .key(".")
                .enabled(listening)
                .separator()
                .item("Listen to the Shortcut", "to-key")
                .checked(to == ListensTo::Key)
                .enabled(ready)
                .item("Listen for Its Name", "to-name")
                .checked(to == ListensTo::Name)
                .enabled(ready)
                .item("Listen to Anything", "to-anything")
                .checked(to == ListensTo::Anything)
                .enabled(ready)
                .separator()
                .item("Mike’s Memory…", "memory"),
            Menu::new("View")
                .item(if self.shows == Panes::Rest { "Show Sidebar" } else { "Hide Sidebar" }, "sidebar")
                .key("s")
                .item("Show Its Screen", "screen")
                .checked(self.shows != Panes::Pane)
                .separator()
                .item(if self.full { "Exit Full Screen" } else { "Enter Full Screen" }, "fullscreen")
                .shift_key("f")
                .enabled(self.bound.is_some()),
        ]
    }

    /// Shows the screen as it runs now.
    fn bind(&mut self, screen: Option<&screens::Screen>, cx: &mut Cx<Self>) {
        let launch = screen.map(screens::Screen::launch_identity);
        if launch == self.bound && let Some(screen) = screen {
            self.pane.update(cx, |p, cx| {
                let (size, scale) = (Some((screen.width, screen.height)), screen.scale);
                if let Some(info) = p.info().filter(|i| i.size != size || i.scale != scale) {
                    p.update_info(ScreenInfo { size, scale, ..info.clone() }, cx);
                }
            });
            return;
        }
        let first = self.bound.is_none() && launch.is_none();
        self.bound = launch;
        let name = hub().core.screen().to_owned();
        let info = olo_screen_pane::local::screen_info_for(&name, screen, None, false, None);
        if first {
            // (Stopped, and stopped it was.)
            self.pane.update(cx, |p, cx| p.update_info(info, cx));
            return;
        }
        let source = Arc::new(LocalScreenSource::new(info));
        source.set_launch_identity(launch);
        let source: Arc<dyn ScreenSource> = source;
        self.pane.update(cx, |p, cx| p.set_source(Some(source), cx));
    }

    /// The line that says what Mike is doing, or how to talk to it.
    fn standing(&self, cx: &Cx<Self>) -> Element {
        let feed = hub().feed();
        let line = |busy: bool, words: StringView| {
            let row = div().flex().items_start().gap(px(m::MARK_GAP));
            let row = if busy { row.child(div().w(px(RING)).h(px(RING)).mt(px(2.0)).flex_shrink_0().child(turning_of(RING))) } else { row };
            row.child(div().flex_1().min_w_0().child(words.wrap(true))).into_element()
        };
        match &feed.phase {
            Phase::Starting(what) => return line(true, StringView::new(if what.is_empty() { tr!("Starting…").to_owned() } else { what.clone() }).dim(true)),
            Phase::Ended(why) => {
                return div()
                    .flex()
                    .flex_col()
                    .gap(px(m::TIGHT))
                    .child(inline_error(why.clone()))
                    .child(div().flex().child(Button::new("Try Again").id("again").on_click(cx.msg(Msg::TryAgain))))
                    .into_element();
            }
            Phase::Ready => {}
        }
        // (What came of the last command is in the conversation, just below.)
        if let Some(status) = feed.now.status.as_ref().filter(|s| !matches!(s.state, State::Done | State::Failed)) {
            let text = status.text.trim();
            return match status.state {
                State::Listening if text.is_empty() => line(false, StringView::new("Listening…").bold(true)),
                State::Listening => line(false, StringView::new(format!("“{text}…”")).bold(true)),
                State::Deciding => line(true, StringView::new(format!("“{text}”"))),
                State::Acting => line(true, StringView::new(text.to_owned())),
                _ => line(false, StringView::new(text.to_owned())),
            };
        }
        let key = if feed.key.is_empty() || feed.key_taken == Some(false) { None } else { Some(keys::label(&feed.key)) };
        let how = match (feed.listens_to, key) {
            (ListensTo::Key, Some(key)) => tr!("Tap {} and speak, or hold it while you do.", key),
            (ListensTo::Key, None) => tr!("Click Talk and speak.").to_owned(),
            (ListensTo::Name, Some(key)) => tr!("Say “{}” and what it should do, or tap {} and speak.", feed.name(), key),
            (ListensTo::Name, None) => tr!("Say “{}” and what it should do.", feed.name()),
            (ListensTo::Anything, _) => tr!("It takes anything that sounds like something to do.").to_owned(),
        };
        line(false, StringView::new(how).dim(true))
    }

    /// Mike's screen filling the person's own.
    fn full_screen(&mut self, wide: f32, tall: f32, cx: &mut Cx<Self>) -> Element {
        // (Said to be too low for its header and tabs, the pane is the
        // picture alone, as large as the room it is given.)
        let shape = self.pane.update(cx, |p, cx| {
            p.set_visible(true, cx);
            p.set_live_only_when_cramped(true, cx);
            p.set_size(wide, 1.0, cx);
            p.info().and_then(|i| i.size).filter(|s| s.0 > 0 && s.1 > 0).map(|s| s.0 as f32 / s.1 as f32)
        });
        self.fit(Some(Fit::filling(wide - 2.0 * EDGE, tall - 2.0 * EDGE, scale_factor())), cx);
        // (Its first picture of the new size is on its way.)
        let (left, top, w, h) = placed(wide, tall, shape.filter(|_| !self.fills));
        let orange = style::c(theme::palette().hue(Hue::Orange));
        // (A display of another shape has room left over, which is black. A
        // few points from rounding belong to the line.)
        let left_over = left.max(top) > 3.0 * EDGE;
        // (Not from here: it is a window of its own.)
        if self.strip_wants(wide, cx) {
            cx.after_do(Duration::ZERO, move |v: &mut Mike, cx| v.strip(wide, cx));
        }
        div()
            .w_full()
            .h(px(tall))
            .bg(orange)
            .track_focus(&self.focus)
            .relative()
            .hears_motion()
            .on_drag_move(cx.listener(|v: &mut Mike, e: &MouseMoveEvent, cx| {
                // (Not while something is dragged there.)
                if e.pressed_button.is_none() {
                    v.pointer_moved(e.position, cx);
                }
            }))
            .on_key_down(cx.listener(|v: &mut Mike, e: &KeyDownEvent, cx| {
                // (Taken over, Escape is the screen's.)
                if e.keystroke.key != "escape" || v.pane.read(cx).controlling() {
                    return;
                }
                if hub().feed().now.status.as_ref().is_some_and(|s| s.state == State::Listening) {
                    hub().core.wish(Wish::Cancel);
                } else if !v.end_reply(cx) {
                    cx.send(Msg::FullScreen);
                }
            }))
            .children(left_over.then(|| div().absolute().left(px(EDGE)).top(px(EDGE)).w(px(wide - 2.0 * EDGE)).h(px(tall - 2.0 * EDGE)).bg(black())))
            .child(
                div().absolute().left(px(left)).top(px(top)).w(px(w)).h(px(h)).overflow_hidden().child(
                    div().absolute().left(px(-PANE_KEEPS)).top(px(-PANE_KEEPS)).w(px(w + 2.0 * PANE_KEEPS)).h(px(h + 2.0 * PANE_KEEPS)).child(&self.pane),
                ),
            )
            .into_element()
    }

    /// Mike's screen should have this size from now on.
    fn fit(&self, to: Option<Fit>, cx: &mut Cx<Self>) {
        if fit::want(to) {
            let name = hub().core.screen().to_owned();
            cx.work(move || fit::settle(&name).map(Box::new), Msg::Screen);
        }
    }

    /// What the strip says now, and whether Mike waits for the person in it.
    fn strip_says(&self, cx: &Cx<Self>) -> (Says, bool) {
        let controlling = self.pane.read(cx).controlling();
        let feed = hub().feed();
        let listening = feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening);
        let ready = feed.phase == Phase::Ready;
        let status = feed.now.status.as_ref().map(|s| (s.state, s.text.trim().to_owned()));
        let now = match (&feed.phase, &feed.now.ask, status) {
            (Phase::Starting(what), ..) => what.clone(),
            (Phase::Ended(why), ..) => why.clone(),
            (_, Some((_, ask)), _) => ask.question.clone(),
            (.., Some((State::Listening, text))) if text.is_empty() => tr!("Listening…").into(),
            (.., Some((State::Listening | State::Deciding, text))) => format!("“{text}”"),
            (.., Some((_, text))) => text,
            _ if controlling => tr!("Your pointer and keys go to this screen.").into(),
            _ => match feed.now.jobs.first() {
                Some(j) => if j.now.is_empty() { j.name() } else { j.now.clone() },
                None if fit::refused() => tr!("It can have this display’s size once it has been stopped and started.").into(),
                None => String::new(),
            },
        };
        let offer = |label, does| Offer { label, enabled: true, does };
        let mut buttons = Vec::new();
        if feed.now.ask.as_ref().is_some_and(|(_, a)| a.yes_or_no) {
            buttons.extend([offer(tr!("No"), Msg::Answer("no")), offer(tr!("Yes"), Msg::Answer("yes"))]);
        } else if let Some(s) = feed.now.suggestions.first().filter(|s| s.chosen.is_none()) {
            buttons.extend([(tr!("No"), Chosen::Reject), (tr!("Another One"), Chosen::Another), (tr!("Put It In"), Chosen::Accept)].map(|(label, chosen)| offer(label, Msg::Chose(s.id, chosen))));
        }
        let waits = !ready || feed.now.ask.is_some() || !buttons.is_empty();
        if self.reply.is_some() || reply::latest(&feed.entries).is_some_and(reply::is_long) {
            buttons.push(offer(if self.reply.is_some() { tr!("Hide Reply") } else { tr!("Show Reply") }, Msg::Reply));
        }
        buttons.push(Offer { label: if listening { tr!("Done") } else { tr!("Talk") }, enabled: ready, does: Msg::Talk });
        buttons.push(offer(if controlling { tr!("Stop Controlling") } else { tr!("Take Control") }, Msg::Control));
        buttons.push(offer(tr!("Exit Full Screen"), Msg::FullScreen));
        (Says { whose: if controlling { tr!("You control Mike’s screen") } else { tr!("Mike’s screen, not yours") }, now, buttons }, waits)
    }

    /// Whether the strip should show now.
    fn strip_shows(&self, waits: bool) -> bool {
        self.full && (waits || self.over_strip || Instant::now() < self.strip_until)
    }

    /// Whether the strip has to come or go, or has something new to say.
    fn strip_wants(&self, wide: f32, cx: &Cx<Self>) -> bool {
        let (says, waits) = self.strip_says(cx);
        let there = self.strip.as_ref().is_some_and(|s| s.is_open(cx));
        there != self.strip_shows(waits) || there && (says != self.says || wide != self.strip_wide)
    }

    /// Shows the strip, tells it what is new, or takes it away.
    fn strip(&mut self, wide: f32, cx: &mut Cx<Self>) {
        let (says, waits) = self.strip_says(cx);
        if !self.strip_shows(waits) || self.strip.as_ref().is_some_and(|s| !s.is_open(cx)) || wide != self.strip_wide {
            self.end_strip(cx);
        }
        if !self.strip_shows(waits) {
            return;
        }
        match &self.strip {
            Some(strip) => drop(strip.update(cx, |s, cx| s.say(says.clone(), cx))),
            None => self.strip = strip::open(says.clone(), wide, cx.messenger(), cx),
        }
        (self.says, self.strip_wide) = (says, wide);
    }

    /// Whether the whole reply showed; it doesn't now.
    fn end_reply(&mut self, cx: &mut Cx<Self>) -> bool {
        self.replied = None;
        self.reply.take().filter(|r| r.is_open(cx)).map(|r| r.close(cx)).is_some()
    }

    /// Takes control of Mike's screen for the person, or gives it back, when
    /// they asked Mike for that; in a moment, while the picture isn't there
    /// yet.
    fn hand_over(&mut self, cx: &mut Cx<Self>) {
        const AGAIN: Duration = Duration::from_millis(150);
        let Some(wanted) = hub().wants_control() else { return };
        if wanted {
            // (In a narrow window it may be out of sight.)
            self.screen_shown = true;
            let pane = self.pane.read(cx);
            let ready = pane.menu_state(cx).can_control && (pane.tab() != Tab::Live || pane.live_has_shot(cx));
            if !pane.controlling() && !ready {
                cx.after(AGAIN, Msg::HandOver);
                return;
            }
        }
        hub().tried_control();
        if self.pane.read(cx).controlling() != wanted {
            self.pane.update(cx, |p, cx| if wanted { p.request_control_when_ready(cx) } else { p.stop_controlling(cx) });
        }
        hub().controls(self.pane.read(cx).controlling());
    }

    /// Shows `e` whole, in place of another that did.
    fn show_reply(&mut self, e: Entry, cx: &mut Cx<Self>) {
        self.end_reply(cx);
        let size = cx.viewport_size();
        let (wide, tall) = (f32::from(size.width), f32::from(size.height));
        self.reply = reply::open(&e, wide, tall, strip::HEIGHT + 2.0 * m::SPACING, cx.messenger(), cx);
        self.replied = Some((e, latest()));
    }

    fn end_strip(&mut self, cx: &mut Cx<Self>) {
        if let Some(strip) = self.strip.take() {
            strip.close(cx);
        }
        self.over_strip = false;
    }

    /// The strip shows for at least so long from now.
    fn keep_strip(&mut self, time: Duration, cx: &mut Cx<Self>) {
        self.strip_until = self.strip_until.max(Instant::now() + time);
        if self.strip.is_none() {
            cx.invalidate();
        }
        if !std::mem::replace(&mut self.strip_timed, true) {
            cx.after(time, Msg::HideStrip);
        }
    }

    /// Over Mike's screen, filling the display. Watching it, the person has
    /// no other use for the pointer; controlling it they have, and the strip
    /// comes only at the display's top edge.
    fn pointer_moved(&mut self, at: Point<Pixels>, cx: &mut Cx<Self>) {
        // (The first is where the pointer already was.)
        if self.pointer.replace(at).is_none_or(|was| was == at) {
            return;
        }
        if !self.pane.read(cx).controlling() {
            self.keep_strip(STRIP_AFTER, cx);
        } else if f32::from(at.y) < EDGE {
            self.keep_strip(STRIP_LEFT, cx);
        }
    }

    /// What Mike listens to, and Talk.
    fn controls(&self, cx: &Cx<Self>) -> (MenuField, Button) {
        let feed = hub().feed();
        let ready = feed.phase == Phase::Ready;
        let listening = feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening);
        let at = ListensTo::ALL.iter().position(|t| *t == feed.listens_to).unwrap_or(0);
        let begins = ListensTo::ALL.map(|to| match to {
            ListensTo::Key if feed.key.is_empty() || feed.key_taken == Some(false) => "Listens after Talk".into(),
            ListensTo::Key => tr!("Listens to {}", keys::label(&feed.key)).into(),
            ListensTo::Name => tr!("Listens for “{}”", feed.name()).into(),
            ListensTo::Anything => "Listens to anything".into(),
        });
        (
            MenuField::new("listens-to", begins.to_vec(), at).name("What Mike listens to").opens_below().enabled(ready).on_change(cx.listener(|_: &mut Mike, i: &usize, cx| cx.send(Msg::ListenTo(ListensTo::ALL[*i])))),
            Button::new(if listening { "Done" } else { "Talk" }).id("talk").min_width(m::BUTTON_MIN_WIDTH).enabled(ready).on_click(cx.msg(Msg::Talk)),
        )
    }

    /// Full screen in one press; the View menu has it too, and the Screen
    /// menu of the pane.
    fn full_button(&self, cx: &Cx<Self>) -> Button {
        Button::new("Full Screen").id("full-screen").tip("⇧⌘F").enabled(self.bound.is_some()).on_click(cx.msg(Msg::FullScreen))
    }

    fn top(&self, cx: &Cx<Self>) -> Element {
        let (taken, key) = {
            let feed = hub().feed();
            (feed.key_taken, feed.key.clone())
        };
        let (listens_to, talk) = self.controls(cx);
        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(m::SPACING))
                    .child(listens_to)
                    .child(talk),
            )
            .child(self.standing(cx));
        if taken == Some(false) {
            col = col.child(inline_warning(tr!("{} is taken, by Olo or by another program.", keys::label(&key)))).child(div().flex().child(LinkButton::new("Choose another shortcut").id("choose").on_click(cx.msg(Msg::Settings))));
        }
        col.into_element()
    }

    /// What waits for the person, and what is being worked on, in cards this
    /// `wide`.
    fn now(&mut self, wide: f32, cx: &Cx<Self>) -> Vec<Element> {
        let feed = hub().feed();
        self.offers.retain(|id, _| feed.now.suggestions.iter().any(|s| s.id == *id));
        let mut parts = Vec::new();
        if let Some((_, ask)) = &feed.now.ask {
            let mut card = div().flex().flex_col().gap(px(m::TIGHT)).child(StringView::new(ask.question.clone()).wrap(true));
            card = if ask.yes_or_no {
                card.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(m::SPACING))
                        .child(Button::new("No").id("ask-no").on_click(cx.msg(Msg::Answer("no"))))
                        .child(Button::new("Yes").id("ask-yes").on_click(cx.msg(Msg::Answer("yes")))),
                )
            } else {
                card.child(StringView::new("Say it, or type it below.").dim(true).wrap(true))
            };
            parts.push(BBox::new("Mike asks").child(card).into_element());
        }
        parts.extend(feed.now.suggestions.iter().map(|s| offered(s, self.offers.entry(s.id).or_default(), wide, cx)));
        parts.extend(feed.now.jobs.iter().map(|j| working(j, cx)));
        parts.extend(feed.asks_for_diary().then(|| diary::question(cx)));
        parts
    }

    /// The sidebar: all but the screen.
    fn sidebar(&mut self, wide: f32, cx: &mut Cx<Self>) -> Element {
        let today = hub().feed().today();
        let now = self.now(wide - 2.0 * m::WINDOW_INSET, cx);
        div()
            .h_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .on_key_down(cx.listener(never_mind))
            .child(self.top(cx))
            .children(now)
            .child(div().flex_1().min_h_0().flex().flex_col().child(self.conversation(wide - BESIDE, cx)))
            .child(TextControl::new(cx, &self.field))
            .children(news(false, cx))
            // (At the left: at the right, under what is typed, it would
            // look like the button that sends it.)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(m::SPACING))
                    .child(self.full_button(cx).small())
                    .children(today.map(|s| StringView::new(s).dim(true).small(true))),
            )
            .into_element()
    }

    /// The bar under the screen while the sidebar is away: what Mike asks,
    /// offers and works on, how it stands or what came last, and what else
    /// the sidebar has to begin a command with.
    fn bar(&mut self, wide: f32, cx: &mut Cx<Self>) -> Element {
        let (listens_to, talk) = self.controls(cx);
        let back = ArrowButton::back("Show Sidebar").on_click(cx.msg(Msg::Sidebar));
        let stands = div().flex_1().min_w_0().child(self.last(cx));
        let controlling = self.pane.read(cx).controlling();
        let control = Button::new(if controlling { "Stop Controlling" } else { "Take Control" }).id("bar-control").enabled(self.bound.is_some()).on_click(cx.msg(Msg::Control));
        let full = self.full_button(cx);
        let row = || div().flex().items_center().gap(px(m::SPACING));
        let field = TextControl::new(cx, &self.field);
        let rows = if wide >= ONE_ROW {
            vec![row().child(back).child(stands).child(control).child(full).child(listens_to).child(div().w(px(BAR_FIELD)).flex_shrink_0().child(field)).child(talk)]
        } else {
            vec![row().child(back).child(stands).child(control).child(full), row().child(listens_to).child(div().flex_1().min_w_0().child(field)).child(talk)]
        };
        // (As many beside each other as there is room for.)
        let room = wide - 2.0 * m::WINDOW_INSET;
        let cards = { let feed = hub().feed(); let now = &feed.now; usize::from(now.ask.is_some()) + now.suggestions.len() + now.jobs.len() + usize::from(feed.asks_for_diary()) };
        let beside = (((room + m::SPACING) / (CARD_LEAST + m::SPACING)).floor() as usize).clamp(1, cards.max(1)) as f32;
        let now = self.now((room - (beside - 1.0) * m::SPACING) / beside, cx);
        div()
            .flex_shrink_0()
            .px(px(m::WINDOW_INSET))
            .pb(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .on_key_down(cx.listener(never_mind))
            .children((!now.is_empty()).then(|| div().flex().flex_wrap().items_start().gap(px(m::SPACING)).children(now.into_iter().map(|card| div().flex_1().min_w(px(CARD_LEAST)).child(card)))))
            .children(rows)
            .children(news(true, cx))
            .into_element()
    }

    /// What Mike does, or else the last of the conversation, in two lines.
    fn last(&self, cx: &Cx<Self>) -> Element {
        {
            let feed = hub().feed();
            let busy = feed.phase != Phase::Ready || feed.now.status.as_ref().is_some_and(|s| !matches!(s.state, State::Done | State::Failed));
            if let Some(e) = feed.entries.last().filter(|_| !busy) {
                let came = StringView::new(if e.written { one_line(&e.came) } else { e.came.clone() });
                let came = if failed(e) { came.color(style::c(theme::palette().failure)) } else { came };
                let came = came.wrap(true).lines(if e.said.is_empty() { 2 } else { 1 });
                let last = div().flex().flex_col().children((!e.said.is_empty()).then(|| StringView::new(e.said.clone()).bold(true).wrap(true).lines(1))).child(came);
                // (The conversation has it whole; this line doesn't.)
                let whole = (self.reply.is_some() || reply::latest(&feed.entries).is_some_and(reply::is_long)).then(|| Button::new(if self.reply.is_some() { "Hide Reply" } else { "Show Reply" }).id("reply").on_click(cx.msg(Msg::Reply)).into_element());
                return match helps(e, feed.phase == Phase::Ready, cx).or(whole) {
                    Some(buttons) => div().flex().items_center().gap(px(m::SPACING)).child(last.flex_1().min_w_0()).child(buttons).into_element(),
                    None => last.into_element(),
                };
            }
        }
        self.standing(cx)
    }

    /// Mike Settings on the tab Models, with the window for a key when that
    /// is what is missing.
    fn models(&mut self, add: Option<Option<String>>, _: &mut Cx<Self>) {
        olo_kit::open_or_raise(&mut self.settings, settings::options(), settings::Dialog::new);
        if let Some(settings) = &self.settings {
            let _ = settings.messenger().send(settings::Msg::Models(add));
        }
    }

    /// The sidebar went away or came back: so it stays in a window made too
    /// narrow for both, and the next time, once it has been so for a moment.
    fn keep(&self, cx: &mut Cx<Self>) {
        if !self.side.alone() {
            if self.side.collapsed() { self.side.show_rest() } else { self.side.show_pane() }
        }
        cx.after(KEEP_AFTER, Msg::Keep);
    }

    fn conversation(&self, wide: f32, cx: &Cx<Self>) -> Element {
        let feed = hub().feed();
        let ready = feed.phase == Phase::Ready;
        let p = theme::palette();
        let mut list = div().p(px(m::SPACING)).flex().flex_col().gap(px(m::SPACING));
        if feed.entries.is_empty() {
            list = list.child(StringView::new("What you ask Mike, and what came of it, is listed here. Try “open Tracker”.").dim(true).wrap(true));
        }
        for e in &feed.entries {
            list = list.child(entry(e, wide, &p, ready, cx));
        }
        ScrollView::new(&self.scroll).background(p.document_background).child(list).into_element()
    }
}

/// About Mike: which one this is. (The kit's own says that an app is a part
/// of Olo.)
fn about(cx: &mut WindowCx) {
    open_alert(cx, tr!("About Mike"), crate::APP_ID, &format!("Mike {}\n\n{}", crate::version(), tr!("Mike isn’t part of Olo, and Olo’s authors don’t make it.")), &["OK"], |_, _| {});
}

/// The line about a new version of Mike, when there is something to say:
/// with its buttons under it in the sidebar, and beside it in the bar.
fn news(beside: bool, cx: &Cx<Mike>) -> Option<Element> {
    let (said, buttons) = update::line()?;
    let buttons = (!buttons.is_empty()).then(|| {
        let buttons = buttons.into_iter().map(|(words, does)| Button::new(words).id(does).small().on_click(cx.msg(Msg::Do(does))).into_element());
        div().flex().flex_shrink_0().justify_end().gap(px(m::TIGHT)).children(buttons)
    });
    let row = if beside { div().flex().items_center().gap(px(m::SPACING)) } else { div().flex().flex_col().gap(px(m::TIGHT)) };
    let said = div().min_w_0().child(StringView::new(said).wrap(true));
    Some(row.child(if beside { said.flex_1() } else { said }).children(buttons).into_element())
}

/// The last of the conversation, when it is a reply that is only shown whole
/// there.
fn long_reply() -> Option<Entry> {
    reply::latest(&hub().feed().entries).filter(|e| reply::is_long(e)).cloned()
}

/// Which entry is the last, but for what is about a reply itself.
fn latest() -> u64 {
    reply::latest(&hub().feed().entries).map_or(0, |e| e.id)
}

/// Escape: what is being said is for nobody.
fn never_mind(_: &mut Mike, e: &KeyDownEvent, _: &mut Cx<Mike>) {
    if e.keystroke.key == "escape" {
        hub().core.wish(Wish::Cancel);
    }
}

/// Whether it is to be shown as something that went wrong. That there is
/// nobody to ask yet is a question.
fn failed(e: &Entry) -> bool {
    e.kind == Kind::Failed && e.trouble.as_ref().is_none_or(|t| t.what != "nobody")
}

/// The buttons that help with what was wrong; `ready` says Mike is there to
/// do it.
fn helps(e: &Entry, ready: bool, cx: &Cx<Mike>) -> Option<Element> {
    let buttons = e.helps().into_iter().map(|help| {
        let (words, id) = match &help {
            Help::Choose => (tr!("Choose…").to_owned(), "choose"),
            Help::AddKey(_) => (tr!("Add a Key…").to_owned(), "key"),
            Help::NewKey(_) => (tr!("New Key…").to_owned(), "key"),
            Help::Billing(_) => (tr!("Open Billing…").to_owned(), "billing"),
            Help::Room(_) => (tr!("Show How…").to_owned(), "room"),
            Help::Again => (tr!("Try Again").to_owned(), "again"),
            Help::Now => (tr!("Do It Now").to_owned(), "now"),
            Help::Instead(_, title) => (tr!("Ask {} Instead", title), "instead"),
        };
        let enabled = ready || !help.does_it();
        Button::new(SharedString::from(words)).id(format!("{id}-{}", e.id)).small().enabled(enabled).on_click(cx.msg(Msg::Help(e.id, help))).into_element()
    });
    let buttons: Vec<Element> = buttons.collect();
    (!buttons.is_empty()).then(|| div().flex().flex_shrink_0().flex_wrap().gap(px(m::TIGHT)).children(buttons).into_element())
}

/// One of the conversation's entries: what was said, what came of it, what
/// helps if it went wrong, and how long it took.
fn entry(e: &Entry, wide: f32, p: &olo_kit::palette::Palette, ready: bool, cx: &Cx<Mike>) -> Element {
    let mut col = div().flex().flex_col().gap(px(2.0));
    if !e.said.is_empty() {
        col = col.child(if e.spoken { said::draw(e, p, cx) } else { StringView::new(e.said.clone()).bold(true).wrap(true).into_element() });
    }
    let came = || StringView::new(e.came.clone()).wrap(true);
    col = col.child(if failed(e) {
        came().color(style::c(p.failure)).into_element()
    } else if e.written {
        // (A heading of its own is apart from what was asked.)
        let apart = !e.said.is_empty() && marked::is_headed(&e.came);
        div().pt(px(if apart { m::TIGHT } else { 0.0 })).child(marked::draw(&e.came, wide, p)).into_element()
    } else {
        came().into_element()
    });
    col = col.children(memory::under(e, cx));
    col = col.children(helps(e, ready, cx).map(|b| div().py(px(m::TIGHT)).child(b)));
    let time = when::time(e.at, olo_kit::clock::twenty_four_hour());
    let how = if e.how.is_empty() { time } else { format!("{time}, {}", e.how) };
    col.child(StringView::new(how).dim(true).small(true).wrap(true)).into_element()
}

/// A suggestion of a job's, and what can be done with it.
/// Text for the person's document, on a ground like a document's: as it goes
/// in, except that a table in Markdown is drawn, as nobody can read it else.
fn offered(s: &Suggestion, scroll: &ScrollHandle, wide: f32, cx: &Cx<Mike>) -> Element {
    let (id, p, wide) = (s.id, theme::palette(), wide - BESIDE_OFFER);
    let text = s.text.trim();
    let table = markdown::has_table(text);
    let (drawn, tall) = if table { (marked::draw(text, wide, &p), marked::height(text, wide)) } else { (marked::as_written(text, &p), marked::height_as_written(text, wide)) };
    let well = ScrollView::new(scroll).auto_hide(true).background(p.document_background).child(div().p(px(m::SPACING)).child(drawn));
    let mut card = div().flex().flex_col().gap(px(m::TIGHT)).child(div().h(px((tall + 2.0 * m::SPACING + 4.0).min(OFFER))).flex().flex_col().child(well));
    if table {
        card = card.child(StringView::new("It goes in as Markdown.").dim(true).small(true));
    }
    if let Some(note) = &s.note {
        card = card.child(StringView::new(note.clone()).dim(true).wrap(true));
    }
    let open = s.chosen.is_none();
    let button = |label: &'static str, chosen: Chosen| Button::new(label).id(format!("{label}-{id}")).small().enabled(open).on_click(cx.msg(Msg::Chose(id, chosen)));
    BBox::new("Mike suggests")
        .child(card.child(
            div().flex().flex_wrap().justify_end().gap(px(m::TIGHT)).child(button("No", Chosen::Reject)).child(button("Another One", Chosen::Another)).child(button("Put It In", Chosen::Accept)),
        ))
        .into_element()
}

/// A job: what it does now in one line, how long and for how much, and Stop.
fn working(j: &Job, cx: &Cx<Mike>) -> Element {
    let id = j.id;
    let seconds = j.seconds_at(Instant::now());
    let mut figures = format!("{}:{:02}", seconds / 60, seconds % 60);
    if j.cost > 0.0 {
        figures = format!("{figures}, {}", dollars(j.cost));
    }
    if !j.plan.is_empty() {
        figures = tr!("Step {} of {}, {}", (j.done + 1).min(j.plan.len()), j.plan.len(), figures);
    }
    BBox::new(j.name())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(m::SPACING))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(StringView::new(j.line()).cut(true))
                        .child(StringView::new(figures).dim(true).small(true)),
                )
                .child(Button::new("Stop").id(format!("stop-{id}")).small().enabled(!j.stopping).on_click(cx.msg(Msg::Stop(id)))),
        )
        .into_element()
}

/// Where Mike's screen, `shape` times as wide as high, lies in a display:
/// left, top, width and height, as large as fits inside the line.
fn placed(wide: f32, tall: f32, shape: Option<f32>) -> (f32, f32, f32, f32) {
    let (w, h) = ((wide - 2.0 * EDGE).max(1.0), (tall - 2.0 * EDGE).max(1.0));
    let (w, h) = match shape {
        Some(s) if w > h * s => ((h * s).round(), h),
        Some(s) => (w, (w / s).round()),
        None => (w, h),
    };
    (((wide - w) / 2.0).round(), ((tall - h) / 2.0).round(), w, h)
}

/// Closed in full screen, the window leaves the screen as it was.
impl Drop for Mike {
    fn drop(&mut self) {
        hub().controls(false);
        if fit::want(None) {
            std::thread::spawn(|| fit::settle(hub().core.screen()));
        }
    }
}

impl View for Mike {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        let core = &hub().core;
        match message {
            Msg::Changed => {
                let (entries, next, jobs) = {
                    let feed = hub().feed();
                    (feed.entries.len(), feed.now.next_change(Instant::now()), !feed.now.jobs.is_empty())
                };
                if entries != self.entries {
                    self.entries = entries;
                    // (It may have noted something.)
                    memory::look();
                    self.scroll.scroll_to_bottom(cx);
                    // (There is a button for it in the strip.)
                    if self.full && long_reply().is_some() {
                        self.keep_strip(STRIP_REPLY, cx);
                    }
                }
                if self.replied.as_ref().is_some_and(|(_, last)| *last != latest()) {
                    self.end_reply(cx);
                }
                self.hand_over(cx);
                if let Some(text) = hub().asked() {
                    let e = reply::saying(&hub().feed().entries, &text);
                    self.show_reply(e, cx);
                }
                // (A job's clock ticks.)
                let next = next.map(|at| at.saturating_duration_since(Instant::now()));
                if let Some(next) = if jobs { Some(next.unwrap_or(Duration::MAX).min(Duration::from_secs(1))) } else { next } {
                    cx.after(next + Duration::from_millis(1), Msg::Expire);
                }
            }
            Msg::Expire => {
                let (jobs, next) = {
                    let (mut feed, now) = (hub().feed(), Instant::now());
                    feed.now.expire(now);
                    (!feed.now.jobs.is_empty(), feed.now.next_change(now).map(|at| at.saturating_duration_since(now) + Duration::from_millis(1)))
                };
                // (A fade that starts is one, and its end the next.)
                if let Some(next) = if jobs { Some(Duration::from_secs(1)) } else { next } {
                    cx.after(next, Msg::Expire);
                }
            }
            Msg::Look => {
                if self.looks.is_multiple_of(NEWS_EVERY) {
                    update::wake();
                }
                self.looks = self.looks.wrapping_add(1);
                let name = core.screen().to_owned();
                cx.work(move || fit::settle(&name).map(Box::new), Msg::Screen);
                return;
            }
            Msg::Screen(screen) => {
                self.bind(screen.as_deref(), cx);
                // (Should it ever have gone another way than by its event.)
                hub().controls(self.pane.read(cx).controlling());
                let fills = screen.as_deref().is_some_and(fit::fills);
                if std::mem::replace(&mut self.fills, fills) == fills {
                    return;
                }
            }
            Msg::Talk => core.tap(),
            Msg::ListenTo(to) => {
                hub().feed().listens_to = to;
                core.wish(Wish::ListenTo(to.name().into()));
                cx.work(move || drop(hub().set(&[("listen.to", to.name().into())])), |()| Msg::Changed);
            }
            Msg::Type => {
                let text = self.field.read(cx).text().trim().to_owned();
                if text.is_empty() {
                    return;
                }
                core.wish(Wish::Say(text));
                self.field.update(cx, |f, cx| f.set_text("", cx));
            }
            Msg::Chose(id, chosen) => {
                hub().feed().now.choose(1, id, chosen);
                core.wish(match chosen {
                    Chosen::Accept => Wish::Accept(id),
                    Chosen::Another => Wish::Another(id),
                    Chosen::Reject => Wish::Reject(id),
                });
            }
            Msg::Answer(answer) => core.wish(Wish::Say(answer.into())),
            Msg::Diary(on) => {
                hub().feed().diary = Some(if on { "on" } else { "off" }.into());
                core.wish(Wish::Diary(on));
            }
            Msg::Past => memory::open_past(),
            Msg::Stop(id) => {
                hub().feed().now.stop(1, id);
                core.wish(Wish::Stop(id));
            }
            Msg::TryAgain => core.start(),
            Msg::Word(what) => match what {
                said::Do::Copy(words) => olo_kit::clipboard::write(olo_kit::ClipboardItem::new_string(words)),
                said::Do::Edit(word) => {
                    olo_kit::open_or_raise(&mut self.settings, settings::options(), settings::Dialog::new);
                    if let Some(settings) = &self.settings {
                        let _ = settings.messenger().send(settings::Msg::Words(word));
                    }
                }
                said::Do::Off(c) => cx.work(move || corrections::off(&c.heard, &c.meant).map(|()| c), Msg::Left),
                said::Do::Correct(heard) if !self.correcting => {
                    let to = cx.messenger();
                    self.correcting = corrections::open_new(cx, heard, move |saved| _ = to.send(Msg::Corrected(saved)));
                }
                said::Do::Correct(_) => {}
            },
            Msg::Left(Ok(c)) => {
                let mut feed = hub().feed();
                feed.unmark(&c.heard, &c.meant);
                feed.note(tr!("From now on Mike leaves “{}” as it is.", c.heard), when::now());
            }
            Msg::Left(Err(why)) => hub().feed().note(why, when::now()),
            Msg::Corrected(saved) => {
                self.correcting = false;
                if let Some(saved) = saved {
                    hub().feed().note(saved.said(), when::now());
                }
            }
            Msg::Memory(id, i, undoes) => {
                let Some(k) = hub().feed().entries.iter().find(|e| e.id == id).and_then(|e| e.memory.get(i).cloned()) else { return };
                return cx.work(move || memory::change(k, undoes), move |how| Msg::Remembered(id, i, how));
            }
            Msg::Remembered(id, i, Ok(k)) => {
                if let Some(was) = hub().feed().entries.iter_mut().find(|e| e.id == id).and_then(|e| e.memory.get_mut(i)) {
                    *was = k;
                }
                memory::look();
            }
            Msg::Remembered(.., Err(why)) => hub().feed().note(why, when::now()),
            Msg::Help(id, help) => {
                let words = {
                    let mut feed = hub().feed();
                    let Some(e) = feed.entries.iter_mut().find(|e| e.id == id) else { return };
                    // (Once is enough: what comes of it is a line of its own.)
                    if help.does_it() { e.trouble.take().map(|t| t.words) } else { None }
                };
                match help {
                    Help::Choose => self.models(None, cx),
                    Help::AddKey(who) | Help::NewKey(who) => self.models(Some(Some(who).filter(|w| !w.is_empty())), cx),
                    Help::Billing(page) | Help::Room(page) => {
                        if page.starts_with("https://") && olo_xdg::open::open(&olo_xdg::open::Target::Url(page)).is_ok() {
                            hub().feed().entries.iter_mut().filter(|e| e.id == id).for_each(|e| e.opened = true);
                        }
                    }
                    Help::Again | Help::Now => core.wish(Wish::Say(words.unwrap_or_default())),
                    Help::Instead(who, _) => core.wish(Wish::Ask { words: words.unwrap_or_default(), who }),
                }
            }
            Msg::FullScreen => {
                // (Back in its window, what is typed is for Mike again.)
                if cx.is_fullscreen() {
                    self.pane.update(cx, |p, cx| p.stop_controlling(cx));
                }
                cx.toggle_fullscreen();
                return;
            }
            Msg::OverStrip(on) => {
                self.over_strip = on && self.strip.is_some();
                if !on {
                    self.keep_strip(STRIP_LEFT, cx);
                }
                return;
            }
            Msg::HideStrip => {
                self.strip_timed = false;
                let left = self.strip_until.saturating_duration_since(Instant::now());
                if self.strip.is_some() && !left.is_zero() {
                    self.keep_strip(left, cx);
                }
            }
            Msg::HandOver => self.hand_over(cx),
            Msg::Control => self.pane.update(cx, |p, cx| if p.controlling() { p.stop_controlling(cx) } else { p.request_control_when_ready(cx) }),
            Msg::Reply => {
                if !self.end_reply(cx)
                    && let Some(e) = long_reply()
                {
                    self.show_reply(e, cx);
                }
            }
            Msg::Sidebar => {
                // (One of the two shows, so the screen comes in its place.)
                if self.screen_shown {
                    self.side.toggle();
                } else {
                    self.screen_shown = true;
                    if self.side.alone() { self.side.show_rest() } else { self.side.set_collapsed(true) }
                }
                self.keep(cx);
            }
            Msg::Sized => self.keep(cx),
            Msg::Keep => {
                let kept = Kept { sidebar_width: Some(self.side.width()), sidebar_hidden: self.side.collapsed(), ..self.kept };
                if kept != self.kept && !self.side.dragging() {
                    self.kept = kept;
                    cx.work(move || kept.write(), |()| Msg::Keep);
                }
                return;
            }
            Msg::Do(command) => {
                self.command(command, cx);
                return;
            }
            Msg::Newer(said) => {
                let to = cx.messenger();
                update::answer(said, move |command| _ = to.send(Msg::Do(command)), cx);
                return;
            }
            Msg::Settings => {
                olo_kit::open_or_raise(&mut self.settings, settings::options(), settings::Dialog::new);
                return;
            }
        }
        cx.invalidate();
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Self>) -> bool {
        match command {
            "talk" => cx.send(Msg::Talk),
            "cancel" => hub().core.wish(Wish::Cancel),
            "to-key" => cx.send(Msg::ListenTo(ListensTo::Key)),
            "to-name" => cx.send(Msg::ListenTo(ListensTo::Name)),
            "to-anything" => cx.send(Msg::ListenTo(ListensTo::Anything)),
            "settings" => cx.send(Msg::Settings),
            "memory" => memory::open(),
            "check-updates" => {
                let to = cx.messenger();
                update::ask(move |said| _ = to.send(Msg::Newer(said)));
            }
            "updates" => {
                self.kept.updates = !self.kept.updates;
                let kept = self.kept;
                cx.work(
                    move || {
                        kept.write();
                        update::wake();
                    },
                    |()| Msg::Changed,
                );
                cx.invalidate();
            }
            "install-update" => update::install(cx),
            "stop-update" => update::stop(),
            "later-update" => update::later(),
            "update-page" => update::page(),
            "copy-reply" => _ = self.replied.as_ref().map(|(e, _)| olo_kit::clipboard::write(olo_kit::ClipboardItem::new_string(e.to_copy()))),
            "copy" => olo_kit::clipboard::write(olo_kit::ClipboardItem::new_string(hub().feed().as_text())),
            "clear" => {
                hub().feed().entries.clear();
                cx.send(Msg::Changed);
            }
            "sidebar" => cx.send(Msg::Sidebar),
            "screen" => {
                self.screen_shown = self.shows == Panes::Pane;
                if !self.screen_shown {
                    self.side.show_pane();
                } else if self.side.alone() {
                    self.side.show_rest();
                }
                self.keep(cx);
                cx.invalidate();
            }
            "fullscreen" => cx.send(Msg::FullScreen),
            "close" => cx.close_window(),
            "quit" => olo_kit::quit(),
            _ => return false,
        }
        true
    }

    /// What is typed stays, when the program goes on as another version.
    fn save_state(&mut self, cx: &mut Cx<Self>) -> Option<String> {
        Some(self.field.read(cx).text().to_owned())
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        if !std::mem::replace(&mut self.front, cx.is_window_active()) && self.front {
            update::wake();
        }
        let size = cx.viewport_size();
        let (wide, tall) = (f32::from(size.width), f32::from(size.height));
        let was = std::mem::replace(&mut self.full, cx.is_fullscreen());
        if self.full {
            olo_kit::menu::offer(self, cx, |v, _| v.menus());
            if !was {
                self.focus.focus(cx);
                self.pointer = None;
                self.keep_strip(STRIP_FIRST, cx);
            }
            self.focus.focus_if_none(cx);
            return self.full_screen(wide, tall, cx);
        }
        self.fit(None, cx);
        if was {
            self.end_strip(cx);
            self.strip_until = Instant::now();
            self.field.focus(cx);
        }
        let shows = self.side.panes(wide, SCREEN_LEAST);
        self.shows = if self.screen_shown { shows } else { Panes::Pane };
        let two = self.shows.width();
        // (The sidebar away, the live picture has the room of the pane's
        // header and tabs too, or it would be no larger for it: a window's
        // height is what it is short of. Its Take Control is in the bar.)
        let alone = self.shows == Panes::Rest;
        self.pane.update(cx, |p, cx| {
            let picture = alone && self.bound.is_some() && p.tab() == Tab::Live;
            p.set_visible(self.shows != Panes::Pane, cx);
            p.set_live_only_when_cramped(picture, cx);
            p.set_size(wide - two, if picture { 1.0 } else { tall - m::MENU_BAR_HEIGHT }, cx);
        });
        let bar = MenuBar::of(self, cx, |v, _| v.menus());
        let content = div().flex_1().min_h_0().relative();
        // (The grip at the window's edge brings the sidebar back.)
        let grip = (self.screen_shown && !self.side.alone()).then(|| side_divider_within(&self.side, two, "Sidebar", cx.msg(Msg::Sized)));
        let content = match self.shows {
            Panes::Pane => content.child(self.sidebar(wide, cx)),
            Panes::Rest => content.flex().flex_col().gap(px(m::SPACING)).child(div().flex_1().min_h_0().child(&self.pane)).child(self.bar(wide, cx)),
            Panes::Both(w) => content.flex().child(div().w(px(w)).flex_shrink_0().h_full().child(self.sidebar(w, cx))).child(div().flex_1().min_w_0().h_full().child(&self.pane)),
        };
        div().w_full().h(px(tall)).flex().flex_col().child(bar).child(content.children(grip)).into_element()
    }
}
