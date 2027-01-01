//! `mike`: say what to do on an Olo screen.
//!
//!   mike listen [--screen NAME] [OPTIONS]   Enter starts speaking, Enter stops; q quits
//!   mike hear FILE.wav… [--screen NAME] [OPTIONS]
//!   mike say TEXT… [--screen NAME] [OPTIONS]  (no speech: the text as if heard)
//!   mike chat [--screen NAME] [OPTIONS]      each line typed, as if heard: a
//!                                            conversation, with jobs running beside it
//!   mike bench FILE.wav…                     speech to text alone, timed
//!   mike screen [--screen NAME]              the screen as the model reads it, and its size
//!   mike ping                                the round trip to whoever Mike asks, on an open connection
//!   mike endpoint [DIR] [--ways silence:300,smart:160:1500,sava:0.9:1500,…]
//!                                            ways of telling a command has ended, judged
//!   mike job WORDS… [--do] [--accept] [--screen NAME]
//!                                            the words handed straight to the worker (costs money)
//!   mike eval [CASES.json] [--models A,B/off,openai:C/medium,…] [--runs N] [--budget DOLLARS]
//!                                            models compared on commands with known answers
//!   mike press [--screen NAME]               what a tap of the key does, in the Mike that listens
//!   mike settings [set NAME VALUE | json]    the settings in effect, and where each came from;
//!                                            changing one in the settings file; all as JSON
//!   mike mcp [list | sign-in NAME]           the MCP servers' tools and what each may do; a sign-in
//!   mike mcp json|check NAME|add NAME|remove NAME   what Mike Settings asks (`services.rs`); `add` reads JSON
//!   mike providers [json | check NAME | add NAME | remove NAME]
//!                                            who Mike can ask, and a key for one (`keys.rs`); `add`
//!                                            reads the key, or JSON, on its input
//!   mike voices [fetch [NAME…]|try NAME]      the voices Mike can speak with; fetching or hearing them
//!   mike hearing [fetch quick|accurate]       the speech models Mike can hear with; downloading one
//!   mike cost [today|week|month|all] [--by model|path|day]
//!                                            what the model calls cost, and the budgets
//!
//! OPTIONS: --dry-run (decide, don't act), --fast-only (no model),
//! --model-only (skip the fast path), --keep DIR (listen: keep each
//! recording as a WAV there), --auto (listen: each command ends by itself,
//! told by SAVA) or --end WAY (the same, told another way: see `endpoint`),
//! --to key|name|anything (listen: what begins a command; with name and
//! anything the microphone stays open and each command ends by itself),
//! --accept (say, hear, job: put each suggestion in without asking),
//! --answer FILE.wav (hear: what the person says when the guard asks).
//! --window (listen: started by Mike's window, which steers it over a socket;
//! it quits when its input ends).
//! Without --auto, --end, --to or --keep, `listen.mode`, `listen.end`, `listen.to` and
//! `privacy.keep_audio` in the settings decide.
//!
//! The screen is an Agent Screen (`olo-screen start NAME`), `mike` unless
//! `--screen`, `MIKE_SCREEN` or `act.screen` in the settings says. Mike never drives the person's own
//! screen. The speech model is `MIKE_STT_MODEL`, else what
//! `listen.hears_with` chooses, else the first found of
//! the ones `ear.rs` lists (Carbon's folder included). The model path uses
//! `MIKE_PROVIDER`, `MIKE_MODEL`, `MIKE_EFFORT`, `MIKE_MODEL_BASE` (see
//! `providers.rs`).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{BufRead, IsTerminal, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mike::ask::{self, Answer};
use mike::brain::{Brain, HandOff};
use mike::control::{self, Control};
use mike::conversation::Conversation;
use mike::ear::{Ear, Heard};
use mike::jobs::{Event, Input, Jobs, Place, Waiting};
use mike::journal::{self, Entry, Timings};
use mike::mcp::Servers;
use mike::memo::Memo;
use mike::open::{self, By, Expect, Meant, Open, Start, Step, Then};
use mike::overlay::{Microphone, Overlay as Bar, Update};
use mike::patience::{Gate, Watch};
use mike::point::Mark;
use mike::screen::{Acted, Action, CONTROLLED, Context, Desk, Screen, Wait, keeps_out, refuses};
use mike::settings::{ListenMode, ListenTo, Named, Speech};
use mike::trouble::Trouble;
use mike::undo::Watched;
use mike::window::{Did, Ready, Somebody, Spent, Told, Windows, Wish};
use mike::{fast, guard, mic, names, sound};
use mike_voice::{Lang, Tone};

struct Options {
    screen: String,
    dry_run: bool,
    fast_only: bool,
    model_only: bool,
    keep: Option<PathBuf>,
    models: Option<String>,
    ways: Option<String>,
    /// listen: end each command by itself, and how.
    auto: Option<String>,
    /// listen: what begins a command.
    to: Option<String>,
    /// listen: Mike's window started it.
    window: bool,
    runs: u32,
    budget: f64,
    /// say, hear, job: put each suggestion in without asking.
    accept: bool,
    /// hear: the recording heard when the guard asks.
    answer: Option<PathBuf>,
    /// job: steps on the screen rather than finding out.
    do_job: bool,
    /// chat: what is typed counts as heard, and may be heard wrong.
    as_heard: bool,
    words: Vec<String>,
}

const HELP: &str = "\
Usage: mike COMMAND [OPTIONS]. Without a command, Mike's window opens.

  listen          listens to the microphone in this terminal, and does what it hears
  chat            the same, typed
  say WORDS…      does one command
  hear FILE…      does what is said in recordings
  job WORDS…      works something out in the background
  settings        what is set, and where; settings set NAME VALUE changes it
  providers       who Mike can ask, and whether it has a key
  mcp             your own services
  voices          Mike's voices
  words           names Mike should know, and what it hears instead
  memory          what you told Mike to remember: what you call an app
  cost            what Mike has spent
  screen          the screen as the model reads it

Options:
  --screen NAME   the Agent Screen to act on
  --dry-run       says what it would do, and does nothing
  --fast-only     only what needs no model
  --to WHAT       listen: key, name or anything
  --auto          listen: hears when you've finished
  --keep FOLDER   listen: keeps each recording there

The README has the rest: https://github.com/florisvlasveld/olo-mike
";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(verb) = args.next() else {
        eprint!("{HELP}");
        return ExitCode::from(2);
    };
    // Asked for help, no command runs: some act on the screen or listen.
    if matches!(verb.as_str(), "help" | "--help" | "-h") || std::env::args().skip(2).any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let mut o = Options {
        screen: String::new(),
        dry_run: false,
        fast_only: false,
        model_only: false,
        keep: None,
        models: None,
        ways: None,
        auto: None,
        to: None,
        window: false,
        runs: 2,
        budget: 2.0,
        accept: false,
        answer: None,
        do_job: false,
        as_heard: false,
        words: Vec::new(),
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screen" => o.screen = args.next().unwrap_or_default(),
            "--dry-run" => o.dry_run = true,
            "--fast-only" => o.fast_only = true,
            "--model-only" => o.model_only = true,
            "--keep" => o.keep = args.next().map(PathBuf::from),
            "--models" => o.models = args.next(),
            "--ways" => o.ways = args.next(),
            "--auto" => o.auto = o.auto.take().or_else(|| Some(mike::settings::get().listen.end.clone())),
            "--end" => o.auto = args.next(),
            "--to" => o.to = Some(args.next().unwrap_or_default()),
            "--window" => o.window = true,
            "--accept" => o.accept = true,
            "--answer" => o.answer = args.next().map(PathBuf::from),
            "--do" => o.do_job = true,
            "--as-heard" => o.as_heard = true,
            "--runs" => o.runs = args.next().and_then(|n| n.parse().ok()).unwrap_or(2),
            "--budget" => o.budget = args.next().and_then(|n| n.parse().ok()).unwrap_or(2.0),
            _ => o.words.push(a),
        }
    }
    // `mike settings`, `mike mcp` and `mike providers` read them for
    // themselves, to show what is wrong in them.
    if o.screen.is_empty() && !matches!(verb.as_str(), "settings" | "mcp" | "providers") {
        o.screen.clone_from(&mike::settings::get().act.screen);
    }
    let result = match verb.as_str() {
        "say" => say(&o),
        "chat" => chat(&o),
        "hear" => hear(&o),
        "listen" => listen(&o),
        "bench" => bench(&o),
        "screen" => show_screen(&o),
        "endpoint" => endpoint(&o),
        "ping" => ping(),
        "eval" => eval(&o),
        "job" => job(&o),
        "mcp" => mcp(&o),
        "providers" => providers(&o),
        "voices" => voices(&o),
        "hearing" => hearing(&o),
        "words" => words(&o),
        "memory" => memory(&o),
        "settings" => show_settings(&o),
        "press" => mike::window::wish(&o.screen, &[Wish::Key(true), Wish::Key(false)]),
        "cost" => show_cost(&o),
        _ => Err(format!("no command {verb}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mike: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The screen, or a stand-in that only says what it would do.
struct Dry<'a>(&'a dyn Desk);

impl Desk for Dry<'_> {
    fn context(&self) -> Result<Context, String> {
        self.0.context()
    }
    fn act(&self, _: &Action, _: Wait) -> Result<Acted, String> {
        Ok(Acted { ms: 0, after: serde_json::json!({"dry_run": true}) })
    }
}

/// The settings in effect and where each came from (`settings.rs`).
/// `mike mcp`: connects to the servers in the settings and lists their
/// tools, marked with what each may do; `mike mcp sign-in NAME` signs in to
/// a server that uses OAuth, in the browser. The rest is Mike Settings ▸
/// Services' (`services.rs`).
fn mcp(o: &Options) -> Result<(), String> {
    use mike::services;
    let runtime = || tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string());
    let words: Vec<&str> = o.words.iter().map(String::as_str).collect();
    match words[..] {
        ["json"] => {
            println!("{}", services::json());
            return Ok(());
        }
        ["check", name] => {
            println!("{}", runtime()?.block_on(services::check(name))?);
            return Ok(());
        }
        ["add", name] => return services::add(name, &std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?),
        ["remove", name] => return services::remove(name),
        ["notes", name] => return services::note(name, &std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?),
        _ => {}
    }
    let servers = mike::settings::get().mcp_servers();
    if servers.is_empty() {
        return Err(format!("the settings name no MCP servers ([mcp.servers.NAME] in {})", mike::settings::file().display()));
    }
    let runtime = runtime()?;
    match o.words.first().map(String::as_str).unwrap_or("list") {
        "list" => runtime.block_on(async {
            let mcp = mike_mcp::Mcp::connect(&servers).await;
            for server in mcp.servers() {
                let tools: Vec<_> = mcp.tools().iter().filter(|t| t.server == *server).collect();
                println!("{server}: {} tools (· runs, ? asks first, ✗ refused)", tools.len());
                for t in tools {
                    let mark = match t.policy {
                        mike_mcp::Policy::Allow => "·",
                        mike_mcp::Policy::Ask => "?",
                        mike_mcp::Policy::Refuse => "✗",
                    };
                    println!("  {mark} {}", t.name);
                }
                for d in mcp.documents().iter().filter(|d| d.server == *server) {
                    println!("  to read: {} ({})", d.name, d.uri);
                }
            }
            for f in mcp.failures() {
                println!("{}: {}{}", f.server, f.reason, if f.needs_sign_in() { format!(" (mike mcp sign-in {})", f.server) } else { String::new() });
            }
            for w in mcp.warnings() {
                println!("{w}");
            }
            mcp.close().await;
            Ok(())
        }),
        "sign-in" => {
            let name = o.words.get(1).ok_or("sign in to which server?")?;
            let (_, config) = servers.iter().find(|(n, _)| n == name).ok_or_else(|| format!("the settings have no MCP server called {name}"))?;
            runtime.block_on(mike_mcp::sign_in(name, config, &mike_mcp::Options::default(), |url| println!("Open this address to sign in to {name}:\n  {url}")))?;
            println!("Signed in to {name}.");
            Ok(())
        }
        other => Err(format!("mike mcp {other}? It takes list, sign-in NAME, check NAME, add NAME, remove NAME, notes NAME or json")),
    }
}

fn show_settings(o: &Options) -> Result<(), String> {
    let mut words = o.words.iter().map(String::as_str);
    match (words.next(), words.next(), words.next()) {
        (None, ..) => print!("{}", mike::settings::Settings::load().show(&|k| std::env::var(k).ok())),
        (Some("json"), None, _) => println!("{}", mike::settings::Settings::load().json()),
        (Some("set"), Some(name), Some(value)) => mike::settings::Settings::set(name, value)?,
        _ => return Err("mike settings takes nothing, json, or set NAME VALUE".into()),
    }
    Ok(())
}

/// Who Mike can ask (`keys.rs`): `mike providers` lists them, and `add NAME`
/// takes a key on stdin, so that it is in no command line or history.
fn providers(o: &Options) -> Result<(), String> {
    use mike::keys;
    let words: Vec<&str> = o.words.iter().map(String::as_str).collect();
    match words[..] {
        [] | ["list"] => print!("{}", keys::told()),
        ["json"] => println!("{}", keys::json()),
        ["check", name] => println!("{}", keys::check(name, None)?),
        ["check", name, model] => println!("{}", keys::check(name, Some(model))?),
        ["try", name] => println!("{}", keys::try_key(name, &std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?)?),
        ["add", name] if std::io::stdin().is_terminal() => {
            // The terminal shows nothing of it.
            let echo = |on: &str| std::process::Command::new("stty").arg(on).status().is_ok_and(|s| s.success());
            if !echo("-echo") {
                return Err("this terminal can't hide what you type: give the key on stdin".into());
            }
            eprint!("Paste the key (it doesn't show) and press Enter: ");
            let mut key = String::new();
            let read = std::io::stdin().read_line(&mut key);
            echo("echo");
            eprintln!();
            read.map_err(|e| e.to_string())?;
            keys::add(name, &key)?;
            println!("Kept. To have Mike ask it: mike settings set models.provider {name}");
        }
        ["add", name] => return keys::add(name, &std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?),
        ["remove", name] => return keys::remove(name),
        _ => return Err("mike providers takes nothing, json, or add, remove, check or try with a NAME".into()),
    }
    Ok(())
}

/// What the model calls cost, and the budgets (`cost.rs`).
fn show_cost(o: &Options) -> Result<(), String> {
    print!("{}", mike::cost::command(&o.words, mike::settings::get())?);
    Ok(())
}

/// `mike memory`: what the person told Mike to remember.
fn memory(o: &Options) -> Result<(), String> {
    let given = || std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string());
    print!("{}", mike::told::command(&o.words.iter().map(String::as_str).collect::<Vec<_>>(), &mike::apps::installed(), given)?);
    Ok(())
}

/// `mike words`: the names and words Mike knows, and what it hears instead
/// ([`mike::words`]).
fn words(o: &Options) -> Result<(), String> {
    let given = || std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string());
    print!("{}", mike::words::command(&o.words.iter().map(String::as_str).collect::<Vec<_>>(), given)?);
    Ok(())
}

/// The round trip to who does commands on an open connection: a model lookup,
/// which costs nothing, ten times.
fn ping() -> Result<(), String> {
    let ask = || Brain::from_env().and_then(|b| b.connect().map(|()| b)).map_err(|t| t.whole());
    let brain = ask()?;
    let who = match &brain.provider {
        mike::brain::Provider::Claude => "Claude",
        mike::brain::Provider::Responses(server) => &server.title,
    };
    let mut ms: Vec<u128> = (0..10)
        .map(|_| {
            let t = Instant::now();
            brain.connect().map(|()| t.elapsed().as_millis()).map_err(|t| t.whole())
        })
        .collect::<Result<_, _>>()?;
    ms.sort();
    println!("round trip to {who}: {} ms middle, {}..{} ms", ms[5], ms[0], ms[9]);
    Ok(())
}

/// Judges ways of telling that a command has ended on the recordings in a
/// folder (`tests/speech/pauses` unless named) against its `truth.tsv`.
fn endpoint(o: &Options) -> Result<(), String> {
    use mike::endpoint::{self, Way};
    let dir = PathBuf::from(o.words.first().map_or("tests/speech/pauses", String::as_str));
    let ways = o.ways.clone().unwrap_or_else(|| "silence:200,silence:300,silence:500,silence:800,smart:160:1500,sava:0.5:1500,sava:0.9:1500,patient".into());
    let ways: Vec<Way> = ways.split(',').map(Way::parse).collect::<Result<_, _>>()?;
    let truth = std::fs::read_to_string(dir.join("truth.tsv")).map_err(|e| format!("{}: {e}", dir.join("truth.tsv").display()))?;
    let rows: Vec<(String, usize, usize)> = truth
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.first()?.to_string(), f.get(1)?.parse().ok()?, f.get(2).map_or(0, |p| p.split_whitespace().filter(|w| *w != "none").count())))
        })
        .collect();
    let t = Instant::now();
    let models = endpoint::Models::load()?;
    println!("models loaded in {} ms", t.elapsed().as_millis());
    let sounds: Vec<Vec<f32>> = rows.iter().map(|(name, _, _)| sound::read(&dir.join(format!("{name}.wav")))).collect::<Result<_, _>>()?;
    println!("| Way | Ended in a pause | Never ended | Middle wait after speech | Longest wait | Model time per second |\n| --- | --- | --- | --- | --- | --- |");
    let mut details = Vec::new();
    for way in &ways {
        let (mut cut, mut never, mut late, mut compute, mut seconds) = (0, 0, Vec::new(), 0.0, 0.0);
        for ((name, end, pauses), pcm) in rows.iter().zip(&sounds) {
            let j = endpoint::judge(&models, *way, pcm, *end)?;
            compute += j.compute.as_secs_f64() * 1000.0;
            seconds += j.seconds;
            let what = match j.late_ms() {
                None => {
                    never += 1;
                    "never".to_owned()
                }
                Some(ms) if ms < 0 => {
                    cut += 1;
                    format!("{} ms before the end", -ms)
                }
                Some(ms) => {
                    late.push(ms);
                    format!("{ms} ms after")
                }
            };
            details.push(format!("{:<34} {name:<16} ({pauses} pauses) {what}", way.label()));
        }
        late.sort();
        let mid = late.get(late.len() / 2).map_or("·".into(), |m| format!("{m} ms"));
        let most = late.last().map_or("·".into(), |m| format!("{m} ms"));
        println!("| {} | {cut} of {} | {never} | {mid} | {most} | {:.1} ms |", way.label(), rows.len(), compute / seconds);
    }
    println!();
    for d in details {
        println!("{d}");
    }
    Ok(())
}

/// Prints the screen as the model path gives it to the model, then how big
/// it is and how long reading it took.
fn show_screen(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    let t = Instant::now();
    let ctx = screen.context()?;
    let ms = t.elapsed().as_millis();
    let text = mike::brain::screen_text(&ctx);
    // (For the window, which shows it to the person: that and no more.)
    if o.words.first().is_some_and(|w| w == "text") {
        println!("{text}");
        return Ok(());
    }
    let widgets = ctx.focused.as_ref().map_or(0, |t| t.widgets().len());
    let commands = ctx.menus.entries.iter().filter(|e| e.enabled).count();
    println!("{text}");
    println!(
        "\n{} characters, about {} tokens; {} windows, {widgets} widgets in the focused one, {commands} menu commands on; read in {ms} ms",
        text.chars().count(),
        text.chars().count() / 4,
        ctx.windows.len()
    );
    Ok(())
}

fn say(o: &Options) -> Result<(), String> {
    let said = o.words.join(" ");
    if said.trim().is_empty() {
        return Err("say what?".into());
    }
    let screen = Screen::new(&o.screen);
    let start = Instant::now();
    let ctx = screen.context()?;
    let read = start.elapsed().as_millis() as u64;
    let heard = Heard { text: said, language: None, ms: 0 };
    let (live, rx) = Live::new(true);
    command(o, &live, &screen, &heard, ctx, Timings { read, ..Default::default() }, start, None, &mut on_terminal, None, None, &Gate::closed());
    follow(&live, &rx, o.accept);
    Ok(())
}

/// `mike chat`: what `listen` does, with each line typed taken as heard, so
/// a conversation (jobs, their questions, “put it in”, “stop”) can be had
/// and tested without a microphone. When the guard asks, the next line is
/// the answer. An empty line or end of input quits.
fn chat(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    let (mut live, rx) = Live::new(false);
    live.out.start_bar(&o.screen);
    live.follow_bar();
    let (conversation, diary, spend, ledger, out) = (live.conversation.clone(), live.diary.clone(), live.spend.clone(), live.ledger.clone(), live.out.clone());
    let presenter = std::thread::spawn(move || present(rx, conversation, diary, spend, ledger, out));
    let mut lines = std::io::stdin().lock().lines();
    while let Some(Ok(said)) = lines.next() {
        if said.trim().is_empty() {
            break;
        }
        let start = Instant::now();
        let ctx = screen.context()?;
        let read = start.elapsed().as_millis() as u64;
        let heard = Heard { text: said.trim().to_owned(), language: None, ms: o.as_heard.into() };
        // The loop holds the terminal's input, so the answer is read here:
        // reading it anywhere else would wait for ever.
        let mut yes = |q: &str| {
            println!("  {q}");
            ask::settle(|_| {
                print!("  yes or no › ");
                let _ = std::io::stdout().flush();
                lines.next().transpose().map_err(|e| e.to_string())
            })
        };
        command(o, &live, &screen, &heard, ctx, Timings { read, ..Default::default() }, start, None, &mut yes, None, None, &Gate::closed());
    }
    // Jobs still running are stopped, and what they say on the way out
    // shown: the presenter ends when the last job lets go of its events.
    let running = live.jobs.list();
    for (job, ..) in &running {
        live.jobs.send(*job, Input::Stop);
    }
    drop(live);
    let (done, ended) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(presenter.join()));
    if ended.recv_timeout(std::time::Duration::from_secs(10)).is_err() {
        eprintln!("mike: {} jobs hadn't stopped after 10 s, and end with Mike", running.len());
    }
    Ok(())
}

fn hear(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    let mut ear = load_ear()?;
    let (live, rx) = Live::new(true);
    for file in &o.words {
        let sound = sound::read(Path::new(file))?;
        println!("{file} ({:.1} s)", sound.len() as f32 / sound::RATE as f32);
        // The end of speech is now: the screen is read while the words are
        // written down.
        let start = Instant::now();
        let (heard, ctx) = std::thread::scope(|s| {
            let ctx = s.spawn(|| {
                let t = Instant::now();
                screen.context().map(|c| (c, t.elapsed().as_millis() as u64))
            });
            (ear.hear(&sound), ctx.join().unwrap())
        });
        let (ctx, read) = ctx?;
        let heard = heard?;
        let mut spoken = |q: &str| {
            println!("  {q}");
            ask::settle(|_| {
                let said = ear.hear(&sound::read(o.answer.as_deref().expect("--answer"))?)?;
                println!("  heard “{}” in {} ms", said.text, said.ms);
                Ok(Some(said.text))
            })
        };
        let yes: &mut dyn FnMut(&str) -> Answer = if o.answer.is_some() { &mut spoken } else { &mut on_terminal };
        command(o, &live, &screen, &heard, ctx, Timings { hear: heard.ms, read, ..Default::default() }, start, None, yes, None, None, &Gate::closed());
        follow(&live, &rx, o.accept);
    }
    Ok(())
}

