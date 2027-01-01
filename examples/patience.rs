//! What the end-of-turn model makes of each recording named, every 20 ms of
//! it: for choosing how long Mike waits (docs/MEASURED.md, "Patience").
//!
//! cargo run --release --example patience -- FILE.wav... > traces.tsv
//!
//! A line for each: the file, the ms of silence since the last speech and
//! how likely SAVA finds it that the turn is over, in hundredths.

use mike::endpoint::{SAVA, VAD, find};
use transcribe_cpp::{Model, TurnSessionOptions, VadSessionOptions};

const STEP: usize = 320;

fn main() {
    if let Err(e) = run() {
        eprintln!("patience: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    transcribe_cpp::disable_logging();
    let load = |file: &str| Model::load(&find(file).ok_or(format!("{file} is in neither model folder"))?).map_err(|e| e.to_string());
    let (vad, sava) = (load(VAD)?, load(SAVA)?);
    let frame = vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
    for file in std::env::args().skip(1) {
        let sound = mike::sound::read(std::path::Path::new(&file))?;
        let mut hears = vad.vad_session_with(&VadSessionOptions { n_threads: 2 }).map_err(|e| e.to_string())?;
        let mut turn = sava.turn_session_with(&TurnSessionOptions { n_threads: 2 }).map_err(|e| e.to_string())?;
        let (mut speech, mut quiet, mut p) = (false, 0, 0.0_f32);
        let (mut quiets, mut ps) = (Vec::new(), Vec::new());
        for chunk in sound.chunks(STEP) {
            for v in hears.stream_feed(chunk).map_err(|e| e.to_string())?.probs {
                if v >= 0.5 {
                    (speech, quiet) = (true, 0);
                } else if v < 0.35 && speech {
                    quiet += frame;
                }
            }
            if let Some(last) = turn.stream_feed(chunk).map_err(|e| e.to_string())?.probs.last() {
                p = *last;
            }
            quiets.push(if speech { (quiet * 1000 / 16_000).to_string() } else { "-1".into() });
            ps.push(format!("{:.0}", p * 100.0));
        }
        println!("{file}\t{}\t{}", quiets.join(" "), ps.join(" "));
    }
    Ok(())
}
