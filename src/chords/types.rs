use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A mark this close to an existing one replaces it (a re-tap of the same change, not a new chord).
pub const MERGE_SECS: f64 = 0.3;

/// One chord change: from `at_secs` of karaoke time until the next mark. `chord` is canonical (see [`super::Chord`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChordMark {
    pub at_secs: f64,
    pub chord: String,
}

/// A song's chord changes, sorted by time.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ChordChart {
    pub(super) marks: Vec<ChordMark>,
}

/// Chord charts on this device, by song id (`crate::storage::CHORDS_KEY`).
pub type ChordCharts = BTreeMap<String, ChordChart>;
