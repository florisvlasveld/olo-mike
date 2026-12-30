//! Hark's tones, made in code: soft taps, as of a finger on wood. Each is a
//! low note that begins gently and dies away at once, so none of them holds
//! on and beeps. They are told apart by their number and which way they go:
//! opening the microphone is two taps rising, closing it two falling; done
//! is one, a question the same tap twice, and a failure two low ones falling.

use std::f32::consts::{PI, TAU};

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

/// How long a tap takes to its loudest, and until it is gone, in seconds.
const RISE: f32 = 0.008;
const TAP: f32 = 0.095;
/// What a tap is made of: how many times its pitch, how loud, and in how
/// many seconds that falls to a third. The high part, a wooden bar's, is
/// only there as it begins.
const PARTS: [(f32, f32, f32); 3] = [(1.0, 1.0, 0.030), (2.0, 0.12, 0.016), (4.0, 0.08, 0.008)];

impl Tone {
    pub const ALL: [Tone; 5] = [Tone::Listening, Tone::Stopped, Tone::Done, Tone::NeedsYes, Tone::Failed];

    /// Its taps: when each begins, in seconds, and its pitch. The one for
    /// listening is over within the 150 ms that a recording leaves out.
    fn taps(self) -> &'static [(f32, f32)] {
        match self {
            Tone::Listening => &[(0.0, 392.0), (0.045, 523.0)],
            Tone::Stopped => &[(0.0, 523.0), (0.045, 392.0)],
            Tone::Done => &[(0.0, 587.0)],
            Tone::NeedsYes => &[(0.0, 466.0), (0.095, 466.0)],
            Tone::Failed => &[(0.0, 294.0), (0.07, 233.0)],
        }
    }

    /// The tone's sound at `rate`, peaking at `peak`.
    pub fn sound(self, rate: u32, peak: f32) -> Vec<f32> {
        let rate = rate as f32;
        let mut out = Vec::new();
        for &(at, pitch) in self.taps() {
            let (from, len) = ((at * rate) as usize, (TAP * rate) as usize);
            out.resize(out.len().max(from + len), 0.0f32);
            for (i, sample) in out[from..from + len].iter_mut().enumerate() {
                let t = i as f32 / rate;
                // Smooth at both ends, so nothing clicks.
                let rise = if t < RISE { 0.5 - 0.5 * (PI * t / RISE).cos() } else { 1.0 };
                let end = (PI * t / TAP).cos() * 0.5 + 0.5;
                *sample += rise * end * PARTS.iter().map(|(times, loud, falls)| loud * (-t / falls).exp() * (TAU * pitch * times * t).sin()).sum::<f32>();
            }
        }
        let loudest = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        out.iter_mut().for_each(|s| *s *= peak / loudest);
        out
    }
}
