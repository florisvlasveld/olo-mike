//! How wide a table's columns are in the room there is. The window
//! (`window/marked.rs`) and the overlay's cards (`bar.rs`) both ask it.

use crate::markdown::{Span, Spans};

/// How much room a cell has beside its words (at each side), and above and
/// under them.
pub const CELL: (f32, f32) = (8.0, 4.0);
/// A column is never narrower than this, unless it needs less.
const COLUMN: f32 = 72.0;

/// How wide each column of `rows` (the first its header, in bold) is in
/// `wide`: as they need, or else each as near to it as there is room for and
/// no word broken. None in too little room for that. `measure` says how wide
/// words are on one line.
pub fn columns(rows: &[Vec<Spans>], wide: f32, measure: impl Fn(&[Span], bool) -> f32) -> Option<Vec<f32>> {
    let cell = |s: &Spans, bold: bool| {
        let whole = measure(s, bold);
        let word = s.iter().flat_map(|s| s.text.split_whitespace().map(move |w| Span { text: w.to_owned(), ..s.clone() })).map(|w| measure(&[w], bold)).fold(0.0, f32::max);
        (whole, whole.min(COLUMN).max(word))
    };
    let count = rows.iter().map(Vec::len).max()?;
    let (needs, least): (Vec<f32>, Vec<f32>) = (0..count)
        .map(|c| {
            let cells = rows.iter().enumerate().filter_map(|(r, row)| Some(cell(row.get(c)?, r == 0)));
            let (whole, least) = cells.fold((0.0, 0.0), |a: (f32, f32), b| (a.0.max(b.0), a.1.max(b.1)));
            (whole.ceil() + 1.0 + 2.0 * CELL.0, least.ceil() + 1.0 + 2.0 * CELL.0)
        })
        .unzip();
    let (all, must) = (needs.iter().sum::<f32>(), least.iter().sum::<f32>());
    if all <= wide {
        return Some(needs);
    }
    (must <= wide).then(|| needs.iter().zip(&least).map(|(n, l)| (l + (n - l) * (wide - must) / (all - must)).floor()).collect())
}
