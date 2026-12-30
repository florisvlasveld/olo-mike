//! hark-window: Hark without a terminal (docs/DESIGN.md, "The window").
//! It runs Hark itself (`hark listen --window`) on its Agent Screen, holds
//! the shortcut that talks to it, and shows what Hark hears and does beside
//! the screen it acts on. Its window closed, it stays: the shortcut goes on
//! working, and Hark's icon in Deskbar opens the window again. Quit ends
//! Hark as well.

mod core;
mod feed;
mod hub;
mod kept;
mod keys;
#[path = "../model.rs"]
#[allow(dead_code)]
mod model;
#[path = "../protocol.rs"]
#[allow(dead_code)]
mod protocol;
mod settings;
mod view;
#[path = "../wire.rs"]
mod wire;

use std::process::ExitCode;

use olo_kit::{
    WindowHandle,
    instance::{self, Launch},
};

const APP_ID: &str = "olo.hark";

const USAGE: &str = "usage: hark-window [--screen NAME] [--hidden] [-- ARGS…]
       hark-window --install | --uninstall

Hark in a window: talk to it with a shortcut, see what it does, and choose
how it listens. NAME is the Agent Screen it acts on, by default the
settings' (act.screen). --hidden starts it with no window: the shortcut
works, and its icon in Deskbar opens the window. ARGS go to `hark listen`.
--install puts Hark among your applications, --uninstall takes it out.";

/// Asks the program to show its window.
pub struct Show;

/// Puts Hark among the person's applications, started from where this
/// program is, or takes it out: what was done.
fn listed(on: bool) -> std::io::Result<String> {
    let folder = olo_xdg::user_data_home().ok_or_else(|| std::io::Error::other("there is no home folder"))?.join("applications");
    let entry = folder.join(format!("{APP_ID}.desktop"));
    if !on {
        return match std::fs::remove_file(&entry) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok("Hark is no longer among your applications.".into()),
        };
    }
    let me = std::env::current_exe()?;
    // (Quoted, as the desktop entry's rules have it for a path with spaces.)
    let program = me.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$").replace('%', "%%");
    std::fs::create_dir_all(&folder)?;
    std::fs::write(&entry, format!("[Desktop Entry]\nType=Application\nName=Hark\nComment=Do things by voice\nIcon=microphone\nExec=\"{program}\"\nTerminal=false\nCategories=Utility;\nStartupWMClass={APP_ID}\n"))?;
    Ok(format!("Hark is among your applications now ({}).", entry.display()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mine, harks) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], args[i + 1..].to_vec()),
        None => (&args[..], Vec::new()),
    };
    let (mut screen, mut hidden) = (None, false);
    let mut rest = mine.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--install" | "--uninstall" => {
                return match listed(arg == "--install") {
                    Ok(said) => {
                        println!("{said}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("hark-window: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            "--hidden" => hidden = true,
            "--screen" if rest.len() > 0 => screen = rest.next().cloned(),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    if instance::forward(APP_ID, &[]) {
        return ExitCode::SUCCESS;
    }
    olo_kit::run(APP_ID, move |app| {
        olo_kit::stay_resident();
        hub::start(screen, harks);
        let mut window: Option<WindowHandle<view::Hark>> = None;
        if !hidden {
            olo_kit::open_or_raise(&mut window, view::options(), view::Hark::new);
        }
        instance::listen(APP_ID, olo_kit::proxy());
        olo_kit::message_handler(app, move |message, _| {
            if message.is::<Launch>() || message.is::<Show>() {
                olo_kit::open_or_raise(&mut window, view::options(), view::Hark::new);
            }
        });
        olo_kit::on_looper_exit(hub::end);
    });
    ExitCode::SUCCESS
}
