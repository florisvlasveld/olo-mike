//! What Mike's model calls cost, and the budgets that stop them.
//!
//! - [`Prices`]: dollars per million tokens for each model (Anthropic's and
//!   OpenAI's own, [`PRICES`], unless `[prices.MODEL]` in the settings says
//!   otherwise) and per web search.
//! - [`check`]: a budget for the day, the month and a job. Below 80% all is
//!   well, from 80% the person is told, and at 100% the model path refuses
//!   (a job stops) while the fast path goes on working.
//! - [`Ledger`]: today's and this month's spending, from the journal.
//! - [`command`]: `mike cost`, a table of the spending.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::journal::{Entry, Kind, ModelCall};
use crate::settings::{Budget, Settings};

/// Dollars per million tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    /// Writing to the cache; of Anthropic's, the 5-minute one, the only one
    /// Mike uses.
    pub cache_write: f64,
}

/// Anthropic's prices, from its pricing page as read on 29 December 2026,
/// and OpenAI's (developers.openai.com/api/docs/pricing) as read on 31
/// December 2026.
pub const PRICES: [(&str, Price); 7] = [
    ("claude-opus-5-6", Price { input: 4.0, output: 20.0, cache_read: 0.20, cache_write: 5.0 }),
    ("claude-sonnet-5-6", Price { input: 2.0, output: 10.0, cache_read: 0.10, cache_write: 2.50 }),
    ("claude-haiku-5-5", Price { input: 0.10, output: 0.50, cache_read: 0.01, cache_write: 0.125 }),
    ("gpt-6-astra", Price { input: 10.0, output: 50.0, cache_read: 1.0, cache_write: 12.50 }),
    ("gpt-6.1-sol", Price { input: 2.0, output: 10.0, cache_read: 0.10, cache_write: 2.50 }),
    ("gpt-6.1-terra", Price { input: 1.0, output: 5.0, cache_read: 0.05, cache_write: 1.25 }),
    ("gpt-6-luna", Price { input: 0.10, output: 0.50, cache_read: 0.01, cache_write: 0.125 }),
];

/// Dollars per web search: $10 per 1,000, on top of the tokens of its
/// results, which count as input. A search that fails isn't billed. From
/// Anthropic's pricing page (platform.claude.com/docs/en/about-claude/pricing)
/// as read on 29 December 2026; OpenAI asks the same. Anthropic's API counts
/// them in `usage.server_tool_use.web_search_requests`.
pub const WEB_SEARCH: f64 = 0.01;

/// The price of each model, and of a web search.
#[derive(Debug, Clone, PartialEq)]
pub struct Prices {
    pub models: BTreeMap<String, Price>,
    pub web_search: f64,
}

impl Default for Prices {
    fn default() -> Prices {
        Prices { models: PRICES.iter().map(|(m, p)| (m.to_string(), *p)).collect(), web_search: WEB_SEARCH }
    }
}

impl Prices {
    /// The price `model` is counted at, and the name it is listed under:
    /// its own; else that of the longest name it begins with (a dated
    /// version, `claude-haiku-5-5-20261001`); else the dearest model's, so
    /// that a call to a model without a price is never counted as free.
    pub fn of(&self, model: &str) -> (&str, Price) {
        if let Some((m, p)) = self.models.get_key_value(model) {
            return (m, *p);
        }
        if let Some((m, p)) = self.models.iter().filter(|(m, _)| model.starts_with(m.as_str())).max_by_key(|(m, _)| m.len()) {
            return (m, *p);
        }
        self.models.iter().max_by(|a, b| (a.1.input + a.1.output).total_cmp(&(b.1.input + b.1.output))).map_or(("", Price::default()), |(m, p)| (m, *p))
    }

    /// Whether `model` has a price of its own (or its version has).
    pub fn knows(&self, model: &str) -> bool {
        self.models.keys().any(|m| model.starts_with(m.as_str()))
    }

    /// What a call to `model` that used `usage` cost, in dollars.
    pub fn cost(&self, model: &str, u: &Usage) -> f64 {
        let (_, p) = self.of(model);
        (u.input as f64 * p.input + u.output as f64 * p.output + u.cache_read as f64 * p.cache_read + u.cache_write as f64 * p.cache_write) / 1e6 + u.web_searches as f64 * self.web_search
    }
}

