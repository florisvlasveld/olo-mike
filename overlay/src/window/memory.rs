//! Mike's Memory: what the person told it, to read, change and forget. Mike's
//! own program keeps it (`mike memory`, docs/MEMORY.md); this asks it to. And
//! the line under a reply that says what was noted or gone by.

use std::sync::Mutex;

use olo_kit::{
    Child, ClickEvent, Cx, Element, FocusHandle, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, Messenger, ParentElement, ScrollHandle, SharedString, Styled as _, View, WindowCx, WindowHandle, WindowOptions, div, metrics as m, open_window_here,
    px, style, theme, tr, when,
    widgets::{Button, CheckBox, LinkButton, ScrollView, StringView, TabView, TextControl, TextField, TextFieldEvent, button_row, inline_error, open_alert, text_field},
    words,
};
use serde::Deserialize;

use crate::{
    diary::{self, Asked, Page, Past},
    feed::Entry,
    hub::hub,
    services::program,
    view,
    wire::Memory as Kept,
};

/// The label column of the window for one of them.
const DIVIDER: f32 = 120.0;

/// What `mike memory json` says.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Told {
    on: bool,
    names: Vec<Name>,
    memos: Vec<Memo>,
    /// Lines of the settings file (`act.instructions`).
    standing: Vec<String>,
    name: Person,
}

