//! Mike Settings ▸ Words: the names and words Mike should know, and what it
//! hears instead. Mike's own program knows them and judges them (`mike words
//! json|set|remove|look|import|forget|judge`); here they are listed, found,
//! added, changed and taken from elsewhere, each at once and not with the
//! dialog's Save. A Mike that runs goes by a change at once too.

use olo_kit::{
    Child, Cx, Element, FocusHandle, InteractiveElement as _, IntoElement as _, KeyDownEvent, Messenger, ParentElement as _, SharedString, Styled as _, View, WindowOptions, div,
    file_panel::{self, FilePanel, PanelResult},
    metrics as m, open_window_here, px, tr, when,
    widgets::{
        Button, CheckBox, Column, ColumnListView, LinkButton, ListModel, StringView, TextControl, TextField, TextFieldEvent, button_row, inline_error, inline_warning, list_height, open_alert, text_field,
    },
    words,
};
use serde::Deserialize;

use crate::{hub::hub, services::program};

/// When something that is heard is corrected, as Mike judges it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    Always,
    /// With a capital, and not at the start of a sentence.
    AsName,
    Steers,
    Small,
    /// Two lists say something else of it.
    Disagrees,
    NoSpaces,
    /// Nothing was heard instead: a name to know.
    Known,
    #[serde(other)]
    Never,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Heard {
    heard: String,
    when: When,
    /// What it is corrected to now, when that is another word.
    other: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Word {
    meant: String,
    heard: Vec<Heard>,
    /// It is in the settings file, which Mike reads when it starts.
    settings: bool,
}

impl Word {
    /// What is heard for it, and where Mike is careful.
    fn heard(&self) -> String {
        let said = |h: &Heard| match h.when {
            When::Always | When::Known => h.heard.clone(),
            When::AsName => tr!("{} (as a name)", h.heard).to_string(),
            When::Disagrees => tr!("{} (two meanings)", h.heard).to_string(),
            When::NoSpaces => tr!("{} (not yet)", h.heard).to_string(),
            When::Steers | When::Small | When::Never => tr!("{} (never)", h.heard).to_string(),
        };
        self.heard.iter().map(said).collect::<Vec<_>>().join(", ")
    }

    fn has(&self, part: &str) -> bool {
        std::iter::once(&self.meant).chain(self.heard.iter().map(|h| &h.heard)).any(|w| w.to_lowercase().contains(part))
    }
}

/// A list from elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct List {
    id: String,
    from: String,
    /// When it was read, in seconds since 1970.
    at: i64,
    corrections: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Known {
    words: Vec<Word>,
    lists: Vec<List>,
}

fn ask(words: &[&str], given: Option<&str>) -> Result<String, String> {
    // (What is wrong with a list is said in the person's language.)
    program("words", words, given).map_err(|why| words::of_text(&why).to_string())
}

fn read() -> Result<Known, String> {
    serde_json::from_str(&ask(&["json"], None)?).map_err(|e| e.to_string())
}

/// Ends one correction. Off the UI thread, as all that asks.
pub fn off(heard: &str, meant: &str) -> Result<(), String> {
    ask(&["off", heard, meant], None).map(|_| ())
}

#[derive(Clone)]
pub enum Msg {
    /// The tab is shown.
    Shown,
    /// And this word is the one it is about.
    Find(String),
    Read(Result<Known, String>),
    Typed,
    Selected,
    Add,
    Edit,
    /// The window for a word closed; the word, if it changed something.
    Edited(Option<Saved>),
    Remove,
    Removed(Result<(), String>),
    Import,
    Lists,
    /// One of those windows closed; whether the lists are others now.
    Listed(bool),
}

/// The tab's page.
pub struct Corrections {
    /// None until they are read.
    all: Option<Known>,
    /// The words the search leaves, by their place in `all`.
    shown: Vec<usize>,
    search: Child<TextField>,
    list: ListModel,
    /// The one that is selected, as it is meant.
    selected: Option<String>,
    /// A window of it is open.
    open: bool,
    error: Option<String>,
}

/// How many the list has room for before it scrolls.
const ROWS: usize = 12;

impl Corrections {
    pub fn new(cx: &mut Cx<Self>) -> Corrections {
        let search = text_field(cx, |f| f.name("Find a word").max_len(80).no_controls().hint("Find a word"));
        cx.subscribe(&search, |_, _: &TextFieldEvent, cx| cx.send(Msg::Typed));
        Corrections { all: None, shown: Vec::new(), search, list: ListModel::new(false), selected: None, open: false, error: None }
    }

    fn chosen(&self) -> Option<&Word> {
        self.all.as_ref()?.words.iter().find(|w| Some(&w.meant) == self.selected.as_ref())
    }

    /// The rows for what is searched for, with the selected word in sight.
    fn sift(&mut self, cx: &mut Cx<Self>) {
        let part = self.search.read(cx).text().trim().to_lowercase();
        let words = self.all.as_ref().map_or(&[][..], |a| &a.words);
        self.shown = (0..words.len()).filter(|i| words[*i].has(&part)).collect();
        let row = self.shown.iter().position(|i| Some(&words[*i].meant) == self.selected.as_ref());
        self.list.state_mut().selected.clear();
        if let Some(row) = row {
            self.list.select_row(row);
            self.list.reveal(cx, row);
        }
    }

    fn edit(&mut self, word: Option<Word>, cx: &mut Cx<Self>) {
        let to = cx.messenger();
        self.error = None;
        self.open = open_word(cx, word, String::new(), move |saved| _ = to.send(Msg::Edited(saved)));
    }
}

impl View for Corrections {
    type Message = Msg;

    fn message(&mut self, message: Msg, cx: &mut Cx<Self>) {
        match message {
            Msg::Shown => return cx.work(read, Msg::Read),
            Msg::Find(word) => {
                self.search.update(cx, |f, cx| f.set_text("", cx));
                self.selected = Some(word);
                return cx.work(read, Msg::Read);
            }
            Msg::Read(Ok(all)) => {
                self.all = Some(all);
                self.sift(cx);
            }
            Msg::Read(Err(why)) => self.error = Some(why),
            Msg::Typed => self.sift(cx),
            Msg::Selected => {
                self.selected = self.list.selected_row().and_then(|r| self.all.as_ref()?.words.get(*self.shown.get(r)?)).map(|w| w.meant.clone());
                self.error = None;
            }
            Msg::Add if !self.open => self.edit(None, cx),
            Msg::Edit if !self.open => {
                let Some(word) = self.chosen().cloned() else { return };
                self.edit(Some(word), cx);
            }
            Msg::Edited(saved) => {
                self.open = false;
                if let Some(saved) = saved {
                    return cx.send(Msg::Find(saved.meant));
                }
            }
            Msg::Remove if !self.open => {
                let Some(word) = self.chosen().cloned() else { return };
                // (The one after it is selected then.)
                let next = self.list.selected_row().and_then(|r| self.shown.get(r + 1).or(self.shown.get(r.checked_sub(1)?)));
                self.selected = next.and_then(|i| self.all.as_ref()?.words.get(*i)).map(|w| w.meant.clone());
                self.error = None;
                cx.work(move || ask(&["remove", &word.meant], None).map(|_| again(word.settings)), Msg::Removed);
            }
            Msg::Removed(how) => {
                self.error = how.err();
                return cx.work(read, Msg::Read);
            }
            Msg::Import if !self.open => {
                let to = cx.messenger();
                self.error = None;
                self.open = open_window_here(cx, Import::options(), move |cx| Import::new(to, cx)).is_some();
            }
            Msg::Lists if !self.open => {
                let to = cx.messenger();
                let lists = self.all.as_ref().map(|a| a.lists.clone()).unwrap_or_default();
                self.error = None;
                self.open = open_window_here(cx, Lists::options(), move |cx| Lists::new(lists, to, cx)).is_some();
            }
            Msg::Listed(others) => {
                self.open = false;
                if others {
                    return cx.work(read, Msg::Read);
                }
            }
            Msg::Add | Msg::Edit | Msg::Remove | Msg::Import | Msg::Lists => return,
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        let columns = vec![Column::new("You mean", 170.0).no_sort(), Column::new("Mike hears", 330.0).no_sort()];
        let word = |v: &Corrections, row: usize| v.all.as_ref().and_then(|a| a.words.get(*v.shown.get(row)?)).cloned().unwrap_or_default();
        let any = self.all.as_ref().is_some_and(|a| !a.words.is_empty());
        let list = ColumnListView::new(cx, "words", &self.list, columns, self.shown.len(), move |v: &Corrections, cell, g| {
            let w = word(v, cell.row);
            cell.text(g, if cell.column == 0 { w.meant } else { w.heard() });
        })
        .type_select(move |v: &Corrections, row| word(v, row).meant.into())
        .empty_text(match &self.all {
            None => "",
            Some(_) if any => tr!("No matches"),
            Some(_) => tr!("No words yet. Add a name that Mike gets wrong, or import a list."),
        })
        .on_select(cx.msg(Msg::Selected))
        .on_open(cx.msg(Msg::Edit));
        let one = self.list.selected_row().is_some() && !self.open;
        let button = |label: &'static str, id: &'static str, on: bool, what: Msg| Button::new(label).id(id).enabled(on).on_click(cx.msg(what));
        let mut page = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(m::STACK))
            .child(StringView::new("Names and words Mike should know, and what it hears instead. Changes count at once.").dim(true).wrap(true))
            .children(any.then(|| TextControl::new(cx, &self.search)))
            .child(div().w_full().h(px(list_height(ROWS, m::LIST_ROW, true))).child(list))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(m::SPACING))
                    .child(button("Add…", "add-word", !self.open, Msg::Add))
                    .child(button("Edit…", "edit-word", one, Msg::Edit))
                    .child(button("Remove", "remove-word", one, Msg::Remove))
                    .child(div().flex_1())
                    .child(button("Import…", "import-words", !self.open, Msg::Import)),
            );
        if let Some(lists) = self.all.as_ref().map(|a| &a.lists).filter(|l| !l.is_empty()) {
            let count = words::count(lists.iter().map(|l| l.corrections).sum(), "1 correction", "{n} corrections");
            let from = if let [only] = &lists[..] { only.from.clone() } else { words::count(lists.len() as u64, "1 list", "{n} lists") };
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(m::SPACING))
                    .child(StringView::new(tr!("{} from {}.", count, from)).dim(true))
                    .child(LinkButton::new("Imported Lists…").id("lists").on_click(cx.msg(Msg::Lists))),
            );
        }
        page.children(self.error.clone().map(inline_error)).into_element()
    }
}

