//! The full songbook: every official karaoke upload from the labels' channels (`assets/library.json`).
//! Too big to compile into the wasm (≈300 KB gzip), so it is fetched after the first paint and set once;
//! until then only the curated `assets/catalog.json` songs are listed.

mod hidden;
mod index;
mod load;
mod mv;
mod types;

pub use hidden::hidden_ids;
pub use index::song_index;
pub use load::{install, install_with, is_mv_only, is_unofficial, loaded, parse, parse_with, unofficial_channels, Additions, ID_PREFIX};
pub use mv::{auto_timed, guides, install_guides, parse_guides, suggested_video, timed_guide, MvGuide};
pub use types::{Library, LibraryChannel, LibraryFile, LibraryRow, PopularityFile, Songbook};
