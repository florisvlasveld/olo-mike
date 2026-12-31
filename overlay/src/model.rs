//! What the overlay shows, as Mike's lines leave it. The model is told
//! each line with the time it came and the connection it came on, and
//! what has had its time goes when it's asked to [`Model::expire`]: no
//! clock of its own, so a test gives it the times it likes.
//!
//! Each connection is a Mike of its own (`mike listen`, and a `mike say`
//! beside it): its jobs, suggestions and question are its own (their ids are
//! its), its buttons answer it, and they go when it goes.

use olo_kit::tr;
use std::time::{Duration, Instant};

use crate::protocol::{self, JobState, Line, Microphone, Standing, State};

/// How long a done line shows before it fades.
pub const DONE_FOR: Duration = Duration::from_secs(3);
/// How long a failed one shows: its words take longer to read.
pub const FAILED_FOR: Duration = Duration::from_secs(5);
/// How long the budget's warning shows.
pub const BUDGET_FOR: Duration = Duration::from_secs(6);
/// How long a fade takes, after the time shown.
pub const FADE: Duration = Duration::from_millis(250);
/// How long Mike's outline stays round where it acts.
pub const HIGHLIGHT_FOR: Duration = Duration::from_millis(600);
/// The most jobs shown, each a line; more are counted under them.
pub const JOBS_SHOWN: usize = 3;

/// An answer shows long enough to be read: five seconds and a little
/// more for every letter, twenty at most.
pub fn reading_time(text: &str) -> Duration {
    (Duration::from_secs(5) + Duration::from_millis(60) * text.chars().count() as u32).min(Duration::from_secs(20))
}

/// How faded a thing shown until `until` is at `now`: 1 while it shows,
/// down to 0 over [`FADE`].
pub fn alpha(until: Option<Instant>, now: Instant) -> f32 {
    match until {
        Some(until) if now > until => 1.0 - (now - until).as_secs_f32() / FADE.as_secs_f32(),
        _ => 1.0,
    }
    .clamp(0.0, 1.0)
}

/// `text` in one line, whatever a reply has: its marks would show as they
/// are, and a line break has no letter to show for it.
pub fn one_line(text: &str) -> String {
    crate::markdown::plain(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The status line: what Mike does now.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// The connection that said it.
    pub owner: u64,
    pub state: State,
    /// The words heard, what it does, or what came of it.
    pub text: String,
    /// Shown until then, then faded (done and failed).
    pub until: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub owner: u64,
    pub id: u64,
    pub title: String,
    pub plan: Vec<String>,
    pub done: usize,
    pub now: String,
    /// Seconds run as of `at`.
    pub seconds: u64,
    pub at: Instant,
    pub cost: f64,
    pub state: JobState,
    /// The person pressed Stop: it says so until Mike ends it.
    pub stopping: bool,
}

impl Job {
    /// Whether its clock goes on.
    pub fn running(&self) -> bool {
        !matches!(self.state, JobState::Paused | JobState::Ended)
    }

    /// How long it has run at `now`.
    pub fn seconds_at(&self, now: Instant) -> u64 {
        if self.running() { self.seconds + now.saturating_duration_since(self.at).as_secs() } else { self.seconds }
    }

    /// The line that says what it does now, or what it waits for.
    pub fn line(&self) -> String {
        match (self.stopping, self.state, self.now.trim()) {
            (true, ..) => tr!("Stopping…").into(),
            (_, JobState::Paused, _) => tr!("Paused").into(),
            (_, JobState::Asking, _) => tr!("Waiting for your answer").into(),
            (.., "") => tr!("Starting…").into(),
            (.., now) => now.into(),
        }
    }

    /// The title, or what stands for one until Mike says it.
    pub fn name(&self) -> String {
        if self.title.trim().is_empty() { tr!("Job {}", self.id) } else { self.title.clone() }
    }
}

/// What the person chose on a suggestion, while Mike does it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
    Accept,
    Another,
    Reject,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub owner: u64,
    pub id: u64,
    pub job: Option<u64>,
    pub text: String,
    pub sources: Vec<protocol::Source>,
    pub note: Option<String>,
    /// Chosen and sent to Mike: its buttons wait for Mike's answer.
    pub chosen: Option<Chosen>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub sources: Vec<protocol::Source>,
    pub until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub spent: f64,
    pub day: f64,
    pub until: Instant,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub status: Option<Status>,
    /// A microphone that stays open, and the connection whose it is.
    pub microphone: Option<(u64, Microphone)>,
    /// In the order they came.
    pub jobs: Vec<Job>,
    pub suggestions: Vec<Suggestion>,
    pub answer: Option<Answer>,
    /// A question, and the connection that asked it.
    pub ask: Option<(u64, protocol::Ask)>,
    pub budget: Option<Budget>,
    /// Where Mike acts, and since when: the newest, until the overlay
    /// takes it to light it.
    pub highlight: Option<(protocol::Rect, Instant)>,
    /// What Mike points at, and the connection whose mark it is.
    pub mark: Option<(u64, protocol::Rect)>,
}