/// The person's name for mails, letters and forms (`memory.name`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Person {
    /// None when they want none used.
    is: Option<String>,
    /// The one in their account.
    account: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Name {
    name: String,
    is: String,
    on: String,
    /// What it stands for is on this computer.
    here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Memo {
    id: u64,
    said: String,
    this: String,
    when: Vec<String>,
    on: String,
    always: bool,
}

/// One line of the page.
#[derive(Clone, Debug, PartialEq)]
enum One {
    Name(Name),
    Memo(Memo),
    Standing(String),
}

impl One {
    /// Which it is, for its buttons and while the list is read again.
    fn key(&self) -> String {
        match self {
            One::Name(n) => format!("name-{}", n.name),
            One::Memo(m) => format!("memo-{}", m.id),
            One::Standing(s) => format!("line-{s}"),
        }
    }

    fn words(&self) -> String {
        match self {
            One::Name(n) => tr!("“{}” is {}", n.name, n.is),
            One::Memo(m) if m.this.is_empty() => format!("“{}”", m.said),
            One::Memo(m) => format!("“{}” ({})", m.said, m.this),
            One::Standing(s) => format!("“{s}”"),
        }
    }

    fn on(&self) -> &str {
        match self {
            One::Name(n) => &n.on,
            One::Memo(m) => &m.on,
            One::Standing(_) => "",
        }
    }

    /// Beside its words: since when, or that it always counts.
    fn beside(&self) -> String {
        match self {
            One::Standing(_) | One::Memo(Memo { always: true, .. }) => tr!("Always").into(),
            One::Name(Name { here: false, .. }) => tr!("Not here now").into(),
            _ => day(self.on()),
        }
    }

    /// What `mike memory forget` is given.
    fn gone(&self) -> String {
        match self {
            One::Name(n) => serde_json::json!({ "name": n.name }),
            One::Memo(m) => serde_json::json!({ "id": m.id }),
            One::Standing(s) => serde_json::json!({ "standing": s }),
        }
        .to_string()
    }

    fn has(&self, part: &str) -> bool {
        let when = if let One::Memo(m) = self { m.when.join(" ") } else { String::new() };
        part.is_empty() || format!("{} {when}", self.words()).to_lowercase().contains(part)
    }
}

/// 2027-01-01 as a person says it; nothing for no day.
fn day(on: &str) -> String {
    noon(on).map(|at| when::day(at, when::now())).unwrap_or_default()
}

/// 2027-01-01 in seconds since 1970.
pub fn noon(on: &str) -> Option<i64> {
    let parts: Option<Vec<i64>> = on.splitn(3, '-').map(|p| p.parse().ok()).collect();
    let Some(&[y, mo, d]) = parts.as_deref() else { return None };
    // (Noon of that day, which is the same day nearly everywhere.)
    let (y, mo) = if mo > 2 { (y, mo - 3) } else { (y - 1, mo + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * mo + 2) / 5 + d - 719_469;
    Some(days * 86_400 + 43_200)
}

impl Told {
    /// Newest first; the settings' own lines, which have no day, last.
    fn all(self) -> Vec<One> {
        let mut all: Vec<One> = self.memos.into_iter().rev().map(One::Memo).chain(self.names.into_iter().rev().map(One::Name)).collect();
        all.sort_by(|a, b| b.on().cmp(a.on()));
        all.extend(self.standing.into_iter().map(One::Standing));
        all
    }
}

pub fn ask(words: &[&str], given: Option<&str>) -> Result<String, String> {
    program("memory", words, given).map_err(|why| words::of_text(&why).to_string())
}

fn read() -> Result<Told, String> {
    serde_json::from_str(&ask(&["json"], None)?).map_err(|e| e.to_string())
}

fn forget(given: &str) -> Result<Vec<Kept>, String> {
    serde_json::from_str(&ask(&["forget"], Some(given))?).map_err(|e| e.to_string())
}

fn undo(changes: &[serde_json::Value]) -> Result<(), String> {
    changes.iter().rev().try_for_each(|c| ask(&["undo"], Some(&c.to_string())).map(|_| ()))
}

/// The one window of it, from the menu and from Mike Settings.
static WINDOW: Mutex<Option<WindowHandle<Memory>>> = Mutex::new(None);

pub fn open() {
    olo_kit::open_or_raise(&mut *WINDOW.lock().unwrap(), options(), Memory::new);
}

/// The same, on the tab with what they did.
pub fn open_past() {
    open();
    if let Some(window) = &*WINDOW.lock().unwrap() {
        let _ = window.messenger().send(Msg::Tab(1));
    }
}

/// Mike may have noted something, or forgotten it.
pub fn look() {
    if let Some(window) = &*WINDOW.lock().unwrap() {
        let _ = window.messenger().send(Msg::Look);
    }
}

#[derive(Clone)]
pub enum Msg {
    /// Mike may have noted something since.
    Look,
    Read(Result<Told, String>),
    Typed,
    Choose(String),
    Add,
    Edit,
    Edited(bool),
    Forget,
    Forgotten(Result<Vec<Kept>, String>),
    Undo,
    Undone(Result<(), String>),
    Remember(bool),
    /// Use their name, or don't.
    Name(bool),
    Tab(usize),
    /// Lines of the diary came.
    Page(Asked, Result<Page, String>),
    TypedPast,
    Earlier,
    ChooseLine(u64),
    ForgetLine,
    ForgetAll,
    /// They are sure: what `mike memory forget` is given.
    ForgetFound(String),
    Keep(bool),
}

pub struct Memory {
    /// None until it is read.
    all: Option<Vec<One>>,
    on: bool,
    name: Person,
    tab: usize,
    past: Past,
    find: Child<TextField>,
    scroll: ScrollHandle,
    chosen: Option<String>,
    /// The window for one of them is open.
    open: bool,
    /// What was forgotten last, until something else is done.
    gone: Vec<Kept>,
    error: Option<String>,
    focus: FocusHandle,
}

fn options() -> WindowOptions {
    WindowOptions::new("Mike’s Memory", 470.0, 560.0).dialog()
}

impl Memory {
    pub fn new(cx: &mut Cx<Self>) -> Memory {
        let find = text_field(cx, |f| f.name("Find").max_len(80).no_controls().hint("Find"));
        cx.subscribe(&find, |_, _: &TextFieldEvent, cx| cx.send(Msg::Typed));
        let past = Past::new(cx);
        cx.send(Msg::Look);
        Memory { all: None, on: true, name: Person::default(), tab: 0, past, find, scroll: ScrollHandle::new(), chosen: None, open: false, gone: Vec::new(), error: None, focus: FocusHandle::new() }
    }

    fn one(&self) -> Option<&One> {
        self.all.as_ref()?.iter().find(|o| Some(o.key()) == self.chosen)
    }

    fn edit(&mut self, one: Option<One>, cx: &mut Cx<Self>) {
        let to = cx.messenger();
        (self.error, self.gone) = (None, Vec::new());
        let title = if one.is_some() { "Edit" } else { "Add" };
        let options = WindowOptions { fixed: true, ..WindowOptions::new(title, 440.0, 1.0).dialog().child() };
        self.open = open_window_here(cx, options, move |cx| Edit::new(one, to, cx)).is_some();
    }

    fn page(&self, cx: &mut Cx<Self>) -> Element {
        let p = theme::palette();
        let part = self.find.read(cx).text().trim().to_lowercase();
        let mut list = div().p(px(m::SPACING)).flex().flex_col().gap(px(1.0)).text_color(style::c(p.document_text));
        let Some(all) = &self.all else { return list.into_element() };
        let quiet = |words: &'static str| div().px(px(6.0)).child(StringView::new(words).dim(true).wrap(true));
        if all.is_empty() {
            return list.child(quiet("Nothing yet. Tell Mike what it should know, as you would a person: “I like my mails short”, “The lamp is Key Light”, or “Remember that my reports are in the folder Work”.")).into_element();
        }
        let shown: Vec<&One> = all.iter().filter(|o| o.has(&part)).collect();
        if shown.is_empty() {
            return list.child(quiet("Nothing like that.")).into_element();
        }
        for one in shown {
            let key = one.key();
            let body = div()
                .flex()
                .items_start()
                .gap(px(m::SPACING))
                .child(div().flex_1().min_w_0().child(StringView::new(one.words()).wrap(true)))
                .child(div().flex_shrink_0().pt(px(1.0)).child(StringView::new(one.beside()).dim(true).small(true).wrap(true)));
            let chosen = Some(&key) == self.chosen.as_ref();
            let mut line = div().id(SharedString::from(key.clone())).px(px(6.0)).py(px(3.0)).rounded(px(3.0)).flex().flex_col().gap(px(2.0)).child(body).on_click(cx.msg(Msg::Choose(key)));
            // (What is chosen has its buttons in it.)
            if chosen {
                let link = |words: &'static str, id: &'static str, does: Msg| LinkButton::new(words).id(id).on_click(cx.msg(does));
                line = line.bg(style::c(p.document_text).opacity(0.07)).child(div().flex().gap(px(m::SPACING * 1.5)).child(link("Edit…", "edit", Msg::Edit)).child(link("Forget", "forget", Msg::Forget)));
            }
            list = list.child(line);
        }
        list.into_element()
    }

    /// The tab with what the person told Mike.
    fn told(&self, cx: &mut Cx<Self>) -> Element {
        let list = self.page(cx);
        let name = self.name.is.as_ref().or(self.name.account.as_ref());
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(StringView::new("What you told Mike. It goes by what has to do with what you ask.").dim(true).wrap(true))
            .child(row().child(div().flex_1().min_w_0().child(TextControl::new(cx, &self.find))).child(Button::new("Add…").id("add").on_click(cx.msg(Msg::Add))))
            .child(div().flex_1().min_h_0().flex().flex_col().child(ScrollView::new(&self.scroll).background(theme::palette().document_background).child(list)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(m::TIGHT))
                    .child(CheckBox::new("Remember what I tell Mike", self.on).id("remember").on_toggle(cx.msg_with(|on: &bool| Msg::Remember(*on))))
                    .children(name.map(|n| CheckBox::new(SharedString::from(tr!("Use my name, {}, in mails, letters and forms", n)), self.name.is.is_some()).id("name").on_toggle(cx.msg_with(|on: &bool| Msg::Name(*on))))),
            )
            .into_element()
    }

    /// And the one with what they did together.
    fn did(&self, cx: &mut Cx<Self>) -> Element {
        let list = self.past.draw(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(StringView::new("What you and Mike did, in short lines. Ask about it, and the lines that fit your question go to the model.").dim(true).wrap(true))
            .child(row().child(div().flex_1().min_w_0().child(TextControl::new(cx, &self.past.find))).child(self.past.forget_all(cx)))
            .child(div().flex_1().min_h_0().flex().flex_col().child(ScrollView::new(&self.past.scroll).background(theme::palette().document_background).child(list)))
            .child(CheckBox::new("Keep a diary of what we do, for a year", self.past.is_kept()).id("keep-diary").on_toggle(cx.msg_with(|on: &bool| Msg::Keep(*on))))
            .into_element()
    }
}

fn row() -> impl ParentElement + IntoElement {
    div().flex().items_center().gap(px(m::SPACING))
}

/// What was forgotten, to take back.
fn forgotten(gone: &[Kept]) -> String {
    let lines = gone.iter().map(Kept::lines).sum::<usize>();
    if lines > 1 {
        return tr!("Forgotten: {} lines of the diary.", lines).to_string();
    }
    tr!("Forgotten: “{}”.", gone.iter().map(|g| g.name().map_or(g.said.as_str(), |(name, _)| name)).collect::<Vec<_>>().join("”, “")).to_string()
}

impl View for Memory {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Look => {
                self.past.look(cx);
                return cx.work(read, Msg::Read);
            }
            Msg::Tab(i) => self.tab = i,
            Msg::Page(asked, Ok(page)) => self.past.came(asked, page, cx),
            Msg::Page(_, Err(why)) => self.error = Some(why),
            Msg::TypedPast => return self.past.look(cx),
            Msg::Earlier => return self.past.earlier(cx),
            Msg::ChooseLine(id) => self.past.choose(id),
            Msg::ForgetLine => {
                let Some(given) = self.past.gone() else { return };
                cx.send(Msg::ForgetFound(given));
                return;
            }
            Msg::ForgetAll => {
                let Some((given, asks)) = self.past.all(cx) else { return };
                let to = cx.messenger();
                open_alert(cx, tr!("Mike’s Memory"), "warning", &asks, &[tr!("Forget"), tr!("Cancel")], move |c, _| {
                    if *c == Some(0) {
                        let _ = to.send(Msg::ForgetFound(given.clone()));
                    }
                });
                return;
            }
            Msg::ForgetFound(given) => {
                self.error = None;
                return cx.work(move || forget(&given), Msg::Forgotten);
            }
            Msg::Keep(on) => return cx.work(move || diary::keep(on), Msg::Undone),
            Msg::Read(Ok(told)) => {
                self.on = told.on;
                self.name = told.name.clone();
                self.all = Some(told.all());
            }
            Msg::Read(Err(why)) | Msg::Forgotten(Err(why)) | Msg::Undone(Err(why)) => self.error = Some(why),
            Msg::Typed => {}
            Msg::Choose(key) => self.chosen = Some(key),
            Msg::Add if !self.open => self.edit(None, cx),
            Msg::Edit if !self.open => {
                let Some(one) = self.one().cloned() else { return };
                self.edit(Some(one), cx);
            }
            Msg::Edited(changed) => {
                self.open = false;
                if changed {
                    return cx.work(read, Msg::Read);
                }
            }
            Msg::Forget if !self.open => {
                let Some(given) = self.one().map(One::gone) else { return };
                self.error = None;
                return cx.work(move || forget(&given), Msg::Forgotten);
            }
            Msg::Forgotten(Ok(gone)) => {
                hub().feed().forgotten(&gone);
                hub().changed();
                (self.gone, self.chosen) = (gone, None);
                cx.send(Msg::Look);
            }
            Msg::Undo => {
                let changes: Vec<serde_json::Value> = self.gone.drain(..).filter_map(|g| g.change).collect();
                cx.work(move || undo(&changes), Msg::Undone);
            }
            Msg::Undone(Ok(())) => {
                cx.send(Msg::Look);
                return;
            }
            Msg::Remember(on) => {
                self.on = on;
                cx.work(move || hub().set(&[("memory.told", on.to_string())]), Msg::Undone);
            }
            Msg::Name(on) => return cx.work(move || hub().set(&[("memory.name", if on { "account" } else { "" }.into())]), Msg::Undone),
            Msg::Add | Msg::Edit | Msg::Forget => return,
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let page = if self.tab == 0 { self.told(cx) } else { self.did(cx) };
        let tabs = ["What You Told Mike", "What We Did"].map(SharedString::from).to_vec();
        let undo = (!self.gone.is_empty()).then(|| line(forgotten(&self.gone), "Undo", "undo", cx.msg(Msg::Undo)));
        div()
            .size_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_: &mut Memory, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" {
                    cx.close_window();
                }
            }))
            .child(div().flex_1().min_h_0().flex().flex_col().child(TabView::new("memory-tabs", tabs, self.tab).on_select(cx.msg_with(|i: &usize| Msg::Tab(*i))).child(page)))
            .children(undo)
            .children(self.error.clone().map(inline_error))
            .into_element()
    }
}

