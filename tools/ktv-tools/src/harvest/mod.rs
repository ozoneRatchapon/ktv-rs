//! Songbook harvester: every official karaoke upload from the labels' own channels -> assets/library.json
//! (ported from tools/harvest_library.py; same output byte for byte, checked by tests/harvest_parity_test.rs).
pub mod channels;
pub mod listing;
pub mod parse;
pub mod pipeline;
pub mod run;
pub mod store;
pub mod text;
pub mod types;