impl Model {
    /// Takes one of Mike's lines, from connection `owner`: each thing it
    /// names is replaced, the rest stays.
    pub fn apply(&mut self, line: Line, now: Instant, owner: u64) {
        if let Some(state) = line.state {
            let text = match state {
                State::Idle => None,
                State::Listening | State::Deciding => Some(line.words.clone().unwrap_or_default()),
                State::Acting => Some(line.doing.clone().unwrap_or_default()),
                State::Done | State::Failed => Some(line.said.clone().unwrap_or_default()),
            };
            let until = match state {
                State::Done => Some(now + DONE_FOR),
                State::Failed => Some(now + FAILED_FOR),
                _ => None,
            };
            self.status = text.map(|text| Status { owner, state, text: one_line(&text), until });
        } else if let Some(status) = &mut self.status {
            // (Only the words: the line it names goes on.)
            let text = match status.state {
                State::Listening | State::Deciding => line.words.clone(),
                State::Acting => line.doing.clone(),
                State::Done | State::Failed => line.said.clone(),
                State::Idle => None,
            };
            if let Some(text) = text {
                status.text = one_line(&text);
            }
        }
        if let Some(m) = line.microphone {
            match m {
                Some(m) => self.microphone = Some((owner, m)),
                // (Only the Mike that opened it shuts it.)
                None => self.microphone = self.microphone.take().filter(|(o, _)| *o != owner),
            }
        }
        if let Some(job) = line.job {
            self.job(job, now, owner);
        }
        if let Some(s) = line.suggestion {
            self.suggestion(s, owner);
        }
        if let Some(answer) = line.answer {
            self.answer = answer.map(|a| Answer { until: now + reading_time(&a.text), text: a.text, sources: a.sources });
        }
        if let Some(ask) = line.ask {
            match ask.filter(|a| a.state != Some(Standing::Gone)) {
                Some(a) => self.ask = Some((owner, a)),
                // (Only the Mike that asked takes its question away.)
                None => self.ask = self.ask.take().filter(|(o, _)| *o != owner),
            }
        }
        if let Some(rect) = line.highlight {
            self.highlight = Some((rect, now));
        }
        if let Some(mark) = line.mark {
            match mark {
                Some(rect) => self.mark = Some((owner, rect)),
                // (Only the Mike that points takes its mark away.)
                None => self.mark = self.mark.take().filter(|(o, _)| *o != owner),
            }
        }
        if let Some(budget) = line.budget {
            self.budget = budget.map(|b| Budget { spent: b.spent_today, day: b.day, until: now + BUDGET_FOR });
        }
    }

    fn job(&mut self, j: protocol::Job, now: Instant, owner: u64) {
        let at = self.jobs.iter().position(|k| k.owner == owner && k.id == j.id);
        if j.state == Some(JobState::Ended) {
            if let Some(at) = at {
                self.jobs.remove(at);
            }
            return;
        }
        let job = match at {
            Some(at) => &mut self.jobs[at],
            None => {
                self.jobs.push(Job { owner, id: j.id, title: String::new(), plan: Vec::new(), done: 0, now: String::new(), seconds: 0, at: now, cost: 0.0, state: JobState::Running, stopping: false });
                self.jobs.last_mut().expect("just pushed")
            }
        };
        // (Its clock as it stood, before a new state stops or starts it.)
        let (seconds, was) = (job.seconds_at(now), job.running());
        if let Some(title) = j.title {
            job.title = title;
        }
        if let Some(plan) = j.plan {
            job.plan = plan;
        }
        if let Some(done) = j.done {
            job.done = done;
        }
        if let Some(said) = j.now {
            job.now = said;
        }
        if let Some(cost) = j.cost {
            job.cost = cost;
        }
        if let Some(state) = j.state {
            job.state = state;
        }
        match j.seconds {
            Some(s) => (job.seconds, job.at) = (s, now),
            None if was != job.running() => (job.seconds, job.at) = (seconds, now),
            None => {}
        }
    }