#[derive(Clone)]
enum Input {
    Typed,
    Always(bool),
    Save,
    Saved(Result<(), String>),
    Cancel,
}

/// The window for one of them, or a new one.
struct Edit {
    was: Option<One>,
    /// The words; for a name, the name.
    said: Child<TextField>,
    /// When it counts; for a name, what it stands for.
    when: Child<TextField>,
    always: bool,
    saving: bool,
    saved: bool,
    error: Option<String>,
    to: Messenger<Msg>,
    focus: FocusHandle,
}

impl Edit {
    fn new(was: Option<One>, to: Messenger<Msg>, cx: &mut Cx<Self>) -> Edit {
        let (said, when, always) = match &was {
            None => (String::new(), String::new(), false),
            Some(One::Name(n)) => (n.name.clone(), n.is.clone(), false),
            Some(One::Memo(m)) => (m.said.clone(), m.when.join(", "), m.always),
            Some(One::Standing(s)) => (s.clone(), String::new(), true),
        };
        let (one, other) = if matches!(was, Some(One::Name(_))) { ("When I say", "I mean") } else { ("Mike should know", "For") };
        let said = text_field(cx, |f| f.name(one).max_len(400).no_controls().with_text(said));
        let when = text_field(cx, |f| f.name(other).max_len(1000).no_controls().with_text(when));
        for field in [&said, &when] {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| cx.send(if matches!(e, TextFieldEvent::Entered) { Input::Save } else { Input::Typed }));
        }
        said.focus(cx);
        Edit { was, said, when, always, saving: false, saved: false, error: None, to, focus: FocusHandle::new() }
    }

    fn said(&self, cx: &Cx<Self>) -> String {
        self.said.read(cx).text().trim().to_owned()
    }

    /// What `mike memory put` is given.
    fn given(&self, cx: &Cx<Self>) -> String {
        let (said, when) = (self.said(cx), self.when.read(cx).text().trim().to_owned());
        let list: Vec<&str> = when.split([',', '，', '、']).map(str::trim).filter(|w| !w.is_empty()).collect();
        match &self.was {
            Some(One::Name(n)) => serde_json::json!({ "was": n.name, "name": said, "is": when }),
            Some(One::Memo(m)) => serde_json::json!({ "id": m.id, "said": said, "when": list, "always": self.always }),
            Some(One::Standing(s)) => serde_json::json!({ "standing": s, "said": said, "when": list, "always": self.always }),
            None => serde_json::json!({ "said": said, "when": list, "always": self.always }),
        }
        .to_string()
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        let _ = self.to.send(Msg::Edited(self.saved));
    }
}

