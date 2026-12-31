//! The voices of services that can read aloud for Mike, in place of the ones
//! on this computer, for who chooses that (`feedback.voice_from`): which
//! there are, what they cost, and a [`Reader`] that asks one.
//!
//! Everything Mike says aloud goes to the service then, answers that quote a
//! mail too. When it can't speak, the voice of this computer does
//! ([`mike_voice::Elsewhere`]), and the person is told once why. Mike's own
//! fixed sentences are kept in the voice they were made in, so that they cost
//! nothing the next time.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use mike_voice::{ELSEWHERE_RATE, Elsewhere, Piece};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cost::{Usage, Which};
use crate::journal::{self, Entry, Kind, ModelCall};
use crate::providers::Server;
use crate::settings::Settings;
use crate::trouble::{Trouble, What};
use crate::{figures, realtime, responses, retell};

/// A service whose voices Mike can speak with.
pub struct Service {
    /// As the settings name it, and as people do.
    pub name: &'static str,
    pub title: &'static str,
    /// Whose it is: who gets the words.
    pub maker: &'static str,
    /// The provider it is reached through, whose key it takes.
    pub through: &'static str,
    /// The one of its models that is quick and keeps to the words
    /// (docs/MEASURED.md).
    pub model: &'static str,
    /// Whose voice it is before the person chooses: the first of these it
    /// has, else as [`Service::usual`] says.
    usual: &'static [&'static str],
    price: Price,
    /// Its first sound after the text was sent, the middle of what was
    /// measured, and dollars for a hundred replies of five seconds.
    pub first_ms: u32,
    pub hundred: f64,
    /// The root mean square of its speech, on average.
    loudness: f32,
}

/// What a service asks, from 1 January 2027 on.
enum Price {
    /// Dollars for a character.
    Characters(f64),
    /// Dollars for a second of sound, and for a character.
    Sound(f64, f64),
}

/// (OpenRouter's pages and OpenAI's, as read on 31 December 2026. Google's
/// is half until the end of that day.)
pub const SERVICES: [Service; 3] = [
    Service {
        name: "elevenlabs",
        title: "ElevenLabs",
        maker: "ElevenLabs",
        through: "openrouter",
        model: "elevenlabs/eleven-v4-turbo",
        usual: &[],
        price: Price::Characters(0.04 / 1000.0),
        first_ms: 211,
        hundred: 0.32,
        loudness: 0.083,
    },
    Service {
        name: "gemini",
        title: "Gemini",
        maker: "Google",
        through: "openrouter",
        model: "google/gemini-3.8-flash-lite-tts",
        usual: &["Puck"],
        // (25 tokens a second.)
        price: Price::Sound(25.0 * 12e-6, 1e-6 / 4.0),
        first_ms: 471,
        hundred: 0.15,
        loudness: 0.186,
    },
    Service {
        name: "openai",
        title: "OpenAI",
        maker: "OpenAI",
        through: "openai",
        model: "gpt-realtime-2.1-mini",
        usual: &["cedar"],
        // (20 tokens a second. What it says it used counts, when it does.)
        price: Price::Sound(20.0 * 20e-6, 0.6e-6 / 4.0),
        first_ms: 542,
        hundred: 0.22,
        loudness: 0.09,
    },
];

/// How it is asked to read, where it takes that.
const BRISK: &str = "Speak naturally and briskly, like a helpful colleague. When the text is English, use an American accent.";

impl Service {
    pub fn named(name: &str) -> Option<&'static Service> {
        SERVICES.iter().find(|s| s.name == name)
    }

    /// Dollars for a text of so many characters that makes so many seconds.
    pub fn cost(&self, characters: usize, seconds: f64) -> f64 {
        match self.price {
            Price::Characters(each) => characters as f64 * each,
            Price::Sound(second, character) => seconds * second + characters as f64 * character,
        }
    }

    /// The voice the settings choose; none for the usual one.
    fn chosen<'a>(&self, s: &'a Settings) -> Option<&'a str> {
        let f = &s.feedback;
        let name = match self.name {
            "elevenlabs" => &f.voice_elevenlabs,
            "gemini" => &f.voice_gemini,
            _ => &f.voice_openai,
        };
        Some(name.as_str()).filter(|v| *v != "default")
    }

    /// The voice it has when nothing is chosen, of those there are: a man's,
    /// as Mike's own is, and an American one where that is said.
    pub fn usual<'a>(&self, there: &'a [Voice]) -> Option<&'a Voice> {
        let man = |v: &&Voice| v.who == "man";
        let named = self.usual.iter().find_map(|u| there.iter().find(|v| v.id == *u));
        named.or_else(|| there.iter().filter(man).find(|v| v.accent == "american")).or_else(|| there.iter().find(man)).or(there.first())
    }
}

/// A voice of a service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    /// As the service names it, and as people read it.
    pub id: String,
    pub called: String,
    /// “man”, “woman” or “neither”; empty where nobody says.
    pub who: String,
    /// How it sounds, in a word of the service's (“warm”), and its accent
    /// (“american”); empty likewise.
    pub how: String,
    pub accent: String,
}

/// Google's voices as its pages describe them (cloud.google.com and
/// ai.google.dev, 31 December 2026): OpenRouter lists only their names.
const GEMINI: &str = "Zephyr woman bright, Puck man upbeat, Charon man informative, Kore woman firm, Fenrir man excitable, Leda woman youthful, Orus man firm, Aoede woman breezy, Callirrhoe woman easy-going, \
    Autonoe woman bright, Enceladus man breathy, Iapetus man clear, Umbriel man easy-going, Algieba man smooth, Despina woman smooth, Erinome woman clear, Algenib man gravelly, Rasalgethi man informative, \
    Laomedeia woman upbeat, Achernar woman soft, Alnilam man firm, Schedar man even, Gacrux woman mature, Pulcherrima woman forward, Achird man friendly, Zubenelgenubi man casual, Vindemiatrix woman gentle, \
    Sadachbia man lively, Sadaltager man knowledgeable, Sulafat woman warm";
/// OpenAI's, which it describes nowhere and lists only in its documentation.
const OPENAI: [&str; 10] = ["marin", "cedar", "alloy", "ash", "ballad", "coral", "echo", "sage", "shimmer", "verse"];