    fn suggestion(&mut self, s: protocol::Suggestion, owner: u64) {
        let at = self.suggestions.iter().position(|k| k.owner == owner && k.id == s.id);
        if s.state == Some(Standing::Gone) {
            if let Some(at) = at {
                self.suggestions.remove(at);
            }
            return;
        }
        let shown = match at {
            Some(at) => &mut self.suggestions[at],
            None => {
                self.suggestions.push(Suggestion { owner, id: s.id, job: None, text: String::new(), sources: Vec::new(), note: None, chosen: None });
                self.suggestions.last_mut().expect("just pushed")
            }
        };
        // (Anything Mike says of it again answers what was chosen: another
        // text, the same one put back.)
        shown.chosen = None;
        if s.job.is_some() {
            shown.job = s.job;
        }
        if let Some(text) = s.text {
            // (Another text comes with what's said of it: its own sources
            // and note, or none.)
            shown.text = text;
            shown.sources = s.sources.unwrap_or_default();
            shown.note = s.note;
        } else {
            if let Some(sources) = s.sources {
                shown.sources = sources;
            }
            if s.note.is_some() {
                shown.note = s.note;
            }
        }
    }

    /// The person chose on suggestion `id` of connection `owner`.
    pub fn choose(&mut self, owner: u64, id: u64, chosen: Chosen) {
        if let Some(s) = self.suggestions.iter_mut().find(|s| s.owner == owner && s.id == id) {
            s.chosen = Some(chosen);
        }
    }

