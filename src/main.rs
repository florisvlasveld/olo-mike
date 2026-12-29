//! `hark`: say what to do on an Olo screen.
//!
//!   hark listen [--screen NAME] [OPTIONS]   Enter starts speaking, Enter stops; q quits
//!   hark hear FILE.wav… [--screen NAME] [OPTIONS]
//!   hark say TEXT… [--screen NAME] [OPTIONS]  (no speech: the text as if heard)
//!   hark bench FILE.wav…                     speech to text alone, timed
//!   hark eval [CASES.json] [--models A,B/off,…] [--runs N] [--budget DOLLARS]
//!                                            models compared on commands with known answers
//!
//! OPTIONS: --dry-run (decide, don't act), --fast-only (no model),
//! --model-only (skip the fast path), --keep DIR (listen: keep each
//! recording as a WAV there).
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
    command(o, &screen, &heard, ctx, Timings { read, ..Default::default() }, start);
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
        command(o, &screen, &heard, ctx, Timings { hear: heard.ms, read, ..Default::default() }, start);
    }
    Ok(())
}

fn listen(o: &Options) -> Result<(), String> {
    let screen = Screen::new(&o.screen);
    // The model loads while the person gets ready, and the connection to
    // Claude opens.
    let ear = std::thread::spawn(load_ear);
    let brain = hark::brain::Brain::from_env();
    if brain.provider == hark::brain::Provider::Claude && !o.fast_only {
        std::thread::spawn(move || {
            if let Err(e) = hark::claude::warm(&brain.model) {
                eprintln!("Claude can't be reached yet: {e}");
            }
        });
    }
    let mut mic = mic::Mic::open()?;
    println!("Hark listens for screen “{}”. Press Enter, speak, press Enter. q and Enter quits.", o.screen);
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
        // What's on screen is read while the person speaks.
        let ctx = std::thread::spawn({
            let name = o.screen.clone();
            move || {
                let t = Instant::now();
                Screen::new(&name).context().map(|c| (c, t.elapsed().as_millis() as u64))
            }
        });
        print!("● listening, Enter to stop ");
        let _ = std::io::stdout().flush();
        let _ = lines.next();
        let start = Instant::now();
        let (sound, first) = mic.stop();
        let (ctx, read) = ctx.join().map_err(|_| "reading the screen panicked")??;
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
        command(o, &screen, &heard, ctx, Timings { sound: first.unwrap_or(0), hear: heard.ms, read, ..Default::default() }, start);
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
fn command(o: &Options, screen: &Screen, heard: &Heard, ctx: Context, mut ms: Timings, start: Instant) {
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
        let decide = Instant::now();
        let before = decide.duration_since(start).as_millis() as u64;
        let outcome = brain.run(&heard.text, desk, &mut |a, r| confirm(a, r), &mut |line| println!("  {line}"));
        ms.decide = outcome.as_ref().ok().and_then(|o| o.ms_first_call).unwrap_or_else(|| decide.elapsed().as_millis() as u64);
        match outcome {
            Ok(out) => {
                ms.act = out.steps.iter().filter_map(|(_, r)| r.as_ref().ok()).sum();
                ms.to_first_action = before + ms.decide + out.steps.first().and_then(|(_, r)| r.as_ref().ok()).copied().unwrap_or(0);
                entry.actions = out.steps.iter().map(|(a, r)| format!("{}{}", a.describe(), r.as_ref().err().map(|e| format!(" ({e})")).unwrap_or_default())).collect();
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
    journal::add(entry);
}
