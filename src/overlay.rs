//! Mike's overlay: what Mike hears and does, shown at the top of the
//! screen it acts on, and the person's clicks on its buttons
//! (docs/DESIGN.md, "Telling the person" and "Overlay protocol").
//!
//! The overlay is `mike-overlay`, a program of its own built with Olo's
//! kit (`overlay/`, `tools/build`). [`Overlay::start`] runs it on
//! the screen (`olo-screen run`) unless one already listens there, and
//! talks to it over `$XDG_RUNTIME_DIR/mike/overlay-SCREEN.sock`. All of
//! that happens on a thread of the overlay's own: [`Overlay::send`] only
//! queues a line, so an overlay that is slow, missing or gone never holds
//! Mike up, and Mike goes on without one.
//!
//! The protocol is the overlay's own file (`overlay/src/protocol.rs`),
//! included here, so both ends read and write the same lines.

use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    os::{fd::AsRawFd as _, unix::net::UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[path = "../overlay/src/protocol.rs"]
#[allow(dead_code)]
mod protocol;

pub use protocol::{Answer, Budget, Event, Job, JobState, Microphone, Rect, Source, Suggestion, socket_path};
use protocol::{Ask, Line, Standing, State};

/// What Mike tells the overlay. Each replaces what it names on the
/// overlay; the rest stays as it is.
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// Nothing to show: the status line goes (jobs and cards stay).
    Idle,
    /// The microphone is open; the words written down so far.
    Listening {
        words: String,
    },
    /// The words heard, while Mike decides what they mean.
    Deciding {
        words: String,
    },
    /// What Mike does now (“Click Send in Mailroom”).
    Acting {
        doing: String,
    },
    /// Whether the microphone stays open, and for what.
    Microphone(Option<Microphone>),
    /// What came of it; the line fades after a few seconds.
    Done {
        said: String,
    },
    /// What went wrong; the line fades after a few seconds.
    Failed {
        said: String,
    },
    /// A job's line: its `id` and what changed (what is `None` stays).
    Job(Job),
    /// Job `id` is over: its line goes.
    JobEnded(u64),
    /// A suggestion's card, with Put It In, Another One and No. Sent again
    /// with the same `id`, it replaces the card's text (another one), or
    /// answers a choice the person made on it.
    Suggestion(Suggestion),
    /// Suggestion `id`'s card goes.
    SuggestionGone(u64),
    /// A short answer, shown until it has had time to be read.
    Answer(Answer),
    AnswerGone,
    /// A question for the person; the next words they say answer it.
    Ask {
        id: u64,
        question: String,
        /// Yes or no answers it.
        yes_or_no: bool,
    },
    AskGone,
    /// Where Mike is about to click or type, in the screen's points: an
    /// outline round it for about 600 ms.
    Highlight(Rect),
    /// What Mike points at, in the screen's points: a mark round it until
    /// it moves (sent again) or goes (`None`).
    Mark(Option<Rect>),
    /// Today's spending against the day's budget (at 80% and more).
    Budget(Budget),
    BudgetGone,
}

impl Update {
    /// The protocol's line for it (without its line break).
    pub fn line(&self) -> String {
        let status = |state, words: Option<&str>, doing: Option<&str>, said: Option<&str>| Line {
            state: Some(state),
            words: words.map(str::to_owned),
            doing: doing.map(str::to_owned),
            said: said.map(str::to_owned),
            ..Line::default()
        };
        let line = match self {
            Update::Idle => status(State::Idle, None, None, None),
            Update::Listening { words } => status(State::Listening, Some(words), None, None),
            Update::Deciding { words } => status(State::Deciding, Some(words), None, None),
            Update::Acting { doing } => status(State::Acting, None, Some(doing), None),
            Update::Microphone(m) => Line { microphone: Some(*m), ..Line::default() },
            Update::Done { said } => status(State::Done, None, None, Some(said)),
            Update::Failed { said } => status(State::Failed, None, None, Some(said)),
            Update::Job(job) => Line { job: Some(job.clone()), ..Line::default() },
            Update::JobEnded(id) => Line { job: Some(Job { id: *id, state: Some(JobState::Ended), ..Job::default() }), ..Line::default() },
            Update::Suggestion(s) => Line { suggestion: Some(Suggestion { state: None, ..s.clone() }), ..Line::default() },
            Update::SuggestionGone(id) => Line { suggestion: Some(Suggestion { id: *id, state: Some(Standing::Gone), ..Suggestion::default() }), ..Line::default() },
            Update::Answer(a) => Line { answer: Some(Some(a.clone())), ..Line::default() },
            Update::AnswerGone => Line { answer: Some(None), ..Line::default() },
            Update::Ask { id, question, yes_or_no } => Line { ask: Some(Some(Ask { id: *id, question: question.clone(), yes_or_no: *yes_or_no, state: None })), ..Line::default() },
            Update::AskGone => Line { ask: Some(None), ..Line::default() },
            Update::Highlight(r) => Line { highlight: Some(*r), ..Line::default() },
            Update::Mark(r) => Line { mark: Some(*r), ..Line::default() },
            Update::Budget(b) => Line { budget: Some(Some(*b)), ..Line::default() },
            Update::BudgetGone => Line { budget: Some(None), ..Line::default() },
        };
        serde_json::to_string(&line).unwrap_or_default()
    }
}

