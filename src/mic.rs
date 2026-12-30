//! The microphone, through PipeWire: a capture stream from the source
//! `listen.microphone` names, or the default one (Olo's voice service's
//! processed one when it runs: echo cancelled, noise suppressed, level
//! evened out), asking for 16 kHz mono
//! f32, which PipeWire converts to. The stream is inactive except while
//! recording, so a Hark that waits for the key wakes for nothing. When
//! Hark listens to its name or to anything, it records all the time and
//! takes the sound out as it comes ([`Mic::take`]).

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
    Active(bool),
    Quit,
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
    started: Instant,
    thread: Option<JoinHandle<()>>,
}

impl Mic {
    /// Opens the source named `source` (a PipeWire node's name), or the
    /// default one with `None`. A source named that isn't there gives no
    /// sound: Hark never listens to another microphone instead.
    pub fn open(source: Option<&str>) -> Result<Mic, String> {
        let (tx, rx) = pw::channel::channel::<Msg>();
        let recording = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let came = Arc::new(Condvar::new());
        let first = Arc::new(Mutex::new(None));
        let echo_free = Arc::new(AtomicBool::new(false));
        let called = Arc::new(Mutex::new(None));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("hark-mic".into())
            .spawn({
                let (recording, heard, came, first, echo_free, called) = (recording.clone(), heard.clone(), came.clone(), first.clone(), echo_free.clone(), called.clone());
                let source = source.map(str::to_owned);
                move || {
                    if let Err(e) = run(source, rx, recording, heard, came, first, echo_free, called, &ready_tx) {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "PipeWire didn't answer in 5 s".to_owned())??;
        Ok(Mic { tx, recording, heard, came, first, echo_free, called, started: Instant::now(), thread: Some(thread) })
    }

    /// Starts a recording.
    pub fn start(&mut self) {
        self.heard.lock().unwrap().clear();
        *self.first.lock().unwrap() = None;
        self.started = Instant::now();
        self.recording.store(true, Ordering::Release);
        let _ = self.tx.send(Msg::Active(true));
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

    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Acquire)
    }

    /// Whether Hark's own voice is taken out of what it records: the sound
    /// comes from Olo's voice service, which now cancels echo.
    pub fn cancels_echo(&self) -> bool {
        self.echo_free.load(Ordering::Acquire)
    }

    /// What the person's desktop calls the microphone Hark hears, the one
    /// behind Olo's voice service when it comes from there.
    pub fn called(&self) -> Option<String> {
        self.called.lock().unwrap().clone()
    }

    /// Ends the recording: what was heard, and how long the stream took to
    /// bring its first sound.
    pub fn stop(&mut self) -> (Vec<f32>, Option<u64>) {
        self.recording.store(false, Ordering::Release);
        let _ = self.tx.send(Msg::Active(false));
        let sound = std::mem::take(&mut *self.heard.lock().unwrap());
        let first = self.first.lock().unwrap().map(|t| t.duration_since(self.started).as_millis() as u64);
        (sound, first)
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
        *pw::keys::NODE_NAME => "hark",
        *pw::keys::NODE_DESCRIPTION => "Hark",
        // 20 ms a buffer: the end of a command comes soon after the key.
        *pw::keys::NODE_LATENCY => "320/16000",
    };
    if let Some(source) = &source {
        props.insert(*pw::keys::TARGET_OBJECT, source.as_str());
        props.insert("node.dont-fallback", "true");
        props.insert("node.dont-reconnect", "true");
        props.insert("node.dont-move", "true");
    }
    let stream = pw::stream::StreamRc::new(core.clone(), "Hark", props).map_err(|e| e.to_string())?;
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
                eprintln!("hark: no sound from the microphone{}: {why}", source.as_deref().map(|s| format!(" “{s}” (listen.microphone)")).unwrap_or_default());
            }
        })
        .register()
        .map_err(|e| e.to_string())?;
    let format = format_param()?;
    let mut params = [pw::spa::pod::Pod::from_bytes(&format).ok_or("format")?];
    stream
        .connect(spa::utils::Direction::Input, None, pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS | pw::stream::StreamFlags::INACTIVE, &mut params)
        .map_err(|e| e.to_string())?;
    // Which nodes there are and what feeds Hark, to know about echo.
    let registry = core.get_registry_rc().map_err(|e| e.to_string())?;
    let graph = Rc::new(RefCell::new(Graph::default()));
    let me = Rc::new(Cell::new(None));
    let _graph = registry
        .add_listener_local()
        .global({
            let (graph, stream, me, echo_free, called) = (graph.clone(), stream.clone(), me.clone(), echo_free.clone(), called.clone());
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
                me.set(Some(stream.node_id()));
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
            }
        })
        .register();
    let _rx = rx.attach(mainloop.loop_(), {
        let (mainloop, stream) = (mainloop.clone(), stream.clone());
        move |msg| match msg {
            Msg::Active(on) => {
                let _ = stream.set_active(on);
            }
            Msg::Quit => mainloop.quit(),
        }
    });
    let _ = ready.send(Ok(()));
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

/// PipeWire's nodes by name, and its links from one node to another.
#[derive(Default)]
struct Graph {
    nodes: HashMap<u32, String>,
    /// What each is called for a person.
    called: HashMap<u32, String>,
    links: HashMap<u32, (u32, u32)>,
}

impl Graph {
    /// What the microphone that `me` records is called: the one the voice
    /// service hears, when the sound comes from there.
    fn microphone(&self, me: u32) -> Option<&str> {
        let feeds = |to: u32| self.links.values().find(|(_, t)| *t == to).map(|(from, _)| *from);
        let mut from = feeds(me)?;
        if self.nodes.get(&from).is_some_and(|n| n == VOICE_SERVICE) {
            from = feeds(*self.nodes.iter().find(|(_, n)| *n == VOICE_INPUT)?.0)?;
        }
        self.called.get(&from).map(String::as_str)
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

    /// Hark takes its own voice for a person's unless it is sure that the
    /// service takes it out: another microphone, or the service with echo
    /// cancellation off, isn't enough.
    #[test]
    fn only_the_voice_service_cancelling_echo_counts() {
        let graph = |nodes: &[(u32, &str)], links: &[(u32, u32)]| Graph { nodes: nodes.iter().map(|(id, n)| (*id, n.to_string())).collect(), links: links.iter().enumerate().map(|(i, l)| (100 + i as u32, *l)).collect(), called: nodes.iter().map(|(id, n)| (*id, format!("The {n}"))).collect() };
        let all = [(1, "olo_voice"), (2, "olo_voice.echo_reference"), (3, "headset"), (9, "hark")];
        assert!(graph(&all, &[(1, 9)]).echo_free(9));
        assert!(!graph(&all, &[]).echo_free(9), "not linked yet");
        assert!(!graph(&all, &[(3, 9), (1, 8)]).echo_free(9), "another microphone");
        assert!(!graph(&all, &[(1, 9), (3, 9)]).echo_free(9), "two at once");
        assert!(!graph(&[(1, "olo_voice"), (9, "hark")], &[(1, 9)]).echo_free(9), "echo cancellation off");
        // The microphone behind the service is the one to name.
        let nodes = [(1, "olo_voice"), (2, "olo_voice.microphone"), (3, "headset"), (4, "desk"), (9, "hark")];
        assert_eq!(graph(&nodes, &[(3, 2), (1, 9)]).microphone(9), Some("The headset"));
        assert_eq!(graph(&nodes, &[(3, 2), (4, 9)]).microphone(9), Some("The desk"));
        assert_eq!(graph(&nodes, &[(1, 9)]).microphone(9), None, "the service hears none yet");
    }
}
