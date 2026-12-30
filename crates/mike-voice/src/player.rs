//! Playback through PipeWire: one stream, mono f32 at the voices' rate,
//! which PipeWire converts for the speakers. The stream is inactive while
//! nothing plays, so a quiet Mike wakes for nothing; while it plays it asks
//! for 10 ms a buffer, so a stop is heard within a buffer or two.
//!
//! Speech plays in the order it was said; a tone plays at once, over it.
//!
//! An output that was chosen and isn't connected is waited for: nothing
//! plays meanwhile, and what is said then has failed at once.

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use pipewire as pw;
use pw::{properties::properties, spa};

/// The buffer the stream asks for while it plays: 10 ms.
const LATENCY: &str = "441/44100";
/// Buffers of silence after the last sound before the stream goes
/// inactive, so the end of a sentence isn't cut.
const QUIET_BUFFERS: u32 = 4;
/// How long a stopped sentence takes to fade out, rather than click.
const FADE_SECONDS: f32 = 0.003;

/// One thing to say, from `say` until its last sound has played.
pub(crate) struct Job {
    pub stopped: AtomicBool,
    end: Mutex<Option<Result<(), String>>>,
    ended: Condvar,
}

impl Job {
    pub fn new() -> Arc<Job> {
        Arc::new(Job { stopped: AtomicBool::new(false), end: Mutex::new(None), ended: Condvar::new() })
    }

    /// Marks it done, once: played, stopped, or failed.
    pub fn finish(&self, how: Result<(), String>) {
        let mut end = self.end.lock().unwrap_or_else(|e| e.into_inner());
        if end.is_none() {
            *end = Some(how);
            self.ended.notify_all();
        }
    }

    /// Ends it as stopped, unless it has already ended: speech that played
    /// to its end wasn't stopped.
    pub fn stop(&self) {
        let mut end = self.end.lock().unwrap_or_else(|e| e.into_inner());
        if end.is_none() {
            self.stopped.store(true, Ordering::Release);
            *end = Some(Ok(()));
            self.ended.notify_all();
        }
    }

    pub fn ended(&self) -> Option<Result<(), String>> {
        self.end.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Waits up to `within` (or for ever) for it to end; whether it has.
    pub fn wait(&self, within: Option<Duration>) -> bool {
        let end = self.end.lock().unwrap_or_else(|e| e.into_inner());
        match within {
            Some(d) => self.ended.wait_timeout_while(end, d, |e| e.is_none()).map(|(e, _)| e.is_some()).unwrap_or(true),
            None => self.ended.wait_while(end, |e| e.is_none()).map(|e| e.is_some()).unwrap_or(true),
        }
    }
}

/// A sentence's sound, and whether it is the last of its job.
struct Chunk {
    job: Arc<Job>,
    sound: Vec<f32>,
    last: bool,
}

struct Playlist {
    speech: VecDeque<Chunk>,
    /// How far into the first chunk.
    at: usize,
    /// The last few ms of a stopped sentence, fading out.
    fade: Vec<f32>,
    fade_at: usize,
    /// A fade's length in samples.
    fade_len: usize,
    tone: Vec<f32>,
    tone_at: usize,
    /// Jobs still being made, whose sound is still to come.
    making: Vec<Arc<Job>>,
    /// Whether the stream is active, or about to be.
    active: bool,
    /// Buffers of silence in a row.
    quiet: u32,
    /// Why the stream can't play, once it can't.
    broken: Option<String>,
    /// The output it was told to play into isn't there now.
    away: bool,
}

const AWAY: &str = "the chosen output isn't connected";

impl Playlist {
    fn idle(&self) -> bool {
        self.speech.is_empty() && self.making.is_empty() && self.fade_at >= self.fade.len() && self.tone_at >= self.tone.len()
    }

    /// Fills `out` with what plays next.
    fn fill(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        let mut i = 0;
        while i < out.len() {
            let Some(front) = self.speech.front() else { break };
            let n = (front.sound.len() - self.at).min(out.len() - i);
            out[i..i + n].copy_from_slice(&front.sound[self.at..self.at + n]);
            (i, self.at) = (i + n, self.at + n);
            if self.at >= front.sound.len() {
                let played = self.speech.pop_front().expect("a first chunk");
                self.at = 0;
                if played.last {
                    played.job.finish(Ok(()));
                }
            }
        }
        for (o, s) in out.iter_mut().zip(self.fade.get(self.fade_at..).unwrap_or_default()) {
            *o += s;
        }
        self.fade_at += out.len();
        for (o, s) in out.iter_mut().zip(self.tone.get(self.tone_at..).unwrap_or_default()) {
            *o += s;
        }
        self.tone_at += out.len();
        for o in out.iter_mut() {
            *o = o.clamp(-1.0, 1.0);
        }
    }

