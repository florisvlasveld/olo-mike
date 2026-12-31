//! Mike's voice as a person meets it: heard back as the words it was given,
//! starting soon after `say`, silent soon after `stop`, asleep when done,
//! silent when its output is missing, and tones that are short, quiet and
//! told apart.
//!
//! Nothing here reaches anyone's ears. Playback goes into a sink of the
//! test's own, a PipeWire stream in this process that WirePlumber sees as
//! an output; Mike's voice is told to play into it alone
//! (`node.dont-fallback`), so a missing sink means no sound, never the
//! speakers. Nothing records from a microphone.
//!
//! They need the default voices in ~/.local/share/mike/voices (the say
//! example's `--fetch` and `--lang nl --fetch`) and Mike's speech to text
//! model (README.md at the top of Mike). Timings are for release builds.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

use mike_voice::{ELSEWHERE_RATE, Elsewhere, Lang, Options, Piece, Speech, Tone, Voice};

mod common;
use common::sink::{SINK_RATE, Sink};

/// The tests take turns: each measures time, and the others would take its CPU.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

fn options(langs: &[Lang]) -> Options {
    let mut options = Options::default();
    options.voices.retain(|(l, _)| langs.contains(l));
    options
}

#[test]
fn english_is_heard_back_as_said() {
    let _turn = one_at_a_time();
    heard_back(
        Lang::En,
        &[
            "Mailroom isn't open, so I can't send it yet.",
            "I found a quote by Ursula Le Guin about patience, from her book The Left Hand of Darkness.",
            "The download has finished. Should I open it?",
            "Do you want me to move these three files to the Trash?",
        ],
    );
}

#[test]
fn dutch_is_heard_back_as_said() {
    let _turn = one_at_a_time();
    heard_back(
        Lang::Nl,
        &[
            "Het bestand is opgeslagen. Zal ik het openen?",
            "Mailroom is niet open, dus ik kan het nog niet versturen.",
            "Je vergadering met Anna begint zo.",
            "Wil je dat ik deze drie bestanden naar de prullenbak verplaats?",
        ],
    );
}

/// Makes each sentence and writes down what Mike's own speech to text hears,
/// letter by letter. The voices make a sentence a little differently each
/// time, and now and then a name comes out unclear ("Melvin" for "Mailroom")
/// or the speech to text spells it its own way ("Ursula Legin"), so a
/// sentence heard wrong is made again, up to three times, and the best
/// counts. A wrong language, wrong phonemes or a wrong rate garble every try.
fn heard_back(lang: Lang, sentences: &[&str]) {
    let mut speech = Speech::load(&options(&[lang])).expect("the voice loads");
    let mut ear = Ear::load();
    let (mut wrong, mut all) = (0, 0);
    for said in sentences {
        let mut best: Option<(usize, String)> = None;
        for _ in 0..3 {
            let sound = speech.make(said, lang).expect("speech is made");
            let heard = ear.hear(&sound, speech.rate(), lang);
            let errors = letter_errors(said, &heard);
            if best.as_ref().is_none_or(|(e, _)| errors < *e) {
                best = Some((errors, heard));
            }
            if errors * 100 <= letters(said).len() * 5 {
                break;
            }
        }
        let (errors, heard) = best.expect("a try");
        let count = letters(said).len();
        println!("{said}\n  heard: {heard} ({errors} of {count} letters differ)");
        assert!(errors * 100 <= count * 10, "said “{said}”, heard “{heard}”");
        (wrong, all) = (wrong + errors, all + count);
    }
    assert!(wrong * 100 <= all * 4, "{wrong} of {all} letters misheard");
}

/// Speech starts soon after `say`, in both languages, and a long text
/// starts as soon as its first sentence is made: the rest is made while it
/// plays. After each, the stream goes back to sleep. Each is said twice and
/// the faster counts, as a busy computer can delay one.
#[test]
fn speech_starts_within_200_ms_and_the_stream_sleeps_after() {
    let _turn = one_at_a_time();
    let sink = Sink::open();
    let voice = Voice::load(&Options { target: Some(sink.name.clone()), ..options(&[Lang::En, Lang::Nl]) }).expect("the voice loads");
    let long = "Looking it up. I found a quote by Ursula Le Guin about patience, from her book The Left Hand of Darkness. \
                It is from the chapter on the ice, where two people cross a glacier together. \
                There is another one from an interview she gave in nineteen ninety four, about writing slowly.";
    for (text, lang) in [("Looking it up.", Lang::En), ("Ik zoek het op.", Lang::Nl), (long, Lang::En)] {
        let mut waits = Vec::new();
        for _ in 0..2 {
            // As in use: the stream asleep, the CPU idle.
            assert!(asleep(&voice, Duration::from_secs(2)), "the stream didn't go to sleep");
            std::thread::sleep(Duration::from_millis(300));
            let said = Instant::now();
            let speaking = voice.say(text, lang);
            let first = sink.first_sound(said, Duration::from_secs(2)).unwrap_or_else(|| panic!("“{text}” never reached the sink"));
            waits.push(first - said);
            if text == long {
                // Its first sentence has shown what it was for.
                speaking.stop();
            } else {
                speaking.wait().expect("it plays to the end");
            }
            assert!(asleep(&voice, Duration::from_millis(500)), "the stream stayed awake after “{text}”");
        }
        let wait = waits.iter().min().expect("two runs");
        println!("first sound after {waits:?}: {text}");
        assert!(*wait <= Duration::from_millis(200), "first sound after {} ms: {text}", wait.as_millis());
    }
}

