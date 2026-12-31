//! Speech made elsewhere, by a service that reads a text aloud, and what is
//! done to it so that it fits beside the voice of this computer: the silence
//! round it goes, it is made as loud, and it goes at the person's pace.
//!
//! What asks the service is an [`Elsewhere`]; this crate knows no service.
//! When one gives no sound in time, or its sound breaks off, the voice of
//! this computer says the rest.

use std::sync::mpsc::Receiver;
use std::time::Duration;

/// Samples a second of a service's sound.
pub const RATE: u32 = 24_000;

/// How long its first sound may take. (Of the ones tried on 31 December 2026
/// the slowest answer took 1.5 s; docs/MEASURED.md.)
pub(crate) const FIRST: Duration = Duration::from_millis(2500);
/// How long the next may take once all that came has played.
pub(crate) const MORE: Duration = Duration::from_millis(1500);
/// What is gathered before it plays, so that it goes on without gaps.
pub(crate) const GATHER: usize = RATE as usize / 10;

/// A service that reads aloud.
pub trait Elsewhere: Send + Sync {
    /// The person begins to speak, so there may be something to say soon.
    fn soon(&self) {}

    /// Has `text`, in the language `lang` (“nl”), read aloud: what comes of
    /// it. None when the service isn't asked now. Dropping the receiver
    /// ends it.
    fn read(&self, text: &str, lang: &str) -> Option<Receiver<Piece>>;

    /// It took too long, and is no longer waited for.
    fn too_slow(&self);

    /// What the voice of this computer adds when it has spoken in the
    /// service's place; none when the person knows.
    fn excuse(&self, lang: &str) -> Option<String>;

    /// How loud its voice is before anything is known of it: the root mean
    /// square of its speech, of 1.
    fn loudness(&self) -> f32;
}

/// What comes of a text that is read aloud.
pub enum Piece {
    /// At [`RATE`], mono, in -1..1.
    Sound(Vec<f32>),
    End,
    /// There is no more, and it isn't the end.
    Failed,
}

/// How loud speech is that peaks at 1: what this computer's voices have on
/// average.
const LOUD: f32 = 0.2;
/// Under this a sample is silence.
const SILENT: f32 = 0.01;
const LEAD: usize = RATE as usize * 15 / 1000;
const TAIL: usize = RATE as usize * 50 / 1000;

/// Takes the silence from both ends of what streams through, and makes it as
/// loud as Mike speaks. One text has one gain, so that it doesn't swell; how
/// loud the voice turned out to be counts for the next.
pub(crate) struct Shape {
    gain: f32,
    volume: f32,
    begun: bool,
    /// Silence that is let through once there is sound after it.
    held: Vec<f32>,
    /// The sum of the squares of what isn't silent, and how many.
    heard: (f64, usize),
}

impl Shape {
    pub fn new(loudness: f32, volume: f32) -> Shape {
        Shape { gain: (LOUD * volume / loudness.max(0.001)).clamp(0.3, 4.0), volume, begun: false, held: Vec::new(), heard: (0.0, 0) }
    }

    pub fn feed(&mut self, sound: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(sound.len());
        for s in sound {
            if s.abs() < SILENT {
                self.held.push(*s);
                continue;
            }
            if !self.begun {
                self.begun = true;
                self.held.drain(..self.held.len().saturating_sub(LEAD));
            }
            out.append(&mut self.held);
            out.push(*s);
            self.heard = (self.heard.0 + f64::from(s * s), self.heard.1 + 1);
        }
        if !self.begun && self.held.len() > 2 * LEAD {
            self.held.drain(..self.held.len() - LEAD);
        }
        out.iter_mut().for_each(|s| *s = self.loud(*s));
        out
    }

    /// The little silence after the last sound.
    pub fn end(&mut self) -> Vec<f32> {
        self.held.truncate(if self.begun { TAIL } else { 0 });
        std::mem::take(&mut self.held).into_iter().map(|s| self.loud(s)).collect()
    }

    /// How loud the voice was, once there was half a second of it.
    pub fn loudness(&self) -> Option<f32> {
        (self.heard.1 > RATE as usize / 2).then(|| (self.heard.0 / self.heard.1 as f64).sqrt() as f32)
    }

