use ktv_tools::aliases::{aliases_for, with_aliases};
use serde_json::{json, Map, Value};

fn song(value: Value) -> Map<String, Value> {
    value.as_object().expect("object").clone()
}

#[test]
fn romanised_title_becomes_an_alias() {
    let title = "คาราโอเกะ รักไม่ไหวแล้วโว้ย (Rak-Mai-Wai-Laew-Voi) - ศิลปิน [ Original Karaoke ]";
    assert_eq!(
        aliases_for("รักไม่ไหวแล้วโว้ย", title),
        ["Rak Mai Wai Laew Voi"]
    );
}

#[test]
fn latin_text_already_in_the_song_title_is_not_an_alias() {
    assert!(aliases_for("Saturn ดาวเสาร์", "คาราโอเกะ ดาวเสาร์ (Saturn) - ศิลปิน").is_empty());
    assert!(aliases_for("ดาวเสาร์ (Saturn)", "คาราโอเกะ ดาวเสาร์ (Saturn) - ศิลปิน").is_empty());
}

#[test]
fn duplicates_collapse_and_non_latin_parentheses_are_ignored() {
    let title = "เพลง (Foo-Bar) (Foo Bar) (ไทย) (1234)";
    assert_eq!(aliases_for("เพลง", title), ["Foo Bar"]);
}

#[test]
fn aliases_sit_right_after_artist_and_empty_ones_are_dropped() {
    let original =
        song(json!({"id": "a", "title": "t", "artist": "x", "aliases": ["old"], "code": "1"}));
    let keys = |m: &Map<String, Value>| m.keys().cloned().collect::<Vec<_>>();

    let with = with_aliases(&original, &["New One".to_owned()]);
    assert_eq!(keys(&with), ["id", "title", "artist", "aliases", "code"]);
    assert_eq!(with["aliases"], json!(["New One"]));

    let without = with_aliases(&original, &[]);
    assert_eq!(keys(&without), ["id", "title", "artist", "code"]);
}
