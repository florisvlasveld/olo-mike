//! The journal, `$XDG_STATE_HOME/mike/commands.jsonl` (else
//! `~/.local/state/mike/`), which only the person may read: one JSON line
//! per command and per job, and one for each screen sent ahead to a model.
//! A line says what was said, which path took it, what was done and how long
//! each part took; each model call with its tokens and cost; each MCP tool
//! call; what the guard asked and the answers; stops and steering; and what
//! failed. The misses tell how much the fast path covers, and `mike cost`
//! adds up the spending.
//!
//! Never written: a key or a token (one that reaches a line is hidden, see
//! [`crate::settings::hide_secrets`]); what MCP tools were asked and
//! answered, unless `privacy.log_contents` is on; anything a server marks
//! sensitive. [`prune`] drops the lines older than `privacy.keep_days`.
//!
//! Lines written before a field existed still read: every field has a
//! default.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Deserializer, Serialize};

use crate::cost::{Prices, Usage};
use crate::trouble::{Trouble, What};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// Seconds since 1970; [`Journal::add`] puts in the time if it's 0.
    pub at: u64,
    /// A command, or a job the worker did.
    pub kind: Kind,
    /// For a job, its id; for a command, the job it started or spoke to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<u64>,
    /// The person's words: the command, or those that started the job.
    pub said: String,
    /// What Mike heard otherwise, and put right in `said`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub corrected: Vec<crate::window::Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// How it came to count as a command when the microphone was open:
    /// "name", "key", "reply", "stop" or "anything" ([`crate::open::By`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
    /// "fast", "model", "told" (something to remember or forget), "none"
    /// (nothing matched and no model), "refused".
    pub path: String,
    pub actions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What kind of trouble there was with a model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trouble: Option<What>,
    /// Sound in, speech to text, reading the screen, deciding, acting.
    pub ms: Timings,
    /// The model path's model, each of its calls' time to an answer, what
    /// the model said at the end, and the tokens it read and wrote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Who was asked, as the settings name them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub model_ms: Vec<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_said: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "tokens")]
    pub tokens: Option<crate::brain::Tokens>,
    /// Everything, from the end of speech (or the text given) to the end.
    pub ms_total: u64,
    /// Each call to a model, with what it used and cost. `mike cost` and
    /// the budgets count these.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<ModelCall>,
    /// Each call to a tool of the person's MCP servers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolUse>,
    /// What the guard asked the person, and the answers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Asked>,
    /// The recording kept of it (`--keep`, `privacy.keep_audio`): the
    /// file's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<String>,
    /// What the person told Mike before, that the model was given with it,
    /// and what of that it went by, or was noted or forgotten
    /// ([`crate::memo::Memo::id`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub went_by: Vec<u64>,
    /// The lines of the diary the model was given ([`crate::diary::Line`]):
    /// its answer may quote them, and goes when one of them is forgotten.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recalled: Vec<u64>,
    /// What the person called an app that a model found, which may become a
    /// name ([`crate::ways`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<crate::ways::Way>,
    /// Stops, pauses and words added while it ran.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steering: Vec<Steer>,
    /// The words and contents went after `keep_days`; the costs stay until
    /// the month's budget no longer needs them.
    #[serde(skip_serializing_if = "is_false")]
    pub pruned: bool,
}

/// What a line records.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Command,
    Job,
    /// The screen sent to a model while the person spoke. Not a command: it
    /// has only what it cost.
    Ahead,
    /// A provider tried from the settings. No command either.
    Tried,
    /// Something a service read aloud for Mike: only what it cost.
    Spoken,
    /// A kind a later Mike wrote.
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timings {
    pub sound: u64,
    pub hear: u64,
    pub read: u64,
    pub decide: u64,
    pub act: u64,
    /// From the end of speech (or the text given) to the first action done.
    pub to_first_action: u64,
}

/// One call to a model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelCall {
    /// The model that answered (a fallback, when one did).
    pub model: String,
    /// The API's id for the request (its `request-id`), for a report to
    /// Anthropic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// From the request to the whole answer.
    pub ms: u64,
    #[serde(flatten)]
    pub usage: Usage,
    /// Dollars, at the prices when it was made.
    pub cost: f64,
    /// Nothing is paid for the call itself: a subscription answered.
    #[serde(skip_serializing_if = "is_false")]
    pub free: bool,
    /// Why it failed, when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ModelCall {
    /// A call to `model` that took `ms` and used `usage`, priced at `prices`.
    pub fn new(model: &str, ms: u64, usage: Usage, prices: &Prices) -> ModelCall {
        ModelCall { model: model.to_owned(), ms, usage, cost: prices.cost(model, &usage), ..ModelCall::default() }
    }
}

