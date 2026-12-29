//! Sound files, as the ear takes them: 16 kHz mono in -1..1.

use std::path::Path;

use rubato::{FftFixedInOut, Resampler};

pub const RATE: u32 = 16_000;

/// A WAV file (16 or 24 bit, or float), mixed to mono and resampled.
pub fn read(path: &Path) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>(),
        hound::SampleFormat::Int => {
            let full = (1i64 << (spec.bits_per_sample - 1)) as f32;
            reader.samples::<i32>().map(|s| s.map(|s| s as f32 / full)).collect::<Result<_, _>>()
        }
    }
    .map_err(|e| format!("{}: {e}", path.display()))?;
    let mono: Vec<f32> = interleaved.chunks(channels).map(|c| c.iter().sum::<f32>() / channels as f32).collect();
    resample(&mono, spec.sample_rate)
}

/// `sound` at `rate`, at 16 kHz.
pub fn resample(sound: &[f32], rate: u32) -> Result<Vec<f32>, String> {
    if rate == RATE || sound.is_empty() {
        return Ok(sound.to_vec());
    }
    let mut r = FftFixedInOut::<f32>::new(rate as usize, RATE as usize, 1024, 1).map_err(|e| e.to_string())?;
    let delay = r.output_delay();
    let mut out = Vec::with_capacity(sound.len() * RATE as usize / rate as usize + 2048);
    let mut at = 0;
    while at + r.input_frames_next() <= sound.len() {
        let n = r.input_frames_next();
        out.extend_from_slice(&r.process(&[&sound[at..at + n]], None).map_err(|e| e.to_string())?[0]);
        at += n;
    }
    // The rest, and enough silence to flush what the filter holds back.
    let mut tail = sound[at..].to_vec();
    tail.resize(r.input_frames_next(), 0.0);
    out.extend_from_slice(&r.process(&[&tail], None).map_err(|e| e.to_string())?[0]);
    let silence = vec![0.0; r.input_frames_next()];
    out.extend_from_slice(&r.process(&[&silence], None).map_err(|e| e.to_string())?[0]);
    let wanted = (sound.len() as u64 * RATE as u64 / rate as u64) as usize;
    Ok(out.into_iter().skip(delay).take(wanted).collect())
}

/// A 16 kHz mono WAV, for keeping what the microphone heard.
pub fn write(path: &Path, sound: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec { channels: 1, sample_rate: RATE, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| format!("{}: {e}", path.display()))?;
    for s in sound {
        w.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}
