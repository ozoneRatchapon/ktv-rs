//! Time-synced chord names a musician enters by ear, saved on this device. Pure logic; the panel is
//! `components::chords`. Only chord symbols are kept (no lyrics, nothing taken from the song's audio). Chord names and
//! keys are the `chordsheet` crate's, shared with the stage page (/chords); [`SheetBook`] is what those sheets say
//! about each song.

mod chart;
mod sheets;
mod theme;
mod types;

pub use ktv_chordsheet::{order_cost, smoothest_order, Chord, ChordParseError, Key, KeyStep, MIN_KEY_MARKS};
pub use sheets::{SheetBook, SheetFacts, MAX_BPM, MIN_BPM};
pub use theme::{theme_step, Theme, ThemeStep};
pub use types::{ChordChart, ChordCharts, ChordMark, MERGE_SECS};
