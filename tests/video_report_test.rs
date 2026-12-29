//! "Report video" (plan 008) and the songs the owner hid.
use app::catalog::builtin_catalog;
use app::library::{hidden_ids, parse_with, Additions};
use app::types::Song;
use app::video_report::{can_report, report_body, Reason};

#[test]
fn a_songbook_song_is_reported_with_the_reason_a_custom_one_is_not() {
    let song = builtin_catalog()[0].clone();
    assert!(can_report(&song));
    let sent: serde_json::Value = serde_json::from_str(&report_body(&song, Reason::Rights)).expect("json");
    assert_eq!((&sent["id"], &sent["code"], &sent["reason"]), (&song.youtube_id.into(), &song.code.into(), &"rights".into()));
    let custom = Song { id: "custom_aaaaaaaaaaa".to_string(), ..builtin_catalog()[0].clone() };
    assert!(!can_report(&custom));
}

/// The Worker refuses a reason it does not know.
#[test]
fn reasons_match_the_worker() {
    let worker = include_str!("../worker/video_reports.js");
    let known = format!("REASONS = [{}]", Reason::PROBLEMS.into_iter().chain([Reason::Karaoke]).map(|r| format!("'{}'", r.key())).collect::<Vec<_>>().join(", "));
    assert!(worker.contains(&known), "{known}");
}

#[test]
fn hidden_songs_leave_the_library_and_the_approved_requests() {
    let library = r#"{"channels":[{"name":"A","intro_skip_secs":0,"songs":[["aaaaaaaaaaa",20001,200,"One","X",""],["bbbbbbbbbbb",20002,200,"Two","X",""]]}]}"#;
    let extras = r#"{"channels":[{"name":"Requested","intro_skip_secs":0,"songs":[["ccccccccccc",85001,0,"Three","Y",""]]}]}"#;
    let hidden = hidden_ids(Some(r#"{"songs":{"aaaaaaaaaaa":{"code":"20001","title":"One","artist":"X"},"ccccccccccc":{}}}"#));
    let titles: Vec<String> = parse_with(library, &Additions { approved: Some(extras), hidden, ..Default::default() }).expect("library").into_iter().map(|s| s.title).collect();
    assert_eq!(titles, ["Two"]);
    assert!(hidden_ids(None).is_empty() && hidden_ids(Some("{oops")).is_empty());
}
