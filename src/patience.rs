//! Patience with someone who talks longer: how long Mike waits before it
//! takes a command for finished, and what it does when the person goes on
//! after that. See docs/MEASURED.md, "Patience".
//!
//! - [`waits`]: the more someone has said, the longer a pause may last. A
//!   short command stays quick.
//! - [`crate::tongue::leaves_open`]: “Open the” can't be all, whatever the
//!   end-of-turn model makes of its sound, so Mike waits for the rest.
//! - [`Gate`] and [`Resumes`]: while Mike works out what to do, the
//!   microphone stays open a little. Who goes on before Mike has done
//!   anything is heard, and the command begins again with all of it.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use transcribe_cpp::{VadSession, VadSessionOptions};

use crate::endpoint::{Models, QUIET, RATE, SPEECH, THREADS};

/// How long after a command's end the person may still go on with it.
pub const GOES_ON: Duration = Duration::from_secs(4);

/// The longest a command may be.
pub const LONGEST: Duration = Duration::from_secs(120);

/// After so many ms of speech: the ms of silence before the end-of-turn
/// model may end a command, and after how many it ends without the model.
pub fn waits(spoken: u32) -> (u32, u32) {
    match spoken {
        ..1500 => (0, 1200),
        1500..3000 => (500, 1500),
        _ => (900, 2000),
    }
}

/// How long a silence after words that can't be all lasts at least.
pub fn waits_for_the_rest(spoken: u32) -> u32 {
    waits(spoken).1.max(1500)
}

/// Whether Mike has begun to do what it was told, or the person went on
/// before that. Only the first of the two counts.
pub struct Gate<'a> {
    now: Mutex<Now>,
    came: Condvar,
    /// Done once it is no longer open, whoever shut it: a microphone that
    /// was open for this alone is shut.
    shut: Box<dyn Fn() + Sync + 'a>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Now {
    Open,
    /// Mike does something, or it has been too long.
    Shut,
    GoesOn,
}

impl<'a> Gate<'a> {
    pub fn new(shut: impl Fn() + Sync + 'a) -> Gate<'a> {
        Gate { now: Mutex::new(Now::Open), came: Condvar::new(), shut: Box::new(shut) }
    }

    /// One that nobody can go through: what was typed, or ended with the
    /// key, is all there is.
    pub fn closed() -> Gate<'static> {
        Gate { now: Mutex::new(Now::Shut), came: Condvar::new(), shut: Box::new(|| {}) }
    }

    /// Before anything is done that the person could notice: false when they
    /// went on first, and then nothing may be done.
    pub fn begins(&self) -> bool {
        self.turn(Now::Shut) != Now::GoesOn
    }

    /// The person goes on; false when Mike had begun already.
    pub fn goes_on(&self) -> bool {
        self.turn(Now::GoesOn) == Now::GoesOn
    }

    /// Whether the person went on.
    pub fn went_on(&self) -> bool {
        *self.now.lock().unwrap() == Now::GoesOn
    }

    /// Waits at most `within` for it to be shut; whether it is still open.
    pub fn stays_open(&self, within: Duration) -> bool {
        let now = self.now.lock().unwrap();
        *self.came.wait_timeout_while(now, within, |n| *n == Now::Open).unwrap().0 == Now::Open
    }

    fn turn(&self, to: Now) -> Now {
        let mut now = self.now.lock().unwrap();
        if *now == Now::Open {
            *now = to;
            // (A recording that is to go on isn't ended.)
            if to == Now::Shut {
                (self.shut)();
            }
            self.came.notify_all();
        }
        *now
    }
}

/// Tells someone who goes on from a cough, a click, and a voice further away.
pub struct Resumes {
    /// How loud the command was.
    level: f32,
    /// Samples of speech as loud as that, one after another.
    speech: usize,
}

impl Resumes {
    /// So much speech is a word.
    const WORD: usize = RATE * 16 / 100;
    /// Speech under a third of the command's loudness (10 dB) is someone
    /// else's.
    const NEAR: f32 = 0.316;

    pub fn after(level: f32) -> Resumes {
        Resumes { level, speech: 0 }
    }

    /// Takes the next sound and how likely it is speech; true once the
    /// person goes on.
    pub fn hears(&mut self, sound: &[f32], p: f32) -> bool {
        if p >= SPEECH && loudness(sound) >= self.level * Self::NEAR {
            self.speech += sound.len();
        } else if p < QUIET {
            self.speech = 0;
        }
        self.speech >= Self::WORD
    }
}

