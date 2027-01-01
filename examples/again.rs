//! Whether what was misheard sounds like what was said, and other commands
//! don't. For docs/MEASURED.md, “A second try”.
//!
//!     again PAIRS.tsv FILE…    lines of what was heard and what was said,
//!                              then files with a sentence a line, each laid
//!                              beside each other one
//!
//! With `--all`, every pair with its number.

use mike::again::alike;

fn main() {
    let (flags, files): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let all = flags.iter().any(|f| f == "--all");
    let read = |f: &String| std::fs::read_to_string(f).expect("the file");
    let steps = [0.4, 0.45, 0.5, 0.55, 0.6, 0.65, 0.7, 0.75, 0.8];
    let print = |name: &str, n: usize, scores: &[f64]| println!("{name}: {n}{}", steps.map(|s| format!("  {s}: {}", scores.iter().filter(|a| **a >= s).count())).concat());
    let Some((pairs, files)) = files.split_first() else { return };
    let text = read(pairs);
    let rows: Vec<(&str, &str)> = text.lines().filter_map(|l| l.split('\t').collect::<Vec<_>>().get(..2).map(|p| (p[0], p[1]))).collect();
    let mut found: Vec<(f64, &str, &str)> = rows.iter().filter_map(|(a, b)| Some((alike(a, b)?, *a, *b))).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    print("misheard", rows.len(), &found.iter().map(|f| f.0).collect::<Vec<_>>());
    if all {
        found.iter().for_each(|(s, a, b)| println!("  {s:.2}  {a}  |  {b}"));
    }
    for file in files {
        let text = read(file);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        let mut found: Vec<(f64, &str, &str)> = Vec::new();
        for (i, a) in lines.iter().enumerate() {
            found.extend(lines[i + 1..].iter().filter_map(|b| Some((alike(a, b)?, *a, *b))).filter(|f| f.0 >= steps[0]));
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        print(file, lines.len() * lines.len().saturating_sub(1) / 2, &found.iter().map(|f| f.0).collect::<Vec<_>>());
        if all {
            found.iter().take(70).for_each(|(s, a, b)| println!("  {s:.2}  {a}  |  {b}"));
        }
    }
}
