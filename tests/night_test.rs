//! Tonight: who sang what (plan 011 K6).

use app::booth::Requester;
use app::catalog::builtin_catalog;
use app::medley::{slots, MedleyBook};
use app::night::{fit, length_text, NightLog, NightSummary, MAX_SONGS, NIGHT_GAP_MS};
use app::score::{TakeResult, TuningSummary};
use app::types::QueueItem;

const MIN: f64 = 60_000.0;

fn item(id: u64, index: usize, singer: Option<&str>) -> QueueItem {
    QueueItem {
        queue_id: id,
        song: builtin_catalog()[index].clone(),
        requester: Requester::Phone.label().to_string(),
        part: None,
        singer: singer.map(str::to_string),
        owner: None,
    }
}

fn take(index: usize, singer: &str, cents: f32, at_ms: f64) -> TakeResult {
    let song = &builtin_catalog()[index];
    let summary = TuningSummary { notes: 60, mean_abs_cents: Some(cents) };
    TakeResult::new(&song.id, &song.title, &song.artist, summary, at_ms).unwrap().with_singer(Some(singer.to_string()))
}

fn title(index: usize) -> String {
    builtin_catalog()[index].title.clone()
}

#[test]
fn counts_songs_people_sang_and_nothing_else() {
    let mut log = NightLog::default();
    log.record(&item(1, 0, Some("A")), 200.0, MIN);
    log.record(&item(2, 1, Some("A")), 5.0, 2.0 * MIN); // cut off
    let mut dj = item(3, 2, None);
    dj.requester = Requester::AutoDj.label().to_string();
    log.record(&dj, 200.0, 3.0 * MIN);
    assert_eq!(log.songs.len(), 1);
    dj.singer = Some("B".to_string());
    log.record(&dj, 200.0, 4.0 * MIN);
    assert_eq!(log.songs.len(), 2, "someone took Auto-DJ's song");
}

#[test]
fn a_medley_is_one_song_and_a_song_sung_twice_is_two() {
    let mut book = MedleyBook::default();
    for i in [20, 21] {
        book.add_song(&builtin_catalog()[i].clone()).unwrap();
    }
    book.save_draft().unwrap();
    let mut log = NightLog::default();
    for (i, (_, slot)) in slots(&book.saved[0], &Default::default()).unwrap().into_iter().enumerate() {
        let part = QueueItem { part: Some(slot), ..item(7 + i as u64, 20 + i, Some("A")) };
        log.record(&part, 12.0, (1.0 + i as f64) * MIN);
    }
    assert_eq!(log.songs.len(), 1);
    assert_eq!(log.songs[0].at_ms, 2.0 * MIN);
    log.record(&item(9, 0, None), 100.0, 5.0 * MIN);
    log.record(&item(9, 0, None), 100.0, 9.0 * MIN);
    assert_eq!(log.songs.len(), 3);
}

#[test]
fn a_new_night_replaces_the_last_and_the_log_stays_small() {
    let mut log = NightLog::default();
    log.record(&item(1, 0, None), 100.0, 0.0);
    log.record(&item(2, 1, None), 100.0, NIGHT_GAP_MS);
    assert_eq!(log.songs.len(), 2, "past midnight is the same night");
    log.record(&item(3, 2, None), 100.0, 2.0 * NIGHT_GAP_MS + 1.0);
    assert_eq!(log.songs.len(), 1);
    for i in 0..MAX_SONGS as u64 + 5 {
        log.record(&item(i, 0, None), 100.0, 3.0 * NIGHT_GAP_MS);
    }
    assert_eq!(log.songs.len(), MAX_SONGS);
}

#[test]
fn a_name_typed_on_the_result_card_reaches_its_song() {
    let mut log = NightLog::default();
    log.record(&item(1, 0, None), 100.0, MIN);
    log.record(&item(2, 0, None), 100.0, 5.0 * MIN);
    let id = builtin_catalog()[0].id.clone();
    log.name(&id, MIN + 40.0, Some("A"));
    assert_eq!(log.songs.iter().map(|s| s.singer.as_deref()).collect::<Vec<_>>(), [Some("A"), None]);
    log.name(&id, MIN + 40.0, None);
    assert_eq!(log.songs[0].singer, None);
}

