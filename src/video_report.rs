//! "Report video" (plan 008): anyone at a booth can tell the owner a songbook video is a rights problem, broken or
//! the wrong song (`POST /api/video_report`, worker/video_reports.js). Pure: the request and what the answer means.

use crate::catalog::CUSTOM_ID_PREFIX;
use crate::types::Song;

/// What is wrong with the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Rights,
    Broken,
    Wrong,
    /// Nothing is wrong: the song has only its MV, and someone wants to sing it (plan 009)
    Karaoke,
}

impl Reason {
    /// What a singer can pick under "Report video"
    pub const PROBLEMS: [Self; 3] = [Self::Rights, Self::Broken, Self::Wrong];

    /// The name the Worker knows (`REASONS`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Rights => "rights",
            Self::Broken => "broken",
            Self::Wrong => "wrong",
            Self::Karaoke => "karaoke",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rights => "Copyright problem",
            Self::Broken => "Does not play",
            Self::Wrong => "Wrong song or bad quality",
            Self::Karaoke => "Ask for karaoke",
        }
    }
}

/// A songbook song can be reported; one a singer added by URL lives on that device only.
pub fn can_report(song: &Song) -> bool {
    !song.id.starts_with(CUSTOM_ID_PREFIX)
}

/// The JSON to send.
pub fn report_body(song: &Song, reason: Reason) -> String {
    serde_json::json!({
        "id": song.youtube_id,
        "code": song.code,
        "title": song.title,
        "artist": song.artist,
        "reason": reason.key(),
    })
    .to_string()
}
