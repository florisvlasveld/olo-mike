//! Lists of corrections from a web address (docs/CORRECTIONS.md, "Web
//! addresses"): fetched when Mike starts, once a day, and when the person
//! asks. When that fails the last good list stays, and it is kept why.
//!
//! A key for the address is kept as a provider's is, in a file only the
//! person can read, and goes to that address and to no other.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use ureq::http::{HeaderName, HeaderValue, Uri};

use crate::{
    corrections::{self, Book, Failed, List, Web},
    journal, keys,
    lists::{self, LARGEST},
    providers, settings,
};

/// What an address asks for, as the person gives it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Key {
    pub key: String,
    /// The header it goes in; empty for `Authorization`.
    pub header: String,
}

impl Key {
    /// What was given: JSON, the key alone, or nothing.
    pub fn read(given: &str) -> Result<Key, String> {
        match given.trim() {
            // (What serde says of JSON it can't read may quote it, a key too.)
            json if json.starts_with('{') => serde_json::from_str(json).map_err(|_| "what to give with an address is JSON, with a key and a header".into()),
            key => Ok(Key { key: key.into(), header: String::new() }),
        }
    }

    /// The header that has it; none without a key. In `Authorization` a key
    /// of one word is a bearer token.
    fn header(&self) -> Result<Option<(HeaderName, HeaderValue)>, String> {
        let (key, name) = (self.key.trim(), Some(self.header.trim()).filter(|h| !h.is_empty()).unwrap_or("Authorization"));
        if key.is_empty() {
            return Ok(None);
        }
        let bearer = name.eq_ignore_ascii_case("authorization") && !key.contains(' ');
        let value = if bearer { format!("Bearer {key}") } else { key.to_owned() };
        let (Ok(name), Ok(mut value)) = (HeaderName::try_from(name), HeaderValue::try_from(value)) else { return Err("Mike can’t send this key, or not in this header.".into()) };
        value.set_sensitive(true);
        Ok(Some((name, value)))
    }
}

/// Whether `place` is an address and not a file.
pub fn is_address(place: &str) -> bool {
    place.contains("://")
}

/// What the person knows the list at `url` by: the address without what is
/// the same for all, and without what may be a key.
pub fn called(url: &str) -> String {
    let rest = url.trim().split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.split('#').next().unwrap_or_default();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = path.split_once('/').unwrap_or((path, ""));
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let shown: Vec<&str> = query.split('&').filter(|p| !p.is_empty() && !settings::secret_name(p.split('=').next().unwrap_or_default())).collect();
    let path = format!("{host}/{path}");
    let path = path.trim_end_matches('/');
    if shown.is_empty() { path.to_owned() } else { format!("{path}?{}", shown.join("&")) }
}

/// What is at `url`.
pub fn fetch(url: &str, key: &Key) -> Result<Vec<u8>, String> {
    let (url, here) = (url.trim(), providers::here(url.trim()));
    if !providers::may_have_a_key(url) || url.parse::<Uri>().is_err() {
        return Err("Mike looks only at https addresses, and at http on this computer.".into());
    }
    let header = key.header()?;
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .https_only(!here)
        // (With a key it goes nowhere else, as that would get the key.)
        .max_redirects(if header.is_some() || here { 0 } else { 5 })
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("mike/", env!("CARGO_PKG_VERSION")));
    if here {
        config = config.proxy(None);
    }
    let agent: ureq::Agent = config.build().into();
    let mut request = agent.get(url).header("accept", "application/json, text/csv, text/plain, */*;q=0.5");
    if let Some((name, value)) = header {
        request = request.header(name, value);
    }
    const ELSEWHERE: &str = "It sends Mike on to another address. Give that one.";
    const NOBODY: &str = "Nothing answers at this address.";
    let mut reply = request.call().map_err(|e| match e {
        ureq::Error::RequireHttpsOnly(_) | ureq::Error::TooManyRedirects => ELSEWHERE,
        _ => NOBODY,
    })?;
    match reply.status().as_u16() {
        200..=299 => {}
        300..=399 => return Err(ELSEWHERE.into()),
        401 | 403 => return Err("It asks for a key, or refuses this one.".into()),
        404 | 410 => return Err("There is nothing at this address.".into()),
        429 | 500.. => return Err("The server there can’t answer now.".into()),
        _ => return Err("It doesn’t give a list.".into()),
    }
    // (One more than is allowed, for the reader of lists to say so. ureq's own
    // limit counts what comes in, which may be compressed.)
    let mut bytes = Vec::new();
    reply.body_mut().as_reader().take(LARGEST as u64 + 1).read_to_end(&mut bytes).map_err(|_| "It stopped halfway.")?;
    Ok(bytes)
}

/// The file with the key for the list `id`, where no provider's can be.
fn key_file(id: &str) -> PathBuf {
    settings::dir().join("keys/corrections").join(id)
}

/// Those there are.
pub(crate) fn key_files() -> Vec<PathBuf> {
    std::fs::read_dir(key_file("")).into_iter().flatten().flatten().map(|f| f.path()).collect()
}

