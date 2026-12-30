//! Whether the guard asks about a label in every language when it asks about
//! the English one, by Olo's own translations:
//!
//!   cargo run --release --example labels -- work/olo-TAG/data/words [CODE …]
//!
//! It costs nothing and changes nothing. Each line it prints is to be read
//! by someone: a word may be missing in `src/guard.rs`, or mean more in the
//! one language than in the other.

use std::collections::BTreeMap;

const LANGUAGES: &[&str] = &["nl", "de", "fr", "es", "it", "pt-BR", "zh-Hans", "zh-Hant", "ja", "ko"];
/// Longer ones are sentences, not labels.
const MOST_WORDS: usize = 5;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("the folder with Olo's words, one file a language"));
    let only: Vec<String> = args.collect();
    for code in LANGUAGES.iter().filter(|c| only.is_empty() || only.iter().any(|o| o == *c)) {
        let text = std::fs::read_to_string(dir.join(format!("{code}.txt"))).expect("a catalog");
        let (mut labels, mut asked, mut missed, mut more) = (0, 0, BTreeMap::new(), BTreeMap::new());
        for block in text.split("\n\n") {
            let lines: Vec<&str> = block.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
            let [english, theirs] = lines.as_slice() else { continue };
            // (A sentence ends in a full stop; a part of one has {n} in it.)
            if english.split(' ').count() > MOST_WORDS || english.ends_with(['.', '?', ':']) || english.contains('{') || !english.starts_with(char::is_uppercase) {
                continue;
            }
            labels += 1;
            let (a, b) = (mike::guard::pressed(english), mike::guard::pressed(theirs));
            asked += usize::from(!a.is_empty());
            if !a.is_empty() && b.is_empty() {
                missed.insert(*english, *theirs);
            } else if a.is_empty() && !b.is_empty() {
                more.insert(*english, *theirs);
            }
        }
        println!("{code}: {labels} labels, {asked} asked about in English; {} of those not in {code}, {} only there", missed.len(), more.len());
        for (what, all) in [("not", missed), ("only", more)] {
            for (english, theirs) in all {
                println!("  {what:4} {english} = {theirs}");
            }
        }
    }
}
