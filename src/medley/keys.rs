//! The key hint (plan 004 M4): each part's key from its song's chord chart on this device or its chord sheet, and an order whose
//! joins move less on the circle of fifths. A hint only; nothing is transposed.

use crate::chords::{order_cost, smoothest_order, ChordCharts, Key, SheetBook};

use super::types::{Medley, Span};

/// Each part's key: from the chords sounding inside the part, else the key on the song's sheet (None: neither).
pub fn part_keys(medley: &Medley, charts: &ChordCharts, sheets: &SheetBook) -> Vec<Option<Key>> {
    let sounding = |song_id: &str, span: Span| charts.get(song_id)?.key_between(span.start, span.end);
    medley.parts.iter().map(|p| sounding(&p.song_id, p.span).or_else(|| sheets.get(&p.code).key)).collect()
}

/// A smoother order (indexes into the parts), when every part's key is known and the order beats the current one.
pub fn key_order(keys: &[Option<Key>]) -> Option<Vec<usize>> {
    let keys = keys.iter().copied().collect::<Option<Vec<Key>>>()?;
    let order = smoothest_order(&keys);
    let reordered = order.iter().map(|&i| keys[i]).collect::<Vec<_>>();
    (order_cost(&reordered) < order_cost(&keys)).then_some(order)
}
