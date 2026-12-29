//! Finds the official original-vocal video (MV, lyric video or official audio) for library songs and merges
//! assets/mv_guides.json (ported from the first, Python version with byte-identical output).
pub mod audio;
pub mod guides;
pub mod listing;
pub mod matching;
pub mod run;
pub mod songs;
pub mod songs_run;