/// One call to a tool of the person's MCP servers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolUse {
    /// The server, as the settings name it.
    pub server: String,
    pub tool: String,
    pub ms: u64,
    /// The size of the result, in bytes.
    pub bytes: u64,
    pub ok: bool,
    /// Why it failed, when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The server marked the result sensitive: nothing of it is written.
    #[serde(skip_serializing_if = "is_false")]
    pub sensitive: bool,
    /// What the tool was asked and what it answered, kept only with
    /// `privacy.log_contents` and never when sensitive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

/// A question the guard asked before an action, and the answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Asked {
    /// The action and why it was held back: “Click Send in Mailroom: it
    /// sends”.
    pub question: String,
    pub yes: bool,
    /// How the answer came, when the person didn't give it: “no one at a
    /// terminal”.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Something the person did to a command or a job while it ran.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Steer {
    pub kind: SteerKind,
    /// The words, for `steer`: “no, the other file”.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
    /// When, from the start of the command or the job.
    pub after_ms: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SteerKind {
    /// “Stop”, or the overlay's Stop.
    #[default]
    Stop,
    /// “Wait”.
    Wait,
    /// “Go on”, after a wait.
    GoOn,
    /// Words added to a job's conversation.
    Steer,
    /// The person took control of the Agent Screen.
    TookControl,
    /// A kind a later Mike wrote.
    #[serde(other)]
    Other,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// `tokens` as `brain.rs` keeps them, read from a line.
fn tokens<'de, D: Deserializer<'de>>(d: D) -> Result<Option<crate::brain::Tokens>, D::Error> {
    Ok(Option::<Usage>::deserialize(d)?.map(|u| {
        // Through `default`, so a field brain.rs adds doesn't break this.
        #[allow(clippy::needless_update)]
        crate::brain::Tokens { input: u.input, output: u.output, cache_read: u.cache_read, cache_write: u.cache_write, ..Default::default() }
    }))
}

impl Entry {
    /// Puts in what the model path did, said and spent, also when it failed
    /// on the way.
    pub fn ran(&mut self, model: &str, out: &crate::brain::Outcome) {
        self.model = Some(model.to_owned());
        self.model_ms = out.ms_model.clone();
        self.model_said = out.said.clone();
        self.tokens = out.tokens;
        self.calls = out.calls.clone();
        self.actions = out.steps.iter().map(|(a, r)| format!("{}{}", a.describe(), r.as_ref().err().map(|e| format!(" ({e})")).unwrap_or_default())).collect();
        if let Some(t) = &out.error {
            self.failed(t);
        }
    }

    /// Puts in what went wrong with a model.
    pub fn failed(&mut self, t: &Trouble) {
        self.error = Some(t.whole());
        self.trouble = Some(t.what).filter(|w| *w != What::Other);
    }

    /// The entry with only what the budgets and `mike cost` count: no
    /// words, actions or contents.
    pub fn numbers_only(&self) -> Entry {
        Entry {
            at: self.at,
            kind: self.kind,
            job: self.job,
            path: self.path.clone(),
            ms: self.ms,
            model: self.model.clone(),
            who: self.who.clone(),
            model_ms: self.model_ms.clone(),
            tokens: self.tokens,
            ms_total: self.ms_total,
            calls: self.calls.iter().map(|c| ModelCall { model: c.model.clone(), ms: c.ms, usage: c.usage, cost: c.cost, free: c.free, ..ModelCall::default() }).collect(),
            pruned: true,
            ..Entry::default()
        }
    }

    /// Whether one of these is in it word for word, whatever was said, done
    /// or asked with it.
    pub fn quotes(&self, words: &[String]) -> bool {
        let Ok(whole) = serde_json::to_string(self) else { return false };
        words.iter().filter(|w| !w.is_empty()).any(|w| serde_json::to_string(w).is_ok_and(|w| whole.contains(w.trim_matches('"'))))
    }

    /// Whether it records model calls, which the budgets count.
    fn spends(&self) -> bool {
        !self.calls.is_empty() || self.tokens.is_some()
    }
}

/// The journal file: `$XDG_STATE_HOME/mike/commands.jsonl`, else
/// `~/.local/state/mike/commands.jsonl`.
pub fn path() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let state = var("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(var("HOME").unwrap_or_default()).join(".local/state"));
    state.join("mike/commands.jsonl")
}

/// Seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A journal file, and how lines are written to it.
pub struct Journal {
    pub file: PathBuf,
    /// Whether what tools were asked and answered is kept
    /// (`privacy.log_contents`).
    pub log_contents: bool,
    /// Secrets to hide besides those that look like one
    /// ([`crate::settings::hide`]).
    pub secrets: Vec<String>,
}

impl Journal {
    /// The person's journal, as the settings say.
    pub fn open() -> Journal {
        Journal { file: path(), log_contents: crate::settings::get().privacy.log_contents, secrets: crate::settings::held_secrets().to_vec() }
    }

    /// Adds `entry` as one line, without what it mustn't keep.
    pub fn add(&self, mut entry: Entry) -> io::Result<()> {
        if entry.at == 0 {
            entry.at = now();
        }
        for t in &mut entry.tools {
            if t.sensitive || !self.log_contents {
                (t.args, t.result) = (None, None);
            }
            if t.sensitive && t.error.is_some() {
                t.error = Some("(sensitive)".into());
            }
        }
        let line = serde_json::to_string(&entry).map_err(io::Error::other)?;
        let mut line = crate::settings::hide(&line, &self.secrets).into_owned();
        line.push('\n');
        // One write, so lines from two Mikes never interleave.
        (&locked(&self.file, true)?).write_all(line.as_bytes())
    }
}

/// Adds `entry` to the person's journal. A journal that can't be written
/// never stops a command.
pub fn add(entry: Entry) {
    static JOURNAL: OnceLock<Journal> = OnceLock::new();
    let _ = JOURNAL.get_or_init(Journal::open).add(entry);
}

/// Where recordings go with `privacy.keep_audio`: `sound`, beside the
/// journal.
pub fn recordings() -> PathBuf {
    path().with_file_name("sound")
}

/// A name for the recording of the `n`th command of this run, begun `now`.
pub fn recording_name(now: u64, n: usize) -> String {
    format!("{now}-{n:03}.wav")
}

/// When [`recording_name`] named `file`; none for a file it didn't name.
fn recorded_at(file: &str) -> Option<u64> {
    let (at, n) = file.strip_suffix(".wav")?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (digits(n) && digits(at)).then(|| at.parse().ok()).flatten()
}

/// Deletes the recordings in `folder` older than `keep_days` days before
/// `now`, and returns how many went. Only files Mike named go.
pub fn prune_recordings(folder: &Path, keep_days: u32, now: u64) -> io::Result<usize> {
    let cutoff = now.saturating_sub(u64::from(keep_days) * 86_400);
    let files = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        f => f?,
    };
    let mut gone = 0;
    for f in files {
        let f = f?;
        if f.file_name().to_str().and_then(recorded_at).is_some_and(|at| at < cutoff) && f.file_type()?.is_file() {
            fs::remove_file(f.path())?;
            gone += 1;
        }
    }
    Ok(gone)
}

