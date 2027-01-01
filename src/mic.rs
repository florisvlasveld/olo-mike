//! The microphone, through PipeWire: a capture stream from the source
//! `listen.microphone` names, or the default one (Olo's voice service's
//! processed one when it runs: echo cancelled, noise suppressed, level
//! evened out), asking for 16 kHz mono
//! f32, which PipeWire converts to. The stream is there from the start of a
//! recording until Mike lets go of the microphone ([`Mic::let_go`]), so a
//! Mike that waits for the key wakes for nothing, and holds on to nothing:
//! Olo's voice service keeps the microphone open for anything linked to it,
//! active or not, and a Bluetooth headset with an open microphone is in call
//! mode, in which music sounds as on a telephone and its button doesn't play
//! or pause. When Mike listens to its name or to anything, it records all
//! the time and takes the sound out as it comes ([`Mic::take`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::{properties::properties, spa};

use crate::sound::RATE;

enum Msg {
    /// Linked to the microphone, if it wasn't, and its sound comes in.
    Start,
    /// No sound comes in, but the link stays.
    Stop,
    /// The link goes.
    LetGo,
    Quit,
}

/// The sound of a recording, for who listens along on another thread while
/// Mike works out what to do ([`crate::patience`]).
#[derive(Clone)]
pub struct Along {
    tx: pw::channel::Sender<Msg>,
    recording: Arc<AtomicBool>,
    heard: Arc<Mutex<Vec<f32>>>,
}

impl Along {
    /// The sound after the first `from` samples of it.
    pub fn since(&self, from: usize) -> Vec<f32> {
        self.heard.lock().unwrap().get(from..).map(<[f32]>::to_vec).unwrap_or_default()
    }

    /// Ends the recording, as [`Mic::stop`] does.
    pub fn stop(&self) {
        self.recording.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Stop);
    }
}

pub struct Mic {
    tx: pw::channel::Sender<Msg>,
    recording: Arc<AtomicBool>,
    heard: Arc<Mutex<Vec<f32>>>,
    /// Woken as sound comes in, for [`Mic::next`].
    came: Arc<Condvar>,
    /// When the first sound of a recording came, to see how long the stream
    /// takes to start.
    first: Arc<Mutex<Option<Instant>>>,
    /// What the speakers play is taken out of the sound.
    echo_free: Arc<AtomicBool>,
    /// What the microphone is called.
    called: Arc<Mutex<Option<String>>>,
    /// The source it was told to record from isn't there now.
    away: Arc<AtomicBool>,
    /// The microphone is a Bluetooth headset's, which isn't in call mode.
    asleep: Arc<AtomicBool>,
    /// It has been linked since it was last let go of.
    held: bool,
    started: Instant,
    thread: Option<JoinHandle<()>>,
}

