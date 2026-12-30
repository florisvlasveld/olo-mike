//! Measures Mike's voice on this computer: loading, making speech (time,
//! real-time factor, CPU), the first sound and a stop through PipeWire, and
//! what it costs while idle. Playback goes into a silent output of its own
//! (tests/common/sink.rs), never to the speakers.
//!
//! cargo run --release -p mike-voice --example bench [-- RUNS]

use std::time::{Duration, Instant};

use mike_voice::{Lang, Options, Speech, Voice};

#[path = "../tests/common/sink.rs"]
mod sink;

const SENTENCES: &[(Lang, &str)] = &[
    (Lang::En, "Looking it up."),
    (Lang::En, "Mailroom isn't open, so I can't send it yet."),
    (Lang::En, "I found a quote by Ursula Le Guin about patience, from her book The Left Hand of Darkness."),
    (Lang::Nl, "Ik zoek het op."),
    (Lang::Nl, "Mailroom is niet open, dus ik kan het nog niet versturen."),
    (Lang::Nl, "Ik heb een citaat van Ursula Le Guin over geduld gevonden, uit haar boek De linkerhand van het duister."),
];

fn main() {
    let runs: usize = std::env::args().nth(1).and_then(|r| r.parse().ok()).unwrap_or(5);
    println!("{runs} runs each, load average {}", std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim());

    println!("\nLoading (with a first run to set up the buffers):");
    for lang in [Lang::En, Lang::Nl] {
        let rss = rss_mb();
        let start = Instant::now();
        let speech = Speech::load(&only(lang)).expect("the voice loads");
        println!("  {}: {} ms, {:.0} MB more memory", mike_voice::default_voice(lang), start.elapsed().as_millis(), rss_mb() - rss);
        drop(speech);
    }

    println!("\nMaking speech, nothing played (middle of {runs}):");
    let mut speech = Speech::load(&Options::default()).expect("the voices load");
    println!("  {:>6} {:>7} {:>6} {:>6}  sentence", "made", "speech", "rtf", "cores");
    for (lang, text) in SENTENCES {
        let mut times = Vec::new();
        let mut seconds = 0.0;
        for _ in 0..runs {
            let (cpu, start) = (cpu_seconds(), Instant::now());
            let sound = speech.make(text, *lang).expect("speech is made");
            times.push((start.elapsed().as_secs_f64(), cpu_seconds() - cpu));
            seconds = sound.len() as f64 / speech.rate() as f64;
        }
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (wall, cpu) = times[times.len() / 2];
        println!("  {:>4.0}ms {seconds:>6.2}s {:>6.3} {:>6.1}  {text}", wall * 1e3, wall / seconds, cpu / wall);
    }
    drop(speech);

    println!("\nThrough PipeWire, into a silent output:");
    let out = sink::Sink::open();
    let voice = Voice::load(&Options { target: Some(out.name.clone()), ..Options::default() }).expect("the voice loads");
    for (lang, text) in [(Lang::En, SENTENCES[0].1), (Lang::Nl, SENTENCES[3].1), (Lang::En, SENTENCES[2].1)] {
        let mut waits = Vec::new();
        for _ in 0..runs {
            asleep(&voice);
            std::thread::sleep(Duration::from_millis(300));
            let said = Instant::now();
            let speaking = voice.say(text, lang);
            let first = out.first_sound(said, Duration::from_secs(3)).expect("sound came");
            waits.push(first - said);
            speaking.wait().expect("it played");
        }
        waits.sort();
        println!("  first sound {} ms (from {} to {} ms): {text}", waits[runs / 2].as_millis(), waits[0].as_millis(), waits[runs - 1].as_millis());
    }
    let mut silences = Vec::new();
    for _ in 0..runs {
        asleep(&voice);
        let speaking = voice.say(SENTENCES[2].1, Lang::En);
        out.first_sound(Instant::now() - Duration::from_secs(1), Duration::from_secs(3)).expect("sound came");
        std::thread::sleep(Duration::from_millis(500));
        while !out.newest_is_loud() {
            std::thread::sleep(Duration::from_millis(1));
        }
        let stopped = Instant::now();
        speaking.stop();
        std::thread::sleep(Duration::from_millis(200));
        silences.push(out.last_sound().expect("sound came").saturating_duration_since(stopped));
    }
    silences.sort();
    println!("  silent after stop(): {} ms (from {} to {} ms)", silences[runs / 2].as_millis(), silences[0].as_millis(), silences[runs - 1].as_millis());

    // What speaking costs, and what being idle costs, thread by thread.
    asleep(&voice);
    let before = threads();
    let start = Instant::now();
    voice.say(&[SENTENCES[1].1, SENTENCES[2].1, SENTENCES[1].1, SENTENCES[2].1].join(" "), Lang::En).wait().expect("it played");
    let (making, playing, wakeups) = cost(&before, &threads());
    let seconds = start.elapsed().as_secs_f64();
    println!("\nSpeaking for {seconds:.1} s: {making:.2} s of CPU making speech, {playing:.2} s playing it ({wakeups} wakeups)");
    asleep(&voice);
    std::thread::sleep(Duration::from_millis(500));
    let before = threads();
    std::thread::sleep(Duration::from_secs(10));
    let (making, playing, wakeups) = cost(&before, &threads());
    println!("Idle for 10 s after: {:.2} s of CPU and {wakeups} wakeups in the voice's threads", making + playing);
}

/// CPU seconds spent making speech and playing it between two looks at the
/// threads, and how often they woke. The sink is the bench's own, and the
/// main thread only waits.
fn cost(before: &[(u32, String, u64, u64)], after: &[(u32, String, u64, u64)]) -> (f64, f64, u64) {
    let (mut making, mut playing, mut wakeups) = (0.0, 0.0, 0);
    for (tid, name, ticks, switches) in after {
        let Some((_, _, t0, s0)) = before.iter().find(|b| b.0 == *tid) else { continue };
        if name == "test-sink" || *tid == std::process::id() {
            continue;
        }
        let cpu = (ticks - t0) as f64 / 100.0;
        if name == "mike-voice-out" {
            playing += cpu;
        } else {
            making += cpu;
        }
        wakeups += switches - s0;
    }
    (making, playing, wakeups)
}

fn only(lang: Lang) -> Options {
    let mut options = Options::default();
    options.voices.retain(|(l, _)| *l == lang);
    options
}

fn asleep(voice: &Voice) {
    let until = Instant::now() + Duration::from_secs(3);
    while voice.is_playing() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Each thread of this process: its id, name, CPU ticks (100 a second) and
/// times it woke.
fn threads() -> Vec<(u32, String, u64, u64)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let Ok(tid) = entry.file_name().to_string_lossy().parse::<u32>() else { continue };
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        let status = std::fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        let name = stat.split_once('(').and_then(|(_, r)| r.rsplit_once(')')).map(|(n, _)| n.to_owned()).unwrap_or_default();
        let fields: Vec<&str> = stat.rsplit_once(')').map(|(_, r)| r.split_whitespace().collect()).unwrap_or_default();
        let ticks = fields.get(11).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0) + fields.get(12).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let switches = status.lines().filter(|l| l.contains("ctxt_switches")).filter_map(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).sum();
        found.push((tid, name, ticks, switches));
    }
    found
}

fn cpu_seconds() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: a valid timespec to write into.
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

fn rss_mb() -> f64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
}
