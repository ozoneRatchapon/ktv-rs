use app::catalog::builtin_catalog;
use app::library::Library;
use app::picks::{Picks, Shelf, SungCount, MAX_COUNTED, MAX_RECENT, MIN_SUNG_SECS};
use app::storage::decode;

fn ids<'a>(songs: &[&'a app::types::Song]) -> Vec<&'a str> {
    songs.iter().map(|s| s.id.as_str()).collect()
}

#[test]
fn test_toggle_favourite() {
    let mut picks = Picks::default();
    picks.toggle_favourite("gmm_004");
    picks.toggle_favourite("gmm_001");
    assert!(picks.is_favourite("gmm_004"));
    picks.toggle_favourite("gmm_004");
    assert!(!picks.is_favourite("gmm_004"));
    assert_eq!(picks.favourites, ["gmm_001"]);
}

#[test]
fn test_recent_needs_a_real_take_and_moves_repeats_to_the_front() {
    let mut picks = Picks::default();
    picks.record_sung("gmm_001", MIN_SUNG_SECS - 1.0);
    assert!(picks.recent.is_empty(), "a quick skip is not a song sung");
    picks.record_sung("gmm_001", 200.0);
    picks.record_sung("gmm_002", 200.0);
    picks.record_sung("gmm_001", 200.0);
    assert_eq!(picks.recent, ["gmm_001", "gmm_002"]);
    for i in 0..MAX_RECENT + 3 {
        picks.record_sung(&format!("song_{i}"), 60.0);
    }
    assert_eq!(picks.recent.len(), MAX_RECENT);
}

#[test]
fn test_shelves() {
    let cat = builtin_catalog();
    let mut picks = Picks::default();
    picks.toggle_favourite(&cat[5].id);
    picks.toggle_favourite(&cat[1].id);
    picks.record_sung(&cat[3].id, 100.0);
    picks.record_sung("gone_song", 100.0);
    picks.record_sung(&cat[0].id, 100.0);
    assert_eq!(picks.shelf(cat, Library::default(), &Shelf::All).len(), cat.len());
    assert_eq!(ids(&picks.shelf(cat, Library::default(), &Shelf::Favourites)), [cat[1].id.as_str(), cat[5].id.as_str()], "catalog order");
    assert_eq!(ids(&picks.shelf(cat, Library::default(), &Shelf::Recent)), [cat[0].id.as_str(), cat[3].id.as_str()], "newest first, unknown ids skipped");
    assert!(picks.shelf(cat, Library::default(), &Shelf::Category("Rock")).iter().all(|s| s.category == "Rock"));
}

#[test]
fn test_most_sung_counts_real_takes_and_orders_by_times_then_latest() {
    let cat = builtin_catalog();
    let mut picks = Picks::default();
    let half = |i: usize| f64::from(cat[i].duration_secs) / 2.0;
    picks.count_sung(&cat[0], half(0) - 1.0);
    assert_eq!(picks.times_sung(&cat[0].id), 0, "less than half is not counted");
    for i in [0, 1, 1, 2] {
        picks.count_sung(&cat[i], half(i));
    }
    assert_eq!([0, 1, 2, 3].map(|i| picks.times_sung(&cat[i].id)), [1, 2, 1, 0]);
    let shelf = picks.shelf(cat, Library::default(), &Shelf::MostSung);
    assert_eq!(ids(&shelf), [cat[1].id.as_str(), cat[2].id.as_str(), cat[0].id.as_str()]);
    // A very short song still needs the usual 30 seconds
    let short = app::types::Song { id: "short".into(), duration_secs: 40, ..cat[0].clone() };
    picks.count_sung(&short, 25.0);
    assert_eq!(picks.times_sung("short"), 0);
}

#[test]
fn test_a_full_count_drops_the_rarest_oldest_song() {
    let count = |i: usize, times| SungCount { song_id: format!("s{i}"), times };
    let sung = (0..MAX_COUNTED).map(|i| count(i, if i == MAX_COUNTED - 1 { 5 } else { 1 })).collect();
    let mut picks = Picks { sung, ..Default::default() };
    picks.count_sung(&builtin_catalog()[0], 1000.0);
    assert_eq!(picks.sung.len(), MAX_COUNTED);
    assert_eq!(picks.times_sung(&format!("s{}", MAX_COUNTED - 1)), 5, "often sung: kept, however long ago");
    assert_eq!(picks.times_sung(&format!("s{}", MAX_COUNTED - 2)), 0);
}

#[test]
fn test_picks_storage_tolerates_missing_fields() {
    assert_eq!(decode::<Picks>(Some(r#"{"favourites":["a"]}"#)).map(|p| p.recent.len()), Some(0));
    assert_eq!(decode::<Picks>(Some("{}")), Some(Picks::default()));
}