/// Takes the words and contents out of the lines that `which` names, and
/// leaves what they cost ([`Entry::numbers_only`]); their recordings go too.
/// How many lines that were.
pub fn strike(which: impl Fn(&Entry) -> bool) -> io::Result<usize> {
    strike_in(&path(), &recordings(), which)
}

pub fn strike_in(file: &Path, recordings: &Path, which: impl Fn(&Entry) -> bool) -> io::Result<usize> {
    let journal = match locked(file, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        j => j?,
    };
    let struck = |e: &Entry| !e.pruned && which(e);
    let mut sounds = Vec::new();
    for line in BufReader::new(&journal).split(b'\n') {
        if let Ok(e) = serde_json::from_slice::<Entry>(&line?)
            && struck(&e)
        {
            sounds.push(e.recording);
        }
    }
    if sounds.is_empty() {
        return Ok(0);
    }
    (&journal).rewind()?;
    rewritten(&journal, file, |e| if struck(e) { Line::Numbers } else { Line::Stays })?;
    for sound in sounds.iter().flatten() {
        drop_recording(recordings, sound);
    }
    Ok(sounds.len())
}

/// Deletes the recording that Mike named `name`.
pub fn drop_recording(recordings: &Path, name: &str) {
    if recorded_at(name).is_some() {
        let _ = fs::remove_file(recordings.join(name));
    }
}