/// Mike reads its settings again, when a word was in them.
fn again(settings: bool) {
    if settings {
        hub().again();
    }
}

/// How each misheard word being filled in would count.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Judged {
    heard: Vec<Heard>,
    /// Ordinary words of it are corrected everywhere now.
    everywhere: bool,
}

#[derive(Clone)]
enum Input {
    Typed,
    Judged(Option<Judged>),
    Everywhere(bool),
    Save,
    Saved(Result<Saved, String>),
    Cancel,
}

/// The window for one word, and what Mike hears instead. However it closes,
/// `done` hears of it: with the word, if it changed something.
struct Edit {
    was: Option<Word>,
    meant: Child<TextField>,
    heard: Child<TextField>,
    judged: Judged,
    /// Mike's program judges, and there was something typed since.
    judging: (bool, bool),
    /// The person's own choice, once they have made one.
    everywhere: Option<bool>,
    saving: bool,
    saved: Option<Saved>,
    done: Option<Done>,
    error: Option<String>,
    focus: FocusHandle,
}

type Done = Box<dyn FnOnce(Option<Saved>) + Send>;

/// What the window for a word changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    meant: String,
    /// What is corrected to it.
    heard: Vec<String>,
}

impl Saved {
    /// For the conversation.
    pub fn said(&self) -> String {
        if self.heard.is_empty() { tr!("From now on Mike knows {}.", self.meant) } else { tr!("From now on “{}” is {}.", self.heard.join(", "), self.meant) }
    }
}