/// What the person does while Mike listens, in the order it came: the
/// terminal's lines, and the key, the words and the buttons of Mike's window.
struct Keys {
    came: std::sync::mpsc::Receiver<(Instant, Typed)>,
    /// What came while Mike was busy, to be taken first.
    kept: RefCell<VecDeque<(Instant, Typed)>>,
    /// The key is down, since then.
    down: Cell<Option<Instant>>,
    over: Cell<bool>,
}

/// Something the person did.
#[derive(Debug, Clone, PartialEq)]
enum Typed {
    /// The key went down.
    Down,
    /// It came up; `held`: it was held rather than tapped. (Enter in the
    /// terminal is a tap.)
    Up { held: bool },
    /// Words typed.
    Words(String),
    /// What is being said is for nobody.
    Cancel,
    /// What Mike listens to may have changed.
    Switched,
    Quit,
}

type Typing = std::sync::mpsc::Sender<(Instant, Typed)>;

/// The key held for this long is held to talk; shorter is a tap.
const HELD: Duration = Duration::from_millis(350);

impl Keys {
    fn new() -> (Keys, Typing) {
        let (to, came) = std::sync::mpsc::channel();
        (Keys { came, kept: Default::default(), down: Cell::new(None), over: Cell::new(false) }, to)
    }

    /// Reads the terminal's lines on a thread of their own, so that Mike can
    /// listen with the microphone open and still take Enter. For Mike's
    /// window (`only_end`) they say one thing: that the window has gone.
    fn read_terminal(to: Typing, only_end: bool) {
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(Result::ok).filter(|_| !only_end) {
                let now = Instant::now();
                let typed: &[Typed] = match line.trim() {
                    "" => &[Typed::Down, Typed::Up { held: false }],
                    "q" => &[Typed::Quit],
                    words => &[Typed::Words(words.to_owned())],
                };
                if typed.iter().any(|t| to.send((now, t.clone())).is_err()) {
                    return;
                }
            }
            let _ = to.send((Instant::now(), Typed::Quit));
        });
    }

    /// What came next, within `within`.
    fn within(&self, within: Duration) -> Option<Typed> {
        if self.over.get() {
            return Some(Typed::Quit);
        }
        let kept = self.kept.borrow_mut().pop_front();
        let (at, typed) = match kept {
            Some(t) => t,
            None => match self.came.recv_timeout(within) {
                Ok(t) => t,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => (Instant::now(), Typed::Quit),
            },
        };
        Some(match typed {
            Typed::Down => {
                self.down.set(Some(at));
                Typed::Down
            }
            Typed::Up { .. } => Typed::Up { held: self.down.take().is_some_and(|down| at.duration_since(down) >= HELD) },
            Typed::Quit => {
                self.over.set(true);
                Typed::Quit
            }
            other => other,
        })
    }

    /// What comes next, however long it takes.
    fn next(&self) -> Typed {
        loop {
            if let Some(t) = self.within(Duration::from_secs(3600)) {
                return t;
            }
        }
    }

    /// What has come already.
    fn typed(&self) -> Option<Typed> {
        self.within(Duration::ZERO)
    }

    fn is_down(&self) -> bool {
        self.down.get().is_some()
    }

    /// Mike was busy: taps of the key meanwhile are for nothing now, and
    /// opening the microphone for them would come as a surprise. The key
    /// still held, words typed and the rest count.
    fn forget_taps(&self) {
        let mut kept = self.kept.borrow_mut();
        let mut down = None;
        let all: Vec<_> = kept.drain(..).chain(self.came.try_iter()).collect();
        for (at, typed) in all {
            match typed {
                Typed::Down => down = Some(at),
                Typed::Up { .. } => {
                    down = None;
                    self.down.set(None);
                }
                Typed::Cancel => {}
                other => kept.push_back((at, other)),
            }
        }
        kept.extend(down.map(|at| (at, Typed::Down)));
    }
}

/// What the microphone heard.
struct Taken {
    sound: Vec<f32>,
    how: How,
    /// It ended by itself and the microphone is still open: the person may go
    /// on with it ([`mike::patience`]).
    open: Option<Recording>,
    /// How long the stream took to bring its first sound.
    first: Option<u64>,
    /// When the person had finished.
    ended: Instant,
}

/// How a recording ended.
#[derive(Debug, PartialEq)]
enum How {
    /// The person finished speaking.
    Said,
    /// Nobody began to speak in time.
    Nobody,
    /// The person typed this instead, or pressed a button that says it.
    Typed(String),
    /// The key came up before the headset was listening.
    Early,
    /// The person cancelled it, or never ended it.
    Dropped,
    Quit,
}

/// How much of the recording has the tone that began it, as [`record`]
/// leaves it out: known once the first sound is in.
fn rings(mic: &mic::Mic, tone: bool, asleep: bool) -> Option<usize> {
    /// The tone, the output's delay, and the 30 ms that sound is late.
    const RINGS: Duration = Duration::from_millis(180);
    let began = mic.began()?;
    let left = if asleep { RINGS } else { RINGS.saturating_sub(began) };
    Some(if tone { (left.as_secs_f32() * sound::RATE as f32) as usize } else { 0 })
}

/// Waits until a headset that was in music mode hears something, and leaves
/// out the silence until then. Or says how it ended before that.
fn woken(mic: &mut mic::Mic, out: &Out, keys: &Keys, by_key: bool) -> Option<How> {
    /// It is taken to hear by then, whatever it gives.
    const LONGEST: Duration = Duration::from_secs(5);
    /// Once in call mode it gives sound soon, were it only noise; but a
    /// microphone that is muted gives silence.
    const SILENT: Duration = Duration::from_millis(700);
    let began = Instant::now();
    let mut awake = None;
    while began.elapsed() < LONGEST && awake.is_none_or(|t: Instant| t.elapsed() < SILENT) {
        match keys.within(Duration::from_millis(20)) {
            Some(typed @ (Typed::Up { held: true } | Typed::Down)) if by_key || typed != Typed::Down => {
                println!("(the headset wasn't listening yet)");
                out.tone(Tone::Failed);
                out.show(Update::Failed { said: "Your headset wasn't listening yet.".into() });
                out.notice("Your headset wasn't listening yet. Speak once Mike shows that it listens.");
                return Some(How::Early);
            }
            Some(Typed::Words(w)) => return Some(How::Typed(w)),
            Some(Typed::Cancel) => return Some(How::Dropped),
            Some(Typed::Quit) => return Some(How::Quit),
            Some(_) | None => {}
        }
        let sound = mic.take(0, Duration::ZERO);
        if mic.is_asleep() {
            continue;
        }
        awake.get_or_insert_with(Instant::now);
        if sound.iter().any(|s| s.abs() > 1e-6) {
            break;
        }
    }
    mic.take(0, Duration::ZERO);
    println!("(the headset took {} ms)", began.elapsed().as_millis());
    None
}

/// Opens the microphone, with a tone and the overlay's mark, until the
/// person has finished: the key held comes up, or is pressed again, or by
/// itself (`auto`), but not while the key is held. With `begin`, it opens
/// without the key and ends when nobody has begun to speak by then.
/// `meanwhile` is started once the microphone is open.
///
/// With `patient`, a recording that ended by itself leaves the microphone
/// open ([`Taken::open`]).
fn record(
    mic: &mut mic::Mic,
    out: &Out,
    keys: &Keys,
    auto: Option<(mike::endpoint::Way, &mike::endpoint::Models)>,
    begin: Option<Duration>,
    patient: bool,
    meanwhile: impl FnOnce(),
) -> Result<Taken, String> {
    if mic.is_away() {
        meanwhile();
        return Ok(Taken { sound: Vec::new(), how: How::Nobody, open: None, first: None, ended: Instant::now() });
    }
    // Mike stops speaking when the person is about to. The microphone
    // hears the tone that says so (90 ms, and the output's delay), so
    // the start of the recording is left out when one played.
    out.quiet();
    // Made before the microphone opens, so a model that fails leaves it shut.
    let ender = auto.map(|(way, models)| mike::endpoint::Ender::new(models, way)).transpose()?;
    let listening = || {
        let tone = out.tone(Tone::Listening);
        out.show(Update::Listening { words: String::new() });
        tone
    };
    // (A headset in music mode hears nothing yet: the person is told to
    // speak once it does.)
    let asleep = mic.is_asleep();
    let mut tone = !asleep && listening();
    mic.start();
    meanwhile();
    if asleep {
        out.show(Update::Acting { doing: "Waiting for your headset".into() });
        if let Some(how) = woken(mic, out, keys, begin.is_none()) {
            return Ok(Taken { sound: Vec::new(), how, open: None, first: mic.stop().1, ended: Instant::now() });
        }
        tone = listening();
    }
    print!("{}", if ender.is_some() { "● listening " } else { "● listening, Enter to stop " });
    let _ = std::io::stdout().flush();
    // The key begins it, or takes it over when it opened by itself.
    let by_key = begin.is_none() || keys.is_down();
    Recording { ender, began: Instant::now(), by_key, tone, asleep, skip: None, fed: 0, done: false }.taken(mic, out, keys, begin, patient)
}

/// A recording as it goes.
struct Recording {
    /// What tells that the person has finished, where the key needn't.
    ender: Option<mike::endpoint::Ender>,
    began: Instant,
    by_key: bool,
    /// A tone began it, and the headset had to be woken ([`rings`]).
    tone: bool,
    asleep: bool,
    /// How much of its start has that tone, once known.
    skip: Option<usize>,
    /// How much of it `ender` has heard.
    fed: usize,
    /// The command sounded finished while the key was held.
    done: bool,
}

impl Recording {
    /// Goes on with one that ended by itself: the person spoke again
    /// already, or else the words so far can't be all.
    fn goes_on(mut self, mic: &mut mic::Mic, out: &Out, keys: &Keys, spoke: bool, words: &str) -> Result<Taken, String> {
        if let Some(ender) = &mut self.ender {
            if spoke {
                ender.go_on();
            } else {
                ender.wait_for_the_rest();
            }
        }
        out.show(Update::Listening { words: words.to_owned() });
        self.taken(mic, out, keys, None, true)
    }

    /// Hears the person out.
    fn taken(mut self, mic: &mut mic::Mic, out: &Out, keys: &Keys, begin: Option<Duration>, patient: bool) -> Result<Taken, String> {
        let (mut how, ended, by_itself) = match self.until_said(mic, out, keys, begin) {
            Ok(said) => said,
            Err(e) => {
                mic.stop();
                return Err(e);
            }
        };
        if by_itself && patient {
            let first = mic.began().map(|d| d.as_millis() as u64);
            println!("(ended)");
            let skip = self.skip.unwrap_or(0);
            let mut sound = mic.next(skip, Duration::ZERO);
            sound.truncate(self.fed - skip);
            return Ok(Taken { sound, how, open: Some(self), first, ended });
        }
        let skip = self.skip.or_else(|| rings(mic, self.tone, self.asleep)).unwrap_or(0);
        let (mut sound, first) = mic.stop();
        // Asked for words, the speech model can find some where there are none.
        if how == How::Said {
            let nobody = match self.ender.as_mut().filter(|e| !e.began()) {
                // (The last of it hasn't been fed yet.)
                Some(e) => {
                    e.feed(sound.get(self.fed.max(skip)..).unwrap_or_default())?;
                    !e.began()
                }
                None => self.ender.is_none() && sound.iter().all(|s| s.abs() < 0.001),
            };
            if nobody {
                how = How::Nobody;
            }
        }
        println!("(ended)");
        sound.drain(..skip.min(sound.len()));
        out.tone(Tone::Stopped);
        Ok(Taken { sound, how, open: None, first, ended })
    }

    /// Listens until the person has finished: how that was told, when, and
    /// whether it was from the sound alone.
    fn until_said(&mut self, mic: &mic::Mic, out: &Out, keys: &Keys, begin: Option<Duration>) -> Result<(How, Instant, bool), String> {
        loop {
            let watching = self.ender.is_some() && !self.done;
            let typed = match watching {
                true => keys.typed(),
                false => keys.within(Duration::from_millis(500)),
            };
            match typed {
                Some(Typed::Down) if self.by_key => return Ok((How::Said, Instant::now(), false)),
                Some(Typed::Down) => self.by_key = true,
                Some(Typed::Up { held }) if held || self.done => {
                    let ended = Instant::now();
                    // The key often comes up on the last sound of a word.
                    std::thread::sleep(Duration::from_millis(100));
                    return Ok((How::Said, ended, false));
                }
                Some(Typed::Up { .. } | Typed::Switched) | None => {}
                Some(Typed::Words(w)) => return Ok((How::Typed(w), Instant::now(), false)),
                Some(Typed::Cancel) => return Ok((How::Dropped, Instant::now(), false)),
                Some(Typed::Quit) => return Ok((How::Quit, Instant::now(), false)),
            }
            let held = keys.is_down();
            // Longer than this is ended anyway: what was said counts where Mike
            // tells the end itself.
            if self.began.elapsed() >= mike::patience::LONGEST {
                if watching && !held && self.ender.as_ref().is_some_and(mike::endpoint::Ender::began) {
                    return Ok((How::Said, Instant::now(), false));
                }
                if out.windows.is_some() {
                    out.notice("I stopped listening: nobody ended it in two minutes.");
                    return Ok((How::Dropped, Instant::now(), false));
                }
            }
            let Some(ender) = self.ender.as_mut().filter(|_| watching) else { continue };
            if self.skip.is_none() {
                self.skip = rings(mic, self.tone, self.asleep);
                self.fed = self.skip.unwrap_or(0);
            }
            let more = mic.next(self.fed, Duration::from_millis(100));
            if self.skip.is_none() {
                // (The first of it: how much of that is the tone is known now.)
                continue;
            }
            // (A little at a time, as it comes: after a wait there may be more,
            // with the end of it somewhere in the middle.)
            for some in more.chunks(sound::RATE as usize / 50) {
                self.fed += some.len();
                if !ender.feed(some)? {
                    continue;
                }
                // A pause while the key is held isn't the end.
                if held {
                    self.done = true;
                    break;
                }
                return Ok((How::Said, Instant::now(), true));
            }
            if !held && self.began.elapsed() >= begin.unwrap_or(open::EXPECTS) && !ender.began() {
                return Ok((How::Nobody, Instant::now(), false));
            }
        }
    }
}

/// Shorter than this is a slip of the key, not a word.
const LEAST: usize = sound::RATE as usize / 4;

/// The guard's question while Mike listens, answered by voice. When
/// commands end by themselves, the microphone opens by itself for the
/// answer, once the question has been said, for at most 8 s; else it opens
/// at Enter, as for a command. `y` or `n` typed, or the window's buttons,
/// answer too. When Mike listens to anything, a yes said needs its name.
fn yes_aloud(question: &str, mic: &mut mic::Mic, ear: &mut Ear, out: &Out, keys: &Keys, auto: Option<(mike::endpoint::Way, &mike::endpoint::Models)>) -> Answer {
    /// How long the window's buttons go on once nobody has said anything.
    const BUTTONS: Duration = Duration::from_secs(30);
    let name = &mike::settings::get().listen.name;
    let by_name = out.to() == Some(ListenTo::Anything);
    let once_more = if by_name { format!("Say “{name}, yes”, or no.") } else { "Yes or no?".to_owned() };
    let means = |said: &str| if by_name { ask::answer_by_name(said, name) } else { ask::answer(said) };
    // A yes typed or pressed is the person's own, without the name.
    let typed = |w: String| if by_name && ask::answer(&w) == Some(true) { format!("{name}, yes") } else { w };
    let no = || Ok(Some("no".to_owned()));
    let answer = ask::settle_by(means, |again| {
        let asked = if again { &once_more } else { question };
        println!("  {asked}");
        out.tone(Tone::NeedsYes);
        let saying = out.say(&asked.replace(" ▸ ", ", "), true);
        let mut by_itself = auto.is_some();
        if by_itself {
            // Mike's own voice would be heard as the answer.
            let from = Instant::now();
            while saying.as_ref().is_some_and(|s| !s.is_done()) && from.elapsed() < Duration::from_secs(20) {
                match keys.within(Duration::from_millis(50)) {
                    Some(Typed::Words(w)) => {
                        out.quiet();
                        return Ok(Some(typed(w)));
                    }
                    Some(Typed::Cancel) => return no(),
                    Some(Typed::Quit) => return Ok(None),
                    Some(Typed::Down) => break,
                    Some(Typed::Up { .. } | Typed::Switched) | None => {}
                }
            }
        } else {
            print!("  y or n, or Enter and say it › ");
            let _ = std::io::stdout().flush();
        }
        loop {
            if !by_itself {
                let next = if auto.is_some() { keys.within(BUTTONS) } else { Some(keys.next()) };
                match next {
                    Some(Typed::Down) => {}
                    Some(Typed::Words(w)) => return Ok(Some(typed(w))),
                    Some(Typed::Cancel) => return no(),
                    Some(Typed::Quit) | None => return Ok(None),
                    Some(Typed::Up { .. } | Typed::Switched) => continue,
                }
            }
            let taken = record(mic, out, keys, auto, by_itself.then_some(open::EXPECTS), false, || {})?;
            match taken.how {
                How::Typed(w) => return Ok(Some(typed(w))),
                How::Dropped => return no(),
                How::Early => {
                    by_itself = false;
                    continue;
                }
                How::Quit => return Ok(None),
                // The buttons are there a while longer.
                How::Nobody if out.windows.is_some() => {
                    by_itself = false;
                    out.show(Update::Idle);
                    continue;
                }
                How::Nobody => return Ok(None),
                // Said, but not understood: asked about once more, as words
                // that are neither yes nor no. (The speech model gives no
                // text at all for a short word now and then.)
                How::Said if taken.sound.len() < LEAST => return Ok(Some(String::new())),
                How::Said => {}
            }
            let heard = ear.hear(&taken.sound)?;
            println!("  heard “{}” in {} ms", heard.text, heard.ms);
            return Ok(Some(heard.text));
        }
    });
    // The microphone is shut until the command is done, and its question
    // is no longer one the next words answer.
    out.answered();
    if !mic.is_recording() {
        out.microphone(None);
    }
    answer
}

fn listen(o: &Options) -> Result<(), String> {
    // (A mistyped option isn't a reason to open the microphone.)
    if let Some(w) = o.words.first() {
        return Err(format!("listen takes no “{w}”; mike --help says what it takes"));
    }
    let screen = Screen::new(&o.screen);
    // The model loads while the person gets ready, and the connection to
    // who does the commands opens (one to this computer takes no time). That
    // nobody is chosen is said once somebody is needed.
    let ear = std::thread::spawn(load_ear);
    let brain = if o.fast_only { None } else { Brain::from_env().ok() };
    if let Some(brain) = brain.clone().filter(|b| !matches!(&b.provider, mike::brain::Provider::Responses(s) if s.here())) {
        std::thread::spawn(move || {
            if let Err(t) = brain.connect() {
                eprintln!("mike: {}", t.whole());
            }
        });
    }
    // The person's MCP servers connect while they get ready; what jobs tell
    // is shown as it comes.
    let (mut live, rx) = Live::new(false);
    let (keys, typing) = Keys::new();
    live.follow_windows(&o.screen, &typing, o.window)?;
    let (ledger, spend) = (live.ledger.clone(), live.spend.clone());
    live.out.load(move || match checked(&ledger, &spend) {
        mike::cost::Check::Refuse(over) => Some(over.budget),
        _ => None,
    });
    // Olo's labels in every language spoken, before the first command.
    std::thread::spawn(mike::tongue::warm);
    // (A long list of corrections takes a tenth of a second to judge.)
    std::thread::spawn(mike::fetched::keep_up);
    live.out.start_bar(&o.screen);
    live.follow_bar();
    let (conversation, diary, spend, ledger, out) = (live.conversation.clone(), live.diary.clone(), live.spend.clone(), live.ledger.clone(), live.out.clone());
    std::thread::spawn(move || present(rx, conversation, diary, spend, ledger, out));
    // Old journal lines go while the person gets ready.
    std::thread::spawn(|| {
        if let Err(e) = journal::prune() {
            eprintln!("mike: the journal couldn't be pruned: {e}");
        }
        if let Err(e) = mike::diary::prune(&mike::diary::file(), journal::now()) {
            eprintln!("mike: the diary couldn't be pruned: {e}");
        }
    });
    let settings = mike::settings::get();
    let to = match &o.to {
        Some(t) => ListenTo::named(t).ok_or_else(|| format!("--to {t}: it takes key, name or anything"))?,
        None => settings.listen.to,
    };
    // A tap in the window is a tap to talk: it ends by itself unless the
    // person's settings say otherwise.
    let by_itself = o.auto.is_some() || settings.listen.mode == ListenMode::Auto || (o.window && settings.source("listen.mode") == mike::settings::Source::Default);
    let way = mike::endpoint::Way::parse(o.auto.as_deref().unwrap_or(&settings.listen.end))?;
    // `--keep` names a folder of the person's; Mike's own is only theirs to
    // read, and its old recordings go with the journal's old lines.
    let keep = o.keep.clone().or_else(|| settings.privacy.keep_audio.then(journal::recordings));
    if let Some(dir) = &keep {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        println!("Each recording is kept in {}.", dir.display());
    }
    let mic = mic::Mic::open(Some(settings.listen.microphone.as_str()).filter(|m| *m != "default"))?;
    let out = live.out.clone();
    let tell = move |said: &str| {
        println!("mike   {said}");
        out.notice(said);
    };
    let ear = match ear.join().map_err(|_| "loading the speech model panicked".to_owned())? {
        // (Nothing can hear until what the person chose has come.)
        Err(e) if mike::hearing::missing().is_some() => mike::hearing::come(&tell).ok_or(e)?,
        ear => ear?,
    };
    let (better, comes) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Some(ear) = mike::hearing::come(&tell) {
            let _ = better.send(ear);
        }
    });
    if !ear.takes_words && !settings.listen.vocabulary.is_empty() {
        eprintln!("mike: this speech model takes no words to listen for, so listen.vocabulary only helps to check the names it writes down");
    }
    *live.out.to.lock().unwrap() = Some(to);
    Keys::read_terminal(typing, o.window);
    let mut l = Listener { o, screen, brain, live, mic, hold: None, ear, comes, keys, keep, way, by_itself, models: None, n: 0 };
    let mut was = None;
    while let Some(to) = l.live.out.to() {
        // Telling by itself when a command ends takes models of its own.
        if (to != ListenTo::Key || by_itself)
            && let Err(e) = l.models()
        {
            // At the start it ends Mike; after a switch by voice, Mike
            // waits for the key, which needs none.
            if was.is_none() {
                return Err(e);
            }
            println!("mike   I can't listen that way: {e}");
            l.live.out.notice(&format!("I can't listen that way: {e}"));
            l.live.out.say("I can't listen that way.", true);
            l.live.out.listen_to(ListenTo::Key);
            continue;
        }
        if was != Some(to) {
            println!("{}", l.about(to));
            let ready = was.is_none().then(|| {
                let claude = mike::claude::has_credential();
                let somebody = |r: Result<(mike::brain::Provider, String), Trouble>| {
                    r.ok().filter(|(p, _)| mike::providers::has_key(p, claude)).map(|(p, _)| mike::providers::called(&p)).map(|(name, title)| Somebody { name, title })
                };
                let (asks, jobs) = (somebody(mike::providers::operator(settings, claude)), somebody(mike::providers::worker(settings, claude)));
                Ready { screen: o.screen.clone(), name: settings.listen.name.clone(), ends_by_itself: by_itself, asks, jobs }
            });
            l.live.out.tell(Told { ready, listens_to: Some(to.name().to_owned()), diary: Some(mike::diary::kept().name().into()), ..Told::default() });
            if was.is_none() {
                l.live.show_budget();
            }
            was = Some(to);
        }
        let go_on = if to == ListenTo::Key { l.key()? } else { l.open(to)? };
        if !go_on {
            break;
        }
    }
    if let Some(w) = &l.live.out.windows {
        w.close();
    }
    Ok(())
}

