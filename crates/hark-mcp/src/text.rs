//! A tool's result as the text the model reads: its content blocks in order,
//! cut to a set size with a note of how much was left out, and whether the
//! server marked any of it sensitive.

use rmcp::model::{CallToolResult, ContentBlock, ResourceContents};
use serde::Serialize;
use serde_json::Value;

/// How sensitive a server said a result is. Vea marks an item it found
/// `"sensitive": true` (the person tagged it so) or
/// `"sensitivity_unverified": true` (it couldn't check), and withholds some
/// with `"error": "sensitive"`. Hark keeps both kinds out of its journal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    /// Nothing in the result is marked.
    #[default]
    NotMarked,
    /// The server couldn't check part of it: treat it as sensitive.
    Unverified,
    /// Part of it is marked sensitive.
    Sensitive,
}

impl Sensitivity {
    /// Whether the result must be kept out of logs: marked, or not checked.
    pub fn is_sensitive(self) -> bool {
        self != Sensitivity::NotMarked
    }
}

/// The whole result as text, every block in order. Pictures, sounds and
/// binary files are named, not inlined: the model reads text.
pub(crate) fn render(result: &CallToolResult) -> String {
    let mut parts: Vec<String> = Vec::new();
    for block in &result.content {
        match block {
            ContentBlock::Text(t) => parts.push(t.text.clone()),
            ContentBlock::Image(i) => parts.push(format!("[A picture, {}, {} not shown]", i.mime_type, size(base64_len(&i.data)))),
            ContentBlock::Audio(a) => parts.push(format!("[A sound, {}, {} not shown]", a.mime_type, size(base64_len(&a.data)))),
            ContentBlock::Resource(r) => match &r.resource {
                ResourceContents::TextResourceContents { uri, text, .. } => parts.push(format!("[{uri}]\n{text}")),
                ResourceContents::BlobResourceContents { uri, mime_type, blob, .. } => {
                    parts.push(format!("[{uri}: {}, {} not shown]", mime_type.as_deref().unwrap_or("a file"), size(base64_len(blob))))
                }
                other => parts.push(serde_json::to_string(other).unwrap_or_default()),
            },
            ContentBlock::ResourceLink(link) => {
                let about = link.description.as_deref().map(|d| format!(": {d}")).unwrap_or_default();
                parts.push(format!("[A link to {} ({}){about}]", link.name, link.uri))
            }
            // A block of a kind newer than this crate.
            #[allow(unreachable_patterns)]
            other => parts.push(serde_json::to_string(other).unwrap_or_default()),
        }
    }
    if parts.iter().all(|p| p.trim().is_empty())
        && let Some(structured) = &result.structured_content
    {
        return structured.to_string();
    }
    parts.join("\n")
}

/// `text` cut to `max` characters, with a note of how much was left out, and
/// the number of characters left out. A cut falls at the end of a line when
/// one is near.
pub(crate) fn cut(text: String, max: usize) -> (String, usize) {
    let total = text.chars().count();
    if total <= max {
        return (text, 0);
    }
    let end = text.char_indices().nth(max).map_or(text.len(), |(i, _)| i);
    // Within the last fifth, a line break makes a cleaner cut.
    let floor = text.char_indices().nth(max - max / 5).map_or(0, |(i, _)| i);
    let end = text[floor..end].rfind('\n').map_or(end, |i| floor + i);
    let kept = text[..end].chars().count();
    let left = total - kept;
    let mut out = text[..end].to_owned();
    out.push_str(&format!("\n[Cut here: {left} of {total} characters left out.]"));
    (out, left)
}

/// The most sensitive mark anywhere in `result`: in its structured content,
/// in JSON inside its text blocks, or in its `_meta`.
pub(crate) fn sensitivity(result: &CallToolResult) -> Sensitivity {
    let mut found = Sensitivity::NotMarked;
    if let Some(v) = &result.structured_content {
        scan(v, &mut found);
    }
    if let Some(meta) = &result.meta {
        for v in meta.0.values() {
            scan(v, &mut found);
        }
        scan_object_keys(meta.0.iter(), &mut found);
    }
    for block in &result.content {
        let text = match block {
            ContentBlock::Text(t) => &t.text,
            ContentBlock::Resource(r) => match &r.resource {
                ResourceContents::TextResourceContents { text, .. } => text,
                _ => continue,
            },
            _ => continue,
        };
        match serde_json::from_str::<Value>(text) {
            Ok(v) => scan(&v, &mut found),
            // Not JSON on its own: look for the marks as they'd be written in it.
            Err(_) => scan_text(text, &mut found),
        }
        if found == Sensitivity::Sensitive {
            break;
        }
    }
    found
}

fn scan(v: &Value, found: &mut Sensitivity) {
    match v {
        Value::Object(map) => {
            scan_object_keys(map.iter(), found);
            for v in map.values() {
                scan(v, found);
            }
        }
        Value::Array(items) => {
            for v in items {
                scan(v, found);
            }
        }
        _ => {}
    }
}

fn scan_object_keys<'a>(entries: impl Iterator<Item = (&'a String, &'a Value)>, found: &mut Sensitivity) {
    for (key, value) in entries {
        let mark = match (key.as_str(), value) {
            ("sensitive", Value::Bool(true)) => Sensitivity::Sensitive,
            ("error", Value::String(s)) if s == "sensitive" => Sensitivity::Sensitive,
            ("sensitivity_unverified", Value::Bool(true)) => Sensitivity::Unverified,
            _ => continue,
        };
        *found = (*found).max(mark);
    }
}

/// Finds `"sensitive": true` and `"sensitivity_unverified": true` written in
/// text that isn't JSON as a whole (JSON in a code block, say).
fn scan_text(text: &str, found: &mut Sensitivity) {
    for (key, mark) in [("\"sensitive\"", Sensitivity::Sensitive), ("\"sensitivity_unverified\"", Sensitivity::Unverified)] {
        for (at, _) in text.match_indices(key) {
            let rest = text[at + key.len()..].trim_start();
            if let Some(rest) = rest.strip_prefix(':')
                && rest.trim_start().starts_with("true")
            {
                *found = (*found).max(mark);
                break;
            }
        }
    }
}

/// Bytes in base64 `data`, about.
fn base64_len(data: &str) -> usize {
    data.len() / 4 * 3
}

fn size(bytes: usize) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{} KB", b >> 10),
        b => format!("{b} bytes"),
    }
}