/// Told to play into an output that isn't there, the voice plays nowhere:
/// not on the default output, which is where the person hears it. (Silent
/// anyway, at volume 0, in case that breaks.)
#[test]
fn a_missing_output_plays_nowhere() {
    let _turn = one_at_a_time();
    let missing = format!("mike-voice-test-missing-{}", std::process::id());
    let voice = Voice::load(&Options { target: Some(missing), volume: 0.0, ..options(&[Lang::En]) }).expect("the voice loads");
    let speaking = voice.say("Nobody hears this.", Lang::En);
    assert!(speaking.wait_for(Duration::from_secs(5)), "it neither played nor failed");
    assert!(speaking.error().is_some(), "it played somewhere");
}

/// Stopped in the middle of a word, as when the person starts to speak, the
/// voice is silent within 20 ms where it plays (the device's own buffer comes
/// on top), says it was stopped, and its stream goes back to sleep.
#[test]
fn stop_silences_within_20_ms() {
    let _turn = one_at_a_time();
    let sink = Sink::open();
    let voice = Voice::load(&Options { target: Some(sink.name.clone()), ..options(&[Lang::En]) }).expect("the voice loads");
    let speaking = voice.say("I found a quote by Ursula Le Guin about patience, from her book The Left Hand of Darkness, and another from an interview she gave in nineteen ninety four.", Lang::En);
    let begun = sink.first_sound(Instant::now() - Duration::from_secs(1), Duration::from_secs(2)).expect("speech reaches the sink");
    // Stop in the middle of a word: when the newest buffer is loud.
    std::thread::sleep(Duration::from_millis(700));
    let loud = Instant::now() + Duration::from_secs(2);
    while !sink.newest_is_loud() {
        assert!(Instant::now() < loud, "never loud");
        std::thread::sleep(Duration::from_millis(1));
    }
    let stopped = Instant::now();
    speaking.stop();
    assert!(speaking.is_done() && speaking.was_stopped());
    std::thread::sleep(Duration::from_millis(300));
    let end = sink.last_sound().expect("speech was heard");
    let after = end.saturating_duration_since(stopped);
    println!("began {} ms before the stop, silent {} ms after it", (stopped - begun).as_millis(), after.as_millis());
    assert!(end > begun + Duration::from_millis(500), "speech ended before the stop");
    assert!(after <= Duration::from_millis(20), "sound went on {} ms after stop()", after.as_millis());
    assert!(asleep(&voice, Duration::from_millis(500)), "the stream stayed awake after the stop");
}

/// A service that hums at 300 Hz for `seconds`, in pieces of 100 ms every
/// 20 ms, and then ends, breaks off, or gives nothing more.
struct Hum {
    seconds: f32,
    then: fn() -> Option<Piece>,
    /// Pieces it could get rid of, and how often it was found too slow.
    sent: Arc<Mutex<usize>>,
    slow: Mutex<usize>,
    /// What this computer's voice adds, once.
    excuse: Mutex<Option<String>>,
}

impl Hum {
    fn new(seconds: f32, then: fn() -> Option<Piece>) -> Arc<Hum> {
        Arc::new(Hum { seconds, then, sent: Default::default(), slow: Default::default(), excuse: Mutex::new(Some("This is my own voice.".into())) })
    }
}

impl Elsewhere for Hum {
    fn read(&self, _: &str, _: &str) -> Option<mpsc::Receiver<Piece>> {
        let (to, pieces) = mpsc::channel();
        let (seconds, then, sent) = (self.seconds, self.then, self.sent.clone());
        std::thread::spawn(move || {
            let sound: Vec<f32> = (0..(seconds * ELSEWHERE_RATE as f32) as usize).map(|i| (i as f32 * 300.0 * std::f32::consts::TAU / ELSEWHERE_RATE as f32).sin() * 0.3).collect();
            for piece in sound.chunks(ELSEWHERE_RATE as usize / 10) {
                std::thread::sleep(Duration::from_millis(20));
                if to.send(Piece::Sound(piece.to_vec())).is_err() {
                    return;
                }
                *sent.lock().unwrap() += 1;
            }
            match then() {
                Some(piece) => drop(to.send(piece)),
                None => while to.send(Piece::Sound(Vec::new())).is_ok() { std::thread::sleep(Duration::from_millis(50)) },
            }
        });
        Some(pieces)
    }