/// Where the fields of these windows begin.
const DIVIDER: f32 = 92.0;

/// Opens the window for `word`, or for a new one that is heard as `heard`;
/// whether it did.
pub fn open_new<V: View>(cx: &mut Cx<V>, heard: String, done: impl FnOnce(Option<Saved>) + Send + 'static) -> bool {
    open_word(cx, None, heard, done)
}

fn open_word<V: View>(cx: &mut Cx<V>, word: Option<Word>, heard: String, done: impl FnOnce(Option<Saved>) + Send + 'static) -> bool {
    let options = WindowOptions { fixed: true, ..WindowOptions::new(if word.is_some() { "Edit Word" } else { "Add Word" }, 440.0, 1.0).dialog().child() };
    open_window_here(cx, options, move |cx| Edit::new(word, heard, Box::new(done), cx)).is_some()
}

impl Edit {
    fn new(was: Option<Word>, heard: String, done: Done, cx: &mut Cx<Self>) -> Edit {
        let heard = was.as_ref().map_or(heard, |w| w.heard.iter().map(|h| h.heard.as_str()).collect::<Vec<_>>().join(", "));
        let meant = text_field(cx, |f| f.name("You mean").max_len(80).no_controls().with_text(was.as_ref().map(|w| w.meant.clone()).unwrap_or_default()));
        let heard = text_field(cx, |f| f.name("Mike hears").max_len(4000).no_controls().with_text(heard));
        for field in [&meant, &heard] {
            cx.subscribe(field, |_, e: &TextFieldEvent, cx| cx.send(if matches!(e, TextFieldEvent::Entered) { Input::Save } else { Input::Typed }));
        }
        meant.focus(cx);
        cx.send(Input::Typed);
        Edit { was, meant, heard, judged: Judged::default(), judging: (false, false), everywhere: None, saving: false, saved: None, done: Some(done), error: None, focus: FocusHandle::new() }
    }