impl View for Edit {
    type Message = Input;

    fn message(&mut self, message: Input, cx: &mut Cx<Self>) {
        match message {
            Input::Typed => {}
            Input::Always(on) => self.always = on,
            Input::Save if self.saving || self.said(cx).is_empty() => return,
            Input::Save => {
                self.saving = true;
                self.error = None;
                let given = self.given(cx);
                cx.work(move || ask(&["put"], Some(&given)).map(|_| ()), Input::Saved);
            }
            Input::Saved(Ok(())) => {
                self.saved = true;
                cx.close_window();
            }
            Input::Saved(Err(why)) => {
                self.saving = false;
                self.error = Some(why);
            }
            Input::Cancel => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let under = || div().pl(px(DIVIDER));
        let about = |words: &'static str| under().child(StringView::new(words).dim(true).wrap(true));
        let form = div().w_full().p(px(m::WINDOW_INSET)).flex().flex_col().gap(px(m::STACK)).track_focus(&self.focus).on_key_down(cx.listener(|_: &mut Edit, e: &KeyDownEvent, cx| {
            if e.keystroke.key == "escape" {
                cx.close_window();
            }
        }));
        let form = if matches!(self.was, Some(One::Name(_))) {
            form.child(TextControl::new(cx, &self.said).label("When I say:").divider(DIVIDER))
                .child(TextControl::new(cx, &self.when).label("I mean:").divider(DIVIDER))
                .child(about("An app, something it does at once (“Key Light: Turn Off”), a folder, a file, a web address or one of your services."))
        } else {
            let form = form.child(TextControl::new(cx, &self.said).label("Mike should know:").divider(DIVIDER));
            let form = if self.was.is_none() { form.child(about("In your own words: “I like my mails short”. Or a name: “The lamp is Key Light”.")) } else { form };
            let form = if self.always {
                form
            } else {
                form.child(TextControl::new(cx, &self.when).label("For:").divider(DIVIDER)).child(about("Mike goes by it when you use a word of the sentence. Here you can give others, with commas between them: mail, reply, letter."))
            };
            form.child(under().child(CheckBox::new("With everything I ask", self.always).id("always").on_toggle(cx.msg_with(|on: &bool| Input::Always(*on)))))
        };
        let ready = !self.saving && !self.said(cx).is_empty();
        form.children(self.error.clone().map(inline_error))
            .child(
                button_row()
                    .child(Button::new("Cancel").on_click(cx.msg(Input::Cancel)))
                    .child(Button::new(if self.was.is_some() { "Save" } else { "Add" }).default(true).enabled(ready).on_click(cx.msg(Input::Save))),
            )
            .into_element()
    }
}

/// Quiet words that may wrap, and a link after them, or below when there is no
/// room.
fn line(words: String, link: &'static str, id: impl Into<SharedString>, does: impl Fn(&ClickEvent, &mut WindowCx) + 'static) -> Element {
    let link = LinkButton::new(link).id(id.into()).on_click(does);
    // (As wide as it needs, said outright: a line that had to guess its own
    // width lay over the one below it when it just didn't fit.)
    let wide = f32::from(style::text_width(words.clone(), style::SMALL_SIZE, style::ui_font(FontWeight::NORMAL))).ceil() + 1.0;
    let said = (!words.is_empty()).then(|| div().w(px(wide)).max_w_full().flex_shrink_0().child(StringView::new(words).dim(true).small(true).wrap(true)));
    div().flex().flex_wrap().items_end().gap_x(px(m::SPACING)).children(said).child(div().flex_shrink_0().child(link)).into_element()
}

/// Under a reply: what was noted for it, gone by or forgotten.
pub fn under(e: &Entry, cx: &Cx<view::Mike>) -> Vec<Element> {
    let one = |(i, k): (usize, &Kept)| {
        let does = |undoes: bool| cx.msg(view::Msg::Memory(e.id, i, undoes));
        let id = format!("memory-{}-{i}", e.id);
        // (The reply itself may have said so.)
        let said = e.came.contains(&k.said);
        if let Some((heard, meant)) = k.misheard() {
            let said = e.came.contains(heard) && e.came.contains(meant);
            return match k.what.as_str() {
                "offer" => Some(line(tr!("Take “{}” as “{}” from now on?", heard, meant), "Yes", id, does(false))),
                "noted" => Some(line(if said { String::new() } else { tr!("From now on “{}” is taken as “{}”.", heard, meant) }, "Undo", id, does(true))),
                _ => None,
            };
        }
        match k.what.as_str() {
            "offer" => k.name().map(|(name, is)| line(tr!("For “{}”, always use {}?", name, is), "Yes", id, does(false))),
            "noted" => {
                let noted = || k.name().map_or_else(|| tr!("Noted: “{}”.", k.said), |(name, is)| tr!("From now on “{}” is {}.", name, is));
                Some(line(if said { String::new() } else { noted().to_string() }, "Undo", id, does(true)))
            }
            "forgotten" => Some(line(if said { String::new() } else { forgotten(std::slice::from_ref(k)) }, "Undo", id, does(true))),
            "went" => Some(line(tr!("Went by “{}”.", k.said), "Forget", id, does(false))),
            "diary" => Some(line(diary::looked(k.change.as_ref().unwrap_or(&serde_json::Value::Null)), "Mike’s Memory…", id, cx.msg(view::Msg::Past))),
            "undone" => Some(StringView::new("Undone.").dim(true).small(true).into_element()),
            _ => None,
        }
    };
    e.memory.iter().enumerate().filter_map(one).collect()
}

/// Takes back what was noted or forgotten, or forgets what Mike went by: what
/// it is then.
pub fn change(k: Kept, undoes: bool) -> Result<Kept, String> {
    if undoes {
        undo(&k.change.into_iter().collect::<Vec<_>>())?;
        return Ok(Kept { what: "undone".into(), said: k.said, id: k.id, change: None });
    }
    if k.what == "offer" {
        let yes: Vec<Kept> = serde_json::from_str(&ask(&["again"], Some(&k.change.unwrap_or_default().to_string()))?).map_err(|e| e.to_string())?;
        return yes.into_iter().next().ok_or_else(String::new);
    }
    let given = if k.id == 0 { serde_json::json!({ "standing": k.said }) } else { serde_json::json!({ "id": k.id }) };
    forget(&given.to_string())?.into_iter().next().ok_or_else(|| tr!("It was forgotten already.").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_the_settings_lines_last() {
        let memo = |id: u64, on: &str, always| Memo { id, said: format!("memo {id}"), on: on.into(), always, ..Memo::default() };
        let name = Name { name: "lamp".into(), is: "Key Light".into(), on: "2026-12-30".into(), here: true };
        let told = Told { on: true, memos: vec![memo(1, "2026-12-28", false), memo(2, "2027-01-01", true), memo(3, "2027-01-01", false)], names: vec![name], standing: vec!["Use Thunderbird for email".into()], name: Person::default() };
        let all = told.all();
        assert_eq!(all.iter().map(One::key).collect::<Vec<_>>(), ["memo-3", "memo-2", "name-lamp", "memo-1", "line-Use Thunderbird for email"]);
        assert!(all[2].has("key light") && !all[2].has("mail") && all[4].has("mail"));
        assert_eq!(day("1970-01-01"), when::day(43_200, when::now()));
        assert_eq!(day("2027-03-01"), when::day(1_803_902_400, when::now()));
        assert_eq!((all[1].beside().as_str(), all[4].beside().as_str(), day("")), ("Always", "Always", String::new()));
    }
}
