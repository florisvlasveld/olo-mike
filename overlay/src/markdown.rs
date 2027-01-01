//! Markdown, as models write it in a reply: read into blocks to draw
//! (`window/marked.rs`, and `bar.rs` for a card), into plain text for where
//! there is one line, into text for somebody's document, and into what Mike
//! says aloud. The window, the overlay and Mike itself (`src/lib.rs`) build
//! this file.
//!
//! Where a text isn't plainly Markdown it stays as it is: a line's end is a
//! line's end, HTML is text, and `__init__.py` keeps its underscores. A
//! picture is its description: nothing a reply points to is fetched.

use std::ops::Range;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

/// Text of one look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
}

pub type Spans = Vec<Span>;

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// Its level, from 1.
    Heading(u8, Spans),
    Para(Spans),
    /// Of a list: how deep, and its bullet, number or box; empty for another
    /// paragraph of the item before.
    Item(usize, String, Spans),
    Code(String),
    Quote(Vec<Block>),
    /// Rows of cells, the first the header.
    Table(Vec<Alignment>, Vec<Vec<Spans>>),
    Rule,
}

#[derive(Default)]
struct Reader {
    /// What is read, and around it the quotes it is in.
    blocks: Vec<Vec<Block>>,
    spans: Spans,
    look: Span,
    /// The lists it is in: the next number of a numbered one.
    lists: Vec<Option<u64>>,
    mark: Option<String>,
    code: Option<String>,
    table: Option<(Vec<Alignment>, Vec<Vec<Spans>>)>,
    /// Whether each `**` or `__` it is in makes bold.
    strong: Vec<bool>,
}

impl Reader {
    fn block(&mut self, block: Block) {
        if let Some(blocks) = self.blocks.last_mut() {
            blocks.push(block);
        }
    }

    fn text(&mut self, text: &str) {
        if let Some(code) = &mut self.code {
            return code.push_str(text);
        }
        match self.spans.last_mut() {
            Some(s) if (s.bold, s.italic, s.code, s.strike, &s.link) == (self.look.bold, self.look.italic, self.look.code, self.look.strike, &self.look.link) => s.text.push_str(text),
            _ => self.spans.push(Span { text: text.to_owned(), ..self.look.clone() }),
        }
    }

    /// The text so far, without space at either end.
    fn taken(&mut self) -> Spans {
        let mut spans = std::mem::take(&mut self.spans);
        while let Some(last) = spans.last_mut() {
            last.text.truncate(last.text.trim_end().len());
            if !last.text.is_empty() {
                break;
            }
            spans.pop();
        }
        if let Some(first) = spans.first_mut() {
            first.text = first.text.trim_start().to_owned();
        }
        spans
    }

    /// The text so far is a paragraph, or a list's item.
    fn flush(&mut self) {
        let spans = self.taken();
        if spans.is_empty() {
            return;
        }
        let block = match self.lists.len() {
            0 => Block::Para(spans),
            n => Block::Item(n - 1, self.mark.take().unwrap_or_default(), spans),
        };
        self.block(block);
    }

    fn start(&mut self, tag: Tag, source: &str) {
        match tag {
            Tag::Heading { .. } | Tag::HtmlBlock => self.flush(),
            Tag::BlockQuote(_) => {
                self.flush();
                self.blocks.push(Vec::new());
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                self.mark = Some(match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}.", *n - 1)
                    }
                    _ => "•".into(),
                });
            }
            Tag::Table(align) => {
                self.flush();
                self.table = Some((align, Vec::new()));
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some((_, rows)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            Tag::Emphasis => self.look.italic = true,
            // (Models write bold with stars. This is a file's name.)
            Tag::Strong => {
                let bold = !source.starts_with("__");
                self.strong.push(bold);
                if bold { self.look.bold = true } else { self.text("__") }
            }
            // (One “~” is “about”.)
            Tag::Strikethrough if source.starts_with("~~") => self.look.strike = true,
            Tag::Strikethrough => self.text("~"),
            Tag::Link { dest_url, .. } => self.look.link = Some(dest_url.into_string()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.flush(),
            TagEnd::Heading(level) => {
                let spans = self.taken();
                self.block(Block::Heading(level as u8, spans));
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                let quote = self.blocks.pop().unwrap_or_default();
                self.block(Block::Quote(quote));
            }
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                self.block(Block::Code(code.trim_end().to_owned()));
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.mark = None;
            }
            TagEnd::TableCell => {
                let cell = self.taken();
                if let Some(row) = self.table.as_mut().and_then(|(_, rows)| rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                if let Some((align, rows)) = self.table.take() {
                    self.block(Block::Table(align, rows));
                }
            }
            TagEnd::Emphasis => self.look.italic = false,
            TagEnd::Strong => {
                if self.strong.pop() == Some(false) {
                    self.text("__");
                }
                self.look.bold = self.strong.contains(&true);
            }
            TagEnd::Strikethrough if !self.look.strike => self.text("~"),
            TagEnd::Strikethrough => self.look.strike = false,
            TagEnd::Link => self.look.link = None,
            _ => {}
        }
    }
}