/// The most lines kept while no overlay listens; older ones are dropped.
const WAITING: usize = 256;
/// How long `olo-screen run` may take, and the overlay to listen after it.
const STARTING: Duration = Duration::from_secs(5);
const LISTENING: Duration = Duration::from_secs(5);
/// How often a lost overlay is looked for again, and started again.
const RECONNECT: Duration = Duration::from_secs(1);
const RESTART: Duration = Duration::from_secs(60);

type Listeners = Arc<Mutex<Vec<mpsc::Sender<Event>>>>;

/// Mike's end of the overlay. Cloned handles share one connection. When
/// the last handle goes, the connection ends, and the overlay takes away
/// this Mike's jobs, suggestions, question and status line; what fades by
/// itself (a done line, an answer, the budget's warning) fades as it would.
#[derive(Clone)]
pub struct Overlay {
    lines: mpsc::Sender<String>,
    listeners: Listeners,
}

impl Overlay {
    /// The overlay on screen `screen` (an Agent Screen's name): connects to
    /// the one listening there, or runs `mike-overlay` on it first. Returns
    /// at once; starting goes on in the background. The program is
    /// `$MIKE_OVERLAY`, else `mike-overlay` beside Mike's own program
    /// (where `tools/build` puts it), else on the `PATH`.
    pub fn start(screen: &str) -> Overlay {
        Overlay::run(socket_path(screen), Some(screen.to_owned()))
    }

    /// An overlay listening at `path`, started by someone else: nothing
    /// is run.
    pub fn connect(path: impl Into<PathBuf>) -> Overlay {
        Overlay::run(path.into(), None)
    }

    /// No overlay: what is sent goes nowhere, and no button is pressed.
    pub fn none() -> Overlay {
        let (lines, _) = mpsc::channel();
        Overlay { lines, listeners: Listeners::default() }
    }

    fn run(path: PathBuf, screen: Option<String>) -> Overlay {
        let (lines, waiting) = mpsc::channel();
        let listeners = Listeners::default();
        let heard = listeners.clone();
        let spawned = thread::Builder::new().name("mike-overlay".into()).spawn(move || Link { path, screen, heard, stream: None, next_try: Instant::now(), started_at: None }.serve(waiting));
        if let Err(e) = spawned {
            eprintln!("mike: no overlay ({e})");
        }
        Overlay { lines, listeners }
    }

    /// Shows `update` on the overlay. Never waits.
    pub fn send(&self, update: Update) {
        let _ = self.lines.send(update.line());
    }

    /// The person's clicks on the overlay's buttons from now on: each
    /// receiver gets every one.
    pub fn events(&self) -> mpsc::Receiver<Event> {
        let (to, from) = mpsc::channel();
        if let Ok(mut all) = self.listeners.lock() {
            all.push(to);
        }
        from
    }
}

/// The connection, kept by the overlay's thread.
struct Link {
    path: PathBuf,
    /// The screen to start the overlay on (None: never start it).
    screen: Option<String>,
    heard: Listeners,
    stream: Option<UnixStream>,
    next_try: Instant,
    started_at: Option<Instant>,
}

