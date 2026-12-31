//! The night's log (who sang what) and its summary, to look back on and share. Kept on this device only.

mod log;
mod picture;
mod summary;

pub use log::{is_unattended, NightLog, SungSong, MAX_SONGS, NIGHT_GAP_MS};
pub use picture::{draw, fit};
pub use summary::{length_text, NightSummary, SingerRow};
