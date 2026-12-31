//! Songs that join well after a medley part (plan 010 C3).

use app::chords::{KeyStep, SheetBook, SheetFacts, Theme, ThemeStep};
use app::medley::{joins_after, TempoStep};

fn sheets(songs: &[(&str, &str, Option<f64>)]) -> SheetBook {
    let map: serde_json::Map<String, serde_json::Value> =
        songs.iter().map(|(code, key, bpm)| (code.to_string(), serde_json::json!({ "key": key, "bpm": bpm }))).collect();
    SheetBook::read(Some(&serde_json::Value::Object(map).to_string()), None)
}

fn from(key: &str, bpm: Option<f64>) -> SheetFacts {
    SheetFacts { key: key.parse().ok(), bpm, theme: None }
}

fn codes(facts: SheetFacts, book: &SheetBook) -> Vec<String> {
    joins_after(facts, book, &[]).into_iter().map(|j| j.code).collect()
}

#[test]
fn speed_comes_before_key_and_far_songs_are_left_out() {
    let book = sheets(&[
        ("1", "C", Some(109.0)),  // same key, 9 % faster
        ("2", "G", Some(100.0)),  // near key, same speed
        ("3", "C", Some(101.0)),  // same key, same speed
        ("4", "C", Some(130.0)),  // too fast
        ("5", "F#", Some(100.0)), // far key
        ("6", "Am", None),        // near key, speed unknown
    ]);
    assert_eq!(codes(from("C", Some(100.0)), &book), ["3", "2", "1", "6"]);
    let joins = joins_after(from("C", Some(100.0)), &book, &["3"]);
    assert_eq!((joins[0].key_step, joins[0].tempo), (KeyStep::Near, TempoStep::By(0)));
    assert_eq!(joins[1].tempo, TempoStep::By(9));
    assert_eq!(joins[2].tempo, TempoStep::Unknown);
    assert!(joins.iter().all(|j| j.code != "3"), "already in the medley");
}

#[test]
fn half_and_double_time_count_after_the_real_speed() {
    let book = sheets(&[("half", "C", Some(50.0)), ("double", "C", Some(200.0)), ("near", "C", Some(102.5)), ("off", "C", Some(150.0))]);
    let steps: Vec<_> = joins_after(from("C", Some(100.0)), &book, &[]).into_iter().map(|j| (j.code, j.tempo)).collect();
    let want = [("near", TempoStep::By(3)), ("double", TempoStep::Double), ("half", TempoStep::Half)];
    assert_eq!(steps, want.map(|(code, tempo)| (code.to_string(), tempo)));
}

#[test]
fn nothing_is_guessed_without_a_key() {
    let book = sheets(&[("1", "C", Some(100.0)), ("2", "x", Some(100.0))]);
    assert!(joins_after(SheetFacts { key: None, bpm: Some(100.0), theme: None }, &book, &[]).is_empty());
    assert_eq!(codes(from("C", None), &book), ["1"], "a song with no readable key is not offered");
}

#[test]
fn the_theme_decides_between_equal_joins_but_never_over_speed() {
    let book = SheetBook::read(
        Some(
            r#"{"apart":{"key":"C","bpm":100,"theme":"fun"},"none":{"key":"C","bpm":100},"next":{"key":"C","bpm":100,"theme":"comfort"},
                "same":{"key":"C","bpm":100,"theme":"heartbreak"},"slow":{"key":"C","bpm":93,"theme":"heartbreak"}}"#,
        ),
        None,
    );
    let joins = joins_after(SheetFacts { theme: Some(Theme::Heartbreak), ..from("C", Some(100.0)) }, &book, &[]);
    assert_eq!(joins.iter().map(|j| j.code.as_str()).collect::<Vec<_>>(), ["same", "next", "none", "apart", "slow"]);
    assert_eq!(joins.iter().map(|j| j.theme_step).collect::<Vec<_>>()[..4], [ThemeStep::Same, ThemeStep::Follows, ThemeStep::Unknown, ThemeStep::Apart]);
    let labels: Vec<_> = joins.iter().filter_map(|j| j.theme_label()).collect();
    assert_eq!(labels, ["also heartbreak", "the story goes on: comfort", "fun", "also heartbreak"]);
}

#[test]
fn reasons_in_words() {
    let words: Vec<String> = [TempoStep::By(0), TempoStep::By(3), TempoStep::By(-3), TempoStep::Half].map(TempoStep::label).to_vec();
    assert_eq!(words, ["same speed", "3 BPM faster", "3 BPM slower", "half-time feel"]);
}
