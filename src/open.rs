//! Listening with the microphone open (`listen.to` is `name` or
//! `anything`): one utterance after another is told from the silence
//! between them, and what is said decides whether it is for Mike. See
//! docs/DESIGN.md, "When Mike listens".
//!
//! - [`Open`] hears utterances. While nobody speaks only Silero VAD runs;
//!   the end-of-turn model hears an utterance from its start, as it does
//!   after the key.
//! - [`judge`] says what an utterance's words are: a command, Mike called
//!   by its name alone, or nothing for Mike.
//!
//! What isn't for Mike is dropped here: nothing of it is shown, kept,
//! written down or sent.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use transcribe_cpp::{VadSession, VadSessionOptions};

use crate::ask;
use crate::control::{self, Control};
use crate::endpoint::{Ender, Models, QUIET, RATE, SPEECH, THREADS, Way};
use crate::settings::ListenTo;

/// Sound is looked at 20 ms at a time.
const STEP: usize = RATE / 50;
/// Kept from before the speech began, so its first sound isn't cut.
const BEFORE: usize = RATE * 3 / 10;
/// How far into an utterance its start is written down, to see whether it
/// begins with the name. The name was there as often as in the whole
/// utterance (docs/MEASURED.md, "The name, early").
const EARLY: usize = RATE * 12 / 10;
/// An utterance longer than this is ended anyway, unless it is known to be
/// for Mike ([`Open::takes_time`]).
const MOST: usize = RATE * 15;
/// What is for Mike may be as long as after the key.
const LONGEST: usize = RATE * crate::patience::LONGEST.as_secs() as usize;
/// Speech that the end-of-turn models don't hear as speech by now was a
/// click or a cough.
const FALSE_START: usize = RATE / 2;
/// Less speech than this in an utterance is no word.
const LEAST_SPEECH: usize = RATE / 10;
/// This much quiet after words that weren't for Mike, and the next ones
/// are heard afresh.
const GAP: usize = RATE * 3 / 10;
/// The silence left round a word said alone, one after another, to hear
/// whether it is the name ([`Open::closer`]).
const CLOSER: [usize; 3] = [RATE / 10, RATE * 64 / 1000, RATE * 32 / 1000];

/// What [`Open::step`] came to.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// All the sound so far has been heard.
    More,
    /// Someone began to speak.
    Began,
    /// They have spoken for a little over a second ([`Open::sound`]): does
    /// it begin with the name?
    Early,
    /// They have finished: the utterance, with a little sound before it.
    Ended(Vec<f32>),
    /// It was no speech after all.
    Nothing,
}

/// Hears one utterance after another.
pub struct Open<'m> {
    models: &'m Models,
    way: Way,
    vad: VadSession,
    frame: usize,
    /// Sound not looked at yet.
    waiting: VecDeque<f32>,
    /// The last of the quiet.
    before: Vec<f32>,
    now: Hearing,
    /// The utterance that ended last, until the next one: it may go on.
    last: Option<(Box<Ender>, usize)>,
}

enum Hearing {
    Quiet,
    Speech {
        ender: Box<Ender>,
        /// Samples since the speech began.
        fed: usize,
        looked: bool,
        /// How many there may be.
        most: usize,
    },
    /// Speech that isn't for Mike, until this much quiet has passed.
    Dropped {
        quiet: usize,
    },
}

