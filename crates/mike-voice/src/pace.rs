//! Speech made faster or slower at the same pitch, as it streams through
//! (WSOLA: pieces of 15 ms are laid closer together or further apart, each
//! where it goes on best from the one before).

/// The length of a piece, and how far one is sought from where it should be,
/// in samples at 24 kHz: 15 ms, and 8 ms each way, so that a whole period of
/// a low voice (80 Hz) fits in it.
const PIECE: usize = 360;
const SEEK: usize = 200;

pub(crate) struct Pace {
    speed: f64,
    /// What came and may still be needed, from `gone` samples on.
    input: Vec<f32>,
    gone: usize,
    /// Pieces made, and where the last was taken from.
    made: usize,
    last: usize,
}

impl Pace {
    /// 1.2 is a fifth faster.
    pub fn new(speed: f32) -> Pace {
        Pace { speed: f64::from(speed).clamp(0.5, 2.0), input: Vec::new(), gone: 0, made: 0, last: 0 }
    }

    pub fn feed(&mut self, sound: &[f32]) -> Vec<f32> {
        if (self.speed - 1.0).abs() < 0.01 {
            return sound.to_vec();
        }
        self.input.extend_from_slice(sound);
        self.make(self.gone + self.input.len())
    }

    /// What is left at the end.
    pub fn end(&mut self) -> Vec<f32> {
        let len = self.gone + self.input.len();
        if self.input.is_empty() {
            return Vec::new();
        }
        self.input.resize(self.input.len() + 2 * SEEK + 3 * PIECE, 0.0);
        let mut out = self.make(len + 2 * SEEK + 3 * PIECE);
        let all = (len as f64 / self.speed) as usize;
        out.truncate((all + out.len()).saturating_sub(self.made * PIECE));
        self.input.clear();
        out
    }

    /// The pieces for which there is enough, with sound up to `len`.
    fn make(&mut self, len: usize) -> Vec<f32> {
        let mut out = Vec::new();
        loop {
            let ideal = (self.made as f64 * PIECE as f64 * self.speed) as usize;
            // How the last piece goes on, which the next is laid over.
            let on = self.last + PIECE;
            if ideal.max(on) + SEEK + PIECE > len {
                break;
            }
            let from = |at: usize| &self.input[at - self.gone..][..PIECE];
            let at = if self.made == 0 { 0 } else { (ideal.saturating_sub(SEEK).max(self.gone)..=ideal + SEEK).max_by(|a, b| alike(from(on), from(*a)).total_cmp(&alike(from(on), from(*b)))).unwrap_or(ideal) };
            if self.made == 0 {
                out.extend_from_slice(from(0));
            } else {
                out.extend(from(on).iter().zip(from(at)).enumerate().map(|(i, (old, new))| {
                    let part = (i as f32 + 0.5) / PIECE as f32;
                    old * (1.0 - part) + new * part
                }));
            }
            (self.made, self.last) = (self.made + 1, at);
            let next = (self.made as f64 * PIECE as f64 * self.speed) as usize;
            let needed = next.saturating_sub(SEEK).min(self.last + PIECE);
            if needed > self.gone + 4096 {
                self.input.drain(..needed - self.gone);
                self.gone = needed;
            }
        }
        out
    }
}

/// How much `b` is like `a`, whatever its loudness.
fn alike(a: &[f32], b: &[f32]) -> f32 {
    let (mut ab, mut bb) = (0.0, 1e-6);
    for (a, b) in a.iter().zip(b) {
        ab += a * b;
        bb += b * b;
    }
    ab / bb.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = super::super::elsewhere::RATE as f32;

    /// A voice of 120 Hz with overtones, in syllables.
    fn voice(seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE) as usize)
            .map(|i| {
                let t = i as f32 / RATE;
                let wave = |n: f32| (t * 120.0 * n * std::f32::consts::TAU).sin() / n;
                (wave(1.0) + wave(2.0) + wave(3.0)) * 0.3 * (0.6 + 0.4 * (t * 4.0 * std::f32::consts::TAU).sin())
            })
            .collect()
    }

    /// Its pitch: the shift at which it is most like itself.
    fn pitch(sound: &[f32]) -> f32 {
        let part = &sound[6000..10_000];
        let best = (120..400).max_by(|a, b| alike(&part[..3000], &part[*a..*a + 3000 - 400]).total_cmp(&alike(&part[..3000], &part[*b..*b + 3000 - 400]))).unwrap();
        RATE / best as f32
    }

    #[test]
    fn faster_and_slower_keep_the_pitch() {
        let sound = voice(3.0);
        let steepest = |s: &[f32]| s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        for speed in [0.5, 0.8, 1.0, 1.2, 1.5, 2.0] {
            for chunk in [97, 2400, 100_000] {
                let mut pace = Pace::new(speed);
                let mut out: Vec<f32> = sound.chunks(chunk).flat_map(|c| pace.feed(c)).collect();
                out.extend(pace.end());
                let wanted = sound.len() as f32 / speed;
                assert!((out.len() as f32 - wanted).abs() < 30.0, "{speed}, {chunk}: {} of {wanted}", out.len());
                assert!((pitch(&out) - 120.0).abs() < 2.0, "{speed}, {chunk}: {} Hz", pitch(&out));
                assert!(steepest(&out) < steepest(&sound) * 1.3, "{speed}, {chunk}: a click");
            }
        }
    }

    #[test]
    fn a_word_is_whole() {
        for n in [0, 1, 200, 3000] {
            let mut pace = Pace::new(1.2);
            let mut out = pace.feed(&voice(1.0)[..n]);
            out.extend(pace.end());
            assert!((out.len() as i64 - (n as f64 / 1.2) as i64).abs() < 5, "{n}: {}", out.len());
        }
    }
}