/// Keeps `key` for the list `id`, or forgets what was kept for it.
pub fn keep_key(id: &str, key: &str) -> Result<(), String> {
    let file = key_file(id);
    let told = |e: std::io::Error| format!("{}: {e}", file.display());
    match key.trim() {
        "" => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(told(e)),
            _ => Ok(()),
        },
        key => keys::keep(&file, key).map_err(told),
    }
}

/// The key kept for the list `id`.
fn key(id: &str, web: &Web) -> Result<Key, String> {
    let file = key_file(id);
    let key = if file.exists() { settings::secret(&file)? } else { String::new() };
    Ok(Key { key, header: web.header.clone() })
}

/// Fetches those of the lists in `folder` that have an address and that
/// `which` names again, and keeps what came of it. The ones it looked at,
/// and why one failed.
pub fn refresh(folder: &Path, which: impl Fn(&str, &List) -> bool) -> Vec<(String, Result<(), String>)> {
    let mut looked = Vec::new();
    for (id, was) in Book::read(folder).0.lists {
        let Some(web) = was.web.as_ref().filter(|_| which(&id, &was)) else { continue };
        let found = key(&id, web).and_then(|k| fetch(&web.url, &k)).and_then(|bytes| lists::read(&bytes, web.swap, web.first));
        // (Read again: the person may have removed it meanwhile.)
        let mut book = Book::read(folder).0;
        let Some(list) = book.lists.get_mut(&id).filter(|l| l.web.as_ref().is_some_and(|w| w.url == web.url)) else { continue };
        let web = list.web.as_mut().expect("it has one");
        let how = match found {
            Ok(found) => {
                web.failed = None;
                (list.at, list.patterns, list.words) = (journal::now(), found.patterns, found.words);
                Ok(())
            }
            Err(why) => {
                web.failed = Some(Failed { at: journal::now(), why: why.clone() });
                Err(why)
            }
        };
        looked.push((list.from.clone(), book.keep_list(folder, &id).and(how)));
    }
    looked
}

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

/// Whether `list` is to be fetched at `now`: a day after it was, and an
/// hour after that failed. When Mike `starts`, unless that was just now.
fn is_due(list: &List, now: u64, starts: bool) -> bool {
    let Some(web) = &list.web else { return false };
    let tried = web.failed.as_ref().map_or(list.at, |f| f.at);
    // (A clock that was put back is no reason to wait for years.)
    let since = |at: u64| now.checked_sub(at).unwrap_or(DAY);
    since(tried) >= HOUR && (starts || since(list.at) >= DAY)
}