/// Drops the lines of the person's journal older than
/// `privacy.keep_days`, as [`prune_file`] does, and the recordings kept
/// beside it that are as old. Mike calls it when it starts.
pub fn prune() -> io::Result<usize> {
    prune_recordings(&recordings(), crate::settings::get().privacy.keep_days, now())?;
    prune_file(&path(), crate::settings::get().privacy.keep_days, now())
}

/// Drops the lines of `file` older than `keep_days` days before `now`, and
/// returns how many went. A line from this month that cost money keeps its
/// numbers ([`Entry::numbers_only`]) for the month's budget. A line that
/// can't be read, and so can't be dated, stays.
///
/// The lines kept go to a new file beside it, which then takes the
/// journal's place: if Mike is killed halfway, the journal is as it was.
/// Lines are added in time order, so when the oldest are recent there is
/// nothing to do, and only they are read.
pub fn prune_file(file: &Path, keep_days: u32, now: u64) -> io::Result<usize> {
    let cutoff = now.saturating_sub(u64::from(keep_days) * 86_400);
    let (_, _, month) = crate::cost::starts(now);
    let journal = match locked(file, false) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        j => j?,
    };
    let mut reader = BufReader::new(&journal);
    let mut line = Vec::new();
    let needed = loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break false;
        }
        match serde_json::from_slice::<Entry>(&line) {
            Ok(e) if e.at >= cutoff => break false,
            Ok(e) if e.pruned && e.at >= month => {}
            Ok(_) => break true,
            Err(_) => {}
        }
    };
    if !needed {
        return Ok(0);
    }
    (&journal).rewind()?;
    let mut dropped = 0;
    rewritten(&journal, file, |e| match e {
        e if e.at < cutoff && e.at >= month && e.spends() => {
            if !e.pruned {
                dropped += 1;
            }
            Line::Numbers
        }
        e if e.at < cutoff => {
            dropped += 1;
            Line::Goes
        }
        _ => Line::Stays,
    })?;
    Ok(dropped)
}

/// What becomes of a line when a journal is written anew.
enum Line {
    Stays,
    /// Only what it cost.
    Numbers,
    Goes,
}