    fn meant(&self, cx: &Cx<Self>) -> String {
        self.meant.read(cx).text().trim().to_owned()
    }

    /// What `mike words set` and `judge` are given.
    fn given(&self, cx: &Cx<Self>) -> String {
        let heard = apart(self.heard.read(cx).text());
        serde_json::json!({ "was": self.was.as_ref().map(|w| &w.meant), "meant": self.meant(cx), "heard": heard, "everywhere": self.everywhere() }).to_string()
    }

    fn everywhere(&self) -> bool {
        self.everywhere.unwrap_or(self.judged.everywhere)
    }

    fn ordinary(&self) -> Vec<&str> {
        self.judged.heard.iter().filter(|h| h.when == When::AsName).map(|h| h.heard.as_str()).collect()
    }
}

/// How what is filled in would count, or does.
fn judge(given: &str) -> Option<Judged> {
    serde_json::from_str(&ask(&["judge"], Some(given)).ok()?).ok()
}

/// The words in a field that has commas between them.
fn apart(text: &str) -> Vec<String> {
    text.split([',', '，', '、', '\n']).map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// What the person should know of something they filled in.
fn caution(h: &Heard, meant: &str) -> Option<String> {
    match (h.when, &h.other) {
        (When::Steers, _) => Some(tr!("“{}” steers Mike, so it is never corrected.", h.heard).to_string()),
        (When::Small, _) => Some(tr!("“{}” is in nearly every sentence, so it is never corrected.", h.heard).to_string()),
        (When::Never, _) => Some(tr!("“{}” is no word Mike can hear.", h.heard).to_string()),
        (When::NoSpaces, _) => Some(tr!("“{}” isn’t corrected yet: Mike can’t do that in writing without spaces.", h.heard).to_string()),
        (_, Some(other)) if !meant.is_empty() => Some(tr!("“{}” is corrected to {} now. Save this, and it is {}.", h.heard, other, meant).to_string()),
        _ => None,
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        if let Some(done) = self.done.take() {
            done(self.saved.take());
        }
    }
}

impl View for Edit {
    type Message = Input;

    fn message(&mut self, message: Input, cx: &mut Cx<Self>) {
        match message {
            Input::Typed if self.judging.0 => self.judging.1 = true,
            Input::Typed => {
                self.judging = (true, false);
                let given = self.given(cx);
                cx.work(move || judge(&given), Input::Judged);
            }
            Input::Judged(judged) => {
                self.judged = judged.unwrap_or_default();
                if std::mem::take(&mut self.judging).1 {
                    cx.send(Input::Typed);
                }
            }
            Input::Everywhere(on) => self.everywhere = Some(on),
            Input::Save if self.saving || self.meant(cx).is_empty() => return,
            Input::Save => {
                self.saving = true;
                self.error = None;
                let (given, meant, settings) = (self.given(cx), self.meant(cx), self.was.as_ref().is_some_and(|w| w.settings && w.meant != self.meant(cx)));
                cx.work(
                    move || {
                        ask(&["set"], Some(&given))?;
                        again(settings);
                        let heard = judge(&given).unwrap_or_default().heard.into_iter().filter(|h| matches!(h.when, When::Always | When::AsName)).map(|h| h.heard).collect();
                        Ok(Saved { meant, heard })
                    },
                    Input::Saved,
                );
            }
            Input::Saved(Ok(saved)) => {
                self.saved = Some(saved);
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
        let mut form = form(&self.focus, cx)
            .child(TextControl::new(cx, &self.meant).label("You mean:").divider(DIVIDER))
            .child(TextControl::new(cx, &self.heard).label("Mike hears:").divider(DIVIDER))
            .child(about("With commas between them. Leave it empty if Mike should only know the word."));
        let ordinary = self.ordinary();
        if !ordinary.is_empty() {
            let label = tr!("Correct “{}” everywhere", ordinary.join(", "));
            form = form
                .child(under().child(CheckBox::new(SharedString::from(label), self.everywhere()).id("everywhere").on_toggle(cx.msg_with(|on: &bool| Input::Everywhere(*on)))))
                .child(about("Ordinary words are corrected only as a name: with a capital, and not at the start of a sentence."));
        }
        let meant = self.meant(cx);
        let cautions: Vec<String> = self.judged.heard.iter().filter_map(|h| caution(h, &meant)).take(3).collect();
        form.children(cautions.into_iter().map(|c| under().child(inline_warning(c))))
            .children(self.error.clone().map(inline_error))
            .child(
                button_row()
                    .child(Button::new("Cancel").on_click(cx.msg(Input::Cancel)))
                    .child(Button::new(if self.was.is_some() { "Save" } else { "Add" }).default(true).enabled(!self.saving && !meant.is_empty()).on_click(cx.msg(Input::Save))),
            )
            .into_element()
    }
}

/// A window of this kind, which Escape closes.
fn form<V: View>(focus: &FocusHandle, cx: &Cx<V>) -> Element {
    div().w_full().p(px(m::WINDOW_INSET)).flex().flex_col().gap(px(m::STACK)).track_focus(focus).on_key_down(cx.listener(|_: &mut V, e: &KeyDownEvent, cx| {
        if e.keystroke.key == "escape" {
            cx.close_window();
        }
    }))
}

/// How a list is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Written {
    Json,
    Commas,
    Semicolons,
    Tabs,
    Lines,
    Names,
    #[default]
    #[serde(other)]
    Other,
}

/// What `mike words look` found in a list.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Found {
    kind: Written,
    /// It says which side is the misheard one.
    sure: bool,
    patterns: u64,
    corrections: u64,
    names: u64,
    always: u64,
    as_name: u64,
    held: u64,
    /// What is heard, what is meant, and when it is corrected.
    rows: Vec<(String, String, When)>,
}

impl Found {
    /// “A table with commas: 187 corrections.”
    fn what(&self) -> String {
        let kind = match self.kind {
            Written::Json => "JSON",
            Written::Commas => tr!("A table with commas"),
            Written::Semicolons => tr!("A table with semicolons"),
            Written::Tabs => tr!("A table with tabs"),
            Written::Lines => tr!("A text with one on each line"),
            Written::Names => tr!("Names alone"),
            Written::Other => tr!("A list"),
        };
        let mut counts = Vec::new();
        if self.corrections > 0 {
            counts.push(words::count(self.corrections, "1 correction", "{n} corrections"));
        }
        if self.names > 0 {
            counts.push(words::count(self.names, "1 name to know", "{n} names to know"));
        }
        tr!("{}: {}.", kind, counts.join(", "))
    }

    /// How many of them Mike uses, and when.
    fn groups(&self) -> String {
        let counts = [
            (self.always, "1 is always corrected.", "{n} are always corrected."),
            (self.as_name, "1 only as a name, as it is an ordinary word too.", "{n} only as a name, as they are ordinary words too."),
            (self.held, "1 is held back.", "{n} are held back."),
            (self.patterns, "1 pattern is left out.", "{n} patterns are left out."),
        ];
        counts.into_iter().filter(|(n, ..)| *n > 0).map(|(n, one, other)| words::count(n, one, other)).collect::<Vec<_>>().join(" ")
    }
}

/// When a correction is used, for the preview.
fn when(w: When) -> &'static str {
    match w {
        When::Always => tr!("Always"),
        When::AsName => tr!("As a name"),
        When::Steers => tr!("Never: steers Mike"),
        When::Small => tr!("Never: too common"),
        When::Never => tr!("Never: no word"),
        When::Disagrees => tr!("Two meanings"),
        When::NoSpaces => tr!("Not yet"),
        When::Known => tr!("Known"),
    }
}

