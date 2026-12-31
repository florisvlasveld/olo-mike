//! Mike's voice: speech made on this computer, in the languages of [`Lang`],
//! and short tones, played through PipeWire and stopped at once when the
//! person speaks. See docs/DESIGN.md, "Telling the person", and README.md
//! for the voices, how they were chosen, and what they cost.
//!
//! - [`Voice`] is loaded once and kept: the voices' models, a thread that
//!   makes speech, and a PipeWire stream that is inactive while nothing
//!   plays.
//! - [`Voice::say`] returns at once with a [`Speaking`]: the first sentence
//!   plays while the next is made, and [`Speaking::stop`] silences it within
//!   a buffer (10 ms) and a 3 ms fade.
//! - [`Voice::tone`] plays one of the [`Tone`]s over whatever plays.
//! - [`Speech`] makes the sound without playing it, for files and tests.
//! - An [`Elsewhere`] reads aloud in place of these voices, as a service on
//!   the internet does; they take over when it can't ([`Voice::load_with`]).
//!
//! The speech is Piper's (VITS voices, run with ONNX Runtime), from phonemes
//! that espeak-ng makes; [`fetch`] gets the voices once.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock, Weak, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;

mod elsewhere;
mod espeak;
mod fetch;
mod pace;
mod piper;
mod player;
mod tone;

pub use elsewhere::{Elsewhere, Piece, RATE as ELSEWHERE_RATE};
pub use fetch::{KNOWN, Known, Who, clear_parts, default_voice, fetch, folder, here, known};
pub use tone::Tone;

use piper::Piper;
use player::{Job, Player};

/// A language Mike speaks. (Not Chinese, Japanese or Korean: Piper's voices
/// for the first two take sounds that espeak-ng doesn't make, and the one
/// for the last may not be used for just anything; README.md.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Nl,
    De,
    Fr,
    Es,
    It,
    Pt,
}

impl Lang {
    pub const ALL: &[Lang] = &[Lang::En, Lang::Nl, Lang::De, Lang::Fr, Lang::Es, Lang::It, Lang::Pt];

    /// "en" or "nl", as speech to text names them.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Nl => "nl",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Es => "es",
            Lang::It => "it",
            Lang::Pt => "pt",
        }
    }

    /// The language a code such as "nl" or "en-GB" names.
    pub fn from_code(code: &str) -> Option<Lang> {
        let code = code.get(..2)?.to_ascii_lowercase();
        Lang::ALL.iter().copied().find(|l| l.code() == code)
    }
}

impl From<Lang> for &'static str {
    fn from(lang: Lang) -> &'static str {
        lang.code()
    }
}

/// How [`Voice::load`] and [`Speech::load`] set up.
#[derive(Clone, Debug)]
pub struct Options {
    /// Where the voices are: `~/.local/share/mike/voices`, or `MIKE_VOICES`.
    pub folder: PathBuf,
    /// The voice for each language, by name ([`KNOWN`]); a language left out
    /// isn't loaded.
    pub voices: Vec<(Lang, String)>,
    /// The PipeWire node to play into, by name. `None` plays on the default
    /// output; with a name, Mike plays nowhere else, and waits for it while
    /// it isn't there.
    pub target: Option<String>,
    /// Threads that make speech: 4 made it fastest for the CPU they take.
    pub threads: usize,
    /// How loud speech peaks, 0 to 1. Tones peak at a twelfth of it.
    pub volume: f32,
    /// How fast it speaks: 1 is the voice's normal pace ([`Known::pace`]),
    /// 1.2 a fifth faster.
    pub speed: f32,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            folder: fetch::folder(),
            voices: vec![(Lang::En, default_voice(Lang::En).to_owned()), (Lang::Nl, default_voice(Lang::Nl).to_owned())],
            target: None,
            threads: 4,
            volume: 0.9,
            speed: 1.0,
        }
    }
}

/// Silence kept before a sentence and after it, and the pause between two.
const LEAD_SECONDS: f32 = 0.015;
const TAIL_SECONDS: f32 = 0.05;
const PAUSE_SECONDS: f32 = 0.25;

/// The samples in the pause between two sentences: shorter for faster speech.
fn pause(rate: u32, speed: f32) -> usize {
    (PAUSE_SECONDS / speed.clamp(0.5, 2.0) * rate as f32) as usize
}

/// The voices' models, loaded: text in, sound out, nothing played.
pub struct Speech {
    voices: Vec<(Lang, Piper)>,
    rate: u32,
    volume: f32,
    speed: f32,
}

