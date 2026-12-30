//! How much of what people say the fast path does by itself: `everyday
//! FILE… [--misses]` plans each case of files like `tests/eval/*.json` on its
//! saved screen, with no model, and says how many it did right, left to the
//! model, or got wrong. Something is taken to be selected (Copy is on), and
//! commands that are off on the saved screen are judged as if they were on,
//! as what counts here is whether the words are known.

use std::path::Path;

use mike::apps::OLO_APPS;
use mike::screen::{App, Context};
use mike::{eval, fast};
use serde_json::Value;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let misses = args.iter().any(|a| a == "--misses");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for file in args.iter().filter(|a| !a.starts_with("--")) {
        let all: Value = serde_json::from_str(&std::fs::read_to_string(file).expect("the file")).expect("JSON");
        // Right, left to the model, wrong: for commands, then for the rest.
        let mut n = [[0; 3]; 2];
        let mut slowest = 0;
        for c in all["cases"].as_array().expect("cases") {
            let (app, said) = (c["app"].as_str().unwrap_or(""), c["said"].as_str().unwrap_or(""));
            let apps = OLO_APPS.iter().map(|(bin, name)| App { name: (*name).to_owned(), program: vec![(*bin).to_owned()], ..Default::default() }).collect();
            let mut ctx = Context::from_files(&fixtures.join("windows-all.json"), &fixtures.join(format!("tree-{app}.json")), &fixtures.join(format!("menus-{app}.json")), apps).expect("the screen");
            let expect: Vec<_> = c["expect"].as_array().into_iter().flatten().filter_map(Value::as_object).cloned().collect();
            for e in &mut ctx.menus.entries {
                e.enabled |= e.command == "copy" || (c["off"] == true && expect.iter().any(|x| x.get("command").and_then(Value::as_str) == Some(&e.command)));
            }
            let start = std::time::Instant::now();
            let plan = fast::plan(said, &ctx);
            slowest = slowest.max(start.elapsed().as_micros());
            // What isn't a menu command or the like is the model's to answer.
            let command = expect.iter().any(|x| x.get("do").is_some_and(|d| d != "done" && d != "hand_off" && d != "steer" && d != "point_at"));
            let action = plan.as_ref().map(|p| serde_json::to_value(&p.action).expect("an action"));
            let i = match &action {
                None => usize::from(command),
                Some(a) if command && eval::fits(a, &expect) => 0,
                Some(_) => 2,
            };
            n[usize::from(!command)][i] += 1;
            if misses && i > 0 {
                println!("{}  {app}: {said}  {}", ["", "left ", "WRONG"][i], action.map(|a| a.to_string()).unwrap_or_default());
            }
        }
        let ([right, left, wrong], [quiet, _, acted]) = (n[0], n[1]);
        println!(
            "{file}: of {} commands {right} right, {left} left to the model, {wrong} wrong; of {} other sentences {quiet} left alone, {acted} acted on; slowest {slowest} µs",
            right + left + wrong,
            quiet + acted
        );
    }
}