#[test]
fn the_summary_puts_the_best_score_first_and_joins_names_in_any_case() {
    assert!(NightSummary::of(&NightLog::default(), &[]).is_none());
    let mut log = NightLog::default();
    for (i, name) in [Some("Boy"), Some("แนน"), Some("boy"), None].into_iter().enumerate() {
        log.record(&item(i as u64, i, name), 200.0, (10.0 + 30.0 * i as f64) * MIN);
    }
    // Last week's score is not tonight's
    let scores = [take(1, "แนน", 5.0, 40.0 * MIN + 30.0), take(0, "Boy", 1.0, 1.0)];
    let night = NightSummary::of(&log, &scores).unwrap();
    let names: Vec<_> = night.singers.iter().map(|s| (s.name.as_str(), s.songs.len(), s.best.is_some())).collect();
    assert_eq!(names, [("แนน", 1, true), ("Boy", 2, false)]);
    assert_eq!((night.songs, night.unnamed), (4, 1));
    assert_eq!(night.headline(), "4 songs · 2 singers · 1 h 30 min");
    assert_eq!(night.most_songs(), Some(("Boy", 2)));
    let (name, score, song) = night.top_score().unwrap();
    assert_eq!((name, song), ("แนน", title(1).as_str()));
    let text = night.text("ROOM", "31 Dec 2026");
    assert!(text.starts_with(&format!("🎤 ROOM · 31 Dec 2026\n4 songs · 2 singers · 1 h 30 min\n🏆 แนน: {score} ({})\n🔥 Boy: 2 songs\n", title(1))), "{text}");
    assert!(text.ends_with(&format!("Boy: {}, {}\n+1 song with no name", title(0), title(2))), "{text}");
}

#[test]
fn a_singer_named_only_on_a_duet_card_has_their_song() {
    let mut log = NightLog::default();
    log.record(&item(1, 0, None), 200.0, MIN);
    let night = NightSummary::of(&log, &[take(0, "Mint", 5.0, MIN + 20.0)]).unwrap();
    assert_eq!(night.singers[0].songs, [title(0)]);
}

#[test]
fn cheers_go_to_the_singer_of_the_song_that_got_them() {
    let mut log = NightLog::default();
    log.record(&item(1, 0, Some("A")), 200.0, MIN);
    log.cheered(1, 12);
    log.record(&item(2, 1, Some("B")), 200.0, 5.0 * MIN);
    log.record(&item(3, 2, Some("B")), 200.0, 9.0 * MIN);
    log.cheered(3, 5);
    log.cheered(9, 99); // a song too short to be logged
    let night = NightSummary::of(&log, &[]).unwrap();
    assert_eq!(night.most_cheered(), Some(("A", 12)));
    assert!(night.text("R", "D").contains("👏 A: 12 cheers\n"));
    log.cheered(3, 12);
    assert_eq!(NightSummary::of(&log, &[]).unwrap().most_cheered(), None, "a tie");
}

#[test]
fn no_prize_for_a_tie() {
    let mut log = NightLog::default();
    for (i, name) in ["A", "B", "A", "B"].into_iter().enumerate() {
        log.record(&item(i as u64, i, Some(name)), 200.0, i as f64 * MIN);
    }
    let night = NightSummary::of(&log, &[]).unwrap();
    assert_eq!((night.most_songs(), night.top_score()), (None, None));
}

#[test]
fn lengths_and_long_texts() {
    assert_eq!(length_text(59_000.0), None);
    assert_eq!(length_text(20.0 * MIN).as_deref(), Some("20 min"));
    assert_eq!(length_text(120.0 * MIN).as_deref(), Some("2 h"));
    let ten = |t: &str| t.chars().count() <= 10;
    assert_eq!(fit("short", ten), "short");
    assert_eq!(fit("a longer text", ten), "a longer…");
    assert_eq!(fit("x", |_| false), "");
}
