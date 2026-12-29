//! Hark's tones, made in code: short, quiet, and told apart by their shape
//! as much as their pitch. Opening and closing the microphone are a glide up
//! and a glide down; done is two notes rising, a question is three quick
//! taps, and a failure two low notes falling.

use std::f32::consts::TAU;

/// What a tone says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The microphone is open.
    Listening,
    /// Hark stopped: the microphone closed, or a job was stopped.
    Stopped,
    /// Done.
    Done,
    /// Hark waits for the person's yes.
    NeedsYes,
    /// Something failed.
    Failed,
}

impl Tone {
    pub const ALL: [Tone; 5] = [Tone::Listening, Tone::Stopped, Tone::Done, Tone::NeedsYes, Tone::Failed];
}

/// A note: from one pitch to another (the same for a plain note), its
/// length, and a little of the third harmonic for a duller sound.
struct Note {
    from: f32,
    to: f32,
    seconds: f32,
    /// Silence before it, in seconds.
    gap: f32,
    dull: f32,
}

const fn note(from: f32, to: f32, seconds: f32, gap: f32) -> Note {
    Note { from, to, seconds, gap, dull: 0.0 }
}

/// The tone's sound at `rate`, peaking at `peak`.
pub fn make(tone: Tone, rate: u32, peak: f32) -> Vec<f32> {
    let notes: &[Note] = match tone {
        Tone::Listening => &[note(587.0, 880.0, 0.09, 0.0)],
        Tone::Stopped => &[note(880.0, 587.0, 0.09, 0.0)],
        Tone::Done => &[note(784.0, 784.0, 0.05, 0.0), note(1047.0, 1047.0, 0.07, 0.0)],
        Tone::NeedsYes => &[note(988.0, 988.0, 0.03, 0.0), note(988.0, 988.0, 0.03, 0.02), note(988.0, 988.0, 0.03, 0.02)],
        Tone::Failed => &[Note { dull: 0.3, ..note(392.0, 392.0, 0.06, 0.0) }, Note { dull: 0.3, ..note(311.0, 311.0, 0.07, 0.01) }],
    };
    let rate = rate as f32;
    let mut out = Vec::new();
    for n in notes {
        out.resize(out.len() + (n.gap * rate) as usize, 0.0);
        let len = (n.seconds * rate) as usize;
        // A short rise and a longer fall, both smooth, so nothing clicks.
        let (rise, fall) = ((0.005 * rate) as usize, (0.025 * rate) as usize);
        let mut phase = 0.0f32;
        for i in 0..len {
            let t = i as f32 / len as f32;
            phase += TAU * (n.from + (n.to - n.from) * t) / rate;
            let shape = if i < rise {
                0.5 - 0.5 * (std::f32::consts::PI * i as f32 / rise as f32).cos()
            } else if len - i < fall {
                0.5 - 0.5 * (std::f32::consts::PI * (len - i) as f32 / fall as f32).cos()
            } else {
                1.0
            };
            let wave = (phase.sin() + n.dull * (3.0 * phase).sin()) / (1.0 + n.dull);
            out.push(peak * shape * wave);
        }
    }
    out
}
