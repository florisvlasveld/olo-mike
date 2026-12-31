//! The tables of the settings file that Mike adds and takes away for the
//! person: MCP servers ([`crate::services`]) and providers ([`crate::keys`]).
//! What the person wrote stays as it is: a table is added at the file's end
//! or taken out whole, and whoever asks reads the result again before keeping
//! it, to see that nothing else in it moved.

use std::io;
use std::path::Path;

use toml::de::{DeTable, DeValue};

use crate::settings::{self, Settings};

/// The settings file as it is; empty when there is none.
pub fn text() -> Result<String, String> {
    match std::fs::read_to_string(settings::file()) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text.map_err(|e| format!("{}: {e}", settings::file().display())),
    }
}

pub fn write(text: &str) -> Result<(), String> {
    let file = settings::file();
    // (A link to the file stays one.)
    let file = std::fs::canonicalize(&file).unwrap_or(file);
    settings::put(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// The settings `text` makes, without the environment.
pub fn read(text: &str) -> Settings {
    Settings::read(Some(text), Path::new(""), &|_| None)
}

/// Whether two files say the same, and the first has no problem more.
pub fn same(is: &Settings, was: &Settings) -> bool {
    is.clone().json() == was.clone().json() && is.prices == was.prices && is.mcp == was.mcp && is.providers == was.providers && is.problems.len() <= was.problems.len()
}

/// The table headers in `text`, each with its line, from 0. (Each line read as
/// TOML by itself, so a name may have quotes or spaces round it.)
pub fn headers(text: &str) -> Vec<(usize, Vec<String>)> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with('['))
        .filter_map(|(i, l)| {
            let doc = DeTable::parse(l).ok()?;
            let (mut path, mut at) = (Vec::new(), doc.get_ref());
            while let Some((key, value)) = at.iter().next() {
                path.push(key.get_ref().to_string());
                match value.get_ref() {
                    DeValue::Table(t) => at = t,
                    _ => break,
                }
            }
            Some((i, path))
        })
        .collect()
}

/// The lines of the headers of the table `path` and of those under it.
pub fn of(text: &str, path: &[&str]) -> Vec<usize> {
    headers(text).into_iter().filter(|(_, p)| p.len() >= path.len() && p.iter().zip(path).all(|(a, b)| a == b)).map(|(line, _)| line).collect()
}

/// `text` with `table` at its end.
pub fn added(text: &str, table: &str) -> String {
    let before = text.trim_end();
    if before.is_empty() { table.to_owned() } else { format!("{before}\n\n{table}") }
}

/// The line after the last that the table whose header is on line `start` has:
/// blank lines and comments under it are the next one's.
fn end(starts: &[usize], lines: &[&str], start: usize) -> usize {
    let mut end = starts.iter().copied().find(|&s| s > start).unwrap_or(lines.len()).min(lines.len());
    while end > start + 1 && matches!(lines[end - 1].trim_start().chars().next(), None | Some('#')) {
        end -= 1;
    }
    end
}

/// `text` with `key` in the table `path` as `value`, written as TOML; with
/// none, the key goes. None when the table has no header of its own.
pub fn put(text: &str, path: &[&str], key: &str, value: Option<&str>) -> Option<String> {
    let starts = headers(text);
    let start = starts.iter().find(|(_, p)| p.iter().eq(path)).map(|(line, _)| *line)?;
    let doc = DeTable::parse(text).ok()?;
    let mut table = doc.get_ref();
    for name in path {
        let DeValue::Table(t) = table.iter().find(|(k, _)| k.get_ref() == name)?.1.get_ref() else { return None };
        table = t;
    }
    let line = value.map(|v| format!("{key} = {v}"));
    if let Some((k, v)) = table.iter().find(|(k, _)| k.get_ref() == key) {
        let (from, to) = (k.span().start, v.span().end);
        if let Some(line) = line {
            return Some(format!("{}{line}{}", &text[..from], &text[to..]));
        }
        // (With the comment after it, which was about it.)
        let from = text[..from].rfind('\n').map_or(0, |i| i + 1);
        let to = text[to..].find('\n').map_or(text.len(), |i| to + i + 1);
        return Some(format!("{}{}", &text[..from], &text[to..]));
    }
    let Some(line) = line else { return Some(text.to_owned()) };
    let mut lines: Vec<&str> = text.lines().collect();
    let starts: Vec<usize> = starts.iter().map(|(line, _)| *line).collect();
    lines.insert(end(&starts, &lines, start), &line);
    Some(lines.join("\n") + "\n")
}

/// `text` without the tables whose headers are on the lines `theirs`. A
/// comment above one, or between it and the next, stays.
pub fn without(text: &str, theirs: &[usize]) -> String {
    let starts: Vec<usize> = headers(text).into_iter().map(|(line, _)| line).collect();
    let mut lines: Vec<&str> = text.lines().collect();
    // (From the last, so that the lines before stay where they were.)
    for &start in theirs.iter().rev() {
        let end = end(&starts, &lines, start);
        lines.drain(start..end);
        let blank = |at: Option<usize>| at.and_then(|i| lines.get(i)).is_none_or(|l| l.trim().is_empty());
        if start < lines.len() && blank(Some(start)) && blank(start.checked_sub(1)) {
            lines.remove(start);
        }
    }
    let kept = lines.join("\n");
    if kept.trim().is_empty() { String::new() } else { format!("{}\n", kept.trim_end()) }
}