impl<'m> Open<'m> {
    pub fn new(models: &'m Models, way: Way) -> Result<Open<'m>, String> {
        let vad = models.vad.vad_session_with(&VadSessionOptions { n_threads: THREADS }).map_err(|e| e.to_string())?;
        let frame = models.vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
        // A turn model that isn't there says so now, not at the first word.
        Ender::new(models, way)?;
        Ok(Open { models, way, vad, frame, waiting: VecDeque::new(), before: Vec::new(), now: Hearing::Quiet, last: None })
    }

    /// Takes sound as it came from the microphone.
    pub fn push(&mut self, pcm: &[f32]) {
        self.waiting.extend(pcm);
    }

    /// How long ago the sound now looked at came in, if the last of what
    /// was pushed came just now.
    pub fn behind(&self) -> Duration {
        Duration::from_micros(self.waiting.len() as u64 * 1_000_000 / RATE as u64)
    }

    /// Whether someone is speaking who may be speaking to Mike.
    pub fn speaking(&self) -> bool {
        matches!(self.now, Hearing::Speech { .. })
    }

    /// The utterance is for Mike: it may take its time.
    pub fn takes_time(&mut self) {
        if let Hearing::Speech { most, .. } = &mut self.now {
            *most = LONGEST;
        }
    }

    /// The utterance that just ended wasn't whole: what comes next belongs to
    /// it. With `spoke` the person speaks again already; otherwise Mike waits
    /// a while for that.
    pub fn goes_on(&mut self, spoke: bool) {
        if let Some((mut ender, fed)) = self.last.take() {
            if spoke {
                ender.go_on();
            } else {
                ender.wait_for_the_rest();
            }
            self.now = Hearing::Speech { ender, fed, looked: true, most: LONGEST };
        }
    }

    /// How much of it was speech, and how loud that was.
    pub fn spoken(&self) -> (usize, f32) {
        self.last.as_ref().map_or((0, 0.0), |(ender, _)| (ender.spoken(), ender.level()))
    }

    /// The sound that came after it, as far as it was pushed.
    pub fn after(&self) -> Vec<f32> {
        self.waiting.iter().copied().collect()
    }

    /// The utterance so far.
    pub fn sound(&self) -> &[f32] {
        match &self.now {
            Hearing::Speech { ender, .. } => ender.sound(),
            _ => &[],
        }
    }

    /// `sound` with less silence round its speech, a little more or less
    /// each time. The name said alone is often written down as another word
    /// (“Hawk”, “Hard”) when there is silence round it, and right without
    /// (docs/MEASURED.md, "The name, alone").
    pub fn closer(&mut self, sound: &[f32]) -> Result<Vec<Vec<f32>>, String> {
        self.vad.stream_reset();
        let probs = self.vad.stream_feed(sound).map_err(|e| e.to_string())?.probs;
        self.vad.stream_reset();
        let (Some(on), Some(off)) = (probs.iter().position(|p| *p >= SPEECH), probs.iter().rposition(|p| *p >= QUIET)) else { return Ok(Vec::new()) };
        let (on, off) = (on * self.frame, (off + 1) * self.frame);
        Ok(CLOSER.iter().map(|m| sound[on.saturating_sub(*m)..(off + m).min(sound.len())].to_vec()).collect())
    }

    /// The utterance isn't for Mike: its sound goes now, and what follows it
    /// isn't heard until there has been a little quiet.
    pub fn drop_it(&mut self) {
        self.vad.stream_reset();
        self.before.clear();
        self.now = Hearing::Dropped { quiet: 0 };
    }

    /// Forgets all sound so far.
    pub fn reset(&mut self) {
        self.vad.stream_reset();
        self.waiting.clear();
        self.before.clear();
        self.now = Hearing::Quiet;
        self.last = None;
    }

    /// Goes on through the sound until something comes of it.
    pub fn step(&mut self) -> Result<Step, String> {
        while self.waiting.len() >= STEP {
            let chunk: Vec<f32> = self.waiting.drain(..STEP).collect();
            match &mut self.now {
                Hearing::Quiet => {
                    self.before.extend_from_slice(&chunk);
                    let more = self.before.len().saturating_sub(BEFORE);
                    self.before.drain(..more);
                    if self.vad.stream_feed(&chunk).map_err(|e| e.to_string())?.probs.iter().any(|p| *p >= SPEECH) {
                        let mut ender = Box::new(Ender::new(self.models, self.way)?);
                        ender.feed(&std::mem::take(&mut self.before))?;
                        self.vad.stream_reset();
                        self.last = None;
                        self.now = Hearing::Speech { ender, fed: 0, looked: false, most: MOST };
                        return Ok(Step::Began);
                    }
                }
                Hearing::Speech { ender, fed, looked, most } => {
                    *fed += STEP;
                    let ended = ender.feed(&chunk)?;
                    if ended || *fed >= *most {
                        let (spoken, sound) = (ender.spoken(), ender.sound().to_vec());
                        if let Hearing::Speech { ender, fed, .. } = std::mem::replace(&mut self.now, Hearing::Quiet) {
                            self.last = Some((ender, fed));
                        }
                        return Ok(if spoken >= LEAST_SPEECH { Step::Ended(sound) } else { Step::Nothing });
                    }
                    if *fed >= FALSE_START && !ender.began() {
                        self.now = Hearing::Quiet;
                        return Ok(Step::Nothing);
                    }
                    if *fed >= EARLY && !*looked {
                        *looked = true;
                        return Ok(Step::Early);
                    }
                }
                Hearing::Dropped { quiet } => {
                    for p in self.vad.stream_feed(&chunk).map_err(|e| e.to_string())?.probs {
                        *quiet = if p < QUIET { *quiet + self.frame } else { 0 };
                    }
                    if *quiet >= GAP {
                        self.now = Hearing::Quiet;
                    }
                }
            }
        }
        Ok(Step::More)
    }
}

/// How words came to count as a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// They began with Mike's name, or it was called by its name just before.
    Name,
    /// The person pressed the key.
    Key,
    /// Mike had just asked, answered or offered something.
    Reply,
    /// “Stop”, while a job ran.
    Stop,
    /// Mike listens to anything.
    Anything,
}

