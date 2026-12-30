//! Is Mike's name written down right? For docs/MEASURED.md, “The name,
//! early” and “The name, alone”.
//!
//!     name early FILE…    each recording cut 0.8, 1.0, 1.2 and 1.5 s after
//!                         its speech begins, and whole
//!     name alone FILE…    each recording with 0 to 300 ms of silence left
//!                         round its speech
//!
//! A * marks what counts as the name. The files are called LABEL-VOICE.wav,
//! and the counts at the end are by LABEL. `MIKE_NAME` is the name, “Mike”
//! if it isn't set.

use std::collections::BTreeMap;
use std::path::PathBuf;

use mike::{ear::Ear, endpoint, open, sound};
use transcribe_cpp::{Model, VadSessionOptions};

const MS: usize = 16;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let early = match args.next().as_deref() {
        Some("early") => true,
        Some("alone") => false,
        _ => return Err("usage: name early|alone FILE…".into()),
    };
    let mut files: Vec<PathBuf> = args.map(PathBuf::from).collect();
    files.sort();
    let name = std::env::var("MIKE_NAME").unwrap_or_else(|_| "Mike".into());
    let mut ear = Ear::load(&Ear::find_model()?)?;
    let vad = Model::load(&endpoint::find(endpoint::VAD).ok_or("no Silero VAD")?).map_err(|e| e.to_string())?;
    let frame = vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
    // Before the speech, and after its start (early) or its end (alone).
    let ways: Vec<(usize, Option<usize>)> =
        if early { [Some(800), Some(1000), Some(1200), Some(1500), None].map(|c| (300, c)).to_vec() } else { [0, 32, 64, 100, 150, 200, 300].map(|m| (m, Some(m))).to_vec() };
    let mut counts: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut of: BTreeMap<String, usize> = BTreeMap::new();
    for f in &files {
        let mut pcm = vec![0.0f32; 600 * MS];
        pcm.extend(sound::read(f)?);
        pcm.extend(vec![0.0f32; 600 * MS]);
        let stem = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let probs = vad.vad_session_with(&VadSessionOptions { n_threads: 2 }).and_then(|mut s| s.stream_feed(&pcm)).map_err(|e| e.to_string())?.probs;
        let (Some(on), Some(off)) = (probs.iter().position(|p| *p >= 0.5), probs.iter().rposition(|p| *p >= 0.35)) else {
            println!("{stem}\tno speech");
            continue;
        };
        let (on, off) = (on * frame, (off + 1) * frame);
        let label = stem.split('-').next().unwrap_or(&stem).to_owned();
        *of.entry(label.clone()).or_default() += 1;
        let count = counts.entry(label).or_insert_with(|| vec![0; ways.len()]);
        print!("{stem}");
        for (i, (before, after)) in ways.iter().enumerate() {
            let to = after.map_or(pcm.len(), |a| if early { on + a * MS } else { off + a * MS }).min(pcm.len());
            let h = ear.hear(&pcm[on.saturating_sub(before * MS)..to])?;
            let hit = open::called(&h.text, &name).is_some();
            count[i] += usize::from(hit);
            print!("\t{}{} [{}]", if hit { "*" } else { "" }, h.text, h.ms);
        }
        println!();
    }
    println!("\n{}", ways.iter().map(|(b, a)| if early { a.map_or("whole".into(), |a| format!("{a} ms")) } else { format!("{b} ms") }).collect::<Vec<_>>().join("\t"));
    for (label, n) in counts {
        println!("{}\t{label}, of {}", n.iter().map(usize::to_string).collect::<Vec<_>>().join("\t"), of[&label]);
    }
    Ok(())
}