/// Listens whether the person goes on after a command.
pub struct Watch {
    vad: VadSession,
    frame: usize,
    /// Less than a frame, for the next time.
    left: Vec<f32>,
    /// Samples that aren't listened to: a tone of Mike's own is in them.
    deaf: usize,
    resumes: Resumes,
}

impl Watch {
    /// `level` is how loud the command was.
    pub fn new(models: &Models, level: f32) -> Result<Watch, String> {
        let vad = models.vad.vad_session_with(&VadSessionOptions { n_threads: THREADS }).map_err(|e| e.to_string())?;
        let frame = models.vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
        Ok(Watch { vad, frame, left: Vec::new(), deaf: 0, resumes: Resumes::after(level) })
    }

    /// Leaves out the next of it, which has a tone that Mike plays now.
    pub fn without_tone(&mut self) {
        self.deaf = RATE * 18 / 100;
    }

    /// Takes the sound that came since; true once the person goes on.
    pub fn hears(&mut self, sound: &[f32]) -> Result<bool, String> {
        let out = self.deaf.min(sound.len());
        self.deaf -= out;
        self.left.extend_from_slice(&sound[out..]);
        while self.left.len() >= self.frame {
            let next: Vec<f32> = self.left.drain(..self.frame).collect();
            for p in self.vad.stream_feed(&next).map_err(|e| e.to_string())?.probs {
                if self.resumes.hears(&next, p) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Listens until Mike begins, the person goes on, or it has been too
    /// long; true when they went on first. `next` gives the sound that came
    /// since it was last asked.
    pub fn along(mut self, gate: &Gate, mut next: impl FnMut() -> Vec<f32>) -> bool {
        let began = Instant::now();
        while began.elapsed() < GOES_ON && gate.stays_open(Duration::from_millis(30)) {
            if self.hears(&next()).unwrap_or(false) {
                return gate.goes_on();
            }
        }
        !gate.begins()
    }
}

/// The root mean square of `sound`.
pub fn loudness(sound: &[f32]) -> f32 {
    (sound.iter().map(|s| s * s).sum::<f32>() / sound.len().max(1) as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn who_says_more_gets_more_time() {
        assert_eq!(waits(800).0, 0, "a short command ends as soon as it sounds finished");
        let all: Vec<_> = [800, 2000, 4000, 60_000].map(waits).into();
        assert!(all.is_sorted() && all.iter().all(|(least, most)| least < most));
        assert!([800, 2000, 4000].iter().all(|s| waits_for_the_rest(*s) >= waits(*s).1));
    }

    #[test]
    fn only_the_first_through_the_gate_counts() {
        let shut = AtomicUsize::new(0);
        let gate = || Gate::new(|| _ = shut.fetch_add(1, Ordering::Relaxed));
        let mike = gate();
        assert!(mike.stays_open(Duration::ZERO));
        assert!(mike.begins() && !mike.goes_on() && mike.begins() && !mike.went_on());
        assert!(!mike.stays_open(Duration::from_secs(60)));
        assert_eq!(shut.load(Ordering::Relaxed), 1, "the microphone is shut once");
        let person = gate();
        assert!(person.goes_on() && !person.begins() && person.went_on());
        assert_eq!(shut.load(Ordering::Relaxed), 1, "and stays open for who goes on");
        assert!(!Gate::closed().goes_on() && Gate::closed().begins());
    }

    #[test]
    fn a_cough_or_a_voice_far_off_is_not_the_person_going_on() {
        let frame = |loud: f32| vec![loud; 512];
        let hears = |frames: &[(f32, f32)]| {
            let mut r = Resumes::after(0.1);
            frames.iter().any(|(loud, p)| r.hears(&frame(*loud), *p))
        };
        assert!(hears(&[(0.08, 0.9); 6]));
        assert!(!hears(&[(0.08, 0.9); 4]), "too short for a word");
        assert!(!hears(&[(0.08, 0.9), (0.08, 0.9), (0.0, 0.1)].repeat(4)), "clicks");
        assert!(!hears(&[(0.02, 0.9); 40]), "a voice far off");
        assert!(!hears(&[(0.1, 0.2); 40]), "noise");
    }
}