fn events(text: &str) -> impl Iterator<Item = (Event<'_>, Range<usize>)> {
    Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS).into_offset_iter()
}

/// `text`, read.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut r = Reader { blocks: vec![Vec::new()], ..Reader::default() };
    for (event, at) in events(text) {
        match event {
            Event::Start(tag) => r.start(tag, &text[at]),
            Event::End(tag) => r.end(tag),
            Event::Code(code) => {
                r.look.code = true;
                r.text(&code);
                r.look.code = false;
            }
            Event::Html(html) | Event::InlineHtml(html) if ["<br>", "<br/>", "<br />"].contains(&&*html) => r.text("\n"),
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => r.text(&t),
            Event::SoftBreak | Event::HardBreak => r.text("\n"),
            Event::TaskListMarker(done) => r.mark = Some(if done { "☑" } else { "☐" }.into()),
            Event::Rule => {
                r.flush();
                r.block(Block::Rule);
            }
            _ => {}
        }
    }
    r.flush();
    r.blocks.swap_remove(0)
}

/// The words of `spans`, without what is struck out: that was taken back.
pub fn words(spans: &[Span]) -> String {
    let mut out = String::new();
    let mut struck = false;
    for s in spans {
        if s.strike {
            struck = true;
            continue;
        }
        let closes = std::mem::take(&mut struck) && (out.is_empty() || out.ends_with(char::is_whitespace));
        out.push_str(if closes { s.text.trim_start() } else { &s.text });
    }
    out
}

/// Whether one of `blocks`, also in a quote, is what `is` says.
fn any(blocks: &[Block], is: fn(&Block) -> bool) -> bool {
    blocks.iter().any(|b| is(b) || matches!(b, Block::Quote(blocks) if any(blocks, is)))
}

/// Whether `text` has what a voice leaves to the window: a table or code of
/// its own.
pub fn has_more(text: &str) -> bool {
    any(&blocks(text), |b| matches!(b, Block::Table(..) | Block::Code(_)))
}

/// Whether `text` has a table.
pub fn has_table(text: &str) -> bool {
    any(&blocks(text), |b| matches!(b, Block::Table(..)))
}

/// Of a card.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// A line for each paragraph and item.
    Words(Spans),
    /// Rows of cells, the first the header.
    Table(Vec<Alignment>, Vec<Vec<Spans>>),
}

/// `text` for a card: runs of words, and the tables between them.
pub fn parts(text: &str) -> Vec<Part> {
    fn read(blocks: Vec<Block>, out: &mut Vec<Part>) {
        for b in blocks {
            let line = match b {
                Block::Heading(_, s) => s.into_iter().map(|s| Span { bold: true, ..s }).collect(),
                Block::Para(s) => s,
                Block::Item(deep, mark, s) => {
                    let mark = Span { text: format!("{}{mark}{}", "    ".repeat(deep), if mark.is_empty() { "" } else { " " }), ..Span::default() };
                    std::iter::once(mark).chain(s).collect()
                }
                Block::Code(text) => vec![Span { text, code: true, ..Span::default() }],
                Block::Quote(blocks) => {
                    read(blocks, out);
                    continue;
                }
                Block::Table(align, rows) => {
                    out.push(Part::Table(align, rows));
                    continue;
                }
                Block::Rule => continue,
            };
            if let Some(Part::Words(words)) = out.last_mut() {
                words.push(Span { text: "\n".into(), ..Span::default() });
                words.extend(line);
            } else {
                out.push(Part::Words(line));
            }
        }
    }
    let mut out = Vec::new();
    read(blocks(text), &mut out);
    out
}

