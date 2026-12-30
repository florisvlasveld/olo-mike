# mike-voice

Mike's voice: speech in seven languages made on this computer, and five
short tones made in code, played through PipeWire. No other program runs
and nothing leaves the computer once the voices are fetched.

```rust
use mike_voice::{Lang, Options, Tone, Voice};

let voice = Voice::load(&Options::default())?; // about a second a voice
voice.tone(Tone::Listening);
let speaking = voice.say("Looking it up. I found three files.", Lang::En); // returns at once
// The person starts to speak:
speaking.stop(); // or voice.quiet() for everything said so far
```

- `Voice::load(&Options)` loads the voices, starts a thread that makes
  speech and opens a PipeWire stream that stays inactive until something
  plays. `Options` holds the folder, a voice for each language, the
  PipeWire node to play into (`target`, `None` for the default output),
  threads (4), volume (0.9) and speed (1.0).
- `Voice::say(text, lang) -> Speaking` queues the text after whatever is
  being said. It is split into sentences; the first plays while the next
  is made.
- `Speaking::stop()` silences it within a buffer (10 ms) with a 3 ms fade
  and drops the sentences not yet made. `is_done()`, `was_stopped()`,
  `wait()`, `wait_for(d)` and `error()` say how it went.
- `Voice::quiet()` stops all speech; tones play on. `Voice::tone(Tone)`
  plays at once, over speech: `Listening`, `Stopped`, `Done`, `NeedsYes`,
  `Failed`, each under 150 ms and peaking at a ninth of the speech volume.
- `Speech` makes the sound without playing it, for files and tests.
- `fetch(name, &folder(), progress)` fetches a voice from `KNOWN` once;
  `default_voice(lang)` names the one used unless told otherwise.

Fetch the voices for English and Dutch (126 MB) and hear one into a file:

```sh
cargo run --release -p mike-voice --example say -- --fetch
cargo run --release -p mike-voice --example say -- --lang nl --fetch
cargo run --release -p mike-voice --example say -- --lang nl --out /var/tmp/hallo.wav Het bestand is opgeslagen.
```

`--play` plays it on the default output instead, where people hear it; no
test uses it.

## How it speaks

The voices are [Piper](https://github.com/OHF-Voice/piper1-gpl)'s VITS
models of medium quality (63 MB each, 22,050 samples a second), run with
ONNX Runtime 1.31 through the `ort` crate. Piper's voices were trained on
the phonemes espeak-ng makes, so the crate asks espeak-ng for them the way
Piper does (`espeak_TextToPhonemesWithTerminator`, clause by clause, with
the punctuation that ended each clause) and turns them into the voice's ids
as Piper 1.5 does, diphthongs such as "aɪ" as one phoneme. espeak-ng is the
system's library, opened at run time: Mike starts without it and says why
it can't speak.

Each sentence's sound is cut to 15 ms before its first sound and 50 ms
after its last (the voices put 70 to 250 ms of silence before a sentence,
which would add to the wait), brought to the same peak, and followed by a
250 ms pause when another sentence comes.

The PipeWire stream asks for 10 ms buffers and fills only what the graph
asks for, so nothing waits in a queue when speech stops. After four quiet
buffers it goes inactive. With a `target` it plays into that node alone
(`node.dont-fallback`, `node.dont-reconnect`, `node.dont-move`): when the
node is missing, the speech fails with an error and nothing plays
anywhere.

## Choosing the engine

All on the MacBook Pro 14" (M1 Pro: eight fast cores and two slow ones,
nine of them online) under Fedora Asahi, release builds, processor only,
4 threads, 29 December 2026. "Made in" is the middle of three to seven runs.
Other builds ran at times (load average 0.6 to 10.6), so the slower figure
of a range is partly theirs.