/// What one call used: tokens of each kind, as the API counts them, and
/// web searches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
    #[serde(skip_serializing_if = "is_zero")]
    pub web_searches: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl From<crate::brain::Tokens> for Usage {
    fn from(t: crate::brain::Tokens) -> Usage {
        Usage { input: t.input, output: t.output, cache_read: t.cache_read, cache_write: t.cache_write, web_searches: 0 }
    }
}

/// What has been spent in each budget's time. `job` is set only when the
/// check is for a job.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spent {
    pub day: f64,
    pub month: f64,
    pub job: Option<f64>,
}

impl Spent {
    /// With `dollars` more for the day and the month, spent by calls the
    /// journal doesn't have yet (those of jobs still running).
    pub fn and(self, dollars: f64) -> Spent {
        Spent { day: self.day + dollars, month: self.month + dollars, job: self.job }
    }
}

/// Which budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Day,
    Month,
    Job,
}

/// A budget that is 80% spent or more.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Over {
    pub budget: Which,
    pub spent: f64,
    pub cap: f64,
}

/// What the budgets say about another model call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Check {
    /// Below 80% of every budget.
    Fine,
    /// 80% of a budget or more is spent: the person is told.
    Warn(Over),
    /// A budget is spent: no model is asked until its time is over, and a
    /// job stops.
    Refuse(Over),
}

/// What the budgets say once `spent` is spent. A refusal comes before a
/// warning; the day before the month, the month before the job.
pub fn check(budget: &Budget, spent: &Spent) -> Check {
    let mut caps = vec![(Which::Day, spent.day, budget.day), (Which::Month, spent.month, budget.month)];
    if let Some(job) = spent.job {
        caps.push((Which::Job, job, budget.job));
    }
    // Sums of small costs that make the cap count as reaching it.
    const EPS: f64 = 1e-9;
    let over = |&(budget, spent, cap): &(Which, f64, f64)| Over { budget, spent, cap };
    if let Some(o) = caps.iter().find(|(_, s, c)| *s >= *c - EPS) {
        return Check::Refuse(over(o));
    }
    caps.iter().find(|(_, s, c)| *s >= 0.8 * *c - EPS).map_or(Check::Fine, |o| Check::Warn(over(o)))
}

/// What the person is told; nothing when all is well.
impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Check::Fine => Ok(()),
            Check::Warn(o) => {
                let share = if o.cap > 0.0 { (o.spent / o.cap * 100.0).floor() } else { 100.0 };
                match o.budget {
                    Which::Day => write!(f, "${:.2} of today's ${:.2} budget is spent ({share}%).", o.spent, o.cap),
                    Which::Month => write!(f, "${:.2} of this month's ${:.2} budget is spent ({share}%).", o.spent, o.cap),
                    Which::Job => write!(f, "This job has spent ${:.2} of its ${:.2} ({share}%).", o.spent, o.cap),
                }
            }
            Check::Refuse(o) => match o.budget {
                Which::Day => write!(f, "Today's budget of ${:.2} is spent, so Mike asks no model until tomorrow. What it matches by itself still works.", o.cap),
                Which::Month => write!(f, "This month's budget of ${:.2} is spent, so Mike asks no model until next month. What it matches by itself still works.", o.cap),
                Which::Job => write!(f, "This job's budget of ${:.2} is spent, so it stops here.", o.cap),
            },
        }
    }
}

/// Today's and this month's spending, counted from the journal. It reads
/// the journal once, then only the lines added since, until the day
/// changes or the journal is pruned.
pub struct Ledger {
    file: PathBuf,
    prices: Prices,
    ino: u64,
    read_to: u64,
    day: u64,
    month: u64,
    spent: Spent,
    asked: u64,
}

impl Ledger {
    pub fn new(file: PathBuf, prices: Prices) -> Ledger {
        Ledger { file, prices, ino: 0, read_to: 0, day: 0, month: 0, spent: Spent::default(), asked: 0 }
    }

