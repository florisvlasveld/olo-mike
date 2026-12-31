//! A yes or a no from the person, before an action the guard holds back
//! ([`crate::guard`]): typed or spoken. Only a plain
//! yes is one; anything else is asked about once more, and then is a no.

use crate::control::{Control, control};

/// What `said` answers to a question that wants a yes or a no: “Yes.”,
/// “Ja, doe maar.”, `y`. None for anything else, “Put it in” and “Yes, but
/// not that one” among it.
pub fn answer(said: &str) -> Option<bool> {
    let plain = |s: &str| match s.trim().trim_end_matches('.').to_lowercase().as_str() {
        "y" | "j" => Some(true),
        "n" => Some(false),
        s => match control(s)? {
            Control::Yes => Some(true),
            Control::No | Control::Stop | Control::StopAll => Some(false),
            _ => None,
        },
    };
    plain(said).or_else(|| {
        // “Yes, go ahead”: a yes and what follows it, both saying yes.
        let (first, rest) = said.trim().split_once([' ', ',', '，', '、', '。'])?;
        let first = plain(first)?;
        (answer(rest)? == first).then_some(first)
    })
}

/// The same when Mike listens to anything, where a yes may come from a call
/// or a video: a yes counts only with Mike's `name` before it, a no as it is.
pub fn answer_by_name(said: &str, name: &str) -> Option<bool> {
    match crate::open::called(said, name) {
        Some(rest) => answer(rest),
        None => answer(said).filter(|yes| !yes),
    }
}

/// What came of a question.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub yes: bool,
    /// Why it is a no, when the person didn't say so.
    pub note: Option<String>,
}

impl Answer {
    pub fn no(why: impl Into<String>) -> Answer {
        Answer { yes: false, note: Some(why.into()) }
    }
}

/// Hears the person with `hear` until they say yes or no, twice at most
/// (it is told when it is the second time). Silence is a no, and so are
/// words that are neither, the second time.
pub fn settle(hear: impl FnMut(bool) -> Result<Option<String>, String>) -> Answer {
    settle_by(answer, hear)
}

/// [`settle`], with what counts as an answer given.
pub fn settle_by(answer: impl Fn(&str) -> Option<bool>, mut hear: impl FnMut(bool) -> Result<Option<String>, String>) -> Answer {
    let mut words = String::new();
    for again in [false, true] {
        match hear(again) {
            Err(e) => return Answer::no(e),
            Ok(None) => return Answer::no("no answer"),
            Ok(Some(said)) => match answer(&said) {
                Some(yes) => return Answer { yes, note: None },
                None => words = said,
            },
        }
    }
    Answer::no(if words.trim().is_empty() { "not understood".to_owned() } else { format!("neither yes nor no: “{}”", words.trim()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Speech to text writes capitals, commas and full stops. A yes with
    /// anything against it, or words for a suggestion, don't let a deletion
    /// through.
    #[test]
    fn only_a_plain_yes_is_a_yes() {
        for yes in ["Yes.", "y", "Yes, go ahead.", "Ja, doe maar.", "Yes, yes.", "Okay.", "J"] {
            assert_eq!(answer(yes), Some(true), "{yes}");
        }
        for no in ["No.", "n", "Nee, dank je.", "Stop.", "No, don't."] {
            assert_eq!(answer(no), Some(false), "{no}");
        }
        for neither in ["", "Yes, but not that one.", "No, do it.", "Put it in.", "Scroll down.", "Yesterday."] {
            assert_eq!(answer(neither), None, "{neither}");
        }
    }

    /// With a video on, only a yes that names Mike lets a deletion through.
    #[test]
    fn a_yes_may_need_the_name() {
        for (said, means) in [("Yes.", None), ("Ja, doe maar.", None), ("Mike, yes.", Some(true)), ("Hey Mike, go ahead.", Some(true)), ("No.", Some(false)), ("Mike, no.", Some(false)), ("Mike.", None)] {
            assert_eq!(answer_by_name(said, "Mike"), means, "{said}");
        }
    }

    /// Silence, a microphone that fails and words that aren't an answer
    /// all end as a no, and the person is asked at most twice.
    #[test]
    fn asks_twice_and_then_takes_it_as_a_no() {
        let ask = |answers: &[Option<&str>]| {
            let mut asked = 0;
            let a = settle(|again| {
                assert_eq!(again, asked > 0);
                asked += 1;
                Ok(answers[asked - 1].map(str::to_owned))
            });
            (a.yes, asked)
        };
        assert_eq!(ask(&[Some("Yes.")]), (true, 1));
        assert_eq!(ask(&[Some("Scroll down."), Some("Ja.")]), (true, 2));
        assert_eq!(ask(&[Some("Scroll down."), Some("Scroll down.")]), (false, 2));
        // (Somebody said something, and the speech model gave no words for it.)
        assert_eq!(ask(&[Some(""), Some("Yes.")]), (true, 2));
        assert_eq!(ask(&[None]), (false, 1));
        assert!(!settle(|_| Err("no microphone".into())).yes);
    }
}