impl Speech {
    /// Loads the voices `options` names, from `options.folder`.
    pub fn load(options: &Options) -> Result<Speech, String> {
        let mut voices = Vec::new();
        for (lang, name) in &options.voices {
            let path = match known(name) {
                Some(k) if k.present(&options.folder) => k.model(&options.folder),
                Some(_) => return Err(format!("the voice {name} isn't in {}: fetch it first (mike_voice::fetch)", options.folder.display())),
                None => options.folder.join(format!("{name}.onnx")),
            };
            let mut voice = Piper::load(&path, options.threads)?;
            voice.set_speed(options.speed * known(name).map_or(1.0, |k| k.pace));
            voices.push((*lang, voice));
        }
        let rate = voices.first().map_or(22_050, |(_, v)| v.rate);
        if let Some((_, other)) = voices.iter().find(|(_, v)| v.rate != rate) {
            return Err(format!("the voices have different rates ({rate} and {} Hz)", other.rate));
        }
        let mut speech = Speech { voices, rate, volume: options.volume.clamp(0.0, 1.0), speed: options.speed };
        // The first run sets up the model's buffers: now, not on the first answer.
        for lang in speech.langs() {
            speech.make("Hello.", lang)?;
        }
        Ok(speech)
    }

    /// Samples a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The languages it has a voice for.
    pub fn langs(&self) -> Vec<Lang> {
        self.voices.iter().map(|(l, _)| *l).collect()
    }

    fn voice(&mut self, lang: Lang) -> Result<&mut Piper, String> {
        self.voices.iter_mut().find(|(l, _)| *l == lang).map(|(_, v)| v).ok_or_else(|| format!("no voice loaded for {}", lang.code()))
    }

    /// The sentences of `text`, as the voice's phonemes.
    fn sentences(&mut self, text: &str, lang: Lang) -> Result<Vec<String>, String> {
        self.voice(lang)?.phonemes(text)
    }

    /// One sentence's sound: without the silence the voice puts around it,
    /// and as loud as `volume`.
    fn sentence(&mut self, phonemes: &str, lang: Lang) -> Result<Vec<f32>, String> {
        let volume = self.volume;
        let rate = self.rate as f32;
        let voice = self.voice(lang)?;
        let ids = voice.ids(phonemes);
        let sound = voice.speak(&ids)?;
        Ok(level(trim(&sound, (LEAD_SECONDS * rate) as usize, (TAIL_SECONDS * rate) as usize), volume))
    }

    /// One sentence's sound at `rate`.
    fn sentence_at(&mut self, phonemes: &str, lang: Lang, rate: u32) -> Result<Vec<f32>, String> {
        let sound = self.sentence(phonemes, lang)?;
        resample(&sound, self.rate, rate)
    }

    /// All of `text`'s sound, sentence after sentence, at [`Speech::rate`].
    pub fn make(&mut self, text: &str, lang: Lang) -> Result<Vec<f32>, String> {
        let pause = vec![0.0; pause(self.rate, self.speed)];
        let mut out = Vec::new();
        for (i, s) in self.sentences(text, lang)?.iter().enumerate() {
            if i > 0 {
                out.extend_from_slice(&pause);
            }
            out.extend(self.sentence(s, lang)?);
        }
        Ok(out)
    }
}

/// `sound` without its silence, but for `lead` samples before the first
/// sound and `tail` after the last. Silence is under a hundredth of the
/// loudest sample (-40 dB).
fn trim(sound: &[f32], lead: usize, tail: usize) -> Vec<f32> {
    let peak = sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let loud = |s: &f32| s.abs() > peak * 0.01;
    let (Some(first), Some(last)) = (sound.iter().position(loud), sound.iter().rposition(loud)) else { return Vec::new() };
    sound[first.saturating_sub(lead)..(last + 1 + tail).min(sound.len())].to_vec()
}

/// `sound` scaled to peak at `volume`.
fn level(mut sound: Vec<f32>, volume: f32) -> Vec<f32> {
    let peak = sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 1e-4 {
        let gain = volume / peak;
        sound.iter_mut().for_each(|s| *s *= gain);
    }
    sound
}

/// `sound` at `from` samples a second, at `to`.
pub fn resample(sound: &[f32], from: u32, to: u32) -> Result<Vec<f32>, String> {
    use rubato::{FftFixedInOut, Resampler};
    if from == to || sound.is_empty() {
        return Ok(sound.to_vec());
    }
    let mut r = FftFixedInOut::<f32>::new(from as usize, to as usize, 1024, 1).map_err(|e| e.to_string())?;
    let delay = r.output_delay();
    let mut out = Vec::with_capacity(sound.len() * to as usize / from as usize + 2048);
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
    let wanted = (sound.len() as u64 * u64::from(to) / u64::from(from)) as usize;
    Ok(out.into_iter().skip(delay).take(wanted).collect())
}

/// Something to say: what, and in which language (“nl”).
type Said = (Arc<Job>, String, String);