#[derive(Clone)]
enum Take {
    Typed,
    Choose,
    Chose(String),
    Look,
    Looked(String, bool, Result<Found, String>),
    Swap,
    Selected,
    Import,
    Imported(Result<(), String>),
    Cancel,
}

/// The window that takes a list from elsewhere: it shows what is in it
/// before anything is kept.
struct Import {
    to: Messenger<Msg>,
    file: Child<TextField>,
    swap: bool,
    /// What was found in which file, and whether swapped.
    found: Option<Found>,
    /// The one that is looked at now.
    looking: Option<String>,
    list: ListModel,
    importing: bool,
    imported: bool,
    error: Option<String>,
    focus: FocusHandle,
}

/// How long after the last key a typed name is looked at.
const REST: std::time::Duration = std::time::Duration::from_millis(400);

impl Import {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Import Corrections", 480.0, 1.0).dialog().child() }
    }

    fn new(to: Messenger<Msg>, cx: &mut Cx<Self>) -> Import {
        let file = text_field(cx, |f| f.name("File").max_len(4000).no_controls().path().hint("~/Documents/names.csv"));
        cx.subscribe(&file, |_, e: &TextFieldEvent, cx| cx.send(if matches!(e, TextFieldEvent::Entered) { Take::Import } else { Take::Typed }));
        file.focus(cx);
        Import { to, file, swap: false, found: None, looking: None, list: ListModel::new(false), importing: false, imported: false, error: None, focus: FocusHandle::new() }
    }

    fn named(&self, cx: &Cx<Self>) -> String {
        self.file.read(cx).text().trim().to_owned()
    }

    fn look(&mut self, cx: &mut Cx<Self>) {
        let (file, swap) = (self.named(cx), self.swap);
        self.error = None;
        if file.is_empty() {
            self.found = None;
            return;
        }
        self.looking = Some(file.clone());
        cx.work(
            move || {
                let found = ask(&with("look", &file, swap), None).and_then(|said| serde_json::from_str(&said).map_err(|e| e.to_string()));
                (file, found)
            },
            move |(file, found)| Take::Looked(file, swap, found),
        );
    }
}