impl Mic {
    /// Opens the source named `source` (a PipeWire node's name), or the
    /// default one with `None`. A source named that isn't there gives no
    /// sound until it is ([`Mic::is_away`]): Mike never listens to another
    /// microphone instead.
    pub fn open(source: Option<&str>) -> Result<Mic, String> {
        let (tx, rx) = pw::channel::channel::<Msg>();
        let recording = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let came = Arc::new(Condvar::new());
        let first = Arc::new(Mutex::new(None));
        let echo_free = Arc::new(AtomicBool::new(false));
        let called = Arc::new(Mutex::new(None));
        let away = Arc::new(AtomicBool::new(false));
        let asleep = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("mike-mic".into())
            .spawn({
                let (recording, heard, came, first, echo_free, called, away, asleep) = (recording.clone(), heard.clone(), came.clone(), first.clone(), echo_free.clone(), called.clone(), away.clone(), asleep.clone());
                let source = source.map(str::to_owned);
                move || {
                    if let Err(e) = run(source, rx, recording, heard, came, first, echo_free, called, away, asleep, &ready_tx) {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "PipeWire didn't answer in 5 s".to_owned())??;
        Ok(Mic { tx, recording, heard, came, first, echo_free, called, away, asleep, held: false, started: Instant::now(), thread: Some(thread) })
    }

    /// Starts a recording.
    pub fn start(&mut self) {
        self.heard.lock().unwrap().clear();
        *self.first.lock().unwrap() = None;
        self.started = Instant::now();
        self.recording.store(true, Ordering::Release);
        self.held = true;
        let _ = self.tx.send(Msg::Start);
    }

    /// Lets go of the microphone, until the next recording.
    pub fn let_go(&mut self) {
        if !self.is_recording() && std::mem::take(&mut self.held) {
            let _ = self.tx.send(Msg::LetGo);
        }
    }

    /// Whether the microphone is Mike's still, recording or not.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Whether the microphone is a Bluetooth headset's that is in music mode:
    /// it takes a second or more to hear something once a recording starts,
    /// and gives silence until then.
    pub fn is_asleep(&self) -> bool {
        self.asleep.load(Ordering::Acquire)
    }

    /// The sound after the first `from` samples of this recording, once there
    /// is some, or empty after `within`.
    pub fn next(&self, from: usize, within: Duration) -> Vec<f32> {
        let heard = self.heard.lock().unwrap();
        let (heard, _) = self.came.wait_timeout_while(heard, within, |h| h.len() <= from).unwrap();
        heard.get(from..).map(<[f32]>::to_vec).unwrap_or_default()
    }

    /// The sound that came since it was last taken, once there are `least`
    /// samples, or what there is after `within`.
    pub fn take(&self, least: usize, within: Duration) -> Vec<f32> {
        let heard = self.heard.lock().unwrap();
        let (mut heard, _) = self.came.wait_timeout_while(heard, within, |h| h.len() < least).unwrap();
        std::mem::take(&mut *heard)
    }

    /// The sound as it comes, for another thread.
    pub fn along(&self) -> Along {
        Along { tx: self.tx.clone(), recording: self.recording.clone(), heard: self.heard.clone() }
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Acquire)
    }

    /// Whether Mike's own voice is taken out of what it records: the sound
    /// comes from Olo's voice service, which now cancels echo.
    pub fn cancels_echo(&self) -> bool {
        self.echo_free.load(Ordering::Acquire)
    }

    /// What the person's desktop calls the microphone Mike hears, the one
    /// behind Olo's voice service when it comes from there.
    pub fn called(&self) -> Option<String> {
        self.called.lock().unwrap().clone()
    }

    /// Whether the microphone it was told to use isn't connected.
    pub fn is_away(&self) -> bool {
        self.away.load(Ordering::Acquire)
    }

    /// How long after its start this recording brought its first sound, once
    /// it has.
    pub fn began(&self) -> Option<Duration> {
        self.first.lock().unwrap().map(|t| t.duration_since(self.started))
    }

    /// Ends the recording: what was heard, and how long the stream took to
    /// bring its first sound.
    pub fn stop(&mut self) -> (Vec<f32>, Option<u64>) {
        self.recording.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Stop);
        let sound = std::mem::take(&mut *self.heard.lock().unwrap());
        (sound, self.began().map(|d| d.as_millis() as u64))
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    source: Option<String>,
    rx: pw::channel::Receiver<Msg>,
    recording: Arc<AtomicBool>,
    heard: Arc<Mutex<Vec<f32>>>,
    came: Arc<Condvar>,
    first: Arc<Mutex<Option<Instant>>>,
    echo_free: Arc<AtomicBool>,
    called: Arc<Mutex<Option<String>>>,
    away: Arc<AtomicBool>,
    asleep: Arc<AtomicBool>,
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(|e| e.to_string())?;
    let core = context.connect_rc(None).map_err(|e| format!("can't reach PipeWire: {e}"))?;
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Communication",
        *pw::keys::NODE_NAME => "mike",
        *pw::keys::NODE_DESCRIPTION => "Mike",
        // 20 ms a buffer: the end of a command comes soon after the key.
        *pw::keys::NODE_LATENCY => "320/16000",
    };
    if let Some(source) = &source {
        props.insert(*pw::keys::TARGET_OBJECT, source.as_str());
        // (Lingering, it waits for that one, and is linked to it again.)
        props.insert("node.dont-fallback", "true");
        props.insert("node.linger", "true");
        props.insert("node.dont-move", "true");
    }
    // (Until it is seen.)
    away.store(source.is_some(), Ordering::Release);
    let named = source.clone();
    let is_away = {
        let source = source.clone();
        move |graph: &Graph| source.as_ref().is_some_and(|s| !graph.nodes.values().any(|n| n == s))
    };
    let stream = pw::stream::StreamRc::new(core.clone(), "Mike", props).map_err(|e| e.to_string())?;
    let _listener = stream
        .add_local_listener_with_user_data(())
        .process(move |stream, _| {
            let Some(mut buffer) = stream.dequeue_buffer() else { return };
            if !recording.load(Ordering::Acquire) {
                return;
            }
            let data = &mut buffer.datas_mut()[0];
            let (size, offset) = (data.chunk().size() as usize, data.chunk().offset() as usize);
            let Some(bytes) = data.data() else { return };
            let end = (offset + size).min(bytes.len());
            // SAFETY: f32 has no invalid bit patterns.
            let (_, samples, _) = unsafe { bytes[offset.min(end)..end].align_to::<f32>() };
            if !samples.is_empty() {
                first.lock().unwrap().get_or_insert_with(Instant::now);
                heard.lock().unwrap().extend_from_slice(samples);
                came.notify_all();
            }
        })
        .state_changed(move |_, _, _, new| {
            if let pw::stream::StreamState::Error(why) = new {
                eprintln!("mike: no sound from the microphone{}: {why}", source.as_deref().map(|s| format!(" “{s}” (listen.microphone)")).unwrap_or_default());
            }
        })
        .register()
        .map_err(|e| e.to_string())?;
    let format = format_param()?;
    let connect = {
        let stream = stream.clone();
        move || -> Result<(), String> {
            let mut params = [pw::spa::pod::Pod::from_bytes(&format).ok_or("format")?];
            stream
                .connect(spa::utils::Direction::Input, None, pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS, &mut params)
                .map_err(|e| e.to_string())
        }
    };
    // Which nodes there are and what feeds Mike, to know about echo.
    let registry = core.get_registry_rc().map_err(|e| e.to_string())?;
    let graph = Rc::new(RefCell::new(Graph::default()));
    let me = Rc::new(Cell::new(None));
    let _graph = registry
        .add_listener_local()
        .global({
            let (graph, stream, me, echo_free, called, away, is_away) = (graph.clone(), stream.clone(), me.clone(), echo_free.clone(), called.clone(), away.clone(), is_away.clone());
            let (asleep, named) = (asleep.clone(), named.clone());
            move |g| {
                let Some(props) = g.props else { return };
                let number = |k: &str| props.get(k).and_then(|v| v.parse().ok());
                match g.type_ {
                    pw::types::ObjectType::Node => {
                        let name = props.get("node.name").unwrap_or_default();
                        graph.borrow_mut().nodes.insert(g.id, name.to_owned());
                        graph.borrow_mut().called.insert(g.id, props.get("node.description").unwrap_or(name).to_owned());
                    }
                    pw::types::ObjectType::Link => {
                        if let (Some(from), Some(to)) = (number("link.output.node"), number("link.input.node")) {
                            graph.borrow_mut().links.insert(g.id, (from, to));
                        }
                    }
                    _ => return,
                }
                away.store(is_away(&graph.borrow()), Ordering::Release);
                me.set(Some(stream.node_id()));
                asleep.store(graph.borrow_mut().is_asleep(stream.node_id(), named.as_deref()), Ordering::Release);
                echo_free.store(graph.borrow().echo_free(stream.node_id()), Ordering::Release);
                // (The last one known stays while nothing is linked.)
                if let Some(name) = graph.borrow().microphone(stream.node_id()) {
                    *called.lock().unwrap() = Some(name.to_owned());
                }
            }
        })
        .global_remove(move |id| {
            let mut graph = graph.borrow_mut();
            graph.called.remove(&id);
            if graph.nodes.remove(&id).is_some() | graph.links.remove(&id).is_some() {
                echo_free.store(me.get().is_some_and(|me| graph.echo_free(me)), Ordering::Release);
                away.store(is_away(&graph), Ordering::Release);
                asleep.store(graph.is_asleep(me.get().unwrap_or(pw::constants::ID_ANY), named.as_deref()), Ordering::Release);
            }
        })
        .register();
    let _rx = rx.attach(mainloop.loop_(), {
        let (mainloop, stream) = (mainloop.clone(), stream.clone());
        move |msg| match msg {
            Msg::Start => match stream.state() {
                was @ (pw::stream::StreamState::Unconnected | pw::stream::StreamState::Error(_)) => {
                    if was != pw::stream::StreamState::Unconnected {
                        let _ = stream.disconnect();
                    }
                    if let Err(e) = connect() {
                        eprintln!("mike: no sound from the microphone: {e}");
                    }
                }
                _ => {
                    let _ = stream.set_active(true);
                }
            },
            Msg::Stop => {
                let _ = stream.set_active(false);
            }
            Msg::LetGo => {
                let _ = stream.disconnect();
            }
            Msg::Quit => mainloop.quit(),
        }
    });
    // (Ready once all that is there now has been named.)
    let named = core.sync(0).map_err(|e| e.to_string())?;
    let _core = core
        .add_listener_local()
        .done({
            let ready = ready.clone();
            move |id, seq| {
                if id == pw::core::PW_ID_CORE && seq == named {
                    let _ = ready.send(Ok(()));
                }
            }
        })
        .register();
    mainloop.run();
    Ok(())
}

/// Olo's voice service's microphone, and the node through which it hears
/// what the speakers play, there only while it cancels echo
/// (`apps/voice/src/engine.rs` in Olo).
const VOICE_SERVICE: &str = "olo_voice";
const ECHO_REFERENCE: &str = "olo_voice.echo_reference";
/// The node through which the service hears the microphone itself.
const VOICE_INPUT: &str = "olo_voice.microphone";
/// A Bluetooth headset's microphone, there in music mode too, and the node
/// through which its sound comes in, which something feeds in call mode only
/// (`monitors/bluez/create-loopback-node.lua` in WirePlumber). After both
/// comes the headset's address.
const HEADSET: &str = "bluez_input.";
const HEADSET_INPUT: &str = "bluez_capture_internal.";

/// PipeWire's nodes by name, and its links from one node to another.
#[derive(Default)]
struct Graph {
    nodes: HashMap<u32, String>,
    /// What each is called for a person.
    called: HashMap<u32, String>,
    links: HashMap<u32, (u32, u32)>,
    /// The name of the microphone that Mike recorded last.
    last: Option<String>,
}

impl Graph {
    fn node(&self, name: &str) -> Option<u32> {
        self.nodes.iter().find(|(_, n)| *n == name).map(|(id, _)| *id)
    }

