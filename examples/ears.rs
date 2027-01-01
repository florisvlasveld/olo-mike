//! What Mike's speech model makes of recordings, each heard once: its name, the
//! milliseconds it took, the language the model names and the words. For
//! docs/MEASURED.md. `MIKE_LANGUAGE=nl` names the language it is in.
//!
//!     cargo run --release --example ears -- FILE.wav …

use std::path::Path;

fn main() -> Result<(), String> {
    let mut ear = mike::ear::Ear::load(&mike::ear::Ear::find_model()?)?;
    for file in std::env::args().skip(1) {
        let path = Path::new(&file);
        let h = ear.hear(&mike::sound::read(path)?)?;
        println!("{}\t{}\t{}\t{}", path.file_stem().unwrap_or_default().to_string_lossy(), h.ms, h.language.unwrap_or_default(), h.text);
    }
    Ok(())
}
