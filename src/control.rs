//! Words that steer Mike itself rather than the screen: stop, wait, go on,
//! yes, no, put it in, another one, undo that, start over, read it out, show
//! me the rest, and what it listens to. They count only as the
//! whole of what was said (“Stop.”, “Doe maar.”), so “stop the recording”
//! stays a command for the screen. English and Dutch here; the other
//! languages' are in `data/speech` ([`crate::tongue`]).

use crate::settings::ListenTo;

/// What the person meant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    Stop,
    StopAll,
    Pause,
    Resume,
    Yes,
    No,
    Accept,
    Another,
    StartOver,
    /// Take back what Mike did last. (“Undo” alone is the app's own.)
    Undo,
    /// Keep nothing of this conversation but what it cost.
    Private,
    /// Take away the mark round what Mike pointed at. (With none there, the
    /// words are a command like any other: “Clear” is a calculator's key.)
    Clear,
    /// Say all of the last long answer aloud, of which Mike said the first
    /// sentences, or what is left of it. (With none, the words are a command
    /// like any other: there may be a mail to read out.)
    ReadOut,
    ReadRest,
    /// Show that answer whole, in Mike's window. (The same goes for these.)
    ShowRest,
    /// What Mike listens to from now on.
    Listen(ListenTo),
}

const WORDS: &[(Control, &[&str])] = &[
    (Control::StopAll, &["stop everything", "stop all", "stop all of it", "cancel everything", "stop alles", "alles stoppen"]),
    (Control::Stop, &["stop", "stop it", "stop that", "cancel", "cancel that", "never mind", "nevermind", "forget it", "stoppen", "laat maar", "annuleer", "annuleren", "hou op"]),
    (Control::Pause, &["wait", "pause", "hold on", "hang on", "wait a moment", "one moment", "wacht", "wacht even", "pauze", "even wachten", "momentje"]),
    (Control::Resume, &["go on", "continue", "carry on", "resume", "keep going", "ga door", "ga verder", "doorgaan", "verder"]),
    (Control::Yes, &["yes", "yeah", "yep", "sure", "do it", "go ahead", "ok", "okay", "yes please", "ja", "jazeker", "ja graag", "doe maar", "prima", "oké", "goed"]),
    (Control::No, &["no", "nope", "don't", "do not", "no thanks", "not that", "nee", "niet doen", "nee dank je", "liever niet"]),
    (
        Control::Accept,
        &[
            "put it in",
            "insert it",
            "use it",
            "use that",
            "use that one",
            "that one",
            "take that one",
            "accept",
            "perfect",
            "zet het erin",
            "voeg het in",
            "gebruik die",
            "gebruik dat",
            "neem die",
            "neem die maar",
        ],
    ),
    (Control::Another, &["another one", "another", "a different one", "something else", "next", "next one", "try again", "een andere", "nog een", "iets anders", "volgende", "probeer opnieuw"]),
    (
        Control::Undo,
        &[
            "undo that",
            "undo it",
            "undo what you did",
            "undo what you just did",
            "undo the last thing",
            "undo the last thing you did",
            "take that back",
            "take it back",
            "reverse that",
            "maak dat ongedaan",
            "maak het ongedaan",
            "doe dat ongedaan",
            "draai dat terug",
            "draai het terug",
            "zet het terug",
            "zet dat terug",
        ],
    ),
    (
        Control::Private,
        &[
            "don't remember this",
            "don't remember that",
            "don't remember any of this",
            "do not remember this",
            "off the record",
            "this is off the record",
            "keep this off the record",
            "don't write this down",
            "onthoud dit niet",
            "onthoud dat niet",
            "onthoud hier niets van",
            "niet onthouden",
            "dit blijft onder ons",
            "schrijf dit niet op",
        ],
    ),
    (Control::StartOver, &["start over", "new conversation", "forget that", "begin opnieuw", "opnieuw beginnen", "nieuw gesprek"]),
    (
        Control::ReadOut,
        &[
            "read it",
            "read it out",
            "read it out loud",
            "read it aloud",
            "read it to me",
            "read that out",
            "read that to me",
            "read all of it",
            "read the whole thing",
            "read everything",
            "lees het voor",
            "lees dat voor",
            "lees alles voor",
            "lees het hardop voor",
            "lees het hele antwoord voor",
            "lees voor",
            "voorlezen",
        ],
    ),
    (
        Control::ReadRest,
        &["read the rest", "read me the rest", "read the rest out", "read on", "read further", "the rest", "and the rest", "lees de rest", "lees de rest voor", "lees verder", "lees verder voor", "de rest", "en de rest"],
    ),
    (
        Control::ShowRest,
        &[
            "show the rest",
            "show me the rest",
            "show reply",
            "show the reply",
            "show me the reply",
            "show the whole reply",
            "show me the whole reply",
            "show the answer",
            "show me the answer",
            "show the whole answer",
            "show me the whole answer",
            "show me the whole thing",
            "show me all of it",
            "let me read it",
            "let me read the rest",
            "toon de rest",
            "toon antwoord",
            "toon het antwoord",
            "toon het hele antwoord",
            "laat de rest zien",
            "laat me de rest zien",
            "laat het antwoord zien",
            "laat me het antwoord zien",
            "laat het hele antwoord zien",
            "laat me het hele antwoord zien",
            "laat het helemaal zien",
            "laat het me lezen",
            "laat me de rest lezen",
        ],
    ),
    (
        Control::Clear,
        &[
            "clear",
            "clear it",
            "clear that",
            "clear the mark",
            "remove the mark",
            "take the mark away",
            "hide the mark",
            "got it",
            "i see it",
            "found it",
            "wis de markering",
            "haal de markering weg",
            "haal het weg",
            "weg ermee",
            "ik zie het",
            "gevonden",
        ],
    ),
    (
        Control::Listen(ListenTo::Name),
        &[
            "listen to your name",
            "only listen to your name",
            "listen only to your name",
            "listen for your name",
            "only listen for your name",
            "answer to your name",
            "luister naar je naam",
            "luister alleen naar je naam",
            "luister alleen nog naar je naam",
        ],
    ),
    (Control::Listen(ListenTo::Anything), &["listen to everything", "listen to anything", "listen to everything i say", "luister naar alles", "luister naar alles wat ik zeg"]),
    (Control::Listen(ListenTo::Key), &["wait for the key", "stop listening", "wacht op de toets", "stop met luisteren", "luister niet meer"]),
];

