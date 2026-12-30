//! A Piper voice: a VITS model trained on espeak-ng's phonemes, run with
//! ONNX Runtime. Its `.onnx.json` says which espeak-ng language it was
//! trained with, the id of each phoneme, and how to read the phonemes
//! (Piper 1.5's voices take a diphthong such as "aɪ" as one phoneme).

use std::collections::HashMap;
use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization;

use crate::espeak;

#[derive(Deserialize)]
struct Config {
    audio: Audio,
    espeak: EspeakConfig,
    #[serde(default)]
    num_speakers: u32,
    inference: Inference,
    phoneme_id_map: HashMap<String, Vec<i64>>,
    #[serde(default)]
    vowel_clusters: Vec<Vec<String>>,
}

#[derive(Deserialize)]
struct Audio {
    sample_rate: u32,
}

#[derive(Deserialize)]
struct EspeakConfig {
    voice: String,
}

#[derive(Deserialize)]
struct Inference {
    noise_scale: f32,
    length_scale: f32,
    noise_w: f32,
}

pub struct Piper {
    session: Session,
    /// Samples a second.
    pub rate: u32,
    /// espeak-ng's language for it.
    pub language: String,
    ids: HashMap<String, Vec<i64>>,
    /// Phonemes of more than one character, longest first.
    clusters: Vec<Vec<char>>,
    scales: [f32; 3],
    /// The voice's own pace (its length scale).
    pace: f32,
    speakers: u32,
}

impl Piper {
    /// The voice in `onnx`, with its `.onnx.json` beside it.
    pub fn load(onnx: &Path, threads: usize) -> Result<Piper, String> {
        let json = onnx.with_extension("onnx.json");
        let config: Config = serde_json::from_slice(&std::fs::read(&json).map_err(|e| format!("{}: {e}", json.display()))?).map_err(|e| format!("{}: {e}", json.display()))?;
        espeak::open()?;
        let session = crate::session(onnx, threads)?;
        let mut clusters: Vec<Vec<char>> = config.vowel_clusters.iter().map(|c| c.iter().flat_map(|p| p.chars()).collect()).filter(|c: &Vec<char>| c.len() > 1).collect();
        clusters.sort_by_key(|c| std::cmp::Reverse(c.len()));
        let i = config.inference;
        Ok(Piper {
            session,
            rate: config.audio.sample_rate,
            language: config.espeak.voice,
            ids: config.phoneme_id_map,
            clusters,
            scales: [i.noise_scale, i.length_scale, i.noise_w],
            pace: i.length_scale,
            speakers: config.num_speakers.max(1),
        })
    }

    /// Speaks `speed` times as fast as the voice's own pace. The model makes
    /// each sound last a whole number of steps, rounded up, so only about
    /// two thirds of a sentence's length follows the scale it is given:
    /// asked for 1.2 times as fast by the scale alone, it was 1.09 times.
    pub fn set_speed(&mut self, speed: f32) {
        const FIXED: f32 = 0.31;
        self.scales[1] = self.pace * (1.0 / speed.clamp(0.5, 2.0) - FIXED) / (1.0 - FIXED);
    }

    /// Each sentence of `text`, as phonemes.
    pub fn phonemes(&self, text: &str) -> Result<Vec<String>, String> {
        espeak::sentences(&self.language, text)
    }

    /// The model's ids for one sentence's phonemes, as Piper makes them: each
    /// phoneme's id followed by padding, between a start and an end. Its
    /// codepoints are decomposed first (NFD), as in training; a phoneme the
    /// voice doesn't know is left out.
    pub fn ids(&self, phonemes: &str) -> Vec<i64> {
        let chars: Vec<char> = phonemes.nfd().collect();
        let id = |p: &str| self.ids.get(p).map(Vec::as_slice).unwrap_or_default();
        let mut ids = Vec::with_capacity(chars.len() * 2 + 3);
        ids.extend_from_slice(id("^"));
        ids.extend_from_slice(id("_"));
        let mut at = 0;
        while at < chars.len() {
            let n = self.clusters.iter().find(|c| chars[at..].starts_with(c)).map_or(1, Vec::len);
            let phoneme: String = chars[at..at + n].iter().collect();
            if let Some(found) = self.ids.get(&phoneme) {
                ids.extend_from_slice(found);
                ids.extend_from_slice(id("_"));
            }
            at += n;
        }
        ids.extend_from_slice(id("$"));
        ids
    }

    /// The sound of one sentence's ids, at [`Piper::rate`].
    pub fn speak(&mut self, ids: &[i64]) -> Result<Vec<f32>, String> {
        let e = |e: ort::Error| e.to_string();
        let input = Tensor::from_array(([1usize, ids.len()], ids.to_vec())).map_err(e)?;
        let lengths = Tensor::from_array(([1usize], vec![ids.len() as i64])).map_err(e)?;
        let scales = Tensor::from_array(([3usize], self.scales.to_vec())).map_err(e)?;
        let outputs = if self.speakers > 1 {
            let speaker = Tensor::from_array(([1usize], vec![0i64])).map_err(e)?;
            self.session.run(ort::inputs!["input" => input, "input_lengths" => lengths, "scales" => scales, "sid" => speaker])
        } else {
            self.session.run(ort::inputs!["input" => input, "input_lengths" => lengths, "scales" => scales])
        }
        .map_err(e)?;
        let (_, sound) = outputs[0].try_extract_tensor::<f32>().map_err(e)?;
        Ok(sound.to_vec())
    }
}