    /// The person's journal, at the settings' prices.
    pub fn open(settings: &Settings) -> Ledger {
        Ledger::new(crate::journal::path(), settings.prices.clone())
    }

    /// What the journal says was spent today and this month, at `now`
    /// (seconds since 1970).
    pub fn spent(&mut self, now: u64) -> Spent {
        let (day, _, month) = starts(now);
        let file = File::open(&self.file).ok();
        let (ino, len) = file.as_ref().and_then(|f| f.metadata().ok()).map_or((0, 0), |m| (m.ino(), m.len()));
        if (day, month, ino) != (self.day, self.month, self.ino) || len < self.read_to {
            (self.day, self.month, self.ino, self.read_to, self.spent, self.asked) = (day, month, ino, 0, Spent::default(), 0);
        }
        if let Some(mut f) = file
            && len > self.read_to
            && f.seek(SeekFrom::Start(self.read_to)).is_ok()
        {
            let mut reader = BufReader::new(f);
            let mut line = Vec::new();
            // Whole lines only: one being written now is read next time.
            while reader.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
                self.read_to += line.len() as u64;
                if let Ok(e) = serde_json::from_slice::<Entry>(&line) {
                    let cost = entry_cost(&e, &self.prices);
                    if e.at >= month {
                        self.spent.month += cost;
                    }
                    if e.at >= day {
                        self.spent.day += cost;
                        self.asked += u64::from(e.kind == Kind::Command && e.calls.iter().any(|c| c.free));
                    }
                }
                line.clear();
            }
        }
        self.spent
    }

    /// How many commands asked a model that costs nothing today, as
    /// [`Self::spent`] last found it.
    pub fn asked(&self) -> u64 {
        self.asked
    }
}

/// How a provider did this week, from Monday, for the person's commands.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Week {
    pub commands: u64,
    pub dollars: f64,
    /// From the end of speech to the first action, the middle one; none when
    /// nothing was done on the screen.
    pub ms: Option<u64>,
}

/// This week's commands for each provider that was asked, by its name.
pub fn week(file: &Path, prices: &Prices, now: u64) -> BTreeMap<String, Week> {
    let (_, from, _) = starts(now);
    let mut weeks: BTreeMap<String, (Week, Vec<u64>)> = BTreeMap::new();
    for line in File::open(file).into_iter().flat_map(|f| BufReader::new(f).split(b'\n')).map_while(Result::ok) {
        let Ok(e) = serde_json::from_slice::<Entry>(&line) else { continue };
        let Some(who) = asked_of(&e).filter(|_| e.at >= from && matches!(e.kind, Kind::Command | Kind::Ahead)) else { continue };
        let (week, times) = weeks.entry(who).or_default();
        week.dollars += entry_cost(&e, prices);
        if e.kind == Kind::Command {
            week.commands += 1;
            times.extend(Some(e.ms.to_first_action).filter(|ms| *ms > 0));
        }
    }
    let middle = |mut times: Vec<u64>| {
        times.sort_unstable();
        times.get(times.len() / 2).copied()
    };
    weeks.into_iter().filter(|(_, (w, _))| w.commands > 0).map(|(who, (w, times))| (who, Week { ms: middle(times), ..w })).collect()
}

/// Who answered `e`: as it says, or for one from before it did, by its
/// model. None when no model answered.
fn asked_of(e: &Entry) -> Option<String> {
    let call = e.calls.iter().find(|c| c.error.is_none())?;
    e.who.clone().or_else(|| {
        let who = match call.model.as_str() {
            m if m.starts_with("claude-") => "claude",
            m if m.starts_with("gpt-") && call.free => "olo",
            m if m.starts_with("gpt-") => "openai",
            _ => return None,
        };
        Some(who.into())
    })
}

/// One model call of an entry, priced: its model, what it used, its cost,
/// and how many calls it stands for.
struct Priced {
    model: String,
    usage: Usage,
    cost: f64,
    calls: u64,
    free: bool,
}

