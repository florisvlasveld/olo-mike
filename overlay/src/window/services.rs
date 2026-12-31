//! Mike Settings ▸ Services: the person's MCP servers, which Mike's jobs ask
//! and act through. Mike's own program knows them (`mike mcp json|check|add|
//! remove|notes|sign-in`) and keeps them in its settings file; here they are
//! listed, added, taken away, written about and signed in to, each at once and
//! not with the dialog's Save.

use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader, Write as _},
    process::{Child as Process, Command, Stdio},
    sync::{Arc, Mutex},
};

use olo_kit::{
    Child, Cx, Element, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent, Messenger, MouseButton, MouseDownEvent, ParentElement as _, ScrollHandle, SharedString, Styled as _,
    View, WindowOptions, div, metrics as m, open_window_here, px, theme, tr,
    widgets::{Button, Column, ColumnListView, ListModel, MenuField, ScrollView, StringView, TextControl, TextField, TextFieldEvent, button_row, inline_error, list_height, open_alert, text_field},
    words,
};
use olo_xdg::open::{Target, open};
use serde::Deserialize;

use crate::{core, hub::hub};

/// A server, as `mike mcp json` tells of it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Service {
    name: String,
    place: String,
    oauth: bool,
    /// What the person says of it.
    notes: String,
    /// Why Mike leaves it out: what is wrong with it in the settings file.
    problem: Option<String>,
}

/// What came of connecting to one, as `mike mcp check` tells it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Checked {
    tools: u64,
    trouble: Option<Trouble>,
    problem: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Trouble {
    NeedsSignIn,
    WantsToken,
    TokenRefused,
    NoAnswer,
    CantStart,
    #[serde(other)]
    Other,
}

/// How a service is, in a word or two.
fn state(service: &Service, checked: Option<&Checked>, signing: bool) -> SharedString {
    if signing {
        return tr!("Signing in…").into();
    }
    if service.problem.is_some() {
        return tr!("Left out").into();
    }
    let Some(checked) = checked else { return tr!("Checking…").into() };
    match checked.trouble {
        None => words::count(checked.tools, "1 tool", "{n} tools").into(),
        Some(Trouble::NeedsSignIn) => tr!("Not signed in").into(),
        Some(Trouble::WantsToken) => tr!("Asks for a token").into(),
        Some(Trouble::TokenRefused) => tr!("Refuses the token").into(),
        Some(Trouble::NoAnswer) => tr!("Doesn’t answer").into(),
        Some(Trouble::CantStart) => tr!("Can’t be started").into(),
        Some(Trouble::Other) => tr!("Doesn’t work").into(),
    }
}

/// What is wrong with it and what helps, for under the list.
fn trouble(service: &Service, checked: Option<&Checked>) -> Option<String> {
    if let Some(problem) = &service.problem {
        return Some(problem.clone());
    }
    let checked = checked?;
    match checked.trouble? {
        // (The button under the list says it.)
        Trouble::NeedsSignIn => None,
        Trouble::WantsToken => Some(tr!("{} asks for a token or a sign-in. Remove it, and add it again with one.", service.name).to_string()),
        _ => checked.problem.as_deref().map(core::sentence),
    }
}

fn ask(words: &[&str], given: Option<&str>) -> Result<String, String> {
    program("mcp", words, given)
}

/// Runs `mike WHAT …` with `given` on its stdin; what it printed.
pub fn program(what: &str, words: &[&str], given: Option<&str>) -> Result<String, String> {
    let told = |e: std::io::Error| tr!("{} can’t be started: {}.", "Mike", e).to_string();
    let mut child =
        Command::new(core::program()).arg(what).args(words).stdin(if given.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(told)?;
    if let (Some(given), Some(mut to)) = (given, child.stdin.take()) {
        // (One that has ended says why itself.)
        let _ = to.write_all(given.as_bytes());
    }
    let out = child.wait_with_output().map_err(told)?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(why(&String::from_utf8_lossy(&out.stderr))) }
}

/// Why it failed: the last thing it said. (What is wrong in the settings file
/// comes before.)
fn why(said: &str) -> String {
    core::sentence(said.trim().lines().last().unwrap_or_default().trim_start_matches("mike: "))
}

fn read() -> Result<Vec<Service>, String> {
    serde_json::from_str(&ask(&["json"], None)?).map_err(|e| e.to_string())
}