fn with<'a>(what: &'a str, file: &'a str, swap: bool) -> Vec<&'a str> {
    [what, file].into_iter().chain(swap.then_some("--swap")).collect()
}

impl Drop for Import {
    fn drop(&mut self) {
        self.to.send(Msg::Listed(self.imported));
    }
}

impl View for Import {
    type Message = Take;

    fn message(&mut self, message: Take, cx: &mut Cx<Self>) {
        match message {
            Take::Typed => {
                // (What was found was in another file.)
                self.found = None;
                self.error = None;
                self.swap = false;
                cx.after(REST, Take::Look);
            }
            Take::Look if self.found.is_some() || self.looking.as_ref() == Some(&self.named(cx)) => return,
            Take::Look => self.look(cx),
            Take::Choose => {
                let to = cx.messenger();
                let panel = FilePanel::open(std::env::var_os("HOME").unwrap_or_default());
                file_panel::show_here(cx, "Import Corrections", panel, move |answer| {
                    if let PanelResult::Chosen(file) = answer.result {
                        to.send(Take::Chose(file.to_string_lossy().into_owned()));
                    }
                });
                return;
            }
            Take::Chose(file) => {
                self.file.update(cx, |f, cx| f.set_text(&file, cx));
                self.swap = false;
                self.look(cx);
            }
            Take::Looked(file, swap, found) => {
                self.looking = None;
                // (Another was named meanwhile, or its sides swapped.)
                if file != self.named(cx) || swap != self.swap {
                    self.look(cx);
                    return;
                }
                match found {
                    Ok(found) => self.found = Some(found),
                    Err(why) => (self.found, self.error) = (None, Some(why)),
                }
            }
            Take::Swap => {
                self.swap = !self.swap;
                self.look(cx);
            }
            Take::Selected => {}
            Take::Import if self.importing || self.found.is_none() || self.looking.is_some() => return,
            Take::Import => {
                let (file, swap) = (self.named(cx), self.swap);
                self.importing = true;
                cx.work(move || ask(&with("import", &file, swap), None).map(|_| ()), Take::Imported);
            }
            Take::Imported(Ok(())) => {
                self.imported = true;
                cx.close_window();
            }
            Take::Imported(Err(why)) => {
                self.importing = false;
                self.error = Some(why);
            }
            Take::Cancel => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let mut form = form(&self.focus, cx).child(
            div()
                .flex()
                .items_center()
                .gap(px(m::SPACING))
                .child(div().flex_1().min_w_0().child(TextControl::new(cx, &self.file).label("File:").divider(DIVIDER)))
                .child(Button::new("Choose…").id("choose-list").on_click(cx.msg(Take::Choose))),
        );
        let under = |words: SharedString| div().pl(px(DIVIDER)).child(StringView::new(words).dim(true).wrap(true));
        if let Some(found) = &self.found {
            let columns = vec![Column::new("Mike hears", 136.0).no_sort(), Column::new("You mean", 136.0).no_sort(), Column::new("Corrected", 148.0).no_sort()];
            let list = ColumnListView::new(cx, "found", &self.list, columns, found.rows.len(), |v: &Import, cell, g| {
                let Some((heard, meant, how)) = v.found.as_ref().and_then(|f| f.rows.get(cell.row)) else { return };
                match cell.column {
                    0 => cell.text(g, heard.clone()),
                    1 => cell.text(g, meant.clone()),
                    _ => cell.text(g, when(*how)),
                }
            })
            .on_select(cx.msg(Take::Selected));
            form = form
                .child(under(found.what().into()))
                .children((!found.sure).then(|| inline_warning(tr!("The list doesn’t say which word is the misheard one. Look whether the columns are right."))))
                .child(div().w_full().h(px(list_height(6, m::LIST_ROW, true))).child(list))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(m::SPACING))
                        .child(div().flex_1().min_w_0().child(StringView::new(found.groups()).dim(true).wrap(true)))
                        .children((found.corrections > 0).then(|| Button::new("Swap Columns").id("swap").enabled(self.looking.is_none()).on_click(cx.msg(Take::Swap)))),
                );
        } else {
            form = form.child(under(words::of("A text, a table (CSV) or JSON with what Mike hears and what you mean. You see what is in it before Mike keeps it.")));
        }
        form.children(self.error.clone().map(inline_error))
            .child(
                button_row()
                    .child(Button::new("Cancel").on_click(cx.msg(Take::Cancel)))
                    .child(Button::new("Import").default(true).enabled(self.found.is_some() && self.looking.is_none() && !self.importing).on_click(cx.msg(Take::Import))),
            )
            .into_element()
    }
}

