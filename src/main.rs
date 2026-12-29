//! `hark`: say what to do on an Olo screen.
//!
//!   hark listen [--screen NAME] [OPTIONS]   Enter starts speaking, Enter stops; q quits
//!   hark hear FILE.wav… [--screen NAME] [OPTIONS]
//!   hark say TEXT… [--screen NAME] [OPTIONS]  (no speech: the text as if heard)
//!   hark bench FILE.wav…                     speech to text alone, timed
//!   hark screen [--screen NAME]              the screen as the model reads it, and its size
//!   hark ping                                the round trip to Anthropic, on an open connection
//!   hark endpoint [DIR] [--ways silence:300,smart:160:1500,sava:0.9:1500,…]
//!                                            ways of telling a command has ended, judged
//!   hark eval [CASES.json] [--models A,B/off,…] [--runs N] [--budget DOLLARS]
//!                                            models compared on commands with known answers
//!
//! OPTIONS: --dry-run (decide, don't act), --fast-only (no model),
//! --model-only (skip the fast path), --keep DIR (listen: keep each
//! recording as a WAV there), --auto (listen: each command ends by itself,
//! told by SAVA) or --end WAY (the same, told another way: see `endpoint`).
//!
//! The screen is an Agent Screen (`olo-screen start NAME`), `hark` unless
//! `--screen` or `HARK_SCREEN` says. Hark never drives the person's own
//! screen. The speech model is `HARK_STT_MODEL`, else the first found of
//! the ones `ear.rs` lists (Carbon's folder included). The model path uses
//! `HARK_MODEL_BASE`, `HARK_MODEL`, `HARK_EFFORT` (see `brain.rs`).

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use hark::brain::Brain;
use hark::ear::{Ear, Heard};
use hark::journal::{self, Entry, Timings};
use hark::screen::{Acted, Action, Context, Desk, Screen, Wait};
use hark::{fast, guard, mic, sound};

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
    runs: u32,
    budget: f64,
    words: Vec<String>,
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(verb) = args.next() else {
        eprintln!("usage: hark listen|hear FILE…|say TEXT…|bench FILE… [--screen NAME] [--dry-run] [--fast-only] [--model-only] [--keep DIR]");
        return ExitCode::from(2);
    };
    let mut o = Options {
        screen: std::env::var("HARK_SCREEN").unwrap_or_else(|_| "hark".into()),
        dry_run: false,
        fast_only: false,
        model_only: false,
        keep: None,
        models: None,
        ways: None,
        auto: None,
        runs: 2,
        budget: 2.0,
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
            "--auto" => o.auto = o.auto.take().or_else(|| Some(AUTO.to_owned())),
            "--end" => o.auto = args.next(),
            "--runs" => o.runs = args.next().and_then(|n| n.parse().ok()).unwrap_or(2),
            "--budget" => o.budget = args.next().and_then(|n| n.parse().ok()).unwrap_or(2.0),
            _ => o.words.push(a),
        }
    }
    let result = match verb.as_str() {
        "say" => say(&o),
        "hear" => hear(&o),
        "listen" => listen(&o),
        "bench" => bench(&o),
        "screen" => show_screen(&o),
        "endpoint" => endpoint(&o),
        "ping" => ping(),
        "eval" => eval(&o),
        _ => Err(format!("hark: no command {verb}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hark: {e}");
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

/// The round trip to Anthropic on an open connection: a model lookup,
/// which costs nothing, ten times.
fn ping() -> Result<(), String> {
    let model = Brain::from_env().model;
    hark::claude::warm(&model)?;
    let mut ms: Vec<u128> = (0..10)
        .map(|_| {
            let t = Instant::now();
            hark::claude::warm(&model).map(|_| t.elapsed().as_millis())
        })
        .collect::<Result<_, _>>()?;
    ms.sort();
    println!("round trip to Anthropic: {} ms middle, {}..{} ms", ms[5], ms[0], ms[9]);
    Ok(())
}

/// Judges ways of telling that a command has ended on the recordings in a
/// folder (`tests/speech/pauses` unless named) against its `truth.tsv`.
fn endpoint(o: &Options) -> Result<(), String> {
    use hark::endpoint::{self, Way};
    let dir = PathBuf::from(o.words.first().map_or("tests/speech/pauses", String::as_str));
    let ways = o.ways.clone().unwrap_or_else(|| "silence:200,silence:300,silence:500,silence:800,smart:160:1500,sava:0.5:1500,sava:0.9:1500".into());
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
    let text = hark::brain::screen_text(&ctx);
    let widgets = ctx.focused.as_ref().map_or(0, |t| t.nodes.len());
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
    command(o, &screen, &heard, ctx, Timings { read, ..Default::default() }, start, None);
    Ok(())
}

fn hear(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    let mut ear = load_ear()?;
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
        command(o, &screen, &heard, ctx, Timings { hear: heard.ms, read, ..Default::default() }, start, None);
    }
    Ok(())
}

/// How `--auto` tells that a command has ended: SAVA, or 1.2 s of silence.
/// On synthetic speech it ended about 90 ms after the words in 7 of 10 and
/// waited through pauses of up to 1.2 s (docs/MEASURED.md).
const AUTO: &str = "sava:0.5:1200";

fn listen(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    // The model loads while the person gets ready, and the connection to
    // Claude opens.
    let ear = std::thread::spawn(load_ear);
    let brain = hark::brain::Brain::from_env();
    let model_path = brain.provider == hark::brain::Provider::Claude && !o.fast_only;
    if model_path {
        let model = brain.model.clone();
        std::thread::spawn(move || {
            if let Err(e) = hark::claude::warm(&model) {
                eprintln!("Claude can't be reached yet: {e}");
            }
        });
    }
    let way = o.auto.as_deref().map(hark::endpoint::Way::parse).transpose()?;
    let enders = way.map(|_| hark::endpoint::Models::load()).transpose()?;
    let mut mic = mic::Mic::open()?;
    match way {
        Some(w) => println!("Hark listens for screen “{}”. Press Enter and speak; it hears when you've finished ({}). q and Enter quits.", o.screen, w.label()),
        None => println!("Hark listens for screen “{}”. Press Enter, speak, press Enter. q and Enter quits.", o.screen),
    }
    let mut ear = ear.join().map_err(|_| "loading the speech model panicked".to_owned())??;
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut n = 0;
    loop {
        print!("› ");
        let _ = std::io::stdout().flush();
        match lines.next() {
            Some(Ok(l)) if l.trim() == "q" => break,
            Some(Ok(_)) => {}
            _ => break,
        }
        mic.start();
        // What's on screen is read while the person speaks, and sent ahead to
        // the model where that helps; only the model path waits for it.
        let (warm_tx, warm_rx) = std::sync::mpsc::channel();
        let ctx = std::thread::spawn({
            let (name, brain) = (o.screen.clone(), brain.clone());
            move || {
                let t = Instant::now();
                let read = Screen::new(&name).context().map(|c| (c, t.elapsed().as_millis() as u64));
                if model_path && let Ok((c, _)) = &read {
                    let c = c.clone();
                    let _ = warm_tx.send(std::thread::spawn(move || {
                        if let Err(e) = hark::claude::prewarm_if_it_helps(&brain, &c) {
                            eprintln!("sending the screen ahead failed: {e}");
                        }
                    }));
                }
                read
            }
        });
        match (way, &enders) {
            (Some(w), Some(models)) => {
                print!("● listening ");
                let _ = std::io::stdout().flush();
                let mut ender = hark::endpoint::Ender::new(models, w)?;
                let (mut fed, began) = (0, Instant::now());
                // A command longer than this is ended anyway.
                while began.elapsed() < std::time::Duration::from_secs(15) {
                    let more = mic.next(fed, std::time::Duration::from_millis(200));
                    fed += more.len();
                    if !more.is_empty() && ender.feed(&more)? {
                        break;
                    }
                }
                println!("(ended)");
            }
            _ => {
                print!("● listening, Enter to stop ");
                let _ = std::io::stdout().flush();
                let _ = lines.next();
            }
        }
        let start = Instant::now();
        let (sound, first) = mic.stop();
        let (ctx, read) = ctx.join().map_err(|_| "reading the screen panicked")??;
        let warming = warm_rx.try_recv().ok();
        n += 1;
        if let Some(dir) = &o.keep {
            let _ = std::fs::create_dir_all(dir);
            let _ = sound::write(&dir.join(format!("{n:03}.wav")), &sound);
        }
        if sound.len() < sound::RATE as usize / 4 {
            println!("(too short to hear)");
            continue;
        }
        ear.vocabulary(words_on(&ctx));
        let heard = ear.hear(&sound)?;
        command(o, &screen, &heard, ctx, Timings { sound: first.unwrap_or(0), hear: heard.ms, read, ..Default::default() }, start, warming);
    }
    Ok(())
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
    use hark::eval::{self, Contender};
    let file = PathBuf::from(o.words.first().map_or("tests/eval/commands.json", String::as_str));
    let models = o.models.clone().unwrap_or_else(|| "claude-haiku-5-5/off,claude-haiku-5-5,claude-sonnet-5-6,claude-opus-5-6".into());
    let contenders: Vec<Contender> = models.split(',').map(Contender::parse).collect();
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

/// Asks the person on the terminal; with no terminal, the answer is no.
fn confirm(action: &Action, reason: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        println!("  held back: it {reason}, and there's no one at a terminal to say yes");
        return false;
    }
    print!("  this {reason} ({}). Go ahead? [y/N] ", action.describe());
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    matches!(answer.trim(), "y" | "Y" | "yes" | "ja" | "j")
}

/// What was heard, done: the fast path, else the model.
fn command(o: &Options, screen: &Screen, heard: &Heard, ctx: Context, mut ms: Timings, start: Instant, warming: Option<std::thread::JoinHandle<()>>) {
    let dry = Dry(screen);
    let desk: &dyn Desk = if o.dry_run { &dry } else { screen };
    println!("heard  “{}”{}{}", heard.text, heard.language.as_deref().map(|l| format!(" ({l})")).unwrap_or_default(), if heard.ms > 0 { format!(" in {} ms", heard.ms) } else { String::new() });
    let mut entry = Entry { said: heard.text.clone(), language: heard.language.clone(), ..Default::default() };
    if heard.text.is_empty() {
        println!("  (nothing)");
        return;
    }
    let decide = Instant::now();
    let plan = if o.model_only { None } else { fast::plan(&heard.text, &ctx) };
    ms.decide = decide.elapsed().as_millis() as u64;
    if let Some(plan) = plan {
        entry.path = "fast".into();
        entry.actions.push(plan.action.describe());
        println!("fast   {} · {:.2} · {} ms", plan.why, plan.score, ms.decide);
        let go = match guard::risky(&plan.action, &ctx) {
            Some(reason) => confirm(&plan.action, &reason),
            None => true,
        };
        if !go {
            entry.path = "refused".into();
        } else {
            match desk.act(&plan.action, Wait::Quick) {
                Ok(acted) => {
                    ms.act = acted.ms;
                    ms.to_first_action = start.elapsed().as_millis() as u64;
                    println!("done   {} in {} ms{}", plan.action.describe(), acted.ms, if o.dry_run { " (dry run)" } else { "" });
                }
                Err(e) => {
                    println!("failed {e}");
                    entry.error = Some(e);
                }
            }
        }
    } else if o.fast_only {
        entry.path = "none".into();
        println!("fast   no sure match ({} ms); the model path is off", ms.decide);
    } else {
        entry.path = "model".into();
        let brain = Brain::from_env();
        println!("model  {} at {} effort", brain.model, brain.effort);
        // The screen sent ahead must be in the cache before the call reads it.
        if let Some(w) = warming {
            let _ = w.join();
        }
        let decide = Instant::now();
        let before = decide.duration_since(start).as_millis() as u64;
        let outcome = brain.run(&heard.text, desk, &mut |a, r| confirm(a, r), &mut |line| println!("  {line}"));
        entry.model = Some(brain.model.clone());
        ms.decide = outcome.as_ref().ok().and_then(|o| o.ms_first_call).unwrap_or_else(|| decide.elapsed().as_millis() as u64);
        match outcome {
            Ok(out) => {
                ms.act = out.steps.iter().filter_map(|(_, r)| r.as_ref().ok()).sum();
                ms.to_first_action = before + ms.decide + out.steps.first().and_then(|(_, r)| r.as_ref().ok()).copied().unwrap_or(0);
                entry.actions = out.steps.iter().map(|(a, r)| format!("{}{}", a.describe(), r.as_ref().err().map(|e| format!(" ({e})")).unwrap_or_default())).collect();
                entry.model_ms = out.ms_model.clone();
                entry.model_said = out.said.clone();
                entry.tokens = out.tokens;
                if let Some(s) = &out.said {
                    println!("said   {s}");
                }
            }
            Err(e) => {
                println!("failed {e}");
                entry.error = Some(e);
            }
        }
    }
    let total = start.elapsed().as_millis();
    println!("time   read {} · hear {} · decide {} · act {} · end of speech to action {} ms (all {total} ms)", ms.read, ms.hear, ms.decide, ms.act, ms.to_first_action);
    entry.ms = ms;
    entry.ms_total = total as u64;
    journal::add(entry);
}
