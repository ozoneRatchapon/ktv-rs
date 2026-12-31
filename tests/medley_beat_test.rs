use app::catalog::builtin_catalog;
use app::medley::{self, on_beat, MedleyBook, MedleySlot, Span, MIN_PART_SECS};
use app::tempo::{BeatGrid, BeatGrids, COUNT_IN_BEATS, PRE_ROLL_SECS};
use app::types::{QueueItem, Song};

/// 120 BPM: beats every 0.5 s from 0.25 s, bars of 2 s.
const GRID: BeatGrid = BeatGrid { period: 0.5, anchor: 0.25 };

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn song(index: usize) -> Song {
    builtin_catalog()[index].clone()
}

#[test]
fn test_part_starts_on_the_nearest_beat_and_lasts_whole_bars() {
    let span = on_beat(Span { start: 30.1, end: 61.3 }, &GRID, 240);
    assert!(close(span.start, 30.25), "{span:?}");
    // 31.05 s is 15.5 bars: the nearest whole number, 16 bars, ends on a bar line
    assert!(close(span.end, 30.25 + 16.0 * 2.0), "{span:?}");
}

#[test]
fn test_on_beat_stays_inside_the_song_and_at_least_the_shortest_part() {
    // The nearest bar count would run past the song's end: one bar fewer
    let span = on_beat(Span { start: 200.0, end: 239.9 }, &GRID, 240);
    assert!(span.end <= 240.0 && close((span.end - span.start) % 2.0, 0.0), "{span:?}");
    // A part shorter than the shortest is stretched to whole bars that reach it
    let short = on_beat(Span { start: 10.0, end: 15.2 }, &GRID, 240);
    assert!(short.end - short.start >= MIN_PART_SECS, "{short:?}");
    // A beat before 0 s moves to the first beat after it
    let early = on_beat(Span { start: 0.0, end: 20.0 }, &BeatGrid { period: 0.5, anchor: 0.4 }, 240);
    assert!(close(early.start, 0.4), "{early:?}");
    // No whole-bar part fits before the end: played as marked
    let tail = Span { start: 236.0, end: 240.0 };
    assert_eq!(on_beat(tail, &BeatGrid { period: 1.5, anchor: 0.0 }, 240), tail);
}

#[test]
fn test_slots_put_parts_with_a_grid_on_the_beat_and_count_in_later_parts() {
    let mut book = MedleyBook::default();
    for i in [0, 1, 2] {
        book.add_song(&song(i)).unwrap();
    }
    let grids: BeatGrids = [(song(0).id, GRID), (song(1).id, GRID)].into_iter().collect();
    let slots = medley::slots(&book.draft, &grids).unwrap();
    let marked = &book.draft.parts;
    // The first part: on the beat, but no count-in (the MC introduces it)
    assert_eq!(slots[0].1.beat, Some(GRID));
    assert_eq!(slots[0].1.span, on_beat(marked[0].span, &GRID, marked[0].duration_secs));
    assert_eq!(slots[0].1.lead_in(), None);
    assert_eq!(slots[0].1.play_from(), slots[0].1.span.start);
    // A later part with a grid: clicked in to its first beat, played from a bar and the pre-roll before it
    let join = &slots[1].1;
    let plan = join.lead_in().unwrap();
    assert!(close(plan.land, join.span.start));
    assert_eq!(plan.clicks.len(), COUNT_IN_BEATS as usize);
    assert!(close(join.play_from(), join.span.start - 2.0 - PRE_ROLL_SECS));
    // No grid: as marked, from its own start
    assert_eq!(slots[2].1.beat, None);
    assert_eq!(slots[2].1.span, marked[2].span);
    assert_eq!(slots[2].1.play_from(), marked[2].span.start);
    // The saved medley itself is untouched
    assert_eq!(book.draft.parts[0].span, marked[0].span);
}

#[test]
fn test_queue_item_plays_a_counted_in_part_from_its_lead_in_and_old_slots_load() {
    let slot = MedleySlot { title: "M".to_string(), index: 1, count: 2, span: Span { start: 40.25, end: 72.25 }, beat: Some(GRID) };
    let item = QueueItem { queue_id: 2, song: song(0), requester: "Guest".to_string(), part: Some(slot.clone()), singer: None, owner: None };
    assert!(close(item.start_at(true), 40.25 - 2.0 - PRE_ROLL_SECS));
    // A slot queued before M3 has no beat key and still loads
    let old = MedleySlot { beat: None, ..slot };
    let json = serde_json::to_string(&old).unwrap();
    assert!(!json.contains("beat"));
    assert_eq!(serde_json::from_str::<MedleySlot>(&json).unwrap(), old);
}