fn check(name: &str) -> Checked {
    let failed = |why: String| Checked { trouble: Some(Trouble::Other), problem: Some(why), ..Checked::default() };
    match ask(&["check", name], None) {
        Ok(said) => serde_json::from_str(&said).unwrap_or_else(|e| failed(e.to_string())),
        Err(why) => failed(why),
    }
}

/// The address to sign in at that `line` of `mike mcp sign-in` gives, if it
/// does. The service chose it, so nothing but a web page is opened.
fn address(line: &str) -> Option<&str> {
    Some(line.trim()).filter(|l| l.starts_with("https://") || l.starts_with("http://"))
}

/// Mike's program, waiting for the person to sign in in their browser; it
/// gives up when this goes.
#[derive(Clone, Default)]
struct SignIn(Arc<Mutex<Option<Process>>>);

impl SignIn {
    /// Opens the browser at `name`'s sign-in; back when it is done, or was
    /// stopped. Off the UI thread.
    fn run(&self, name: &str) -> Result<(), String> {
        let mut child = Command::new(core::program())
            .args(["mcp", "sign-in", name])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| tr!("{} can’t be started: {}.", "Mike", e))?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        *self.0.lock().unwrap() = Some(child);
        let mut opened = Ok(());
        // (Its end closes this, whoever ended it.)
        for line in out.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
            if let Some(url) = address(&line)
                && let Err(e) = open(&Target::Url(url.to_owned()))
            {
                opened = Err(tr!("The browser can’t be opened: {}", e).to_string());
                self.stop();
            }
        }
        opened?;
        let said = err.map(std::io::read_to_string).and_then(Result::ok).unwrap_or_default();
        // (Gone: the person stopped it, and there is nothing to say.)
        let Some(mut child) = self.0.lock().unwrap().take() else { return Err(String::new()) };
        if child.wait().is_ok_and(|s| s.success()) { Ok(()) } else { Err(why(&said)) }
    }

    fn stop(&self) {
        if let Some(mut child) = self.0.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[derive(Clone)]
pub enum Msg {
    /// The tab is shown: which there are, and how each is.
    Shown,
    Read(Result<Vec<Service>, String>),
    Checked(String, Checked),
    Selected,
    Add,
    /// The window for a new one closed; the name of the one it added.
    Added(Option<String>),
    Remove,
    Removing(String),
    Removed(Result<(), String>),
    Notes,
    /// The window for its notes closed; whether they are others now.
    Noted(bool),
    SignIn,
    SignedIn(String, Result<(), String>),
}

/// The tab's page.
pub struct Services {
    /// None until they are read.
    all: Option<Vec<Service>>,
    checked: HashMap<String, Checked>,
    list: ListModel,
    /// The one that is selected, by its name.
    selected: Option<String>,
    adding: bool,
    /// The window for the notes about one is open.
    noting: bool,
    /// The one being signed in to.
    signing: Option<String>,
    sign_in: SignIn,
    error: Option<String>,
}

/// How many the list has room for before it scrolls.
const ROWS: usize = 6;

impl Services {
    pub fn new() -> Services {
        Services { all: None, checked: HashMap::new(), list: ListModel::new(false), selected: None, adding: false, noting: false, signing: None, sign_in: SignIn::default(), error: None }
    }

    fn chosen(&self) -> Option<&Service> {
        self.all.as_ref()?.iter().find(|s| Some(&s.name) == self.selected.as_ref())
    }

    fn check(&mut self, name: String, cx: &mut Cx<Self>) {
        self.checked.remove(&name);
        cx.work(move || (check(&name), name), |(checked, name)| Msg::Checked(name, checked));
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        self.sign_in.stop();
    }
}

impl View for Services {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Shown => {
                cx.work(read, Msg::Read);
                return;
            }
            Msg::Read(Ok(all)) => {
                for s in all.iter().filter(|s| s.problem.is_none()) {
                    self.check(s.name.clone(), cx);
                }
                let row = all.iter().position(|s| Some(&s.name) == self.selected.as_ref()).or((!all.is_empty()).then_some(0));
                self.selected = row.map(|r| all[r].name.clone());
                self.list.state_mut().selected.clear();
                if let Some(row) = row {
                    self.list.select_row(row);
                }
                self.all = Some(all);
            }
            Msg::Read(Err(why)) => self.error = Some(why),
            Msg::Checked(name, checked) => _ = self.checked.insert(name, checked),
            Msg::Selected => {
                self.selected = self.list.selected_row().and_then(|r| self.all.as_ref()?.get(r)).map(|s| s.name.clone());
                self.error = None;
            }
            Msg::Add if !self.adding => {
                self.error = None;
                let to = cx.messenger();
                self.adding = open_window_here(cx, Add::options(), move |cx| Add::new(to, cx)).is_some();
            }
            Msg::Added(name) => {
                self.adding = false;
                if name.is_some() {
                    self.selected = name;
                    cx.work(read, Msg::Read);
                }
            }
            Msg::Remove => {
                let Some(name) = self.selected.clone() else { return };
                let to = cx.messenger();
                let asks = format!("{}\n\n{}", tr!("Remove {}?", name), tr!("Mike no longer uses it, and forgets its sign-in or token."));
                open_alert(cx, tr!("Remove Service"), "warning", &asks, &["Cancel", "Remove"], move |choice, _| {
                    if *choice == Some(1) {
                        to.send(Msg::Removing(name.clone()));
                    }
                });
                return;
            }
            Msg::Removing(name) => {
                self.error = None;
                cx.work(move || ask(&["remove", &name], None).map(|_| hub().again()), Msg::Removed);
            }
            Msg::Removed(how) => {
                self.error = how.err();
                cx.work(read, Msg::Read);
            }
            Msg::Notes => {
                let Some(service) = self.chosen().filter(|_| !self.noting).cloned() else { return };
                self.error = None;
                let to = cx.messenger();
                self.noting = open_window_here(cx, Notes::options(), move |cx| Notes::new(service, to, cx)).is_some();
            }
            Msg::Noted(others) => {
                self.noting = false;
                if others {
                    cx.work(read, Msg::Read);
                }
            }
            Msg::SignIn if self.signing.is_some() => self.sign_in.stop(),
            Msg::SignIn => {
                let Some(name) = self.selected.clone() else { return };
                self.error = None;
                self.signing = Some(name.clone());
                let sign_in = self.sign_in.clone();
                cx.work(move || (sign_in.run(&name).inspect(|()| hub().again()), name), |(how, name)| Msg::SignedIn(name, how));
            }
            Msg::SignedIn(name, how) => {
                self.signing = None;
                self.error = how.err().filter(|why| !why.is_empty());
                self.check(name, cx);
            }
            Msg::Add => return,
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let rows = self.all.as_ref().map_or(0, Vec::len);
        let columns = vec![Column::new("Name", 116.0).no_sort(), Column::new("Address", 178.0).no_sort(), Column::new("State", 130.0).no_sort()];
        let list = ColumnListView::new(cx, "services", &self.list, columns, rows, |v: &Services, cell, g| {
            let Some(s) = v.all.as_ref().and_then(|all| all.get(cell.row)) else { return };
            match cell.column {
                0 => cell.text(g, s.name.clone()),
                1 => cell.text(g, s.place.clone()),
                _ => cell.text(g, state(s, v.checked.get(&s.name), v.signing.as_ref() == Some(&s.name))),
            }
        })
        .type_select(|v: &Services, row| v.all.as_ref().and_then(|all| all.get(row)).map(|s| s.name.clone()).unwrap_or_default().into())
        .empty_text(if self.all.is_some() { tr!("No services yet.") } else { "" })
        .on_select(cx.msg(Msg::Selected));
        let chosen = self.chosen();
        let mut buttons = div()
            .flex()
            .items_center()
            .gap(px(m::SPACING))
            .child(Button::new("Add…").id("add-service").enabled(!self.adding).on_click(cx.msg(Msg::Add)))
            .child(Button::new("Remove…").id("remove-service").enabled(chosen.is_some() && self.signing.is_none()).on_click(cx.msg(Msg::Remove)))
            // (Of one that is left out, the settings file has to be put right first.)
            .child(Button::new("Notes…").id("service-notes").enabled(chosen.is_some_and(|s| s.problem.is_none()) && !self.noting).on_click(cx.msg(Msg::Notes)));
        if self.signing.is_some() {
            buttons = buttons.child(Button::new("Stop").id("sign-in").on_click(cx.msg(Msg::SignIn)));
        } else if chosen.is_some_and(|s| s.oauth) {
            buttons = buttons.child(Button::new("Sign In…").id("sign-in").on_click(cx.msg(Msg::SignIn)));
        }
        let mut page = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(StringView::new("MCP servers that Mike’s jobs can look things up in and change things in. Adding and removing takes effect at once.").dim(true).wrap(true))
            .child(div().w_full().h(px(list_height(ROWS, m::LIST_ROW, true))).child(list))
            .child(buttons);
        if self.signing.is_some() {
            page = page.child(StringView::new("Go on in your browser. Mike waits five minutes for you.").dim(true).wrap(true));
        }
        if let Some(why) = self.error.clone().or_else(|| trouble(chosen?, self.checked.get(&chosen?.name))) {
            page = page.child(inline_error(why));
        }
        page.child(StringView::new("Which of its tools ask you first, a service’s variables and more are in the settings file.").dim(true).wrap(true)).into_element()
    }
}