/// `text` for a letter, a mail or another app: only its marks are gone, and
/// blank lines, indents and all else stand as they were. A link has its
/// address after its words, and a table's cells are `between` apart.
pub fn unmarked(text: &str, between: &str) -> String {
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    // The links it is in: where each starts, where it goes, and where the
    // words in it end.
    let mut links: Vec<(usize, Option<String>, usize)> = Vec::new();
    // Up to where a table or what is struck out has been dealt with whole,
    // and up to where text was read.
    let (mut past, mut read, mut code) = (0, 0, false);
    for (event, at) in events(text) {
        if at.start < past {
            continue;
        }
        let source = &text[at.clone()];
        let mut around = |n: usize| {
            if source.len() >= 2 * n {
                edits.extend([(at.start..at.start + n, String::new()), (at.end - n..at.end, String::new())]);
            }
        };
        match &event {
            Event::Start(Tag::Emphasis) => around(1),
            Event::Start(Tag::Strong) if !source.starts_with("__") => around(2),
            Event::Code(_) => around(source.len() - source.trim_start_matches('`').len()),
            Event::Start(Tag::Strikethrough) if source.starts_with("~~") => {
                // (With one of the spaces it stood between.)
                let spaces = text[at.end..].starts_with(' ') && (at.start == 0 || text[..at.start].ends_with(char::is_whitespace));
                past = at.end + usize::from(spaces);
                edits.push((at.start..past, String::new()));
            }
            Event::Start(Tag::Heading { .. }) if source.starts_with('#') => {
                let words = source.trim_start_matches('#').trim_start_matches([' ', '\t']);
                edits.push((at.start..at.end - words.len(), String::new()));
                let open = words.trim_end().trim_end_matches('#');
                if open.ends_with(' ') && open.len() < words.trim_end().len() {
                    let end = at.end - words.len();
                    edits.push((end + open.trim_end().len()..end + words.trim_end().len(), String::new()));
                }
            }
            Event::Start(Tag::Item) if source.starts_with(['*', '+']) => edits.push((at.start..at.start + 1, "-".into())),
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_))) => {
                code = true;
                let first = source.find('\n').map_or(source.len(), |i| i + 1);
                edits.push((at.start..at.start + first, String::new()));
                let whole = source.trim_end();
                let last = whole.rfind('\n').filter(|i| *i + 1 >= first && ["```", "~~~"].iter().any(|f| whole[i + 1..].trim_start().starts_with(f)));
                if let Some(last) = last {
                    edits.push((at.start + last.max(first)..at.start + whole.len(), String::new()));
                }
            }
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(TagEnd::CodeBlock) => code = false,
            Event::Start(Tag::Table(_)) => {
                if let [Block::Table(_, rows)] = &blocks(source)[..] {
                    past = at.end;
                    let rows: Vec<String> = rows.iter().map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join(between)).collect();
                    edits.push((at.start..at.start + source.trim_end().len(), rows.join("\n")));
                }
            }
            Event::Start(Tag::Link { link_type: LinkType::Autolink | LinkType::Email, .. }) => around(1),
            Event::Start(Tag::Link { dest_url, .. }) => links.push((at.start, Some(dest_url.to_string()), at.start + 1)),
            Event::Start(Tag::Image { .. }) => links.push((at.start, None, at.start + 2)),
            Event::End(TagEnd::Link | TagEnd::Image) if source.starts_with(['[', '!']) => {
                let Some((start, to, end)) = links.pop() else { continue };
                let open = if to.is_some() { 1 } else { 2 };
                let to = to.map(|to| to.trim_start_matches("mailto:").to_owned()).filter(|to| !to.is_empty() && !text[start + open..end].contains(to.split("://").last().unwrap_or(to).trim_end_matches('/')));
                edits.extend([(start..start + open, String::new()), (end..at.end, to.map(|to| format!(" ({to})")).unwrap_or_default())]);
            }
            Event::InlineHtml(html) if ["<br>", "<br/>", "<br />"].contains(&&**html) => edits.push((at.clone(), "\n".into())),
            // (A mark meant as itself: “\\*”.)
            Event::Text(_) if !code && at.start > read && text[..at.start].ends_with('\\') && source.starts_with(|c: char| c.is_ascii_punctuation()) => edits.push((at.start - 1..at.start, String::new())),
            _ => {}
        }
        if matches!(event, Event::Text(_) | Event::Code(_) | Event::SoftBreak | Event::HardBreak) {
            read = at.end;
        }
        if !matches!(event, Event::End(TagEnd::Link | TagEnd::Image)) || links.len() > 1 {
            for (start, _, end) in &mut links {
                if at.start > *start {
                    *end = (*end).max(at.end);
                }
            }
        }
    }
    edits.sort_by_key(|(at, _)| (at.start, at.end));
    let (mut out, mut from) = (String::with_capacity(text.len()), 0);
    for (at, new) in edits {
        if at.start < from {
            continue;
        }
        out.push_str(&text[from..at.start]);
        out.push_str(&new);
        from = at.end;
    }
    out + &text[from..]
}

