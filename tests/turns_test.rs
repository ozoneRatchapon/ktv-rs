//! Names in the queue, fair turns, and what a phone may change.

use app::booth::{Booth, Placement, Requester, SungBy};
use app::catalog::builtin_catalog;
use app::medley::{slots, MedleyBook, MedleySlot};
use app::types::{QueueItem, Song};

fn song(index: usize) -> Song {
    builtin_catalog()[index].clone()
}

fn named(name: &str) -> SungBy {
    SungBy { name: Some(name.to_string()), owner: None }
}

fn phone(owner: &str) -> SungBy {
    SungBy { name: None, owner: Some(owner.to_string()) }
}

/// A booth with `names` queued one after another in turn; the first goes on stage.
fn night(names: &[&str]) -> Booth {
    let mut booth = Booth::default();
    for (i, name) in names.iter().enumerate() {
        booth.add_by(song(i), Requester::Phone, Placement::Turn, &named(name));
    }
    booth
}

fn order(booth: &Booth) -> Vec<&str> {
    booth.queue.iter().map(|it| it.singer.as_deref().unwrap_or("-")).collect()
}

fn two_parts() -> Vec<(Song, MedleySlot)> {
    let mut book = MedleyBook::default();
    book.add_song(&song(20)).unwrap();
    book.add_song(&song(21)).unwrap();
    book.save_draft().unwrap();
    let slots = slots(&book.saved[0], &Default::default()).unwrap();
    slots.into_iter().zip([20, 21]).map(|((_, slot), i)| (song(i), slot)).collect()
}

#[test]
fn one_singer_with_many_songs_does_not_hold_up_the_rest() {
    let mut booth = night(&["host", "A", "A", "A", "B", "C", "B"]);
    assert_eq!(order(&booth), ["A", "B", "C", "A", "B", "A"]);
    // Everyone with no song waiting comes before second songs, behind those who asked first
    booth.add_by(song(8), Requester::Phone, Placement::Turn, &named("D"));
    assert_eq!(order(&booth), ["A", "B", "C", "D", "A", "B", "A"]);
}

#[test]
fn the_song_on_stage_counts_as_a_turn() {
    let booth = night(&["A", "A", "B"]);
    assert_eq!(order(&booth), ["B", "A"]);
}

#[test]
fn names_match_in_any_case_and_a_phone_without_a_name_is_one_singer() {
    assert_eq!(order(&night(&["host", "Nan", "nan", "Boy"])), ["Nan", "Boy", "nan"]);
    let mut booth = night(&["host"]);
    for owner in ["p1", "p1", "p2"] {
        booth.add_by(song(1), Requester::Phone, Placement::Turn, &phone(owner));
    }
    let owners: Vec<_> = booth.queue.iter().map(|it| it.owner.as_deref().unwrap()).collect();
    assert_eq!(owners, ["p1", "p2", "p1"]);
}

#[test]
fn songs_without_a_name_keep_the_order_they_were_asked_in() {
    let mut booth = night(&["host"]);
    for i in 1..4 {
        booth.add(song(i), Requester::Guest, Placement::Turn);
    }
    let ids: Vec<u64> = booth.queue.iter().map(|it| it.queue_id).collect();
    assert_eq!(ids, [1, 2, 3]);
}

#[test]
fn off_is_first_come_first_served_and_turning_it_on_sorts_what_waits() {
    let mut booth = night(&["host"]);
    for (i, name) in ["A", "A", "B"].iter().enumerate() {
        booth.add_by(song(i), Requester::Phone, Placement::Back, &named(name));
    }
    assert_eq!(order(&booth), ["A", "A", "B"]);
    booth.take_turns();
    assert_eq!(order(&booth), ["A", "B", "A"]);
    booth.take_turns();
    assert_eq!(order(&booth), ["A", "B", "A"], "sorting again changes nothing");
}