/// An entry's model calls, priced. A call keeps the cost it had when it
/// was made; one recorded without a cost (and not as free), and a line from
/// before Mike kept each call (its run's model and tokens), is priced at
/// `prices`.
fn priced(e: &Entry, prices: &Prices) -> Vec<Priced> {
    if !e.calls.is_empty() {
        let cost = |c: &ModelCall| if c.free || c.cost > 0.0 { c.cost } else { prices.cost(&c.model, &c.usage) };
        return e.calls.iter().map(|c| Priced { model: c.model.clone(), usage: c.usage, cost: cost(c), calls: 1, free: c.free }).collect();
    }
    match (&e.model, e.tokens) {
        (Some(m), Some(t)) => {
            let usage = Usage::from(t);
            vec![Priced { model: m.clone(), usage, cost: prices.cost(m, &usage), calls: e.model_ms.len().max(1) as u64, free: false }]
        }
        (Some(m), None) if !e.model_ms.is_empty() => vec![Priced { model: m.clone(), usage: Usage::default(), cost: 0.0, calls: e.model_ms.len() as u64, free: false }],
        _ => Vec::new(),
    }
}

/// What an entry's model calls cost.
pub fn entry_cost(e: &Entry, prices: &Prices) -> f64 {
    priced(e, prices).iter().map(|c| c.cost).sum()
}

/// The local day, week (from Monday) and month that `at` falls in, each
/// as the second since 1970 it began.
pub fn starts(at: u64) -> (u64, u64, u64) {
    let tm = local(at);
    let mut first = tm;
    first.tm_mday = 1;
    (midnight(tm, 0), midnight(tm, -((tm.tm_wday + 6) % 7)), midnight(first, 0))
}