    /// Takes out `job`'s sound, or every job's with `None`, fading out what
    /// is playing; the jobs it stopped.
    fn stop(&mut self, job: Option<&Arc<Job>>) -> Vec<Arc<Job>> {
        let hit = |j: &Arc<Job>| job.is_none_or(|job| Arc::ptr_eq(job, j));
        if let Some(front) = self.speech.front().filter(|c| hit(&c.job) && self.at > 0) {
            let n = (front.sound.len() - self.at).min(self.fade_len);
            self.fade = front.sound[self.at..self.at + n].iter().enumerate().map(|(i, s)| s * (1.0 - i as f32 / n as f32)).collect();
            self.fade_at = 0;
            self.at = 0;
        }
        let mut stopped: Vec<Arc<Job>> = Vec::new();
        let mut note = |j: &Arc<Job>| {
            if !stopped.iter().any(|s| Arc::ptr_eq(s, j)) {
                stopped.push(j.clone());
            }
        };
        self.speech.retain(|c| !hit(&c.job) || (note(&c.job), false).1);
        self.making.retain(|j| !hit(j) || (note(j), false).1);
        stopped
    }
}

enum Msg {
    Wake,
    Sleep,
    Quit,
}

pub(crate) struct Player {
    tx: pw::channel::Sender<Msg>,
    list: Arc<Mutex<Playlist>>,
    thread: Option<JoinHandle<()>>,
}

impl Player {
    /// Opens a stream at `rate` to `target` (a PipeWire node's name), or to
    /// the default output. With a target it plays nowhere else: not on the
    /// default output when the target is missing, and not wherever the
    /// person moves streams. A target that goes away and comes back (a
    /// headset) is played into again.
    pub fn open(rate: u32, target: Option<&str>) -> Result<Player, String> {
        let (tx, rx) = pw::channel::channel::<Msg>();
        let list = Arc::new(Mutex::new(Playlist {
            speech: VecDeque::new(),
            at: 0,
            fade: Vec::new(),
            fade_at: 0,
            fade_len: ((rate as f32 * FADE_SECONDS) as usize).max(1),
            tone: Vec::new(),
            tone_at: 0,
            making: Vec::new(),
            active: false,
            quiet: 0,
            broken: None,
            away: false,
        }));
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("mike-voice-out".into())
            .spawn({
                let (list, target, me) = (list.clone(), target.map(str::to_owned), tx.clone());
                move || {
                    if let Err(e) = run(rate, target, list, rx, me, &ready_tx) {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "PipeWire didn't answer in 5 s".to_owned())??;
        Ok(Player { tx, list, thread: Some(thread) })
    }

    fn list(&self) -> MutexGuard<'_, Playlist> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes the stream if it sleeps; with the list locked.
    fn wake(&self, list: &mut Playlist) {
        list.quiet = 0;
        if !list.active {
            list.active = true;
            let _ = self.tx.send(Msg::Wake);
        }
    }

    /// A job begins. The stream wakes now, while the first sentence is made,
    /// and stays awake until the job's sound has come.
    pub fn begin(&self, job: &Arc<Job>) {
        let mut list = self.list();
        if let Some(why) = list.broken.as_deref().or(list.away.then_some(AWAY)) {
            job.finish(Err(why.to_owned()));
            return;
        }
        list.making.push(job.clone());
        self.wake(&mut list);
    }

    /// One sentence of a job.
    pub fn push(&self, job: &Arc<Job>, sound: Vec<f32>) {
        let mut list = self.list();
        // (Ended: the output went away while it was being made.)
        if job.ended().is_some() || list.broken.is_some() {
            return;
        }
        list.speech.push_back(Chunk { job: job.clone(), sound, last: false });
        self.wake(&mut list);
    }

    /// A job has made all its sound, or failed.
    pub fn end(&self, job: &Arc<Job>, how: Result<(), String>) {
        let mut list = self.list();
        list.making.retain(|j| !Arc::ptr_eq(j, job));
        if let Err(e) = how {
            list.stop(Some(job));
            job.finish(Err(e));
            return;
        }
        match list.speech.iter_mut().rev().find(|c| Arc::ptr_eq(&c.job, job)) {
            Some(last) => last.last = true,
            // Nothing left to play: it said nothing, was stopped, or has played.
            None => job.finish(Ok(())),
        }
    }

    /// Plays a tone; whether it can be heard.
    pub fn tone(&self, sound: Vec<f32>) -> bool {
        let mut list = self.list();
        if list.broken.is_some() || list.away {
            return false;
        }
        list.tone = sound;
        list.tone_at = 0;
        self.wake(&mut list);
        true
    }

    /// Stops `job`, or all speech with `None`: what plays fades out in the
    /// next buffer, and what was still to be made is never made.
    pub fn stop(&self, job: Option<&Arc<Job>>) {
        let stopped = self.list().stop(job);
        for j in stopped.iter().chain(job) {
            j.stop();
        }
    }

    /// Whether the stream is awake.
    pub fn active(&self) -> bool {
        self.list().active
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run(rate: u32, target: Option<String>, list: Arc<Mutex<Playlist>>, rx: pw::channel::Receiver<Msg>, me: pw::channel::Sender<Msg>, ready: &mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = pw::context::ContextRc::new(&mainloop, None).map_err(|e| e.to_string())?;
    let core = context.connect_rc(None).map_err(|e| format!("can't reach PipeWire: {e}"))?;
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::MEDIA_ROLE => "Notification",
        *pw::keys::NODE_NAME => "mike-voice",
        *pw::keys::NODE_DESCRIPTION => "Mike's voice",
        *pw::keys::APP_NAME => "Mike",
        *pw::keys::NODE_LATENCY => LATENCY,
    };
    if let Some(target) = &target {
        props.insert(*pw::keys::TARGET_OBJECT, target.as_str());
        // (Lingering, it waits for that output, and is linked to it again.)
        props.insert("node.dont-fallback", "true");
        props.insert("node.linger", "true");
        props.insert("node.dont-move", "true");
    }
    let stream = pw::stream::StreamRc::new(core.clone(), "Mike's voice", props).map_err(|e| e.to_string())?;
    let _listener = stream
        .add_local_listener_with_user_data(())
        .process({
            let (list, me) = (list.clone(), me.clone());
            move |stream, _| {
                let Some(mut buffer) = stream.dequeue_buffer() else { return };
                let requested = buffer.requested() as usize;
                let data = &mut buffer.datas_mut()[0];
                let Some(bytes) = data.data() else { return };
                // SAFETY: f32 has no invalid bit patterns.
                let (_, all, _) = unsafe { bytes.align_to_mut::<f32>() };
                // As much as the graph asks for, so nothing waits in a queue.
                let n = if requested > 0 { requested.min(all.len()) } else { all.len().min(441) };
                let mut list = list.lock().unwrap_or_else(|e| e.into_inner());
                list.fill(&mut all[..n]);
                if list.idle() {
                    list.quiet += 1;
                    if list.quiet == QUIET_BUFFERS {
                        let _ = me.send(Msg::Sleep);
                    }
                } else {
                    list.quiet = 0;
                }
                drop(list);
                let chunk = data.chunk_mut();
                *chunk.offset_mut() = 0;
                *chunk.stride_mut() = 4;
                *chunk.size_mut() = (n * 4) as u32;
            }
        })
        .state_changed({
            let list = list.clone();
            move |_, _, _, new| {
                if let pw::stream::StreamState::Error(why) = new {
                    let why = format!("playback stopped: {why}");
                    let mut list = list.lock().unwrap_or_else(|e| e.into_inner());
                    for job in list.stop(None) {
                        job.finish(Err(why.clone()));
                    }
                    list.broken = Some(why);
                }
            }
        })
        .register()
        .map_err(|e| e.to_string())?;
    let format = format_param(rate)?;
    let mut params = [spa::pod::Pod::from_bytes(&format).ok_or("format")?];
    stream
        .connect(spa::utils::Direction::Output, None, pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS | pw::stream::StreamFlags::INACTIVE, &mut params)
        .map_err(|e| e.to_string())?;
    let _rx = rx.attach(mainloop.loop_(), {
        let (mainloop, stream, list) = (mainloop.clone(), stream.clone(), list.clone());
        move |msg| match msg {
            Msg::Wake => {
                let _ = stream.set_active(true);
            }
            Msg::Sleep => {
                let mut list = list.lock().unwrap_or_else(|e| e.into_inner());
                if list.idle() && list.quiet >= QUIET_BUFFERS && list.active {
                    list.active = false;
                    let _ = stream.set_active(false);
                }
            }
            Msg::Quit => mainloop.quit(),
        }
    });
    // Whether the chosen output is there: nothing asks the stream for sound
    // while it isn't, so what waits to be played would wait for ever.
    let there = Rc::new(RefCell::new(HashSet::new()));
    let registry = core.get_registry_rc().map_err(|e| e.to_string())?;
    let _nodes = target.map(|target| {
        list.lock().unwrap_or_else(|e| e.into_inner()).away = true;
        let (seen, back, stream, gone) = (there.clone(), list.clone(), stream.clone(), list.clone());
        registry
            .add_listener_local()
            .global(move |g| {
                if g.type_ == pw::types::ObjectType::Node && g.props.and_then(|p| p.get("node.name")) == Some(target.as_str()) {
                    seen.borrow_mut().insert(g.id);
                    back.lock().unwrap_or_else(|e| e.into_inner()).away = false;
                }
            })
            .global_remove(move |id| {
                if !there.borrow_mut().remove(&id) || !there.borrow().is_empty() {
                    return;
                }
                let mut list = gone.lock().unwrap_or_else(|e| e.into_inner());
                for job in list.stop(None) {
                    job.finish(Err(AWAY.to_owned()));
                }
                (list.away, list.active) = (true, false);
                list.tone.clear();
                list.fade.clear();
                let _ = stream.set_active(false);
            })
            .register()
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

fn format_param(rate: u32) -> Result<Vec<u8>, String> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(rate);
    info.set_channels(1);
    let mut position = [0; spa::param::audio::MAX_CHANNELS];
    position[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    info.set_position(position);
    Ok(spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(spa::pod::Object { type_: spa::sys::SPA_TYPE_OBJECT_Format, id: spa::sys::SPA_PARAM_EnumFormat, properties: info.into() }),
    )
    .map_err(|e| format!("{e:?}"))?
    .0
    .into_inner())
}
