//! mike: Mike as a person starts it (docs/DESIGN.md, "The window"). It runs
//! Mike itself (`mike-core listen --window`) on its Agent Screen, holds
//! the shortcut that talks to it, and shows what Mike hears and does beside
//! the screen it acts on. Its window closed, it stays: the shortcut goes on
//! working, and Mike's icon in Deskbar opens the window again. Quit ends
//! Mike as well.
//!
//! What it is told to do in a terminal (`mike listen`, `mike settings`) it
//! leaves to `mike-core`: that one becomes this process.

#[path = "../columns.rs"]
mod columns;
mod core;
mod corrections;
mod diary;
mod feed;
mod fit;
mod hearing;
mod hub;
mod kept;
mod keys;
#[path = "../markdown.rs"]
#[allow(dead_code)]
mod markdown;
mod marked;
mod memory;
#[path = "../model.rs"]
#[allow(dead_code)]
mod model;
mod models;
#[path = "../protocol.rs"]
#[allow(dead_code)]
mod protocol;
mod reply;
mod said;
mod services;
mod settings;
mod strip;
mod update;
mod view;
mod voices;
#[path = "../wire.rs"]
mod wire;
#[path = "../words.rs"]
mod words;

use std::{os::unix::process::CommandExt as _, process::ExitCode};

use olo_kit::{
    WindowHandle,
    instance::{self, Launch},
};

const APP_ID: &str = "io.github.florisvlasveld.Mike";

const USAGE: &str = "usage: mike [--screen NAME] [--hidden] [-- ARGS…]
       mike listen|hear|say|chat|settings|cost… [ARGS…]
       mike --version | --check-update | --update

Mike in a window: talk to it with a shortcut, see what it does, and choose
how it listens. NAME is the Agent Screen it acts on, by default the
settings' (act.screen). --hidden starts it with no window: the shortcut
works, and its icon in Deskbar opens the window. ARGS go to `mike listen`.

`mike listen` and the others do one thing in a terminal, without the window.

--check-update asks GitHub whether there is a newer Mike, and --update
installs it. Both print JSON.";

/// The release this is, “2026.12.29-1”, or the Olo release it was built for
/// from source, “2026.12.29-dev”.
pub fn version() -> String {
    let of = |tag: &str| tag.trim_start_matches('v').to_owned();
    match (option_env!("MIKE_RELEASE"), option_env!("MIKE_OLO_TAG")) {
        (Some(release), _) if !release.is_empty() => of(release),
        (_, tag) => format!("{}-dev", of(tag.unwrap_or(env!("CARGO_PKG_VERSION")))),
    }
}

/// Asks the program to show its window.
pub struct Show;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some("--version") => {
            println!("mike {}", version());
            return ExitCode::SUCCESS;
        }
        Some("--check-update" | "--update") => return olo_app_update::command(update::app(), &args, || None).unwrap_or(ExitCode::FAILURE),
        Some(verb) if !verb.starts_with('-') => {
            let core = core::program();
            let e = std::process::Command::new(&core).args(&args).exec();
            eprintln!("mike: {} can't be started: {e}", core.display());
            return ExitCode::FAILURE;
        }
        _ => {}
    }
    let (mine, mikes) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], args[i + 1..].to_vec()),
        None => (&args[..], Vec::new()),
    };
    let (mut screen, mut hidden) = (None, false);
    let mut rest = mine.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--hidden" => hidden = true,
            "--screen" if rest.len() > 0 => screen = rest.next().cloned(),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    // SAFETY: nothing else runs yet that reads or sets the environment.
    // (For each way this program starts the screen: `olo-screen`, and the
    // pane's Start Screen.)
    unsafe { std::env::set_var(fit::RESIZABLE, "1") };
    words::beside_olos();
    if instance::forward(APP_ID, &[]) {
        return ExitCode::SUCCESS;
    }
    // (While the program still has its name.)
    update::updates();
    olo_kit::run(APP_ID, move |app| {
        olo_kit::stay_resident();
        olo_kit::app_menu::set_app_name("Mike".into());
        hub::start(screen, mikes);
        // The program was replaced, by an update of Mike's or of Olo's: it
        // goes on as the new one, once it has nothing to do.
        olo_kit::on_upgrade(|windows| Some(hub::hub().leave(windows)));
        olo_kit::on_upgrade_failed(|| hub::hub().stay());
        olo_kit::upgrade_waits_while(|| !olo_kit::compositor_lost() && hub::hub().busy());
        let shown = match olo_kit::restored_state() {
            Some(state) => hub::hub().go_on(&state),
            None => !hidden,
        };
        let mut window: Option<WindowHandle<view::Mike>> = None;
        if shown {
            olo_kit::open_or_raise(&mut window, view::options(), view::Mike::new);
        }
        if let Some(program) = update::program() {
            std::mem::forget(olo_kit::watch::watch([program], |_| update::follow()));
        }
        instance::listen(APP_ID, olo_kit::proxy());
        olo_kit::message_handler(app, move |message, _| {
            if message.is::<Launch>() || message.is::<Show>() {
                olo_kit::open_or_raise(&mut window, view::options(), view::Mike::new);
            }
        });
        olo_kit::on_looper_exit(hub::end);
    });
    update::written();
    ExitCode::SUCCESS
}
