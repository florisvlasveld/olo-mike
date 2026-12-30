//! Says something into a WAV file, or (with `--play`) out loud.
//!
//! cargo run --release -p mike-voice --example say -- [--lang nl] [--voice NAME]
//!     [--speed 1.1] [--volume 0.9] [--fetch] (--out FILE.wav | --play [--target NODE]) TEXT...
//!
//! `--fetch` first fetches the voice into ~/.local/share/mike/voices (63 MB
//! each). `--play` plays on the default output, where people hear it;
//! `--target` names another PipeWire node to play into.

use std::path::PathBuf;
use std::time::Instant;

use mike_voice::{Lang, Options, Speech, Voice};

fn main() {
    if let Err(e) = run() {
        eprintln!("say: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut lang, mut voice, mut out, mut play, mut target, mut fetch, mut speed, mut volume) = (Lang::En, None, None, false, None, false, 1.0, 0.9);
    let mut words = Vec::new();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--lang" => lang = args.next().as_deref().and_then(Lang::from_code).ok_or("--lang takes en, nl, de, fr, es, it or pt")?,
            "--voice" => voice = Some(args.next().ok_or("--voice takes a name")?),
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out takes a file")?)),
            "--play" => play = true,
            "--target" => target = Some(args.next().ok_or("--target takes a node name")?),
            "--fetch" => fetch = true,
            "--speed" => speed = args.next().and_then(|s| s.parse().ok()).ok_or("--speed takes a number")?,
            "--volume" => volume = args.next().and_then(|s| s.parse().ok()).ok_or("--volume takes a number from 0 to 1")?,
            _ => words.push(a),
        }
    }
    let text = words.join(" ");
    let name = voice.unwrap_or_else(|| mike_voice::default_voice(lang).to_owned());
    let options = Options { voices: vec![(lang, name.clone())], target, speed, volume, ..Options::default() };
    if fetch {
        let mut shown = 0;
        mike_voice::fetch(&name, &options.folder, |done, total| {
            let pct = done * 100 / total.max(1);
            if pct >= shown + 10 || done == total {
                eprintln!("{name}: {pct}%");
                shown = pct;
            }
        })?;
    }
    if text.is_empty() {
        return Ok(());
    }
    if play {
        let start = Instant::now();
        let voice = Voice::load(&options)?;
        eprintln!("loaded in {} ms", start.elapsed().as_millis());
        return voice.say(&text, lang).wait();
    }
    let out = out.ok_or("say where: --out FILE.wav, or --play")?;
    let start = Instant::now();
    let mut speech = Speech::load(&options)?;
    eprintln!("loaded in {} ms", start.elapsed().as_millis());
    let start = Instant::now();
    let sound = speech.make(&text, lang)?;
    let took = start.elapsed().as_secs_f64();
    let seconds = sound.len() as f64 / speech.rate() as f64;
    eprintln!("{seconds:.2} s of speech made in {:.0} ms ({:.3} of real time)", took * 1e3, took / seconds);
    let spec = hound::WavSpec { channels: 1, sample_rate: speech.rate(), bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(&out, spec).map_err(|e| format!("{}: {e}", out.display()))?;
    for s in sound {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}
