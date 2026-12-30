//! Words to phonemes with espeak-ng, the library Piper's voices were trained
//! with: the same call Piper makes, `espeak_TextToPhonemesWithTerminator`,
//! read the same way. espeak-ng is the system's library, opened when the
//! first voice loads, so Mike runs without it and says why it can't speak.
//! espeak-ng keeps one current language for the whole process, so every
//! call holds one lock.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::{Mutex, OnceLock};

// espeak-ng's names, from speak_lib.h.
/// espeak-ng makes no sound of its own this way.
const AUDIO_OUTPUT_SYNCHRONOUS: c_int = 2;
/// A missing data folder is an error to return, not a reason to exit.
const INITIALIZE_DONT_EXIT: c_int = 0x8000;
const CHARS_UTF8: c_int = 1;
const PHONEMES_IPA: c_int = 0x02;
const EE_OK: c_int = 0;

// How a clause ended, from espeak-ng's translate.h, as Piper reads it.
const INTONATION_COMMA: c_int = 0x0000_1000;
const INTONATION_QUESTION: c_int = 0x0000_2000;
const INTONATION_EXCLAMATION: c_int = 0x0000_3000;
const TYPE_CLAUSE: c_int = 0x0004_0000;
const TYPE_SENTENCE: c_int = 0x0008_0000;
const PERIOD: c_int = 40 | TYPE_SENTENCE;
const COMMA: c_int = 20 | INTONATION_COMMA | TYPE_CLAUSE;
const QUESTION: c_int = 40 | INTONATION_QUESTION | TYPE_SENTENCE;
const EXCLAMATION: c_int = 45 | INTONATION_EXCLAMATION | TYPE_SENTENCE;
const COLON: c_int = 30 | TYPE_CLAUSE;
const SEMICOLON: c_int = 30 | INTONATION_COMMA | TYPE_CLAUSE;

type SetVoice = unsafe extern "C" fn(*const c_char) -> c_int;
type ToPhonemes = unsafe extern "C" fn(*mut *const c_void, c_int, c_int, *mut c_int) -> *const c_char;

struct Espeak {
    set_voice: SetVoice,
    to_phonemes: ToPhonemes,
    /// The language set last.
    voice: Option<String>,
    /// Kept open for the functions above.
    _lib: libloading::Library,
}

static ESPEAK: OnceLock<Result<Mutex<Espeak>, String>> = OnceLock::new();

/// Opens espeak-ng, once. Its data comes from where the system put it, or
/// from `ESPEAK_DATA_PATH`.
pub fn open() -> Result<(), String> {
    ESPEAK.get_or_init(load).as_ref().map(|_| ()).map_err(Clone::clone)
}

fn load() -> Result<Mutex<Espeak>, String> {
    // SAFETY: espeak-ng runs nothing when loaded; the types below are its
    // functions' types in speak_lib.h.
    unsafe {
        let lib = libloading::Library::new("libespeak-ng.so.1").map_err(|e| format!("espeak-ng isn't installed: {e}"))?;
        let init = *lib.get::<unsafe extern "C" fn(c_int, c_int, *const c_char, c_int) -> c_int>(b"espeak_Initialize\0").map_err(|e| e.to_string())?;
        let set_voice = *lib.get::<SetVoice>(b"espeak_SetVoiceByName\0").map_err(|e| e.to_string())?;
        let to_phonemes = *lib.get::<ToPhonemes>(b"espeak_TextToPhonemesWithTerminator\0").map_err(|_| "espeak-ng is older than 1.52: it can't say where clauses end".to_owned())?;
        if init(AUDIO_OUTPUT_SYNCHRONOUS, 0, std::ptr::null(), INITIALIZE_DONT_EXIT) < 0 {
            return Err("espeak-ng couldn't read its data (espeak-ng-data)".into());
        }
        Ok(Mutex::new(Espeak { set_voice, to_phonemes, voice: None, _lib: lib }))
    }
}

/// The phonemes of each sentence of `text` in espeak-ng's language `voice`
/// ("en-gb-x-rp", "nl"): IPA, each clause followed by the punctuation that
/// ended it, as Piper's voices were trained.
pub fn sentences(voice: &str, text: &str) -> Result<Vec<String>, String> {
    let espeak = ESPEAK.get_or_init(load).as_ref().map_err(Clone::clone)?;
    let mut espeak = espeak.lock().unwrap_or_else(|e| e.into_inner());
    if espeak.voice.as_deref() != Some(voice) {
        let name = CString::new(voice).map_err(|e| e.to_string())?;
        // SAFETY: a NUL-terminated name, as the function takes.
        if unsafe { (espeak.set_voice)(name.as_ptr()) } != EE_OK {
            return Err(format!("espeak-ng has no language {voice}"));
        }
        espeak.voice = Some(voice.to_owned());
    }
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    let mut at: *const c_void = text.as_ptr().cast();
    let mut found = Vec::new();
    let mut sentence = String::new();
    while !at.is_null() {
        let mut end: c_int = 0;
        // SAFETY: `at` points into `text`, which outlives the loop; espeak-ng
        // moves it on to the next clause, or sets it to null at the end. The
        // phonemes it returns stay valid until its next call.
        let phonemes = unsafe { (espeak.to_phonemes)(&mut at, CHARS_UTF8, PHONEMES_IPA, &mut end) };
        if !phonemes.is_null() {
            // SAFETY: as above, a NUL-terminated string.
            push_without_language_marks(&mut sentence, &unsafe { CStr::from_ptr(phonemes) }.to_string_lossy());
        }
        let end = end & 0x000F_FFFF;
        sentence.push_str(match end {
            PERIOD => ".",
            QUESTION => "?",
            EXCLAMATION => "!",
            COMMA => ",",
            COLON => ":",
            SEMICOLON => ";",
            _ => "",
        });
        if end & TYPE_SENTENCE == TYPE_SENTENCE {
            if sentence.chars().any(char::is_alphabetic) {
                found.push(std::mem::take(&mut sentence));
            }
            sentence.clear();
        } else {
            // A comma, or a dot espeak-ng read as the end of "Mr.".
            sentence.push(' ');
        }
    }
    if sentence.chars().any(char::is_alphabetic) {
        found.push(sentence);
    }
    Ok(found)
}

/// espeak-ng puts "(en)" and "(nl)" around words it reads in another
/// language; Piper leaves the marks out and keeps the words.
fn push_without_language_marks(to: &mut String, phonemes: &str) {
    let mut inside = false;
    for c in phonemes.chars() {
        match c {
            '(' => inside = true,
            ')' if inside => inside = false,
            _ if !inside => to.push(c),
            _ => {}
        }
    }
}