/// Mike's voice, loaded once and kept: [`Voice::say`] and [`Voice::tone`].
/// Idle, it costs nothing: its threads wait and its PipeWire stream is
/// inactive. It can be shared between threads.
pub struct Voice {
    player: Arc<Player>,
    jobs: Option<mpsc::Sender<Said>>,
    worker: Option<JoinHandle<()>>,
    langs: Vec<Lang>,
    elsewhere: Option<Arc<dyn Elsewhere>>,
    rate: u32,
    tone_peak: f32,
}

impl Voice {
    /// Loads the voices and opens playback. Loading takes about a second
    /// for each voice.
    pub fn load(options: &Options) -> Result<Voice, String> {
        Voice::load_with(options, None)
    }

    /// The same, with `elsewhere` to speak for as long as it can. What is
    /// loaded says the rest.
    pub fn load_with(options: &Options, elsewhere: Option<Arc<dyn Elsewhere>>) -> Result<Voice, String> {
        let speech = Speech::load(options)?;
        let rate = if elsewhere.is_some() { elsewhere::RATE } else { speech.rate };
        let player = Arc::new(Player::open(rate, options.target.as_deref())?);
        let (jobs, todo) = mpsc::channel::<Said>();
        let (langs, tone_peak) = (speech.langs(), speech.volume / 12.0);
        let mut speaker = Speaker { speech, rate, loudness: elsewhere.as_ref().map_or(0.0, |e| e.loudness()), elsewhere: elsewhere.clone() };
        let worker = std::thread::Builder::new()
            .name("mike-voice".into())
            .spawn({
                let player = player.clone();
                move || {
                    for (job, text, lang) in todo {
                        let how = speaker.say(&player, &job, &text, &lang);
                        player.end(&job, how);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Voice { player, jobs: Some(jobs), worker: Some(worker), langs, elsewhere, rate, tone_peak })
    }

    /// Says `text`, in the language `lang` (“nl”), after whatever is being
    /// said. Returns at once.
    pub fn say<'a>(&self, text: &str, lang: impl Into<&'a str>) -> Speaking {
        let lang = lang.into();
        let job = Job::new();
        let speaking = Speaking { job: job.clone(), player: Arc::downgrade(&self.player) };
        if !self.speaks(lang) {
            job.finish(Err(no_voice(lang)));
            return speaking;
        }
        self.player.begin(&job);
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send((job, text.to_owned(), lang.to_owned()));
        }
        speaking
    }

    /// The person begins to speak: a voice made elsewhere gets ready.
    pub fn soon(&self) {
        if let Some(e) = &self.elsewhere {
            e.soon();
        }
    }

    /// Plays `tone` now, over any speech; false when it can't be heard, its
    /// output not being connected.
    pub fn tone(&self, tone: Tone) -> bool {
        self.player.tone(tone.sound(self.rate, self.tone_peak))
    }

    /// Stops all speech, said and still to say, as when the person speaks.
    /// Tones play on.
    pub fn quiet(&self) {
        self.player.stop(None);
    }

    /// Whether the PipeWire stream is awake: something plays, or is about to.
    pub fn is_playing(&self) -> bool {
        self.player.active()
    }

    /// Whether it speaks `lang`. (A service speaks them all.)
    pub fn speaks(&self, lang: &str) -> bool {
        self.elsewhere.is_some() || Lang::from_code(lang).is_some_and(|l| self.langs.contains(&l))
    }
}

fn no_voice(lang: &str) -> String {
    format!("no voice loaded for {lang}")
}

const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Voice>();
    shared::<Speaking>();
};