/// Keeps the lists with an address up to date for as long as Mike runs.
pub fn keep_up() {
    let folder = corrections::folder();
    // (What is there is judged first, as a command may come at once.)
    corrections::now();
    let mut starts = true;
    loop {
        for (from, how) in refresh(&folder, |_, l| is_due(l, journal::now(), starts)) {
            if let Err(why) = how {
                eprintln!("mike: the corrections of {from} stay as they were: {why}");
            }
        }
        // (Judged now, and not at the next command.)
        corrections::now();
        starts = false;
        std::thread::sleep(Duration::from_secs(HOUR));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;

    /// A server that gives these answers, one for each request, and what it
    /// was asked.
    fn server(answers: Vec<String>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let serve = move || {
            let mut asked = Vec::new();
            for answer in answers {
                let (mut to, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut part = [0; 1024];
                while !request.ends_with(b"\r\n\r\n") {
                    let n = to.read(&mut part).unwrap();
                    request.extend_from_slice(&part[..n]);
                }
                asked.push(String::from_utf8(request).unwrap());
                // (One that is too large isn't read to its end.)
                let _ = to.write_all(answer.as_bytes());
            }
            asked
        };
        (base, std::thread::spawn(serve))
    }

    fn answer(status: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn says_why_an_address_gives_no_list() {
        let none = Key::default();
        for url in ["http://example.com/names.json", "ftp://example.com/names", "https://", "file:///etc/passwd", "http://127.0.0.1.example.com/"] {
            assert!(fetch(url, &none).unwrap_err().contains("https addresses"), "{url}");
        }
        let cases = [("401 Unauthorized", "asks for a key"), ("404 Not Found", "nothing at this address"), ("503 Busy", "can’t answer now"), ("302 Found\r\nlocation: http://127.0.0.1:1/", "another address"), ("418 Teapot", "doesn’t give a list")];
        let (base, served) = server(cases.iter().map(|(status, _)| answer(status, "")).chain([answer("200 OK", &"a".repeat(LARGEST + 9))]).collect());
        let words = include_str!("../overlay/src/words.txt");
        for (_, why) in cases {
            let e = fetch(&base, &none).unwrap_err();
            assert!(e.contains(why), "{e}");
            assert!(words.contains(&format!("\n{e}\nnl: ")), "no translation: {e}");
        }
        assert_eq!(fetch(&base, &none).unwrap().len(), LARGEST + 1);
        served.join().unwrap();
        // (Nobody is there any more.)
        assert_eq!(fetch(&base, &none).unwrap_err(), "Nothing answers at this address.");
        for e in ["Nothing answers at this address.", "It stopped halfway.", "Mike looks only at https addresses, and at http on this computer.", "Mike can’t send this key, or not in this header."] {
            assert!(words.contains(&format!("\n{e}\nnl: ")), "no translation: {e}");
        }
    }

    #[test]
    fn a_key_goes_in_its_header() {
        let (base, served) = server(vec![answer("200 OK", "a,b"); 4]);
        for (key, header) in [("secret-1", ""), ("Token secret-2", "authorization"), ("secret-3", "X-Api-Key"), ("", "X-Api-Key")] {
            assert_eq!(fetch(&base, &Key { key: key.into(), header: header.into() }).unwrap(), b"a,b");
        }
        let asked = served.join().unwrap();
        let sent = |i: usize| asked[i].lines().find(|l| l.contains("secret")).map(str::to_lowercase);
        assert_eq!([sent(0), sent(1), sent(2), sent(3)], [Some("authorization: bearer secret-1".into()), Some("authorization: token secret-2".into()), Some("x-api-key: secret-3".into()), None]);
        for (key, header) in [("two\nlines", ""), ("fine", "not: a name")] {
            assert!(fetch(&base, &Key { key: key.into(), header: header.into() }).unwrap_err().contains("can’t send"));
        }
        assert_eq!(Key::read("{\"key\":\"k\",\"header\":\"X-Api-Key\"}").unwrap(), Key { key: "k".into(), header: "X-Api-Key".into() });
        assert_eq!(Key::read(" k\n").unwrap().key, "k");
        assert!(!Key::read("{\"kye\":\"secret\"}").unwrap_err().contains("secret"));
    }

    #[test]
    fn a_list_is_called_by_its_address_without_a_key() {
        for (url, name) in [
            ("https://example.com/names.json", "example.com/names.json"),
            ("https://robin:secret@example.com/", "example.com"),
            ("https://example.com/v1/words?context=work&api_key=secret&access_token=secret#top", "example.com/v1/words?context=work"),
            ("http://localhost:8080/words?token=secret", "localhost:8080/words"),
        ] {
            assert_eq!(called(url), name);
        }
    }

    /// The last good list stays when its address fails, and the side that was
    /// settled stays settled when the list grows.
    #[test]
    fn a_list_is_brought_up_to_date() {
        let folder = std::env::temp_dir().join(format!("mike-fetched-{}", std::process::id()));
        let (base, served) = server(vec![answer("200 OK", "Kowalska = Kalska\nWieringa = Wieringer\nLisbon = Lisbonne\nOlo = Lisbonne\n"), answer("500 Broken", "")]);
        let web = Web { url: base.clone(), first: Some(false), ..Web::default() };
        let list = List { from: called(&base), at: 1, words: vec![corrections::Word { meant: "Kowalska".into(), heard: vec!["Kalska".into()] }], web: Some(web), ..List::default() };
        let mut book = Book::default();
        let id = book.take(list);
        book.keep_list(&folder, &id).unwrap();
        let file = Book::default().take(List { from: "a file".into(), ..List::default() });
        assert!(refresh(&folder, |id, _| id == file).is_empty());
        assert_eq!(refresh(&folder, |_, _| true), [(called(&base), Ok(()))]);
        let now = Book::read(&folder).0.lists.remove(&id).unwrap();
        let meant: Vec<&str> = now.words.iter().map(|w| w.meant.as_str()).collect();
        assert!(now.at > 1 && meant == ["Kowalska", "Wieringa", "Lisbon", "Olo"], "{now:?}");
        assert!(refresh(&folder, |_, _| true)[0].1.is_err());
        let then = Book::read(&folder).0.lists.remove(&id).unwrap();
        assert_eq!((&then.words, then.at), (&now.words, now.at));
        assert_eq!(then.web.unwrap().failed.unwrap().why, "The server there can’t answer now.");
        served.join().unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn once_a_day_and_when_mike_starts() {
        let list = |at: u64, failed: Option<u64>| List { at, web: Some(Web { failed: failed.map(|at| Failed { at, why: String::new() }), ..Web::default() }), ..List::default() };
        let now = 100 * DAY;
        let due = |l: &List| (is_due(l, now, false), is_due(l, now, true));
        assert_eq!(due(&list(now - DAY, None)), (true, true));
        assert_eq!(due(&list(now - 2 * HOUR, None)), (false, true));
        assert_eq!(due(&list(now - 60, None)), (false, false));
        assert_eq!(due(&list(now - 3 * DAY, Some(now - 60))), (false, false));
        assert_eq!(due(&list(now - 3 * DAY, Some(now - HOUR))), (true, true));
        assert_eq!(due(&list(now + DAY, None)), (true, true));
        assert_eq!(due(&List::default()), (false, false));
    }
}
