//! Mike's own words beside Olo's. Olo's kit reads a language's words from
//! the first of Olo's data folders that has a catalog of it, and Olo's own
//! has none of Mike's. So the two are put together in a folder of Mike's,
//! which is the first one the kit looks in; for anything but words it goes on
//! to Olo's.

use std::{
    fmt::Write as _,
    path::{Path, PathBuf},
};

const WORDS: &str = include_str!("words.txt");
const LANGUAGES: [&str; 10] = ["nl", "de", "fr", "es", "it", "pt-BR", "zh-Hans", "zh-Hant", "ja", "ko"];

/// Lays them beside Olo's. Before the kit starts, and before anything else
/// runs that reads or sets the environment. Without them the words stay
/// English.
pub fn beside_olos() {
    const DATA: &str = "OLO_DATA";
    // (Set by who tries another Olo: they get its words.)
    if std::env::var_os(DATA).is_some() {
        return;
    }
    let home = |var: &str, under: &str| std::env::var_os(var).filter(|d| !d.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(under)));
    let Some(ours) = home("XDG_CACHE_HOME", ".cache").map(|d| d.join("mike/olo")) else { return };
    let built = std::env::current_exe().ok().into_iter().flat_map(|e| e.ancestors().skip(1).take(7).map(|d| d.join("data")).collect::<Vec<_>>());
    let olos = built.chain(home("XDG_DATA_HOME", ".local/share").map(|d| d.join("olo"))).chain(["/usr/local/share/olo".into(), "/usr/share/olo".into()]);
    let Some(olos) = olos.map(|d| d.join("words")).find(|d| d.join("de.txt").is_file()) else { return };
    if let Err(e) = together(&olos, &ours.join("words")) {
        eprintln!("mike: its words stay English, as {} can't be written: {e}", ours.display());
        return;
    }
    // SAFETY: nothing else runs yet (see above).
    unsafe { std::env::set_var(DATA, &ours) };
    // The kit has its folders now. What Mike starts finds its own.
    let _ = olo_xdg::data_dirs();
    // SAFETY: as before.
    unsafe { std::env::remove_var(DATA) };
}

/// Writes Olo's catalogs from `olos` with Mike's words after them in `ours`,
/// unless that was done with these already.
fn together(olos: &Path, ours: &Path) -> std::io::Result<()> {
    let mut made_of = format!("{WORDS}\n{}\n", olos.display());
    for code in LANGUAGES {
        let of = std::fs::metadata(olos.join(format!("{code}.txt"))).and_then(|m| Ok((m.len(), m.modified()?))).ok();
        let _ = writeln!(made_of, "{code} {of:?}");
    }
    let stamp = ours.join("made-of");
    if std::fs::read_to_string(&stamp).is_ok_and(|was| was == made_of) {
        return Ok(());
    }
    std::fs::create_dir_all(ours)?;
    // (Renamed into place: the window and the overlay may both be starting.)
    let put = |to: &Path, text: &str| {
        let new = to.with_extension(std::process::id().to_string());
        std::fs::write(&new, text)?;
        std::fs::rename(&new, to)
    };
    for code in LANGUAGES {
        let name = format!("{code}.txt");
        let theirs = std::fs::read_to_string(olos.join(&name)).unwrap_or_default();
        put(&ours.join(&name), &format!("{theirs}\n\n{}", of(code)))?;
    }
    put(&stamp, &made_of)
}

/// Mike's words in language `code`, as one of Olo's catalogs: the English,
/// then the translation. (Of two in a catalog, the kit takes the last.)
fn of(code: &str) -> String {
    let mut catalog = String::new();
    for (english, said) in blocks().filter_map(|(english, lines)| Some((english, lines.into_iter().find(|(c, _)| *c == code)?.1))) {
        let _ = match said.split_once(" ¦ ") {
            Some((one, other)) => writeln!(catalog, "{english}\none: {one}\nother: {other}\n"),
            None => writeln!(catalog, "{english}\n{said}\n"),
        };
    }
    catalog
}