/// `text` without its marks, a line for each paragraph, item and row.
pub fn plain(text: &str) -> String {
    fn lines(blocks: &[Block], out: &mut Vec<String>) {
        for b in blocks {
            match b {
                Block::Heading(_, s) | Block::Para(s) => out.push(words(s)),
                Block::Item(_, mark, s) if mark.is_empty() => out.push(words(s)),
                Block::Item(_, mark, s) => out.push(format!("{mark} {}", words(s))),
                Block::Code(code) => out.push(code.clone()),
                Block::Quote(blocks) => lines(blocks, out),
                Block::Table(_, rows) => out.extend(rows.iter().map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join(", "))),
                Block::Rule => {}
            }
        }
    }
    let mut out = Vec::new();
    lines(&blocks(text), &mut out);
    out.join("\n")
}

/// `text` as it is said aloud: without its marks and its links' addresses,
/// and `table` and `code` in place of what only makes sense to the eye.
pub fn aloud(text: &str, table: &str, code: &str) -> String {
    fn lines(blocks: &[Block], table: &str, code: &str, out: &mut Vec<String>) {
        for b in blocks {
            match b {
                Block::Heading(_, s) | Block::Para(s) => out.push(said(s)),
                // (A number is said, a bullet or a box isn't.)
                Block::Item(_, mark, s) if mark.ends_with('.') => out.push(format!("{mark} {}", said(s))),
                Block::Item(_, _, s) => out.push(said(s)),
                Block::Code(_) => out.push(code.to_owned()),
                Block::Quote(blocks) => lines(blocks, table, code, out),
                Block::Table(..) => out.push(table.to_owned()),
                Block::Rule => {}
            }
        }
    }
    let mut out = Vec::new();
    lines(&blocks(text), table, code, &mut out);
    out.join("\n")
}