impl By {
    /// As the journal writes it.
    pub fn name(self) -> &'static str {
        match self {
            By::Name => "name",
            By::Key => "key",
            By::Reply => "reply",
            By::Stop => "stop",
            By::Anything => "anything",
        }
    }
}

/// How long the next words need no name, after Mike was called by its name
/// alone, after the key, and after Mike has replied.
pub const EXPECTS: Duration = Duration::from_secs(8);

/// Words Mike expects: those begun between `from` and `until` need no name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Expect {
    pub by: By,
    pub from: Instant,
    pub until: Instant,
}

impl Expect {
    pub fn after(by: By, from: Instant) -> Expect {
        Expect { by, from, until: from + EXPECTS }
    }

    pub fn takes(&self, began: Instant) -> bool {
        (self.from..=self.until).contains(&began)
    }
}

/// What held when an utterance began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Then {
    pub to: ListenTo,
    /// Its start had the name ([`begins`]), whatever the whole was written
    /// down as.
    pub named: bool,
    /// Mike expected words, and why.
    pub expected: Option<By>,
    /// Mike was speaking: what the microphone heard may be its own voice.
    pub over_mike: bool,
    /// A job runs, so “stop” means it.
    pub job_runs: bool,
    /// A job waits for a yes before something that can't be undone.
    pub wants_yes: bool,
}

/// What an utterance is to Mike.
#[derive(Debug, Clone, PartialEq)]
pub enum Meant {
    /// A command, its words without the name, and why it counts.
    Command(String, By),
    /// Its name and nothing else: the next words are for it.
    Called,
    /// Mike should stop talking, and do nothing else.
    Hush,
    /// A yes that needs Mike's name to count.
    YesWithoutName,
    /// Not for Mike.
    Nothing,
}

impl Then {
    /// Whether “stop” needs no name now: it is for the job that runs, or
    /// for what Mike is saying.
    pub fn takes_stop(&self) -> bool {
        self.job_runs || self.over_mike
    }

    /// Whether `text` is such a “stop”.
    pub fn is_stop(&self, text: &str) -> bool {
        self.takes_stop() && matches!(control::control(text), Some(Control::Stop | Control::StopAll))
    }
}

/// What `text`, the whole of an utterance, is to Mike.
pub fn judge(text: &str, name: &str, then: &Then) -> Meant {
    // With no job to stop, “stop” over Mike's voice is about its voice.
    let hush = |words: &str| !then.job_runs && then.is_stop(words);
    if let Some(rest) = called(text, name).or_else(|| then.named.then(|| without_name(text, name))) {
        return match has_words(rest) {
            true if hush(rest) => Meant::Hush,
            true => Meant::Command(rest.to_owned(), By::Name),
            false => Meant::Called,
        };
    }
    if !has_words(text) {
        return Meant::Nothing;
    }
    let command = |by| Meant::Command(text.trim().to_owned(), by);
    match then.expected {
        Some(by @ (By::Name | By::Key)) => command(by),
        _ if hush(text) => Meant::Hush,
        _ if then.is_stop(text) => command(By::Stop),
        _ if then.over_mike => Meant::Nothing,
        // A yes may come from a call or a video.
        _ if then.to == ListenTo::Anything && then.wants_yes && ask::answer(text) == Some(true) => Meant::YesWithoutName,
        Some(by) => command(by),
        None if then.to == ListenTo::Anything => command(By::Anything),
        None => Meant::Nothing,
    }
}