#[derive(Clone)]
enum Note {
    Typed,
    Save,
    Saved(Result<(), String>),
    Cancel,
}

/// The window for what the person says of a service, for the jobs that use it.
struct Notes {
    to: Messenger<Msg>,
    service: Service,
    text: Child<TextField>,
    scroll: ScrollHandle,
    saving: bool,
    saved: bool,
    error: Option<String>,
}

/// How high the box for them is.
const NOTES: f32 = 120.0;

impl Notes {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Notes for Mike", 420.0, 1.0).dialog().child() }
    }

    fn new(service: Service, to: Messenger<Msg>, cx: &mut Cx<Self>) -> Notes {
        let scroll = ScrollHandle::new();
        let text = text_field(cx, |f| f.name("Notes for Mike").multiline(false).max_len(4000).with_text(service.notes.clone()).scrolled_by(&scroll));
        cx.subscribe(&text, |_, _: &TextFieldEvent, cx| cx.send(Note::Typed));
        text.focus(cx);
        Notes { to, service, text, scroll, saving: false, saved: false, error: None }
    }
}

/// However it closes, the tab hears of it.
impl Drop for Notes {
    fn drop(&mut self) {
        self.to.send(Msg::Noted(self.saved));
    }
}

impl View for Notes {
    type Message = Note;