#[test]
fn tips_and_queue_next_stay_in_front() {
    let mut booth = night(&["host", "A", "A"]);
    booth.add(song(5), Requester::Tip, Placement::Next);
    booth.add_by(song(6), Requester::Phone, Placement::Turn, &named("B"));
    assert_eq!(booth.queue[0].requester, Requester::Tip.label());
    assert_eq!(order(&booth), ["-", "A", "B", "A"]);
    booth.take_turns();
    assert_eq!(order(&booth), ["-", "A", "B", "A"]);
}

#[test]
fn a_medley_is_one_turn_and_is_never_split() {
    let mut booth = night(&["host", "A", "A"]);
    booth.add_medley_by(two_parts(), Requester::Phone, Placement::Turn, &named("B"));
    assert_eq!(order(&booth), ["A", "B", "B", "A"]);
    booth.add_by(song(7), Requester::Phone, Placement::Turn, &named("C"));
    assert_eq!(order(&booth), ["A", "B", "B", "C", "A"]);
    booth.take_turns();
    assert_eq!(order(&booth), ["A", "B", "B", "C", "A"]);

    // On stage: its second part stays next, whoever asks
    let mut booth = Booth::default();
    booth.add_medley_by(two_parts(), Requester::Phone, Placement::Turn, &named("B"));
    booth.add_by(song(7), Requester::Phone, Placement::Turn, &named("C"));
    booth.take_turns();
    assert_eq!(order(&booth), ["B", "C"]);
}

#[test]
fn naming_an_entry_names_every_part_of_its_medley_and_nothing_else() {
    let mut booth = night(&["host", "A"]);
    booth.add_medley(two_parts(), Requester::Singer, Placement::Back);
    let second_part = booth.queue[2].queue_id;
    booth.set_singer(second_part, Some("Nan"));
    assert_eq!(order(&booth), ["A", "Nan", "Nan"]);
    let on_stage = booth.current.as_ref().unwrap().queue_id;
    booth.set_singer(on_stage, None);
    assert_eq!(booth.current.as_ref().unwrap().singer, None);
}

#[test]
fn a_phone_changes_only_its_own_waiting_songs() {
    let mut booth = Booth::default();
    for owner in ["p1", "p1", "p2"] {
        booth.add_by(song(1), Requester::Phone, Placement::Back, &phone(owner));
    }
    let (stage, mine, theirs) = (0, booth.queue[0].queue_id, booth.queue[1].queue_id);
    assert_eq!(booth.remove_owned(theirs, "p1"), None);
    assert!(!booth.swap_owned(theirs, "p1", song(3)));
    assert_eq!(booth.remove_owned(stage, "p1"), None, "on stage: skipping is the host's choice");
    assert!(booth.swap_owned(mine, "p1", song(3)));
    assert_eq!((booth.queue[0].song.id.as_str(), booth.queue[0].queue_id), (song(3).id.as_str(), mine), "same place");
    assert_eq!(booth.remove_owned(mine, "p1"), Some(song(3).title));
    assert_eq!(booth.queue.len(), 1);
}

#[test]
fn a_medley_is_taken_back_whole_but_not_swapped() {
    let mut booth = night(&["host"]);
    booth.add_medley_by(two_parts(), Requester::Phone, Placement::Back, &phone("p1"));
    let first = booth.queue[0].queue_id;
    assert!(!booth.swap_owned(first, "p1", song(3)));
    assert_eq!(booth.remove_owned(first + 1, "p1"), None, "only by its first part");
    assert_eq!(booth.remove_owned(first, "p1").as_deref(), Some("Medley 1"));
    assert!(booth.queue.is_empty());
}

#[test]
fn queues_saved_before_names_still_load() {
    let mut booth = night(&["A"]);
    booth.set_singer(0, None);
    let json = serde_json::to_string(booth.current.as_ref().unwrap()).unwrap();
    assert!(!json.contains("singer") && !json.contains("owner"), "{json}");
    assert_eq!(serde_json::from_str::<QueueItem>(&json).unwrap(), booth.current.unwrap());
}
