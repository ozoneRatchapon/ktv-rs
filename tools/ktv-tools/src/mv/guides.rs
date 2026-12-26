//! assets/mv_guides.json: `{"<karaoke video id>": {"video_id": "<original>"}}` is a suggestion (unchecked); with
//! "offset_secs" and "rate" it gives the song its Vocal button.
use super::audio::{Found, OFFSET_SECS};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn is_auto(guide: &Value) -> bool {
    guide.get("auto").and_then(Value::as_bool).unwrap_or(false)
}

fn is_hand_timed(guide: &Value) -> bool {
    guide.get("offset_secs").is_some() && !is_auto(guide)
}

/// What this run decided. A song it did not check keeps the guide it has.
#[derive(Debug, Default)]
pub struct Checked {
    /// Karaoke ids matched against the official videos
    pub songs: BTreeSet<String>,
    /// (karaoke id, video id) of those that have one
    pub suggestions: Vec<(String, String)>,
    /// Official-audio lookups that got an answer
    pub audio: Found,
}

/// Hand-timed entries (curated by ear) are kept as they are; then official-audio timings (`"auto": true`,
/// re-decided for every song in `audio`, kept for the others); then MV suggestions (re-decided for every song in
/// `songs`, kept for the others). Sorted by karaoke id.
pub fn merge(guides: &[(String, Value)], checked: &Checked) -> Vec<(String, Value)> {
    let audio = &checked.audio;
    let kept = |vid: &String, guide: &Value| match (is_auto(guide), is_hand_timed(guide)) {
        (true, _) => !audio.contains_key(vid),
        (false, true) => true,
        (false, false) => !checked.songs.contains(vid),
    };
    let mut merged: BTreeMap<String, Value> = guides
        .iter()
        .filter(|(vid, g)| kept(vid, g))
        .cloned()
        .collect();
    for (vid, track) in audio {
        if let Some(track) = track {
            if !merged.get(vid).is_some_and(is_hand_timed) {
                let guide = json!({"video_id": track, "offset_secs": OFFSET_SECS, "rate": 1.0, "auto": true});
                merged.insert(vid.clone(), guide);
            }
        }
    }
    for (karaoke, video) in &checked.suggestions {
        // an older suggestion kept above (audio miss on a song outside `songs`) gives way to today's match
        let guide = merged
            .entry(karaoke.clone())
            .or_insert_with(|| json!({"video_id": video}));
        if guide.get("offset_secs").is_none() {
            *guide = json!({"video_id": video});
        }
    }
    merged.into_iter().collect()
}