    fn too_slow(&self) {
        *self.slow.lock().unwrap() += 1;
    }

    fn excuse(&self, _: &str) -> Option<String> {
        self.excuse.lock().unwrap().take()
    }

    fn loudness(&self) -> f32 {
        0.2
    }
}

/// A voice made elsewhere is heard whole, and when it breaks off or gives
/// nothing, this computer's says the rest, and once why.
#[test]
fn this_computers_voice_takes_over() {
    let _turn = one_at_a_time();
    let sink = Sink::open();
    let text = "The folder is open. The newest one is from Kestrel. Shall I open it?";
    let mut ear = Ear::load();
    let mut say = |hum: &Arc<Hum>| {
        let voice = Voice::load_with(&Options { target: Some(sink.name.clone()), ..options(&[Lang::En]) }, Some(hum.clone() as Arc<dyn Elsewhere>)).expect("the voice loads");
        assert!(voice.speaks("ja") && voice.speaks("en"));
        sink.clear();
        voice.say(text, Lang::En).wait().expect("it plays to the end");
        std::thread::sleep(Duration::from_millis(100));
        let sound = sink.sound();
        let from = sound.iter().position(|s| s.abs() > 0.02).expect("something is heard");
        let to = sound.iter().rposition(|s| s.abs() > 0.02).unwrap();
        // How long the hum is: as long as 50 ms of it have its pitch.
        let hum = sound[from..=to].chunks(SINK_RATE as usize / 20).take_while(|c| (pitch(c) - 300.0).abs() < 25.0).count() as f32 / 20.0;
        let words = ear.hear(&sound[(from + (hum * SINK_RATE as f32) as usize).min(to)..=to], SINK_RATE, Lang::En);
        println!("{hum:.2} s hummed of {:.2}, then: {words}", (to - from) as f32 / SINK_RATE as f32);
        (hum, words.to_lowercase())
    };
    let whole = Hum::new(1.5, || Some(Piece::End));
    let (hum, words) = say(&whole);
    assert!((1.4..=1.5).contains(&hum) && !words.contains("folder"), "{hum} {words}");
    assert!(whole.excuse.lock().unwrap().is_some());

    let broken = Hum::new(2.6, || Some(Piece::Failed));
    let (hum, words) = say(&broken);
    assert!((2.4..=2.6).contains(&hum), "{hum}");
    assert!(!words.contains("folder") && words.contains("newest") && words.contains("open it") && words.contains("own voice"), "{words}");
    let (_, words) = say(&broken);
    assert!(words.contains("newest") && !words.contains("own voice"), "it is told once: {words}");

    let mute = Hum::new(0.0, || None);
    let (hum, words) = say(&mute);
    assert!(hum == 0.0 && words.contains("folder") && words.contains("own voice") && *mute.slow.lock().unwrap() == 1, "{hum} {words}");
}

/// Stopped, a voice made elsewhere is silent, isn't made any further, and
/// the next thing is said at once.
#[test]
fn a_stop_ends_what_is_made_elsewhere() {
    let _turn = one_at_a_time();
    let sink = Sink::open();
    let hum = Hum::new(30.0, || Some(Piece::End));
    let voice = Voice::load_with(&Options { target: Some(sink.name.clone()), ..options(&[Lang::En]) }, Some(hum.clone() as Arc<dyn Elsewhere>)).expect("the voice loads");
    let speaking = voice.say("A long story.", Lang::En);
    sink.first_sound(Instant::now() - Duration::from_secs(1), Duration::from_secs(2)).expect("it reaches the sink");
    std::thread::sleep(Duration::from_millis(500));
    speaking.stop();
    std::thread::sleep(Duration::from_millis(100));
    let sent = *hum.sent.lock().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(speaking.was_stopped() && sent < 60 && *hum.sent.lock().unwrap() == sent, "it went on");
    assert!(hum.excuse.lock().unwrap().is_some() && *hum.slow.lock().unwrap() == 0);
    assert!(asleep(&voice, Duration::from_millis(500)));
    let again = Instant::now();
    let speaking = voice.say("Another.", Lang::En);
    let wait = sink.first_sound(again, Duration::from_secs(2)).expect("the next is said") - again;
    speaking.stop();
    assert!(wait < Duration::from_millis(200), "{wait:?}");
}