/// Who and how the voices of Gemini are.
fn known(id: &str) -> Voice {
    let mut words = GEMINI.split(", ").find(|v| v.split(' ').next() == Some(id)).unwrap_or(id).split(' ').skip(1);
    Voice { id: id.into(), called: crate::undo::capital(id), who: words.next().unwrap_or("").into(), how: words.next().unwrap_or("").into(), ..Voice::default() }
}

/// The lists of the services' voices, by the service's name.
type Lists = BTreeMap<String, Vec<Voice>>;

/// `~/.cache/mike/voices`: the lists as last read, and Mike's own sentences.
fn folder() -> PathBuf {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    var("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(var("HOME").unwrap_or_default()).join(".cache")).join("mike/voices")
}

/// Writes a file only the person may read, all of it or nothing.
fn write(file: &Path, what: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(file.parent().unwrap_or(file))?;
    let part = file.with_extension(format!("part{}", std::process::id()));
    std::io::Write::write_all(&mut std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&part)?, what)?;
    std::fs::rename(part, file)
}

/// What people call the voice `id`, by the list it was in.
fn called(voices: &[Voice], id: &str) -> String {
    voices.iter().find(|v| v.id == id).map_or_else(|| crate::undo::capital(id), |v| v.called.clone())
}

/// The lists as last read.
fn kept_lists() -> Lists {
    std::fs::read(folder().join("lists.json")).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
}

/// The voices `service` has now. They come and go (ElevenLabs ended all it
/// had on 31 December 2026), so it is asked each time, and when it doesn't
/// answer the last list counts. No key goes along.
pub fn list(s: &Settings, service: &Service) -> Vec<Voice> {
    if service.name == "openai" {
        return OPENAI.iter().map(|id| known(id)).collect();
    }
    let mut lists = kept_lists();
    let get = |server: &Server, url: String| -> Option<Value> {
        let mut reply = responses::agent(server).get(url).config().timeout_global(Some(Duration::from_secs(6))).build().call().ok().filter(|r| r.status().is_success())?;
        reply.body_mut().with_config().limit(8 << 20).read_json().ok()
    };
    if let Ok(server) = Server::named(s, service.through) {
        // Who ElevenLabs' voices are is in a list of its own. (Not for a
        // server that stands in for OpenRouter.)
        let asks = service.name == "elevenlabs" && Server::known(service.through).is_some_and(|k| k.base == server.base);
        let (models, people) = std::thread::scope(|scope| {
            let people = scope.spawn(|| asks.then(|| get(&server, "https://api.elevenlabs.io/v1/voices".into())).flatten());
            (get(&server, server.under("audio/speech/models")), people.join().ok().flatten())
        });
        let there = models.as_ref().map(|m| of_model(m, service.model)).unwrap_or_default();
        if !there.is_empty() {
            // (When only who they are can't be read, what was known of them
            // still counts.)
            let before = lists.remove(service.name).unwrap_or_default();
            let voice = |id: &String| match service.name {
                "elevenlabs" if people.is_none() => before.iter().find(|v| v.id == *id).cloned().unwrap_or_else(|| person(id, None)),
                "elevenlabs" => person(id, people.as_ref()),
                _ => known(id),
            };
            lists.insert(service.name.into(), there.iter().map(voice).collect());
            let _ = serde_json::to_vec(&lists).map(|t| write(&folder().join("lists.json"), &t));
        }
    }
    lists.remove(service.name).unwrap_or_default()
}

