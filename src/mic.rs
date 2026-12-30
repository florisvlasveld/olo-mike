//! The microphone, through PipeWire: a capture stream from the source
//! `listen.microphone` names, or the default one (Olo's voice service's
//! processed one when it runs: echo cancelled, noise suppressed, level
//! evened out), asking for 16 kHz mono
//! f32, which PipeWire converts to. The stream is inactive except while
//! recording, so a waiting Hark wakes for nothing.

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
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("hark-mic".into())
            .spawn({
                let (recording, heard, came, first) = (recording.clone(), heard.clone(), came.clone(), first.clone());
                let source = source.map(str::to_owned);
                move || {
                    if let Err(e) = run(source, rx, recording, heard, came, first, &ready_tx) {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "PipeWire didn't answer in 5 s".to_owned())??;
        Ok(Mic { tx, recording, heard, came, first, started: Instant::now(), thread: Some(thread) })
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
