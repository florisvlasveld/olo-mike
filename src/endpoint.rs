//! Telling from the sound alone that the person has finished speaking, so a
//! command needs no key to end it. Four ways, fed the sound as it comes:
//!
//! - [`Way::Patient`]: as SAVA below, but it waits longer the more has been
//!   said ([`crate::patience`]).
//! - [`Way::Silence`]: Silero VAD hears speech, then a set time of silence.
//! - [`Way::SmartTurn`]: after a short silence, Smart Turn v3.2 hears the
//!   last 8 s and says whether that sounded finished; a longer silence ends
//!   it anyway.
//! - [`Way::Sava`]: SAVA says, every 40 ms, how likely it is that the turn
//!   is over; a longer silence ends it anyway.
//!
//! The models are found in `~/.local/share/mike/models`, then in Carbon's
//! `~/.local/share/carbon/models`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use transcribe_cpp::{Model, TurnOptions, TurnSession, TurnSessionOptions, VadSession, VadSessionOptions};

pub(crate) const RATE: usize = 16_000;
/// A frame is speech at this probability or above, silence below `QUIET`,
/// and between the two it keeps what it was (Silero's own rule).
pub(crate) const SPEECH: f32 = 0.5;
pub(crate) const QUIET: f32 = 0.35;
/// Threads for each model: enough for 40 ms of sound in well under 40 ms,
/// without taking every core from the speech model and the apps.
pub(crate) const THREADS: i32 = 2;
/// Smart Turn hears at most the last 8 seconds.
const SMART_TURN_HEARS: usize = 8 * RATE;
/// How likely SAVA must find it that the turn is over, for [`Way::Patient`].
const PATIENT: f32 = 0.5;

pub const VAD: &str = "silero-vad-v6.2-F32.gguf";
pub const SMART_TURN: &str = "smart-turn-v3.2-Q8_0.gguf";
pub const SAVA: &str = "sava-Q8_0.gguf";

/// How the end of a command is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Way {
    /// SAVA's turn probability at [`PATIENT`] or above after a silence that
    /// depends on how much was said, and a longer one ends it anyway.
    Patient,
    /// This many ms of silence after speech.
    Silence(u32),
    /// Smart Turn asked after `gap` ms of silence; `most` ms ends it anyway.
    SmartTurn { gap: u32, most: u32 },
    /// SAVA's turn probability at `at` or above, after any silence; `most`
    /// ms of silence ends it anyway.
    Sava { at: f32, most: u32 },
}

impl Way {
    /// `patient`, `silence:300`, `smart:160:1500`, `sava:0.9:1500`.
    pub fn parse(s: &str) -> Result<Way, String> {
        let parts: Vec<&str> = s.split(':').collect();
        let n = |i: usize| parts.get(i).and_then(|p| p.parse::<u32>().ok()).ok_or_else(|| format!("“{s}”: a number is missing"));
        match parts[0] {
            "patient" if parts.len() == 1 => Ok(Way::Patient),
            "silence" => Ok(Way::Silence(n(1)?)),
            "smart" => Ok(Way::SmartTurn { gap: n(1)?, most: n(2)? }),
            "sava" => Ok(Way::Sava { at: parts.get(1).and_then(|p| p.parse().ok()).ok_or_else(|| format!("“{s}”: a probability is missing"))?, most: n(2)? }),
            _ => Err(format!("“{s}”: patient, silence:MS, smart:GAP:MOST or sava:P:MOST")),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Way::Patient => "longer pauses for who says more".into(),
            Way::Silence(ms) => format!("silence {ms} ms"),
            Way::SmartTurn { gap, most } => format!("Smart Turn at {gap} ms, at most {most}"),
            Way::Sava { at, most } => format!("SAVA at {at}, at most {most} ms"),
        }
    }
}

/// Where a model file is: Mike's folder, then Carbon's.
pub fn find(file: &str) -> Option<PathBuf> {
    crate::ear::model_folders().iter().map(|folder| folder.join(file)).find(|p| p.is_file())
}

/// The models, loaded once.
pub struct Models {
    pub(crate) vad: Model,
    smart_turn: Option<Model>,
    sava: Option<Model>,
}

impl Models {
    /// Loads Silero VAD, and the turn models that are there.
    pub fn load() -> Result<Models, String> {
        transcribe_cpp::disable_logging();
        let load = |file: &str| find(file).map(|p| Model::load(&p).map_err(|e| format!("{}: {e}", p.display())));
        let vad = load(VAD).ok_or_else(|| format!("{VAD} is in neither model folder"))??;
        Ok(Models { vad, smart_turn: load(SMART_TURN).transpose()?, sava: load(SAVA).transpose()? })
    }
}

/// Hears one command as it comes and says when it has ended.
pub struct Ender {
    way: Way,
    vad: VadSession,
    turn: Option<TurnSession>,
    frame: usize,
    heard: Vec<f32>,
    /// Speech has been heard.
    speech: bool,
    /// Samples of speech in all.
    spoken: usize,
    /// How loud that was: the sum of its samples' squares.
    loud: f64,
    /// Samples of silence since the last speech.
    quiet: usize,
    /// This silence lasts at least so many ms ([`Ender::wait`]).
    least: u32,
    /// Smart Turn was asked in this silence.
    asked: bool,
    /// SAVA's last turn probability.
    turn_p: f32,
    /// Time spent in the models.
    pub compute: Duration,
}

