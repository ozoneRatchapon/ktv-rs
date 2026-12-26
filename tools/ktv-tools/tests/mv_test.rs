//! The official-video matcher (src/mv): matching rules, official-audio lookups, the guides merge, and a golden run
//! whose expected output the first (Python) version wrote from the same cached listings.
use ktv_tools::harvest::store::Paths;
use ktv_tools::mv::audio::{
    base, find_all, is_other_version, quote, Found, LookupFailed, Song, OFFSET_SECS,
};
use ktv_tools::mv::guides::{merge, Checked};
use ktv_tools::mv::matching::{artist_keys, kind_of, normalize, Kind, Pool, Video, Wanted};
use ktv_tools::mv::run::{run, Options};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn video(title: &str, views: u64) -> Video {
    Video {
        id: title.to_owned(),
        views,
        secs: 250,
        title: title.to_owned(),
        channel: "mv_genierock".into(),
        kind: Kind::Mv,
    }
}

fn wanted(artist: &str) -> Wanted {
    Wanted {
        title: "แพ้ใจ".into(),
        artist: artist.into(),
        secs: 250,
    }
}

#[test]
fn artist_and_title_both_required() {
    let pool = Pool::new(vec![
        video("แพ้ใจ - ใหม่ เจริญปุระ 【OFFICIAL MV】", 10),
        video("แพ้ใจ - คนอื่น 【OFFICIAL MV】", 99),
    ]);
    let song = wanted("ใหม่ เจริญปุระ");
    assert_eq!(pool.best(&song).map(|v| v.views), Some(10));
    assert_eq!(pool.best(&wanted("ศิลปินอื่น")), None);
    assert_eq!(pool.genre(&song), Some("Rock"));
}

#[test]
fn kinds_and_artist_keys() {
    assert_eq!(kind_of("เพลง - ศิลปิน [Official MV]"), Some(Kind::Mv));
    assert_eq!(
        kind_of("เพลง - ศิลปิน (Official Lyric Video)"),
        Some(Kind::Lyric)
    );
    assert_eq!(kind_of("เพลง - ศิลปิน [Official MV] Teaser"), None);
    assert_eq!(kind_of("เพลง - ศิลปิน"), None);
    let keys = artist_keys("Potato Feat. Someone");
    assert!(
        keys.contains("potato") && keys.contains(&normalize("Potato Feat. Someone")),
        "{keys:?}"
    );
    assert!(
        artist_keys("Max Jenmana").contains("max"),
        "an x inside a word does not split"
    );
    assert!(artist_keys("Bodyslam x Someone").contains("bodyslam"));
}

#[test]
fn title_base_and_query() {
    assert_eq!(base("เธอ (Tur)"), normalize("เธอ"));
    assert!(is_other_version("ไม่มีครั้งสุดท้าย (อคูสติค เวอร์ชั่น)"));
    assert!(!is_other_version("Nok Long Rung"));
    assert_eq!(quote("a b&c/ก"), "a%20b%26c/%E0%B8%81");
}

fn song(id: &str) -> Song {
    Song {
        id: id.into(),
        title: String::new(),
        artist: String::new(),
        alias: String::new(),
        secs: 200,
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ktv-mv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
}

#[test]
fn failed_lookups_are_not_cached_and_the_cache_survives() {
    let path = scratch("cache").join("audio.json");
    std::fs::write(&path, r#"{"known": "KKKKKKKKKKK"}"#).expect("seed");
    let songs: Vec<Song> = ["hit", "miss", "flaky", "known"].map(song).into();
    let lookup = |s: &Song| match s.id.as_str() {
        "flaky" => Err(LookupFailed("HTTP Error 429".into())),
        "hit" => Ok(Some("TTTTTTTTTTT".into())),
        _ => Ok(None),
    };
    let found = find_all(&songs, Some(&path), 2, 25, &lookup).expect("find");
    let want = Found::from([
        ("hit".into(), Some("TTTTTTTTTTT".into())),
        ("miss".into(), None),
        ("known".into(), Some("KKKKKKKKKKK".into())),
    ]);
    assert_eq!(
        found, want,
        "a failed song is left out, so an existing auto timing is kept, not dropped"
    );
    let saved: Found =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("saved")).expect("json");
    assert_eq!(
        saved, want,
        "misses are cached, failures are retried next run"
    );
}

#[test]
fn a_blocked_run_stops_early() {
    let songs: Vec<Song> = (0..52).map(|n| song(&format!("song{n}"))).collect();
    let calls = AtomicUsize::new(0);
    let lookup = |_: &Song| {
        calls.fetch_add(1, Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(5));
        Err(LookupFailed("HTTP Error 429".into()))
    };
    assert!(find_all(&songs, None, 1, 2, &lookup)
        .expect("find")
        .is_empty());
    assert!(calls.load(Ordering::Relaxed) < 50, "{calls:?}");
}

fn guide(video: &str, offset: f64, auto: bool) -> Value {
    match auto {
        true => json!({"video_id": video, "offset_secs": offset, "rate": 1.0, "auto": true}),
        false => json!({"video_id": video, "offset_secs": offset, "rate": 1.0}),
    }
}

fn get<'a>(merged: &'a [(String, Value)], id: &str) -> Option<&'a Value> {
    merged.iter().find(|(vid, _)| vid == id).map(|(_, g)| g)
}

