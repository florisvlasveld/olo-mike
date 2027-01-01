//! How late the sound of a recording is: `first-sound SOURCE TIMES` says how
//! many ms it takes until the first 100 ms of it are in, with the microphone
//! let go of in between and held on to. (The first buffer by itself says
//! little: it can be one from before.) It records, so only for a PipeWire of
//! a test's own (`tools/open-mic start`).

use std::time::{Duration, Instant};

use mike::{mic::Mic, sound::RATE};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if std::env::var("PIPEWIRE_REMOTE").is_err() {
        return Err("only in a PipeWire of a test's own (PIPEWIRE_REMOTE)".into());
    }
    let mut mic = Mic::open(Some(&args[1]))?;
    for let_go in [true, false] {
        let mut took = Vec::new();
        // (The first one links it, which the second way is to find done.)
        for n in 0..=args[2].parse::<usize>().map_err(|e| e.to_string())? {
            let began = Instant::now();
            mic.start();
            let mut came = 0;
            while came < RATE as usize / 10 && began.elapsed() < Duration::from_secs(3) {
                came += mic.next(came, Duration::from_secs(1)).len();
            }
            if n > 0 {
                took.push(began.elapsed().as_millis());
            }
            mic.stop();
            if let_go {
                mic.let_go();
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        took.sort();
        println!("{} {} {} {}", if let_go { "let go of" } else { "held" }, took[took.len() / 2], took[0], took[took.len() - 1]);
    }
    Ok(())
}