/// Whether what has been written down of an utterance's start leaves open
/// that it is for Mike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    /// It begins with the name.
    Named,
    /// It can't be told yet, or it may become a “stop” that needs no name.
    Perhaps,
    /// It isn't for Mike.
    No,
}

/// What `text`, the start of an utterance that Mike didn't expect, says of
/// the rest, when only the name counts, and “stop” if `takes_stop`.
pub fn begins(text: &str, name: &str, takes_stop: bool) -> Start {
    if called(text, name).is_some() {
        return Start::Named;
    }
    let only_greeting = words(text).all(|(_, w)| greets(&w));
    if only_greeting || (takes_stop && control::may_stop(text)) { Start::Perhaps } else { Start::No }
}

/// Whether `text` is as long as the name said alone, and may be the name
/// heard as another word.
pub fn as_short_as(text: &str, name: &str) -> bool {
    words(text).skip_while(|(_, w)| greets(w)).count() == words(name).count()
}

/// The first word after the name in `text`, in small letters.
pub fn next_word(text: &str, name: &str) -> Option<String> {
    words(called(text, name)?).next().map(|(_, w)| w)
}

/// `text`, the whole of an utterance whose start had the name and then the
/// word `next`, with the name put back if the speech model left it out of
/// the whole (“Mike. Open…”, then “Open Mail.”): the word in its place would
/// be taken for the name otherwise.
pub fn with_name(text: &str, name: &str, next: Option<&str>) -> String {
    let left_out = called(text, name).is_none() && next.is_some() && words(text).next().map(|(_, w)| w).as_deref() == next;
    if left_out { format!("{name}, {text}") } else { text.to_owned() }
}

/// Said before a name to call someone.
const GREETINGS: &[&str] = &["hey", "hé", "hee", "he", "hi", "hoi", "ok", "okay", "oké"];

/// Whether `word` is one, in any language.
fn greets(word: &str) -> bool {
    GREETINGS.contains(&word) || crate::tongue::all().iter().any(|t| t.greets(word))
}

/// What the speech model writes for the name Mike came with, in languages
/// that don't write it so.
const MIKE: &[&str] = &["マイク", "마이크", "麦克", "迈克", "麥克", "邁克"];

/// Each word of `text` in small letters, and where it ends. A word stops
/// where a script without spaces starts: “Mike打开邮件” begins with Mike.
fn words(text: &str) -> impl Iterator<Item = (usize, String)> + '_ {
    let mut at = 0;
    let (mut before, mut starts) = (false, Vec::new());
    for (i, c) in text.char_indices() {
        let solid = crate::tongue::is_solid(c);
        if i > 0 && solid != before && c.is_alphanumeric() {
            starts.push(i);
        }
        before = solid;
    }
    let mut from = 0;
    let pieces: Vec<&str> = starts.into_iter().chain([text.len()]).map(|to| &text[std::mem::replace(&mut from, to)..to]).collect();
    pieces.into_iter().flat_map(|p| p.split_inclusive(|c: char| !c.is_alphanumeric())).filter_map(move |w| {
        at += w.len();
        let word = w.trim_end_matches(|c: char| !c.is_alphanumeric());
        (!word.is_empty()).then(|| (at - (w.len() - word.len()), word.to_lowercase()))
    })
}

fn has_words(text: &str) -> bool {
    words(text).next().is_some()
}

/// What follows `name` in `text`, when it begins with it, with or without
/// “hey”: “Hey Mike, open Mail.” leaves “open Mail.”.
pub fn called<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    called_as(text, name).or_else(|| if name.eq_ignore_ascii_case("mike") { MIKE.iter().find_map(|n| called_as(text, n)) } else { None })
}

fn called_as<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    // “マイクメールを開いて”: nothing is between the name and the rest.
    if name.chars().all(crate::tongue::is_solid) {
        let mut rest = text.trim_start_matches(|c: char| !c.is_alphanumeric());
        while let Some(g) = crate::tongue::all().iter().find_map(|t| t.greeting(rest)) {
            rest = after(rest, g);
        }
        return rest.strip_prefix(name).map(|r| after(r, 0));
    }
    let mut said = words(text).skip_while(|(_, w)| greets(w));
    let mut end = None;
    for (_, part) in words(name) {
        let (at, word) = said.next()?;
        if word != part {
            return None;
        }
        end = Some(at);
    }
    Some(after(text, end?))
}

