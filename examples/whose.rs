//! Whose voice is it? For docs/MEASURED.md, “Knowing a voice”, and the plan
//! in docs/VOICE.md. Nothing in Mike uses this yet.
//!
//!     whose prints MODEL LIST PACK OUT    each voice in LIST as numbers
//!     whose time MODEL FILE.wav           how long that takes
//!
//! PACK is raw sound (16 kHz, 16 bits, one channel) and LIST has a line for
//! each recording in it: its name, a tab, the sample it begins at, a tab, how
//! many samples it has. Silero VAD finds the speech in each, as when Mike
//! listens, and the voice is taken from its first 1, 1.5 and 2 seconds and
//! from all of it. OUT.tsv gets a line for each of those (name, milliseconds
//! asked, 0 for all, milliseconds of speech) and OUT.f32 the numbers, in the
//! same order. `tools/whose-voice` makes the lists and reads the numbers.

use std::f32::consts::TAU;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use mike::{endpoint, sound};
use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::GraphOptimizationLevel;
use ort::value::Tensor;
use realfft::{RealFftPlanner, RealToComplex};
use transcribe_cpp::{Model, VadSessionOptions};

const RATE: usize = 16_000;
/// 25 ms of sound, every 10.
const FRAME: usize = 400;
const STEP: usize = 160;
const FFT: usize = 512;
const BANDS: usize = 80;
const CUTS: [usize; 4] = [1000, 1500, 2000, 0];

/// What these models hear: Kaldi's “fbank” numbers, less their average over
/// the recording. How loud each of 80 bands is, a hundred times a second.
struct Bands {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    /// For each band: its first bin, and the weights from there.
    bands: Vec<(usize, Vec<f32>)>,
    /// What a sample of 1 counts as.
    full: f32,
}

impl Bands {
    /// WeSpeaker's models were trained on 16-bit samples as they are, with a
    /// Hamming window; 3D-Speaker's on -1 to 1, with Kaldi's own.
    fn new(wespeaker: bool) -> Bands {
        let mel = |hz: f32| 1127.0 * (1.0 + hz / 700.0).ln();
        let (low, high) = (mel(20.0), mel(RATE as f32 / 2.0));
        let step = (high - low) / (BANDS + 1) as f32;
        let bands = (0..BANDS)
            .map(|b| {
                let (left, centre, right) = (low + b as f32 * step, low + (b + 1) as f32 * step, low + (b + 2) as f32 * step);
                let weight = |bin: usize| {
                    let m = mel(bin as f32 * RATE as f32 / FFT as f32);
                    if m <= left || m >= right { 0.0 } else if m <= centre { (m - left) / (centre - left) } else { (right - m) / (right - centre) }
                };
                let first = (0..FFT / 2).find(|&i| weight(i) > 0.0).unwrap_or(0);
                (first, (first..FFT / 2).map(weight).take_while(|w| *w > 0.0).collect())
            })
            .collect();
        let cos = |i: usize| (TAU * i as f32 / (FRAME - 1) as f32).cos();
        let window = (0..FRAME).map(|i| if wespeaker { 0.54 - 0.46 * cos(i) } else { (0.5 - 0.5 * cos(i)).powf(0.85) }).collect();
        Bands { fft: RealFftPlanner::new().plan_fft_forward(FFT), window, bands, full: if wespeaker { 32768.0 } else { 1.0 } }
    }

    fn of(&self, sound: &[f32]) -> Vec<f32> {
        let (mut time, mut freq) = (self.fft.make_input_vec(), self.fft.make_output_vec());
        let mut out = Vec::with_capacity(sound.len() / STEP * BANDS);
        for frame in sound.windows(FRAME).step_by(STEP) {
            let mean = frame.iter().sum::<f32>() / FRAME as f32;
            let at = |i: usize| (frame[i] - mean) * self.full;
            time.fill(0.0);
            for i in 0..FRAME {
                time[i] = (at(i) - 0.97 * at(i.saturating_sub(1))) * self.window[i];
            }
            self.fft.process(&mut time, &mut freq).expect("lengths that fit");
            for (first, weights) in &self.bands {
                let loud: f32 = weights.iter().zip(&freq[*first..]).map(|(w, f)| w * f.norm_sqr()).sum();
                out.push(loud.max(f32::EPSILON).ln());
            }
        }
        let frames = (out.len() / BANDS).max(1) as f32;
        for b in 0..BANDS {
            let mean = out.iter().skip(b).step_by(BANDS).sum::<f32>() / frames;
            out.iter_mut().skip(b).step_by(BANDS).for_each(|v| *v -= mean);
        }
        out
    }
}

/// ONNX Runtime's environment, made once.
fn environment() -> Result<&'static Environment, String> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("whose").with_telemetry(false).build().map_err(|e| e.to_string())).as_ref().map_err(Clone::clone)
}

struct Voices {
    session: Session,
    bands: Bands,
}

impl Voices {
    fn load(model: &Path, threads: usize) -> Result<Voices, String> {
        let e = |e: ort::Error<_>| e.to_string();
        let session = Session::builder(environment()?)
            .map_err(|e| e.to_string())?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(e)?
            .with_intra_threads(threads)
            .map_err(e)?
            .with_intra_op_spinning(false)
            .map_err(e)?
            .commit_from_file(model)
            .map_err(|e| format!("{}: {e}", model.display()))?;
        let wespeaker = !model.file_name().unwrap_or_default().to_string_lossy().starts_with("3dspeaker");
        Ok(Voices { session, bands: Bands::new(wespeaker) })
    }

