//! Sending a nudged vocal timing to the owner (plan 007), and laying approved timings over the guides.
use app::library::{parse_guides, ID_PREFIX};
use app::timing_report::{outcome_message, report_body};
use app::types::{GuideTrack, Song};

fn song(id: &str, guide: Option<GuideTrack>) -> Song {
    let mut song = app::catalog::builtin_catalog()[0].clone();
    song.id = id.to_string();
    song.youtube_id = "aaaaaaaaaaa".to_string();
    song.guide = guide;
    song
}

fn guide() -> GuideTrack {
    GuideTrack { video_id: "bbbbbbbbbbb".to_string(), offset_secs: -17.5, rate: 1.0 }
}

#[test]
fn only_a_library_song_with_a_guide_is_reported() {
    let library_id = format!("{ID_PREFIX}aaaaaaaaaaa");
    let body = report_body(&song(&library_id, Some(guide()))).expect("body");
    let sent: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(sent["id"], "aaaaaaaaaaa");
    assert_eq!(sent["guide"], "bbbbbbbbbbb");
    assert_eq!(sent["offset_secs"], -17.5);
    assert_eq!(report_body(&song(&library_id, None)), None);
    assert_eq!(report_body(&song("gmm_001", Some(guide()))), None, "the curated catalog is timed in the repo");
    assert_eq!(outcome_message(Some(200)), "✓ Sent to the owner");
    assert_ne!(outcome_message(None), outcome_message(Some(429)));
}

#[test]
fn approved_timings_replace_a_guide_and_bad_ones_are_ignored() {
    let base = r#"{"aaaaaaaaaaa":{"video_id":"bbbbbbbbbbb","offset_secs":-18.2,"rate":1.0,"auto":true},
                   "ccccccccccc":{"video_id":"ddddddddddd"}}"#;
    let timings = r#"{"aaaaaaaaaaa":{"video_id":"bbbbbbbbbbb","offset_secs":-17.5,"rate":1.0}}"#;
    let merged = parse_guides(base, Some(timings)).expect("guides");
    assert_eq!(merged["aaaaaaaaaaa"].offset_secs, Some(-17.5));
    assert!(!merged["aaaaaaaaaaa"].auto, "checked by ear now");
    assert_eq!(merged["ccccccccccc"].offset_secs, None);
    let kept = parse_guides(base, Some("not json")).expect("guides");
    assert_eq!(kept["aaaaaaaaaaa"].offset_secs, Some(-18.2));
}