    /// `s` with the gain, its highest peaks rounded off below `volume`.
    fn loud(&self, s: f32) -> f32 {
        let (s, knee) = (s * self.gain, self.volume * 0.7);
        let (over, room) = (s.abs() - knee, self.volume - knee);
        if over <= 0.0 { s } else { (knee + room * (over / room).tanh()).copysign(s) }
    }
}

/// Where of `text` to go on when its sound broke off after `seconds` at the
/// voice's own pace: at the start of the sentence it was in, or of one
/// before it. Something said twice is better than something left out.
pub(crate) fn rest(text: &str, seconds: f32) -> &str {
    // (Voices say 13 to 17 characters a second.)
    let said = (seconds * 12.0) as usize;
    let mut from = 0;
    let mut ended = false;
    for (n, (i, c)) in text.char_indices().enumerate() {
        if n > said {
            break;
        }
        if ended && !c.is_whitespace() {
            (from, ended) = (i, false);
        }
        let next = text[i + c.len_utf8()..].chars().next();
        ended |= matches!(c, '\n' | '。' | '！' | '？') || matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace);
    }
    &text[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ms` of a tone as loud as `peak`.
    fn tone(ms: usize, peak: f32) -> Vec<f32> {
        (0..RATE as usize * ms / 1000).map(|i| (i as f32 * 200.0 * std::f32::consts::TAU / RATE as f32).sin() * peak).collect()
    }

    fn ms(samples: usize) -> usize {
        samples * 1000 / RATE as usize
    }

    #[test]
    fn silence_goes_from_the_ends_and_stays_between() {
        let sound = [vec![0.0; 7200], tone(300, 0.5), vec![0.001; 4800], tone(300, 0.5), vec![0.0; 9600]].concat();
        let mut shape = Shape::new(0.35, 0.9);
        let mut out: Vec<f32> = sound.chunks(500).flat_map(|c| shape.feed(c)).collect();
        out.extend(shape.end());
        assert!((860..=870).contains(&ms(out.len())), "{} ms", ms(out.len()));
        assert!(out[..LEAD - 10].iter().all(|s| s.abs() < 0.02) && out[LEAD + 30].abs() > 0.1);
        // Nothing but silence is nothing.
        let mut shape = Shape::new(0.35, 0.9);
        assert!(shape.feed(&vec![0.0; 50_000]).is_empty() && shape.held.len() <= 2 * LEAD && shape.end().is_empty());
        assert_eq!(shape.loudness(), None);
    }

    /// A soft voice and a loud one come out alike, and none too loud.
    #[test]
    fn every_voice_is_as_loud() {
        let speech = |peak: f32| (0..20).flat_map(|i| [tone(40, peak * if i % 5 == 0 { 1.0 } else { 0.4 }), vec![0.0; 240]].concat()).collect::<Vec<_>>();
        let loud = |sound: &[f32]| (sound.iter().filter(|s| s.abs() > 0.02).map(|s| f64::from(s * s)).sum::<f64>() / sound.iter().filter(|s| s.abs() > 0.02).count() as f64).sqrt();
        let through = |peak: f32| {
            let mut first = Shape::new(0.1, 0.9);
            first.feed(&speech(peak));
            let mut shape = Shape::new(first.loudness().unwrap(), 0.9);
            shape.feed(&speech(peak))
        };
        let (soft, hard) = (through(0.3), through(1.0));
        assert!((loud(&soft) / loud(&hard) - 1.0).abs() < 0.1, "{} {}", loud(&soft), loud(&hard));
        assert!(soft.iter().chain(&hard).all(|s| s.abs() <= 0.9));
    }

    #[test]
    fn it_goes_on_at_the_sentence_that_broke_off() {
        let text = "The folder is open. The newest one is from Kestrel, for 1.249 euros. Shall I open it?";
        assert_eq!(rest(text, 0.0), text);
        assert_eq!(rest(text, 1.0), text);
        assert!(rest(text, 2.5).starts_with("The newest one"));
        assert!(rest(text, 5.0).starts_with("The newest one"));
        assert_eq!(rest(text, 9.0), "Shall I open it?");
        assert_eq!(rest("好的。明白了。", 1.0), "明白了。");
        assert_eq!(rest("One line\nand another", 1.0), "and another");
    }
}