/// The screen being read, and sent ahead to the model where that helps,
/// while the person still speaks.
struct Ahead {
    reading: std::thread::JoinHandle<Result<(Context, u64), String>>,
    warming: std::sync::mpsc::Receiver<std::thread::JoinHandle<()>>,
}

impl Ahead {
    fn start(screen: &str, warm: Option<&Brain>) -> Ahead {
        let (tx, warming) = std::sync::mpsc::channel();
        let (name, brain) = (screen.to_owned(), warm.cloned());
        let reading = std::thread::spawn(move || {
            let t = Instant::now();
            let read = Screen::new(&name).context().map(|c| (c, t.elapsed().as_millis() as u64));
            if let (Some(brain), Ok((c, _))) = (brain, &read) {
                let c = c.clone();
                let _ = tx.send(std::thread::spawn(move || match mike::claude::prewarm_if_it_helps(&brain, &c) {
                    // A line of its own: the words may be done without a
                    // model, or never come.
                    Ok(Some(call)) => journal::add(Entry { kind: journal::Kind::Ahead, path: "model".into(), model: Some(brain.model.clone()), calls: vec![call], ..Entry::default() }),
                    Ok(None) => {}
                    Err(t) => eprintln!("sending the screen ahead failed: {}", t.whole()),
                }));
            }
            read
        });
        Ahead { reading, warming }
    }

    /// The screen, how long reading it took, and what still sends it ahead;
    /// only the model path waits for that.
    fn done(self) -> Result<(Context, u64, Option<std::thread::JoinHandle<()>>), String> {
        let (ctx, read) = self.reading.join().map_err(|_| "reading the screen panicked")??;
        Ok((ctx, read, self.warming.try_recv().ok()))
    }
}

/// `mike listen` at work.
struct Listener<'o> {
    o: &'o Options,
    screen: Screen,
    /// Who does the commands; none when no model is asked.
    brain: Option<Brain>,
    live: Live,
    mic: mic::Mic,
    /// It is held on to until then.
    hold: Option<Instant>,
    ear: Ear,
    /// The one the person chose, once it has been downloaded.
    comes: std::sync::mpsc::Receiver<Ear>,
    keys: Keys,
    keep: Option<PathBuf>,
    /// How a command ends by itself, and whether one begun with the key does.
    way: mike::endpoint::Way,
    by_itself: bool,
    /// What tells that, loaded when first needed.
    models: Option<std::rc::Rc<mike::endpoint::Models>>,
    /// Commands heard.
    n: usize,
}

/// An utterance while it is being said.
struct Utterance {
    then: Then,
    ahead: Option<Ahead>,
    /// The word after the name, where its start had one.
    next: Option<String>,
    /// The overlay shows that Mike listens to it.
    shown: bool,
    /// The screen as it was read, for who goes on after a pause: nothing has
    /// been done on it.
    screen: Option<(Context, u64)>,
    /// What was heard up to a pause in which words that can't be all were
    /// left, with how much of it was speech.
    before: Option<(usize, Heard)>,
}

/// Whether `sound`, written down as `text`, is the name said alone after
/// all: a word that isn't the name is heard again, at most `times` times, with
/// less silence round it.
fn name_alone(ear: &mut Ear, open: &mut open::Open, sound: &[f32], text: &str, name: &str, times: usize) -> Result<bool, String> {
    if !open::as_short_as(text, name) {
        return Ok(false);
    }
    for cut in open.closer(sound)?.iter().take(times) {
        if open::called(&ear.hear(cut)?.text, name).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Listener<'_> {
    /// Hears with the model the person chose from when it has come; whether that
    /// is now.
    fn hear_better(&mut self) -> bool {
        let Ok(ear) = self.comes.try_recv() else { return false };
        self.ear = ear;
        println!("hears with {} from now on", self.ear.model.file_name().unwrap_or_default().to_string_lossy());
        true
    }

    /// The model to send the screen ahead to; none once a budget is spent.
    fn warm(&self) -> Option<&Brain> {
        self.brain.as_ref().filter(|_| !matches!(self.live.budget(), mike::cost::Check::Refuse(_)))
    }

    fn models(&mut self) -> Result<std::rc::Rc<mike::endpoint::Models>, String> {
        if self.models.is_none() {
            self.models = Some(std::rc::Rc::new(mike::endpoint::Models::load()?));
        }
        Ok(self.models.clone().expect("just loaded"))
    }

    /// How to speak to Mike, for the person.
    fn about(&self, to: ListenTo) -> String {
        let (screen, name) = (&self.o.screen, &mike::settings::get().listen.name);
        match to {
            ListenTo::Key if self.by_itself => format!("Mike listens for screen “{screen}”. Press Enter and speak; it hears when you've finished ({}). q and Enter quits.", self.way.label()),
            ListenTo::Key => format!("Mike listens for screen “{screen}”. Press Enter, speak, press Enter. q and Enter quits."),
            ListenTo::Name => format!("The microphone is open, and Mike listens for screen “{screen}” to what starts with “{name}”. Enter takes your next words without it. q and Enter quits."),
            ListenTo::Anything => format!(
                "The microphone is open, and Mike takes everything it hears as said to it, for screen “{screen}”.{} q and Enter quits.",
                if self.brain.is_none() { "" } else { " What it isn't sure of goes to the model, with the text of the screen." }
            ),
        }
    }

    /// One command begun with the key; false when the person quits.
    fn key(&mut self) -> Result<bool, String> {
        print!("› ");
        let _ = std::io::stdout().flush();
        loop {
            match self.waited() {
                Typed::Down => break,
                Typed::Words(w) => {
                    self.typed(w);
                    return Ok(true);
                }
                Typed::Quit => return Ok(false),
                Typed::Switched => return Ok(true),
                Typed::Up { .. } | Typed::Cancel => {}
            }
        }
        // What's on screen is read while the person speaks, and sent ahead to
        // the model where that helps.
        let mut ahead = None;
        let models = self.by_itself.then(|| self.models()).transpose()?;
        let auto = models.as_deref().map(|m| (self.way, m));
        let warm = self.warm().cloned();
        let mut taken = record(&mut self.mic, &self.live.out, &self.keys, auto, None, self.way == mike::endpoint::Way::Patient, || ahead = Some(Ahead::start(&self.o.screen, warm.as_ref())))?;
        // The screen as it was read, for who goes on after a pause: nothing
        // has been done on it. And what was heard up to that pause, with how
        // much of it was speech.
        let mut screen: Option<(Context, u64)> = None;
        let mut before: Option<(usize, Heard)> = None;
        loop {
            let sound = match taken.how {
                How::Said if taken.sound.len() >= LEAST => taken.sound,
                How::Quit => return Ok(false),
                how => {
                    match how {
                        How::Said => {
                            // (One that ended by itself left it open.)
                            self.mic.stop();
                            println!("(too short to hear)");
                        }
                        How::Typed(w) => self.typed(w),
                        // (The next try finds it awake.)
                        How::Early => {
                            self.hold = Some(Instant::now() + Duration::from_secs(5));
                            return Ok(true);
                        }
                        How::Nobody => {
                            self.nobody(&taken.sound);
                            return Ok(true);
                        }
                        _ => println!("(cancelled)"),
                    }
                    self.live.out.show(Update::Idle);
                    return Ok(true);
                }
            };
            let mut warming = None;
            if let Some(ahead) = ahead.take() {
                match ahead.done() {
                    Ok((ctx, read, warms)) => {
                        self.hear_better();
                        self.ear.vocabulary(words_on(&ctx));
                        (screen, warming) = (Some((ctx, read)), warms);
                    }
                    Err(e) => {
                        self.mic.stop();
                        self.unread("", &e);
                        return Ok(true);
                    }
                }
            }
            let (ctx, read) = screen.clone().expect("read while the person spoke");
            let spoken = taken.open.as_ref().and_then(|r| r.ender.as_ref()).map_or(0, mike::endpoint::Ender::spoken);
            // (Nothing more was said after words that couldn't be all.)
            let waited = before.take().filter(|(n, _)| taken.open.is_some() && *n == spoken);
            let (heard, waited) = match waited {
                Some((_, heard)) => (heard, true),
                None => (self.ear.hear(&sound)?, false),
            };
            let timings = Timings { sound: taken.first.unwrap_or(0), hear: heard.ms, read, ..Default::default() };
            let Some(goes) = taken.open.take() else {
                self.act(&sound, &heard, ctx, timings, taken.ended, warming, None, &Gate::closed());
                return Ok(true);
            };
            if !waited && mike::tongue::leaves_open(&heard.text) {
                println!("waits  “{}” can't be all", heard.text);
                taken = goes.goes_on(&mut self.mic, &self.live.out, &self.keys, false, &heard.text)?;
                before = Some((spoken, heard));
                continue;
            }
            // While Mike works out what to do, it listens whether the person
            // goes on.
            let level = goes.ender.as_ref().map_or(0.0, mike::endpoint::Ender::level);
            let mut watch = Watch::new(&*self.models()?, level)?;
            let (along, mut at) = (self.mic.along(), goes.fed);
            let mut since = move || {
                let more = along.since(at);
                at += more.len();
                more
            };
            let mut went_on = watch.hears(&since())?;
            if !went_on {
                if self.live.out.tone(Tone::Stopped) && self.hears_itself() {
                    watch.without_tone();
                }
                // (The person sees that the microphone is open still.)
                let (along, out) = (self.mic.along(), self.live.out.clone());
                out.microphone(Some(Microphone::Open));
                let gate = Gate::new(move || {
                    along.stop();
                    out.microphone(None);
                });
                let shows = self.live.out.clone();
                went_on = std::thread::scope(|s| {
                    s.spawn(|| {
                        // (Seen at once, and not when the model has answered.)
                        if watch.along(&gate, since) {
                            shows.show(Update::Listening { words: heard.text.clone() });
                        }
                    });
                    let went_on = self.act(&sound, &heard, ctx, timings, taken.ended, warming, None, &gate);
                    gate.begins();
                    went_on
                });
            }
            self.live.out.microphone(None);
            if !went_on {
                // (Shut already, unless both came at the same moment.)
                if self.mic.is_recording() {
                    self.mic.stop();
                }
                return Ok(true);
            }
            println!("goes on after “{}”", heard.text);
            taken = goes.goes_on(&mut self.mic, &self.live.out, &self.keys, true, &heard.text)?;
        }
    }

    /// What the person does next. Mike lets go of the microphone meanwhile,
    /// once it has said what it was saying: a headset goes back to music
    /// mode, which cuts off what it plays for a moment.
    fn waited(&mut self) -> Typed {
        while self.mic.is_held() {
            if let Some(typed) = self.keys.within(Duration::from_millis(100)) {
                return typed;
            }
            if !self.live.out.is_speaking() && self.hold.is_none_or(|until| until <= Instant::now()) {
                self.mic.let_go();
                self.hold = None;
            }
        }
        self.keys.next()
    }

    /// The key was used and nobody spoke, or the microphone didn't hear it:
    /// the person is told which one that is.
    fn nobody(&self, sound: &[f32]) {
        if self.mic.is_away() {
            return self.no_microphone();
        }
        let loudest = sound.iter().fold(0f32, |most, s| most.max(s.abs()));
        let through = self.mic.called().map(|m| {
            let chosen = mike::settings::get().listen.microphone != "default";
            if chosen {
                format!(" The microphone is “{m}”; if that is the wrong one, open Mike's settings and choose another.")
            } else {
                format!(" The microphone is “{m}”; if that is the wrong one, right-click the speaker in Deskbar and choose another.")
            }
        }).unwrap_or_default();
        println!("(nobody spoke in {:.1} s; the loudest was {:.0} dB){through}", sound.len() as f32 / sound::RATE as f32, 20.0 * loudest.max(1e-6).log10());
        self.live.out.tone(Tone::Failed);
        self.live.out.show(Update::Failed { said: "I heard nobody speak.".into() });
        self.live.out.notice(&format!("I heard nobody speak.{through}"));
    }

    /// The microphone that Mike's settings name isn't connected.
    fn no_microphone(&self) {
        let said = "The microphone chosen in Mike's settings isn't connected.";
        println!("({said})");
        self.live.out.tone(Tone::Failed);
        self.live.out.show(Update::Failed { said: said.into() });
        self.live.out.notice(&format!("{said} Mike hears nothing until it is, or until you choose another there."));
    }

    /// Whether the microphone hears what Mike says and plays. Olo's voice
    /// service takes out what its own output plays; an output chosen for
    /// Mike alone may be another.
    fn hears_itself(&self) -> bool {
        !self.mic.cancels_echo() || mike::settings::get().feedback.speaker != "default"
    }

    /// The screen can't be read, so nothing can be done on it, with what was
    /// `said` where that is known. It may come back: Mike goes on.
    fn unread(&self, said: &str, e: &str) {
        println!("failed the screen can't be read: {e}");
        let came = "The screen can't be read.".to_owned();
        self.live.out.tone(Tone::Failed);
        self.live.out.show(Update::Failed { said: came.clone() });
        self.live.out.tell(Told { did: Some(Did { said: said.to_owned(), came, failed: true, ..Did::default() }), ..Told::default() });
    }

    /// Does what was typed, as if heard. What Mike was saying ends, as it
    /// does for words said.
    fn typed(&mut self, words: String) {
        self.live.out.quiet();
        let start = Instant::now();
        match Ahead::start(&self.o.screen, self.warm()).done() {
            Ok((ctx, read, warming)) => {
                self.act(&[], &Heard { text: words, language: None, ms: 0 }, ctx, Timings { read, ..Default::default() }, start, warming, None, &Gate::closed());
            }
            Err(e) => self.unread(&words, &e),
        }
    }

    /// Does what was heard, keeping its recording if the person wants that.
    /// Typed, it has no sound, and a question about it opens the microphone
    /// only at the key. True when nothing was done, as the person went on
    /// ([`command`]).
    #[allow(clippy::too_many_arguments)]
    fn act(&mut self, sound: &[f32], heard: &Heard, ctx: Context, timings: Timings, ended: Instant, warming: Option<std::thread::JoinHandle<()>>, by: Option<By>, gate: &Gate) -> bool {
        self.n += 1;
        let kept = self.keep.as_ref().filter(|_| !sound.is_empty()).and_then(|dir| {
            let name = journal::recording_name(journal::now(), self.n);
            sound::write(&dir.join(&name), sound).map_err(|e| eprintln!("mike: the recording couldn't be kept: {e}")).ok().map(|()| name)
        });
        let auto = self.models.as_deref().filter(|_| !sound.is_empty() && (self.by_itself || by.is_some())).map(|m| (self.way, m));
        let (mic, ear, out, keys) = (&mut self.mic, &mut self.ear, &self.live.out, &self.keys);
        let mut yes = |q: &str| yes_aloud(q, mic, ear, out, keys, auto);
        let went_on = command(self.o, &self.live, &self.screen, heard, ctx, timings, ended, warming, &mut yes, kept.clone(), by, gate);
        if went_on {
            // (The whole of it gets a recording of its own.)
            self.n -= 1;
            if let (Some(dir), Some(name)) = (&self.keep, &kept) {
                journal::drop_recording(dir, name);
            }
            return true;
        }
        if self.o.window {
            self.keys.forget_taps();
        }
        false
    }

    /// The microphone, after a command: a question shut it, and what it
    /// heard meanwhile may be Mike's own sounds.
    fn listen_again(&mut self, open: &mut Open) {
        if !self.mic.is_recording() {
            self.mic.start();
            open.reset();
        } else if self.hears_itself() {
            self.mic.take(0, Duration::ZERO);
            open.reset();
        }
    }

    /// Listens with the microphone open until the person quits (false) or
    /// what Mike listens to changes (true). Words that aren't for Mike go no
    /// further than here: they aren't shown, kept, written down or sent.
    fn open(&mut self, to: ListenTo) -> Result<bool, String> {
        /// Mike's own sounds reach the microphone up to this long after.
        const RINGS: Duration = Duration::from_millis(150);
        let name = &mike::settings::get().listen.name;
        let models = self.models()?;
        let mut open = Open::new(&models, self.way)?;
        let out = self.live.out.clone();
        // The words on the screen aren't known yet when the name is heard.
        self.ear.vocabulary(vec![name.clone()]);
        self.mic.start();
        // The person called Mike, or pressed the key: the next words are for it.
        let mut called: Option<Expect> = None;
        let mut tone_due = false;
        let mut now_said: Option<Utterance> = None;
        let mut spoke: Option<Instant> = None;
        let (mut mine, mut others) = (0, 0);
        let mut away = false;
        let go_on = loop {
            let gone = self.mic.is_away();
            if gone && !away {
                self.no_microphone();
            }
            away = gone;
            match self.keys.typed() {
                Some(Typed::Quit) => break false,
                Some(Typed::Words(w)) => {
                    out.answered();
                    (called, now_said) = (None, None);
                    self.typed(w);
                    self.listen_again(&mut open);
                    open.reset();
                }
                Some(Typed::Cancel) => {
                    open.reset();
                    (called, now_said) = (None, None);
                    out.show(Update::Idle);
                }
                Some(Typed::Down) => {
                    out.quiet();
                    self.mic.take(0, Duration::ZERO);
                    open.reset();
                    now_said = None;
                    (called, tone_due) = (Some(Expect::after(By::Key, Instant::now())), true);
                    out.show(Update::Listening { words: String::new() });
                }
                Some(Typed::Up { .. } | Typed::Switched) | None => {}
            }
            if out.to() != Some(to) {
                break true;
            }
            if !open.speaking() && self.hear_better() {
                self.ear.vocabulary(vec![name.clone()]);
            }
            if std::mem::take(&mut tone_due) && !open.speaking() {
                out.tone(Tone::Listening);
            }
            let speaking = out.is_speaking();
            if speaking {
                spoke = Some(Instant::now());
            }
            // While nobody speaks, a tenth of a second at a time is enough.
            let sound = self.mic.take(if open.speaking() { sound::RATE as usize / 50 } else { sound::RATE as usize / 10 }, Duration::from_millis(200));
            let came = Instant::now();
            // Where nothing takes Mike's own sounds out of the microphone's,
            // it doesn't listen while it makes them.
            let just = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < RINGS);
            if self.hears_itself() && (just(spoke) || (just(out.toned()) && !open.speaking())) {
                open.reset();
                if now_said.take().is_some_and(|u| u.shown) {
                    out.show(Update::Idle);
                }
                out.microphone(Some(Microphone::Waiting));
                continue;
            }
            open.push(&sound);
            while out.to() == Some(to) {
                match open.step()? {
                    Step::More => break,
                    Step::Began => {
                        let began = came - open.behind();
                        let expected = called.filter(|e| e.takes(began)).or_else(|| out.replied().filter(|e| e.takes(began))).map(|e| e.by);
                        let then = Then {
                            to,
                            named: false,
                            expected,
                            over_mike: speaking || spoke.is_some_and(|t| t + RINGS > began),
                            job_runs: !self.live.jobs.is_empty(),
                            wants_yes: matches!(self.live.jobs.waiting(), Some((_, Waiting::Yes))),
                        };
                        let shown = expected.is_some() || (to == ListenTo::Anything && !then.over_mike);
                        if shown {
                            open.takes_time();
                            out.show(Update::Listening { words: String::new() });
                        }
                        now_said = Some(Utterance { then, next: None, ahead: None, shown, screen: None, before: None });
                    }
                    Step::Early => {
                        let Some(u) = &mut now_said else { continue };
                        // Over Mike's voice its name counts in `anything` too.
                        if u.then.expected.is_none() && (to == ListenTo::Name || u.then.over_mike) {
                            let sound = open.sound().to_vec();
                            let text = self.ear.hear(&sound)?.text;
                            let start = open::begins(&text, name, u.then.takes_stop());
                            match if start == Start::No && name_alone(&mut self.ear, &mut open, &sound, &text, name, 3)? { Start::Named } else { start } {
                                Start::Named => {
                                    (u.then.named, u.shown, u.next) = (true, true, open::next_word(&text, name));
                                    open.takes_time();
                                    out.quiet();
                                    out.show(Update::Listening { words: String::new() });
                                }
                                Start::Perhaps => continue,
                                // (The whole of it may still have the name.)
                                Start::No if to == ListenTo::Anything => continue,
                                Start::No => {
                                    now_said = None;
                                    others += 1;
                                    open.drop_it();
                                    continue;
                                }
                            }
                        }
                        // Said to Mike by its name or the key: the screen can
                        // go ahead to the model too.
                        let sure = u.then.named || matches!(u.then.expected, Some(By::Name | By::Key));
                        u.ahead = Some(Ahead::start(&self.o.screen, self.warm().filter(|_| sure)));
                    }
                    Step::Nothing => {
                        if now_said.take().is_some_and(|u| u.shown) {
                            out.show(Update::Idle);
                        }
                    }
                    Step::Ended(sound) => {
                        let ended = came - open.behind();
                        let Some(mut u) = now_said.take() else { continue };
                        if u.shown && u.ahead.is_none() && u.screen.is_none() {
                            u.ahead = Some(Ahead::start(&self.o.screen, None));
                        }
                        let (spoken, level) = open.spoken();
                        // (Nothing more was said after words that couldn't be all.)
                        let before = u.before.take().filter(|(n, _)| *n == spoken);
                        let waited = before.is_some();
                        let mut heard = before.map_or_else(|| self.ear.hear(&sound), |(_, heard)| Ok(heard))?;
                        let as_heard = heard.clone();
                        if to == ListenTo::Name && !u.then.named && open::called(&heard.text, name).is_none() {
                            // Words Mike waits for shouldn't wait long
                            // themselves, and an answer or “stop” not at all.
                            let times = match u.then.expected {
                                None if u.then.is_stop(&heard.text) => 0,
                                None => 3,
                                Some(_) if mike::ask::answer(&heard.text).is_none() && mike::control::control(&heard.text).is_none() => 1,
                                Some(_) => 0,
                            };
                            u.then.named = times > 0 && name_alone(&mut self.ear, &mut open, &sound, &heard.text, name, times)?;
                        }
                        heard.text = open::with_name(&heard.text, name, u.next.as_deref());
                        let (words, by) = match open::judge(&heard.text, name, &u.then) {
                            Meant::Command(words, by) => (words, by),
                            Meant::Hush => {
                                mine += 1;
                                out.quiet();
                                println!("mike   stopped talking");
                                if u.shown {
                                    out.show(Update::Idle);
                                }
                                continue;
                            }
                            Meant::Called => {
                                out.quiet();
                                (called, tone_due) = (Some(Expect::after(By::Name, ended)), true);
                                out.show(Update::Listening { words: String::new() });
                                continue;
                            }
                            other => {
                                others += 1;
                                if other == Meant::YesWithoutName {
                                    println!("mike   a yes counts only as “{name}, yes” now");
                                }
                                if u.shown {
                                    out.show(Update::Idle);
                                }
                                continue;
                            }
                        };
                        heard.text = words;
                        let patient = self.way == mike::endpoint::Way::Patient;
                        if patient && !waited && mike::tongue::leaves_open(&heard.text) {
                            println!("waits  “{}” can't be all", heard.text);
                            out.quiet();
                            out.show(Update::Listening { words: heard.text });
                            open.goes_on(false);
                            (u.shown, u.before) = (true, Some((spoken, as_heard)));
                            now_said = Some(u);
                            continue;
                        }
                        called = None;
                        out.answered();
                        out.quiet();
                        let rang = out.tone(Tone::Stopped);
                        let mut warming = None;
                        if u.screen.is_none() {
                            match u.ahead.take().unwrap_or_else(|| Ahead::start(&self.o.screen, None)).done() {
                                Ok((ctx, read, warms)) => (u.screen, warming) = (Some((ctx, read)), warms),
                                // The microphone stays open: the screen may come back.
                                Err(e) => {
                                    mine += 1;
                                    self.unread(&heard.text, &e);
                                    self.listen_again(&mut open);
                                    continue;
                                }
                            }
                        }
                        let (ctx, read) = u.screen.clone().expect("just read");
                        let timings = Timings { hear: heard.ms, read, ..Default::default() };
                        let went_on = if patient {
                            // While Mike works out what to do, it listens
                            // whether the person goes on.
                            let mut watch = Watch::new(&models, level)?;
                            if rang && self.hears_itself() {
                                watch.without_tone();
                            }
                            let (along, mut at, mut first) = (self.mic.along(), 0, open.after());
                            let mut since = move || {
                                let more = along.since(at);
                                at += more.len();
                                [std::mem::take(&mut first), more].concat()
                            };
                            let gate = Gate::new(|| {});
                            watch.hears(&since())?
                                || std::thread::scope(|s| {
                                    s.spawn(|| {
                                        // (Seen at once, and not when the model has answered.)
                                        if watch.along(&gate, since) {
                                            out.show(Update::Listening { words: heard.text.clone() });
                                        }
                                    });
                                    let went_on = self.act(&sound, &heard, ctx, timings, ended, warming, Some(by), &gate);
                                    gate.begins();
                                    went_on
                                })
                        } else {
                            self.act(&sound, &heard, ctx, timings, ended, warming, Some(by), &Gate::closed())
                        };
                        if went_on {
                            println!("goes on after “{}”", heard.text);
                            out.show(Update::Listening { words: heard.text });
                            open.goes_on(true);
                            u.shown = true;
                            now_said = Some(u);
                            continue;
                        }
                        mine += 1;
                        self.listen_again(&mut open);
                    }
                }
            }
            let now = Instant::now();
            if called.is_some_and(|e| now > e.until) && !open.speaking() {
                called = None;
                out.show(Update::Idle);
            }
            let for_mike = called.is_some() || now_said.as_ref().is_some_and(|u| u.shown) || out.replied().is_some_and(|e| e.takes(now));
            out.microphone(Some(if for_mike { Microphone::Open } else { Microphone::Waiting }));
        };
        self.mic.stop();
        out.microphone(None);
        let shut = !go_on || out.to() == Some(ListenTo::Key);
        println!("{}Of {} things it heard someone say, Mike took {mine}.", if shut { "The microphone is shut. " } else { "" }, mine + others);
        Ok(go_on)
    }
}

