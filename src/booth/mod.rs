//! The booth's play state: current song, queue and queue ids. Pure logic; `main.rs` holds it in one signal.

mod cheers;
mod ops;
mod song_break;
mod turns;
mod types;

pub use cheers::{CheerCount, Cheers};
pub use song_break::{count_down, Rest, SongBreak};
pub use types::{is_tip_request, Booth, Placement, Requester, SungBy};