| Candidate | Size | Load | ~1 s of speech made in | 4 to 6 s made in | Real-time factor | Cores while making |
| --- | --- | --- | --- | --- | --- | --- |
| **Piper medium** (ORT) | 63 MB | 0.95 to 0.98 s | **30 to 40 ms** | 100 to 160 ms | 0.026 to 0.04 | 3.2 to 3.5 |
| Piper high (ORT) | 114 MB | 1.5 s | 167 to 196 ms | 570 to 924 ms | about 0.18 | |
| Kokoro 82M, int8 (ORT) | 92 MB | 0.47 s, then 0.15 to 0.2 s to warm | 159 to 197 ms (1.5 s) | 326 to 626 ms | about 0.11 | 2.8 to 4 |
| Kokoro 82M, fp32 (ORT) | 325 MB | | 553 ms | | 0.24 to 0.36 | |

Piper's medium voices are the only ones that start inside 200 ms for any
sentence length Mike says. Kokoro also has no Dutch voice. Memory: the
first Piper voice adds 118 to 124 MB to the process (ONNX Runtime's own
setup included), each further voice 0 to 49 MB; Kokoro int8 adds 180 MB
and fp32 445 MB. espeak-ng takes 0.0 to 0.2 ms a sentence.

Threads, for nl_NL-pim-medium and a 1.44 s sentence:

| Threads | Made in | Cores | CPU seconds per second of speech |
| --- | --- | --- | --- |
| 1 | 108 ms | 1.0 | 0.075 |
| 2 | 64 ms | 1.9 | 0.084 |
| **4** | **39 ms** | 3.3 | 0.088 |
| 8 | 34 ms | 4.8 | 0.107 |

Four threads cost a sixth more CPU than one and take a third of the time.
ONNX Runtime's threads sleep between sentences rather than spin. On a busy
computer, spinning made the shortest sentence in 29 ms against 48 ms; on a
quiet one it took 30 ms without spinning, and a spinning thread costs CPU
while Mike is quiet.

Two candidates weren't measured:

- **sherpa-onnx 2.0.4** (its Rust crate links a prebuilt library of 24 MB)
  runs the same models on the same ONNX Runtime, so it would make speech
  as fast. It removed espeak-ng in 2.0.0: its Piper voices now need a
  lexicon (it has English ones, no Dutch) or phonemes from the caller,
  which is what this crate makes. It would add nothing but a second copy
  of ONNX Runtime.
- **tract 0.23.12** (ONNX in pure Rust) reads Piper's model and plans it
  in 1 s but can't run it: the length of the sound comes from the
  durations the model predicts, and tract stops at node `/Cast_3`
  ("Undetermined symbol in expression: range").

## The voices for other languages

| Language | Voice | Also known | Licence of its recordings |
| --- | --- | --- | --- |
| German | de_DE-thorsten-medium | de_DE-kerstin-medium | CC0 |
| French | fr_FR-gilles-medium | fr_FR-siwis-medium | CC0; siwis CC BY 4.0 |
| Spanish | es_ES-davefx-medium | | CC0 |
| Italian | it_IT-paola-medium | | CC0 |
| Portuguese (Brazil) | pt_BR-cadu-medium | pt_BR-faber-medium | CC0 |

The licences are those the voices' model cards name. All of them take
espeak-ng's phonemes, as the English and Dutch ones do. The five defaults
made ten commands and some of Mike's replies on 30 December 2026: Mike's own
speech to text wrote down nine of the ten well enough to do the right thing,
and the replies nearly word for word. Nobody who speaks these languages has
listened to them.

There is no voice for Chinese, Japanese or Korean. Piper's Chinese voice
wants pinyin and its Japanese one a Japanese reading of the text, which this
crate can't make. The only Korean one is for non-commercial use (CC BY-NC-SA).

### Heard back

Each voice made the sentences, and Mike's own speech to text (Cohere
Transcribe 2 Nano, Q8_0, through transcribe-cpp 0.6.0 as `src/ear.rs` runs
it) wrote down what it heard, in the voice's language. Words heard wrong,
first in six sentences and then in eighteen (names, numbers, an amount,
loanwords, questions):