    /// The voice in `sound`: numbers that make a direction, one long.
    fn of(&mut self, sound: &[f32]) -> Result<Vec<f32>, String> {
        let bands = self.bands.of(sound);
        let input = Tensor::from_array(([1usize, bands.len() / BANDS, BANDS], bands)).map_err(|e| e.to_string())?;
        let outputs = self.session.run(ort::inputs![input]).map_err(|e| e.to_string())?;
        let (_, found) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let long = found.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::EPSILON);
        Ok(found.iter().map(|x| x / long).collect())
    }
}

/// From the first speech in `pcm` to the last.
fn speech(vad: &Model, pcm: &[f32]) -> Result<Option<(usize, usize)>, String> {
    let frame = vad.vad_info().map_err(|e| e.to_string())?.frame_samples as usize;
    let mut quiet = vec![0.0f32; 300 * RATE / 1000];
    let before = quiet.len();
    quiet.extend(pcm);
    quiet.extend(vec![0.0f32; before]);
    let probs = vad.vad_session_with(&VadSessionOptions { n_threads: 1 }).and_then(|mut s| s.stream_feed(&quiet)).map_err(|e| e.to_string())?.probs;
    let (Some(on), Some(off)) = (probs.iter().position(|p| *p >= 0.5), probs.iter().rposition(|p| *p >= 0.35)) else { return Ok(None) };
    let (on, off) = ((on * frame).saturating_sub(before), ((off + 1) * frame).saturating_sub(before).min(pcm.len()));
    Ok((off > on).then_some((on, off)))
}

struct Line {
    name: String,
    from: u64,
    samples: usize,
}

fn prints(model: &Path, list: &Path, pack: &Path, out: &Path) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let lines: Vec<Line> = std::fs::read_to_string(list)
        .map_err(e)?
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Line { name: f.next()?.to_owned(), from: f.next()?.parse().ok()?, samples: f.next()?.parse().ok()? })
        })
        .collect();
    transcribe_cpp::disable_logging();
    let vad = Model::load(&endpoint::find(endpoint::VAD).ok_or("no Silero VAD")?).map_err(|e| e.to_string())?;
    type Found = Vec<(usize, usize, Vec<f32>)>;
    let done: Mutex<Vec<Found>> = Mutex::new(lines.iter().map(|_| Vec::new()).collect());
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1);
    std::thread::scope(|s| {
        let work: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| -> Result<(), String> {
                    let mut voices = Voices::load(model, 1)?;
                    let mut file = std::fs::File::open(pack).map_err(e)?;
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(l) = lines.get(i) else { return Ok(()) };
                        let mut bytes = vec![0u8; l.samples * 2];
                        file.seek(SeekFrom::Start(l.from * 2)).and_then(|_| file.read_exact(&mut bytes)).map_err(e)?;
                        let pcm: Vec<f32> = bytes.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect();
                        let Some((on, off)) = speech(&vad, &pcm)? else { continue };
                        let said = &pcm[on..off];
                        let mut found = Vec::new();
                        for cut in CUTS {
                            let n = if cut == 0 { said.len() } else { cut * RATE / 1000 };
                            if said.len() >= n && n >= RATE / 4 {
                                found.push((cut, said.len() * 1000 / RATE, voices.of(&said[..n])?));
                            }
                        }
                        done.lock().unwrap()[i] = found;
                    }
                })
            })
            .collect();
        work.into_iter().try_for_each(|w| w.join().unwrap_or_else(|_| Err("a thread crashed".into())))
    })?;
    let mut names = std::io::BufWriter::new(std::fs::File::create(out.with_extension("tsv")).map_err(e)?);
    let mut numbers = std::io::BufWriter::new(std::fs::File::create(out.with_extension("f32")).map_err(e)?);
    for (l, found) in lines.iter().zip(done.into_inner().unwrap()) {
        for (cut, ms, voice) in found {
            writeln!(names, "{}\t{cut}\t{ms}", l.name).map_err(e)?;
            voice.iter().try_for_each(|v| numbers.write_all(&v.to_le_bytes())).map_err(e)?;
        }
    }
    names.flush().and_then(|_| numbers.flush()).map_err(e)
}

/// The middle of 20 times, for each length and number of threads.
fn time(model: &Path, file: &Path) -> Result<(), String> {
    let pcm = sound::read(file)?;
    for threads in [1, 2, 4] {
        let begun = Instant::now();
        let mut voices = Voices::load(model, threads)?;
        print!("{threads} threads: loaded in {} ms", begun.elapsed().as_millis());
        for ms in [1000, 2000, 3000, 6000] {
            let sound: Vec<f32> = pcm.iter().copied().cycle().take(ms * RATE / 1000).collect();
            voices.of(&sound)?;
            let mut took: Vec<f32> = Vec::new();
            for _ in 0..20 {
                let begun = Instant::now();
                voices.of(&sound)?;
                took.push(begun.elapsed().as_secs_f32() * 1000.0);
            }
            took.sort_by(f32::total_cmp);
            print!(", {} s in {:.0} ms", ms / 1000, took[10]);
        }
        println!();
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["prints", model, list, pack, out] => prints(model.as_ref(), list.as_ref(), pack.as_ref(), out.as_ref()),
        ["time", model, file] => time(model.as_ref(), file.as_ref()),
        _ => Err("usage: whose prints MODEL LIST PACK OUT | whose time MODEL FILE.wav".into()),
    }
}