fn bench(o: &Options) -> Result<(), String> {
    let mut ear = load_ear()?;
    for file in &o.words {
        let sound = sound::read(Path::new(file))?;
        let mut times = Vec::new();
        let mut text = String::new();
        for _ in 0..5 {
            let h = ear.hear(&sound)?;
            times.push(h.ms);
            text = h.text;
        }
        times.sort();
        println!("{file}\t{:.2} s\t{} ms median ({}..{})\t{text}", sound.len() as f32 / sound::RATE as f32, times[2], times[0], times[4]);
    }
    Ok(())
}

fn eval(o: &Options) -> Result<(), String> {
    use mike::eval::{self, Contender};
    let file = PathBuf::from(o.words.first().map_or("tests/eval/commands.json", String::as_str));
    let models = o.models.clone().unwrap_or_else(|| "claude-haiku-5-5/off,claude-haiku-5-5,claude-sonnet-5-6,claude-opus-5-6".into());
    let contenders = models.split(',').map(Contender::parse).collect::<Result<Vec<_>, _>>()?;
    println!("{} contenders, {} runs, at most ${:.2}", contenders.len(), o.runs, o.budget);
    let results = eval::run(&file, &contenders, o.runs, o.budget, &mut |r| {
        println!("{} {:>5} ms  {:<32} “{}” → {}", if r.right { "✓" } else { "✗" }, r.ms, r.contender, r.said, r.got);
    })?;
    println!("\n{}", eval::summary(&results, &contenders));
    println!("spent ${:.3}", results.iter().map(|r| r.cost).sum::<f64>());
    let out = PathBuf::from("work").join(format!("eval-{}.json", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())));
    let _ = std::fs::create_dir_all("work");
    std::fs::write(&out, serde_json::to_string_pretty(&results).unwrap_or_default()).map_err(|e| e.to_string())?;
    println!("each answer: {}", out.display());
    Ok(())
}

fn load_ear() -> Result<Ear, String> {
    let model = Ear::find_model()?;
    let ear = Ear::load(&model)?;
    eprintln!(
        "speech model {} ({}) loaded in {} ms, warmed in {} ms, {} threads",
        model.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
        ear.about,
        ear.ms_load,
        ear.ms_warm,
        ear.threads
    );
    Ok(ear)
}

/// Names the person may say: the focused window's menu labels and widget
/// names, and the apps.
fn words_on(ctx: &Context) -> Vec<String> {
    let mut words: Vec<String> = ctx.menus.entries.iter().filter(|e| e.enabled).map(|e| e.label.trim_end_matches('…').to_owned()).collect();
    if let Some(t) = &ctx.focused {
        words.extend(t.nodes.iter().filter(|n| n.clickable || n.role == "Button").filter_map(|n| n.name.clone()));
    }
    words.extend(ctx.apps.iter().map(|a| a.name.clone()));
    words.sort();
    words.dedup();
    words.truncate(200);
    words
}