#[derive(Clone)]
enum Of {
    Selected,
    Remove,
    Removing(String),
    Removed(Result<Known, String>),
    Done,
}

/// The window with the lists from elsewhere.
struct Lists {
    to: Messenger<Msg>,
    all: Vec<List>,
    list: ListModel,
    others: bool,
    error: Option<String>,
    focus: FocusHandle,
}

impl Lists {
    fn options() -> WindowOptions {
        WindowOptions { fixed: true, ..WindowOptions::new("Imported Lists", 520.0, 1.0).dialog().child() }
    }

    fn new(all: Vec<List>, to: Messenger<Msg>, _: &mut Cx<Self>) -> Lists {
        let list = ListModel::new(false);
        list.select_row(0);
        Lists { to, all, list, others: false, error: None, focus: FocusHandle::new() }
    }

    fn chosen(&self) -> Option<&List> {
        self.all.get(self.list.selected_row()?)
    }
}

impl Drop for Lists {
    fn drop(&mut self) {
        self.to.send(Msg::Listed(self.others));
    }
}

impl View for Lists {
    type Message = Of;

    fn message(&mut self, message: Of, cx: &mut Cx<Self>) {
        match message {
            Of::Selected => self.error = None,
            Of::Remove => {
                let Some(list) = self.chosen().cloned() else { return };
                let to = cx.messenger();
                let asks = format!("{}\n\n{}", tr!("Remove {}?", list.from), tr!("Its corrections go with it. What you added or changed yourself stays."));
                open_alert(cx, tr!("Remove List"), "warning", &asks, &["Cancel", "Remove"], move |choice, _| {
                    if *choice == Some(1) {
                        to.send(Of::Removing(list.id.clone()));
                    }
                });
                return;
            }
            Of::Removing(id) => cx.work(move || ask(&["forget", &id], None).and_then(|_| read()), Of::Removed),
            Of::Removed(Ok(all)) => {
                self.others = true;
                self.all = all.lists;
                if self.all.is_empty() {
                    cx.close_window();
                } else {
                    self.list.select_row(0);
                }
            }
            Of::Removed(Err(why)) => self.error = Some(why),
            Of::Done => cx.close_window(),
        }
        cx.invalidate();
    }

