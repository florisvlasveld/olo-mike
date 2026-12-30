//! Hark's window: how it listens and what it hears at the top, what it
//! asks and offers, the jobs it works on, and what was said and done,
//! newest last, with a field to type a command in. Beside it, where there
//! is room, the screen Hark acts on, live, which the person can take over.
//!
//! That screen can fill the person's own. It is an Olo desktop like theirs,
//! so a frame in a colour of its own stays round it, and a strip above it
//! says whose screen it is, what Hark does, and how to get back.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use olo_kit::{
    Child, Cx, Element, FocusHandle, IntoElement as _, KeyDownEvent, InteractiveElement as _, Menu, MenuBar, ParentElement as _, ScrollHandle, Styled as _, View, WindowHandle, WindowOptions, div, metrics as m, palette::Hue, px, style, theme,
    widgets::{BBox, Button, LinkButton, ScrollView, SegmentedControl, StringView, TextControl, TextField, TextFieldEvent, inline_error, inline_warning, text_field, turning_of},
    when,
};
use olo_screen_pane::{LocalScreenSource, ScreenPane, ScreenPaneEvent, ScreenSource, Tab, screens};

use crate::{
    feed::{Entry, Kind, ListensTo, Phase, dollars},
    hub::hub,
    keys,
    model::{Chosen, Job, Suggestion},
    protocol::State,
    settings,
    wire::Wish,
};

/// The column with the conversation, beside the screen.
const COLUMN: f32 = 360.0;
/// Narrower than this, the conversation has the window to itself.
const TWO_PARTS: f32 = 820.0;
/// A turning ring before a line.
const RING: f32 = 14.0;
/// Full screen: the frame that says it isn't the person's own screen, and
/// the strip above it.
const FRAME: f32 = 5.0;
const STRIP: f32 = m::TOOLBAR_HEIGHT;
/// How often the screen is looked for: it may be started or stopped
/// elsewhere.
const LOOK_EVERY: Duration = Duration::from_secs(2);

pub fn options() -> WindowOptions {
    WindowOptions::new("Hark", 1120.0, 700.0).min_size(320.0, 300.0).keep_size("main")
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
    Stop(u64),
    TryAgain,
    Settings,
    /// The screen Hark acts on fills the person's own, or stops doing so.
    FullScreen,
    /// The person's pointer and keys go to it, or come back.
    Control,
}

pub struct Hark {
    field: Child<TextField>,
    scroll: ScrollHandle,
    pane: Child<ScreenPane>,
    /// The screen the pane shows: which start of it.
    bound: Option<screens::LaunchIdentity>,
    /// The person wants to see the screen.
    screen_shown: bool,
    /// How many entries were there when it was last drawn.
    entries: usize,
    settings: Option<WindowHandle<settings::Dialog>>,
    /// Full screen, as the last body found it, and what has the keyboard
    /// then: there is no field to have it.
    full: bool,
    focus: FocusHandle,
}

impl Hark {
    pub fn new(cx: &mut Cx<Hark>) -> Hark {
        let field = text_field(cx, |f| f.name("Command").hint("Or type what Hark should do").no_controls());
        cx.subscribe(&field, |_, e: &TextFieldEvent, cx| {
            if matches!(e, TextFieldEvent::Entered) {
                cx.send(Msg::Type);
            }
        });
        let pane = cx.new_view(|cx| {
            let mut p = ScreenPane::new(Tab::Live, cx);
            p.set_host_lifecycle(true);
            p
        });
        cx.subscribe(&pane, |v, e: &ScreenPaneEvent, cx| match e {
            ScreenPaneEvent::StartRequested(_) => cx.send(Msg::TryAgain),
            // (It comes a moment after the button; the strip says whose
            // pointer it is, and Escape is ours again once given back.)
            ScreenPaneEvent::Controlling(_, on) => {
                if !on && v.full {
                    v.focus.focus(cx);
                }
                cx.invalidate();
            }
            // (Hark can do nothing without it: it ends first.)
            ScreenPaneEvent::StopRequested(id) => {
                let name = id.name.clone();
                cx.work(
                    move || {
                        hub().core.stop();
                        let _ = screens::stop(&name);
                        hub().feed().phase = Phase::Ended("The screen Hark acts on was stopped.".into());
                    },
                    |()| Msg::Changed,
                );
            }
            _ => {}
        });
        hub().shown_by(cx.messenger());
        field.focus(cx);
        cx.send(Msg::Look);
        cx.every(LOOK_EVERY, || Msg::Look);
        Hark { field, scroll: ScrollHandle::new(), pane, bound: None, screen_shown: true, entries: 0, settings: None, full: false, focus: FocusHandle::new() }
    }

