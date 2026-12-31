//! The singer's own shelves on this device: favourites, recently sung songs and the ones sung most.

mod hits;
mod ops;
mod types;

pub use hits::{by_popularity, lead_artist, top_hits, MAX_HITS, MAX_PER_ARTIST};
pub use ops::{MAX_COUNTED, MAX_RECENT, MIN_SUNG_SECS};
pub use types::{Picks, Shelf, SungCount};