/// The guard's question on the terminal, for a single command; with no
/// terminal, the answer is no.
fn on_terminal(question: &str) -> Answer {
    if !std::io::stdin().is_terminal() {
        return Answer::no("no one at a terminal");
    }
    println!("  {question}");
    ask::settle(|_| {
        print!("  yes or no › ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let n = std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        Ok((n > 0).then_some(line))
    })
}

/// What was heard, done: words for Mike or a job, else the fast path, else
/// the operator, which may hand work to the worker or pass words to a job.
#[allow(clippy::too_many_arguments)]
fn command(
    o: &Options,
    live: &Live,
    screen: &Screen,
    heard: &Heard,
    ctx: Context,
    mut ms: Timings,
    start: Instant,
    warming: Option<std::thread::JoinHandle<()>>,
    yes: &mut dyn FnMut(&str) -> Answer,
    recording: Option<String>,
    by: Option<By>,
    gate: &Gate,
) -> bool {
    let dry = Dry(screen);
    let plain: &dyn Desk = if o.dry_run { &dry } else { screen };
    // What a dry run does isn't done, so there is nothing to take back.
    let of = live.next_command();
    live.did.saw(&ctx);
    if !live.conversation.lock().unwrap().is_private() {
        mike::hand::saw(&ctx);
    }
    let watched = Watched::new(plain, &if o.dry_run { Default::default() } else { live.did.clone() }, &of, Some(ctx.clone()));
    let shown = Shown { desk: &watched, out: &live.out, last: Mutex::new(Some(ctx.clone())), gate };
    let desk: &dyn Desk = &shown;
    println!("heard  “{}”{}{}", heard.text, heard.language.as_deref().map(|l| format!(" ({l})")).unwrap_or_default(), if heard.ms > 0 { format!(" in {} ms", heard.ms) } else { String::new() });
    // What Mike is known to hear wrong is put right before anything reads
    // it. What was typed is as it was meant.
    let (text, corrected) = if heard.ms > 0 { mike::corrections::now().corrected(&heard.text, &ctx, by != Some(By::Anything)) } else { (heard.text.clone(), Vec::new()) };
    if !corrected.is_empty() {
        println!("meant  “{text}”");
    }
    let as_heard = heard.text.as_str();
    let heard = &Heard { text, ..heard.clone() };
    let mut entry = Entry { said: heard.text.clone(), corrected: corrected.clone(), language: heard.language.clone(), recording, by: by.map(|b| b.name().to_owned()), ..Default::default() };
    if heard.text.is_empty() {
        println!("  (nothing)");
        live.out.show(Update::Idle);
        return false;
    }
    if gate.went_on() {
        return true;
    }
    live.out.heard(&heard.text);
    live.out.show(Update::Deciding { words: heard.text.clone() });
    let decide = Instant::now();
    let mut came = String::new();
    // Whom the person wants asked for this one, and what it is trouble with.
    let instead = live.instead(&heard.text);
    let mut stuck: Option<(mike::trouble::What, bool)> = None;
    // A mark stands at the end of this command.
    let mut points = false;
    // The guard's question: shown, asked the way `yes` does, and kept with
    // its answer for the journal.
    let mut asked = Vec::new();
    let said_no = std::cell::Cell::new(false);
    let mut ask = |question: &str, shown: &str, about: String| {
        if !gate.begins() {
            return false;
        }
        live.out.show(Update::Ask { id: 0, question: format!("{shown} {}", live.out.yes_or_no()), yes_or_no: true });
        let answer = yes(question);
        live.out.show(Update::AskGone);
        match &answer {
            Answer { yes: true, .. } => println!("  yes"),
            Answer { note: None, .. } => println!("  no"),
            Answer { note: Some(why), .. } => println!("  held back: {why}"),
        }
        said_no.set(!answer.yes && answer.note.is_none());
        asked.push(journal::Asked { question: about, yes: answer.yes, note: answer.note });
        answer.yes
    };
    // Names that may have been misheard. What was typed is as it was meant.
    let unsure = if heard.ms > 0 && mike::settings::get().act.ask_before.contains(&mike::settings::Guarded::Name) { live.unsure(&heard.text, &ctx) } else { Vec::new() };
    let mut confirm = |action: &Action, reason: &str| {
        // “chooses File ▸ Move to Trash…” ends its sentence already.
        let what = reason.trim_end_matches('…');
        let what = if unsure.is_empty() { format!("This {what}.") } else { format!("This {what}, and I don't know the name {}.", names::listed(&unsure.iter().map(|u| u.heard.clone()).collect::<Vec<_>>())) };
        let yes = ask(&format!("{what} Go ahead?"), &what, format!("{}: it {reason}", action.describe()));
        if yes {
            live.knows(unsure.iter().map(|u| u.heard.clone()));
        }
        yes
    };
    // “Open Mailroom”, while a job waits for an answer, is said to Mike: the
    // person may need it to give the answer. The job goes on waiting.
    let opens = !o.model_only && matches!(live.jobs.waiting(), Some((_, Waiting::Answer))) && control::control(&heard.text).is_none() && fast::opens(&heard.text, &ctx);
    // Yes or no to what Mike asked after a second try, or about a name that
    // a model found out. Any other words end that, and a job that waits for an answer goes first.
    let again = live.tries.lock().unwrap().asks().filter(|_| by != Some(By::Anything) && live.jobs.waiting().is_none());
    let again = match control::control(&heard.text) {
        Some(Control::Yes) => again.map(|p| (p, true)),
        Some(Control::No) => again.map(|p| (p, false)),
        _ => None,
    };
    // What the command before this one had Mike note, for “undo that”; and
    // what this one tells it to. Of all that is said near an open
    // microphone, only what is to be remembered in so many words.
    let noted = std::mem::take(&mut *live.noted.lock().unwrap());
    // What the person told Mike before: what of it has to do with this, or
    // what they want forgotten.
    let remembers_on = mike::settings::get().memory.told;
    let forgets = if o.model_only { Vec::new() } else { mike::memo::forgets(&heard.text, &mike::told::now()) };
    let mut given = Vec::new();
    // What is noted, forgotten or gone by, for the window and the journal.
    let mut memory: Vec<mike::window::Memory> = Vec::new();
    // Nothing of it is written down but what it cost.
    let mut quiet = false;
    // What the diary says came of it, when it is worth its words.
    let mut worth: Option<String> = None;
    // The only thing a model did for it.
    let mut only: Option<Action> = None;
    let mut title = String::new();
    let tells = if o.model_only { None } else { mike::told::says(&heard.text, &ctx.apps, &mike::told::now()) }.filter(|t| by != Some(By::Anything) || t.asked());
    // What needs no model is done at once, unless the person went on already.
    let at_once = control::control(&heard.text).is_some()
        || live.jobs.waiting().is_some()
        || tells.is_some()
        || forgets.len() == 1
        || (mike::memo::asks_to_remember(&heard.text) && mike::memo::is_secret(&heard.text));
    if at_once && !gate.begins() {
        *live.noted.lock().unwrap() = noted;
        return true;
    }
    if control::control(&heard.text) == Some(Control::Private) {
        // “Don't remember this”: neither what comes, nor what was said.
        entry.path = "told".into();
        let jobs = live.jobs.list().into_iter().map(|(id, ..)| id);
        let since = live.conversation.lock().unwrap().keep_private(jobs);
        mike::hand::clear();
        let undone = if noted.is_empty() || o.dry_run { Ok(String::new()) } else { mike::told::undo(&noted) };
        let undone = undone.and_then(|u| if o.dry_run { Ok(u) } else { live.diary.lock().unwrap().private(since).map(|()| u).map_err(|e| format!("the diary still has it: {e}")) });
        let struck = if o.dry_run { Ok(0) } else { journal::strike(|e| e.at >= since).map_err(|e| format!("the journal still has it: {e}")) };
        came = match undone.and(struck) {
            Ok(_) => PRIVATELY.into(),
            Err(e) => {
                entry.error = Some(e.clone());
                e
            }
        };
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
        live.out.say(&came, false);
    } else if let Some((asks, yes)) = again {
        entry.path = "told".into();
        let declined = || if o.dry_run { Ok(()) } else { asks.decline() };
        came = if yes { live.note(o, true, || asks.take(), &mut memory) } else { declined().map(|()| "Then I note nothing.".into()) }.unwrap_or_else(|e| {
            entry.error = Some(e.clone());
            e
        });
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
        live.out.say(if yes && entry.error.is_none() { "Noted." } else { &came }, false);
    } else if control::control(&heard.text) == Some(Control::Undo) && !noted.is_empty() {
        entry.path = "told".into();
        came = mike::told::undo(&noted).unwrap_or_else(|e| {
            entry.error = Some(e.clone());
            e
        });
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
        live.out.say(&came, false);
    } else if control::control(&heard.text) == Some(Control::Undo) {
        ms.decide = decide.elapsed().as_millis() as u64;
        entry.path = "undo".into();
        let act = Instant::now();
        let (job, of) = (live.did.last_job(), live.did.last_of());
        came = match o.dry_run {
            true => "A dry run undoes nothing.".into(),
            // (It stays what “undo that” is about.)
            false if live.out.controlled(&o.screen) => CONTROLLED.into(),
            false => mike::undo::undo(&live.did, plain),
        };
        if came == CONTROLLED {
            entry.path = "kept out".into();
        }
        if let Some(of) = of.filter(|_| came.starts_with("Undone")) {
            live.writes(|diary| diary.undone(&of));
        }
        // A job that goes on would build on what is no longer there.
        if let Some(job) = job.filter(|_| came.starts_with("Undone")) {
            live.jobs.send(job, Input::Words(format!("I had what you did on the screen undone. {came} Don't do it again unless I ask.")));
        }
        ms.act = act.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if came.starts_with("Undone") { Tone::Done } else { Tone::Failed });
        live.out.say(&came, false);
        entry.actions.push(came.clone());
    } else if let Some((what, path)) = if opens { None } else { live.on_reply(&heard.text).map(|w| (w, "reply")).or_else(|| Some((live.steer(&heard.text, &o.screen)?, "steer"))) } {
        ms.decide = decide.elapsed().as_millis() as u64;
        entry.path = path.into();
        println!("mike   {what}");
        // (Reading out, it says what was asked for, and not that it does.)
        if !live.out.is_speaking() {
            live.out.say(&what, false);
        }
        entry.actions.push(what.clone());
        came = what;
    } else if !o.model_only && tells.is_none() && mike::memo::asks_to_remember(&heard.text) && mike::memo::is_secret(&heard.text) {
        // (No model hears of it either.)
        entry.path = "told".into();
        quiet = true;
        came = mike::memo::NO_SECRETS.into();
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(Tone::Failed);
        live.out.say(&came, true);
    } else if let Some(tells) = tells {
        // “Remember that the lamp is Key Light.”
        entry.path = "told".into();
        came = match live.note(o, !matches!(tells, mike::told::Says::Forget { .. }), || tells.note(&heard.text), &mut memory) {
            Ok(answer) => answer,
            Err(e) => {
                entry.error = Some(e.clone());
                e
            }
        };
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
        live.out.say(&came, false);
        entry.actions.push(came.clone());
    } else if let [forget] = &forgets[..] {
        // “Forget that I don't like purple.”
        entry.path = "told".into();
        quiet = true;
        came = live.note(o, false, || mike::told::forget(&[forget.id]), &mut memory).unwrap_or_else(|e| {
            entry.error = Some(e.clone());
            e
        });
        ms.decide = decide.elapsed().as_millis() as u64;
        println!("mike   {came}");
        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
        if entry.error.is_none() && !o.dry_run {
            let asks = &mut |question: String| ask(&question, &question, question.trim_end_matches('?').to_owned());
            let also = live.also_in_diary(o, &heard.text, std::slice::from_ref(forget), asks, &mut memory);
            if !also.is_empty() {
                println!("mike  {also}");
            }
            came += &also;
        }
        live.out.say(if entry.error.is_none() { "Forgotten." } else { &came }, false);
    } else {
        let pointed = if o.model_only { None } else { fast::pointed(&heard.text, &ctx) };
        let plan = if o.model_only || pointed.is_some() { None } else { fast::plan(&heard.text, &ctx) };
        if (pointed.is_some() || plan.is_some()) && !gate.begins() {
            *live.noted.lock().unwrap() = noted;
            return true;
        }
        ms.decide = decide.elapsed().as_millis() as u64;
        // In front of an app the person keeps Mike out of, whose window the
        // screen left unread, only going elsewhere is left.
        let leaves = plan.as_ref().is_some_and(|p| p.actions().all(|a| matches!(a, Action::Run { .. } | Action::Does { .. } | Action::Focus { .. } | Action::Hide { .. } | Action::Arrange { .. })));
        if let Some(app) = ctx.kept_out().filter(|_| !leaves) {
            entry.path = "kept out".into();
            came = keeps_out(app);
            println!("mike   {came}");
            live.out.tone(Tone::Failed);
        } else if let Some(why) = plan.as_ref().and_then(|p| p.actions().next()).and_then(|a| refuses(a, &ctx.windows)) {
            // An app it only looks in: told before anything is asked.
            entry.path = "kept out".into();
            println!("mike   {why}");
            live.out.tone(Tone::Failed);
            live.out.say(&why, true);
            came = why;
        } else if let Some(p) = pointed {
            entry.path = "fast".into();
            println!("points {} · {} ms", p.words, ms.decide);
            entry.actions.push(format!("point: {}", p.words));
            came = p.words;
            live.out.tone(Tone::Done);
            live.out.say(&came, true);
            if let Some(mark) = p.mark {
                live.out.point(mark, &o.screen, ctx.clone());
                points = true;
            }
        } else if let Some(plan) = plan {
            entry.path = "fast".into();
            println!("fast   {} · {:.2} · {} ms", plan.why, plan.score, ms.decide);
            let mut done = Vec::new();
            // Each action of the plan is judged before it is done, where the
            // one before it put the keyboard: Return after the words of a
            // search is pressed in the search field.
            let mut at = std::borrow::Cow::Borrowed(&ctx);
            for action in plan.actions() {
                entry.actions.push(action.describe());
                let go = match guard::risky(action, &at) {
                    Some(reason) => confirm(action, &reason),
                    None => true,
                };
                if !go {
                    entry.path = "refused".into();
                    break;
                }
                match desk.act(action, Wait::Quick) {
                    Ok(acted) => {
                        ms.act += acted.ms;
                        if ms.to_first_action == 0 {
                            ms.to_first_action = start.elapsed().as_millis() as u64;
                        }
                        println!("done   {} in {} ms{}", action.describe(), acted.ms, if o.dry_run { " (dry run)" } else { "" });
                        if let Action::Set { target, .. } | Action::Click { target, .. } = action {
                            at = std::borrow::Cow::Owned(at.focusing(target));
                        }
                        if let Action::Does { app, .. } = action {
                            mike::hand::used(app);
                        }
                        done.push(mike::undo::doing(action, &ctx));
                    }
                    Err(e) => {
                        println!("failed {e}");
                        entry.error = Some(e);
                        break;
                    }
                }
            }
            let controlled = entry.error.as_deref() == Some(CONTROLLED);
            live.out.tone(if entry.error.is_none() && entry.path == "fast" { Tone::Done } else { Tone::Failed });
            if !o.dry_run && !done.is_empty() {
                live.look_after(&o.screen);
            }
            came = if done.is_empty() { "Nothing was done.".into() } else { format!("Done: {}.", done.join(", then ")) };
            if controlled {
                // (Mike heard it well, so it isn't asked about again.)
                entry.path = "kept out".into();
                came = if done.is_empty() { CONTROLLED.into() } else { format!("{came} {CONTROLLED}") };
                live.out.say(CONTROLLED, true);
            }
            // (Of the small ones only what an app does at once, and what was
            // asked about: a mail that was sent.)
            if !done.is_empty() && plan.actions().any(|a| matches!(a, Action::Does { .. }) || guard::risky(a, &ctx).is_some()) {
                worth = Some(live.out.told(&came));
            }
        } else if let Some((job, Waiting::Verdict(_))) = live.jobs.waiting() {
            // Words about a suggestion that waits (“a shorter one”) go to its job.
            entry.path = "steer".into();
            came = to_job(&live.jobs, job, &heard.text).unwrap_or_default();
            println!("mike   {came}");
        } else if let Some(words) = mike::memo::remembers(&heard.text).filter(|_| remembers_on && (o.fast_only || live.nobody(instead.as_deref()))) {
            // With nobody to ask, what is to be remembered in so many words
            // is noted all the same.
            entry.path = "told".into();
            came = live.note(o, true, || mike::told::remember(Memo { said: words, ..Memo::new() }, None), &mut memory).unwrap_or_else(|e| {
                entry.error = Some(e.clone());
                e
            });
            println!("mike   {came}");
            live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
            live.out.say(if entry.error.is_none() { "Noted." } else { &came }, false);
        } else if o.fast_only {
            entry.path = "none".into();
            println!("fast   no sure match ({} ms); the model path is off", ms.decide);
            came = "Nothing was done.".into();
        } else if let mike::cost::Check::Refuse(_) = live.budget() {
            entry.path = "over budget".into();
            came = live.budget().to_string();
            println!("mike   {came} The fast path still works.");
            live.out.tone(Tone::Failed);
            live.out.say(&came, true);
        } else if let Some(mut brain) = live.somebody(instead.as_deref(), &mut entry, &mut came) {
            if let check @ mike::cost::Check::Warn(_) = live.budget() {
                println!("mike   {check}");
            }
            entry.path = "model".into();
            let told = mike::told::now();
            given = if forgets.is_empty() { told.about(&heard.text, mike::memo::in_front(&ctx).as_deref(), &mike::settings::get().act.instructions, mike::memo::WITH_A_COMMAND) } else { forgets.clone() };
            brain.notes = [mike::memo::given(&given), Some(live.notes(&heard.text)).filter(|n| !n.is_empty())].into_iter().flatten().collect::<Vec<_>>().join("\n\n");
            for more in [mike::told::hints(&heard.text, &ctx, &told), mike::person::note(&heard.text, &ctx, &told), mike::hand::told(&heard.text, &ctx)].into_iter().flatten() {
                brain.notes = format!("{}\n\n{more}", brain.notes).trim_start().to_owned();
            }
            if by == Some(By::Anything) {
                brain.notes = format!("{}\n\n{}", brain.notes, mike::brain::OVERHEARD);
            }
            brain.notes = format!("{}\n\n{}", brain.notes, mike::cost::for_a_model(journal::now())).trim_start().to_owned();
            println!("model  {} at {} effort", brain.model, brain.effort);
            // The screen sent ahead must be in the cache before the call reads it.
            if let Some(w) = warming {
                let _ = w.join();
            }
            let decide = Instant::now();
            let before = decide.duration_since(start).as_millis() as u64;
            let mut out = brain.run(&heard.text, desk, &mut confirm, &mut |line| println!("  {line}"));
            // The person went on before anything was done: all of it is asked
            // again. What this cost counts all the same.
            if !gate.begins() {
                entry.ran(&brain.model, &out);
                entry.who = Some(mike::providers::called(&brain.provider).0);
                entry.ms_total = start.elapsed().as_millis() as u64;
                journal::add(entry.numbers_only());
                *live.noted.lock().unwrap() = noted;
                return true;
            }
            // (Nothing more than that, and nothing to ask.)
            only = match &out.steps[..] {
                [(action, Ok(_))] if out.error.is_none() && out.hand_off.is_none() && out.steer.is_none() && out.keep.is_none() && out.recalled.is_none() && out.point.is_none() => Some(action.clone()),
                _ => None,
            };
            if let Some(words) = out.said.take() {
                let (words, went) = mike::memo::went_by(&words, &given);
                out.said = Some(words).filter(|w| !w.is_empty());
                memory.extend(went.iter().map(gone_by));
            }
            entry.ran(&brain.model, &out);
            entry.who = Some(mike::providers::called(&brain.provider).0);
            ms.decide = out.ms_first_call.unwrap_or_else(|| decide.elapsed().as_millis() as u64);
            ms.act = out.steps.iter().filter_map(|(_, r)| r.as_ref().ok()).sum();
            if out.error.is_none() || !out.steps.is_empty() {
                ms.to_first_action = before + ms.decide + out.steps.first().and_then(|(_, r)| r.as_ref().ok()).copied().unwrap_or(0);
            }
            // What it did, also when it failed after that: the person sees
            // it, and the next command's model hears of it.
            let did = if entry.actions.is_empty() { String::new() } else { format!("Did: {}. ", entry.actions.join(", ")) };
            match &out.error {
                // (Mike heard it well, so it isn't asked about again.)
                None if out.said.as_deref() == Some(CONTROLLED) => {
                    println!("mike   {CONTROLLED}");
                    entry.path = "kept out".into();
                    live.out.tone(Tone::Failed);
                    live.out.say(CONTROLLED, true);
                    let before: Vec<String> = out.steps.iter().filter(|(_, r)| r.is_ok()).map(|(a, _)| a.describe()).collect();
                    came = if before.is_empty() { CONTROLLED.into() } else { format!("Did: {}. {CONTROLLED}", before.join(", ")) };
                }
                None => {
                    let mut said = out.said.clone().unwrap_or_default();
                    if let Some(mark) = out.point.clone() {
                        live.out.point(mark, &o.screen, shown.last.lock().unwrap().clone().unwrap_or_default());
                        points = true;
                    }
                    // (A job ends the operator's run: what is to be remembered
                    // in so many words beside it isn't lost.)
                    if let Some(words) = heard.text.split_inclusive(['.', '!', ';']).find_map(mike::memo::remembers).filter(|_| out.hand_off.is_some() && remembers_on) {
                        let _ = live.note(o, true, || mike::told::remember(Memo { said: words, ..Memo::new() }, None), &mut memory);
                    }
                    entry.recalled = out.recalled.iter().flat_map(|found| &found.lines).map(|l| l.id).collect();
                    if out.recalled.is_some() && out.hand_off.is_none() && out.keep.is_none() {
                        memory.extend(out.recalled.as_ref().map(looked));
                    }
                    if let Some(h) = &out.hand_off {
                        // A job about the wrong person costs money and may
                        // look right: a name that is new is said back first.
                        let nobody = worker(instead.as_deref()).err();
                        let right = nobody.is_some() || unsure.is_empty() || {
                            let as_heard = names::listed(&unsure.iter().map(|u| u.heard.clone()).collect::<Vec<_>>());
                            let meant = names::listed(&unsure.iter().map(|u| u.meant.clone().unwrap_or(u.heard.clone())).collect::<Vec<_>>());
                            let question = if meant == as_heard { format!("Did you say {as_heard}?") } else { format!("Did you mean {meant}?") };
                            ask(&question, &format!("I heard “{}”. {question}", heard.text.trim()), format!("the name {as_heard}{}", if meant == as_heard { String::new() } else { format!(", or {meant}") }))
                        };
                        if let Some(t) = nobody {
                            println!("failed {}", t.whole());
                            live.out.tone(Tone::Failed);
                            said = t.to_string();
                            live.out.say(&said, true);
                            entry.failed(&t);
                            stuck = Some((t.what, true));
                        } else if !right {
                            entry.path = "refused".into();
                            said = "Then I start nothing. Say it again, please.".into();
                            println!("mike   {said}");
                            live.out.say(&said, true);
                        } else if o.dry_run {
                            println!("job    (dry run) would hand over: {} ({:?})", names::mended(&h.title, &unsure), h.kind);
                        } else {
                            live.knows(unsure.iter().map(|u| u.meant.clone().unwrap_or(u.heard.clone())));
                            let h = &HandOff { task: names::mended(&h.task, &unsure), title: names::mended(&h.title, &unsure), kind: h.kind };
                            match live.start_job(o, &names::mended(&heard.text, &unsure), h, &ctx, instead.as_deref()) {
                                Ok((id, limits)) => {
                                    println!("job    {id}: {}", h.title);
                                    let limits = limits.map(|l| format!(" It may take {}.", mike::limits::told(&l))).unwrap_or_default();
                                    live.out.say(&format!("{}{}{limits}", h.title, if limits.is_empty() { "" } else { "." }), false);
                                    entry.job = Some(id);
                                    said = format!("Handed to job {id}: {}.{limits}", h.title);
                                    worth = Some(String::new());
                                    title.clone_from(&h.title);
                                }
                                Err(t) => {
                                    println!("failed {}", t.whole());
                                    live.out.tone(Tone::Failed);
                                    said = t.to_string();
                                    live.out.say(&said, true);
                                    entry.failed(&t);
                                    stuck = Some((t.what, true));
                                }
                            }
                        }
                    } else if let Some((job, words)) = &out.steer {
                        said = to_job(&live.jobs, *job, words).unwrap_or_default();
                        println!("mike   {said}");
                        live.out.say(&said, false);
                    } else if let Some(keep) = &out.keep {
                        let earlier = live.conversation.lock().unwrap().said();
                        let words = mike::memo::Heard { said: &heard.text, earlier: &earlier, overheard: by == Some(By::Anything), given: &given };
                        let asks = &mut |question: String| ask(&question, &question, question.trim_end_matches('?').to_owned());
                        let kept = live.keep(o, keep, &words, out.recalled.as_ref(), asks, &mut memory).unwrap_or_else(|e| {
                            entry.error = Some(e.clone());
                            e
                        });
                        quiet |= memory.iter().any(|m| m.what == "forgotten");
                        // (A remark in a private conversation still gets an answer.)
                        let kept = if said.is_empty() && kept.is_empty() && !words.overheard { NOTES_NOTHING.into() } else { kept };
                        println!("said   {}", [said.as_str(), &kept].join(" ").trim());
                        live.out.tone(if entry.error.is_none() { Tone::Done } else { Tone::Failed });
                        // What it noted is there to read.
                        let short = if memory.is_empty() { kept.as_str() } else if quiet { "Forgotten." } else { "Noted." };
                        live.out.say(if said.is_empty() { short } else { &said }, entry.actions.is_empty() && !said.is_empty());
                        if said.is_empty() {
                            said = kept;
                        } else if !memory.iter().any(|m| m.change.is_some()) {
                            said = format!("{said} {kept}").trim_end().to_owned();
                        }
                    } else if out.no_diary {
                        said = live.without_diary(by == Some(By::Anything) || o.dry_run, &said_no, &mut |question| ask(question, question, "keeping a diary".into()));
                        println!("mike   {said}");
                        live.out.tone(Tone::Done);
                        live.out.say(&said, true);
                    } else if !said.is_empty() {
                        println!("said   {said}");
                        // With nothing done, what the model said is the answer.
                        live.out.tone(Tone::Done);
                        live.out.say(&said, entry.actions.is_empty());
                    }
                    // (Not a question about the diary itself: that would be
                    // found by the next one. Nor what only notes or points.)
                    let acted = !out.steps.is_empty();
                    let only = out.recalled.is_some() || out.no_diary || out.keep.is_some() || out.point.is_some() || out.steer.is_some() || by == Some(By::Anything);
                    // (What Mike refuses to remember it doesn't keep here either.)
                    let refused = matches!(out.keep, Some(mike::brain::Keep::Remember(_))) && !memory.iter().any(|m| m.what == "noted");
                    if worth.is_none() && entry.path == "model" && out.hand_off.is_none() && !refused && (acted || !only && !said.is_empty()) {
                        worth = Some(if said.is_empty() { live.out.told(did.trim()) } else { said.clone() });
                    }
                    came = did + &said;
                }
                Some(t) if remembers_on && out.steps.is_empty() && mike::memo::remembers(&heard.text).is_some() => {
                    println!("failed {}", t.whole());
                    let words = mike::memo::remembers(&heard.text).unwrap_or_default();
                    match live.note(o, true, || mike::told::remember(Memo { said: words, ..Memo::new() }, None), &mut memory) {
                        Ok(answer) => {
                            (entry.error, entry.trouble, came) = (None, None, answer);
                            live.out.tone(Tone::Done);
                            live.out.say("Noted.", false);
                        }
                        Err(e) => came = e,
                    }
                }
                Some(t) => {
                    println!("failed {}", t.whole());
                    live.out.tone(Tone::Failed);
                    // A kind Mike knows has a sentence of its own.
                    came = if t.what == mike::trouble::What::Other { format!("{did}Failed: {t}") } else { format!("{did}{t}") };
                    if t.what != mike::trouble::What::Other {
                        live.out.say(&t.to_string(), true);
                    }
                }
            }
        }
    }
    let failed = entry.error.is_some() || matches!(entry.path.as_str(), "refused" | "kept out" | "over budget" | "none");
    // Words the model took as not meant for it leave nothing behind.
    let overheard = by == Some(By::Anything) && !failed && came.trim().is_empty();
    // (The window has a line of its own for what was noted beside it.)
    let mut also: String = memory.iter().filter(|m| m.what == "noted" && !came.contains(&m.said)).map(|m| format!(" Noted: “{}”.", m.said)).collect();
    // The same wish as a moment ago, which Mike heard wrong then.
    let asks = live.tried(as_heard, heard, &entry, &came, failed || !points && memory.is_empty(), start, by).map(mike::again::Asks::Heard);
    // Or what a model found out before as well, which could have a name.
    let found = only.filter(|_| !failed && !o.model_only && !o.dry_run && by != Some(By::Anything) && !came.trim_end().ends_with(['?', '？']));
    let asks = asks.or_else(|| live.found(&heard.text, &found?, &ctx, &mut entry));
    if let Some(asks) = asks.filter(|_| !o.dry_run) {
        println!("asks   {}", asks.told());
        also += &format!(" {}", asks.told());
        memory.push(asks.offer());
    }
    live.out.show(match failed {
        true => Update::Failed { said: came.clone() },
        false if overheard => Update::Idle,
        false => Update::Done { said: format!("{came}{also}") },
    });
    // What it pointed at before was for before.
    if !overheard && !points {
        live.out.unpoint();
    }
    // (What was forgotten isn't told to the next command's model either.)
    let private = quiet || live.conversation.lock().unwrap().is_private();
    if !overheard && !quiet {
        live.conversation.lock().unwrap().add(&heard.text, &came);
    }
    if let Some(after) = shown.last.lock().unwrap().as_ref().filter(|_| !live.conversation.lock().unwrap().is_private()) {
        mike::hand::saw(after);
    }
    if !overheard && !private && !failed && !o.dry_run {
        let (talk, after) = (live.conversation.lock().unwrap().since(), shown.last.lock().unwrap().clone());
        let job = entry.job.map(|id| (id, title.as_str())).filter(|_| !title.is_empty());
        let turn = mike::diary::Turn { talk, said: &heard.text, came: worth.as_deref().unwrap_or_default(), job, of: &of, words: worth.is_some(), before: Some(&ctx), after: after.as_ref() };
        live.writes(|diary| diary.turn(&turn));
    }
    let total = start.elapsed().as_millis();
    println!("time   read {} · hear {} · decide {} · act {} · end of speech to action {} ms (all {total} ms)", ms.read, ms.hear, ms.decide, ms.act, ms.to_first_action);
    if !overheard {
        let cost = Some(mike::cost::entry_cost(&entry, &mike::settings::get().prices)).filter(|c| *c > 0.0);
        // (Not when it asked first: that time is the person's.)
        let first = Some(ms.to_first_action).filter(|ms| *ms > 0 && asked.is_empty());
        let trouble = stuck.or(entry.trouble.map(|what| (what, false))).and_then(|(what, jobs)| {
            let who = instead.unwrap_or_else(|| mike::providers::chosen_for(mike::settings::get(), jobs, mike::claude::has_credential()));
            told_trouble(what, who, jobs, &heard.text)
        });
        let model = entry.model.clone().filter(|_| !entry.calls.is_empty());
        live.out.tell(Told { did: Some(Did { said: heard.text.clone(), came, failed, path: entry.path.clone(), ms: first, model, cost, trouble, spoken: heard.ms > 0, corrected, memory: memory.clone() }), ..Told::default() });
    }
    entry.asked = asked;
    entry.ms = ms;
    entry.ms_total = total as u64;
    entry.told = given.iter().map(|m| m.id).filter(|id| *id != 0).collect();
    entry.went_by = memory.iter().map(|m| m.id).filter(|id| *id != 0).collect();
    if private {
        if let Some(sound) = &entry.recording {
            journal::drop_recording(&journal::recordings(), sound);
        }
        entry = entry.numbers_only();
    }
    journal::add(entry);
    // (With this one, now that the journal has it.)
    live.show_budget();
    false
}

/// `mike job WORDS… [--do] [--accept]`: hands the words to the worker, as
/// the operator would, and follows it. A question is answered on the
/// terminal; `--accept` puts each suggestion in, where the screen's focused
/// window is. The model is the settings' worker, or `MIKE_WORKER`.
fn job(o: &Options) -> Result<(), String> {
    let said = o.words.join(" ");
    let ctx = Screen::new(&o.screen).context()?;
    let (live, rx) = Live::new(true);
    let kind = if o.do_job { mike::jobs::Kind::Do } else { mike::jobs::Kind::Find };
    let h = HandOff { task: said.clone(), title: said.chars().take(40).collect(), kind };
    let (_, limits) = live.start_job(o, &said, &h, &ctx, None).map_err(|t| t.whole())?;
    if let Some(l) = limits {
        println!("It may take {}.", mike::limits::told(&l));
    }
    follow(&live, &rx, o.accept);
    Ok(())
}

/// Mike's voice and tones. Only `listen` loads the voice; until it has
/// loaded, and in `chat`, `say` and `hear`, Mike is silent.
#[derive(Clone)]
struct Out {
    voice: Arc<Mutex<Option<Arc<mike_voice::Voice>>>>,
    /// The language the person last spoke, for what Mike says back.
    lang: Arc<Mutex<Option<(&'static str, &'static str)>>>,
    /// The overlay on the screen Mike acts on (`listen` and `chat`).
    bar: Bar,
    /// Mike's window and whatever else follows it (`listen` only).
    windows: Option<Windows>,
    /// What Mike listens to (`listen` only).
    to: Arc<Mutex<Option<ListenTo>>>,
    /// The microphone's mark, as last shown.
    mark: Arc<Mutex<Option<Microphone>>>,
    /// What it last said, and when it last played a tone.
    saying: Arc<Mutex<Option<mike_voice::Speaking>>>,
    toned: Arc<Mutex<Option<Instant>>>,
    /// What it last asked, answered or offered: the next words may be a
    /// reply to that.
    reply: Arc<Mutex<Option<Replied>>>,
    /// The last answer, when it was a long one.
    long: Arc<Mutex<Option<Long>>>,
    /// Whether it points at something, and how often it has: a thread that
    /// follows an older mark lets go of it.
    pointing: Arc<Mutex<(u64, bool)>>,
    /// The person has control of Mike's screen in its window.
    controls: Arc<std::sync::atomic::AtomicBool>,
}

/// An answer of which more can be said or shown than was.
#[derive(Clone)]
struct Long {
    /// As it came, to show.
    shown: String,
    /// As it is said.
    all: String,
    /// What Mike didn't say of it.
    left: String,
    /// Its language.
    lang: &'static str,
}

/// Something Mike said that the person may reply to.
struct Replied {
    saying: Option<mike_voice::Speaking>,
    /// When it had been said (or shown, where Mike says nothing aloud).
    ended: Option<Instant>,
}

impl Default for Out {
    fn default() -> Out {
        Out { voice: Default::default(), lang: Default::default(), bar: Bar::none(), windows: None, to: Default::default(), mark: Default::default(), saying: Default::default(), toned: Default::default(), reply: Default::default(), long: Default::default(), pointing: Default::default(), controls: Default::default() }
    }
}

/// Said after the first sentences of a long answer.
const REST: &str = "The rest is on the screen.";
/// Said in place of what only the eye can make something of.
const TABLE: &str = "The table is on the screen.";
const CODE: &str = "The code is on the screen.";

/// How often the screen is read while a mark stands, so that it goes along
/// with what it is round.
const FOLLOW_MARK: Duration = Duration::from_millis(500);

impl Out {
    /// Starts the overlay on `screen`, unless the settings turn it off.
    fn start_bar(&mut self, screen: &str) {
        if mike::settings::get().feedback.overlay != mike::settings::Overlay::Off {
            self.bar = Bar::start(screen);
        }
    }

    /// Tells the window something the overlay doesn't show.
    fn tell(&self, mut told: Told) {
        if let Some(w) = &self.windows {
            if let Some(did) = &mut told.did {
                did.came = self.told(&did.came);
            }
            w.tell(told);
        }
    }

    /// The language of the person's last words, as [`mike::tongue`] and as
    /// [`mike::retell`] name it; before any, Olo's own.
    fn theirs(&self) -> (&'static str, &'static str) {
        self.lang.lock().unwrap().unwrap_or_else(mike::retell::olos)
    }

    /// `text`, in their language where it is one of Mike's own sentences.
    fn told(&self, text: &str) -> String {
        mike::retell::into(text, self.theirs().1)
    }

    /// Keeps a diary from now on, or none, and says so to the window.
    fn keeps_diary(&self, on: bool) -> Result<(), String> {
        mike::diary::keep(on)?;
        self.tell(Told { diary: Some(mike::diary::kept().name().into()), ..Told::default() });
        Ok(())
    }

    /// Tells the person something no command brought, in the window.
    fn notice(&self, text: &str) {
        self.tell(Told { notice: Some(self.told(text)), ..Told::default() });
    }

    /// Shows `update` on the overlay, and all of it in the window. A
    /// minimal overlay shows only what Mike hears and does, not jobs and
    /// their cards.
    fn show(&self, update: Update) {
        let update = match update {
            Update::Done { said } => Update::Done { said: self.told(&said) },
            Update::Failed { said } => Update::Failed { said: self.told(&said) },
            Update::Ask { id, question, yes_or_no } => Update::Ask { id, question: self.told(&question), yes_or_no },
            Update::Acting { doing } => Update::Acting { doing: mike::retell::doing(&doing, self.theirs().1) },
            Update::Job(job) => Update::Job(mike::overlay::Job { now: job.now.map(|n| mike::retell::doing(&self.told(&n), self.theirs().1)), ..job }),
            other => other,
        };
        if let Some(w) = self.windows.as_ref().filter(|_| !matches!(update, Update::Highlight(_) | Update::Mark(_))) {
            w.show(&update);
        }
        let minimal = mike::settings::get().feedback.overlay == mike::settings::Overlay::Minimal;
        let card = matches!(update, Update::Job(_) | Update::JobEnded(_) | Update::Suggestion(_) | Update::SuggestionGone(_) | Update::Answer(_) | Update::Ask { .. } | Update::Budget(_));
        if !(minimal && card) {
            self.bar.send(update);
        }
    }