    fn message(&mut self, message: Note, cx: &mut Cx<Self>) {
        match message {
            Note::Typed => {}
            Note::Save if self.saving => return,
            Note::Save => {
                let (name, text) = (self.service.name.clone(), self.text.read(cx).text().trim().to_owned());
                if text == self.service.notes.trim() {
                    cx.close_window();
                    return;
                }
                self.saving = true;
                self.error = None;
                cx.work(move || ask(&["notes", &name], Some(&text)).map(|_| hub().again()), Note::Saved);
            }
            Note::Saved(Ok(())) => {
                self.saved = true;
                cx.close_window();
            }
            Note::Saved(Err(why)) => {
                self.saving = false;
                self.error = Some(why);
            }
            Note::Cancel => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let about = tr!("What Mike should know about {}: what you use it for, and how. Mike reads this for a longer job, not for a command.", self.service.name);
        let below = cx.listener(|v: &mut Notes, _: &MouseDownEvent, cx| {
            v.text.focus(cx);
            v.text.update(cx, |f, cx| f.caret_to_end(cx));
        });
        let text = ScrollView::new(&self.scroll).auto_hide(true).focused(self.text.read(cx).is_focused()).background(theme::palette().document_background).child(
            // (A click under the last line is in the text too.)
            div().min_h(px(NOTES - 4.0)).flex().flex_col().px(px(m::TIGHT)).py(px(m::TIGHT / 2.0)).child(&self.text).child(div().flex_1().on_mouse_down(MouseButton::Left, below)),
        );
        let mut form = div()
            .w_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .on_key_down(cx.listener(|_: &mut Notes, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" {
                    cx.close_window();
                }
            }))
            .child(StringView::new(about).wrap(true))
            .child(div().w_full().h(px(NOTES)).child(text));
        if let Some(why) = &self.error {
            form = form.child(inline_error(why.clone()));
        }
        form.child(button_row().child(Button::new("Cancel").on_click(cx.msg(Note::Cancel))).child(Button::new("Save").default(true).enabled(!self.saving).on_click(cx.msg(Note::Save)))).into_element()
    }
}