    fn body(&mut self, cx: &mut Cx<Self>) -> Element {
        self.focus.focus_if_none(cx);
        let columns = vec![Column::new("List", 160.0).no_sort(), Column::new("Corrections", 96.0).no_sort(), Column::new("State", 204.0).no_sort()];
        let list = ColumnListView::new(cx, "imported", &self.list, columns, self.all.len(), |v: &Lists, cell, g| {
            let Some(l) = v.all.get(cell.row) else { return };
            match cell.column {
                0 => cell.text(g, l.from.clone()),
                1 => cell.text(g, l.corrections.to_string()),
                _ => cell.text(g, tr!("Imported {}", when::day_at(l.at, when::now(), olo_kit::clock::twenty_four_hour()))),
            }
        })
        .on_select(cx.msg(Of::Selected));
        form(&self.focus, cx)
            .child(StringView::new("Import a file again to bring its list up to date. What you changed or removed yourself stays that way.").dim(true).wrap(true))
            .child(div().w_full().h(px(list_height(4, m::LIST_ROW, true))).child(list))
            .children(self.error.clone().map(inline_error))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(m::SPACING))
                    .child(Button::new("Remove…").id("remove-list").enabled(self.chosen().is_some()).on_click(cx.msg(Of::Remove)))
                    .child(div().flex_1())
                    .child(Button::new("Done").default(true).on_click(cx.msg(Of::Done))),
            )
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Mike's program tells them, a reason this window doesn't know yet
    /// too.
    #[test]
    fn says_what_is_heard_and_where_mike_is_careful() {
        let known: Known = serde_json::from_str(
            r#"{"words":[{"meant":"Shaw","heard":[{"heard":"Show","when":"as_name"},{"heard":"Sjaw","when":"always"},{"heard":"yes","when":"steers"},{"heard":"x","when":"of_late"}],"settings":false},{"meant":"Lisbon","heard":[],"settings":true}],"lists":[{"id":"list-a","from":"a.csv","at":1,"corrections":4,"words":2}]}"#,
        )
        .unwrap();
        assert_eq!(known.words[0].heard(), "Show (as a name), Sjaw, yes (never), x (never)");
        assert_eq!((known.words[1].heard(), known.lists[0].corrections), (String::new(), 4));
        let found = |part: &str| known.words.iter().filter(|w| w.has(part)).count();
        assert_eq!((found(""), found("sjaw"), found("lis"), found("olo")), (2, 1, 1, 0));
    }

    #[test]
    fn a_preview_counts_what_it_found() {
        let found: Found = serde_json::from_str(r#"{"kind":"commas","sure":true,"patterns":4,"corrections":187,"names":1,"always":148,"as_name":38,"held":1,"rows":[["show","Shaw","as_name"],["","Lisbon","known"]]}"#).unwrap();
        assert_eq!(found.what(), "A table with commas: 187 corrections, 1 name to know.");
        assert_eq!(found.groups(), "148 are always corrected. 38 only as a name, as they are ordinary words too. 1 is held back. 4 patterns are left out.");
        assert_eq!(found.rows[1].2, When::Known);
    }

    #[test]
    fn tells_what_will_not_go_as_expected() {
        let h = |when, other: Option<&str>| Heard { heard: "Show".into(), when, other: other.map(str::to_owned) };
        assert_eq!(caution(&h(When::AsName, None), "Shaw"), None);
        assert_eq!(caution(&h(When::AsName, Some("Shore")), ""), None);
        assert_eq!(caution(&h(When::AsName, Some("Shore")), "Shaw").unwrap(), "“Show” is corrected to Shore now. Save this, and it is Shaw.");
        assert!(caution(&h(When::Steers, Some("Shore")), "Shaw").unwrap().contains("steers"));
        assert_eq!(apart(" Show, Sjaw，,\nShor "), ["Show", "Sjaw", "Shor"]);
    }
}
