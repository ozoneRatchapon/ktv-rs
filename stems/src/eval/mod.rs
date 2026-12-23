//! Scoring separation against songs whose real stems are known: each way of splitting is run on every song and its
//! stems compared with the real ones by signal-to-distortion ratio, in dB (higher is better; the measure of the Music
//! Demixing challenges: the whole song, both channels, at once).
//!
//! Songs come from MUSDB18 (`.stem.mp4` files: vocals, drums, bass, other) or MoisesDB (a folder or its zip, read in
//! place: lead and background vocals, guitar, piano and more on tracks of their own).

mod metrics;
mod moisesdb;
mod musdb;
mod score;
mod track;

pub use metrics::{add, mean, median, sdr, silent};
pub use moisesdb::{Moises, MoisesSong};
pub use score::{score, Feed, Models, Scores, Way};
pub use track::{songs, Song, Track};
