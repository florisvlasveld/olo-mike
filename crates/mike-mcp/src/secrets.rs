//! Keeping tokens out of what Mike shows and writes down.
//!
//! Each server has a [`Redactor`] that knows the secrets Mike holds for it: the
//! bearer token from its `token_file`, its OAuth tokens, the values of its
//! `env`, and the values in its address's query. Every error message and every
//! result leaves this crate through [`Redactor::clean`], so a server that
//! echoes a token back (in an error page, a log line on stderr or a result)
//! doesn't put it on the screen, in the journal or in front of the model.

use std::sync::{Arc, RwLock};

/// What a secret is replaced with.
pub(crate) const HIDDEN: &str = "[hidden]";

/// Shorter values are not treated as secrets: hiding "1" or "true" would
/// garble every message and protect nothing.
const SHORTEST: usize = 8;

#[derive(Clone, Default)]
pub(crate) struct Redactor(Arc<RwLock<Vec<String>>>);

impl Redactor {
    /// Remembers `secret`, so that [`Redactor::clean`] hides it from now on.
    pub(crate) fn add(&self, secret: &str) {
        let secret = secret.trim();
        if secret.chars().count() < SHORTEST {
            return;
        }
        let mut secrets = self.0.write().unwrap_or_else(|e| e.into_inner());
        if !secrets.iter().any(|s| s == secret) {
            secrets.push(secret.to_owned());
            // Longest first, so a secret that contains another is hidden whole.
            secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        }
    }

    /// `text` with every secret this redactor knows replaced by `[hidden]`.
    pub(crate) fn clean(&self, text: &str) -> String {
        let secrets = self.0.read().unwrap_or_else(|e| e.into_inner());
        let mut out = text.to_owned();
        for secret in secrets.iter() {
            if out.contains(secret.as_str()) {
                out = out.replace(secret.as_str(), HIDDEN);
            }
        }
        out
    }
}

impl std::fmt::Debug for Redactor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.0.read().map_or(0, |s| s.len());
        write!(f, "Redactor({n} secrets)")
    }
}
