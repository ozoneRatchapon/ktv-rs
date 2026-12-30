//! Chord names, keys, and chord sheets (sections of bars, no lyrics) for the app and the stage page (/chords).

mod key;
mod sheet;
mod symbol;
mod types;
mod view;
#[cfg(feature = "ffi")]
pub mod wasm;

pub use key::{add_chord, order_cost, smoothest_order, Key, KeyStep, MIN_KEY_MARKS};
pub use sheet::{MAX_BARS, MAX_NAME, MAX_REPEATS, MAX_SLOTS, MAX_TEXT};
pub use types::{Chord, ChordParseError, Play, Section, Sheet, SheetError, SheetErrorKind, Slot};
pub use view::{view, SheetView};
