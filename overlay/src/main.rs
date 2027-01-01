//! mike-overlay: what Mike hears and does, at the top of the screen it
//! acts on (docs/DESIGN.md, "Telling the person"). Mike starts it on that
//! screen (`olo-screen run SCREEN mike-overlay --screen SCREEN`) and
//! talks to it over `$XDG_RUNTIME_DIR/mike/overlay-SCREEN.sock`, one JSON
//! object a line ([`protocol`]). With nothing to say it shows nothing and
//! does nothing: no frame is drawn and no thread wakes until Mike writes.

mod bar;
mod columns;
mod highlight;
#[allow(dead_code)]
mod markdown;
mod model;
mod protocol;
mod server;
mod words;

use std::{path::PathBuf, process::ExitCode};

use olo_kit::{LayerKeyboard, LayerShellLayer, WindowOptions};

const USAGE: &str = "usage: mike-overlay --screen NAME [--socket PATH]

Shows what Mike hears and does at the top of the screen it runs on, and
takes the person's clicks on its buttons. Mike connects to PATH, by
default $XDG_RUNTIME_DIR/mike/overlay-NAME.sock, and writes one JSON
object a line (docs/DESIGN.md in Mike, \"Overlay protocol\").";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let Some(screen) = value("--screen") else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let path = value("--socket").map(PathBuf::from).unwrap_or_else(|| protocol::socket_path(&screen));
    words::beside_olos();
    let listener = match server::bind(&path) {
        Ok(Some(listener)) => listener,
        Ok(None) => {
            eprintln!("mike-overlay: another overlay listens on {}; Mike talks to that one", path.display());
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("mike-overlay: can't listen on {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    olo_kit::run("mike.overlay", move |_| {
        // (A service of Mike's, never listed among the person's programs.)
        olo_kit::background_app();
        let options = WindowOptions::new("Mike", 1.0, 1.0).no_panel().layer("mike-overlay", LayerShellLayer::Overlay, bar::TOP).layer_options(|l| {
            l.margin = (bar::MARGIN, 0, 0, 0);
            l.exclusive_zone = bar::ZONE;
            l.keyboard = LayerKeyboard::None;
        });
        let window = olo_kit::open_window(options, |cx| {
            // (Nothing takes a click until there's a button to press.)
            cx.set_input_region(Some(Vec::new()));
            bar::Bar::new()
        });
        let to = window.messenger();
        server::serve(listener, path, move |heard| to.send(bar::Msg::Heard(heard)));
    });
    ExitCode::SUCCESS
}
