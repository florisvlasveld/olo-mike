//! Words that steer Hark itself rather than the screen: stop, wait, go on,
//! yes, no, put it in, another one, start over. They count only as the
//! whole of what was said (“Stop.”, “Doe maar.”), so “stop the recording”
//! stays a command for the screen. English and Dutch.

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
    (Control::StartOver, &["start over", "new conversation", "forget that", "begin opnieuw", "opnieuw beginnen", "nieuw gesprek"]),
];

/// Words said to no one in particular, left out before matching.
const POLITE: &[&str] = &["please", "hark", "thanks", "thank you", "alsjeblieft", "graag", "dank je", "bedankt"];

/// What `said` means for Hark, when the whole of it is a control word.
pub fn control(said: &str) -> Option<Control> {
    let mut s: String = said.to_lowercase().chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == ' ' { c } else { ' ' }).collect();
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
    WORDS.iter().find(|(_, words)| words.contains(&s.as_str())).map(|(c, _)| *c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command for the screen that starts like a control word stays a
    /// command; the bare words, in English or Dutch, steer Hark.
    #[test]
    fn only_the_whole_of_what_was_said_steers() {
        assert_eq!(control("Stop the recording."), None);
        assert_eq!(control("Next page."), None);
        assert_eq!(control("Stop."), Some(Control::Stop));
        assert_eq!(control("Stop, please."), Some(Control::Stop));
        assert_eq!(control("Doe maar."), Some(Control::Yes));
        assert_eq!(control("Zet het erin, alsjeblieft."), Some(Control::Accept));
        assert_eq!(control("Another one."), Some(Control::Another));
    }
}
