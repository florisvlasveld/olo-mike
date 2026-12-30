//! What Mike makes of a sentence in another language: `readings CODE
//! SENTENCE…` prints the English it is taken for, for whoever writes or
//! checks `data/speech/CODE.txt`. `MIKE_LANGUAGE=CODE` turns the language on
//! where the settings don't.

fn main() {
    let mut args = std::env::args().skip(1);
    let code = args.next().unwrap_or_default();
    let Some(tongue) = mike::tongue::all().iter().find(|t| t.code == code) else {
        eprintln!("There is no data/speech/{code}.txt.");
        std::process::exit(2);
    };
    for said in args {
        println!("{said}");
        if let Some(c) = mike::control::control(&said) {
            println!("  to Mike itself: {c:?}");
        }
        for r in tongue.english(&said) {
            println!("  {}{}{}", r.english, if r.bare { "  (only as a name)" } else { "" }, r.joined.map(|j| format!("  (joined by “{j}”)")).unwrap_or_default());
        }
    }
}
