//! The pause between songs (plan 011 K4).

use app::booth::{count_down, Booth, Placement, Requester, SongBreak};
use app::catalog::builtin_catalog;
use app::medley::{slots, MedleyBook};
use app::types::AppSettings;

#[test]
fn the_button_goes_round_and_older_settings_get_the_default() {
    let mut seen = vec![SongBreak::Off];
    while seen.len() < 4 {
        seen.push(seen[seen.len() - 1].next());
    }
    assert_eq!(seen.iter().map(|b| b.secs()).collect::<Vec<_>>(), [0, 5, 8, 10]);
    assert_eq!(seen[3].next(), SongBreak::Off);
    assert_eq!(SongBreak::Off.label(), "Break: Off");
    assert_eq!(SongBreak::Short.label(), "Break: 5 s");
    let mut saved = serde_json::to_value(AppSettings::default()).unwrap();
    saved.as_object_mut().unwrap().remove("song_break");
    assert_eq!(serde_json::from_value::<AppSettings>(saved).unwrap().song_break, SongBreak::Medium);
}

#[test]
fn the_countdown_follows_the_clock_and_stands_still_when_held() {
    assert_eq!(count_down(8000.0, 200.0, false), 7800.0);
    assert_eq!(count_down(8000.0, 200.0, true), 8000.0);
    assert_eq!(count_down(100.0, 60_000.0, false), 0.0, "a slowed-down tab ends the break, never goes below zero");
    assert_eq!(count_down(100.0, -5.0, false), 100.0, "the clock was set back");
}

#[test]
fn a_break_only_when_someone_waits_and_never_inside_a_medley() {
    let song = |i: usize| builtin_catalog()[i].clone();
    let mut booth = Booth::default();
    assert!(booth.handover().is_none());
    booth.add(song(0), Requester::Guest, Placement::Back);
    assert!(booth.handover().is_none(), "empty queue: Auto-DJ goes straight on");
    let mut book = MedleyBook::default();
    book.add_song(&song(20)).unwrap();
    book.add_song(&song(21)).unwrap();
    book.save_draft().unwrap();
    let parts = slots(&book.saved[0], &Default::default()).unwrap().into_iter().zip([20, 21]).map(|((_, slot), i)| (song(i), slot));
    booth.add_medley(parts.collect(), Requester::Guest, Placement::Back);
    booth.add(song(1), Requester::Guest, Placement::Back);
    assert_eq!(booth.handover().unwrap().song.id, song(20).id, "before a medley");
    booth.advance();
    assert!(booth.handover().is_none(), "the medley's next part follows straight on");
    booth.advance();
    assert_eq!(booth.handover().unwrap().song.id, song(1).id, "after its last part");
}
