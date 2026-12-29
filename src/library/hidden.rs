use std::collections::{HashMap, HashSet};

use serde::{de::IgnoredAny, Deserialize};

/// `hidden.json` (worker/video_reports.js): songs the owner took off every screen, by karaoke video id.
#[derive(Deserialize)]
struct HiddenFile {
    songs: HashMap<String, IgnoredAny>,
}

/// The hidden video ids; none when the file is missing or unreadable.
pub fn hidden_ids(json: Option<&str>) -> HashSet<String> {
    let file: Option<HiddenFile> = json.and_then(|text| serde_json::from_str(text).ok());
    file.map(|f| f.songs.into_keys().collect()).unwrap_or_default()
}
