//! The second tab of Mike's Memory: what the person and Mike did together,
//! by day, to read, find and take out (`mike memory diary`, docs/MEMORY.md).
//! And the box that asks once whether Mike may keep it.

use olo_kit::{
    Child, Cx, Element, InteractiveElement as _, IntoElement as _, ParentElement as _, ScrollHandle, SharedString, Styled as _, clock, div, metrics as m, px, style, theme, tr, when,
    widgets::{BBox, Button, LinkButton, StringView, TextField, TextFieldEvent, text_field},
};
use serde::Deserialize;

use crate::{
    hub::hub,
    memory::{self, Memory, Msg},
    view,
    wire::Wish,
};

/// How many lines are read at a time.
const MOST: usize = 100;
/// The column of the times.
const TIMES: f32 = 52.0;
/// How many files and pages are named with a line.
const THINGS: usize = 3;

/// What `mike memory diary json` says.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Page {
    /// `on`, `off`, or `ask` while the person has yet to say.
    kept: String,
    /// Newest first.
    lines: Vec<Line>,
    /// There are older ones.
    more: bool,
    /// How many have the words that were typed.
    fit: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Line {
    /// Milliseconds since 1970.
    id: u64,
    said: String,
    came: String,
    job: String,
    things: Vec<Thing>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Thing {
    app: String,
    title: String,
    url: String,
}

impl Line {
    fn at(&self) -> i64 {
        (self.id / 1000) as i64
    }

    fn name(&self) -> &str {
        if self.job.is_empty() { &self.said } else { &self.job }
    }

    /// The files, pages and apps it was with.
    fn things(&self) -> String {
        let mut named: Vec<String> = Vec::new();
        for t in &self.things {
            let name = t.name();
            if !name.is_empty() && !named.contains(&name) {
                named.push(name);
            }
        }
        let more = named.len() > THINGS;
        named.truncate(THINGS);
        named.join(", ") + if more { "…" } else { "" }
    }
}

impl Thing {
    /// A page by where it is, a file by its name, else the app.
    fn name(&self) -> String {
        if self.url.is_empty() {
            return if self.title.is_empty() { self.app.clone() } else { self.title.clone() };
        }
        let at = self.url.split_once("://").map_or(self.url.as_str(), |(_, at)| at);
        let at = at.split(['?', '#']).next().unwrap_or_default().trim_start_matches("www.").trim_end_matches('/');
        if at.chars().count() > 48 { at.chars().take(47).collect::<String>() + "…" } else { at.to_owned() }
    }
}

/// The page with the words typed to find in it, and what is chosen there.
pub struct Past {
    /// None until it is read.
    page: Option<Page>,
    pub find: Child<TextField>,
    pub scroll: ScrollHandle,
    chosen: Option<u64>,
}

/// What was asked for: the words, and the line before which, 0 for the newest.
pub type Asked = (String, u64);

fn read(find: &str, before: u64, most: usize) -> Result<Page, String> {
    let given = serde_json::json!({ "find": find, "before": before, "most": most });
    serde_json::from_str(&memory::ask(&["diary", "json"], Some(&given.to_string()))?).map_err(|e| e.to_string())
}

/// Keeps one from now on, or none. Off the UI thread.
pub fn keep(on: bool) -> Result<(), String> {
    memory::ask(&["diary", if on { "on" } else { "off" }], None)?;
    // (The Mike that is there has read its settings already.)
    hub().core.wish(Wish::Diary(on));
    Ok(())
}

impl Past {
    pub fn new(cx: &mut Cx<Memory>) -> Past {
        let find = text_field(cx, |f| f.name("Find in the diary").max_len(80).no_controls().hint("Find"));
        cx.subscribe(&find, |_, _: &TextFieldEvent, cx| cx.send(Msg::TypedPast));
        Past { page: None, find, scroll: ScrollHandle::new(), chosen: None }
    }

    fn words(&self, cx: &Cx<Memory>) -> String {
        self.find.read(cx).text().trim().to_owned()
    }

    pub fn is_kept(&self) -> bool {
        self.page.as_ref().is_some_and(|p| p.kept == "on")
    }

    /// Reads the newest again, as many as there were.
    pub fn look(&self, cx: &mut Cx<Memory>) {
        let (find, most) = (self.words(cx), self.page.as_ref().map_or(0, |p| p.lines.len()).max(MOST));
        let asked = (find.clone(), 0);
        cx.work(move || read(&find, 0, most), move |page| Msg::Page(asked, page));
    }

    pub fn earlier(&self, cx: &mut Cx<Memory>) {
        let Some(last) = self.page.as_ref().and_then(|p| p.lines.last()) else { return };
        let asked = (self.words(cx), last.id);
        let (find, before) = asked.clone();
        cx.work(move || read(&find, before, MOST), move |page| Msg::Page(asked, page));
    }

    pub fn came(&mut self, asked: Asked, page: Page, cx: &Cx<Memory>) {
        // (More was typed meanwhile, which is being read too.)
        if asked.0 != self.words(cx) {
            return;
        }
        match &mut self.page {
            Some(had) if asked.1 != 0 => {
                if had.lines.last().is_some_and(|l| l.id == asked.1) {
                    had.lines.extend(page.lines);
                    had.more = page.more;
                }
            }
            _ => self.page = Some(page),
        }
    }

    pub fn choose(&mut self, id: u64) {
        self.chosen = Some(id);
    }

    /// What `mike memory forget` is given for the chosen line.
    pub fn gone(&mut self) -> Option<String> {
        self.chosen.take().map(|id| serde_json::json!({ "lines": [id] }).to_string())
    }

    /// And for all of them, or those that are found; with the question first.
    pub fn all(&self, cx: &Cx<Memory>) -> Option<(String, String)> {
        let fit = self.page.as_ref()?.fit;
        let find = self.words(cx);
        let asks = match (fit, find.is_empty()) {
            (0, _) => return None,
            (1, false) => tr!("Forget the line with “{}”?", find),
            (_, false) => tr!("Forget the {} lines with “{}”?", fit, find),
            (_, true) => tr!("Forget all of the diary?").into(),
        };
        Some((serde_json::json!({ "found": find }).to_string(), asks.to_string()))
    }

    /// The button for that.
    pub fn forget_all(&self, cx: &Cx<Memory>) -> Button {
        let found = !self.words(cx).is_empty();
        Button::new(if found { "Forget These…" } else { "Forget All…" }).id("forget-all").enabled(self.page.as_ref().is_some_and(|p| p.fit > 0)).on_click(cx.msg(Msg::ForgetAll))
    }

    /// The lines, under the days they are of.
    pub fn draw(&self, cx: &Cx<Memory>) -> Element {
        let p = theme::palette();
        let mut list = div().p(px(m::SPACING)).flex().flex_col().gap(px(1.0)).text_color(style::c(p.document_text));
        let Some(page) = &self.page else { return list.into_element() };
        if page.lines.is_empty() {
            let quiet = match (self.words(cx).is_empty(), page.kept.as_str()) {
                (false, _) => "Nothing like that.",
                (_, "on") => "Nothing yet. What you do with Mike from now on comes here.",
                _ => "Mike keeps no diary. With one you can ask “What did we do last week?” or “Did we order that present?”",
            };
            return list.child(div().px(px(6.0)).child(StringView::new(quiet).dim(true).wrap(true))).into_element();
        }
        let (now, h24) = (when::now(), clock::twenty_four_hour());
        let mut day = None;
        for l in &page.lines {
            let on = when::day_number(l.at());
            if day != Some(on) {
                let first = day.replace(on).is_none();
                list = list.child(div().px(px(6.0)).pt(px(if first { 0.0 } else { m::SPACING })).child(StringView::new(heading(l.at(), now)).bold(true)));
            }
            let chosen = self.chosen == Some(l.id);
            let mut text = div().flex_1().min_w_0().flex().flex_col().gap(px(1.0));
            if !l.name().is_empty() {
                text = text.child(StringView::new(l.name().to_owned()).bold(true).wrap(true));
            }
            if !l.came.is_empty() {
                text = text.child(StringView::new(l.came.clone()).wrap(true));
            }
            let things = l.things();
            if !things.is_empty() {
                text = text.child(StringView::new(things).dim(true).small(true).wrap(true));
            }
            // (What is chosen has its button in it.)
            if chosen {
                text = text.child(div().pt(px(2.0)).flex().child(LinkButton::new("Forget").id("forget-line").on_click(cx.msg(Msg::ForgetLine))));
            }
            let time = div().w(px(TIMES)).flex_shrink_0().pt(px(1.0)).child(StringView::new(when::time(l.at(), h24)).dim(true).small(true).wrap(true));
            let line = div().id(SharedString::from(format!("past-{}", l.id))).px(px(6.0)).py(px(3.0)).rounded(px(3.0)).flex().items_start().child(time).child(text).on_click(cx.msg(Msg::ChooseLine(l.id)));
            list = list.child(if chosen { line.bg(style::c(p.document_text).opacity(0.07)) } else { line });
        }
        if page.more {
            list = list.child(div().px(px(6.0)).pt(px(m::SPACING)).flex().child(LinkButton::new("Earlier…").id("earlier").on_click(cx.msg(Msg::Earlier))));
        }
        list.into_element()
    }
}

/// A day as a heading: “Today”, “Yesterday”, or the weekday and the date.
fn heading(at: i64, now: i64) -> String {
    if when::day_number(now) - when::day_number(at) < 2 { when::day(at, now) } else { when::local_day(at).named(false, needs_year(at, now)) }
}

/// The year goes with a day that could be taken for a later one. (Not with
/// each of last year: in January that is nearly all there is.)
fn needs_year(at: i64, now: i64) -> bool {
    now - at > 300 * 86_400
}

/// Under an answer: which days of the diary it is from, or from when on was
/// looked. `days` is what the core says: 2027-01-01 `from` and `to`.
pub fn looked(days: &serde_json::Value) -> String {
    let date = |which: &str| {
        let at = memory::noon(days[which].as_str()?)?;
        Some(when::local_day(at).written(false, needs_year(at, when::now())))
    };
    match (date("from"), date("to")) {
        (Some(from), Some(to)) if from == to => tr!("From the diary, {}.", from),
        (Some(from), Some(to)) => tr!("From the diary, {} to {}.", from, to),
        (Some(from), None) => tr!("Looked in the diary, from {} on.", from),
        _ => tr!("Looked in the diary, which is still empty.").into(),
    }
    .to_string()
}

/// Asked once, when they have done a few things together.
pub fn question(cx: &Cx<view::Mike>) -> Element {
    BBox::new("May Mike keep a diary?")
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(m::SPACING))
                .child(StringView::new("Then you can ask “What did we do last week?” or “Did we order that present?”").wrap(true))
                .child(StringView::new("A short line for each thing you do together, kept for a year on this computer. You can read it and take things out.").dim(true).wrap(true))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(m::TIGHT))
                        .child(Button::new("No, Thanks").id("no-diary").small().on_click(cx.msg(view::Msg::Diary(false))))
                        .child(Button::new("Keep a Diary").id("diary").small().on_click(cx.msg(view::Msg::Diary(true)))),
                ),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_it_was_with() {
        let page: Page = serde_json::from_str(
            r#"{"kept":"on","more":false,"fit":1,"lines":[{"id":1798802947583,"talk":1,"said":"Look for a lamp.","job":"A lamp","came":"The red one.","things":[
                {"app":"Chrome","title":"Lamps","url":"https://www.example.com/lamps/?sort=price"},{"app":"StyledEdit","title":"Lisbon.txt"},{"app":"StyledEdit","title":"Lisbon.txt"},{"app":"Tracker"},{"app":"DeskCalc"}]}]}"#,
        )
        .unwrap();
        let line = &page.lines[0];
        assert_eq!((line.name(), line.at(), line.things().as_str()), ("A lamp", 1_798_802_947, "example.com/lamps, Lisbon.txt, Tracker…"));
    }

    #[test]
    fn the_days_it_looked_in() {
        let said = |from: &str, to: &str| looked(&serde_json::json!({"from": from, "to": to}));
        let day = |on: &str| when::local_day(memory::noon(on).unwrap()).written(false, true);
        assert_eq!(said("2019-12-21", "2019-12-27"), format!("From the diary, {} to {}.", day("2019-12-21"), day("2019-12-27")));
        assert_eq!(said("2019-12-21", "2019-12-21"), format!("From the diary, {}.", day("2019-12-21")));
        assert_eq!(said("2019-10-12", ""), format!("Looked in the diary, from {} on.", day("2019-10-12")));
        assert_eq!(said("", ""), "Looked in the diary, which is still empty.");
    }
}