    fn feeds(&self, to: u32) -> Option<u32> {
        self.links.values().find(|(_, t)| *t == to).map(|(from, _)| *from)
    }

    /// The microphone itself behind node `from`: the one the voice service
    /// hears, when that is the service's.
    fn behind(&self, from: u32) -> Option<u32> {
        if self.nodes.get(&from).is_some_and(|n| n == VOICE_SERVICE) { self.feeds(self.node(VOICE_INPUT)?) } else { Some(from) }
    }

    /// What the microphone that `me` records is called.
    fn microphone(&self, me: u32) -> Option<&str> {
        self.called.get(&self.behind(self.feeds(me)?)?).map(String::as_str)
    }

    /// Whether the microphone that `me` records is a headset's in music mode.
    /// Linked to none, it is the one it will be: the source `named`, else the
    /// one it was last time, or the voice service's.
    fn is_asleep(&mut self, me: u32, named: Option<&str>) -> bool {
        let linked = self.feeds(me);
        let from = linked.or_else(|| named.or(self.last.as_deref()).and_then(|n| self.node(n))).or_else(|| self.node(VOICE_SERVICE).filter(|_| named.is_none()));
        if let Some(from) = linked {
            self.last = self.nodes.get(&from).cloned();
        }
        let Some(microphone) = from.and_then(|from| self.nodes.get(&self.behind(from)?)) else { return false };
        // (Without that second node, the microphone is there in call mode only.)
        let input = microphone.strip_prefix(HEADSET).and_then(|address| self.node(&format!("{HEADSET_INPUT}{address}")));
        input.is_some_and(|input| self.feeds(input).is_none())
    }

