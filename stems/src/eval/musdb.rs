//! MUSDB18 (`.stem.mp4` files): the mix in stream 0, then drums, bass, other and vocals.

use std::path::{Path, PathBuf};

use super::metrics::add;
use super::track::Track;
use crate::audio::decode_stream;
use crate::types::{Error, Stem};

/// The `.stem.mp4` files in `dir`, sorted; none if `dir` is not a folder.
pub fn songs(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".stem.mp4"))
        .collect();
    found.sort();
    Ok(found)
}

pub fn load(path: &Path) -> Result<Track, Error> {
    let stream = |n| decode_stream(path, Some(n));
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .trim_end_matches(".stem.mp4")
        .to_string();
    let [mix, drums, bass, other, vocals] = [0, 1, 2, 3, 4].map(stream);
    let (drums, bass, other) = (drums?, bass?, other?);
    let music = add(&add(&drums, &bass), &other);
    Ok(Track::new(
        name,
        mix?,
        [
            (Stem::Vocals, vocals?),
            (Stem::Music, music),
            (Stem::Drums, drums),
            (Stem::Bass, bass),
            (Stem::Other, other),
        ],
    ))
}