    fn menus(&self) -> Vec<Menu> {
        let feed = hub().feed();
        let ready = feed.phase == Phase::Ready;
        let listening = feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening);
        let to = feed.listens_to;
        vec![
            Menu::new("File").app_items(None).item("Hark Settings…", "settings").key(",").close_quit(),
            Menu::new("Edit").item("Copy Conversation", "copy").enabled(!feed.entries.is_empty()).item("Clear Conversation", "clear").enabled(!feed.entries.is_empty()),
            Menu::new("Hark")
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
                .enabled(ready),
            Menu::new("View").item("Show Its Screen", "screen").checked(self.screen_shown).item(if self.full { "Exit Full Screen" } else { "Enter Full Screen" }, "fullscreen").shift_key("f").enabled(self.bound.is_some()),
        ]
    }

    /// Shows the screen as it runs now.
    fn bind(&mut self, screen: Option<&screens::Screen>, cx: &mut Cx<Self>) {
        let launch = screen.map(screens::Screen::launch_identity);
        if launch == self.bound && launch.is_some() {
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

    /// The line that says what Hark is doing, or how to talk to it.
    fn standing(&self, cx: &Cx<Self>) -> Element {
        let feed = hub().feed();
        let line = |busy: bool, words: StringView| {
            let row = div().flex().items_start().gap(px(m::MARK_GAP));
            let row = if busy { row.child(div().w(px(RING)).h(px(RING)).mt(px(2.0)).flex_shrink_0().child(turning_of(RING))) } else { row };
            row.child(div().flex_1().min_w_0().child(words.wrap(true))).into_element()
        };
        match &feed.phase {
            Phase::Starting(what) => return line(true, StringView::new(if what.is_empty() { "Starting…".to_owned() } else { what.clone() }).dim(true)),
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
            (ListensTo::Key, Some(key)) => format!("Tap {key} and speak, or hold it while you do."),
            (ListensTo::Key, None) => "Click Talk and speak.".to_owned(),
            (ListensTo::Name, Some(key)) => format!("Say “{}” and what it should do, or tap {key} and speak.", feed.name()),
            (ListensTo::Name, None) => format!("Say “{}” and what it should do.", feed.name()),
            (ListensTo::Anything, _) => "It takes anything that sounds like something to do.".to_owned(),
        };
        line(false, StringView::new(how).dim(true))
    }

    /// Hark's screen filling the person's own.
    fn full_screen(&mut self, wide: f32, tall: f32, cx: &mut Cx<Self>) -> Element {
        let p = theme::palette();
        let colour = p.hue(Hue::Orange);
        let ink = style::c(olo_kit::palette::readable(p.document_text, colour, 4.5));
        let controlling = self.pane.read(cx).controlling();
        // (Said to be too low for its header and tabs, the pane is the
        // picture alone, as large as the room it is given.)
        self.pane.update(cx, |p, cx| {
            p.set_visible(true, cx);
            p.set_live_only_when_cramped(true, cx);
            p.set_size(wide - 2.0 * FRAME, 1.0, cx);
        });
        let feed = hub().feed();
        let listening = feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening);
        let ready = feed.phase == Phase::Ready;
        let status = feed.now.status.as_ref().map(|s| (s.state, s.text.trim().to_owned()));
        let says = match (&feed.phase, &feed.now.ask, status) {
            (Phase::Starting(what), ..) => what.clone(),
            (Phase::Ended(why), ..) => why.clone(),
            (_, Some((_, ask)), _) => ask.question.clone(),
            (.., Some((State::Listening, text))) if text.is_empty() => "Listening…".into(),
            (.., Some((State::Listening | State::Deciding, text))) => format!("“{text}”"),
            (.., Some((_, text))) => text,
            _ if controlling => "Your pointer and keys go to this screen.".into(),
            _ => feed.now.jobs.first().map_or(String::new(), |j| if j.now.is_empty() { j.name() } else { j.now.clone() }),
        };
        let mut buttons: Vec<Button> = Vec::new();
        if feed.now.ask.as_ref().is_some_and(|(_, a)| a.yes_or_no) {
            buttons.push(Button::new("No").id("full-no").on_click(cx.msg(Msg::Answer("no"))));
            buttons.push(Button::new("Yes").id("full-yes").on_click(cx.msg(Msg::Answer("yes"))));
        } else if let Some(s) = feed.now.suggestions.first().filter(|s| s.chosen.is_none()) {
            for (label, chosen) in [("No", Chosen::Reject), ("Another One", Chosen::Another), ("Put It In", Chosen::Accept)] {
                buttons.push(Button::new(label).id(format!("full-{label}")).on_click(cx.msg(Msg::Chose(s.id, chosen))));
            }
        }
        buttons.push(Button::new(if listening { "Done" } else { "Talk" }).id("full-talk").enabled(ready).on_click(cx.msg(Msg::Talk)));
        buttons.push(Button::new(if controlling { "Stop Controlling" } else { "Take Control" }).id("full-control").on_click(cx.msg(Msg::Control)));
        buttons.push(Button::new("Exit Full Screen").id("full-exit").on_click(cx.msg(Msg::FullScreen)));
        let whose = if controlling { "You control Hark’s screen" } else { "Hark’s screen, not yours" };
        let strip = div()
            .h(px(STRIP))
            .flex_shrink_0()
            .px(px(m::SPACING))
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(div().flex_shrink_0().child(StringView::new(whose).bold(true).color(ink)))
            .child(div().flex_1().min_w_0().children((!says.is_empty()).then(|| StringView::new(says).cut(true).color(ink))))
            .children(buttons.into_iter().map(|b| b.into_element()));
        div()
            .w_full()
            .h(px(tall))
            .bg(style::c(colour))
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|v: &mut Hark, e: &KeyDownEvent, cx| {
                // (Taken over, Escape is the screen's.)
                if e.keystroke.key != "escape" || v.pane.read(cx).controlling() {
                    return;
                }
                if hub().feed().now.status.as_ref().is_some_and(|s| s.state == State::Listening) {
                    hub().core.wish(Wish::Cancel);
                } else {
                    cx.send(Msg::FullScreen);
                }
            }))
            .child(strip)
            .child(div().flex_1().min_h_0().px(px(FRAME)).pb(px(FRAME)).child(div().size_full().bg(style::c(p.panel_background)).child(&self.pane)))
            .into_element()
    }

    fn top(&self, cx: &Cx<Self>) -> Element {
        let (ready, listening, to, taken, key) = {
            let feed = hub().feed();
            (feed.phase == Phase::Ready, feed.now.status.as_ref().is_some_and(|s| s.state == State::Listening), feed.listens_to, feed.key_taken, feed.key.clone())
        };
        let at = ListensTo::ALL.iter().position(|t| *t == to).unwrap_or(0);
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
                    .child(SegmentedControl::new("listens-to", ["Shortcut", "Name", "Anything"], at).enabled(ready).on_choose(cx.listener(|_: &mut Hark, i: &usize, cx| cx.send(Msg::ListenTo(ListensTo::ALL[*i])))))
                    .child(Button::new(if listening { "Done" } else { "Talk" }).id("talk").min_width(m::BUTTON_MIN_WIDTH).enabled(ready).on_click(cx.msg(Msg::Talk))),
            )
            .child(self.standing(cx));
        if taken == Some(false) {
            col = col.child(inline_warning(format!("{} is taken, by Olo or by another program.", keys::label(&key)))).child(div().flex().child(LinkButton::new("Choose another shortcut").id("choose").on_click(cx.msg(Msg::Settings))));
        }
        col.into_element()
    }

    /// What waits for the person, and what is being worked on.
    fn now(&self, cx: &Cx<Self>) -> Vec<Element> {
        let feed = hub().feed();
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
            parts.push(BBox::new("Hark asks").child(card).into_element());
        }
        parts.extend(feed.now.suggestions.iter().map(|s| offered(s, cx)));
        parts.extend(feed.now.jobs.iter().map(|j| working(j, cx)));
        parts
    }

    fn conversation(&self) -> Element {
        let feed = hub().feed();
        let p = theme::palette();
        let mut list = div().p(px(m::SPACING)).flex().flex_col().gap(px(m::SPACING));
        if feed.entries.is_empty() {
            list = list.child(StringView::new("What you ask Hark, and what came of it, is listed here. Try “open Tracker”.").dim(true).wrap(true));
        }
        for e in &feed.entries {
            list = list.child(entry(e, &p));
        }
        ScrollView::new(&self.scroll).background(p.document_background).child(list).into_element()
    }
}