/// What a new service is, in the order of the menu.
const KINDS: [&str; 2] = ["A server with an address", "A program Mike starts"];
const PROGRAM: usize = 1;
/// How Mike gets in, in the order of the menu.
const WAYS: [&str; 4] = ["Without signing in", "I sign in, in my browser", "With a token", "With a token in a file"];
const BROWSER: usize = 1;
const TOKEN: usize = 2;
const TOKEN_FILE: usize = 3;
/// What a field shows while it is empty: a name, an address, a command and a
/// token's file.
const EXAMPLES: [&str; 4] = ["notes", "https://example.com/mcp", "npx -y notes-mcp", "~/.config/notes/token"];
/// Where the window's fields begin.
const DIVIDER: f32 = 92.0;

#[derive(Clone)]
enum Input {
    Typed,
    Kind(usize),
    Way(usize),
    Add,
    Added(Result<String, String>),
    Cancel,
}

/// The window for a new service.
struct Add {
    to: Messenger<Msg>,
    name: Child<TextField>,
    kind: usize,
    url: Child<TextField>,
    command: Child<TextField>,
    way: usize,
    token: Child<TextField>,
    token_file: Child<TextField>,
    adding: bool,
    added: Option<String>,
    error: Option<String>,
    focus: FocusHandle,
}

impl Add {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Add Service", 440.0, 1.0).dialog().child() }
    }

    fn new(to: Messenger<Msg>, cx: &mut Cx<Self>) -> Add {
        let name = text_field(cx, |f| f.name("Name").max_len(32).no_controls().hint(EXAMPLES[0]));
        let url = text_field(cx, |f| f.name("Address").max_len(2000).no_controls().hint(EXAMPLES[1]));
        let command = text_field(cx, |f| f.name("Command").max_len(4000).no_controls().hint(EXAMPLES[2]));
        let token = text_field(cx, |f| f.name("Token").max_len(8000).no_controls().password(true).secret(true));
        let token_file = text_field(cx, |f| f.name("Token file").max_len(4000).no_controls().path().hint(EXAMPLES[3]));
        for field in [&name, &url, &command, &token, &token_file] {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| cx.send(if matches!(e, TextFieldEvent::Entered) { Input::Add } else { Input::Typed }));
        }
        name.focus(cx);
        Add { to, name, kind: 0, url, command, way: 0, token, token_file, adding: false, added: None, error: None, focus: FocusHandle::new() }
    }

    /// What `mike mcp add` is given; none while something is still to be
    /// filled in.
    fn given(&self, cx: &Cx<Self>) -> Option<(String, serde_json::Value)> {
        let text = |field: &Child<TextField>| Some(field.read(cx).text().trim().to_owned()).filter(|t| !t.is_empty());
        let name = text(&self.name)?;
        if self.kind == PROGRAM {
            return Some((name, serde_json::json!({ "command": text(&self.command)? })));
        }
        let mut given = serde_json::json!({ "url": text(&self.url)? });
        match self.way {
            BROWSER => given["oauth"] = true.into(),
            TOKEN => given["token"] = text(&self.token)?.into(),
            TOKEN_FILE => given["token_file"] = text(&self.token_file)?.into(),
            _ => {}
        }
        Some((name, given))
    }
}

/// However it closes, the tab hears of it.
impl Drop for Add {
    fn drop(&mut self) {
        self.to.send(Msg::Added(self.added.take()));
    }
}

impl View for Add {
    type Message = Input;