/// The words of `spans`, an address written out by its site's name alone.
fn said(spans: &[Span]) -> String {
    let words = words(spans);
    let site = |word: &str| {
        let from = word.find("https://").or_else(|| word.find("http://"))?;
        let (_, address) = word[from..].split_once("://")?;
        let host = address.split(['/', '?', '#', ')', ',']).next()?.trim_start_matches("www.").trim_end_matches('.');
        let after = if word.ends_with(['.', ',', ')', '!', '?']) { &word[word.len() - 1..] } else { "" };
        (!host.is_empty()).then(|| format!("{}{host}{after}", &word[..from]))
    };
    words.split_inclusive(char::is_whitespace).map(|w| site(w.trim_end()).map_or_else(|| w.to_owned(), |s| s + &w[w.trim_end().len()..])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str) -> Span {
        Span { text: text.into(), ..Span::default() }
    }

    #[test]
    fn a_reply_is_read_into_blocks() {
        let read = blocks("## Walks\nThe **best** two:\n\n1. River, `1 h`\n2. Hill\n   - steep\n\n> Go *early*.\n\n| Walk | Time |\n|---|--:|\n| River | 1 h |\n\n```\nls -l\n```\n");
        assert_eq!(
            read,
            [
                Block::Heading(2, vec![s("Walks")]),
                Block::Para(vec![s("The "), Span { bold: true, ..s("best") }, s(" two:")]),
                Block::Item(0, "1.".into(), vec![s("River, "), Span { code: true, ..s("1 h") }]),
                Block::Item(0, "2.".into(), vec![s("Hill")]),
                Block::Item(1, "•".into(), vec![s("steep")]),
                Block::Quote(vec![Block::Para(vec![s("Go "), Span { italic: true, ..s("early") }, s(".")])]),
                Block::Table(vec![Alignment::None, Alignment::Right], vec![vec![vec![s("Walk")], vec![s("Time")]], vec![vec![s("River")], vec![s("1 h")]]]),
                Block::Code("ls -l".into()),
            ]
        );
    }

    /// What people and programs write that isn't Markdown.
    #[test]
    fn plain_text_stays_as_it_is() {
        for text in ["2 * 3 * 4 = 24", "I opened __init__.py and my_long_name.txt.", "First line\nSecond line", "It is <b> in HTML", "#1 of 3", "About ~5 km, or ~6 km"] {
            assert_eq!(plain(text), text);
        }
        // (A date that begins a German sentence.)
        assert_eq!(plain("31. Dezember ist Silvester."), "31. Dezember ist Silvester.");
    }

    /// Mike said “asterisk asterisk two hours”, and “https colon slash slash”.
    #[test]
    fn what_is_said_has_no_marks() {
        let said = aloud("## Walks\n**Two hours**. See [the map](https://example.org/a?b=1) or https://www.example.org/maps/river.\n\n- shoes\n- water\n\n1. Go\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n```\nls\n```", "A table.", "Code.");
        assert_eq!(said, "Walks\nTwo hours. See the map or example.org.\nshoes\nwater\n1. Go\nA table.\nCode.");
        assert_eq!(aloud("It is 21 degrees.\nBring a coat.", "", ""), "It is 21 degrees.\nBring a coat.");
    }

    #[test]
    fn a_document_gets_no_marks() {
        let doc = |t: &str| unmarked(t, " | ");
        assert_eq!(doc("Hi Anna,\n\nThe **last part** is *steep*, see `walks.pdf`.\n\nRegards,\nTom"), "Hi Anna,\n\nThe last part is steep, see walks.pdf.\n\nRegards,\nTom");
        assert_eq!(doc("## Three walks ##\n\n* mill\n  * coffee\n- lake\n1. tower"), "Three walks\n\n- mill\n  - coffee\n- lake\n1. tower");
        assert_eq!(doc("See [the **map**](https://example.org/map), <https://example.org> or [example.org](https://example.org/)."), "See the map (https://example.org/map), https://example.org or example.org.");
        assert_eq!(doc("[Mail me](mailto:tom@example.org) ![a mill](mill.png)"), "Mail me (tom@example.org) a mill");
        assert_eq!(doc("Before\n\n| Walk | Time |\n|---|--:|\n| **Mill** | 1 h |\n| Lake | 2 h |\n\nAfter"), "Before\n\nWalk | Time\nMill | 1 h\nLake | 2 h\n\nAfter");
        assert_eq!(doc("Run:\n\n```sh\nls *.txt\n  # all\n```\n\nDone"), "Run:\n\nls *.txt\n  # all\n\nDone");
        assert_eq!(doc("At ~~three~~ four, ***now***."), "At four, now.");
        assert_eq!(doc(r"5 \* 3, a\_b"), "5 * 3, a_b");
    }

    /// What isn't Markdown is typed as it is.
    #[test]
    fn a_document_keeps_the_rest() {
        for t in ["2 * 3 * 4 = 24", "snake_case_name and __init__.py", r"C:\Users\Tom", "Regards\n-- \nTom", "> Hi,\n> you wrote\n\nYes.", "a\n\n\n    b\n\tc  \nd\n", "~5 to ~10 minutes", "“Patience is bitter” [sic]", "é **", "", "#1 of 3"] {
            assert_eq!(unmarked(t, " | "), t);
        }
    }

    #[test]
    fn a_card_has_words_and_tables() {
        let all = parts("## Walks\nThe **mill**:\n- coffee\n\n| A | B |\n|---|--:|\n| 1 | 2 |\n\nGo early.");
        let [Part::Words(before), Part::Table(align, rows), Part::Words(after)] = &all[..] else { panic!("{all:?}") };
        assert_eq!(words(before), "Walks\nThe mill:\n• coffee");
        assert_eq!(before.iter().filter(|s| s.bold).map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Walks", "mill"]);
        assert_eq!(align[1], Alignment::Right);
        assert_eq!(rows.iter().map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>(), ["A B", "1 2"]);
        assert_eq!(words(after), "Go early.");
        assert!(has_more("| A | B |\n|---|---|\n| 1 | 2 |") && has_more("```\nls\n```") && !has_more("The **mill**, `ls`."));
        assert!(has_table("> | A |\n> |---|\n> | 1 |") && !has_table("```\nls\n```") && !has_table("a | b\n1 | 2"));
    }

    #[test]
    fn what_is_struck_out_is_not_said() {
        assert_eq!(aloud("Not on ~~shops~~ price, ~5 euro.", "", ""), "Not on price, ~5 euro.");
        assert_eq!(plain("~~All~~ some"), "some");
    }

    #[test]
    fn plain_leaves_out_the_marks() {
        assert_eq!(plain("## Best\nTake the **[map](https://example.org/a)**.\n\n- [x] shoes\n\n![A hill](https://example.org/b.png)\n\n| A | B |\n|---|---|\n| 1 | 2 |"), "Best\nTake the map.\n☑ shoes\nA hill\nA, B\n1, 2");
    }
}