/// One of the conversation's entries: what was said, what came of it, and
/// how long it took.
fn entry(e: &Entry, p: &olo_kit::palette::Palette) -> Element {
    let mut col = div().flex().flex_col().gap(px(2.0));
    if !e.said.is_empty() {
        col = col.child(StringView::new(e.said.clone()).bold(true).wrap(true));
    }
    let came = StringView::new(e.came.clone()).wrap(true);
    col = col.child(if e.kind == Kind::Failed { came.color(style::c(p.failure)) } else { came });
    let time = when::time(e.at, olo_kit::clock::twenty_four_hour());
    let how = if e.how.is_empty() { time } else { format!("{time}, {}", e.how) };
    col.child(StringView::new(how).dim(true).small(true).wrap(true)).into_element()
}

/// A suggestion of a job's, and what can be done with it.
fn offered(s: &Suggestion, cx: &Cx<Hark>) -> Element {
    let id = s.id;
    let mut card = div().flex().flex_col().gap(px(m::TIGHT)).child(StringView::new(s.text.clone()).wrap(true).lines(12));
    if let Some(note) = &s.note {
        card = card.child(StringView::new(note.clone()).dim(true).wrap(true));
    }
    let open = s.chosen.is_none();
    let button = |label: &'static str, chosen: Chosen| Button::new(label).id(format!("{label}-{id}")).small().enabled(open).on_click(cx.msg(Msg::Chose(id, chosen)));
    BBox::new("Hark suggests")
        .child(card.child(
            div().flex().flex_wrap().justify_end().gap(px(m::TIGHT)).child(button("No", Chosen::Reject)).child(button("Another One", Chosen::Another)).child(button("Put It In", Chosen::Accept)),
        ))
        .into_element()
}

