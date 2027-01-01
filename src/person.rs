//! What the person is called, for the mails and letters that end in it and
//! the forms that ask for it. The name is the one in their account on this
//! computer, another one from the settings (`memory.name`), or none. A model
//! hears of it only when a command, or what is in front, is about a mail, a
//! letter or a form: it goes to whoever runs that model.

use std::ffi::CStr;

use crate::{
    fast,
    memo::in_front,
    screen::Context,
    told::Told,
};

/// The setting for the name in the account.
pub const ACCOUNT: &str = "account";

/// The person's name by the settings; none when they want none used.
pub fn name() -> Option<String> {
    called(&crate::settings::get().memory.name, account)
}

fn called(setting: &str, account: impl Fn() -> Option<String>) -> Option<String> {
    let name = if setting == ACCOUNT { account() } else { Some(setting.trim().to_owned()) };
    name.filter(|n| !n.is_empty())
}

/// The full name in the person's account (the first part of its GECOS
/// field); none when it is empty, or only repeats the name they sign in with.
pub fn account() -> Option<String> {
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let (mut room, mut found) = (vec![0 as libc::c_char; 16 * 1024], std::ptr::null_mut());
    // SAFETY: each pointer is to something that lives until the end of this
    // function, and `room` is as long as it says.
    let failed = unsafe { libc::getpwuid_r(libc::geteuid(), &mut entry, room.as_mut_ptr(), room.len(), &mut found) };
    if failed != 0 || found.is_null() {
        return None;
    }
    // SAFETY: a field that isn't null is a string in `room`.
    let text = |p: *const libc::c_char| (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
    full(&text(entry.pw_gecos)?, &text(entry.pw_name)?)
}

fn full(gecos: &str, login: &str) -> Option<String> {
    let name = gecos.split(',').next().unwrap_or("").trim();
    (!name.is_empty() && !name.eq_ignore_ascii_case(login) && name.chars().count() <= 100 && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

/// Words for a mail, a letter, a form and signing, in the languages Mike
/// speaks. One with `*` is the beginning of a word.
const WRITES: &[&str] = &[
    "mail*", "email*", "gmail", "courriel*", "correo", "correos", "correio", "letter", "brief", "briefje", "brieven", "briefe", "lettre", "carta", "lettera", "reply", "sign", "signed", "signature", "onderteken*", "handtekening",
    "unterschr*", "signe", "signer", "signez", "firma", "firmar", "firmare", "fírmalo", "assinar", "assine", "assinatura", "form", "forms", "formulier*", "formular", "formulare", "formulaire*", "formulario*", "formulário*", "modulo",
    "invullen", "ausfüllen", "remplir", "remplis", "remplissez", "rellena", "rellenar", "rellene", "compilare", "compila", "preencher", "preencha",
];
/// The same, of more than one word.
const WRITES_TOO: &[&str] = &["fill in", "fill out", "fill this in", "fill it in", "fill this out", "fill it out", "my name", "mijn naam", "mein name", "meinem namen", "mon nom", "mi nombre", "il mio nome", "meu nome"];
/// And where words have no spaces between them.
const WRITES_SOLID: &[&str] = &["邮件", "郵件", "電郵", "写信", "寫信", "信件", "签名", "簽名", "署名", "表单", "表單", "填写", "填寫", "我的名字", "メール", "手紙", "サイン", "フォーム", "記入", "私の名前", "메일", "편지", "서명", "양식", "작성", "내 이름", "제 이름"];

/// Words in a field's name that ask for a person's name, and those that make
/// it the name of something else.
const NAMES: &[&str] = &["name", "firstname", "lastname", "surname", "fullname", "naam", "voornaam", "achternaam", "vorname", "nachname", "nom", "prénom", "nombre", "apellido", "apellidos", "nome", "cognome", "sobrenome"];
const NAMES_SOLID: &[&str] = &["姓名", "氏名", "お名前", "이름", "성명"];
const OTHER_NAMES: &[&str] = &["file", "folder", "user", "display", "host", "computer", "network", "profile", "project", "bestand", "map", "gebruiker", "datei", "ordner", "fichier", "dossier", "archivo", "carpeta", "file", "cartella", "arquivo", "pasta"];

/// What the person said when they told Mike their name themselves.
const TOLD: &[&str] = &[
    "my name is", "call me", "mijn naam is", "ik heet", "noem me", "mein name ist", "ich heiße", "je m'appelle", "je m’appelle", "mon nom est", "me llamo", "mi nombre es", "mi chiamo", "il mio nome è", "me chamo", "meu nome é", "我叫", "我的名字是", "私の名前は",
    "제 이름은", "내 이름은",
];

/// Whether `said` is about a mail, a letter or a form, or about signing one.
fn writes(said: &str) -> bool {
    let w = fast::words(said);
    let is = |w: &str| WRITES.iter().any(|k| k.strip_suffix('*').map_or(w == *k, |start| w.starts_with(start)));
    // (“Sign in” is no signature.)
    let signs_in = w.windows(2).any(|p| p[0] == "sign" && matches!(p[1].as_str(), "in" | "out"));
    // (English has the word for a Dutch or German letter for what is short.)
    let short = w.iter().position(|w| w == "brief").is_some_and(|i| i > 0 && matches!(w[i - 1].as_str(), "a" | "the" | "in" | "and" | "be" | "very") || w.get(i + 1).is_some_and(|n| n == "me"));
    let all = format!(" {} ", w.join(" "));
    w.iter().any(|w| is(w) && !(signs_in && w == "sign") && !(short && w == "brief")) || WRITES_TOO.iter().any(|k| all.contains(&format!(" {k} "))) || WRITES_SOLID.iter().any(|k| said.contains(k))
}

/// Whether a mail is in front, or something that asks for a name.
fn in_view(ctx: &Context) -> bool {
    let Some(window) = ctx.focused_window().filter(|w| w.kept_out.is_none()) else { return false };
    let mails = |text: &str| fast::words(text).iter().any(|w| matches!(w.as_str(), "mail" | "email" | "gmail" | "outlook"));
    let app = in_front(ctx).and_then(|name| ctx.apps.iter().find(|a| a.name == name));
    let asks = |name: &str| {
        let w = fast::words(name);
        w.iter().any(|w| NAMES.contains(&w.as_str())) && !w.iter().any(|w| OTHER_NAMES.contains(&w.as_str())) || NAMES_SOLID.iter().any(|k| name.contains(k))
    };
    mails(&window.title)
        || app.is_some_and(|a| mails(&a.name) || a.about.iter().any(|k| mails(k)))
        || ctx.focused.iter().flat_map(|t| &t.nodes).any(|n| n.role == "TextInput" && n.name.as_deref().is_some_and(asks))
}

/// What a model is told of the person's name, when `said` or what is in front
/// calls for it. What they told Mike of it themselves comes first.
pub fn note(said: &str, ctx: &Context, told: &Told) -> Option<String> {
    let name = name()?;
    about(&name, said, ctx, told)
}

fn about(name: &str, said: &str, ctx: &Context, told: &Told) -> Option<String> {
    if !writes(said) && !in_view(ctx) {
        return None;
    }
    let own = told.memos.iter().rev().find(|m| {
        let said = m.said.to_lowercase();
        TOLD.iter().any(|t| said.starts_with(t))
    });
    let name = own.map_or_else(|| format!("by their account on this computer: {name}."), |m| format!("as they said it: “{}”.", m.said));
    Some(format!("The person's name, {name} It is for signing a mail or a letter and for filling in a form. Don't call them by it, and don't mention it otherwise."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        memo::Memo,
        screen::{App, Window},
    };

    fn about_robin(said: &str, ctx: &Context) -> Option<String> {
        about("Robin Vermeer", said, ctx, &Told::default())
    }

    fn in_app(name: &str, about: &[&str], title: &str) -> Context {
        let apps = vec![App { name: name.into(), id: name.to_lowercase(), about: about.iter().map(|a| a.to_string()).collect(), ..App::default() }];
        Context { apps, windows: vec![Window { id: 1, app_id: name.to_lowercase(), title: title.into(), focused: true, ..Window::default() }], ..Context::default() }
    }

    #[test]
    fn a_name_is_the_first_part_of_the_account() {
        assert_eq!(full("Robin Vermeer,,,", "robin").as_deref(), Some("Robin Vermeer"));
        for (gecos, login) in [("", "robin"), (",,,", "robin"), ("Robin", "robin"), ("Robin\nVermeer", "r")] {
            assert_eq!(full(gecos, login), None, "{gecos:?}");
        }
        let account = || Some("Robin Vermeer".to_owned());
        assert_eq!(called(ACCOUNT, account).as_deref(), Some("Robin Vermeer"));
        assert_eq!(called("Noor", account).as_deref(), Some("Noor"));
        assert_eq!((called("", account), called(ACCOUNT, || None)), (None, None));
    }

    #[test]
    fn goes_along_with_mails_letters_and_forms_alone() {
        let desk = in_app("DeskCalc", &["Calculator"], "DeskCalc");
        for said in [
            "Write a mail to Noor that I'm late",
            "Reply that Friday is fine",
            "Write a letter to the landlord",
            "Sign it",
            "Fill this in for me",
            "Put my name under it",
            "Schrijf een mailtje aan Noor",
            "Maak een brief aan de gemeente",
            "Onderteken het met mijn naam",
            "Kun je dit formulier invullen?",
            "Schreib eine E-Mail an Noor",
            "Écris une lettre à Noor",
            "给Noor写一封邮件",
            "このフォームに記入して",
            "메일을 보내 줘",
        ] {
            assert!(about_robin(said, &desk).is_some_and(|n| n.contains("Robin Vermeer")), "{said}");
        }
        for said in ["Make the letters bigger", "What is 12 times 8?", "Sign in to the forum", "Open the newest photo", "Zet het in een tabel", "Who is Robin Vermeer?", "Format the disk", "Rename this file", "Explain it in brief", "Brief me on the news"] {
            assert_eq!(about_robin(said, &desk), None, "{said}");
        }
    }

    #[test]
    fn goes_along_with_what_is_in_front() {
        let said = "Tell Noor that I'll be late";
        assert_eq!(about_robin(said, &in_app("StyledEdit", &["Text Editor"], "notes.txt")), None);
        assert!(about_robin(said, &in_app("Thunderbird", &["Mail Client", "Email"], "Write: Friday")).is_some());
        assert!(about_robin(said, &in_app("Chrome", &["Web Browser"], "Inbox (3) - Gmail")).is_some());
        let field = |name: &str| {
            let mut ctx = in_app("Chrome", &["Web Browser"], "Library card");
            ctx.focused = Some(serde_json::from_value(serde_json::json!({"window": 1, "app_id": "chrome", "title": "", "nodes": [{"id": 1, "role": "TextInput", "name": name}]})).unwrap());
            about_robin("Do the rest", &ctx).is_some()
        };
        assert!(field("Your full name") && field("Achternaam") && field("姓名"));
        assert!(!field("File name") && !field("Username") && !field("Search"));
    }

    /// “Remember that my name is Robin” counts before the account.
    #[test]
    fn what_they_told_mike_comes_first() {
        let memo = |said: &str| Memo { said: said.into(), ..Memo::default() };
        let told = Told { memos: vec![memo("I like my mails short"), memo("My name is Robin, not Robert")], ..Told::default() };
        let note = about("Robert Vermeer", "Write a mail to Noor", &in_app("DeskCalc", &[], "DeskCalc"), &told).unwrap();
        assert!(note.contains("“My name is Robin, not Robert”") && !note.contains("Robert Vermeer"), "{note}");
    }
}