/// The same, for an utterance whose start had the name but whose whole was
/// written down with another word there (“Hey Mark, scroll down.”).
fn without_name<'t>(text: &'t str, name: &str) -> &'t str {
    let mut said = words(text).skip_while(|(_, w)| greets(w));
    words(name).filter_map(|_| said.next()).last().map_or(text, |(at, _)| after(text, at))
}

fn after(text: &str, at: usize) -> &str {
    text[at..].trim_start_matches(|c: char| !c.is_alphanumeric() && !"“\"'‘(".contains(c)).trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn then(to: ListenTo) -> Then {
        Then { to, named: false, expected: None, over_mike: false, job_runs: false, wants_yes: false }
    }

    fn command(words: &str, by: By) -> Meant {
        Meant::Command(words.to_owned(), by)
    }

    /// Only a word or two in the name's place are heard a second time.
    #[test]
    fn a_word_alone_may_be_the_name() {
        for (text, may) in [("Might.", true), ("Hey, Mark!", true), ("Hey.", false), ("", false), ("Bike to work.", false)] {
            assert_eq!(as_short_as(text, "Mike"), may, "{text}");
        }
        assert!(as_short_as("Hey miss Robbins.", "Miss Robin"));
        // Heard as the name the second time, it is no command.
        assert_eq!(judge("Might.", "Mike", &Then { named: true, ..then(ListenTo::Name) }), Meant::Called);
    }

    /// A name the whole was written down without takes no word with it.
    #[test]
    fn a_name_left_out_later_takes_no_word_with_it() {
        let named = Then { named: true, ..then(ListenTo::Name) };
        let next = next_word("Mike. Open menu.", "Mike");
        for whole in ["Open mail.", "Might. Open mail.", "Mike, open mail."] {
            let Meant::Command(left, By::Name) = judge(&with_name(whole, "Mike", next.as_deref()), "Mike", &named) else { panic!("{whole}") };
            assert_eq!(left.to_lowercase(), "open mail.", "{whole}");
        }
        assert_eq!((next_word("Mike!", "Mike"), next_word("Might. Open.", "Mike")), (None, None));
    }

    /// The name counts only at the start, as a word of its own; what is
    /// left is the command as it was said.
    #[test]
    fn only_words_that_start_with_the_name_are_for_mike() {
        for (said, left) in [
            ("Mike, open Mail.", "open Mail."),
            ("Hallo Mike, öffne Mail.", "öffne Mail."),
            ("Mike打开邮件。", "打开邮件。"),
            ("嘿，麦克，打开邮件。", "打开邮件。"),
            ("マイク、メールを開いて。", "メールを開いて。"),
            ("마이크, 메일 열어 줘.", "메일 열어 줘."),
            ("Hey Mike! What is on my screen?", "What is on my screen?"),
            ("Hé Mike, open de agenda.", "open de agenda."),
            ("Okay. Mike open mail", "open mail"),
            ("Mike, “patience” in bold", "“patience” in bold"),
        ] {
            assert_eq!(judge(said, "Mike", &then(ListenTo::Name)), command(left, By::Name), "{said}");
        }
        for said in ["Mike.", "Hey, Mike!"] {
            assert_eq!(judge(said, "Mike", &then(ListenTo::Name)), Meant::Called, "{said}");
        }
        for other in ["Mikes are off.", "It might be hard to open the mail.", "I told Mike to open the mail.", "Mark, open the door.", "Hey.", "", "…", "Stop.", "Yes."] {
            assert_eq!(judge(other, "Mike", &then(ListenTo::Name)), Meant::Nothing, "{other}");
        }
        assert_eq!(judge("Hey Miss Moneypenny, save it.", "Miss Moneypenny", &then(ListenTo::Name)), command("save it.", By::Name));
        assert_eq!(judge("Miss Jones, save it.", "Miss Moneypenny", &then(ListenTo::Name)), Meant::Nothing);
    }

    /// Without the name: “stop” only while a job runs or Mike speaks,
    /// anything only when Mike expects words, and over Mike's own voice only
    /// its name or “stop”.
    #[test]
    fn what_needs_no_name() {
        let name = then(ListenTo::Name);
        assert_eq!(judge("Stop.", "Mike", &Then { job_runs: true, ..name }), command("Stop.", By::Stop));
        assert_eq!(judge("Stop the car.", "Mike", &Then { job_runs: true, ..name }), Meant::Nothing);
        assert_eq!(judge("No, by someone else.", "Mike", &Then { expected: Some(By::Reply), ..name }), command("No, by someone else.", By::Reply));
        for to in [ListenTo::Name, ListenTo::Anything] {
            let over = Then { over_mike: true, job_runs: true, ..then(to) };
            assert_eq!(judge("Patience is a virtue.", "Mike", &over), Meant::Nothing);
            assert_eq!(judge("Stop.", "Mike", &over), command("Stop.", By::Stop));
            assert_eq!(judge("Mike, another one.", "Mike", &over), command("another one.", By::Name));
        }
    }

    /// “Stop” over Mike's voice ends its talking and is no command, which
    /// would be answered (“Nothing is running.”). A job is stopped by it.
    #[test]
    fn stop_over_its_voice_hushes_it() {
        for to in [ListenTo::Name, ListenTo::Anything] {
            let over = Then { over_mike: true, ..then(to) };
            for said in ["Stop.", "Hou op.", "Mike, stop.", "Never mind."] {
                assert_eq!(judge(said, "Mike", &over), Meant::Hush, "{said}");
            }
            for said in ["Stop the car.", "Yes.", "Scroll down."] {
                assert_eq!(judge(said, "Mike", &over), Meant::Nothing, "{said}");
            }
            assert_eq!(judge("Mike, stop the recording.", "Mike", &over), command("stop the recording.", By::Name));
            assert_eq!(judge("Mike, stop.", "Mike", &Then { job_runs: true, ..over }), command("stop.", By::Name));
        }
        // Mike silent and no job: nothing to stop.
        assert_eq!(judge("Stop.", "Mike", &then(ListenTo::Name)), Meant::Nothing);
    }

    /// Listening to anything, a yes that could come from a video doesn't let
    /// a job delete something; one with the name does, and so does one said
    /// after the name or the key. A no needs no name.
    #[test]
    fn a_yes_from_anyone_doesnt_count() {
        let asked = Then { wants_yes: true, job_runs: true, ..then(ListenTo::Anything) };
        for said in ["Yes.", "Ja, doe maar.", "Okay."] {
            assert_eq!(judge(said, "Mike", &asked), Meant::YesWithoutName, "{said}");
            assert_eq!(judge(said, "Mike", &Then { expected: Some(By::Reply), ..asked }), Meant::YesWithoutName, "{said}");
        }
        assert_eq!(judge("Mike, yes.", "Mike", &asked), command("yes.", By::Name));
        assert_eq!(judge("Yes.", "Mike", &Then { expected: Some(By::Key), ..asked }), command("Yes.", By::Key));
        assert_eq!(judge("No.", "Mike", &asked), command("No.", By::Anything));
        assert_eq!(judge("Scroll down.", "Mike", &then(ListenTo::Anything)), command("Scroll down.", By::Anything));
    }

    /// The first second of an utterance drops what isn't for Mike, but
    /// waits when it may still be: only “hey” so far, or a “stop” that
    /// needs no name.
    #[test]
    fn the_start_tells_early() {
        assert_eq!(begins("Hey Mike, what is-", "Mike", false), Start::Named);
        assert_eq!(begins("Hey,", "Mike", false), Start::Perhaps);
        assert_eq!(begins("", "Mike", false), Start::Perhaps);
        assert_eq!(begins("Stop every", "Mike", true), Start::Perhaps);
        assert_eq!(begins("Stop every", "Mike", false), Start::No);
        assert_eq!(begins("So I told them", "Mike", true), Start::No);
        // Heard right at first and then not: the name still goes.
        let named = Then { named: true, ..then(ListenTo::Name) };
        assert_eq!(judge("Hey Mark, scroll down.", "Mike", &named), command("scroll down.", By::Name));
        assert_eq!(judge("Hey Mike, scroll down.", "Mike", &named), command("scroll down.", By::Name));
    }

    /// Words begun before Mike had replied, or long after, aren't an answer.
    #[test]
    fn expects_words_for_a_while() {
        let t = Instant::now() + Duration::from_secs(60);
        let e = Expect::after(By::Reply, t);
        assert!(!e.takes(t - Duration::from_millis(1)));
        assert!(e.takes(t) && e.takes(t + EXPECTS));
        assert!(!e.takes(t + EXPECTS + Duration::from_millis(1)));
    }
}