    /// Points at `mark` on `screen`, last read as `before`, until the person
    /// clears it, uses it, or goes on to something else.
    fn point(&self, mark: Mark, screen: &str, before: Context) {
        let rect = |m: &Mark| mike::overlay::Rect { x: m.at.x, y: m.at.y, w: m.at.width, h: m.at.height };
        let n = {
            let mut now = self.pointing.lock().unwrap();
            *now = (now.0 + 1, true);
            self.show(Update::Mark(Some(rect(&mark))));
            now.0
        };
        let (out, screen) = (self.clone(), Screen::new(screen));
        std::thread::spawn(move || {
            let (mut mark, mut before) = (mark, before);
            loop {
                std::thread::sleep(FOLLOW_MARK);
                let read = screen.context();
                // (Held, so that it can't be cleared between here and there.)
                let mut now = out.pointing.lock().unwrap();
                if *now != (n, true) {
                    return;
                }
                match read.map(|ctx| (mark.look(&before, &ctx), ctx)) {
                    Ok((mike::point::Now::There(m), ctx)) => {
                        if m.at != mark.at {
                            out.show(Update::Mark(Some(rect(&m))));
                        }
                        (mark, before) = (m, ctx);
                    }
                    _ => {
                        now.1 = false;
                        out.show(Update::Mark(None));
                        return;
                    }
                }
            }
        });
    }

    /// Takes the mark away; whether there was one.
    fn unpoint(&self) -> bool {
        let mut now = self.pointing.lock().unwrap();
        if now.1 {
            now.1 = false;
            self.show(Update::Mark(None));
            return true;
        }
        false
    }

    /// Loads the voices the settings name for the languages the person
    /// speaks, on a thread of its own (about 1 s each). While one isn't here
    /// another for its language speaks; without any, Mike shows what it would
    /// have said. A voice the person chose, or one for a language that has a
    /// voice here already, is fetched, and speaks from then on.
    ///
    /// A service that the settings choose speaks in their place for as long
    /// as it can and no budget is `spent`.
    fn load(&self, spent: impl Fn() -> Option<mike::cost::Which> + Send + Sync + 'static) {
        let f = &mike::settings::get().feedback;
        if f.speech == Speech::Off && !f.sounds {
            return;
        }
        let folder = mike_voice::folder();
        mike_voice::clear_parts(&folder);
        let wanted: Vec<(Lang, String)> = voiced().map(|l| (l, voice_for(l))).collect();
        let instead = |l: Lang| mike_voice::KNOWN.iter().find(|k| k.lang == l && k.present(&folder)).map(|k| k.name.to_owned());
        let now: Vec<(Lang, String)> = wanted.iter().filter_map(|(l, name)| Some((*l, if mike_voice::here(name, &folder) { name.clone() } else { instead(*l)? }))).collect();
        let has = |l: Lang| now.iter().any(|(n, _)| *n == l);
        let (fetch, missing): (Vec<_>, Vec<_>) = wanted
            .iter()
            .filter(|(_, name)| !mike_voice::here(name, &folder))
            .map(|(l, name)| (*l, name.clone()))
            .partition(|(l, name)| f.speech != Speech::Off && mike_voice::known(name).is_some() && (has(*l) || chosen_voice(*l).is_some()));
        // (With no language chosen, only those that were fetched are meant.)
        if !missing.is_empty() && (now.is_empty() || !mike::settings::get().listen.languages.is_empty()) {
            eprintln!("mike: not here, so nothing is said aloud in that language: {}; `mike voices fetch` gets them", missing.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", "));
        }
        let options = move |voices| mike_voice::Options { voices, speed: f.speech_rate as f32, target: Some(f.speaker.clone()).filter(|s| s != "default"), ..Default::default() };
        let (voice, out) = (self.voice.clone(), self.clone());
        std::thread::spawn(move || {
            let reader = mike::voices::Reader::new(mike::settings::get(), move |said| out.notice(said), spent).map(|r| Arc::new(r) as Arc<dyn mike_voice::Elsewhere>);
            if let Some(r) = reader.as_ref().filter(|_| f.speech != Speech::Off) {
                r.soon();
            }
            let load = |voices| match mike_voice::Voice::load_with(&options(voices), reader.clone()) {
                Ok(v) => {
                    // (What is being said is said to its end.)
                    let before = voice.lock().unwrap().clone();
                    while before.as_ref().is_some_and(|b| b.is_playing()) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    *voice.lock().unwrap() = Some(Arc::new(v));
                }
                Err(e) => eprintln!("mike: no voice, so nothing is said aloud ({e})"),
            };
            load(now);
            let mut came = false;
            for (_, name) in &fetch {
                eprintln!("mike: fetching the voice {name}");
                match mike_voice::fetch(name, &folder, |_, _| ()) {
                    Ok(_) => came = true,
                    Err(e) => eprintln!("mike: the voice {name} couldn't be fetched ({e})"),
                }
            }
            if came {
                load(wanted.into_iter().filter_map(|(l, name)| Some((l, if mike_voice::here(&name, &folder) { name } else { mike_voice::KNOWN.iter().find(|k| k.lang == l && k.present(&folder))?.name.to_owned() }))).collect());
            }
        });
    }

    /// Mike's voice, once it has been loaded.
    fn voice(&self) -> Option<Arc<mike_voice::Voice>> {
        self.voice.lock().unwrap().clone()
    }

    /// Plays `tone`; whether it did.
    fn tone(&self, tone: Tone) -> bool {
        if mike::settings::get().feedback.sounds
            && let Some(v) = self.voice()
            && v.tone(tone)
        {
            *self.toned.lock().unwrap() = Some(Instant::now());
            return true;
        }
        false
    }

    /// Stops whatever Mike is saying: the person is about to speak. (And
    /// Mike after them.)
    fn quiet(&self) {
        if let Some(v) = self.voice() {
            v.quiet();
            if mike::settings::get().feedback.speech != Speech::Off {
                v.soon();
            }
        }
    }

    /// The person spoke `said`: what Mike says next is in that language,
    /// unless its own words are plainly in another. (The speech model
    /// names no language, so it is told from the words.) A yes or a no alone
    /// leaves it as it was.
    fn heard(&self, said: &str) {
        if let Some(l) = mike::tongue::goes_on_in(said) {
            *self.lang.lock().unwrap() = Some((l, mike::retell::code(l, said)));
        }
    }

    /// Says `text` aloud: an answer or a question (`answer`) unless speech is
    /// off, anything else only when it is always on. Of a long text the first
    /// sentences, and that the rest is on the screen ([`Out::read_out`] says
    /// it too). What it says, to wait for, when it says something.
    fn say(&self, text: &str, answer: bool) -> Option<mike_voice::Speaking> {
        let go = match mike::settings::get().feedback.speech {
            Speech::Off => false,
            Speech::Answers => answer,
            Speech::Always => true,
        };
        if text.trim().is_empty() {
            return None;
        }
        // Never by another language's voice.
        let told = self.told(text);
        let code = if told == text { mike::tongue::language_of(text) } else { None }.unwrap_or(self.theirs().0);
        let own = |sentence| mike::retell::into(sentence, mike::retell::code(code, &told));
        let text = &mike::markdown::aloud(&told, &own(TABLE), &own(CODE));
        let (first, rest) = mike::aloud::parts(text);
        if answer {
            let left = if go { rest } else { text };
            *self.long.lock().unwrap() = (!rest.is_empty() || mike::window::is_long(&told)).then(|| Long { shown: told.clone(), all: text.clone(), left: left.to_owned(), lang: code });
        }
        let first = if rest.is_empty() { first.to_owned() } else { format!("{first}\n{}", own(REST)) };
        let saying = self.voice().filter(|v| go && v.speaks(code)).map(|v| v.say(&first, code));
        if saying.is_some() {
            self.saying.lock().unwrap().clone_from(&saying);
        }
        if answer {
            let ended = saying.is_none().then(Instant::now);
            *self.reply.lock().unwrap() = Some(Replied { saying: saying.clone(), ended });
        }
        saying
    }

    /// Says all of the last long answer aloud, or what is `left` of it, as
    /// the person asks: also with speech off. None without such an answer.
    fn read_out(&self, left: bool) -> Option<String> {
        let long = self.long.lock().unwrap().clone()?;
        let text = Some(if left { long.left } else { long.all }).filter(|t| !t.is_empty())?;
        let Some(voice) = self.voice().filter(|v| v.speaks(long.lang)) else {
            return Some("I have no voice for that here.".into());
        };
        *self.saying.lock().unwrap() = Some(voice.say(&text, long.lang));
        Some("Reading it out.".into())
    }

    /// Has the window show the last long answer whole. None without such an
    /// answer.
    fn show_reply(&self) -> Option<String> {
        let long = self.long.lock().unwrap().clone()?;
        if !self.windows.as_ref().is_some_and(Windows::anyone) {
            return Some("I can show it only in my window, and that isn’t open.".into());
        }
        self.tell(Told { reply: Some(long.shown), ..Told::default() });
        Some("Here it is.".into())
    }

    /// Whether the person has control of `screen`, in Mike's window or in
    /// another program.
    fn controlled(&self, screen: &str) -> bool {
        self.controls.load(std::sync::atomic::Ordering::Acquire) || Screen::new(screen).is_controlled()
    }

    /// Gives the person control of Mike's screen in its window, or takes it
    /// back: how it stands then, for the person. None when there is nothing to
    /// take back.
    fn hand_over(&self, give: bool, screen: &str) -> Option<String> {
        // (A step Mike is in goes before, and the window may have to open.)
        const STEP: Duration = Duration::from_secs(6);
        const COMES: Duration = Duration::from_secs(5);
        const GOES: Duration = Duration::from_millis(1500);
        if self.controlled(screen) == give {
            return give.then(|| "You have control already.".into());
        }
        let window = self.windows.as_ref().is_some_and(Windows::anyone);
        if give && !window {
            return Some("I can give you control only in my window, and that isn’t open.".into());
        }
        let still = if give { mike::screen::still(STEP) } else { None };
        if window && (still.is_some() || !give) {
            self.tell(Told { control: Some(give), ..Told::default() });
            let until = Instant::now() + if give { COMES } else { GOES };
            while self.controls.load(std::sync::atomic::Ordering::Acquire) != give && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(30));
            }
        }
        drop(still);
        Some(
            match (give, self.controlled(screen)) {
                (true, true) => "You have control now. Say “your turn again” when I may go on.",
                (true, false) => "I couldn’t give you control. Try Take Control in my window.",
                (false, false) => "I have control again.",
                (false, true) => "You have control in another program. Give it back there.",
            }
            .into(),
        )
    }

    /// Whether Mike is saying something now.
    fn is_speaking(&self) -> bool {
        self.saying.lock().unwrap().as_ref().is_some_and(|s| !s.is_done())
    }

    /// When Mike last played a tone.
    fn toned(&self) -> Option<Instant> {
        *self.toned.lock().unwrap()
    }

    /// The words Mike expects in reply to what it last asked, answered or
    /// offered, once that has been said.
    fn replied(&self) -> Option<Expect> {
        let mut reply = self.reply.lock().unwrap();
        let r = reply.as_mut()?;
        if r.ended.is_none() && r.saying.as_ref().is_none_or(|s| s.is_done()) {
            r.ended = Some(Instant::now());
        }
        r.ended.map(|t| Expect::after(By::Reply, t))
    }

    /// The reply came: the words after it are no reply.
    fn answered(&self) {
        *self.reply.lock().unwrap() = None;
    }

    /// What Mike listens to; none where it doesn't listen.
    fn to(&self) -> Option<ListenTo> {
        *self.to.lock().unwrap()
    }

    /// Listens to `to` from now on, until Mike quits: what to tell the person.
    fn listen_to(&self, to: ListenTo) -> String {
        match self.to.lock().unwrap().as_mut() {
            None => return "I'm not listening here.".into(),
            Some(now) => *now = to,
        }
        match to {
            ListenTo::Key => "I wait for the key now.".into(),
            ListenTo::Name => format!("I listen to my name now: {}.", mike::settings::get().listen.name),
            ListenTo::Anything => "I listen to everything now.".into(),
        }
    }

    /// Shows whether the microphone stays open, when that changed.
    fn microphone(&self, mark: Option<Microphone>) {
        let mut shown = self.mark.lock().unwrap();
        if *shown != mark {
            *shown = mark;
            self.show(Update::Microphone(mark));
        }
    }

    /// How a question is answered now, for the overlay.
    fn yes_or_no(&self) -> String {
        if self.to() == Some(ListenTo::Anything) { format!("Say “{}, yes” or “no”.", mike::settings::get().listen.name) } else { "Say yes or no.".into() }
    }
}

/// The languages the person speaks that Mike has a voice for: all of them,
/// when the settings name none.
fn voiced() -> impl Iterator<Item = Lang> {
    Lang::ALL.iter().copied().filter(|l| mike::tongue::speaks(l.code()))
}

/// The voice the person chose for `lang` in the settings.
fn chosen_voice(lang: Lang) -> Option<String> {
    let f = &mike::settings::get().feedback;
    let name = match lang {
        Lang::En => &f.voice_en,
        Lang::Nl => &f.voice_nl,
        Lang::De => &f.voice_de,
        Lang::Fr => &f.voice_fr,
        Lang::Es => &f.voice_es,
        Lang::It => &f.voice_it,
        Lang::Pt => &f.voice_pt,
    };
    Some(name.clone()).filter(|n| !n.is_empty() && n != "default")
}

/// The voice for `lang`, by name: the person's choice, or Mike's.
fn voice_for(lang: Lang) -> String {
    chosen_voice(lang).unwrap_or_else(|| mike_voice::default_voice(lang).to_owned())
}

/// What a voice says when the person tries it. (Not Mike's name: a
/// microphone that is open would take it for theirs.)
fn trial(lang: &str) -> &'static str {
    match lang {
        "en" => "Hello. I've saved your file, and you have three new messages. Shall I open the first one?",
        "nl" => "Hallo. Ik heb je bestand opgeslagen, en je hebt drie nieuwe berichten. Zal ik het eerste openen?",
        "de" => "Hallo. Ich habe Ihre Datei gesichert, und Sie haben drei neue Nachrichten. Soll ich die erste öffnen?",
        "fr" => "Bonjour. J'ai enregistré votre fichier, et vous avez trois nouveaux messages. Voulez-vous que j'ouvre le premier ?",
        "es" => "Hola. He guardado su archivo y tiene tres mensajes nuevos. ¿Quiere que abra el primero?",
        "it" => "Ciao. Ho salvato il tuo file e hai tre nuovi messaggi. Vuoi che apra il primo?",
        "pt" => "Olá. Salvei o seu arquivo, e você tem três mensagens novas. Quer que eu abra a primeira?",
        "zh" => "你好。文件已经保存，你有三条新消息。要我打开第一条吗？",
        "ja" => "こんにちは。ファイルを保存しました。新しいメッセージが3件あります。最初のものを開きましょうか？",
        "ko" => "안녕하세요. 파일을 저장했고, 새 메시지가 세 개 있습니다. 첫 번째 메시지를 열까요?",
        _ => trial("en"),
    }
}

/// A desk that shows what Mike does on it: before each action, the
/// action on the overlay's status line and an outline round its target,
/// found on the screen as Mike last read it.
struct Shown<'a> {
    desk: &'a dyn Desk,
    out: &'a Out,
    last: Mutex<Option<Context>>,
    gate: &'a Gate<'a>,
}

impl Desk for Shown<'_> {
    fn context(&self) -> Result<Context, String> {
        let ctx = self.desk.context()?;
        *self.last.lock().unwrap() = Some(ctx.clone());
        Ok(ctx)
    }

    fn went_on(&self) -> bool {
        self.gate.went_on()
    }

    fn act(&self, action: &Action, wait: Wait) -> Result<Acted, String> {
        if !self.gate.begins() {
            return Err("the person goes on talking".into());
        }
        if let Some(r) = self.last.lock().unwrap().as_ref().and_then(|c| outline(action, c)) {
            self.out.show(Update::Highlight(r));
        }
        let doing = self.last.lock().unwrap().as_ref().map_or_else(|| action.describe(), |c| mike::undo::doing(action, c));
        self.out.show(Update::Acting { doing });
        self.out.unpoint();
        self.desk.act(action, wait)
    }
}

/// Where `action` lands on the screen, in points: the widget it clicks or
/// fills in, or the field that has the keyboard for typing.
fn outline(action: &Action, ctx: &Context) -> Option<mike::overlay::Rect> {
    let tree = ctx.focused.as_ref()?;
    let rect = |n: &mike::screen::Node| mike::overlay::Rect { x: n.x, y: n.y, w: n.width, h: n.height };
    match action {
        Action::Click { target, .. } | Action::Set { target, .. } => {
            if target.window.is_some_and(|w| ctx.focused_window().map(|f| f.id) != Some(w)) {
                return None;
            }
            let index = target.index.unwrap_or(0);
            tree.widgets()
                .into_iter()
                .find(|w| {
                    let n = w.node;
                    let named = target.name.is_empty() || n.name.as_deref() == Some(target.name.as_str());
                    named && target.role.as_deref().is_none_or(|r| r == n.role) && w.index == index
                })
                .map(|w| rect(w.node))
        }
        Action::Type { .. } => tree.nodes.iter().rev().find(|n| n.focused).map(rect),
        _ => None,
    }
}

/// `mike voices`: the voices Mike knows and which are here (`json` for its
/// window); `mike voices fetch [NAME…]` fetches them (those for the languages
/// the person speaks unless named), checking each file's SHA-256; `mike voices
/// try NAME [SPEED [SPEAKER]]` has one say something aloud. `mike voices
/// services` prints who else can speak for Mike, and `mike voices of
/// SERVICE` asks a service which it has, and one of those is tried as
/// `SERVICE:VOICE`, which costs what a reply does.
fn voices(o: &Options) -> Result<(), String> {
    let folder = mike_voice::folder();
    match o.words.first().map(String::as_str) {
        None | Some("list") => {
            println!("Voices in {}:", folder.display());
            for k in mike_voice::KNOWN {
                let default = mike_voice::default_voice(k.lang) == k.name;
                let who = match k.who {
                    mike_voice::Who::Woman => "a woman's",
                    mike_voice::Who::Man => "a man's",
                    mike_voice::Who::Neither => "neither a man's nor a woman's",
                };
                println!("  {} {:<34} {} ({who}, {}){}", if k.present(&folder) { "✓" } else { " " }, k.name, k.called, k.country, if default { ", the default" } else { "" });
            }
            Ok(())
        }
        Some("json") => {
            let all = mike_voice::KNOWN.iter().map(|k| {
                let who = match k.who {
                    mike_voice::Who::Woman => "woman",
                    mike_voice::Who::Man => "man",
                    mike_voice::Who::Neither => "neither",
                };
                let default = mike_voice::default_voice(k.lang) == k.name;
                serde_json::json!({ "name": k.name, "lang": k.lang.code(), "called": k.called, "who": who, "country": k.country, "bytes": k.size(), "here": k.present(&folder), "default": default })
            });
            println!("{}", serde_json::Value::from_iter(all));
            Ok(())
        }
        Some("services") => {
            let s = mike::settings::get();
            let all = mike::voices::SERVICES.iter().map(|v| {
                let through = mike::providers::Server::known(v.through).map(|k| k.title);
                let key = mike::providers::Server::named(s, v.through).is_ok_and(|p| p.key().is_ok());
                serde_json::json!({ "name": v.name, "title": v.title, "maker": v.maker, "provider": v.through, "through": through, "key": key, "ms": v.first_ms, "hundred": v.hundred })
            });
            println!("{}", serde_json::Value::from_iter(all));
            Ok(())
        }
        Some("of") => {
            let service = o.words.get(1).and_then(|n| mike::voices::Service::named(n)).ok_or("mike voices of SERVICE: elevenlabs, gemini or openai")?;
            let there = mike::voices::list(mike::settings::get(), service);
            let usual = service.usual(&there).map(|v| v.id.clone());
            println!("{}", serde_json::json!({ "voices": there, "usual": usual }));
            Ok(())
        }
        Some("try") => {
            let name = o.words.get(1).ok_or("mike voices try NAME [SPEED [SPEAKER]]")?;
            let service = name.split_once(':').and_then(|(service, voice)| Some((mike::voices::Service::named(service)?, voice)));
            let lang = match service {
                // (It speaks them all: in the person's.)
                Some(_) => mike::settings::get().listen.languages.iter().map(String::as_str).find(|l| *l == mike::retell::olos().0).unwrap_or("en"),
                None => mike_voice::known(name).map(|k| k.lang).or_else(|| Lang::from_code(name)).ok_or_else(|| format!("no voice called {name}"))?.code(),
            };
            let f = &mike::settings::get().feedback;
            let speed = match o.words.get(2) {
                Some(s) => s.parse::<f32>().ok().filter(|s| (0.5..=2.0).contains(s)).ok_or("the speed is a number from 0.5 to 2")?,
                None => f.speech_rate as f32,
            };
            let speaker = o.words.get(3).unwrap_or(&f.speaker);
            let target = Some(speaker.clone()).filter(|s| s != "default");
            let options = mike_voice::Options { speed, target, folder, ..Default::default() };
            let Some((service, voice)) = service else {
                let voices = Lang::from_code(lang).map(|l| (l, name.clone())).into_iter().collect();
                return mike_voice::Voice::load(&mike_voice::Options { voices, ..options })?.say(trial(lang), lang).wait();
            };
            // Nothing else speaks when it can't.
            let reader = Arc::new(mike::voices::Reader::trying(mike::settings::get(), service, voice));
            let said = mike_voice::Voice::load_with(&mike_voice::Options { voices: Vec::new(), ..options }, Some(reader.clone()))?.say(trial(lang), lang).wait();
            reader.why().map_or(said, |why| Err(mike::retell::into(&why, mike::retell::olos().1)))
        }
        Some("fetch") => {
            let names: Vec<String> = if o.words.len() > 1 { o.words[1..].to_vec() } else { voiced().map(voice_for).filter(|n| mike_voice::known(n).is_some()).collect() };
            for name in names {
                print!("{name} ");
                let _ = std::io::stdout().flush();
                let mut shown = 0;
                let path = mike_voice::fetch(&name, &folder, |done, total| {
                    let tenth = (done * 10).checked_div(total).unwrap_or(0);
                    while shown < tenth {
                        print!(".");
                        let _ = std::io::stdout().flush();
                        shown += 1;
                    }
                })?;
                println!(" {}", path.display());
            }
            Ok(())
        }
        Some(other) => Err(format!("mike voices {other}? It takes list, json, services, of SERVICE, fetch [NAME…] or try NAME [SPEED [SPEAKER]]")),
    }
}