impl Ender {
    pub fn new(models: &Models, way: Way) -> Result<Ender, String> {
        let vad = models.vad.vad_session_with(&VadSessionOptions { n_threads: THREADS }).map_err(|e| e.to_string())?;
        let turn_options = TurnSessionOptions { n_threads: THREADS };
        let frame = models.vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
        let turn = match way {
            Way::Silence(_) => None,
            Way::SmartTurn { .. } => Some(models.smart_turn.as_ref().ok_or(format!("{SMART_TURN} is in neither model folder"))?.turn_session_with(&turn_options).map_err(|e| e.to_string())?),
            Way::Patient | Way::Sava { .. } => Some(models.sava.as_ref().ok_or(format!("{SAVA} is in neither model folder"))?.turn_session_with(&turn_options).map_err(|e| e.to_string())?),
        };
        Ok(Ender { way, vad, turn, frame, heard: Vec::new(), speech: false, spoken: 0, loud: 0.0, quiet: 0, least: 0, asked: false, turn_p: 0.0, compute: Duration::ZERO })
    }

    /// Whether any speech has been heard.
    pub fn began(&self) -> bool {
        self.speech
    }

    /// How many samples of it were speech.
    pub fn spoken(&self) -> usize {
        self.spoken
    }

    /// The same in ms.
    fn spoken_ms(&self) -> u32 {
        (self.spoken * 1000 / RATE) as u32
    }

    /// How loud the speech in it was.
    pub fn level(&self) -> f32 {
        (self.loud / self.spoken.max(1) as f64).sqrt() as f32
    }

    /// The words so far can't be all: this silence gets longer before it
    /// ends the command.
    pub fn wait_for_the_rest(&mut self) {
        self.least = crate::patience::waits_for_the_rest(self.spoken_ms());
    }

    /// The person goes on: what comes until they speak again isn't the end.
    pub fn go_on(&mut self) {
        self.least = self.quiet_ms() + crate::patience::GOES_ON.as_millis() as u32;
    }

    fn quiet_ms(&self) -> u32 {
        (self.quiet * 1000 / RATE) as u32
    }

    /// All the sound it was fed.
    pub fn sound(&self) -> &[f32] {
        &self.heard
    }

    /// Takes the next sound (16 kHz mono); true once the command has ended.
    pub fn feed(&mut self, pcm: &[f32]) -> Result<bool, String> {
        let t = Instant::now();
        self.heard.extend_from_slice(pcm);
        for p in self.vad.stream_feed(pcm).map_err(|e| e.to_string())?.probs {
            if p >= SPEECH {
                (self.speech, self.quiet, self.asked, self.least) = (true, 0, false, 0);
                self.spoken += self.frame;
                // (The last sound fed stands for its frame.)
                self.loud += f64::from(crate::patience::loudness(pcm)).powi(2) * self.frame as f64;
            } else if p < QUIET && self.speech {
                self.quiet += self.frame;
            }
        }
        let quiet_ms = self.quiet_ms();
        let ended = match self.way {
            Way::Silence(ms) => self.speech && quiet_ms >= ms,
            Way::SmartTurn { gap, most } => {
                if !self.speech || quiet_ms < gap {
                    false
                } else if quiet_ms >= most {
                    true
                } else if !self.asked {
                    self.asked = true;
                    let from = self.heard.len().saturating_sub(SMART_TURN_HEARS);
                    let turn = self.turn.as_mut().expect("Smart Turn's session");
                    turn.run(&self.heard[from..], &TurnOptions::default()).map_err(|e| e.to_string())?.ended
                } else {
                    false
                }
            }
            Way::Patient | Way::Sava { .. } => {
                let turn = self.turn.as_mut().expect("SAVA's session");
                if let Some(p) = turn.stream_feed(pcm).map_err(|e| e.to_string())?.probs.last() {
                    self.turn_p = *p;
                }
                let (at, least, most) = match self.way {
                    Way::Sava { at, most } => (at, 0, most),
                    _ => {
                        let (least, most) = crate::patience::waits(self.spoken_ms());
                        (PATIENT, least, most)
                    }
                };
                let (least, most) = (least.max(self.least), most.max(self.least));
                self.speech && (quiet_ms >= most || (quiet_ms > 0 && quiet_ms >= least && self.turn_p >= at))
            }
        };
        self.compute += t.elapsed();
        Ok(ended)
    }
}

/// How one way did on one recording: where it ended (None: never), against
/// where the speech did.
pub struct Judged {
    pub ended_at: Option<usize>,
    pub speech_end: usize,
    /// The sound fed, in seconds.
    pub seconds: f64,
    pub compute: Duration,
}

impl Judged {
    /// Ms after the speech ended; negative is in the middle of it.
    pub fn late_ms(&self) -> Option<i64> {
        self.ended_at.map(|at| (at as i64 - self.speech_end as i64) * 1000 / RATE as i64)
    }
}

/// Feeds `pcm` to a new [`Ender`] 20 ms at a time, as a microphone would.
pub fn judge(models: &Models, way: Way, pcm: &[f32], speech_end: usize) -> Result<Judged, String> {
    let mut ender = Ender::new(models, way)?;
    let mut ended_at = None;
    let mut fed = 0;
    for chunk in pcm.chunks(RATE / 50) {
        fed += chunk.len();
        if ender.feed(chunk)? {
            ended_at = Some(fed);
            break;
        }
    }
    Ok(Judged { ended_at, speech_end, seconds: fed as f64 / RATE as f64, compute: ender.compute })
}