    /// Whether all that node `me` records comes from the voice service,
    /// which cancels echo now.
    fn echo_free(&self, me: u32) -> bool {
        let mut feeds = self.links.values().filter(|(_, to)| *to == me).map(|(from, _)| self.nodes.get(from).is_some_and(|n| n == VOICE_SERVICE)).peekable();
        feeds.peek().is_some() && feeds.all(|service| service) && self.nodes.values().any(|n| n == ECHO_REFERENCE)
    }
}

fn format_param() -> Result<Vec<u8>, String> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(RATE);
    info.set_channels(1);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    Ok(pw::spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &pw::spa::pod::Value::Object(pw::spa::pod::Object { type_: spa::sys::SPA_TYPE_OBJECT_Format, id: spa::sys::SPA_PARAM_EnumFormat, properties: info.into() }),
    )
    .map_err(|e| format!("{e:?}"))?
    .0
    .into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mike takes its own voice for a person's unless it is sure that the
    /// service takes it out: another microphone, or the service with echo
    /// cancellation off, isn't enough.
    #[test]
    fn only_the_voice_service_cancelling_echo_counts() {
        let graph = |nodes: &[(u32, &str)], links: &[(u32, u32)]| Graph { nodes: nodes.iter().map(|(id, n)| (*id, n.to_string())).collect(), links: links.iter().enumerate().map(|(i, l)| (100 + i as u32, *l)).collect(), called: nodes.iter().map(|(id, n)| (*id, format!("The {n}"))).collect(), last: None };
        let all = [(1, "olo_voice"), (2, "olo_voice.echo_reference"), (3, "headset"), (9, "mike")];
        assert!(graph(&all, &[(1, 9)]).echo_free(9));
        assert!(!graph(&all, &[]).echo_free(9), "not linked yet");
        assert!(!graph(&all, &[(3, 9), (1, 8)]).echo_free(9), "another microphone");
        assert!(!graph(&all, &[(1, 9), (3, 9)]).echo_free(9), "two at once");
        assert!(!graph(&[(1, "olo_voice"), (9, "mike")], &[(1, 9)]).echo_free(9), "echo cancellation off");
        // The microphone behind the service is the one to name.
        let nodes = [(1, "olo_voice"), (2, "olo_voice.microphone"), (3, "headset"), (4, "desk"), (9, "mike")];
        assert_eq!(graph(&nodes, &[(3, 2), (1, 9)]).microphone(9), Some("The headset"));
        assert_eq!(graph(&nodes, &[(3, 2), (4, 9)]).microphone(9), Some("The desk"));
        assert_eq!(graph(&nodes, &[(1, 9)]).microphone(9), None, "the service hears none yet");
        // A headset's in music mode gives nothing yet, which is known before
        // Mike is linked to it (as node 9; it is none then).
        const NONE: u32 = u32::MAX;
        let nodes = [(1, "olo_voice"), (2, "olo_voice.microphone"), (3, "bluez_input.AA"), (4, "bluez_capture_internal.AA"), (5, "call"), (6, "desk"), (9, "mike")];
        assert!(graph(&nodes, &[(3, 2)]).is_asleep(NONE, None), "through the service");
        assert!(!graph(&nodes, &[(3, 2), (5, 4)]).is_asleep(NONE, None), "in call mode");
        assert!(!graph(&nodes, &[(6, 2)]).is_asleep(NONE, None), "the service hears another");
        assert!(graph(&nodes, &[(6, 2)]).is_asleep(NONE, Some("bluez_input.AA")), "named in the settings");
        assert!(!graph(&nodes, &[(3, 2)]).is_asleep(NONE, Some("desk")));
        assert!(!graph(&nodes[..3], &[(3, 2)]).is_asleep(NONE, None), "there in call mode only");
        // Without the service, it is the one that Mike was linked to last.
        let mut alone = graph(&nodes[2..], &[(3, 9)]);
        assert!(alone.is_asleep(9, None));
        alone.links.clear();
        assert!(alone.is_asleep(NONE, None));
        alone.links.insert(1, (6, 9));
        assert!(!alone.is_asleep(9, None));
    }
}