/// A job: what it does now, how long and for how much, and Stop.
fn working(j: &Job, cx: &Cx<Hark>) -> Element {
    let id = j.id;
    let seconds = j.seconds_at(Instant::now());
    let mut figures = format!("{}:{:02}", seconds / 60, seconds % 60);
    if j.cost > 0.0 {
        figures = format!("{figures}, {}", dollars(j.cost));
    }
    if !j.plan.is_empty() {
        figures = format!("Step {} of {}, {figures}", (j.done + 1).min(j.plan.len()), j.plan.len());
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
                        .child(StringView::new(if j.stopping { "Stopping…".to_owned() } else if j.now.is_empty() { "Starting…".to_owned() } else { j.now.clone() }).wrap(true).lines(2))
                        .child(StringView::new(figures).dim(true).small(true)),
                )
                .child(Button::new("Stop").id(format!("stop-{id}")).small().enabled(!j.stopping).on_click(cx.msg(Msg::Stop(id)))),
        )
        .into_element()
}

impl View for Hark {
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
                    self.scroll.scroll_to_bottom(cx);
                }
                // (A job's clock ticks.)
                let next = next.map(|at| at.saturating_duration_since(Instant::now()));
                if let Some(next) = if jobs { Some(next.unwrap_or(Duration::MAX).min(Duration::from_secs(1))) } else { next } {
                    cx.after(next + Duration::from_millis(1), Msg::Expire);
                }
            }
            Msg::Expire => {
                hub().feed().now.expire(Instant::now());
                let jobs = !hub().feed().now.jobs.is_empty();
                if jobs {
                    cx.after(Duration::from_secs(1), Msg::Expire);
                }
            }
            Msg::Look => {
                let name = core.screen().to_owned();
                cx.work(move || screens::get(&name).ok().map(Box::new), Msg::Screen);
                return;
            }
            Msg::Screen(screen) => {
                self.bind(screen.as_deref(), cx);
                return;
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
            Msg::Stop(id) => {
                hub().feed().now.stop(1, id);
                core.wish(Wish::Stop(id));
            }
            Msg::TryAgain => core.start(),
            Msg::FullScreen => {
                // (Back in its window, what is typed is for Hark again.)
                if cx.is_fullscreen() {
                    self.pane.update(cx, |p, cx| p.stop_controlling(cx));
                }
                cx.toggle_fullscreen();
                return;
            }
            Msg::Control => self.pane.update(cx, |p, cx| if p.controlling() { p.stop_controlling(cx) } else { p.request_control_when_ready(cx) }),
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
            "copy" => olo_kit::clipboard::write(olo_kit::ClipboardItem::new_string(hub().feed().as_text())),
            "clear" => {
                hub().feed().entries.clear();
                cx.send(Msg::Changed);
            }
            "screen" => {
                self.screen_shown = !self.screen_shown;
                cx.invalidate();
            }
            "fullscreen" => cx.send(Msg::FullScreen),
            "close" => cx.close_window(),
            "quit" => olo_kit::quit(),
            _ => return false,
        }
        true
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let size = cx.viewport_size();
        let (wide, tall) = (f32::from(size.width), f32::from(size.height));
        let was = std::mem::replace(&mut self.full, cx.is_fullscreen());
        if self.full {
            olo_kit::menu::offer(self, cx, |v, _| v.menus());
            if !was {
                self.focus.focus(cx);
            }
            self.focus.focus_if_none(cx);
            return self.full_screen(wide, tall, cx);
        }
        if was {
            self.field.focus(cx);
        }
        let two = self.screen_shown && wide >= TWO_PARTS;
        self.pane.update(cx, |p, cx| p.set_visible(two, cx));
        let bar = MenuBar::of(self, cx, |v, _| v.menus());
        let spent = hub().feed().spent.map(|s| format!("Today: {} of {}", dollars(s.today), dollars(s.day)));
        let mut column = div()
            .h_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::SPACING))
            .on_key_down(cx.listener(|_: &mut Hark, e: &KeyDownEvent, _| {
                if e.keystroke.key == "escape" {
                    hub().core.wish(Wish::Cancel);
                }
            }))
            .child(self.top(cx))
            .children(self.now(cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(self.conversation()))
            .child(TextControl::new(cx, &self.field));
        if let Some(spent) = spent {
            column = column.child(StringView::new(spent).dim(true).small(true));
        }
        let content = if two {
            let pane = wide - COLUMN;
            self.pane.update(cx, |p, cx| {
                p.set_live_only_when_cramped(false, cx);
                p.set_size(pane, tall - m::MENU_BAR_HEIGHT, cx);
            });
            div().flex_1().min_h_0().flex().child(div().w(px(COLUMN)).flex_shrink_0().h_full().child(column)).child(div().flex_1().min_w_0().h_full().child(&self.pane))
        } else {
            div().flex_1().min_h_0().child(column)
        };
        div().w_full().h(px(tall)).flex().flex_col().child(bar).child(content).into_element()
    }
}
