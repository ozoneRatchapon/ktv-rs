//! assets/mv_guides.json: `{"<karaoke video id>": {"video_id": "<original>"}}` is a suggestion (unchecked); with
//! "offset_secs" and "rate" it gives the song its Vocal button.
use super::audio::{Found, OFFSET_SECS};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn is_auto(guide: &Value) -> bool {
    guide.get("auto").and_then(Value::as_bool).unwrap_or(false)
}

fn is_hand_timed(guide: &Value) -> bool {
    guide.get("offset_secs").is_some() && !is_auto(guide)
}

/// Hand-timed entries (curated by ear) are kept as they are; then official-audio timings (`"auto": true`,
/// re-decided for every song in `audio`, kept for songs this run did not check); then MV suggestions
/// (`suggestions`: karaoke id, video id). Sorted by karaoke id.
pub fn merge(
    guides: &[(String, Value)],
    suggestions: &[(String, String)],
    audio: &Found,
) -> Vec<(String, Value)> {
    let mut merged: BTreeMap<String, Value> = guides
        .iter()
        .filter(|(_, g)| is_hand_timed(g))
        .cloned()
        .collect();
    merged.extend(
        guides
            .iter()
            .filter(|(vid, g)| is_auto(g) && !audio.contains_key(vid))
            .cloned(),
    );
    for (vid, track) in audio {
        if let Some(track) = track {
            if !merged.get(vid).is_some_and(is_hand_timed) {
                let guide = json!({"video_id": track, "offset_secs": OFFSET_SECS, "rate": 1.0, "auto": true});
                merged.insert(vid.clone(), guide);
            }
        }
    }
    for (karaoke, video) in suggestions {
        merged
            .entry(karaoke.clone())
            .or_insert_with(|| json!({"video_id": video}));
    }
    merged.into_iter().collect()
}