#[test]
fn merge_keeps_timed_entries_and_adds_suggestions() {
    let guides = [
        ("timed".to_owned(), guide("AAAAAAAAAAA", 2.5, false)),
        ("stale".to_owned(), json!({"video_id": "BBBBBBBBBBB"})),
    ];
    let suggestions = [
        ("timed".to_owned(), "CCCCCCCCCCC".to_owned()),
        ("new".to_owned(), "DDDDDDDDDDD".to_owned()),
    ];
    let checked = Checked {
        songs: ["timed", "stale", "new"].map(String::from).into(),
        suggestions: suggestions.into(),
        audio: Found::new(),
    };
    let merged = merge(&guides, &checked);
    assert_eq!(
        get(&merged, "timed").map(|g| &g["video_id"]),
        Some(&json!("AAAAAAAAAAA")),
        "curated timing stays"
    );
    assert_eq!(
        get(&merged, "new"),
        Some(&json!({"video_id": "DDDDDDDDDDD"}))
    );
    assert_eq!(
        get(&merged, "stale"),
        None,
        "a suggestion no longer matched is dropped"
    );
}

#[test]
fn audio_timing_beats_suggestions_but_never_hand_timing() {
    let guides = [
        ("hand".to_owned(), guide("HHHHHHHHHHH", -17.9, false)),
        (
            "old_auto".to_owned(),
            guide("OOOOOOOOOOO", OFFSET_SECS, true),
        ),
        (
            "lost_auto".to_owned(),
            guide("LLLLLLLLLLL", OFFSET_SECS, true),
        ),
    ];
    let suggestions = [
        ("new".to_owned(), "MVMVMVMVMVM".to_owned()),
        ("hand".to_owned(), "MVMVMVMVMV2".to_owned()),
    ];
    let audio = Found::from([
        ("new".into(), Some("AAAAAAAAAAA".into())),
        ("hand".into(), Some("BBBBBBBBBBB".into())),
        ("lost_auto".into(), None),
    ]);
    let checked = Checked {
        songs: ["new", "hand", "old_auto", "lost_auto"]
            .map(String::from)
            .into(),
        suggestions: suggestions.into(),
        audio,
    };
    let merged = merge(&guides, &checked);
    assert_eq!(
        get(&merged, "hand").map(|g| &g["video_id"]),
        Some(&json!("HHHHHHHHHHH")),
        "a curator's timing wins"
    );
    assert_eq!(
        get(&merged, "new"),
        Some(&guide("AAAAAAAAAAA", OFFSET_SECS, true))
    );
    assert!(
        get(&merged, "old_auto").is_some(),
        "not re-checked this run: kept"
    );
    assert_eq!(
        get(&merged, "lost_auto"),
        None,
        "re-checked and no longer found: dropped"
    );
}

#[test]
fn a_song_not_checked_keeps_its_suggestion() {
    let guides = [
        ("outside".to_owned(), json!({"video_id": "BBBBBBBBBBB"})),
        ("gone".to_owned(), json!({"video_id": "GGGGGGGGGGG"})),
    ];
    let checked = Checked {
        songs: ["gone".to_owned()].into(),
        ..Checked::default()
    };
    assert_eq!(
        merge(&guides, &checked),
        [guides[0].clone()],
        "a top-N run keeps the rest"
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("dir");
    for entry in std::fs::read_dir(from).expect("read dir").flatten() {
        let target = to.join(entry.file_name());
        match entry.file_type().expect("type").is_dir() {
            true => copy_dir(&entry.path(), &target),
            false => {
                std::fs::copy(entry.path(), target).expect("copy");
            }
        }
    }
}

/// tests/fixtures/mv: a sample of GMM songs with the matching listing lines and audio lookups (2026-12-26).
/// expected/ is what the Python matcher wrote from it; the output must stay the same bytes.
#[test]
fn golden_run_matches_the_python_matcher() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mv");
    let root = scratch("golden");
    copy_dir(&fixture.join("root"), &root);
    std::fs::create_dir_all(root.join("tools")).expect("tools");
    copy_dir(&fixture.join("cache"), &root.join("cache"));
    let options = Options {
        top: 100_000,
        cache: Some(root.join("cache")),
        check_embed: false,
    };
    run(&root, &options).expect("run");
    let paths = Paths::under(&root);
    for (written, expected) in [
        (paths.library, "library.json"),
        (paths.guides, "mv_guides.json"),
        (
            root.join("tools").join("mv_candidates.json"),
            "mv_candidates.json",
        ),
    ] {
        let got = std::fs::read_to_string(written).expect("written");
        let want =
            std::fs::read_to_string(fixture.join("expected").join(expected)).expect("expected");
        assert!(got == want, "{expected} differs from the Python matcher's");
    }
}
