//! How much of a text Mike says aloud: the first sentences of a long one. The
//! rest is there to read, or to ask for (“read it out”, “read the rest”, “show
//! me the rest”).

const MOST: usize = crate::window::LONG;

/// Shorter words before a full stop that ends no sentence.
const SHORT: &[&str] = &["e.g", "i.e", "etc", "mr", "mrs", "ms", "dr", "st", "vs", "no", "nr", "ca", "bijv", "bv", "dhr", "mevr", "o.a", "d.w.z", "z.b", "d.h", "bzw", "usw", "p.ex", "sr", "sra"];

/// What of `text` is said at once, and what is left over: none when all of
/// it is said.
pub fn parts(text: &str) -> (&str, &str) {
    let text = text.trim();
    let long = |s: &str| s.chars().count() > MOST;
    if !long(text) {
        return (text, "");
    }
    let end = ends(text).take_while(|e| !long(&text[..*e])).last().unwrap_or_else(|| {
        // One long sentence: to the end of a word.
        let most = text.char_indices().nth(MOST).map_or(text.len(), |(i, _)| i);
        text[..most].rfind([' ', '\n', ',', '，', '、']).filter(|i| *i > 0).unwrap_or(most)
    });
    (text[..end].trim_end(), text[end..].trim_start())
}

/// Where the sentences of `text` end: also at the end of a line, as those of
/// a list seldom have a full stop. The one of “1.” or “Dr.” isn't an end.
fn ends(text: &str) -> impl Iterator<Item = usize> {
    text.char_indices().filter_map(move |(i, c)| {
        let after = i + c.len_utf8();
        let next = text[after..].chars().next();
        match c {
            '\n' => Some(after),
            '。' | '！' | '？' => Some(after),
            // (Its quote or bracket goes with it: the space comes after.)
            '.' | '!' | '?' | '”' | '"' | ')' | '’' | '»' if next.is_none_or(char::is_whitespace) => {
                let to = text[..after].trim_end_matches(['”', '"', ')', '’', '»']);
                let ended = match to.chars().last() {
                    Some('!' | '?') => true,
                    Some('.') => !counts(&to[..to.len() - 1]),
                    _ => false,
                };
                ended.then_some(after)
            }
            _ => None,
        }
    })
}

/// Whether `before` a full stop is a number that begins a line or a sentence
/// (“1.”), one letter (“J.”) or a short word (“Dr.”).
fn counts(before: &str) -> bool {
    let word = before.rsplit(|c: char| c.is_whitespace() || matches!(c, '(' | '“' | '"')).next().unwrap_or("");
    let rest = before[..before.len() - word.len()].trim_end_matches([' ', '(', '“', '"']);
    let begins = rest.is_empty() || rest.ends_with(['\n', '.', '!', '?', ':', ';', '。', '：']);
    let number = !word.is_empty() && word.len() <= 3 && word.bytes().all(|b| b.is_ascii_digit());
    let letter = word.chars().count() == 1 && word.chars().all(char::is_alphabetic);
    number && begins || letter || SHORT.contains(&word.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_text_is_said_whole() {
        assert_eq!(parts(" It is 21 degrees. "), ("It is 21 degrees.", ""));
    }

    /// Mike said “Dit zijn de bovenste drie. 1.” and no more.
    #[test]
    fn the_number_of_a_list_ends_no_sentence() {
        let item = |n: usize| format!("{n}. A title that says what this one is about, in some words more. It has points and people talk of it.");
        for between in [" ", "\n"] {
            let text = ["These are the top three now.".to_owned(), item(1), item(2), item(3)].join(between);
            let (said, rest) = parts(&text);
            assert_eq!(said, ["These are the top three now.".to_owned(), item(1), item(2)].join(between));
            assert_eq!(rest, item(3));
        }
    }

    #[test]
    fn a_list_without_full_stops_is_cut_between_its_lines() {
        let lines: Vec<String> = (1..=9).map(|n| format!("- number {n} of what there is to choose from")).collect();
        let text = lines.join("\n");
        let (said, rest) = parts(&text);
        assert_eq!((said.lines().count(), rest.lines().count()), (5, 4));
        assert!(said.ends_with("to choose from") && rest.starts_with("- number 6"));
    }

    #[test]
    fn a_full_stop_within_a_sentence_doesnt_end_it() {
        let ends = |t: &str| ends(t).map(|e| t[..e].to_owned()).collect::<Vec<_>>();
        assert_eq!(ends("Dr. J. Smith paid 3.50. Then they left."), ["Dr. J. Smith paid 3.50.", "Dr. J. Smith paid 3.50. Then they left."]);
        assert_eq!(ends("They said “Stop.” Nobody did (e.g. Tom)."), ["They said “Stop.”", "They said “Stop.” Nobody did (e.g. Tom)."]);
        assert_eq!(ends("It opened in 1987. It closed again."), ["It opened in 1987.", "It opened in 1987. It closed again."]);
        assert_eq!(ends("好的。明白了！"), ["好的。", "好的。明白了！"]);
    }

    #[test]
    fn one_long_sentence_is_cut_after_a_word() {
        let text = "word ".repeat(80);
        let (said, rest) = parts(&text);
        assert!(said.ends_with("word") && said.len() <= MOST && rest.starts_with("word"));
        let solid = "字".repeat(300);
        assert_eq!(parts(&solid).0.chars().count(), MOST);
    }
}
