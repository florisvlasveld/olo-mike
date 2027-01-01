//! The names the model calls tools by.
//!
//! Anthropic's API takes tool names of letters, digits, `_` and `-`, 1 to 64
//! of them, and a request with one name it doesn't take fails whole. So each
//! MCP tool gets the name `SERVER__TOOL` (`wiki__wiki-search`), with anything
//! else made `_`. A name longer than 64 is cut and ends in a short hash of the
//! server and tool, and a name already taken (two tools that differ only in a
//! `.`) gets the hash too, so every name is unique. The same server and tool
//! get the same name each time, which keeps the prompt cache warm.

use std::collections::HashSet;

/// The longest tool name Anthropic's API takes.
pub const MAX_NAME: usize = 64;

/// The names for `pairs` of (server, tool), in the same order.
pub(crate) fn qualify<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Vec<String> {
    let mut taken = HashSet::new();
    let mut names = Vec::new();
    for (server, tool) in pairs {
        let plain = format!("{}__{}", safe(server), safe(tool));
        let mut name = plain.clone();
        let mut salt = 0u32;
        while name.len() > MAX_NAME || taken.contains(&name) {
            let tag = format!("_{:06x}", hash(server, tool, salt) & 0xff_ffff);
            name = format!("{}{tag}", &plain[..plain.len().min(MAX_NAME - tag.len())]);
            salt += 1;
        }
        taken.insert(name.clone());
        names.push(name);
    }
    names
}

/// `s` with every character the API doesn't take made `_`.
fn safe(s: &str) -> String {
    let out: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    if out.is_empty() { "_".into() } else { out }
}

/// FNV-1a over the server, the tool and a salt: stable from run to run.
fn hash(server: &str, tool: &str, salt: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in server.bytes().chain([0]).chain(tool.bytes()).chain(salt.to_le_bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
