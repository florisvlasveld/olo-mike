//! An output of the test's own, for tests/voice.rs and examples/bench.rs:
//! a PipeWire stream in this process that WirePlumber takes for an output
//! (`Audio/Sink`), so Mike's voice can be told to play into it. What is
//! played into it comes here, each buffer with the time it came, and goes
//! nowhere else: no speaker, no headphone.

// Each user takes what it needs.
#![allow(dead_code)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pipewire as pw;
use pw::{properties::properties, spa};

pub const SINK_RATE: u32 = 48_000;
/// Louder than this is sound; speech peaks at 0.9.
pub const LOUD: f32 = 0.02;

/// Each buffer that came, with when it came.
type Heard = Arc<Mutex<Vec<(Instant, Vec<f32>)>>>;

pub struct Sink {
    pub name: String,
    heard: Heard,
    quit: pw::channel::Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Sink {
    pub fn open() -> Sink {
        static N: AtomicU32 = AtomicU32::new(0);
        let name = format!("mike-voice-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let heard: Heard = Arc::new(Mutex::new(Vec::new()));
        let (quit, rx) = pw::channel::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("test-sink".into())
            .spawn({
                let (name, heard) = (name.clone(), heard.clone());
                move || {
                    pw::init();
                    let mainloop = pw::main_loop::MainLoopRc::new(None).expect("a main loop");
                    let context = pw::context::ContextRc::new(&mainloop, None).expect("a context");
                    let core = context.connect_rc(None).expect("PipeWire");
                    let props = properties! {
                        *pw::keys::MEDIA_TYPE => "Audio",
                        *pw::keys::MEDIA_CLASS => "Audio/Sink",
                        *pw::keys::NODE_NAME => name.as_str(),
                        *pw::keys::NODE_DESCRIPTION => "Mike voice test (silent)",
                        *pw::keys::NODE_LATENCY => "480/48000",
                        // Never the default output.
                        "priority.session" => "0",
                        "priority.driver" => "0",
                    };
                    let stream = pw::stream::StreamRc::new(core.clone(), "Mike voice test", props).expect("a stream");
                    let _listener = stream
                        .add_local_listener_with_user_data(())
                        .process(move |stream, _| {
                            let Some(mut buffer) = stream.dequeue_buffer() else { return };
                            let came = Instant::now();
                            let data = &mut buffer.datas_mut()[0];
                            let (size, offset) = (data.chunk().size() as usize, data.chunk().offset() as usize);
                            let Some(bytes) = data.data() else { return };
                            let end = (offset + size).min(bytes.len());
                            // SAFETY: f32 has no invalid bit patterns.
                            let (_, samples, _) = unsafe { bytes[offset.min(end)..end].align_to::<f32>() };
                            heard.lock().unwrap().push((came, samples.to_vec()));
                        })
                        .state_changed(move |_, _, _, new| {
                            if matches!(new, pw::stream::StreamState::Paused | pw::stream::StreamState::Streaming) {
                                let _ = ready_tx.send(());
                            }
                        })
                        .register()
                        .expect("a listener");
                    let format = format_param();
                    let mut params = [spa::pod::Pod::from_bytes(&format).expect("a format")];
                    stream.connect(spa::utils::Direction::Input, None, pw::stream::StreamFlags::MAP_BUFFERS, &mut params).expect("the sink connects");
                    let _rx = rx.attach(mainloop.loop_(), {
                        let mainloop = mainloop.clone();
                        move |()| mainloop.quit()
                    });
                    mainloop.run();
                }
            })
            .expect("a thread");
        ready_rx.recv_timeout(Duration::from_secs(5)).expect("the sink starts");
        // WirePlumber takes it in as an output before Mike's voice looks for it.
        std::thread::sleep(Duration::from_millis(300));
        Sink { name, heard, quit, thread: Some(thread) }
    }

    /// When the first sound after `since` came, waiting up to `within`.
    pub fn first_sound(&self, since: Instant, within: Duration) -> Option<Instant> {
        let until = Instant::now() + within;
        loop {
            let found = self.heard.lock().unwrap().iter().filter(|(t, _)| *t >= since).find_map(|(t, b)| b.iter().position(|s| s.abs() > LOUD).map(|i| *t + at(i)));
            if found.is_some() || Instant::now() > until {
                return found;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// When the last sound ended.
    pub fn last_sound(&self) -> Option<Instant> {
        self.heard.lock().unwrap().iter().rev().find_map(|(t, b)| b.iter().rposition(|s| s.abs() > LOUD).map(|i| *t + at(i + 1)))
    }

    pub fn newest_is_loud(&self) -> bool {
        self.heard.lock().unwrap().last().is_some_and(|(_, b)| b.iter().any(|s| s.abs() > LOUD * 10.0))
    }

    pub fn clear(&self) {
        self.heard.lock().unwrap().clear();
    }

    /// Everything heard, one buffer after another.
    pub fn sound(&self) -> Vec<f32> {
        self.heard.lock().unwrap().iter().flat_map(|(_, b)| b.iter().copied()).collect()
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        let _ = self.quit.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// How far into a buffer sample `i` is.
fn at(i: usize) -> Duration {
    Duration::from_secs_f64(i as f64 / SINK_RATE as f64)
}

fn format_param() -> Vec<u8> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(SINK_RATE);
    info.set_channels(1);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(spa::pod::Object { type_: spa::sys::SPA_TYPE_OBJECT_Format, id: spa::sys::SPA_PARAM_EnumFormat, properties: info.into() }),
    )
    .expect("a format")
    .0
    .into_inner()
}