    fn message(&mut self, message: Input, cx: &mut Cx<Self>) {
        match message {
            Input::Typed => {}
            Input::Kind(kind) => self.kind = kind,
            Input::Way(way) => self.way = way,
            Input::Add if self.adding => return,
            Input::Add => {
                let Some((name, given)) = self.given(cx) else { return };
                self.adding = true;
                self.error = None;
                cx.work(move || ask(&["add", &name], Some(&given.to_string())).map(|_| hub().again()).map(|()| name), Input::Added);
            }
            Input::Added(Ok(name)) => {
                self.token.update(cx, |f, cx| f.clear_secret(cx));
                self.added = Some(name);
                cx.close_window();
            }
            Input::Added(Err(why)) => {
                self.adding = false;
                self.error = Some(why);
            }
            Input::Cancel => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let about = |words: &'static str| div().pl(px(DIVIDER)).child(StringView::new(words).dim(true).wrap(true));
        let menu = |id: &'static str, all: &[&'static str], at: usize| MenuField::new(id, all.iter().map(|w| words::of(*w)).collect(), at).divider(DIVIDER);
        let mut form = div()
            .w_full()
            .p(px(m::WINDOW_INSET))
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_: &mut Add, e: &KeyDownEvent, cx| {
                if e.keystroke.key == "escape" {
                    cx.close_window();
                }
            }))
            .child(TextControl::new(cx, &self.name).label("Name:").divider(DIVIDER))
            .child(about("Letters, digits, - and _. You can say it to Mike: “look it up in notes”."))
            .child(menu("kind", &KINDS, self.kind).label("It is:").on_change(cx.msg_with(|i: &usize| Input::Kind(*i))));
        if self.kind == PROGRAM {
            form = form.child(TextControl::new(cx, &self.command).label("Command:").divider(DIVIDER)).child(about("As you would type it in a terminal. It runs as you, so add only what you trust."));
        } else {
            form = form
                .child(TextControl::new(cx, &self.url).label("Address:").divider(DIVIDER))
                .child(menu("way", &WAYS, self.way).label("Gets in:").on_change(cx.msg_with(|i: &usize| Input::Way(*i))));
            form = match self.way {
                BROWSER => form.child(about("Add it, and then choose Sign In….")),
                TOKEN => form.child(TextControl::new(cx, &self.token).label("Token:").divider(DIVIDER)).child(about("Mike keeps it in a file that only you can read.")),
                TOKEN_FILE => form.child(TextControl::new(cx, &self.token_file).label("Token file:").divider(DIVIDER)).child(about("Nobody but you may be able to read it (chmod 600).")),
                _ => form,
            };
        }
        if let Some(why) = &self.error {
            form = form.child(inline_error(why.clone()));
        }
        let ready = !self.adding && self.given(cx).is_some();
        form.child(button_row().child(Button::new("Cancel").on_click(cx.msg(Input::Cancel))).child(Button::new("Add").default(true).enabled(ready).on_click(cx.msg(Input::Add)))).into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(problem: Option<&str>) -> Service {
        Service { name: "notes".into(), problem: problem.map(str::to_owned), ..Service::default() }
    }

    /// As Mike's program tells them, a kind of trouble this window doesn't
    /// know yet too.
    #[test]
    fn says_how_a_service_is() {
        let said = |json: &str| serde_json::from_str::<Checked>(json).unwrap();
        let state = |s: &Service, c: Option<&Checked>| state(s, c, false).to_string();
        let notes = service(None);
        assert_eq!(state(&notes, None), "Checking…");
        assert_eq!(state(&notes, Some(&said(r#"{"tools":1,"trouble":null,"problem":null}"#))), "1 tool");
        assert_eq!(state(&notes, Some(&said(r#"{"tools":81}"#))), "81 tools");
        let out = said(r#"{"tools":0,"trouble":"needs_sign_in","problem":"the person hasn't signed in to it yet"}"#);
        assert_eq!((state(&notes, Some(&out)).as_str(), trouble(&notes, Some(&out))), ("Not signed in", None));
        let gone = said(r#"{"trouble":"no_answer","problem":"can't reach 127.0.0.1:9"}"#);
        assert_eq!((state(&notes, Some(&gone)).as_str(), trouble(&notes, Some(&gone)).as_deref()), ("Doesn’t answer", Some("Can't reach 127.0.0.1:9.")));
        assert_eq!(state(&notes, Some(&said(r#"{"trouble":"something_new"}"#))), "Doesn’t work");
        let wrong = service(Some("settings.toml, line 3: no such setting"));
        assert_eq!((state(&wrong, None).as_str(), trouble(&wrong, None).as_deref()), ("Left out", Some("settings.toml, line 3: no such setting")));
    }

    /// The last line says why; and only a web page is opened, whatever a
    /// service says its sign-in is.
    #[test]
    fn what_mikes_program_says() {
        assert_eq!(why("mike: settings.toml, line 3: no such setting\nmike: there is a service called notes already\n"), "There is a service called notes already.");
        assert_eq!(address("  https://example.com/authorize?x=1"), Some("https://example.com/authorize?x=1"));
        for other in ["Open this address to sign in to notes:", "  file:///etc/passwd", "  javascript:alert(1)", ""] {
            assert_eq!(address(other), None, "{other}");
        }
    }
}