    /// The person pressed Stop on job `id` of connection `owner`.
    pub fn stop(&mut self, owner: u64, id: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.owner == owner && j.id == id) {
            j.stopping = true;
        }
    }

    /// Connection `owner` went: what only it could answer goes (its jobs,
    /// suggestions and question, its mark, its status line unless it fades by
    /// itself).
    pub fn disconnected(&mut self, owner: u64) {
        self.status = self.status.take().filter(|s| s.owner != owner || s.until.is_some());
        self.microphone = self.microphone.take().filter(|(o, _)| *o != owner);
        self.mark = self.mark.take().filter(|(o, _)| *o != owner);
        self.jobs.retain(|j| j.owner != owner);
        self.suggestions.retain(|s| s.owner != owner);
        self.ask = self.ask.take().filter(|(o, _)| *o != owner);
    }

    /// Takes away what has had its time, its fade over.
    pub fn expire(&mut self, now: Instant) {
        let gone = |until: Option<Instant>| until.is_some_and(|u| now >= u + FADE);
        self.status = self.status.take().filter(|s| !gone(s.until));
        self.answer = self.answer.take().filter(|a| !gone(Some(a.until)));
        self.budget = self.budget.take().filter(|b| !gone(Some(b.until)));
    }

    /// The next moment after `now` that what's shown changes by itself: a
    /// fade starts, or ends and its line goes.
    pub fn next_change(&self, now: Instant) -> Option<Instant> {
        let fades = [self.status.as_ref().and_then(|s| s.until), self.answer.as_ref().map(|a| a.until), self.budget.as_ref().map(|b| b.until)];
        fades.into_iter().flatten().flat_map(|u| [u, u + FADE]).filter(|t| *t > now).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(json: &str) -> Line {
        serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"))
    }

    /// Every line docs/DESIGN.md gives, in turn: what each leaves shown.
    #[test]
    fn the_designs_lines_show_what_they_say() {
        let t = Instant::now();
        let mut m = Model::default();
        m.apply(line(r#"{"state": "listening", "words": "find a quote by"}"#), t, 1);
        assert_eq!(m.status.as_ref().map(|s| (s.state, s.text.as_str())), Some((State::Listening, "find a quote by")));
        m.apply(line(r#"{"state": "deciding", "words": "find a quote by Ursula Le Guin"}"#), t, 1);
        assert_eq!(m.status.as_ref().map(|s| s.text.as_str()), Some("find a quote by Ursula Le Guin"));
        m.apply(line(r#"{"state": "acting", "doing": "Click Send in Mailroom"}"#), t, 1);
        assert_eq!(m.status.as_ref().map(|s| (s.state, s.text.as_str())), Some((State::Acting, "Click Send in Mailroom")));
        m.apply(line(r#"{"job": {"id": 3, "title": "A quote by Le Guin", "plan": ["Search", "Check the source"], "done": 1, "now": "Reading goodreads.com", "seconds": 4, "cost": 0.012, "state": "running"}}"#), t, 1);
        let job = &m.jobs[0];
        assert_eq!(
            (job.id, job.title.as_str(), job.plan.len(), job.done, job.now.as_str(), job.seconds_at(t + Duration::from_secs(2)), job.cost),
            (3, "A quote by Le Guin", 2, 1, "Reading goodreads.com", 6, 0.012)
        );
        m.apply(line(r#"{"suggestion": {"id": 7, "job": 3, "text": "…", "sources": [{"title": "Goodreads", "url": "https://www.goodreads.com/q/1"}], "note": null}}"#), t, 1);
        assert_eq!((m.suggestions[0].id, m.suggestions[0].job, m.suggestions[0].sources.len()), (7, Some(3), 1));
        m.apply(line(r#"{"answer": {"text": "Last week: 1,204 installations.", "sources": []}}"#), t, 1);
        m.apply(line(r#"{"ask": {"id": 9, "question": "Which of the two mails?"}}"#), t, 1);
        m.apply(line(r#"{"highlight": {"x": 120, "y": 340, "w": 200, "h": 28}}"#), t, 1);
        m.apply(line(r#"{"budget": {"spent_today": 0.82, "day": 1.0}}"#), t, 1);
        assert!(m.answer.is_some() && m.ask.as_ref().is_some_and(|(_, a)| a.id == 9) && m.highlight.is_some_and(|(r, _)| r.w == 200.0));
        assert!(m.budget.as_ref().is_some_and(|b| (b.spent, b.day) == (0.82, 1.0)));
        m.apply(line(r#"{"suggestion": {"id": 7, "state": "gone"}}"#), t, 1);
        m.apply(line(r#"{"job": {"id": 3, "state": "ended"}}"#), t, 1);
        m.apply(line(r#"{"state": "done", "said": "Saved notes.md"}"#), t, 1);
        assert!(m.suggestions.is_empty() && m.jobs.is_empty());
        m.apply(line(r#"{"state": "idle"}"#), t, 1);
        assert!(m.status.is_none());
    }

    /// An open microphone shows until its own Mike shuts it or goes, and a
    /// word for it that this overlay doesn't know still shows it as open.
    #[test]
    fn an_open_microphone_shows_until_its_mike_shuts_it() {
        let t = Instant::now();
        let mut m = Model::default();
        m.apply(line(r#"{"microphone": "waiting"}"#), t, 1);
        assert_eq!(m.microphone, Some((1, Microphone::Waiting)));
        m.apply(line(r#"{"state": "idle"}"#), t, 1);
        m.apply(line(r#"{"microphone": null}"#), t, 2);
        m.disconnected(2);
        assert_eq!(m.microphone, Some((1, Microphone::Waiting)));
        m.apply(line(r#"{"microphone": "dictating"}"#), t, 1);
        assert_eq!(m.microphone, Some((1, Microphone::Open)));
        m.apply(line(r#"{"microphone": null}"#), t, 1);
        assert_eq!(m.microphone, None);
        m.apply(line(r#"{"microphone": "open"}"#), t, 1);
        m.disconnected(1);
        assert_eq!(m.microphone, None);
    }

    /// A mark stays through what Mike does and says next, until its own Mike
    /// moves it, takes it away or goes.
    #[test]
    fn a_mark_stays_until_its_mike_takes_it_away() {
        let t = Instant::now();
        let mut m = Model::default();
        let at = |m: &Model| m.mark.map(|(_, r)| r.y);
        m.apply(line(r#"{"mark": {"x": 219, "y": 35, "w": 35, "h": 24}}"#), t, 1);
        m.apply(line(r#"{"state": "done", "said": "Save is in the File menu."}"#), t, 1);
        m.expire(t + DONE_FOR + FADE);
        assert_eq!(at(&m), Some(35.0));
        m.apply(line(r#"{"mark": {"x": 219, "y": 120, "w": 180, "h": 20}}"#), t, 1);
        m.apply(line(r#"{"mark": null}"#), t, 2);
        m.disconnected(2);
        assert_eq!(at(&m), Some(120.0));
        m.apply(line(r#"{"mark": null}"#), t, 1);
        assert_eq!(at(&m), None);
        m.apply(line(r#"{"mark": {"x": 0, "y": 0, "w": 1, "h": 1}}"#), t, 1);
        m.disconnected(1);
        assert_eq!(at(&m), None);
    }

    /// A job's line keeps what a later line leaves out, its clock counts
    /// on by itself while it runs and stands still while it's paused.
    #[test]
    fn the_status_is_one_line() {
        let mut m = Model::default();
        m.apply(line(r#"{"state": "done", "said": "These two:\n\n1. One\n2. Two"}"#), Instant::now(), 1);
        assert_eq!(m.status.unwrap().text, "These two: 1. One 2. Two");
    }

    #[test]
    fn a_job_keeps_what_isnt_said_again_and_counts_its_own_seconds() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut m = Model::default();
        m.apply(line(r#"{"job": {"id": 1, "title": "Sort the invoices", "seconds": 10}}"#), t, 1);
        m.apply(line(r#"{"job": {"id": 1, "now": "Opening Invoices"}}"#), s(3), 1);
        assert_eq!((m.jobs[0].title.as_str(), m.jobs[0].now.as_str(), m.jobs[0].seconds_at(s(5))), ("Sort the invoices", "Opening Invoices", 15));
        m.apply(line(r#"{"job": {"id": 1, "state": "paused"}}"#), s(6), 1);
        assert_eq!(m.jobs[0].seconds_at(s(60)), 16);
        m.apply(line(r#"{"job": {"id": 1, "state": "running"}}"#), s(60), 1);
        assert_eq!(m.jobs[0].seconds_at(s(62)), 18);
        // (A state it doesn't know is shown running, not dropped.)
        m.apply(line(r#"{"job": {"id": 1, "state": "thinking"}}"#), s(62), 1);
        assert_eq!(m.jobs.len(), 1);
        assert!(m.jobs[0].running());
    }

    /// Done and failed fade by themselves; a Mike going leaves them to,
    /// and takes away its jobs, suggestions and question, whose buttons
    /// nothing would answer, but not another Mike's.
    #[test]
    fn what_fades_goes_by_itself_and_a_mike_going_leaves_nothing_waiting() {
        let t = Instant::now();
        let mut m = Model::default();
        m.apply(line(r#"{"state": "done", "said": "Saved notes.md"}"#), t, 1);
        m.apply(line(r#"{"job": {"id": 2, "title": "Find it"}}"#), t, 1);
        m.apply(line(r#"{"suggestion": {"id": 4, "text": "A quote"}}"#), t, 1);
        m.apply(line(r#"{"ask": {"id": 5, "question": "Which one?"}}"#), t, 1);
        m.apply(line(r#"{"answer": {"text": "Yes."}}"#), t, 1);
        // (Another Mike's job, with the same id, and its own question gone.)
        m.apply(line(r#"{"job": {"id": 2, "title": "Sort the invoices"}}"#), t, 2);
        m.apply(line(r#"{"ask": null}"#), t, 2);
        assert!(m.ask.is_some());
        m.disconnected(1);
        assert!(m.suggestions.is_empty() && m.ask.is_none());
        assert_eq!(m.jobs.iter().map(|j| (j.owner, j.title.as_str())).collect::<Vec<_>>(), [(2, "Sort the invoices")]);
        assert!(m.status.is_some() && m.answer.is_some());
        assert_eq!((m.next_change(t), m.next_change(t + DONE_FOR)), (Some(t + DONE_FOR), Some(t + DONE_FOR + FADE)));
        assert!((alpha(m.status.as_ref().unwrap().until, t + DONE_FOR + FADE / 2) - 0.5).abs() < 0.01);
        m.expire(t + DONE_FOR);
        assert!(m.status.is_some());
        m.expire(t + DONE_FOR + FADE);
        assert!(m.status.is_none() && m.answer.is_some());
        m.expire(t + reading_time("Yes.") + FADE);
        assert!(m.status.is_none() && m.answer.is_none() && m.next_change(t + reading_time("Yes.") + FADE).is_none());
    }

    /// A suggestion chosen waits for Mike; anything Mike says of it again
    /// (another text) makes it a choice again, and another text takes the
    /// first one's sources and note with it.
    #[test]
    fn a_chosen_suggestion_waits_for_mike() {
        let t = Instant::now();
        let mut m = Model::default();
        m.apply(line(r#"{"suggestion": {"id": 7, "text": "One", "sources": [{"title": "Goodreads", "url": "https://www.goodreads.com/q/1"}], "note": "From Claude's memory, not checked"}}"#), t, 1);
        m.choose(1, 7, Chosen::Another);
        assert_eq!(m.suggestions[0].chosen, Some(Chosen::Another));
        m.apply(line(r#"{"suggestion": {"id": 7, "text": "Two"}}"#), t, 1);
        let s = &m.suggestions[0];
        assert_eq!((s.chosen, s.text.as_str(), s.sources.len(), s.note.as_deref()), (None, "Two", 0, None));
        m.apply(line(r#"{"suggestion": {"id": 7, "note": "Checked on two sites"}}"#), t, 1);
        assert_eq!((m.suggestions[0].text.as_str(), m.suggestions[0].note.as_deref()), ("Two", Some("Checked on two sites")));
    }
}