impl Drop for Voice {
    fn drop(&mut self) {
        self.player.stop(None);
        self.jobs = None;
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

/// Makes what is to be said, on the voice's own thread.
struct Speaker {
    speech: Speech,
    /// The player's samples a second.
    rate: u32,
    elsewhere: Option<Arc<dyn Elsewhere>>,
    /// How loud the voice made elsewhere is, as last heard.
    loudness: f32,
}

impl Speaker {
    fn say(&mut self, player: &Player, job: &Arc<Job>, text: &str, lang: &str) -> Result<(), String> {
        if job.ended().is_some() {
            // Stopped before its turn, or playback is broken.
            return Ok(());
        }
        let Some(elsewhere) = self.elsewhere.clone() else { return self.here(player, job, text, lang, false) };
        let rest = match elsewhere.read(text, lang) {
            None => text,
            Some(pieces) => match self.play(&*elsewhere, &pieces, player, job) {
                Ok(()) => return Ok(()),
                Err(seconds) => elsewhere::rest(text, seconds),
            },
        };
        self.here(player, job, rest, lang, false)?;
        // (Not for somebody who stopped it: it would count as told.)
        match elsewhere.excuse(lang).filter(|_| job.ended().is_none()) {
            Some(excuse) => self.here(player, job, &excuse, lang, true),
            None => Ok(()),
        }
    }

    /// Makes the sentences of `text` one after another with a voice of this
    /// computer, and hands each to the player as soon as it is made, so the
    /// first plays while the next is made. `more`: it comes after others.
    fn here(&mut self, player: &Player, job: &Arc<Job>, text: &str, lang: &str, more: bool) -> Result<(), String> {
        let lang = Lang::from_code(lang).filter(|l| self.speech.langs().contains(l)).ok_or_else(|| no_voice(lang))?;
        let sentences = self.speech.sentences(text, lang)?;
        let pause = vec![0.0; pause(self.rate, self.speech.speed)];
        for (i, s) in sentences.iter().enumerate() {
            if job.stopped.load(Ordering::Acquire) {
                break;
            }
            let sound = self.speech.sentence_at(s, lang, self.rate)?;
            if i > 0 || more {
                player.push(job, pause.clone());
            }
            player.push(job, sound);
        }
        Ok(())
    }

    /// Plays what comes from elsewhere until its end, or until `job` is
    /// stopped. When it breaks off or takes too long: how many seconds of
    /// it, at its own pace, will have been heard.
    fn play(&mut self, from: &dyn Elsewhere, pieces: &mpsc::Receiver<Piece>, player: &Player, job: &Arc<Job>) -> Result<(), f32> {
        let mut shape = elsewhere::Shape::new(self.loudness, self.speech.volume);
        let mut pace = pace::Pace::new(self.speech.speed);
        let (mut ready, mut given, mut began) = (Vec::new(), 0, None::<Instant>);
        let mut until = Instant::now() + elsewhere::FIRST;
        let how = loop {
            if job.ended().is_some() {
                return Ok(());
            }
            match pieces.recv_timeout(Duration::from_millis(20)) {
                Ok(Piece::Sound(sound)) => ready.extend(pace.feed(&shape.feed(&sound))),
                Ok(Piece::End) => {
                    ready.extend(pace.feed(&shape.end()));
                    ready.extend(pace.end());
                    break Ok(());
                }
                Ok(Piece::Failed) | Err(mpsc::RecvTimeoutError::Disconnected) => break Err(()),
                Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < until => continue,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    from.too_slow();
                    break Err(());
                }
            }
            if given > 0 || ready.len() >= elsewhere::GATHER {
                given += ready.len();
                player.push(job, std::mem::take(&mut ready));
                until = *began.get_or_insert_with(Instant::now) + Duration::from_secs_f64(given as f64 / f64::from(self.rate)) + elsewhere::MORE;
            }
        };
        given += ready.len();
        if !ready.is_empty() {
            player.push(job, ready);
        }
        self.loudness = shape.loudness().unwrap_or(self.loudness);
        how.map_err(|()| given as f32 / self.rate as f32 * self.speech.speed)
    }
}

/// Something being said: stop it, or ask whether it has finished.
#[derive(Clone)]
pub struct Speaking {
    job: Arc<Job>,
    player: Weak<Player>,
}

impl Speaking {
    /// Silences it within the next buffer, 10 ms, with a 3 ms fade, and
    /// drops what was still to be made.
    pub fn stop(&self) {
        match self.player.upgrade() {
            Some(player) => player.stop(Some(&self.job)),
            None => self.job.stop(),
        }
    }

    /// Whether it has played to its end, was stopped, or failed.
    pub fn is_done(&self) -> bool {
        self.job.ended().is_some()
    }

    /// Whether it was stopped before its end.
    pub fn was_stopped(&self) -> bool {
        self.job.stopped.load(Ordering::Acquire)
    }

    /// Waits until it is done; why it failed, if it did.
    pub fn wait(&self) -> Result<(), String> {
        self.job.wait(None);
        self.job.ended().unwrap_or(Ok(()))
    }

    /// Waits up to `within`; whether it is done.
    pub fn wait_for(&self, within: Duration) -> bool {
        self.job.wait(Some(within))
    }

    /// Why it failed, if it did.
    pub fn error(&self) -> Option<String> {
        self.job.ended().and_then(Result::err)
    }
}

/// ONNX Runtime's environment, made once for the process.
fn environment() -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("mike-voice").with_telemetry(false).build().map_err(|e| e.to_string())).as_ref().map_err(Clone::clone)
}

/// A model loaded to run on `threads` threads. They sleep between
/// sentences rather than wait busily, so a quiet Mike costs nothing.
pub(crate) fn session(path: &std::path::Path, threads: usize) -> Result<Session, String> {
    let e = |e: ort::Error<_>| e.to_string();
    Session::builder(environment()?)
        .map_err(|e| e.to_string())?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(e)?
        .with_intra_threads(threads)
        .map_err(e)?
        .with_inter_threads(1)
        .map_err(e)?
        .with_intra_op_spinning(false)
        .map_err(e)?
        .with_inter_op_spinning(false)
        .map_err(e)?
        .commit_from_file(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}