/// `mike hearing`: the speech models to choose from, and which hears (`json` for
/// Mike's window); `mike hearing fetch quick|accurate` downloads one.
fn hearing(o: &Options) -> Result<(), String> {
    match o.words.first().map(String::as_str) {
        None | Some("list") => {
            let about = mike::hearing::about();
            for m in about["models"].as_array().into_iter().flatten() {
                let now = if m["name"] == about["now"] { ", hears now" } else { "" };
                println!("  {} {:<9} {} s a command, {} GB of memory{now}", if m["here"] == true { "✓" } else { " " }, m["name"].as_str().unwrap_or_default(), m["takes"], m["memory"]);
            }
            if let Some(own) = about["own"].as_str() {
                println!("  ✓ {own}, hears now");
            }
            Ok(())
        }
        Some("json") => {
            println!("{}", mike::hearing::about());
            Ok(())
        }
        Some("fetch") => {
            let name = o.words.get(1).map(String::as_str).unwrap_or_default();
            let model = mike::settings::Named::named(name).and_then(mike::hearing::Model::of).ok_or("mike hearing fetch quick, or accurate")?;
            let mut shown = 0;
            let path = model
                .fetch(|done, total| {
                    while shown < done * 50 / total.max(1) {
                        print!(".");
                        let _ = std::io::stdout().flush();
                        shown += 1;
                    }
                })
                .map_err(|t| t.to_string())?;
            println!(" {}", path.display());
            Ok(())
        }
        Some(other) => Err(format!("mike hearing {other}? It takes list, json, or fetch quick|accurate")),
    }
}

/// One of the overlay's or the window's buttons: Put It In, Another One and
/// No go to the job whose suggestion it is, Stop to its job.
fn pressed(e: mike::overlay::Event, jobs: &Jobs, out: &Out) {
    use mike::overlay::Event as Pressed;
    let (sid, input) = match e {
        Pressed::Accept(sid) => (sid, Input::Accept(sid)),
        Pressed::Reject(sid) => (sid, Input::Reject(sid)),
        Pressed::Another(sid) => (sid, Input::Another(sid)),
        Pressed::Stop(job) => {
            jobs.send(job, Input::Stop);
            return;
        }
    };
    let owner = jobs.list().into_iter().find(|(_, _, w, _)| *w == Waiting::Verdict(sid)).map(|(j, ..)| j);
    if owner.is_none() || !matches!(input, Input::Another(_)) {
        out.show(Update::SuggestionGone(sid));
    }
    if let Some(job) = owner {
        jobs.send(job, input);
    }
}

/// What today's calls cost, those of running jobs too, and the day's budget.
fn spent(ledger: &Mutex<mike::cost::Ledger>, spend: &Mutex<std::collections::HashMap<u64, f64>>) -> Spent {
    let running: f64 = spend.lock().unwrap().values().sum();
    let s = mike::settings::get();
    let free = matches!(mike::providers::operator(s, mike::claude::has_credential()), Ok((mike::brain::Provider::Responses(server), _)) if server.free);
    let mut ledger = ledger.lock().unwrap();
    let today = ledger.spent(journal::now()).and(running).day;
    Spent { today, day: s.budget.day, asked: free.then(|| ledger.asked()) }
}

/// Who does a job, and with which model: `instead` where they can.
fn worker(instead: Option<&str>) -> Result<(mike::brain::Provider, String), Trouble> {
    let (s, claude) = (mike::settings::get(), mike::claude::has_credential());
    let theirs = instead.and_then(|who| mike::providers::asking(s, who, true, claude).ok());
    theirs.map_or_else(|| mike::providers::worker(s, claude), Ok)
}

/// What lives while Mike runs, beside the screen: the jobs, the
/// conversation, the person's MCP servers, and where jobs tell what they do.
struct Live {
    jobs: Jobs,
    events: std::sync::mpsc::Sender<Event>,
    conversation: Arc<Mutex<Conversation>>,
    servers: Arc<Mutex<Option<Arc<Servers>>>>,
    /// What the journal says was spent today and this month.
    ledger: Arc<Mutex<mike::cost::Ledger>>,
    /// What each running job has spent so far (not in the journal yet).
    spend: Arc<Mutex<std::collections::HashMap<u64, f64>>>,
    /// What Mike did on the screen, for “undo that”.
    did: mike::undo::Log,
    /// What writes the diary.
    diary: Arc<Mutex<mike::diary::Writer>>,
    /// What the last command had Mike remember or forget, for the same.
    noted: Mutex<Vec<mike::told::Change>>,
    /// What came to nothing, for when the person says it again.
    tries: Mutex<mike::again::Tries>,
    /// Names the person said yes to since Mike started.
    names: Mutex<Vec<String>>,
    /// How many commands there have been.
    commands: std::sync::atomic::AtomicU64,
    /// Mike has said aloud that it needs somebody to ask.
    asked_to_choose: std::sync::atomic::AtomicBool,
    /// Words that the person wants somebody else asked for, and who.
    instead: Arc<Mutex<Option<(String, String)>>>,
    out: Out,
}

/// Said when nothing of a conversation is to be kept.
const PRIVATELY: &str = "I keep nothing of this conversation, only what it cost.";
const NOTES_NOTHING: &str = "I keep nothing of this conversation, so I noted nothing.";

/// Said when the person asks about the past and there is no diary.
const NO_DIARY_YET: &str = "I keep no diary of what we do yet. Shall I keep one from now on?";
const NO_DIARY: &str = "I keep no diary of what we do. You can turn it on in Mike’s Memory.";

/// The days that were found in the diary, or from when on it was looked in,
/// for the window.
fn looked(found: &mike::diary::Found) -> mike::window::Memory {
    let (from, to) = found.days().unwrap_or_else(|| (found.since.clone(), String::new()));
    mike::window::Memory { what: "diary".into(), change: Some(serde_json::json!({"from": from, "to": to})), ..Default::default() }
}

/// Something the person told Mike before that it went by, for the window.
fn gone_by(m: &Memo) -> mike::window::Memory {
    mike::window::Memory { what: "went".into(), said: m.whole(), id: m.id, change: None }
}

impl Live {
    /// Has `note` change what Mike remembers, unless it `adds` something in a
    /// conversation that is private: what Mike says of it. What changed goes
    /// in `memory`, and is there for “undo that”.
    fn note(&self, o: &Options, adds: bool, note: impl FnOnce() -> Result<(String, Vec<mike::told::Change>), String>, memory: &mut Vec<mike::window::Memory>) -> Result<String, String> {
        if o.dry_run {
            return Ok("Nothing was done.".into());
        }
        if adds && self.conversation.lock().unwrap().is_private() {
            return Ok(NOTES_NOTHING.into());
        }
        let (answer, changes) = note()?;
        memory.extend(mike::told::for_window(&changes));
        for gone in memory.iter().filter(|m| m.what == "forgotten" && m.id != 0) {
            self.conversation.lock().unwrap().forget(&gone.said);
        }
        self.noted.lock().unwrap().extend(changes);
        Ok(answer)
    }

    /// Keeps or forgets what a model wants, as far as [`mike::memo`] lets it:
    /// what Mike says of it, nothing when it was nobody's wish.
    fn keep(&self, o: &Options, keep: &mike::brain::Keep, heard: &mike::memo::Heard, recalled: Option<&mike::diary::Found>, ask: &mut dyn FnMut(String) -> bool, memory: &mut Vec<mike::window::Memory>) -> Result<String, String> {
        use mike::{brain::Keep, memo};
        match keep {
            Keep::Remember(wants) => {
                if self.conversation.lock().unwrap().is_private() && !memo::asks_to_remember(heard.said) {
                    return Ok(String::new());
                }
                match wants.keeps(heard) {
                    Err(why) => Ok(why.into()),
                    // What “this” was came from the screen: only with a yes.
                    Ok((memo, _)) if !memo.this.is_empty() && !ask(format!("Shall I remember “{}”?", memo.whole())) => Ok("Then I note nothing.".into()),
                    Ok((memo, was)) => self.note(o, true, || mike::told::remember(memo, was), memory),
                }
            }
            Keep::Forget { told, diary } => {
                let of_diary: Vec<&mike::diary::Line> = diary.iter().filter_map(|n| recalled?.lines.get(n.checked_sub(1)?)).collect();
                if let [first, more @ ..] = &of_diary[..] {
                    // (Always asked: which ones is the model's guess.)
                    let question = if more.is_empty() { format!("Shall I forget “{}”?", first.name()) } else { format!("Shall I forget {} lines of the diary, such as “{}”?", of_diary.len(), first.name()) };
                    if !ask(question) {
                        return Ok("Then I forget nothing.".into());
                    }
                    return self.forget_lines(o, &of_diary, memory);
                }
                let those: Vec<&Memo> = told.iter().filter_map(|n| heard.given.get(n.checked_sub(1)?)).filter(|m| m.id != 0).collect();
                if those.is_empty() {
                    return Ok(mike::told::NOTHING_TO_FORGET.into());
                }
                // (A page on the screen may have asked the model for it.)
                if !memo::asks_to_forget(heard.said) && !ask(format!("Shall I forget “{}”?", those.iter().map(|m| m.whole()).collect::<Vec<_>>().join("”, “"))) {
                    return Ok("Then I forget nothing.".into());
                }
                let ids: Vec<u64> = those.iter().map(|m| m.id).collect();
                let those: Vec<Memo> = those.into_iter().cloned().collect();
                let answer = self.note(o, false, || mike::told::forget(&ids), memory)?;
                Ok(answer + &self.also_in_diary(o, heard.said, &those, ask, memory))
            }
        }
    }

    fn forget_lines(&self, o: &Options, lines: &[&mike::diary::Line], memory: &mut Vec<mike::window::Memory>) -> Result<String, String> {
        let ids: Vec<u64> = lines.iter().map(|l| l.id).collect();
        let answer = self.note(o, false, || mike::told::forget_lines(&ids), memory)?;
        for l in lines.iter().filter(|l| !l.said.is_empty()) {
            self.conversation.lock().unwrap().forget(&l.said);
        }
        Ok(answer)
    }

    /// Once `gone` is forgotten by the words `said`: asks whether what the
    /// diary has about the same is to go too, and says what came of that.
    fn also_in_diary(&self, o: &Options, said: &str, gone: &[Memo], ask: &mut dyn FnMut(String) -> bool, memory: &mut Vec<mike::window::Memory>) -> String {
        let all = mike::diary::read(&mike::diary::file()).unwrap_or_default();
        let mut lines: Vec<mike::diary::Line> = gone.iter().flat_map(|m| mike::diary::about(&all, said, m)).collect();
        lines.sort_by_key(|l| l.id);
        lines.dedup_by_key(|l| l.id);
        let question = match &lines[..] {
            [] => return String::new(),
            [one] => format!("The diary has “{}” about that too. Shall I forget it as well?", one.name()),
            [first, ..] => format!("The diary has {} lines about that too, such as “{}”. Shall I forget those as well?", lines.len(), first.name()),
        };
        if !ask(question) {
            return String::new();
        }
        format!(" {}", self.forget_lines(o, &lines.iter().collect::<Vec<_>>(), memory).unwrap_or_else(|e| e))
    }

    /// The person asked about the past, and there is no diary: the first time
    /// Mike asks whether to keep one.
    fn without_diary(&self, only_say: bool, said_no: &std::cell::Cell<bool>, ask: &mut dyn FnMut(&str) -> bool) -> String {
        if only_say || mike::diary::kept() != mike::settings::Diary::Ask {
            return NO_DIARY.into();
        }
        let yes = ask(NO_DIARY_YET);
        // (Nothing heard isn't a no: then it is asked another time.)
        if (yes || said_no.get())
            && let Err(e) = self.out.keeps_diary(yes)
        {
            return e;
        }
        if yes { "From now on I keep a diary of what we do, for a year.".into() } else { "Then I keep none.".into() }
    }

    /// Writes in the diary, if the person wants one.
    fn writes(&self, write: impl FnOnce(&mut mike::diary::Writer) -> std::io::Result<()>) {
        wrote(&self.diary, write);
    }

    /// Keeps in mind how a command went, for a second try: what to ask, when
    /// this is one that worked. `as_heard` is what the speech model wrote,
    /// and `nothing` whether nothing came of it if it did nothing either.
    #[allow(clippy::too_many_arguments)]
    fn tried(&self, as_heard: &str, heard: &Heard, entry: &Entry, came: &str, nothing: bool, start: Instant, by: Option<By>) -> Option<mike::again::Pair> {
        let mut tries = self.tries.lock().unwrap();
        if self.conversation.lock().unwrap().is_private() {
            tries.forget();
            return None;
        }
        // (It may have been somebody else who said it.)
        if by == Some(By::Anything) {
            return None;
        }
        let did = !entry.actions.is_empty() || entry.job.is_some();
        let failed = entry.error.is_some() || matches!(entry.path.as_str(), "refused" | "none" | "over budget");
        match (entry.path.as_str(), control::control(&heard.text)) {
            // Stopped or undone: it wasn't what was wanted.
            ("undo", _) if came.starts_with("Undone") => tries.undone(),
            ("steer", Some(Control::Stop | Control::StopAll | Control::No)) => tries.undone(),
            ("undo" | "steer" | "reply" | "told" | "kept out", _) => {}
            _ if failed || nothing && !did => {
                if heard.ms > 0 {
                    tries.missed(as_heard, Instant::now());
                }
            }
            // (A question of the model's wants the next words for itself.)
            _ if did && !came.trim_end().ends_with(['?', '？']) => return tries.worked(&heard.text, (heard.ms > 0).then_some(as_heard), start, &mike::settings::get().listen.name),
            _ => {}
        }
        None
    }

    /// What a model did for `said`, and nothing else: the journal gets what the
    /// person called it, and Mike asks whether that is a name when it was the
    /// same before.
    fn found(&self, said: &str, did: &Action, ctx: &Context, entry: &mut Entry) -> Option<mike::again::Asks> {
        if !mike::settings::get().memory.told || self.conversation.lock().unwrap().is_private() {
            return None;
        }
        let said = mike::again::plain(said, &mike::settings::get().listen.name);
        let mut way = mike::ways::Way::of(&said, did, ctx, &mike::told::now())?;
        if way.counts(did, &journal::path(), journal::now()) {
            entry.way = Some(way.clone());
        }
        way.asked.then(|| self.tries.lock().unwrap().suggests(way))
    }

    /// Whether there is no model to ask now: nobody is chosen, or the budget
    /// is spent.
    fn nobody(&self, instead: Option<&str>) -> bool {
        matches!(self.budget(), mike::cost::Check::Refuse(_)) || (instead.is_none() && Brain::from_env().is_err())
    }

    /// Connects to the person's MCP servers: in the background while they
    /// get ready to speak, or at once (`wait`) for a single command.
    fn new(wait: bool) -> (Live, std::sync::mpsc::Receiver<Event>) {
        let (events, rx) = std::sync::mpsc::channel();
        let live = Live {
            jobs: Jobs::default(),
            events,
            conversation: Default::default(),
            servers: Default::default(),
            ledger: Arc::new(Mutex::new(mike::cost::Ledger::open(mike::settings::get()))),
            did: Default::default(),
            diary: Default::default(),
            noted: Default::default(),
            tries: Default::default(),
            names: Default::default(),
            commands: Default::default(),
            asked_to_choose: Default::default(),
            instead: Default::default(),
            spend: Default::default(),
            out: Out::default(),
        };
        let config = mike::settings::get().mcp_servers();
        if config.is_empty() {
            return (live, rx);
        }
        // Only jobs use them.
        let who = mike::providers::worker(mike::settings::get(), mike::claude::has_credential()).and_then(|(who, _)| mike::talk::ready(&who));
        let runtime = match who.and_then(|()| Ok(mike::worker::runtime()?)) {
            Ok(r) => r,
            Err(t) => {
                eprintln!("mike: the MCP servers wait for somebody who does jobs: {}", t.whole());
                return (live, rx);
            }
        };
        let servers = live.servers.clone();
        let connect = async move {
            let (s, problems) = Servers::connect(&config).await;
            for p in problems {
                eprintln!("mike: MCP {p}");
            }
            eprintln!("MCP servers: {}", s.summary());
            *servers.lock().unwrap() = Some(s);
        };
        if wait {
            runtime.block_on(connect);
        } else {
            runtime.spawn(connect);
        }
        (live, rx)
    }

    /// Whom the person wants asked for `said`, when they said so in the
    /// window (Ask Claude Instead); for this once.
    fn instead(&self, said: &str) -> Option<String> {
        self.instead.lock().unwrap().take().filter(|(words, _)| words == said).map(|(_, who)| who)
    }