/// Writes `journal`, locked and at its start, anew in the place of `file`,
/// with what `becomes` says of each line.
fn rewritten(journal: &File, file: &Path, mut becomes: impl FnMut(&Entry) -> Line) -> io::Result<()> {
    let new = file.with_extension("jsonl.new");
    // One left by a Mike that was killed halfway.
    let _ = fs::remove_file(&new);
    let mut out = BufWriter::new(OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new)?);
    let mut reader = BufReader::new(journal);
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let entry = serde_json::from_slice::<Entry>(&line).ok();
        match entry.as_ref().map_or(Line::Stays, &mut becomes) {
            Line::Goes => {}
            Line::Numbers => {
                serde_json::to_writer(&mut out, &entry.unwrap_or_default().numbers_only())?;
                out.write_all(b"\n")?;
            }
            Line::Stays => {
                out.write_all(line.trim_ascii_end())?;
                out.write_all(b"\n")?;
            }
        }
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    fs::rename(&new, file)?;
    // The rename itself survives a crash once the folder is written.
    if let Some(dir) = file.parent() {
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// `file`, opened to add to it (`append`, made if need be) or to read it,
/// and locked against other Mike processes. A prune may put a new journal
/// in its place while this waits, so it opens the file again until the one
/// it holds is the one at the path. It is made readable by the person
/// alone.
pub(crate) fn locked(file: &Path, append: bool) -> io::Result<File> {
    loop {
        let f = if append {
            if let Some(dir) = file.parent() {
                fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
            }
            OpenOptions::new().create(true).append(true).mode(0o600).open(file)?
        } else {
            File::open(file)?
        };
        f.lock()?;
        let held = f.metadata()?;
        if fs::metadata(file).is_ok_and(|m| (m.dev(), m.ino()) == (held.dev(), held.ino())) {
            if held.permissions().mode() & 0o077 != 0 {
                f.set_permissions(fs::Permissions::from_mode(0o600))?;
            }
            return Ok(f);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::cost::{By, Period};
    use crate::settings::Settings;

    /// A folder of the test's own under /var/tmp (/tmp is in memory on
    /// this computer), removed when the test ends.
    pub(crate) struct Scratch(pub PathBuf);

    impl Scratch {
        pub(crate) fn new(name: &str) -> Scratch {
            let dir = PathBuf::from("/var/tmp").join(format!("mike-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // 29 December 2026 at noon UTC.
    const NOW: u64 = 1_798_545_600;

    /// The journal Mike wrote before this change: a line as the first Mike
    /// wrote it (no `ms_total`), and one from the model path with its
    /// run's tokens and no record of each call. Both still read, and
    /// `mike cost` counts what the second cost, with a line written now.
    #[test]
    fn an_old_journal_line_still_reads() {
        let scratch = Scratch::new("old-lines");
        let file = scratch.0.join("commands.jsonl");
        let first = r#"{"at":1798545000,"said":"klik op vernieuwen","path":"none","actions":[],"ms":{"sound":31,"hear":74,"read":2,"decide":0,"act":0,"to_first_action":0}}"#;
        let model = r#"{"at":1798545060,"said":"export to PDF","path":"model","actions":["invoke Export to PDF…"],"ms":{"sound":28,"hear":61,"read":3,"decide":912,"act":40,"to_first_action":1002},"model":"claude-haiku-5-5","model_ms":[912,640],"model_said":"Exported.","tokens":{"input":10000,"output":200,"cache_read":0,"cache_write":0},"ms_total":1650}"#;
        fs::write(&file, format!("{first}\n{model}\n")).unwrap();
        let e: Entry = serde_json::from_str(first).unwrap();
        assert_eq!((e.said.as_str(), e.path.as_str(), e.kind, e.ms.hear, e.ms_total), ("klik op vernieuwen", "none", Kind::Command, 74, 0));
        let e: Entry = serde_json::from_str(model).unwrap();
        assert_eq!(e.tokens.map(|t| (t.input, t.output)), Some((10_000, 200)));
        // A line as Mike writes it now, with its calls, reads back too.
        let journal = Journal { file: file.clone(), log_contents: false, secrets: Vec::new() };
        let call = ModelCall::new("claude-sonnet-5-6", 1200, Usage { input: 1000, output: 100, web_searches: 2, ..Usage::default() }, &Prices::default());
        journal.add(Entry { at: NOW - 60, kind: Kind::Job, job: Some(3), said: "find a quote".into(), calls: vec![call], ..Entry::default() }).unwrap();
        let report = crate::cost::report(&file, &Settings::default(), Period::All, By::Model, NOW).unwrap();
        // Haiku: 10,000 in at $0.10 and 200 out at $0.50 a million is
        // $0.0011. Sonnet: 1,000 in, 100 out and two searches, $0.023.
        assert!(report.contains("| claude-haiku-5-5  |        1 |           2 | 10,000 |    200 |"), "{report}");
        assert!(report.contains("$0.0011") && report.contains("$0.0230") && report.contains("| All "), "{report}");
        assert!(report.contains("| (no model)        |        1 |"), "{report}");
        assert!(!report.contains("couldn't be read"), "{report}");
    }

    /// `privacy.keep_days` holds for recordings too, by the time in their
    /// names. A file Mike didn't name stays, whatever its age.
    #[test]
    fn old_recordings_go_and_nothing_else_does() {
        let scratch = Scratch::new("recordings");
        let dir = scratch.0.join("sound");
        fs::create_dir_all(&dir).unwrap();
        let day = 86_400;
        let (old, recent) = (recording_name(100 * day, 1), recording_name(129 * day, 2));
        for f in [old.as_str(), recent.as_str(), "my-interview.wav", "100-notes.wav", "1.wav"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        assert_eq!(prune_recordings(&dir, 30, 131 * day).unwrap(), 1);
        let mut left: Vec<String> = fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut kept = vec![recent, "my-interview.wav".into(), "100-notes.wav".into(), "1.wav".into()];
        kept.sort();
        assert_eq!(left, kept);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(prune_recordings(&dir, 30, 131 * day).unwrap(), 0);
    }

    /// What is forgotten goes from the journal with its recording: what it
    /// cost stays, and so do the other lines, as they were.
    #[test]
    fn what_is_forgotten_goes_from_the_journal() {
        let scratch = Scratch::new("strike");
        let (file, sound) = (scratch.0.join("commands.jsonl"), scratch.0.join("sound"));
        fs::create_dir_all(&sound).unwrap();
        let name = recording_name(NOW, 1);
        fs::write(sound.join(&name), "x").unwrap();
        let calls = vec![ModelCall { model: "claude-haiku-5-5".into(), cost: 0.25, ..ModelCall::default() }];
        let noted = Entry { at: NOW, said: "Purple is ugly.".into(), actions: vec!["Noted: “Purple is ugly”.".into()], recording: Some(name.clone()), went_by: vec![7], calls, ..Entry::default() };
        let other = r#"{"at":1798545000,"said":"save",  "path":"fast","later":true}"#;
        fs::write(&file, format!("{}\n{other}\n", serde_json::to_string(&noted).unwrap())).unwrap();
        assert_eq!(strike_in(&file, &sound, |e| e.went_by.contains(&8)).unwrap(), 0);
        assert!(sound.join(&name).exists());
        let asked = Entry { actions: vec!["Shall I forget “the \"big\" one”?".into()], ..Entry::default() };
        assert!(asked.quotes(&["the \"big\" one".into()]) && !asked.quotes(&["the small one".into(), String::new()]));
        assert_eq!(strike_in(&file, &sound, |e| e.went_by.contains(&7)).unwrap(), 1);
        let left = fs::read_to_string(&file).unwrap();
        assert!(!left.contains("urple") && left.contains(r#""cost":0.25"#) && left.ends_with(&format!("\n{other}\n")), "{left}");
        assert!(!sound.join(&name).exists());
        assert_eq!(strike_in(&scratch.0.join("none.jsonl"), &sound, |_| true).unwrap(), 0);
    }

    /// Pruning drops what is older than `keep_days`, copies the recent
    /// lines as they were, keeps the money spent this month for its
    /// budget, and leaves the journal whole when the new file can't be
    /// written, as when Mike is killed halfway. The journal ends up
    /// readable by the person alone.
    #[test]
    fn pruning_keeps_recent_lines_and_never_loses_the_file() {
        let scratch = Scratch::new("prune");
        let file = scratch.0.join("commands.jsonl");
        let (_, _, month) = crate::cost::starts(NOW);
        let line = |at: u64, said: &str, dollars: f64| {
            let calls = if dollars > 0.0 { vec![ModelCall { model: "claude-haiku-5-5".into(), cost: dollars, ..ModelCall::default() }] } else { Vec::new() };
            serde_json::to_string(&Entry { at, said: said.into(), path: "model".into(), calls, ..Entry::default() }).unwrap()
        };
        let last_month = line(month - 86_400, "last month's words", 1.0);
        let this_month = line(NOW - 3 * 86_400, "this month's words", 0.25);
        let free = line(NOW - 3 * 86_400, "a free command", 0.0);
        // A recent line is copied as it is, with a field this Mike doesn't know.
        let recent = r#"{"at":1798545000,"said":"save",  "path":"fast","later":true}"#;
        let journal = format!("{last_month}\n{this_month}\n{free}\nnot a line Mike wrote\n{recent}\n");
        fs::write(&file, &journal).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();

        // The new file can't be made: the journal stays as it was.
        let new = scratch.0.join("commands.jsonl.new");
        fs::create_dir_all(new.join("in-the-way")).unwrap();
        assert!(prune_file(&file, 1, NOW).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), journal);
        // What a prune killed halfway left: replaced, and gone after.
        fs::remove_dir_all(&new).unwrap();
        fs::write(&new, "half a journal").unwrap();

        assert_eq!(prune_file(&file, 1, NOW).unwrap(), 3);
        let pruned = fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = pruned.lines().collect();
        assert_eq!(lines.len(), 3, "{pruned}");
        assert!(!pruned.contains("words") && !pruned.contains("a free command"), "{pruned}");
        assert!(lines[0].contains(r#""pruned":true"#) && lines[0].contains(r#""cost":0.25"#), "{pruned}");
        assert_eq!(&lines[1..], ["not a line Mike wrote", recent]);
        assert!(!new.exists());
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        // This month's budget still counts what the pruned line cost.
        let spent = crate::cost::Ledger::new(file.clone(), Prices::default()).spent(NOW);
        assert!((spent.month - 0.25).abs() < 1e-9, "{spent:?}");
        // With nothing old left, a second prune changes nothing.
        assert_eq!(prune_file(&file, 1, NOW).unwrap(), 0);
        assert_eq!(fs::read_to_string(&file).unwrap(), pruned);
    }
}
