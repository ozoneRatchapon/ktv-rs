use ktv_tools::harvest::listing::parse_lines;
use ktv_tools::harvest::types::{Curated, LibraryChannel, Listed, Row};
use ktv_tools::popularity::{
    check_fresh, civil_date, count_views, popularity_json, SongViews, ViewHistory, KEPT_DATES,
};
use std::collections::HashMap;

fn views(code: u32, views: Option<u64>) -> SongViews {
    SongViews { code, views }
}

fn listed(vid: &str, title: &str, views: Option<u64>) -> Listed {
    Listed {
        vid: vid.into(),
        secs: 240,
        title: title.into(),
        views,
    }
}

fn row(vid: &str, code: u32) -> Row {
    Row {
        vid: vid.into(),
        code,
        secs: 240,
        title: String::new(),
        artist: String::new(),
        alias: String::new(),
    }
}

#[test]
fn listing_lines_carry_views_when_the_channel_shows_them() {
    let items = parse_lines("a\t240\tเพลง - ศิลปิน\t11000000\nb\t240\tt\tNA\nc\tNA\tlive\t5\n");
    let got: Vec<_> = items.iter().map(|i| (i.vid.as_str(), i.views)).collect();
    assert_eq!(got, [("a", Some(11_000_000)), ("b", None)]);
}

#[test]
fn a_reupload_of_the_same_song_lends_its_views_but_a_vocal_version_does_not() {
    let gmm = "GMM Karaoke";
    let library = [LibraryChannel {
        name: gmm.into(),
        intro_skip_secs: 0,
        genre: None,
        unofficial: false,
        mv: false,
        genres: vec![],
        songs: vec![row("old", 30001), row("other", 30002), row("gone", 30003)],
    }];
    let curated = [Curated {
        code: Some(10001),
        youtube_id: "picked".into(),
        title: String::new(),
        artist: String::new(),
    }];
    let listings = HashMap::from([(
        gmm.to_owned(),
        vec![
            listed(
                "old",
                "คาราโอเกะ เล่นของสูง (Len) - BIG ASS [ Original Karaoke ]",
                Some(100),
            ),
            listed(
                "new",
                "คาราโอเกะ เล่นของสูง (Len) - BIG ASS [ Original Karaoke ]",
                Some(900),
            ),
            listed(
                "vocal",
                "คาราโอเกะ เล่นของสูง (Len) - BIG ASS [ มีเสียงร้อง ]",
                Some(5000),
            ),
            listed(
                "other",
                "คาราโอเกะ คลื่น (Kleun) - แพร ชนา [ Original Karaoke ]",
                Some(70),
            ),
            listed(
                "picked",
                "คาราโอเกะ แพ้ใจ (Pae) - ใหม่ เจริญปุระ [ Original Karaoke ]",
                Some(8),
            ),
        ],
    )]);
    assert_eq!(
        count_views(&library, &curated, &listings),
        [
            views(10001, Some(8)),
            views(30001, Some(900)),
            views(30002, Some(70)),
            views(30003, None)
        ]
    );
}

#[test]
fn history_keeps_the_last_weeks_and_ranks_by_the_newest_known_count() {
    let mut history = ViewHistory::default();
    history.add(
        "2026-12-01",
        &[views(1, Some(10)), views(2, Some(50)), views(9, Some(99))],
    );
    history.add(
        "2026-12-08",
        &[
            views(1, Some(60)),
            views(2, None),
            views(3, Some(50)),
            views(4, None),
        ],
    );
    assert_eq!(history.ranking(), [1, 2, 3], "a song missing today keeps its last count; one never seen is not ranked; one that left is gone");
    assert_eq!(
        ViewHistory::parse(&history.to_tsv()).expect("reads back"),
        history
    );
    history.add("2026-12-08", &[views(1, Some(61)), views(2, Some(70))]);
    assert_eq!(
        history.dates,
        ["2026-12-01", "2026-12-08"],
        "a second run on a day replaces the first"
    );
    assert_eq!(history.views[&1], [Some(10), Some(61)]);
    for day in 10..20 {
        history.add(&format!("2026-12-{day}"), &[views(1, Some(day))]);
    }
    assert_eq!(
        (history.dates.len(), history.views[&1].len()),
        (KEPT_DATES, KEPT_DATES)
    );
}

#[test]
fn rising_songs_grew_more_than_the_rounding_since_a_run_days_ago() {
    let mut history = ViewHistory::default();
    history.add(
        "2026-12-29",
        &[
            views(1, Some(2_000)),
            views(2, Some(1_300_000)),
            views(3, Some(50_000)),
            views(4, Some(500)),
            views(5, None),
        ],
    );
    assert!(history.rising().is_empty(), "one run");
    history.add(
        "2026-12-31",
        &[
            views(1, Some(9_000)),
            views(2, Some(1_400_000)),
            views(3, Some(60_000)),
            views(4, Some(550)),
            views(5, Some(9_000)),
        ],
    );
    assert!(history.rising().is_empty(), "two days apart");
    history.add(
        "2027-01-02",
        &[
            views(1, Some(9_000)),
            views(2, Some(1_400_000)),
            views(3, Some(60_000)),
            views(4, Some(550)),
            views(5, Some(9_000)),
        ],
    );
    assert_eq!(
        history.rising(),
        [1, 3],
        "over the new year; a big song's one rounding step, 50 views and a new song are left out"
    );
}

#[test]
fn a_cut_short_listing_is_refused() {
    let mut history = ViewHistory::default();
    assert!(
        check_fresh(&history, &[views(1, None)]).is_err(),
        "nothing read"
    );
    let many: Vec<SongViews> = (0..10).map(|c| views(c, Some(1))).collect();
    assert!(check_fresh(&history, &many).is_ok());
    history.add("2026-12-01", &many);
    let some = |n: u32| {
        (0..10)
            .map(|c| views(c, (c < n).then_some(1)))
            .collect::<Vec<_>>()
    };
    assert!(check_fresh(&history, &some(8)).is_ok());
    assert!(check_fresh(&history, &some(7)).is_err());
}

#[test]
fn dates_and_the_app_file() {
    assert_eq!(civil_date(0), "1970-01-01");
    assert_eq!(civil_date(19_782), "2024-02-29");
    assert_eq!(civil_date(20_818), "2026-12-31");
    let json: serde_json::Value =
        serde_json::from_str(&popularity_json("2026-12-31", &[3, 1], &[1])).expect("json");
    assert_eq!(
        json,
        serde_json::json!({"as_of": "2026-12-31", "codes": [3, 1], "rising": [1]})
    );
}