fn local(at: u64) -> libc::tm {
    let t = at as libc::time_t;
    // SAFETY: localtime_r writes only the tm it is given, and a tm of
    // zeros is a valid one.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

/// The local midnight that starts `tm`'s day, `days` later.
fn midnight(mut tm: libc::tm, days: i32) -> u64 {
    tm.tm_mday += days;
    (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (0, 0, 0, -1);
    // SAFETY: mktime reads and normalizes only the tm it is given.
    unsafe { libc::mktime(&mut tm) }.max(0) as u64
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// `at`'s local date: 2026-12-29.
pub fn date(at: u64) -> String {
    let tm = local(at);
    format!("{}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
}

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// `at`'s local day of the week.
pub fn weekday(at: u64) -> &'static str {
    DAYS[local(at).tm_wday.clamp(0, 6) as usize]
}

/// `at`'s local time: 16:05.
pub fn clock(at: u64) -> String {
    let tm = local(at);
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

/// What a model is told of `at`, for “Friday” and “last week”.
pub fn for_a_model(at: u64) -> String {
    format!("It is {} {}, {}.", weekday(at), long_date(at), clock(at))
}

/// `at`'s local date for a sentence: 29 December 2026.
fn long_date(at: u64) -> String {
    let tm = local(at);
    format!("{} {} {}", tm.tm_mday, MONTHS[tm.tm_mon.clamp(0, 11) as usize], tm.tm_year + 1900)
}

/// What `mike cost` adds up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Today,
    Week,
    Month,
    All,
}

/// How `mike cost` splits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Model,
    Path,
    Day,
}

/// `mike cost [today|week|month|all] [--by model|path|day]`: the spending
/// in the person's journal, today and by model unless the words say.
pub fn command(words: &[String], settings: &Settings) -> Result<String, String> {
    let (mut period, mut by) = (Period::Today, By::Model);
    let mut words = words.iter().map(String::as_str);
    while let Some(w) = words.next() {
        match w {
            "today" => period = Period::Today,
            "week" => period = Period::Week,
            "month" => period = Period::Month,
            "all" => period = Period::All,
            "--by" => {
                by = match words.next() {
                    Some("model") => By::Model,
                    Some("path") => By::Path,
                    Some("day") => By::Day,
                    other => return Err(format!("--by takes model, path or day, not {}", other.unwrap_or("nothing"))),
                }
            }
            other => return Err(format!("{other}? It's mike cost [today|week|month|all] [--by model|path|day]")),
        }
    }
    report(&crate::journal::path(), settings, period, by, crate::journal::now())
}

/// A row of `mike cost`'s table.
#[derive(Default)]
struct Row {
    commands: u64,
    calls: u64,
    usage: Usage,
    cost: f64,
}

impl Row {
    fn add(&mut self, c: &Priced) {
        self.calls += c.calls;
        self.usage.input += c.usage.input;
        self.usage.output += c.usage.output;
        self.usage.cache_read += c.usage.cache_read;
        self.usage.cache_write += c.usage.cache_write;
        self.usage.web_searches += c.usage.web_searches;
        self.cost += c.cost;
    }

    fn cells(&self, name: &str) -> Vec<String> {
        let u = &self.usage;
        let mut cells = vec![name.to_owned(), self.commands.to_string(), self.calls.to_string()];
        cells.extend([u.input, u.output, u.cache_read, u.cache_write, u.web_searches].map(thousands));
        cells.push(format!("${:.4}", self.cost));
        cells
    }
}

/// The spending in `file` over `period`, split `by`, at `now`, with the
/// budgets below it.
pub fn report(file: &Path, settings: &Settings, period: Period, by: By, now: u64) -> Result<String, String> {
    let text = match std::fs::read(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let (day, week, month) = starts(now);
    let from = match period {
        Period::Today => day,
        Period::Week => week,
        Period::Month => month,
        Period::All => 0,
    };
    let prices = &settings.prices;
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut all = Row::default();
    let (mut today, mut this_month, mut unreadable, mut first) = (0.0, 0.0, 0, None::<u64>);
    let mut unpriced = BTreeSet::new();
    for line in text.split(|b| *b == b'\n').filter(|l| !l.trim_ascii().is_empty()) {
        let Ok(e) = serde_json::from_slice::<Entry>(line) else {
            unreadable += 1;
            continue;
        };
        let calls = priced(&e, prices);
        let cost: f64 = calls.iter().map(|c| c.cost).sum();
        if e.at >= day {
            today += cost;
        }
        if e.at >= month {
            this_month += cost;
        }
        if e.at < from {
            continue;
        }
        first = Some(first.map_or(e.at, |f| f.min(e.at)));
        // (A voice has a price of its own: src/voices.rs.)
        unpriced.extend(calls.iter().filter(|c| !c.free && e.kind != Kind::Spoken && !prices.knows(&c.model)).map(|c| c.model.clone()));
        let keys: Vec<String> = match by {
            By::Model if calls.is_empty() => vec!["(no model)".into()],
            By::Model => calls.iter().map(|c| c.model.clone()).collect::<BTreeSet<_>>().into_iter().collect(),
            By::Path if e.path.is_empty() => vec![format!("({})", if e.kind == Kind::Job { "job" } else { "none" })],
            By::Path => vec![e.path.clone()],
            By::Day => vec![date(e.at)],
        };
        // The screen sent ahead is no command, only what it cost.
        let commands = u64::from(!matches!(e.kind, Kind::Ahead | Kind::Tried | Kind::Spoken));
        for k in &keys {
            rows.entry(k.clone()).or_default().commands += commands;
        }
        all.commands += commands;
        for c in &calls {
            let key = if by == By::Model { &c.model } else { &keys[0] };
            rows.entry(key.clone()).or_default().add(c);
            all.add(c);
        }
    }

    let mut out = String::new();
    let what = match period {
        Period::Today => format!("today, {}", long_date(now)),
        Period::Week => format!("this week, from Monday {}", long_date(week)),
        Period::Month => format!("this month, {}", long_date(month).split_once(' ').map_or(String::new(), |(_, m)| m.to_owned())),
        Period::All => first.map_or("in all".into(), |f| format!("in all, since {}", long_date(f))),
    };
    let split = match by {
        By::Model => "model",
        By::Path => "path",
        By::Day => "day",
    };
    let _ = writeln!(out, "Mike's spending {what}, by {split}\n");
    if all.commands + all.calls == 0 {
        let _ = writeln!(out, "Nothing in the journal for this time.");
    } else {
        let mut table: Vec<(&String, &Row)> = rows.iter().collect();
        if by != By::Day {
            table.sort_by(|a, b| b.1.cost.total_cmp(&a.1.cost).then(b.1.commands.cmp(&a.1.commands)));
        }
        let mut cells: Vec<Vec<String>> = table.iter().map(|(k, r)| r.cells(k)).collect();
        if rows.len() > 1 {
            cells.push(all.cells("All"));
        }
        let head = [["Model", "Path", "Day"][by as usize], "Commands", "Model calls", "Input", "Output", "Cache read", "Cache write", "Searches", "Cost"];
        out += &grid(&head, &cells);
    }
    let budget = &settings.budget;
    let share = |spent: f64, cap: f64| if cap > 0.0 { format!("{:.0}%", (spent / cap * 100.0).floor()) } else { "all".into() };
    let _ =
        writeln!(out, "\nBudgets: today ${today:.2} of ${:.2} ({}), this month ${this_month:.2} of ${:.2} ({}).", budget.day, share(today, budget.day), budget.month, share(this_month, budget.month));
    let said = check(budget, &Spent { day: today, month: this_month, job: None });
    if said != Check::Fine {
        let _ = writeln!(out, "{said}");
    }
    for m in &unpriced {
        let _ = writeln!(out, "The settings have no price for {m}, so it is counted at {}'s.", prices.of(m).0);
    }
    if unreadable > 0 {
        let _ = writeln!(out, "{unreadable} line{} of the journal couldn't be read.", if unreadable == 1 { "" } else { "s" });
    }
    let _ = writeln!(out, "From {}.", file.display());
    Ok(out)
}

fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A table as Markdown writes it, its columns lined up: the first to the
/// left, the numbers to the right.
fn grid(head: &[&str], rows: &[Vec<String>]) -> String {
    let width = |i: usize| rows.iter().map(|r| r[i].chars().count()).chain([head[i].chars().count(), 3]).max().unwrap_or(3);
    let widths: Vec<usize> = (0..head.len()).map(width).collect();
    let line = |cells: Vec<String>| format!("| {} |\n", cells.join(" | "));
    let cell = |i: usize, s: &str| if i == 0 { format!("{s:<w$}", w = widths[i]) } else { format!("{s:>w$}", w = widths[i]) };
    let mut out = line(head.iter().enumerate().map(|(i, h)| cell(i, h)).collect());
    out += &line(widths.iter().enumerate().map(|(i, w)| if i == 0 { format!(":{}", "-".repeat(w - 1)) } else { format!("{}:", "-".repeat(w - 1)) }).collect());
    for r in rows {
        out += &line(r.iter().enumerate().map(|(i, s)| cell(i, s)).collect());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::Journal;
    use crate::journal::tests::Scratch;

    /// A command that cost `dollars`, at `at`.
    fn spend(journal: &Journal, at: u64, dollars: f64) {
        let call = ModelCall { model: "claude-sonnet-5-6".into(), ms: 900, usage: Usage { input: 1000, ..Usage::default() }, cost: dollars, ..ModelCall::default() };
        journal.add(Entry { at, said: "find a quote".into(), path: "model".into(), calls: vec![call], ..Entry::default() }).unwrap();
    }

    /// With $2 a day, $1.59 spent is fine, $1.60 is a warning and $2.00
    /// refuses the next call. Yesterday's spending counts for the month
    /// alone, a job is held to its own budget, and the ledger sees each
    /// line as it is added.
    #[test]
    fn a_budget_refuses_at_100_percent() {
        let scratch = Scratch::new("budget");
        let journal = Journal { file: scratch.0.join("commands.jsonl"), log_contents: false, secrets: Vec::new() };
        // 29 December 2026 at noon UTC: the 29th in any time zone near it.
        let now = 1_798_545_600;
        let (day, _, month) = starts(now);
        assert!(day > month && day <= now && now - day < 86_400);
        let budget = Budget { day: 2.0, month: 20.0, job: 0.5 };
        let mut ledger = Ledger::new(journal.file.clone(), Prices::default());
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        spend(&journal, day - 60, 10.0);
        spend(&journal, day + 60, 1.59);
        let spent = ledger.spent(now);
        assert!(close(spent.day, 1.59) && close(spent.month, 11.59), "{spent:?}");
        assert_eq!(check(&budget, &spent), Check::Fine);
        spend(&journal, day + 120, 0.01);
        assert!(matches!(check(&budget, &ledger.spent(now)), Check::Warn(Over { budget: Which::Day, .. })));
        spend(&journal, day + 180, 0.40);
        let refused = check(&budget, &ledger.spent(now));
        assert!(matches!(refused, Check::Refuse(Over { budget: Which::Day, .. })), "{refused:?}");
        assert!(refused.to_string().contains("asks no model until tomorrow"), "{refused}");
        // Tomorrow the day starts again; the month remembers.
        let tomorrow = ledger.spent(now + 86_400);
        assert!(close(tomorrow.day, 0.0) && close(tomorrow.month, 12.0), "{tomorrow:?}");
        assert_eq!(check(&budget, &tomorrow), Check::Fine);
        let job = |dollars| check(&Budget { day: 100.0, month: 100.0, ..budget }, &Spent { job: Some(dollars), ..Spent::default() });
        assert_eq!(job(0.39), Check::Fine);
        assert!(matches!(job(0.40), Check::Warn(Over { budget: Which::Job, .. })));
        assert!(matches!(job(0.50), Check::Refuse(Over { budget: Which::Job, .. })));
    }

    /// Each provider's own commands of this week, also those from before the
    /// journal said who was asked; and how many cost nothing today.
    #[test]
    fn a_week_with_each_provider() {
        let scratch = Scratch::new("week");
        let journal = Journal { file: scratch.0.join("commands.jsonl"), log_contents: false, secrets: Vec::new() };
        let now = 1_798_545_600;
        let (day, week, _) = starts(now);
        let add = |at: u64, kind: Kind, who: Option<&str>, model: &str, cost: f64, free: bool, first: u64| {
            let calls = if model.is_empty() { Vec::new() } else { vec![ModelCall { model: model.into(), cost, free, ..ModelCall::default() }] };
            let ms = crate::journal::Timings { to_first_action: first, ..Default::default() };
            journal.add(Entry { at, kind, who: who.map(str::to_owned), calls, ms, ..Entry::default() }).unwrap();
        };
        add(week - 60, Kind::Command, Some("claude"), "claude-haiku-5-5", 1.0, false, 9000);
        add(day + 1, Kind::Command, None, "claude-haiku-5-5", 0.01, false, 700);
        add(day + 2, Kind::Command, Some("claude"), "claude-haiku-5-5", 0.01, false, 900);
        add(day + 3, Kind::Command, Some("claude"), "claude-haiku-5-5", 0.01, false, 0);
        add(day + 4, Kind::Command, Some("claude"), "claude-haiku-5-5", 0.01, false, 2000);
        // Sent ahead it is no command, but it costs; a job and a try are neither.
        add(day + 5, Kind::Ahead, None, "claude-haiku-5-5", 0.02, false, 0);
        add(day + 6, Kind::Job, Some("claude"), "claude-sonnet-5-6", 0.5, false, 0);
        add(day + 7, Kind::Tried, Some("openai"), "gpt-6.1-terra", 0.1, false, 0);
        add(day + 8, Kind::Command, None, "gpt-6.1-terra", 0.0, true, 0);
        add(day + 9, Kind::Command, None, "", 0.0, false, 300);
        let weeks = week_of(&journal.file, now);
        assert_eq!(weeks.keys().collect::<Vec<_>>(), ["claude", "olo"]);
        let claude = &weeks["claude"];
        assert!(claude.commands == 4 && claude.ms == Some(900) && (claude.dollars - 0.06).abs() < 1e-9, "{claude:?}");
        assert_eq!(weeks["olo"], Week { commands: 1, dollars: 0.0, ms: None });
        let mut ledger = Ledger::new(journal.file.clone(), Prices::default());
        ledger.spent(now);
        assert_eq!((ledger.asked(), { ledger.spent(now + 86_400); ledger.asked() }), (1, 0));
    }

    fn week_of(file: &Path, now: u64) -> BTreeMap<String, Week> {
        week(file, &Prices::default(), now)
    }
}