impl Link {
    /// Sends Mike's lines as they come, connecting when it can, until
    /// every `Overlay` handle has gone.
    fn serve(mut self, lines: mpsc::Receiver<String>) {
        let mut waiting: VecDeque<String> = VecDeque::new();
        // (Up before Mike has anything to say.)
        self.reach();
        while let Ok(line) = lines.recv() {
            waiting.push_back(line);
            // (And whatever else came meanwhile, in one go.)
            waiting.extend(lines.try_iter());
            while waiting.len() > WAITING {
                waiting.pop_front();
            }
            if self.stream.is_none() && Instant::now() >= self.next_try {
                self.reach();
            }
            let Some(stream) = &mut self.stream else { continue };
            while let Some(line) = waiting.front() {
                if stream.write_all(format!("{line}\n").as_bytes()).is_err() {
                    // Gone: looked for again with the next line.
                    self.hang_up();
                    self.next_try = Instant::now() + RECONNECT;
                    break;
                }
                waiting.pop_front();
            }
        }
        // (Mike is done with it: the overlay takes away what this Mike
        // showed that waits for it.)
        self.hang_up();
    }

    /// Ends the connection, for the thread reading its clicks too (it has
    /// a handle of its own on the socket, which would keep it open).
    fn hang_up(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Connects to the overlay, starting it first if none listens (at
    /// most once a minute).
    fn reach(&mut self) {
        self.next_try = Instant::now() + RECONNECT;
        if let Ok(stream) = UnixStream::connect(&self.path) {
            // (One that Mike started stays when Mike ends, so it can be
            // of the version before an update.)
            let old = self.screen.as_ref().and_then(|_| listener(&stream)).filter(|pid| other_program(*pid));
            let Some(old) = old else {
                self.connected(stream);
                return;
            };
            drop(stream);
            end(old, &self.path);
        }
        let Some(screen) = self.screen.clone() else { return };
        if self.started_at.is_some_and(|at| at.elapsed() < RESTART) {
            return;
        }
        self.started_at = Some(Instant::now());
        if let Err(e) = start(&screen, &self.path) {
            eprintln!("mike: going on without the overlay on {screen}: {e}");
            return;
        }
        let deadline = Instant::now() + LISTENING;
        while Instant::now() < deadline {
            if let Ok(stream) = UnixStream::connect(&self.path) {
                self.connected(stream);
                return;
            }
            thread::sleep(Duration::from_millis(50));
        }
        eprintln!("mike: the overlay on {screen} didn't listen on {}", self.path.display());
    }

    /// Takes the overlay's clicks from `stream`, on a thread of their own.
    fn connected(&mut self, stream: UnixStream) {
        // (A write the overlay doesn't take in half a second is dropped
        // with the connection, never waited on.)
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        if let Ok(from) = stream.try_clone() {
            let heard = self.heard.clone();
            let _ = thread::Builder::new().name("mike-overlay-clicks".into()).spawn(move || {
                for line in BufReader::new(from).lines() {
                    let Ok(line) = line else { break };
                    let Ok(event) = serde_json::from_str::<Event>(&line) else { continue };
                    if let Ok(mut all) = heard.lock() {
                        all.retain(|to| to.send(event).is_ok());
                    }
                }
            });
        }
        self.stream = Some(stream);
    }
}

/// The process that listens at the other end of `stream`.
fn listener(stream: &UnixStream) -> Option<libc::pid_t> {
    let mut who = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `who` and `size` are ours, and as large as is said.
    let got = unsafe { libc::getsockopt(stream.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut who).cast(), &raw mut size) };
    (got == 0 && who.pid > 0).then_some(who.pid)
}

/// Whether process `pid` runs another file than the overlay Mike would
/// start: an older one that was replaced, or one from elsewhere.
fn other_program(pid: libc::pid_t) -> bool {
    let (Ok(runs), Some(program)) = (std::fs::read_link(format!("/proc/{pid}/exe")), program()) else { return false };
    std::fs::canonicalize(program).is_ok_and(|program| program != runs)
}

/// Ends the overlay `pid`, and waits until nothing listens at `path`.
fn end(pid: libc::pid_t, path: &Path) {
    // SAFETY: a signal to a process of the person's own.
    unsafe { libc::kill(pid, libc::SIGTERM) };
    let deadline = Instant::now() + LISTENING;
    while Instant::now() < deadline && UnixStream::connect(path).is_ok() {
        thread::sleep(Duration::from_millis(20));
    }
}

/// Runs `mike-overlay` on `screen`, listening at `path`.
fn start(screen: &str, path: &Path) -> Result<(), String> {
    let program = program().ok_or("no mike-overlay program (tools/build builds it)")?;
    let mut run = Command::new("olo-screen")
        .args(["run", screen, "--quick", "--"])
        .arg(&program)
        .args(["--screen", screen, "--socket"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("olo-screen: {e}"))?;
    let deadline = Instant::now() + STARTING;
    loop {
        match run.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                let mut said = String::new();
                if let Some(mut err) = run.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut err, &mut said);
                }
                return Err(format!("olo-screen run: {status}: {}", said.trim()));
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = run.kill();
                let _ = run.wait();
                return Err(format!("olo-screen run took more than {} s", STARTING.as_secs()));
            }
            Err(e) => return Err(format!("olo-screen run: {e}")),
        }
    }
}

