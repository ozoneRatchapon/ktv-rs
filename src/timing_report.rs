//! "Send this timing" (plan 007): a booth that nudged a library song's Vocal until it lined up sends the timing to
//! the owner (`POST /api/timing_report`, worker/timings.js). Pure: the request and what the answer means.

use crate::library::ID_PREFIX;
use crate::types::Song;

/// The JSON to send, when the song can be reported: a library song with a timed guide (the curated catalog is timed
/// by hand in the repo, custom songs exist on one device only).
pub fn report_body(song: &Song) -> Option<String> {
    let guide = song.guide.as_ref()?;
    song.id.starts_with(ID_PREFIX).then(|| {
        serde_json::json!({
            "id": song.youtube_id,
            "guide": guide.video_id,
            "offset_secs": guide.offset_secs,
            "rate": guide.rate,
            "title": song.title,
            "artist": song.artist,
        })
        .to_string()
    })
}

/// The line shown after sending, by HTTP status (`None`: no answer).
pub fn outcome_message(status: Option<u16>) -> &'static str {
    match status {
        Some(200) => "✓ Sent to the owner",
        Some(429) => "The owner's list is full right now",
        _ => "Could not send it. Try again",
    }
}
