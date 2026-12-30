//! Writes Hark's tones to a WAV file, a second each, in the order of
//! `Tone::ALL`, as loud as Hark plays them:
//!
//! cargo run --release -p hark-voice --example tones -- FILE.wav

use hark_voice::Tone;

const RATE: u32 = 48_000;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args().nth(1).ok_or("tones takes a file")?;
    let mut w = hound::WavWriter::create(file, hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int })?;
    for tone in Tone::ALL {
        let sound = tone.sound(RATE, hark_voice::Options::default().volume / 12.0);
        for i in 0..RATE as usize {
            w.write_sample((sound.get(i).copied().unwrap_or(0.0) * 32767.0) as i16)?;
        }
    }
    Ok(w.finalize()?)
}
