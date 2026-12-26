//! Songbook harvester: every official karaoke upload from the labels' own channels -> assets/library.json
//! (ported from the first, Python version with byte-identical output; tests/harvest_test.rs keeps a golden run).
pub mod channels;
pub mod listing;
pub mod parse;
pub mod pipeline;
pub mod run;
pub mod store;
pub mod text;
pub mod types;