/// The names of the voices that OpenRouter's list has for `model`.
fn of_model(models: &Value, model: &str) -> Vec<String> {
    let models = models["data"].as_array().map(Vec::as_slice).unwrap_or_default();
    let Some(m) = models.iter().find(|m| m["id"] == model) else { return Vec::new() };
    let ways = |v: &Value| v["output_modalities"].as_array().cloned().unwrap_or_default();
    let all = ways(m).into_iter().chain(m["endpoints"].as_array().into_iter().flatten().flat_map(ways));
    let voices = all.map(|w| w["supported_parameters"]["voice"]["values"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect::<Vec<_>>());
    voices.into_iter().find(|v| !v.is_empty()).unwrap_or_default()
}

/// Who `id` is, from ElevenLabs' own list (“George - Warm, Captivating
/// Storyteller”).
fn person(id: &str, people: Option<&Value>) -> Voice {
    let name = |v: &Value| v["name"].as_str().unwrap_or("").split(" - ").next().unwrap_or("").trim().to_owned();
    let all = people.and_then(|p| p["voices"].as_array()).map(Vec::as_slice).unwrap_or_default();
    let Some(v) = all.iter().find(|v| v["voice_id"] == id || name(v).eq_ignore_ascii_case(id)) else { return Voice { id: id.into(), called: crate::undo::capital(id), ..Voice::default() } };
    let who = match v["labels"]["gender"].as_str() {
        Some("male") => "man",
        Some("female") => "woman",
        Some("neutral" | "non-binary") => "neither",
        _ => "",
    };
    let label = |of: &str| v["labels"][of].as_str().unwrap_or("").replace('_', " ");
    Voice { id: id.into(), called: name(v), who: who.into(), how: label("descriptive"), accent: label("accent") }
}

/// Why this computer's voice speaks in a service's place.
#[derive(Debug, Clone, PartialEq)]
enum Why {
    Silent,
    /// Its key or the credit is no good.
    Refused(String),
    /// The day's budget is spent, or the month's.
    Spent(Which),
    /// It has no such voice any more.
    Gone(String),
}

impl Why {
    fn of(t: &Trouble) -> Why {
        match t.what {
            What::NoKey | What::Key | What::Credit => Why::Refused(t.to_string()),
            _ => Why::Silent,
        }
    }

    /// As Mike says it, and shows it in its window.
    fn told(&self, title: &str) -> String {
        match self {
            Why::Silent => format!("{title} isn't answering, so I speak with my own voice for now."),
            Why::Refused(why) => format!("{why} I speak with my own voice for now."),
            Why::Spent(Which::Month) => "This month's budget is spent, so I speak with my own voice for now.".into(),
            Why::Spent(_) => "Today's budget is spent, so I speak with my own voice for now.".into(),
            Why::Gone(voice) => format!("{title} no longer has the voice “{voice}”. I speak with my own voice for now."),
        }
    }
}

/// How long a service that failed is left alone, doubled each time.
const REST: Duration = Duration::from_secs(60);
const MOST_REST: Duration = Duration::from_secs(600);
/// The person is told the same again only when it has worked since, and not
/// within this time.
const AGAIN: Duration = Duration::from_secs(1800);

#[derive(Default)]
struct State {
    /// Who reads; none while that isn't known, or when the one chosen is
    /// gone.
    voice: Option<String>,
    /// The one chosen, when the service has it no more.
    gone: Option<String>,
    rests: Option<(Instant, Duration)>,
    told: Vec<(Why, Instant)>,
    /// What the voice of this computer is still to say of it.
    excuse: Option<String>,
    /// The last trouble, whole.
    trouble: Option<Trouble>,
}

type Tell = Box<dyn Fn(&str) + Send + Sync>;
type Budget = Box<dyn Fn() -> Option<Which> + Send + Sync>;

/// Has a service read aloud what Mike says.
pub struct Reader(Arc<Inner>);

struct Inner {
    service: &'static Service,
    /// Where it is; what is wrong with the settings that say so.
    server: Result<Server, Trouble>,
    state: Mutex<State>,
    /// Shows the person a sentence.
    tell: Tell,
    /// The budget that is spent, if one is.
    spent: Budget,
    /// It is only tried: who tries it says what goes wrong.
    trial: bool,
    /// Where Mike's own sentences are kept, and what is written down of each
    /// reading.
    kept: PathBuf,
    journal: fn(Entry),
    /// Those who ask OpenAI's open connection.
    asks: OnceLock<Sender<Ask>>,
}

/// What the thread with OpenAI's connection is asked.
enum Ask {
    Soon,
    Read(Box<Reading>),
}

impl Reader {
    /// The service that `s` chooses to speak for Mike, if it does. `tell`
    /// shows the person a sentence, and `spent` says which budget is spent.
    pub fn new(s: &Settings, tell: impl Fn(&str) + Send + Sync + 'static, spent: impl Fn() -> Option<Which> + Send + Sync + 'static) -> Option<Reader> {
        let service = Service::named(&s.feedback.voice_from)?;
        let chosen = service.chosen(s).map(str::to_owned);
        // The one chosen is asked for until the list says that it is gone;
        // with none chosen the list says who it is.
        let first = || Some(service.usual(&kept_lists().remove(service.name)?)?.id.clone());
        let reader = Reader::of(s, service, chosen.clone().or_else(|| service.usual.first().map(|v| (*v).into())).or_else(first), Box::new(tell), Box::new(spent), false);
        let (me, s) = (reader.0.clone(), s.clone());
        std::thread::spawn(move || {
            let before = kept_lists().remove(service.name).unwrap_or_default();
            let there = list(&s, service);
            {
                let mut state = me.state.lock().unwrap();
                match chosen {
                    Some(c) if !there.is_empty() && !there.iter().any(|v| v.id == c) => (state.voice, state.gone) = (None, Some(called(&before, &c))),
                    Some(_) => {}
                    None => state.voice = service.usual(&there).map(|v| v.id.clone()).or(state.voice.take()),
                }
            }
            me.forget_others();
        });
        Some(reader)
    }

    /// `service` with its voice `voice`, whatever the settings choose, to
    /// try it: what goes wrong is only in [`Reader::why`].
    pub fn trying(s: &Settings, service: &'static Service, voice: &str) -> Reader {
        let budget = (s.budget, Mutex::new(crate::cost::Ledger::open(s)));
        let spent = move || match crate::cost::check(&budget.0, &budget.1.lock().unwrap().spent(journal::now())) {
            crate::cost::Check::Refuse(over) => Some(over.budget),
            _ => None,
        };
        let voice = if voice == "default" { service.usual(&list(s, service)).map(|v| v.id.clone()) } else { Some(voice.to_owned()) };
        Reader::of(s, service, voice, Box::new(|_| ()), Box::new(spent), true)
    }

    fn of(s: &Settings, service: &'static Service, voice: Option<String>, tell: Tell, spent: Budget, trial: bool) -> Reader {
        let state = Mutex::new(State { voice, ..State::default() });
        Reader(Arc::new(Inner { service, server: Server::named(s, service.through), state, tell, spent, trial, kept: folder(), journal: journal::add, asks: OnceLock::new() }))
    }

    /// Why it didn't speak, if something went wrong, for the person.
    pub fn why(&self) -> Option<String> {
        let state = self.0.state.lock().unwrap();
        Some(match &state.told.last()?.0 {
            Why::Silent => state.trouble.as_ref()?.to_string(),
            Why::Refused(why) => why.clone(),
            Why::Spent(Which::Month) => "This month's budget is spent.".into(),
            Why::Spent(_) => "Today's budget is spent.".into(),
            Why::Gone(voice) => format!("{} no longer has the voice “{voice}”.", self.0.service.title),
        })
    }
}

impl Elsewhere for Reader {
    /// OpenAI's connection takes over a second to open.
    fn soon(&self) {
        if self.0.service.through == "openai" && !self.0.resting() {
            let _ = self.0.asks().send(Ask::Soon);
        }
    }

    fn read(&self, text: &str, lang: &str) -> Option<Receiver<Piece>> {
        let me = &self.0;
        if me.resting() {
            return None;
        }
        let (voice, gone) = {
            let state = me.state.lock().unwrap();
            (state.voice.clone(), state.gone.clone())
        };
        if let Some(gone) = gone {
            me.fail(Why::Gone(gone));
        }
        let voice = voice?;
        let text = figures::spoken(text, lang);
        let (to, pieces) = channel();
        let kept = retell::is_fixed(&text).then(|| me.kept_at(&voice, &text));
        if let Some(sound) = kept.as_ref().and_then(|f| std::fs::read(f).ok()).filter(|s| !s.is_empty()) {
            let _ = to.send(Piece::Sound(samples(&sound))).and_then(|()| to.send(Piece::End));
            return Some(pieces);
        }
        if let Some(which) = (me.spent)() {
            me.fail(Why::Spent(which));
            return None;
        }
        let reading = Box::new(Reading { me: me.clone(), text, voice, to, kept, began: Instant::now(), sound: Vec::new(), odd: None, samples: 0, left: false });
        if me.service.through == "openai" {
            let _ = me.asks().send(Ask::Read(reading));
        } else {
            std::thread::spawn(move || reading.over_http());
        }
        Some(pieces)
    }

    fn too_slow(&self) {
        self.0.failed(&Trouble::new(What::Slow, self.0.service.title, "no sound came in time"));
    }

    fn excuse(&self, lang: &str) -> Option<String> {
        let excuse = self.0.state.lock().unwrap().excuse.take()?;
        let code = retell::LANGUAGES.iter().map(|c| c.split('-').next().unwrap_or(c)).find(|c| *c == lang);
        Some(code.map_or(excuse.clone(), |c| retell::into(&excuse, retell::code(c, ""))))
    }

    fn loudness(&self) -> f32 {
        self.0.service.loudness
    }
}

impl Inner {
    /// Whether it is left alone now, having failed.
    fn resting(&self) -> bool {
        self.state.lock().unwrap().rests.is_some_and(|(since, long)| since.elapsed() < long)
    }

    /// The person is told why this computer's voice speaks, unless they were
    /// a moment ago.
    fn fail(&self, why: Why) {
        let said = why.told(self.service.title);
        {
            let mut state = self.state.lock().unwrap();
            if state.told.iter().any(|(w, _)| *w == why) {
                return;
            }
            state.told.push((why, Instant::now()));
            state.excuse = Some(said.clone());
        }
        (self.tell)(&said);
    }

    fn log(&self, what: &str) {
        if !self.trial {
            eprintln!("mike: {what}");
        }
    }

    /// The service failed: it is left alone for a while.
    fn failed(&self, t: &Trouble) {
        self.log(&format!("{} didn't speak: {}", self.service.title, t.whole()));
        {
            let mut state = self.state.lock().unwrap();
            let long = state.rests.map_or(REST, |(_, long)| (long * 2).min(MOST_REST));
            (state.rests, state.trouble) = (Some((Instant::now(), long)), Some(t.clone()));
        }
        self.fail(Why::of(t));
    }

    /// Where `text` is kept as `voice` reads it.
    fn kept_at(&self, voice: &str, text: &str) -> PathBuf {
        // (FNV-1a: the same for every build, and nobody chooses the texts.)
        let hash = [self.service.model, BRISK, text].join("\n").bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        self.kept.join(self.folder_of(voice)).join(format!("{hash:016x}.s16"))
    }

    fn folder_of(&self, voice: &str) -> String {
        format!("{}-{}", self.service.name, voice.replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
    }

    /// Only the sentences of the voice that speaks now are kept.
    fn forget_others(&self) {
        let Some(mine) = self.state.lock().unwrap().voice.as_deref().map(|v| self.folder_of(v)) else { return };
        for f in std::fs::read_dir(&self.kept).into_iter().flatten().flatten().filter(|f| f.path().is_dir() && f.file_name() != mine.as_str()) {
            // (Those this module makes, and nothing else.)
            if SERVICES.iter().any(|s| f.file_name().to_string_lossy().starts_with(&format!("{}-", s.name))) {
                let _ = std::fs::remove_dir_all(f.path());
            }
        }
    }

    /// The thread that has OpenAI's connection, begun when it is first asked.
    fn asks(self: &Arc<Inner>) -> &Sender<Ask> {
        self.asks.get_or_init(|| {
            let (asks, todo) = channel::<Ask>();
            // (Not this one's own: it would never end.)
            let me = Arc::downgrade(self);
            std::thread::spawn(move || {
                let mut line = None;
                loop {
                    // While it is open its pings are answered.
                    let ask = if line.is_some() { todo.recv_timeout(realtime::TEND) } else { todo.recv().map_err(|_| std::sync::mpsc::RecvTimeoutError::Disconnected) };
                    let Some(me) = me.upgrade() else { return };
                    match ask {
                        Ok(Ask::Soon) => {
                            if let Err(t) = me.open(&mut line) {
                                me.log(&format!("{} can't be reached to speak: {}", me.service.title, t.whole()));
                            }
                        }
                        Ok(Ask::Read(reading)) => reading.over(&mut line),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            if line.as_mut().is_some_and(|l: &mut realtime::Line| !l.tend()) {
                                line = None;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
            });
            asks
        })
    }

    /// Opens `line`, unless it is open.
    fn open(&self, line: &mut Option<realtime::Line>) -> Result<(), Trouble> {
        if line.as_mut().is_some_and(realtime::Line::tend) {
            return Ok(());
        }
        *line = None;
        let Some(voice) = self.state.lock().unwrap().voice.clone() else { return Ok(()) };
        *line = Some(realtime::Line::open(self.server.as_ref().map_err(Clone::clone)?, self.service.model, &voice)?);
        Ok(())
    }
}

/// A text that is being read by the service.
struct Reading {
    me: Arc<Inner>,
    text: String,
    voice: String,
    to: Sender<Piece>,
    /// Where it is kept once it is whole, if it is one of Mike's own.
    kept: Option<PathBuf>,
    began: Instant,
    /// What came, when it is to be kept; half a sample; how many there were.
    sound: Vec<u8>,
    odd: Option<u8>,
    samples: usize,
    /// Nobody listens any more: it was stopped, or took too long.
    left: bool,
}

fn no_sound(service: &Service) -> Trouble {
    format!("{} sent no sound", service.title).into()
}

/// 16-bit sound as Mike plays it.
fn samples(sound: &[u8]) -> Vec<f32> {
    sound.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect()
}

/// Whether two texts have the same words. (OpenAI writes down what it read
/// with marks of its own: “;” for “:”.)
fn same_words(a: &str, b: &str) -> bool {
    let words = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    words(a) == words(b)
}

impl Reading {
    /// More of its sound; whether somebody still listens.
    fn sound(&mut self, sound: &[u8]) -> bool {
        if self.kept.is_some() {
            self.sound.extend_from_slice(sound);
        }
        let mut all = self.odd.take().into_iter().chain(sound.iter().copied()).collect::<Vec<_>>();
        if all.len() % 2 == 1 {
            self.odd = all.pop();
        }
        self.samples += all.len() / 2;
        self.left = self.to.send(Piece::Sound(samples(&all))).is_err();
        !self.left
    }

    fn seconds(&self) -> f64 {
        self.samples as f64 / f64::from(ELSEWHERE_RATE)
    }

    /// It is over: `whole`, unless the person stopped it. `usage` is what the
    /// service says it cost; else that is reckoned, for all of the text, as
    /// a service may ask that for one that was stopped.
    fn ended(self, whole: bool, usage: Option<(Usage, f64)>) {
        let (characters, service) = (self.text.chars().count(), self.me.service);
        let seconds = if whole { self.seconds() } else { self.seconds().max(characters as f64 / 14.0) };
        let (usage, cost) = usage.unwrap_or_else(|| (Usage::default(), service.cost(characters, seconds)));
        let ms = self.began.elapsed().as_millis() as u64;
        (self.me.journal)(Entry {
            kind: Kind::Spoken,
            path: "voice".into(),
            model: Some(service.model.into()),
            who: Some(service.through.into()),
            calls: vec![ModelCall { model: service.model.into(), ms, usage, cost, ..ModelCall::default() }],
            ..Entry::default()
        });
        if !whole {
            return;
        }
        let mut state = self.me.state.lock().unwrap();
        (state.rests, state.trouble) = (None, None);
        state.told.retain(|(_, at)| at.elapsed() < AGAIN);
        drop(state);
        if let Some(file) = &self.kept
            && let Err(e) = write(file, &self.sound)
        {
            eprintln!("mike: {}: {e}", file.display());
        }
        let _ = self.to.send(Piece::End);
    }

    /// It failed. (Told before the voice hears of it, which says why.)
    fn failed(self, t: &Trouble) {
        // It names the voice it doesn't have.
        let why = t.whole().to_lowercase();
        if matches!(t.what, What::Other | What::Model) && why.contains("voice") && why.contains(&self.voice.to_lowercase()) {
            self.me.log(&t.whole());
            let mut state = self.me.state.lock().unwrap();
            let name = called(&kept_lists().remove(self.me.service.name).unwrap_or_default(), &self.voice);
            (state.voice, state.gone, state.trouble) = (None, Some(name.clone()), Some(t.clone()));
            drop(state);
            self.me.fail(Why::Gone(name));
        } else {
            self.me.failed(t);
        }
        let to = self.to.clone();
        if self.samples > 0 {
            self.ended(false, None);
        }
        let _ = to.send(Piece::Failed);
    }

    /// Asks a service at OpenRouter.
    fn over_http(mut self) {
        match self.asked() {
            // (Nobody hears one that broke off after a stop.)
            Ok(whole) => self.ended(whole, None),
            Err(t) => self.failed(&t),
        }
    }

    /// Whether all of it was read; false when the person stopped it.
    fn asked(&mut self) -> Result<bool, Trouble> {
        let (service, server) = (self.me.service, self.me.server.clone()?);
        let key = server.key()?.unwrap_or_default();
        // Only companies that neither keep nor learn from what they are sent.
        let mut body = json!({"model": service.model, "input": self.text, "voice": self.voice, "response_format": "pcm", "provider": {"zdr": true, "data_collection": "deny"}});
        if service.name == "gemini" {
            body["instructions"] = BRISK.into();
        }
        let body = body.to_string();
        let ask = || {
            let request = responses::agent(&server).post(server.under("audio/speech")).config().timeout_global(Some(Duration::from_secs(120))).build();
            request.header("content-type", "application/json").header("authorization", format!("Bearer {key}")).send(body.as_bytes())
        };
        // (Over a new connection when the server had let go of the old one.)
        let reply = ask().or_else(|e| if responses::hung_up(&e) { ask() } else { Err(e) }).map_err(|e| Trouble::unreached(&server, &e))?;
        if !reply.status().is_success() {
            let status = reply.status().as_u16();
            return Err(Trouble::refused(&server, service.model, status, &reply.into_body().read_to_string().unwrap_or_default()));
        }
        let kind = reply.headers().get("content-type").and_then(|t| t.to_str().ok()).unwrap_or("").to_owned();
        let rate = kind.split_once("rate=").map(|(_, r)| r.split(';').next().unwrap_or(r).trim().to_owned());
        if rate.as_ref().is_some_and(|r| *r != ELSEWHERE_RATE.to_string()) || kind.starts_with("application/json") {
            return Err(format!("{} sent {kind} and not the sound Mike plays", service.title).into());
        }
        let mut from = reply.into_body().into_reader();
        let mut some = vec![0; 1 << 14];
        loop {
            match from.read(&mut some) {
                Ok(0) if self.samples == 0 => return Err(no_sound(service)),
                Ok(0) => return Ok(true),
                Ok(n) if self.sound(&some[..n]) => {}
                Ok(_) => return Ok(false),
                Err(e) => return Err(Trouble::broke(&server, &e)),
            }
        }
    }

    /// Asks OpenAI, over a connection that stays open.
    fn over(mut self, line: &mut Option<realtime::Line>) {
        // (One that turns out to be closed is opened again, once.)
        for again in [true, false] {
            let was_open = line.is_some();
            let me = self.me.clone();
            if let Err(t) = me.open(line) {
                return self.failed(&t);
            }
            let Some(l) = line.as_mut() else { return };
            let text = self.text.clone();
            match l.read(&text, BRISK, &mut |sound| self.sound(sound)) {
                Ok(read) => {
                    // What it says it read isn't always what is heard, but
                    // another text is never kept.
                    if read.words.as_deref().is_some_and(|w| !same_words(w, &text)) {
                        self.kept = None;
                    }
                    if read.whole && self.samples == 0 {
                        return self.failed(&no_sound(me.service));
                    }
                    return self.ended(read.whole, read.usage);
                }
                // (What goes wrong after that is nobody's trouble.)
                Err(_) if self.left => {
                    *line = None;
                    return self.ended(false, None);
                }
                Err(t) => {
                    *line = None;
                    if !(again && was_open && self.samples == 0 && t.what == What::Network) {
                        return self.failed(&t);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc::RecvTimeoutError;

    use super::*;
    use crate::journal::tests::Scratch;

    /// What the readings of these tests cost.
    static WRITTEN: Mutex<Vec<(String, f64)>> = Mutex::new(Vec::new());

    fn written(e: Entry) {
        assert!(e.said.is_empty() && e.kind == Kind::Spoken);
        WRITTEN.lock().unwrap().push((e.model.unwrap(), e.calls[0].cost));
    }

    /// Whether a reading of `model` cost about `dollars`.
    fn cost(model: &str, dollars: f64) -> bool {
        let all = WRITTEN.lock().unwrap().clone();
        let found = all.iter().any(|(m, d)| m == model && (d - dollars).abs() < dollars * 0.01);
        println!("{all:?}");
        found
    }

    /// `service` at `port` of this computer, and what the person was shown.
    fn reader(service: &str, voice: &str, port: u16, kept: &Path) -> (Reader, Arc<Mutex<Vec<String>>>) {
        let (service, shown) = (Service::named(service).unwrap(), Arc::<Mutex<Vec<String>>>::default());
        let state = Mutex::new(State { voice: Some(voice.into()), ..State::default() });
        let server = Server { name: "stand-in".into(), title: "OpenRouter".into(), base: format!("http://127.0.0.1:{port}"), var: None, file: None, needs_key: false, free: false };
        let tell = { let shown = shown.clone(); move |said: &str| shown.lock().unwrap().push(said.to_owned()) };
        let inner = Inner { service, server: Ok(server), state, tell: Box::new(tell), spent: Box::new(|| None), trial: false, kept: kept.to_owned(), journal: written, asks: OnceLock::new() };
        (Reader(Arc::new(inner)), shown)
    }

    /// A server that gives `replies`, one for each request, and what it was
    /// asked.
    fn serve(replies: Vec<Vec<u8>>) -> (u16, Receiver<Value>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, (tx, asked)) = (listener.local_addr().unwrap().port(), channel());
        std::thread::spawn(move || {
            for (reply, stream) in replies.into_iter().zip(listener.incoming()) {
                let mut stream = BufReader::new(stream.unwrap());
                let (mut line, mut length) = (String::new(), 0);
                while stream.read_line(&mut line).is_ok_and(|n| n > 2) {
                    length = line.to_lowercase().strip_prefix("content-length:").map_or(length, |n| n.trim().parse().unwrap());
                    line.clear();
                }
                let mut body = vec![0; length];
                stream.read_exact(&mut body).unwrap();
                let _ = tx.send(serde_json::from_slice(&body).unwrap());
                let _ = stream.get_mut().write_all(&reply);
            }
        });
        (port, asked)
    }

    fn sound(samples: usize) -> Vec<u8> {
        (0..samples).flat_map(|i| (((i % 100) as i16 - 50) * 300).to_le_bytes()).collect()
    }

    fn spoken(sound: &[u8], length: usize) -> Vec<u8> {
        [format!("HTTP/1.1 200 OK\r\ncontent-type: audio/pcm;rate=24000;channels=1\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n").as_bytes(), sound].concat()
    }

    fn refused(status: u16, body: &str) -> Vec<u8> {
        format!("HTTP/1.1 {status} No\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).into_bytes()
    }

    /// The samples that come, and whether it ended well.
    fn all(pieces: &Receiver<Piece>) -> (Vec<f32>, bool) {
        let mut heard = Vec::new();
        loop {
            match pieces.recv_timeout(Duration::from_secs(5)) {
                Ok(Piece::Sound(s)) => heard.extend(s),
                Ok(Piece::End) => return (heard, true),
                Ok(Piece::Failed) => return (heard, false),
                Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout) => panic!("no end came"),
            }
        }
    }

    #[test]
    fn the_same_words_are_the_same_text() {
        assert!(same_words("I stopped listening; nobody ended it.", "I stopped listening: nobody ended it."));
        assert!(!same_words("Okay. I heard nobody speak.", "I heard nobody speak."));
    }

    #[test]
    fn a_text_is_read_and_mikes_own_sentences_are_kept() {
        let scratch = Scratch::new("voices-read");
        let whole = spoken(&sound(48_000), 96_000);
        let (port, asked) = serve(vec![whole.clone(), whole.clone(), whole]);
        let (reader, shown) = reader("gemini", "Puck", port, &scratch.0);
        let (heard, ended) = all(&reader.read("It costs €1,249.", "en").unwrap());
        assert!(ended && heard.len() == 48_000 && (heard[0] + 50.0 * 300.0 / 32768.0).abs() < 1e-4);
        let ask = asked.recv().unwrap();
        assert_eq!((ask["input"].as_str(), ask["voice"].as_str()), (Some("It costs one thousand two hundred forty-nine euros."), Some("Puck")));
        // Only to a company that keeps nothing.
        assert_eq!(ask["provider"], json!({"zdr": true, "data_collection": "deny"}));
        assert!(ask["instructions"].as_str().unwrap().contains("American") && ask["response_format"] == "pcm");
        // (Two seconds of sound, and the 51 characters.)
        assert!(cost("google/gemini-3.8-flash-lite-tts", 2.0 * 25.0 * 12e-6 + 51.0 / 4.0 * 1e-6));
        // One of Mike's own is asked for once, and one of the person's
        // isn't kept.
        for _ in 0..3 {
            assert_eq!(all(&reader.read("I heard nobody speak.", "en").unwrap()).0.len(), 48_000);
        }
        assert_eq!(asked.recv().unwrap()["input"], "I heard nobody speak.");
        assert!(asked.recv_timeout(Duration::from_millis(100)).is_err());
        assert_eq!(std::fs::read_dir(scratch.0.join("gemini-Puck")).unwrap().count(), 1);
        assert!(shown.lock().unwrap().is_empty() && reader.excuse("en").is_none() && reader.why().is_none());
    }

    #[test]
    fn a_service_that_fails_rests_and_the_person_is_told_once() {
        let scratch = Scratch::new("voices-fails");
        let key = refused(401, r#"{"error": {"message": "No auth credentials found", "code": 401}}"#);
        let half = spoken(&sound(12_001), 96_000);
        let (port, _asked) = serve(vec![key.clone(), key, half.clone(), half]);
        let (reader, shown) = reader("elevenlabs", "george", port, &scratch.0);
        let again = || reader.0.state.lock().unwrap().rests = None;
        assert!(!all(&reader.read("Hello there.", "nl").unwrap()).1);
        assert!(reader.read("Hello there.", "nl").is_none(), "it rests");
        assert_eq!(reader.excuse("nl").unwrap(), "OpenRouter accepteert deze sleutel niet meer. Ik spreek voorlopig met mijn eigen stem.");
        assert_eq!(*shown.lock().unwrap(), ["OpenRouter doesn't take this key any more. I speak with my own voice for now."]);
        assert_eq!(reader.why().unwrap(), "OpenRouter doesn't take this key any more.");
        again();
        assert!(!all(&reader.read("Hello there.", "nl").unwrap()).1);
        assert_eq!(reader.excuse("nl"), None, "it was told");
        // It breaks off: another trouble.
        again();
        let (heard, ended) = all(&reader.read("Hello there.", "ja").unwrap());
        assert!(!ended && heard.len() == 12_001);
        assert_eq!(reader.excuse("ja").unwrap(), "ElevenLabsから応答がないので、しばらくは自分の声で話します。");
        assert!(cost("elevenlabs/eleven-v4-turbo", 12.0 * 0.04 / 1000.0));
        again();
        reader.0.state.lock().unwrap().rests = Some((Instant::now() - REST * 2, REST));
        assert!(!all(&reader.read("Hello there.", "en").unwrap()).1);
        assert_eq!(reader.0.state.lock().unwrap().rests.unwrap().1, REST * 2, "it rests longer each time");
        assert_eq!(shown.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_voice_that_is_gone_is_named() {
        let scratch = Scratch::new("voices-gone");
        let (port, _asked) = serve(vec![refused(400, r#"{"error": {"message": "Voice will isn't available for elevenlabs/eleven-v4-turbo", "code": 400}}"#)]);
        let (reader, shown) = reader("elevenlabs", "will", port, &scratch.0);
        assert!(!all(&reader.read("Hello there.", "en").unwrap()).1);
        assert_eq!(*shown.lock().unwrap(), ["ElevenLabs no longer has the voice “Will”. I speak with my own voice for now."]);
        assert_eq!(reader.why().unwrap(), "ElevenLabs no longer has the voice “Will”.");
        assert!(reader.read("Hello there.", "en").is_none() && reader.excuse("en").is_some());
        assert!(reader.read("Hello there.", "en").is_none() && reader.excuse("en").is_none() && shown.lock().unwrap().len() == 1);
    }

    #[test]
    fn a_spent_budget_asks_nobody() {
        let scratch = Scratch::new("voices-spent");
        let (mut reader, shown) = reader("openai", "cedar", 9, &scratch.0);
        Arc::get_mut(&mut reader.0).unwrap().spent = Box::new(|| Some(Which::Day));
        assert!(reader.read("Hello there.", "en").is_none() && reader.read("And more.", "en").is_none());
        assert_eq!(*shown.lock().unwrap(), ["Today's budget is spent, so I speak with my own voice for now."]);
        assert!(reader.0.asks.get().is_none() && reader.why().unwrap() == "Today's budget is spent.");
    }

    /// OpenAI's side of a session: what it is asked, and the sound of
    /// `seconds` for each text, until it is told to stop.
    fn session(stream: TcpStream, asked: &Sender<Value>, seconds: usize, texts: usize) {
        use base64::Engine as _;
        use tungstenite::Message;
        let mut ws = tungstenite::accept(stream).unwrap();
        let next = |ws: &mut tungstenite::WebSocket<TcpStream>| loop {
            match ws.read() {
                Ok(Message::Text(t)) => return serde_json::from_str::<Value>(t.as_str()).ok(),
                Ok(_) => {}
                Err(_) => return None,
            }
        };
        let say = |ws: &mut tungstenite::WebSocket<TcpStream>, what: Value| ws.send(Message::text(what.to_string()));
        asked.send(next(&mut ws).unwrap()).unwrap();
        say(&mut ws, json!({"type": "session.updated"})).unwrap();
        for _ in 0..texts {
            let Some(ask) = next(&mut ws) else { return };
            let text = ask["response"]["input"][0]["content"][0]["text"].clone();
            asked.send(ask).unwrap();
            ws.get_ref().set_read_timeout(Some(Duration::from_millis(20))).unwrap();
            let (mut said, mut status) = (0, "completed");
            while said < seconds * 10 {
                say(&mut ws, json!({"type": "response.output_audio.delta", "delta": base64::prelude::BASE64_STANDARD.encode(sound(2400))})).unwrap();
                said += 1;
                if let Ok(Message::Text(t)) = ws.read() {
                    asked.send(serde_json::from_str(t.as_str()).unwrap()).unwrap();
                    status = "cancelled";
                    break;
                }
            }
            ws.get_ref().set_read_timeout(None).unwrap();
            let usage = json!({"input_tokens": 100, "output_tokens": said * 2 + 10, "output_token_details": {"audio_tokens": said * 2, "text_tokens": 10}});
            say(&mut ws, json!({"type": "response.output_audio_transcript.done", "transcript": text})).unwrap();
            say(&mut ws, json!({"type": "response.done", "response": {"status": status, "usage": usage}})).unwrap();
        }
        // (The connection goes, as OpenAI's does after an hour.)
    }

    #[test]
    fn openai_reads_over_one_connection_until_it_is_stopped() {
        let scratch = Scratch::new("voices-openai");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, asked) = channel();
        std::thread::spawn(move || {
            for (stream, (seconds, texts)) in listener.incoming().zip([(1, 2), (60, 1), (1, 1)]) {
                session(stream.unwrap(), &tx, seconds, texts);
            }
        });
        let (reader, shown) = reader("openai", "cedar", port, &scratch.0);
        reader.soon();
        let begun = asked.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((begun["type"].as_str(), begun["session"]["audio"]["output"]["voice"].as_str()), (Some("session.update"), Some("cedar")));
        for text in ["Hello there.", "I heard nobody speak."] {
            let (heard, ended) = all(&reader.read(text, "en").unwrap());
            assert!(ended && heard.len() == 24_000);
            let ask = asked.recv().unwrap();
            assert!(ask["response"]["input"][0]["content"][0]["text"] == text && ask["response"]["conversation"] == "none", "{ask}");
        }
        assert!(cost("gpt-realtime-2.1-mini", (100.0 * 0.6 + 10.0 * 2.4 + 20.0 * 20.0) / 1e6));
        assert_eq!(all(&reader.read("I heard nobody speak.", "en").unwrap()).0.len(), 24_000, "it was kept");
        // Its connection has gone by now: a new one is opened. Nobody
        // listens after a while, and it is told so.
        let pieces = reader.read("A long story.", "en").unwrap();
        assert!(matches!(pieces.recv_timeout(Duration::from_secs(5)), Ok(Piece::Sound(_))));
        drop(pieces);
        assert_eq!(asked.recv().unwrap()["type"], "session.update");
        assert_eq!(asked.recv().unwrap()["type"], "response.create");
        assert_eq!(asked.recv_timeout(Duration::from_secs(5)).unwrap()["type"], "response.cancel");
        assert!(all(&reader.read("And on.", "en").unwrap()).1);
        assert!(shown.lock().unwrap().is_empty());
    }

    /// One that is given up isn't asked again, and has failed once.
    #[test]
    fn a_service_that_was_too_slow_is_let_go() {
        let scratch = Scratch::new("voices-slow");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, came) = channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut ws = tungstenite::accept(stream.unwrap()).unwrap();
                ws.read().unwrap();
                ws.send(tungstenite::Message::text(r#"{"type": "session.updated"}"#)).unwrap();
                // It takes the text and the stop, and hangs up.
                let _ = (ws.read(), ws.read());
                tx.send(()).unwrap();
            }
        });
        let (reader, shown) = reader("openai", "cedar", port, &scratch.0);
        let pieces = reader.read("Hello there.", "en").unwrap();
        assert!(matches!(pieces.recv_timeout(Duration::from_millis(500)), Ok(Piece::Sound(s)) if s.is_empty()));
        reader.too_slow();
        drop(pieces);
        came.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(came.recv_timeout(Duration::from_millis(500)).is_err(), "it was asked again");
        assert_eq!((reader.0.state.lock().unwrap().rests.unwrap().1, shown.lock().unwrap().len()), (REST, 1));
    }

    #[test]
    fn nobody_there_is_no_answer() {
        let scratch = Scratch::new("voices-nobody");
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        for service in ["openai", "gemini"] {
            let (reader, shown) = reader(service, "Puck", port, &scratch.0);
            assert!(!all(&reader.read("Hello there.", "en").unwrap()).1);
            assert!(shown.lock().unwrap()[0].ends_with("isn't answering, so I speak with my own voice for now."), "{shown:?}");
        }
    }

    /// What the settings say of the costs is what Mike counts, about.
    #[test]
    fn a_hundred_replies_cost_what_is_said() {
        for s in &SERVICES {
            let counted = 100.0 * s.cost(80, 5.0);
            assert!((counted - s.hundred).abs() < 0.1 * s.hundred, "{}: {counted}", s.name);
        }
    }

    #[test]
    fn the_lists_say_who_there_is() {
        let models = json!({"data": [
            {"id": "elevenlabs/eleven-v4", "output_modalities": [{"supported_parameters": {"voice": {"values": ["other"]}}}]},
            {"id": "elevenlabs/eleven-v4-turbo", "output_modalities": [{"type": "speech", "supported_parameters": {"voice": {"type": "enum", "values": ["george", "x9Kq"]}}}]},
            {"id": "google/gemini-3.8-flash-lite-tts", "endpoints": [{"output_modalities": [{"supported_parameters": {"voice": {"values": ["Zephyr", "Puck", "Novum"]}}}]}]},
        ]});
        assert_eq!(of_model(&models, "elevenlabs/eleven-v4-turbo"), ["george", "x9Kq"]);
        let gemini: Vec<Voice> = of_model(&models, "google/gemini-3.8-flash-lite-tts").iter().map(|v| known(v)).collect();
        assert_eq!((gemini[1].who.as_str(), gemini[1].how.as_str()), ("man", "upbeat"));
        assert_eq!((gemini[2].called.as_str(), gemini[2].who.as_str()), ("Novum", ""));
        assert_eq!(Service::named("gemini").unwrap().usual(&gemini).unwrap().id, "Puck");
        // A man where none is named, an American one first; else the first.
        let eleven = Service::named("elevenlabs").unwrap();
        assert_eq!(eleven.usual(&gemini).unwrap().id, "Puck");
        let of = |who: &str, accent: &str| Voice { id: format!("{who} {accent}"), who: who.into(), accent: accent.into(), ..Voice::default() };
        assert_eq!(eleven.usual(&[of("woman", "american"), of("man", "british"), of("man", "american")]).unwrap().id, "man american");
        assert_eq!(eleven.usual(&[of("", "a"), of("", "b")]).unwrap().id, " a");
        let people = json!({"voices": [{"voice_id": "a", "name": "George - Warm, Captivating", "labels": {"gender": "male", "descriptive": "very_mature", "accent": "british"}}, {"voice_id": "x9Kq", "name": "Ada", "labels": {"gender": "female"}}]});
        assert_eq!(person("george", Some(&people)), Voice { id: "george".into(), called: "George".into(), who: "man".into(), how: "very mature".into(), accent: "british".into() });
        assert_eq!(person("x9Kq", Some(&people)).called, "Ada");
        assert_eq!(person("will", None).called, "Will");
        assert_eq!(GEMINI.split(", ").count(), 30);
        assert!(GEMINI.split(", ").all(|v| v.split(' ').count() == 3 && ["man", "woman"].contains(&v.split(' ').nth(1).unwrap())));
    }
}