| Voice | Median pitch | 6 sentences | 18 sentences |
| --- | --- | --- | --- |
| **en_GB-cori-medium** | 230 Hz | **0 of 51** | 13 of 141 |
| en_GB-alba-medium | 218 Hz | 3 of 51 | 8 of 141 |
| en_GB-cori-high | 216 Hz | 9 of 51 | |
| en_US-ljspeech-high | 204 Hz | 1 of 51 | |
| Kokoro af_heart | | 1 of 51 | 7 of 141 |
| Kokoro bf_emma | | 1 of 51 | |
| **nl_NL-ronnie-medium** | 132 Hz | **2 of 48** | **7 of 139** |
| nl_NL-pim-medium | 130 Hz | 2 of 48 | 10 of 139 |
| nl_NL-alex-medium (not in `KNOWN`) | 131 Hz | 3 of 48 | 9 of 139 |
| nl_BE-nathalie-medium | 166 Hz | 4 of 48 | 9 of 139 |

Twelve of cori's thirteen are how the words were written, not heard: "one
thousand two hundred and four" for "1,204", "$12.50" for "twelve dollars
and fifty cents", "males" for "mails". One was a real miss: "Invoices"
became "Invasis". In Dutch every
voice reads English loanwords by Dutch spelling, because espeak-ng does:
"Claude" was heard as "clouden" or "cloud", "download" as "Donlow Ad",
"Tracker" as "Trucker", "getypt" as "getipt".

The defaults are en_GB-cori-medium and nl_NL-ronnie-medium, heard best.
They differ in pitch (230 Hz against 132 Hz); en_GB-alba-medium,
nl_NL-pim-medium and nl_BE-nathalie-medium are the alternatives `fetch`
knows, and people should choose by listening (the `say` example writes
WAVs). Voices trained on the Lessac data (en_US-lessac and those fine-tuned
from it) were left out: that data is for research only.

## The chosen voices

`cargo run --release -p mike-voice --example bench -- 7`, load average 1.6,
29 December 2026. Playback goes into a silent output of the bench's own
(a PipeWire stream that WirePlumber takes for an output), so these times
end where PipeWire's graph hands the sound to an output. A real output adds
its own buffer on top (for the MacBook's speakers, the DSP chain and the
ALSA buffer), not measured because nothing may play out loud here.

| What | Time |
| --- | --- |
| Load, English (first voice) | 962 ms, +120 MB |
| Load, Dutch (second voice) | 973 ms, +48 MB |
| "Looking it up." (0.75 s of speech) made | 31 ms |
| "Ik zoek het op." (0.92 s) made | 38 ms |
| 4.5 s English sentence made | 127 ms |
| 5.75 s Dutch sentence made | 157 ms |
| First sound after `say`, "Looking it up." | **56 ms** (55 to 61) |
| First sound after `say`, "Ik zoek het op." | **72 ms** (60 to 85) |
| First sound after `say`, 4.5 s sentence | 166 ms (151 to 177) |
| Silent after `stop()` | **11 ms** (9 to 14) |
| 15.1 s of speech | 1.40 s of CPU making it, 0.01 s playing it |
| Quiet for 10 s after | 0.00 s of CPU, 0 wakeups |

The first sound waits for the first sentence only, so it grows with that
sentence: about 28 ms for each second of speech in it, plus 25 to 40 ms. A
first sentence of more than about six seconds of speech would miss 200 ms.
The ONNX Runtime part of a binary is about 18 MB of code.

## The voices