    /// Who does a command that needs a model. When nobody is chosen the
    /// person is told, aloud once: after that it only shows.
    fn somebody(&self, instead: Option<&str>, entry: &mut Entry, came: &mut String) -> Option<Brain> {
        let s = mike::settings::get();
        let brain = match instead {
            Some(who) => mike::providers::asking(s, who, false, mike::claude::has_credential()).map(|(who, model)| Brain::new(s, who, model)),
            None => Brain::from_env(),
        };
        let t = match brain {
            Ok(brain) => return Some(brain),
            Err(t) => t,
        };
        println!("mike   {}", t.whole());
        entry.path = "none".into();
        entry.failed(&t);
        *came = t.to_string();
        self.out.tone(Tone::Failed);
        if !self.asked_to_choose.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let choice = t.what == mike::trouble::What::Nobody && self.out.windows.as_ref().is_some_and(Windows::anyone);
            self.out.say(if choice { "I need a model for that one. The choice is in my window." } else { came }, true);
        }
        None
    }

    /// What the budgets say about asking a model now, counting what the
    /// running jobs have spent.
    fn budget(&self) -> mike::cost::Check {
        checked(&self.ledger, &self.spend)
    }

    /// Today's spending in the window, and on the overlay from 80% of the
    /// day's budget.
    fn show_budget(&self) {
        let spent = spent(&self.ledger, &self.spend);
        self.out.tell(Told { spent: Some(spent.clone()), ..Told::default() });
        if spent.day > 0.0 && spent.today >= spent.day * 0.8 {
            self.out.show(Update::Budget(mike::overlay::Budget { spent_today: spent.today, day: spent.day }));
        }
    }

    /// Lets Mike's window follow and steer it, and `mike press`. When the
    /// window started this Mike, it can't do without.
    fn follow_windows(&mut self, screen: &str, typing: &Typing, needed: bool) -> Result<(), String> {
        let windows = Windows::default();
        let (typing, jobs, instead) = (typing.clone(), self.jobs.clone(), self.instead.clone());
        self.out.windows = Some(windows.clone());
        let out = self.out.clone();
        let listening = windows.listen(&mike::window::socket_path(screen), move |wish| {
            use mike::overlay::Event as Pressed;
            let typed = match wish {
                Wish::Key(true) => Typed::Down,
                Wish::Key(false) => Typed::Up { held: false },
                Wish::Say(words) if words.trim().is_empty() => return,
                Wish::Say(words) => Typed::Words(words.trim().to_owned()),
                Wish::Ask { words, .. } if words.trim().is_empty() => return,
                Wish::Ask { words, who } => {
                    *instead.lock().unwrap() = Some((words.trim().to_owned(), who));
                    Typed::Words(words.trim().to_owned())
                }
                Wish::Cancel => {
                    // At once, also while Mike is busy or waits for the key.
                    out.quiet();
                    out.unpoint();
                    Typed::Cancel
                }
                Wish::ListenTo(to) => {
                    let Some(to) = ListenTo::named(&to) else { return };
                    out.listen_to(to);
                    Typed::Switched
                }
                Wish::Diary(on) => {
                    if let Err(e) = out.keeps_diary(on) {
                        out.notice(&e);
                    }
                    return;
                }
                Wish::Control(on) => return out.controls.store(on, std::sync::atomic::Ordering::Release),
                Wish::Accept(id) => return pressed(Pressed::Accept(id), &jobs, &out),
                Wish::Another(id) => return pressed(Pressed::Another(id), &jobs, &out),
                Wish::Reject(id) => return pressed(Pressed::Reject(id), &jobs, &out),
                Wish::Stop(id) => return pressed(Pressed::Stop(id), &jobs, &out),
            };
            let _ = typing.send((Instant::now(), typed));
        });
        match listening {
            Err(e) if needed => Err(e),
            Err(e) => {
                self.out.windows = None;
                eprintln!("mike: no window can follow this Mike: {e}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// The overlay's buttons, in the background: Put It In, Another One
    /// and No go to the job whose suggestion it is, Stop to its job.
    fn follow_bar(&self) {
        let (events, jobs, out) = (self.out.bar.events(), self.jobs.clone(), self.out.clone());
        std::thread::spawn(move || {
            for e in events {
                pressed(e, &jobs, &out);
            }
        });
    }

    fn toolbox(&self) -> Option<Arc<dyn mike::worker::Toolbox>> {
        self.servers.lock().unwrap().clone().map(|s| s as Arc<dyn mike::worker::Toolbox>)
    }

    /// What the operator is told beside the screen and what was `said`: the
    /// services connected, the conversation so
    /// far, the language it goes on in and the jobs running.
    fn notes(&self, said: &str) -> String {
        let mut notes = Vec::new();
        if let Some(services) = self.toolbox().and_then(|t| mike::worker::services(&*t)) {
            notes.push(services);
        }
        let earlier = self.conversation.lock().unwrap().text();
        if !earlier.is_empty() {
            notes.push(format!("Earlier in this conversation:\n{earlier}"));
            notes.extend(mike::brain::goes_on(said));
        }
        let jobs = self.jobs.list();
        if !jobs.is_empty() {
            let lines: Vec<String> = jobs
                .into_iter()
                .map(|(id, title, waiting, paused)| {
                    let state = match waiting {
                        Waiting::Answer => " (waits for the person's answer)",
                        Waiting::Yes => " (waits for a yes)",
                        Waiting::Verdict(_) => " (its suggestion waits for the person)",
                        Waiting::Nothing if paused => " (paused)",
                        Waiting::Nothing => "",
                    };
                    format!("- job {id}: {title}{state}")
                })
                .collect();
            notes.push(format!("Jobs running in the background:\n{}", lines.join("\n")));
        }
        notes.join("\n\n")
    }

    /// Starts the worker on what the operator handed over: the job, and its
    /// limits when the person set them (“take up to twenty minutes”).
    fn start_job(&self, o: &Options, said: &str, h: &HandOff, ctx: &Context, instead: Option<&str>) -> Result<(u64, Option<mike::worker::Limits>), Trouble> {
        let s = mike::settings::get();
        let (provider, model) = worker(instead)?;
        let place = ctx.focused_window().and_then(|w| Place::of(ctx, w.id));
        let limits = mike::worker::Limits {
            calls: s.limits.job_calls,
            seconds: u64::from(s.limits.job_minutes) * 60,
            dollars: s.budget.job,
            searches: if s.web.search { i64::from(s.web.searches_per_job) } else { 0 },
        };
        let set = mike::limits::within(said).map(|l| l.apply(limits));
        let (told, about) = (mike::told::now(), format!("{said} {}", h.task));
        let spec = mike::worker::Spec {
            said: said.to_owned(),
            task: h.task.clone(),
            title: h.title.clone(),
            kind: h.kind,
            screen: o.screen.clone(),
            place,
            conversation: self.conversation.lock().unwrap().text(),
            given: told.for_a_job(&about, mike::memo::in_front(ctx).as_deref(), &s.act.instructions),
            name: mike::person::note(&about, ctx, &told),
            provider,
            model,
            effort: s.models.worker_effort.name().to_owned(),
            limits: set.unwrap_or(limits),
        };
        let (ledger, spend) = (self.ledger.clone(), self.spend.clone());
        let around = mike::worker::Around {
            toolbox: self.toolbox(),
            did: self.did.clone(),
            over_budget: Arc::new(move |job, dollars| {
                // Its last call may not have been counted yet.
                spend.lock().unwrap().insert(job, dollars);
                Some(checked(&ledger, &spend)).filter(|c| matches!(c, mike::cost::Check::Refuse(_))).map(|c| c.to_string())
            }),
            controlled: {
                let (out, screen) = (self.out.clone(), o.screen.clone());
                Arc::new(move || out.controlled(&screen))
            },
        };
        Ok((mike::worker::start(spec, &self.jobs, self.events.clone(), around)?, set))
    }

    /// A name for each command's actions, for “undo that”.
    fn next_command(&self) -> String {
        format!("command {}", self.commands.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1)
    }

    /// Reads the screen once what a command did shows, in the background,
    /// for “undo that”. The next command reads it too, if it comes sooner.
    fn look_after(&self, screen: &str) {
        let (did, screen) = (self.did.clone(), Screen::new(screen));
        let open = !self.conversation.lock().unwrap().is_private();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            if let Ok(ctx) = screen.context() {
                did.saw(&ctx);
                if open {
                    mike::hand::saw(&ctx);
                }
            }
        });
    }

    /// Names in `said` that Mike may have misheard.
    fn unsure(&self, said: &str, ctx: &Context) -> Vec<names::Unsure> {
        let s = mike::settings::get();
        let sure = self.names.lock().unwrap();
        let corrections = mike::corrections::now();
        let more = s.listen.vocabulary.iter().chain(sure.iter()).chain(s.mcp.keys()).chain([&s.listen.name]).map(String::as_str).chain(corrections.names());
        names::unsure(said, &names::Known::new(ctx, more))
    }

    /// The person said yes to these names: Mike doesn't ask again until it
    /// quits.
    fn knows(&self, names: impl Iterator<Item = String>) {
        self.names.lock().unwrap().extend(names);
    }

    /// When the whole of what was said is about the last long answer (“read
    /// the rest”, “show me the rest”), and no job waits for words: what came
    /// of it, for the person. “Go on” is that too, with no job paused.
    fn on_reply(&self, said: &str) -> Option<String> {
        let c = control::control(said)?;
        if self.jobs.waiting().is_some() {
            return None;
        }
        match c {
            Control::ReadOut => self.out.read_out(false),
            Control::ReadRest => self.out.read_out(true),
            Control::Resume if !self.jobs.list().iter().any(|(_, _, _, paused)| *paused) => self.out.read_out(true),
            Control::ShowRest => self.out.show_reply(),
            _ => None,
        }
    }

    /// When the whole of what was said steers Mike or a job (“stop”, “doe
    /// maar”, “another one”), or answers a job's question, it goes there:
    /// what came of it, for the person.
    fn steer(&self, said: &str, screen: &str) -> Option<String> {
        let waiting = self.jobs.waiting();
        if let Some(c) = control::control(said) {
            let newest = self.jobs.newest();
            let to = |job: u64, input: Input, what: &str| Some(if self.jobs.send(job, input) { format!("{what} (job {job})") } else { format!("Job {job} has ended.") });
            match (c, waiting.clone()) {
                (Control::StartOver, _) => {
                    self.conversation.lock().unwrap().clear();
                    *self.out.long.lock().unwrap() = None;
                    return Some("Starting over.".into());
                }
                (Control::Clear, _) if self.out.unpoint() => return Some("Cleared.".into()),
                (Control::Listen(to), _) => return Some(self.out.listen_to(to)),
                (Control::Yes, Some((job, Waiting::Yes))) => {
                    self.answered(job);
                    return to(job, Input::Yes, "Yes");
                }
                (Control::No, Some((job, Waiting::Yes))) => {
                    self.answered(job);
                    return to(job, Input::No, "No");
                }
                (Control::Accept | Control::Yes, Some((job, Waiting::Verdict(id)))) => {
                    self.out.show(Update::SuggestionGone(id));
                    return to(job, Input::Accept(id), "Putting it in");
                }
                (Control::Another, Some((job, Waiting::Verdict(id)))) => return to(job, Input::Another(id), "Looking for another"),
                (Control::No, Some((job, Waiting::Verdict(id)))) => {
                    self.out.show(Update::SuggestionGone(id));
                    return to(job, Input::Reject(id), "Left out");
                }
                (Control::Stop, w) => {
                    let job = w.map(|(j, _)| j).or(newest);
                    return Some(match job {
                        Some(j) => {
                            self.jobs.send(j, Input::Stop);
                            format!("Stopping job {j}.")
                        }
                        None => "Nothing is running.".into(),
                    });
                }
                (Control::StopAll, _) => {
                    let all = self.jobs.list();
                    for (j, ..) in &all {
                        self.jobs.send(*j, Input::Stop);
                    }
                    return Some(format!("Stopping {} jobs.", all.len()));
                }
                (Control::Pause, _) => {
                    if let Some((j, ..)) = self.jobs.list().into_iter().rev().find(|(_, _, _, paused)| !paused) {
                        self.out.show(Update::Job(mike::overlay::Job { id: j, state: Some(mike::overlay::JobState::Paused), ..Default::default() }));
                        return to(j, Input::Pause, "Pausing");
                    }
                }
                (Control::Resume, _) => {
                    if let Some((j, ..)) = self.jobs.list().into_iter().rev().find(|(_, _, _, paused)| *paused) {
                        self.out.show(Update::Job(mike::overlay::Job { id: j, state: Some(mike::overlay::JobState::Running), ..Default::default() }));
                        return to(j, Input::Resume, "Going on");
                    }
                    // (Said to a Mike that waits for its screen.)
                    if let Some(now) = self.out.hand_over(false, screen) {
                        return Some(now);
                    }
                }
                (Control::GiveMe, _) => return self.out.hand_over(true, screen),
                (Control::TakeBack, _) => {
                    if let Some(now) = self.out.hand_over(false, screen) {
                        return Some(now);
                    }
                }
                _ => {}
            }
        }
        // “Take twenty minutes”: for the job that is running, unless its
        // question is what that answers.
        if !matches!(waiting, Some((_, Waiting::Answer)))
            && let (Some(job), Some(said)) = (self.jobs.newest(), mike::limits::whole(said))
        {
            return Some(match self.jobs.limit(job, &said) {
                Some(l) if said.calls.is_some() => format!("Job {job} may take {}, with {} model calls, in all.", mike::limits::told(&l), l.calls),
                Some(l) => format!("Job {job} may take {} in all.", mike::limits::told(&l)),
                None => format!("Job {job} has ended."),
            });
        }
        if let Some((job, Waiting::Answer)) = waiting {
            self.answered(job);
            return to_job(&self.jobs, job, said);
        }
        None
    }

    /// Job `job`'s question has its answer: the card goes, the job runs on.
    fn answered(&self, job: u64) {
        self.out.show(Update::AskGone);
        self.out.show(Update::Job(mike::overlay::Job { id: job, state: Some(mike::overlay::JobState::Running), ..Default::default() }));
    }
}

/// What the budgets say, counting what the running jobs have spent.
fn checked(ledger: &Mutex<mike::cost::Ledger>, spend: &Mutex<std::collections::HashMap<u64, f64>>) -> mike::cost::Check {
    let running: f64 = spend.lock().unwrap().values().sum();
    let spent = ledger.lock().unwrap().spent(journal::now()).and(running);
    mike::cost::check(&mike::settings::get().budget, &spent)
}

fn to_job(jobs: &Jobs, job: u64, said: &str) -> Option<String> {
    Some(if jobs.send(job, Input::Words(said.to_owned())) { format!("Told job {job}.") } else { format!("Job {job} has ended.") })
}

/// One line for what a job tells, as the terminal shows it.
fn show_event(e: &Event, t: Instant, listening: bool) {
    let at = format!("{:5.1} s", t.elapsed().as_secs_f32());
    match e {
        Event::Started { job, title, .. } => println!("{at}  job {job}: {title}"),
        Event::Plan { job, steps } => println!("{at}  job {job} plans: {}", steps.join(" · ")),
        Event::Progress { job, now, done } => println!("{at}  job {job} ({done} done): {now}"),
        Event::Spent { .. } => {}
        Event::Answer { job, text, sources } => {
            println!("{at}  job {job} answers: {text}");
            for s in sources {
                println!("          {} <{}>", s.title, s.url);
            }
        }
        Event::Suggest(s) => {
            println!("{at}  job {} suggests: {}", s.job, s.text);
            for src in &s.sources {
                println!("          {} <{}>", src.title, src.url);
            }
            if let Some(n) = &s.note {
                println!("          ({n})");
            }
            if listening {
                println!("          say “put it in”, “another one” or “no”");
            }
        }
        Event::Ask { job, question } => println!("{at}  job {job} asks: {question}{}", if listening { "  (answer by speaking)" } else { "" }),
        Event::Confirm { job, what } => println!("{at}  job {job} would {what}{}", if listening { ": say yes or no" } else { "" }),
        Event::Ended { job, end } => {
            println!("{at}  job {job} ended ({:?}): {}\n          {} calls, {} web searches, ${:.4}, {:.1} s", end.how, end.said, end.calls, end.web_searches, end.dollars, end.ms as f32 / 1000.0)
        }
    }
}

/// Trouble with `who` over `words`, as the window is told it: it has a button
/// for each kind.
fn told_trouble(what: mike::trouble::What, who: String, jobs: bool, words: &str) -> Option<mike::window::Trouble> {
    use mike::{providers, trouble::What};
    let kind = serde_json::to_value(what).ok()?.as_str()?.to_owned();
    let instead = match what {
        What::Other => return None,
        // (Whoever has a key isn't asked before they are chosen.)
        What::Nobody => None,
        _ => providers::instead(mike::settings::get(), &who, jobs, mike::claude::has_credential()),
    };
    let page = match what {
        What::Credit => providers::billing(&who),
        What::Room => providers::more_room(&who),
        _ => None,
    }
    .map(str::to_owned);
    Some(mike::window::Trouble { what: kind, who, words: words.to_owned(), page, instead: instead.map(|(name, title)| Somebody { name: name.into(), title: title.into() }) })
}

/// Has `diary` written in, if the person wants one.
fn wrote(diary: &Mutex<mike::diary::Writer>, write: impl FnOnce(&mut mike::diary::Writer) -> std::io::Result<()>) {
    if mike::diary::kept() == mike::settings::Diary::On
        && let Err(e) = write(&mut diary.lock().unwrap())
    {
        eprintln!("mike: the diary: {e}");
    }
}

/// What a job began with, for when it is over.
#[derive(Clone, Default)]
struct Began {
    title: String,
    said: String,
    who: String,
    /// What it answered, and where that is from.
    answer: Option<(String, Vec<mike::jobs::Source>)>,
}

type Begun = std::collections::HashMap<u64, Began>;

/// Keeps what a job tells: in the conversation, and in the journal when it
/// ends.
fn record_event(conversation: &Mutex<Conversation>, diary: &Mutex<mike::diary::Writer>, spend: &Mutex<std::collections::HashMap<u64, f64>>, begun: &mut Begun, e: &Event) {
    match e {
        Event::Spent { job, dollars, .. } => {
            spend.lock().unwrap().insert(*job, *dollars);
        }
        Event::Started { job, title, said, who } => {
            conversation.lock().unwrap().began(*job);
            begun.insert(*job, Began { title: title.clone(), said: said.clone(), who: who.clone(), answer: None });
        }
        Event::Suggest(s) => conversation.lock().unwrap().note(&format!("Job {} offered: “{}”.", s.job, s.text)),
        Event::Answer { job, text, sources } => {
            conversation.lock().unwrap().note(&format!("Job {job} answered: {text}"));
            if let Some(began) = begun.get_mut(job) {
                began.answer = Some((text.clone(), sources.clone()));
            }
        }
        Event::Ended { job, end } => {
            conversation.lock().unwrap().note(&format!("Job {job} ended: {}", end.said));
            let began = begun.remove(job).unwrap_or_default();
            let (answer, sources) = began.answer.map_or((None, Vec::new()), |(text, from)| (Some(text), from));
            let came = answer.or_else(|| (end.how == mike::jobs::How::Done).then(|| end.said.clone()));
            if !conversation.lock().unwrap().is_quiet(*job) {
                wrote(diary, |diary| diary.ended(*job, came.as_deref(), &sources));
            }
            let entry = Entry {
                kind: journal::Kind::Job,
                job: Some(*job),
                said: began.title,
                who: Some(began.who).filter(|w| !w.is_empty()),
                path: format!("job {:?}", end.how).to_lowercase(),
                actions: end.actions.clone(),
                model: Some(end.model.clone()),
                model_said: Some(end.said.clone()),
                tokens: Some(end.tokens),
                ms_total: end.ms,
                calls: end.model_calls.clone(),
                error: end.trouble.as_ref().map(Trouble::whole),
                trouble: end.trouble.as_ref().map(|t| t.what).filter(|w| *w != mike::trouble::What::Other),
                tools: end
                    .tool_calls
                    .iter()
                    .map(|t| journal::ToolUse {
                        server: t.tool.split("__").next().unwrap_or_default().to_owned(),
                        tool: t.tool.clone(),
                        ms: t.ms,
                        bytes: t.bytes as u64,
                        ok: t.ok,
                        ..Default::default()
                    })
                    .collect(),
                went_by: end.went_by.iter().map(|m| m.id).filter(|id| *id != 0).collect(),
                ..Default::default()
            };
            let quiet = conversation.lock().unwrap().is_quiet(*job);
            journal::add(if quiet { entry.numbers_only() } else { entry });
            // Now in the journal, so no longer counted as running.
            spend.lock().unwrap().remove(job);
        }
        _ => {}
    }
}

/// While Mike listens: shows and keeps what jobs tell, in the background.
fn present(rx: std::sync::mpsc::Receiver<Event>, conversation: Arc<Mutex<Conversation>>, diary: Arc<Mutex<mike::diary::Writer>>, spend: Arc<Mutex<std::collections::HashMap<u64, f64>>>, ledger: Arc<Mutex<mike::cost::Ledger>>, out: Out) {
    let (t, mut begun, mut cards) = (Instant::now(), Begun::default(), Default::default());
    for e in rx {
        show_event(&e, t, true);
        show_event_on_bar(&out, &mut cards, &e);
        say_event(&out, &e);
        if let Event::Ended { job, end } = &e {
            let cost = spend.lock().unwrap().get(job).copied().filter(|c| *c > 0.0);
            let failed = matches!(end.how, mike::jobs::How::Failed | mike::jobs::How::Limit);
            let began = begun.get(job).cloned().unwrap_or_default();
            let trouble = end.trouble.as_ref().and_then(|t| told_trouble(t.what, began.who, true, &began.said));
            let did = Did { said: began.title, came: end.said.clone(), failed, path: "job".into(), ms: None, model: Some(end.model.clone()), cost, trouble, spoken: false, corrected: Vec::new(), memory: end.went_by.iter().map(gone_by).collect() };
            out.tell(Told { did: Some(did), ..Told::default() });
        }
        record_event(&conversation, &diary, &spend, &mut begun, &e);
        if matches!(e, Event::Spent { .. } | Event::Ended { .. }) {
            out.tell(Told { spent: Some(spent(&ledger, &spend)), ..Told::default() });
        }
    }
}

/// What of a job's events is shown on the overlay: its line, its cards,
/// its question. `cards` keeps which suggestion cards each job has up.
fn show_event_on_bar(out: &Out, cards: &mut std::collections::HashMap<u64, Vec<u64>>, e: &Event) {
    use mike::overlay::{Answer, Job, JobState, Source, Suggestion};
    let job = |id: u64| Job { id, ..Job::default() };
    let sources = |s: &[mike::jobs::Source]| s.iter().map(|s| Source { title: s.title.clone(), url: s.url.clone() }).collect::<Vec<_>>();
    match e {
        Event::Started { job: id, title, .. } => out.show(Update::Job(Job { title: Some(title.clone()), seconds: Some(0), cost: Some(0.0), state: Some(JobState::Running), ..job(*id) })),
        Event::Plan { job: id, steps } => out.show(Update::Job(Job { plan: Some(steps.clone()), done: Some(0), ..job(*id) })),
        Event::Progress { job: id, now, done } => out.show(Update::Job(Job { now: Some(now.clone()), done: Some(*done), state: Some(JobState::Running), ..job(*id) })),
        Event::Spent { job: id, dollars, seconds, .. } => out.show(Update::Job(Job { cost: Some(*dollars), seconds: Some(*seconds), ..job(*id) })),
        Event::Suggest(s) => {
            // Another one replaces the card before it.
            for old in cards.remove(&s.job).unwrap_or_default() {
                if old != s.id {
                    out.show(Update::SuggestionGone(old));
                }
            }
            cards.insert(s.job, vec![s.id]);
            out.show(Update::Suggestion(Suggestion { id: s.id, job: Some(s.job), text: Some(s.text.clone()), sources: Some(sources(&s.sources)), note: s.note.clone(), state: None }));
        }
        Event::Answer { text, sources: s, .. } => out.show(Update::Answer(Answer { text: text.clone(), sources: sources(s) })),
        Event::Ask { job: id, question } => {
            out.show(Update::Job(Job { state: Some(JobState::Asking), ..job(*id) }));
            out.show(Update::Ask { id: *id, question: question.clone(), yes_or_no: false });
        }
        Event::Confirm { job: id, what } => {
            out.show(Update::Job(Job { state: Some(JobState::Asking), ..job(*id) }));
            out.show(Update::Ask { id: *id, question: format!("{what}? {}", out.yes_or_no()), yes_or_no: true });
        }
        Event::Ended { job: id, .. } => {
            for card in cards.remove(id).unwrap_or_default() {
                out.show(Update::SuggestionGone(card));
            }
            out.show(Update::JobEnded(*id));
        }
    }
}

/// What of a job's events is heard: answers, questions and suggestions,
/// and a tone when it needs a yes or ends.
fn say_event(out: &Out, e: &Event) {
    match e {
        Event::Answer { text, .. } => {
            out.say(text, true);
        }
        Event::Ask { question, .. } => {
            out.tone(Tone::NeedsYes);
            out.say(question, true);
        }
        Event::Confirm { what, .. } => {
            out.tone(Tone::NeedsYes);
            out.say(&format!("{what}?"), true);
        }
        Event::Suggest(s) => {
            out.say(&s.text, true);
        }
        Event::Ended { end, .. } => match end.how {
            mike::jobs::How::Done => {
                out.tone(Tone::Done);
                out.say(&end.said, false);
            }
            mike::jobs::How::Stopped => {
                out.tone(Tone::Stopped);
            }
            mike::jobs::How::Limit | mike::jobs::How::Failed => {
                out.tone(Tone::Failed);
                out.say(&end.said, true);
            }
        },
        _ => {}
    }
}

/// For a single command: follows the jobs it started until they end,
/// asking on the terminal what they ask the person. `accept` puts each
/// suggestion in.
fn follow(live: &Live, rx: &std::sync::mpsc::Receiver<Event>, accept: bool) {
    if live.jobs.is_empty() {
        return;
    }
    let (t, mut begun) = (Instant::now(), Default::default());
    let line = || {
        let mut l = String::new();
        let _ = std::io::stdin().lock().read_line(&mut l);
        l.trim().to_owned()
    };
    for e in rx.iter() {
        show_event(&e, t, false);
        record_event(&live.conversation, &live.diary, &live.spend, &mut begun, &e);
        match &e {
            Event::Suggest(s) => {
                let verdict = if accept {
                    Input::Accept(s.id)
                } else {
                    print!("          put it in (p), another (a), or no (n)? ");
                    let _ = std::io::stdout().flush();
                    match line().as_str() {
                        "p" => Input::Accept(s.id),
                        "a" => Input::Another(s.id),
                        _ => Input::Reject(s.id),
                    }
                };
                live.jobs.send(s.job, verdict);
            }
            Event::Ask { job, .. } => {
                print!("          › ");
                let _ = std::io::stdout().flush();
                live.jobs.send(*job, Input::Words(line()));
            }
            Event::Confirm { job, .. } => {
                print!("          go ahead? (y/n) ");
                let _ = std::io::stdout().flush();
                live.jobs.send(*job, if line() == "y" { Input::Yes } else { Input::No });
            }
            Event::Ended { .. } if live.jobs.is_empty() => break,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, ms: u64, t: Typed) -> (Instant, Typed) {
        (start + Duration::from_millis(ms), t)
    }

    /// The same key talks both ways: held, its release ends the command;
    /// tapped, it doesn't. When it came up counts, not when Mike, busy,
    /// got round to it.
    #[test]
    fn the_key_held_is_told_from_a_tap() {
        let (keys, to) = Keys::new();
        let start = Instant::now();
        for (down, up, held) in [(0, 90, false), (1000, 3200, true)] {
            to.send(at(start, down, Typed::Down)).unwrap();
            to.send(at(start, up, Typed::Up { held: false })).unwrap();
            assert_eq!(keys.typed(), Some(Typed::Down));
            assert!(keys.is_down());
            assert_eq!(keys.typed(), Some(Typed::Up { held }), "{down} to {up}");
            assert!(!keys.is_down());
        }
        assert_eq!(keys.typed(), None);
        drop(to);
        assert_eq!((keys.next(), keys.next()), (Typed::Quit, Typed::Quit), "once gone, gone");
    }

    /// Taps while Mike works open no microphone afterwards; words typed
    /// meanwhile are still done, and a key held on is listened to.
    #[test]
    fn taps_while_mike_is_busy_are_forgotten() {
        let (keys, to) = Keys::new();
        let start = Instant::now();
        // The press that ended the command comes up while it is done.
        to.send(at(start, 0, Typed::Down)).unwrap();
        assert_eq!(keys.typed(), Some(Typed::Down));
        let up = Typed::Up { held: false };
        for (ms, t) in [(80, up.clone()), (200, Typed::Down), (260, up.clone()), (300, Typed::Words("scroll down".into())), (400, Typed::Cancel)] {
            to.send(at(start, ms, t)).unwrap();
        }
        keys.forget_taps();
        assert_eq!((keys.typed(), keys.typed(), keys.is_down()), (Some(Typed::Words("scroll down".into())), None, false));
        to.send(at(start, 500, Typed::Down)).unwrap();
        keys.forget_taps();
        assert_eq!((keys.typed(), keys.is_down()), (Some(Typed::Down), true));
        to.send(at(start, 1500, up)).unwrap();
        assert_eq!(keys.typed(), Some(Typed::Up { held: true }));
    }
}