/// Words said to no one in particular, left out before matching.
const POLITE: &[&str] = &["please", "mike", "thanks", "thank you", "alsjeblieft", "graag", "dank je", "bedankt"];

/// What `said` means for Mike, when the whole of it is a control word.
pub fn control(said: &str) -> Option<Control> {
    let mut s: String = said.to_lowercase().replace('’', "'").chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == ' ' { c } else { ' ' }).collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let before = s.clone();
        for p in POLITE {
            if let Some(rest) = s.strip_prefix(&format!("{p} ")) {
                s = rest.to_owned();
            }
            if let Some(rest) = s.strip_suffix(&format!(" {p}")) {
                s = rest.to_owned();
            }
        }
        if s == before {
            break;
        }
    }
    let is = |s: &str| WORDS.iter().find(|(_, words)| words.contains(&s)).map(|(c, _)| *c);
    is(&s).or_else(|| {
        // Listening to less is let through with a word before it that was
        // misheard (“Finally listen to your name” for “Only…”): the way out
        // of listening to anything has to work, and a mistake costs little.
        let (first, rest) = s.split_once(' ')?;
        is(rest).filter(|c| matches!(c, Control::Listen(ListenTo::Name | ListenTo::Key)) && !["don't", "not", "never", "niet", "nooit"].contains(&first))
    })
    .or_else(|| crate::tongue::steer(said))
}

/// Whether words begun like `said` may turn out to be a stop: its first
/// word begins one (“Stop every…”).
pub fn may_stop(said: &str) -> bool {
    let first = |s: &str| s.split(|c: char| !(c.is_alphanumeric() || c == '\'')).find(|w| !w.is_empty()).map(str::to_lowercase);
    let Some(word) = first(said) else { return false };
    WORDS.iter().filter(|(c, _)| matches!(c, Control::Stop | Control::StopAll)).flat_map(|(_, w)| *w).any(|w| first(w).as_ref() == Some(&word)) || crate::tongue::may_stop(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command for the screen that starts like a control word stays a
    /// command; the bare words, in English or Dutch, steer Mike.
    #[test]
    fn only_the_whole_of_what_was_said_steers() {
        assert_eq!(control("Stop the recording."), None);
        assert_eq!(control("Next page."), None);
        assert_eq!(control("Stop."), Some(Control::Stop));
        assert_eq!(control("Stop, please."), Some(Control::Stop));
        assert_eq!(control("Doe maar."), Some(Control::Yes));
        assert_eq!(control("Zet het erin, alsjeblieft."), Some(Control::Accept));
        assert_eq!(control("Undo that, please."), Some(Control::Undo));
        assert_eq!(control("Maak dat ongedaan."), Some(Control::Undo));
        assert_eq!(control("Undo."), None);
        assert_eq!(control("Show me the rest, please."), Some(Control::ShowRest));
        assert_eq!(control("Laat me de rest zien."), Some(Control::ShowRest));
        assert_eq!(control("Show me the rest of the page."), None);
        assert_eq!(control("Another one."), Some(Control::Another));
        assert_eq!(control("Only listen to your name."), Some(Control::Listen(ListenTo::Name)));
        assert_eq!(control("Listen to the last recording."), None);
        // Heard wrong, but only towards listening to less.
        assert_eq!(control("Finally listen to your name."), Some(Control::Listen(ListenTo::Name)));
        assert_eq!(control("Don't listen to your name."), None);
        assert_eq!(control("Finally listen to everything."), None);
    }

    #[test]
    fn the_rest_is_shown_in_every_language() {
        let said = [
            "Zeig mir den Rest.",
            "Zeig die Antwort an.",
            "Montre-moi le reste.",
            "Affiche la réponse.",
            "Muéstrame el resto.",
            "Enséñame toda la respuesta.",
            "Mostrami il resto.",
            "Fammi vedere tutta la risposta.",
            "Mostre o resto.",
            "Mostra a resposta inteira.",
            "显示完整回复。",
            "給我看剩下的。",
            "続きを見せて。",
            "나머지 보여줘.",
        ];
        for s in said {
            assert_eq!(control(s), Some(Control::ShowRest), "{s}");
        }
        // What a card says to say for its table.
        let words = include_str!("../overlay/src/words.txt");
        let card = words.split("\n\n").find(|b| b.starts_with("Say “show me the rest”")).unwrap();
        for line in card.lines() {
            let said = line.split(['“', '”', '„', '«', '»', '「', '」']).nth(1).unwrap().trim();
            assert_eq!(control(said), Some(Control::ShowRest), "{line}");
        }
        for s in ["Zeig die Datei an.", "Affiche le menu.", "Muestra la barra lateral.", "Mostra i segnalibri.", "显示行号。"] {
            assert_eq!(control(s), None, "{s}");
        }
    }
}