/// Each tone is over within 200 ms (the one for listening within the 150 ms
/// a recording leaves out), peaks far below speech, and none starts
/// and ends at the pitches of another, so a person can tell them apart.
#[test]
fn tones_are_short_quiet_and_told_apart() {
    let _turn = one_at_a_time();
    let sink = Sink::open();
    let voice = Voice::load(&Options { target: Some(sink.name.clone()), ..options(&[Lang::En]) }).expect("the voice loads");
    let speech_peak = Options::default().volume;
    let mut shapes: Vec<(Tone, f32, f32)> = Vec::new();
    for tone in Tone::ALL {
        assert!(asleep(&voice, Duration::from_secs(2)));
        sink.clear();
        voice.tone(tone);
        std::thread::sleep(Duration::from_millis(400));
        let sound = sink.sound();
        let (first, last) = (sound.iter().position(|s| s.abs() > 0.002), sound.iter().rposition(|s| s.abs() > 0.002));
        let (Some(first), Some(last)) = (first, last) else { panic!("{tone:?} never reached the sink") };
        let tone_sound = &sound[first..=last];
        let seconds = tone_sound.len() as f32 / SINK_RATE as f32;
        let peak = tone_sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let half = tone_sound.len() / 2;
        let (start, end) = (pitch(&tone_sound[..half]), pitch(&tone_sound[half..]));
        println!("{tone:?}: {:.0} ms, peak {peak:.3}, {start:.0} Hz then {end:.0} Hz", seconds * 1e3);
        assert!(seconds <= if tone == Tone::Listening { 0.15 } else { 0.2 }, "{tone:?} lasts {:.0} ms", seconds * 1e3);
        assert!(peak <= speech_peak / 10.0, "{tone:?} peaks at {peak}, near speech's {speech_peak}");
        for (other, s, e) in &shapes {
            let near = |a: f32, b: f32| (a - b).abs() < 0.08 * a.max(b);
            assert!(!(near(start, *s) && near(end, *e)), "{tone:?} sounds like {other:?}");
        }
        shapes.push((tone, start, end));
    }
}

/// Waits up to `within` for the voice's stream to go to sleep.
fn asleep(voice: &Voice, within: Duration) -> bool {
    let until = Instant::now() + within;
    while voice.is_playing() {
        if Instant::now() > until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

/// The pitch of a stretch of sound, from its zero crossings.
fn pitch(sound: &[f32]) -> f32 {
    let crossings = sound.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
    crossings as f32 / 2.0 / (sound.len() as f32 / SINK_RATE as f32)
}

/// Mike's speech to text, as src/ear.rs runs it.
struct Ear {
    session: transcribe_cpp::Session,
}

impl Ear {
    fn load() -> Ear {
        let path = std::env::var_os("MIKE_STT_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
                data.join("mike/models/cohere-transcribe-2.0-nano-Q8_0.gguf")
            });
        transcribe_cpp::disable_logging();
        let model = transcribe_cpp::Model::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let session = model.session_with(&transcribe_cpp::SessionOptions { n_threads: 4, ..Default::default() }).expect("a session");
        Ear { session }
    }

    fn hear(&mut self, sound: &[f32], rate: u32, lang: Lang) -> String {
        let sound = resample(sound, rate);
        let options = transcribe_cpp::RunOptions { language: Some(lang.code().to_owned()), ..Default::default() };
        self.session.run(&sound, &options).map(|r| r.text.trim().to_owned()).unwrap_or_else(|e| format!("({e})"))
    }
}

/// `sound` at 16 kHz, as the speech to text takes it.
fn resample(sound: &[f32], rate: u32) -> Vec<f32> {
    use rubato::{FftFixedInOut, Resampler};
    let mut r = FftFixedInOut::<f32>::new(rate as usize, 16_000, 1024, 1).expect("a resampler");
    let delay = r.output_delay();
    let mut out = Vec::new();
    let mut padded = sound.to_vec();
    padded.resize(sound.len() + 2 * r.input_frames_max(), 0.0);
    for block in padded.chunks_exact(r.input_frames_next()) {
        out.extend_from_slice(&r.process(&[block], None).expect("resampled")[0]);
    }
    out.into_iter().skip(delay).take(sound.len() * 16_000 / rate as usize).collect()
}

/// The letters of `s`, lower case: "Le Guin" is "leguin".
fn letters(s: &str) -> Vec<char> {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// How many letters must change to turn what was said into what was heard.
fn letter_errors(said: &str, heard: &str) -> usize {
    let (a, b) = (letters(said), letters(heard));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut diagonal = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let above = row[j];
            row[j] = (diagonal + usize::from(a[i - 1] != b[j - 1])).min(above + 1).min(row[j - 1] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}