/// Where `mike-overlay` is, as a whole path (`olo-screen run` starts it
/// in the screen's session, not in Mike's folder).
fn program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("MIKE_OVERLAY") {
        return std::path::absolute(named).ok();
    }
    let beside = std::env::current_exe().ok()?.with_file_name("mike-overlay");
    if beside.is_file() {
        return Some(beside);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join("mike-overlay")).find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// A folder of the test's own under /var/tmp (/tmp is in memory on
    /// this computer), removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = PathBuf::from("/var/tmp").join(format!("mike-test-{}-overlay-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Mike's updates are the lines docs/DESIGN.md gives, which the overlay
    /// reads: a field named differently would leave the overlay blank.
    #[test]
    fn updates_are_the_designs_lines() {
        let job = Job {
            id: 3,
            title: Some("A quote by Le Guin".into()),
            plan: Some(vec!["Search".into(), "Check the source".into()]),
            done: Some(1),
            now: Some("Reading goodreads.com".into()),
            seconds: Some(4),
            cost: Some(0.012),
            state: Some(JobState::Running),
        };
        let suggestion = Suggestion { id: 7, job: Some(3), text: Some("…".into()), sources: Some(vec![Source { title: "…".into(), url: "…".into() }]), note: None, state: None };
        let lines = [
            (Update::Idle, r#"{"state":"idle"}"#),
            (Update::Listening { words: "find a quote by".into() }, r#"{"state":"listening","words":"find a quote by"}"#),
            (Update::Microphone(Some(Microphone::Waiting)), r#"{"microphone":"waiting"}"#),
            (Update::Microphone(Some(Microphone::Open)), r#"{"microphone":"open"}"#),
            (Update::Microphone(None), r#"{"microphone":null}"#),
            (Update::Deciding { words: "find a quote by Ursula Le Guin".into() }, r#"{"state":"deciding","words":"find a quote by Ursula Le Guin"}"#),
            (Update::Acting { doing: "Click Send in Mailroom".into() }, r#"{"state":"acting","doing":"Click Send in Mailroom"}"#),
            (Update::Done { said: "Saved notes.md".into() }, r#"{"state":"done","said":"Saved notes.md"}"#),
            (Update::Failed { said: "Mailroom isn't open".into() }, r#"{"state":"failed","said":"Mailroom isn't open"}"#),
            (
                Update::Job(job),
                r#"{"job":{"id":3,"title":"A quote by Le Guin","plan":["Search","Check the source"],"done":1,"now":"Reading goodreads.com","seconds":4,"cost":0.012,"state":"running"}}"#,
            ),
            (Update::JobEnded(3), r#"{"job":{"id":3,"state":"ended"}}"#),
            (Update::Suggestion(suggestion), r#"{"suggestion":{"id":7,"job":3,"text":"…","sources":[{"title":"…","url":"…"}]}}"#),
            (Update::SuggestionGone(7), r#"{"suggestion":{"id":7,"state":"gone"}}"#),
            (Update::Answer(Answer { text: "Last week: 1,204 installations.".into(), sources: vec![] }), r#"{"answer":{"text":"Last week: 1,204 installations."}}"#),
            (Update::AnswerGone, r#"{"answer":null}"#),
            (Update::Ask { id: 9, question: "Which of the two mails?".into(), yes_or_no: false }, r#"{"ask":{"id":9,"question":"Which of the two mails?"}}"#),
            (Update::AskGone, r#"{"ask":null}"#),
            (Update::Highlight(Rect { x: 120.0, y: 340.0, w: 200.0, h: 28.0 }), r#"{"highlight":{"x":120.0,"y":340.0,"w":200.0,"h":28.0}}"#),
            (Update::Mark(Some(Rect { x: 219.0, y: 35.0, w: 35.0, h: 24.0 })), r#"{"mark":{"x":219.0,"y":35.0,"w":35.0,"h":24.0}}"#),
            (Update::Mark(None), r#"{"mark":null}"#),
            (Update::Budget(Budget { spent_today: 0.82, day: 1.0 }), r#"{"budget":{"spent_today":0.82,"day":1.0}}"#),
            (Update::BudgetGone, r#"{"budget":null}"#),
        ];
        for (update, line) in lines {
            assert_eq!(update.line(), line);
        }
    }

    /// An overlay listening: Mike's lines reach it in order, its clicks
    /// come back to every listener, and the connection ends when Mike lets
    /// the overlay go (else what it showed would wait there for ever).
    #[test]
    fn the_overlay_gets_mikes_lines_and_its_clicks_come_back() {
        let scratch = Scratch::new("clicks");
        let path = scratch.0.join("overlay.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let overlay = Overlay::connect(&path);
        let (first, second) = (overlay.events(), overlay.events());
        overlay.send(Update::Listening { words: "find a quote".into() });
        overlay.send(Update::SuggestionGone(7));
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut read = BufReader::new(stream.try_clone().unwrap());
        let mut got = Vec::new();
        for _ in 0..2 {
            let mut line = String::new();
            read.read_line(&mut line).unwrap();
            got.push(line);
        }
        assert_eq!(got, ["{\"state\":\"listening\",\"words\":\"find a quote\"}\n", "{\"suggestion\":{\"id\":7,\"state\":\"gone\"}}\n"]);
        (&stream).write_all(b"{\"accept\": 7}\n{\"stop\": 3}\n").unwrap();
        let wait = Duration::from_secs(5);
        assert_eq!((first.recv_timeout(wait), first.recv_timeout(wait)), (Ok(Event::Accept(7)), Ok(Event::Stop(3))));
        assert_eq!(second.recv_timeout(wait), Ok(Event::Accept(7)));
        drop(overlay);
        let mut rest = String::new();
        assert_eq!(read.read_line(&mut rest).unwrap(), 0);
    }

    /// Mike runs the overlay on an Agent Screen and it listens there. Needs
    /// a screen of your own and the overlay built (tools/build):
    /// `MIKE_OVERLAY=target/release/mike-overlay MIKE_TEST_SCREEN=NAME
    /// cargo test --release --lib overlay -- --ignored`.
    #[test]
    #[ignore = "needs an Agent Screen of your own, named in MIKE_TEST_SCREEN"]
    fn starts_the_overlay_on_an_agent_screen() {
        let screen = std::env::var("MIKE_TEST_SCREEN").expect("MIKE_TEST_SCREEN names an Agent Screen of your own");
        let overlay = Overlay::start(&screen);
        overlay.send(Update::Done { said: "Mike’s overlay is here".into() });
        let deadline = Instant::now() + Duration::from_secs(15);
        while UnixStream::connect(socket_path(&screen)).is_err() {
            assert!(Instant::now() < deadline, "no overlay listens on {screen}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// With no overlay there, sending costs nothing and waits for nothing.
    #[test]
    fn without_an_overlay_mike_goes_on() {
        let scratch = Scratch::new("none");
        let overlay = Overlay::connect(scratch.0.join("nobody.sock"));
        let events = overlay.events();
        let began = Instant::now();
        for n in 0..10_000 {
            overlay.send(Update::Acting { doing: format!("Step {n}") });
        }
        assert!(began.elapsed() < Duration::from_secs(1), "sending took {:?}", began.elapsed());
        assert!(events.recv_timeout(Duration::from_millis(100)).is_err());
        Overlay::none().send(Update::Idle);
    }
}