/// Each of [`WORDS`]: the English, and the languages' own.
fn blocks() -> impl Iterator<Item = (&'static str, Vec<(&'static str, &'static str)>)> {
    WORDS.split("\n\n").filter_map(|block| {
        let mut lines = block.lines().filter(|l| !l.starts_with('#'));
        Some((lines.next()?, lines.filter_map(|l| l.split_once(": ")).collect()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_in_every_language() {
        assert!(blocks().count() > 100);
        for (english, said) in blocks() {
            assert_eq!(said.iter().map(|(c, _)| *c).collect::<Vec<_>>(), LANGUAGES, "{english}");
            for (code, said) in said {
                assert_eq!(said.matches("{}").count(), english.matches("{}").count(), "{code}: {said}");
            }
        }
    }

    /// What the window and the overlay ask for in their code is here or in
    /// Olo's catalogs: a word changed there and not here would stay English.
    #[test]
    fn the_code_has_no_word_without_a_translation() {
        let package = Path::new(env!("CARGO_MANIFEST_DIR"));
        let olos = std::fs::read_to_string(package.join("../../data/words/nl.txt")).unwrap();
        let known: std::collections::HashSet<&str> = blocks().map(|(e, _)| e).chain(olos.split("\n\n").filter_map(|b| b.lines().find(|l| !l.starts_with('#')))).collect();
        let mut missing = Vec::new();
        for folder in ["src", "src/window"] {
            for file in std::fs::read_dir(package.join(folder)).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "rs") && f.file_name() != "words.rs") {
                let code = std::fs::read_to_string(file.path()).unwrap();
                let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
                for asks in ["tr!(", "Button::new(", ".item(", "Menu::new(", "StringView::new(", ".label(", "CheckBox::new(", "about(", ".name(", ".hint(", "Column::new(", "BBox::new(", "WindowOptions::new(", "WindowSpec::new(", "LinkButton::new(", "words::of(", "labelled(", "field(", "link("] {
                    for (i, _) in code.match_indices(asks).filter(|(i, _)| !code[..*i].ends_with("include_s")) {
                        let Some(word) = code[i + asks.len()..].strip_prefix('"').and_then(|r| r.split('"').next()) else { continue };
                        // (A thread's name, a file, a menu without a title, and a window nobody sees the title of.)
                        let unseen = word.is_empty() || word.starts_with("~/") || word.starts_with("https://") || word == "Authorization" || word.starts_with("mike-") || word.starts_with('/') || word == "Mike’s highlight";
                        if word != "Mike" && !unseen && !known.contains(word) {
                            missing.push(word.to_owned());
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "no translation: {missing:#?}");
    }

    #[test]
    fn olos_words_and_mikes_are_put_together_once() {
        let dir = std::env::temp_dir().join(format!("mike-words-{}", std::process::id()));
        let (olos, ours) = (dir.join("olos"), dir.join("ours"));
        std::fs::create_dir_all(&olos).unwrap();
        std::fs::write(olos.join("nl.txt"), "Save\nBewaar\n\nTalk\nKlets\n").unwrap();
        together(&olos, &ours).unwrap();
        let read = || std::fs::read_to_string(ours.join("nl.txt")).unwrap();
        assert!(read().starts_with("Save\nBewaar\n\nTalk\nKlets\n") && read().contains("\n\nTalk\nPraten\n\n"), "{}", read());
        assert!(read().contains("{n} more jobs\none: nog 1 taak\nother: nog {n} taken\n"));
        // Again only once one of them has changed.
        std::fs::write(ours.join("nl.txt"), "as it was").unwrap();
        together(&olos, &ours).unwrap();
        assert_eq!(read(), "as it was");
        std::fs::write(olos.join("nl.txt"), "Save\nSla op\n").unwrap();
        together(&olos, &ours).unwrap();
        assert!(read().starts_with("Save\nSla op\n"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