From [rhasspy/piper-voices](https://huggingface.co/rhasspy/piper-voices)
at revision `b35e8d70c72a6e090b48d2886a80bce91d8a9593` (28 December 2026),
fetched into `~/.local/share/mike/voices` (or `MIKE_VOICES`) and checked
against these SHA-256 sums. The `.MODEL_CARD` is the voice's record of its
data and licence, kept beside it.

| Voice | Data and licence | Trained from |
| --- | --- | --- |
| en_GB-cori-medium (default English) | Hi-Fi Multi-Speaker English TTS, reader 92: Cori Samuel's LibriVox recordings, 27.3 hours ([OpenSLR 109](https://www.openslr.org/109/)), CC BY 4.0, NVIDIA | the hifi_tts_92 base, same recordings |
| nl_NL-ronnie-medium (default Dutch) | [OHF-Voice voice-datasets](https://github.com/OHF-Voice/voice-datasets), CC0 | the rdh base (one Flemish speaker, CC0) |
| en_GB-alba-medium | [Edinburgh DataShare 10283/3270](https://datashare.ed.ac.uk/handle/10283/3270), CC BY 4.0 | the hifi_tts_92 base (CC BY 4.0) |
| nl_NL-pim-medium | OHF-Voice voice-datasets, CC0 | the rdh base (CC0) |
| nl_BE-nathalie-medium | OHF-Voice voice-datasets, CC0 | the hifi_tts_92 base (CC BY 4.0) |

All five are on Piper's list of voices whose whole training chain allows
commercial use (`COMMERCIAL_USE.md` in piper1-gpl): rdh was trained from
scratch on CC0 recordings, hifi_tts_92 on Hi-Fi TTS (CC BY 4.0). Piper
grants no licence of its own over voices; the rights come from the data.
CC BY 4.0 asks for credit where the voice is used: "Hi-Fi Multi-Speaker
English TTS Dataset, NVIDIA Corporation, CC BY 4.0" for cori, alba and
nathalie, and for alba the Edinburgh data's own credit as well.

| File | Bytes | SHA-256 |
| --- | --- | --- |
| [en/en_GB/cori/medium/](https://huggingface.co/rhasspy/piper-voices/tree/b35e8d70c72a6e090b48d2886a80bce91d8a9593/en/en_GB/cori/medium) en_GB-cori-medium.onnx | 63,221,984 | `2e0a55e140de672aa19b182602b407607bd2e6c35fc6020c0b1516053c02e995` |
| en_GB-cori-medium.onnx.json | 6,354 | `7204f5ead17759278419129290e51ebb414f09f7ac6cd0e567532592956bbbac` |
| MODEL_CARD | 1,171 | `b1cdf93d1b0586941518677eb69c4ebd2db65573c57daeb7e45d3a658aae6cb8` |
| [nl/nl_NL/ronnie/medium/](https://huggingface.co/rhasspy/piper-voices/tree/b35e8d70c72a6e090b48d2886a80bce91d8a9593/nl/nl_NL/ronnie/medium) nl_NL-ronnie-medium.onnx | 63,221,984 | `c6b69203247c9ff9aaadf59ec51147fffb16bb2c2892eb92d5b75d2f9d096622` |
| nl_NL-ronnie-medium.onnx.json | 6,291 | `bc75a8810d25fe8e12f44b70f5964913ab7ffbc253cf342d82ed8f112cc527b8` |
| MODEL_CARD | 423 | `2077f51d464729bea701f602b84dbf364f9ca0b27041b434edd44fddc4e4798e` |
| [en/en_GB/alba/medium/](https://huggingface.co/rhasspy/piper-voices/tree/b35e8d70c72a6e090b48d2886a80bce91d8a9593/en/en_GB/alba/medium) en_GB-alba-medium.onnx | 63,221,984 | `1f9da809b6da1ef4190bb5dd6cce4f4af803274539e9cf9e0693085150bac3d7` |
| en_GB-alba-medium.onnx.json | 6,295 | `ed4b1f015a8aae5eb26d4bdeed7b712c660f5698a0dd954aa6df9c8be60b900b` |
| MODEL_CARD | 501 | `0190e1016a03c46c23f8e920f395a83fc82705ed1b49ba1ded185d7d8357dd6a` |
| [nl/nl_NL/pim/medium/](https://huggingface.co/rhasspy/piper-voices/tree/b35e8d70c72a6e090b48d2886a80bce91d8a9593/nl/nl_NL/pim/medium) nl_NL-pim-medium.onnx | 63,221,984 | `1e1ed370c3b60ca734e525bdcd1f05f71b42bfb0a15693f1e89c012d72052d2a` |
| nl_NL-pim-medium.onnx.json | 6,288 | `eaf09475a6b62191e2f3045202d63b9eb77d5f9769cf2de2f12d4d3c046bf3ac` |
| MODEL_CARD | 420 | `3f7439321a995ecd70fdf480d4702147abb06fc9deca6d195fe5b339fb2b6d15` |
| [nl/nl_BE/nathalie/medium/](https://huggingface.co/rhasspy/piper-voices/tree/b35e8d70c72a6e090b48d2886a80bce91d8a9593/nl/nl_BE/nathalie/medium) nl_BE-nathalie-medium.onnx | 63,221,984 | `2f12aea027806c24a0e9fb00080d2ee4cb0954604cc74e2fcdfe40b5d1015a09` |
| nl_BE-nathalie-medium.onnx.json | 6,251 | `eb3acc456a61317d72c34a5ca97a047e60a6e7b8b31a9b9cb9318d5217374034` |
| MODEL_CARD | 455 | `f3a3d03509b055f587999b26a78813859c926a0a7da67dcc42bf02552ee7b9b4` |

## What else it needs

- **espeak-ng 1.52 or later**, the system's (`libespeak-ng.so.1`; Fedora's
  `espeak-ng` package, 1.52.0-3.fc44 here) and its data
  (`/usr/share/espeak-ng-data`, 25 MB, or `ESPEAK_DATA_PATH`). Its licence
  is GPL-3.0-or-later. Mike is MIT and opens the library at run time
  rather than linking it, but it runs in Mike's process: whether that is
  acceptable for how Mike is shared is a question this crate doesn't
  settle. Piper's own engine, which links espeak-ng, is
  GPL-3.0-or-later.
- **ONNX Runtime 1.31.0**, MIT. `ort-sys`'s build script downloads a
  prebuilt static library once,
  `https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/aarch64-unknown-linux-gnu.tar.lzma2`
  (11 MB, SHA-256
  `380c1b63eedf5671e7b39e4aa0f6c377ecc351c3a7b01ae708a707e73fb54709`,
  checked by the script), keeps it in `~/.cache/ort.pyke.io` (114 MB
  unpacked) and links it in. `ORT_LIB_PATH` points it at a build of one's
  own instead.

## Tests

`cargo test --release -p mike-voice` needs the two default voices and
Mike's speech to text model (`~/.local/share/mike/models/cohere-transcribe-2.0-nano-Q8_0.gguf`,
or `MIKE_STT_MODEL`). Nothing plays out loud: playback goes into a
PipeWire output the test makes in its own process
(`tests/common/sink.rs`), and nothing records from a microphone. It takes
about 20 seconds.

| Test | The fault it catches |
| --- | --- |
| `english_is_heard_back_as_said`, `dutch_is_heard_back_as_said` | Speech a person can't understand: the wrong language, phonemes or ids, a wrong rate, cut words, a lost sentence. Four sentences each, heard back by Mike's own speech to text; at most a tenth of a sentence's letters and a twenty-fifth of all of them may differ. A sentence heard wrong is made again, up to three times, since each making differs a little. |
| `speech_starts_within_200_ms_and_the_stream_sleeps_after` | A slow start: a short English and a short Dutch sentence, and a long text whose first sentence must play before the rest is made, each within 200 ms; then the stream must go back to sleep. |
| `stop_silences_within_20_ms` | Mike talking over the person: stopped in the middle of a word, the sound must end within 20 ms and the stream go to sleep. |
| `a_missing_output_plays_nowhere` | Speech meant for one output reaching another: told to play into a node that isn't there, it must fail rather than play on the default output. |
| `tones_are_short_quiet_and_told_apart` | Tones that drag, startle or sound alike: each under 150 ms, peaking at most at a sixth of the speech volume, and no two starting and ending at the same pitches. |

Each was checked by breaking the code: Dutch phonemes made as English
failed the Dutch test (9 of 36 letters); diphthongs not taken as one
phoneme failed the English one ("Melvin isn't open, so he can't send it
yet"); making all the sentences before playing failed the start test
(447 ms); filling the whole buffer instead of what the graph asks for
failed the stop test (302 ms). The missing-output test wasn't checked this
way, since its fault would play into the speakers.

## Not done

- English words in Dutch speech are read by Dutch spelling (above). A small
  list of loanwords with their English phonemes would fix the common ones.
- Loading takes about a second a voice, all of it ONNX Runtime making the
  session; the optimisation level and thread count don't change it. Mike
  should load the voice in the background at start. ONNX Runtime can save
  a model in its own format after optimising it, which may load faster;
  not tried.
- If PipeWire restarts, the stream fails, every `Speaking` ends with
  "playback stopped: …" and a new `Voice` is needed. It doesn't reconnect.
- The voices sound a little different each time they say a sentence: VITS
  samples its noise.
