//! Songs with only an official MV (plan 009): reading the labels' titles, leaving out songs that have karaoke, codes.
use ktv_tools::harvest::types::Row;
use ktv_tools::mv::listing::Entry;
use ktv_tools::mv::songs::{assign, missing, split_title, Known, Order};
use std::collections::{BTreeMap, HashSet};

fn names(title: &str, order: Order) -> (String, String, String) {
    let split = split_title(title, order).unwrap_or_else(|| panic!("{title}"));
    (split.left, split.right, split.alias)
}

#[test]
fn reads_each_labels_titles() {
    for (title, order, left, right, alias) in [
        (
            "แกล้ง - Silly Fools【OFFICIAL MV】",
            Order::TitleFirst,
            "แกล้ง",
            "Silly Fools",
            "",
        ),
        (
            "ดอกกระเจียวบาน - ก้อง ห้วยไร่ |Official MV|",
            Order::TitleFirst,
            "ดอกกระเจียวบาน",
            "ก้อง ห้วยไร่",
            "",
        ),
        (
            "[MV] ปอดแหก - ป้าง นครินทร์ (Official MV)",
            Order::TitleFirst,
            "ปอดแหก",
            "ป้าง นครินทร์",
            "",
        ),
        (
            "ให้เขารอสักหน่อย (Wait) : James [Official MV]",
            Order::Colon,
            "ให้เขารอสักหน่อย (Wait)",
            "James",
            "",
        ),
        (
            "เปลี่ยนรักในใจ Ost. สติแตกสุดขั้วโลก : ปราโมทย์ แสงศร [Official MV]",
            Order::Colon,
            "เปลี่ยนรักในใจ",
            "ปราโมทย์ แสงศร",
            "",
        ),
        (
            "POLYCAT - มานี่มา | MANEEMA [Official MV]",
            Order::ArtistFirst,
            "POLYCAT",
            "มานี่มา",
            "MANEEMA",
        ),
        (
            "NAP A LEAN - เอาอยู่ไหม | (OFFICIAL MV)",
            Order::ArtistFirst,
            "NAP A LEAN",
            "เอาอยู่ไหม",
            "",
        ),
    ] {
        assert_eq!(
            names(title, order),
            (left.into(), right.into(), alias.into()),
            "{title}"
        );
    }
    assert_eq!(
        split_title("เธอคือเพลง【OFFICIAL MV】", Order::TitleFirst),
        None
    );
}

fn entry(id: &str, views: u64, secs: u32, title: &str) -> Entry {
    Entry {
        id: id.into(),
        views,
        secs,
        title: title.into(),
    }
}

#[test]
fn leaves_out_songs_with_karaoke_however_the_artist_is_spelled() {
    let mut known = Known::default();
    known.add("ถ้าเธอหลายใจ", "กะลา", 295);
    known.add("คิดถึงเธออีกแล้ว", "เดวิธ อินธี", 238);
    known.add("เพราะเธอ", "POTATO", 292);
    let artists: HashSet<String> = ["bellsupol".to_string()].into();
    let titles = |entries: Vec<Entry>| -> Vec<String> {
        missing(
            &[(Order::TitleFirst, entries)],
            &known,
            &artists,
            &HashSet::from(["used".to_string()]),
        )
        .into_iter()
        .map(|s| format!("{} / {}", s.title, s.artist))
        .collect()
    };
    let found = titles(vec![
        entry("a", 9, 307, "ถ้าเธอหลายใจ - KALA [Official MV]"),
        entry("b", 9, 233, "คิดถึงเธออีกแล้ว - เดวิด อินธี [Official MV]"),
        entry("c", 50, 226, "เพราะเธอ - มาช่า วัฒนพานิช [Official MV]"),
        entry("d", 90, 240, "Bell Supol - ร้อนใจ [Official MV]"),
        entry("e", 10, 250, "ร้อนใจ - Bell Supol [Official Lyric Video]"),
        entry("used", 99, 250, "เพลงอื่น - ใครสักคน [Official MV]"),
        entry("f", 99, 45, "สั้นไป - ใครสักคน [Official MV]"),
        entry(
            "g",
            99,
            250,
            "เจ็บ Feat. ฟิล์ม บงกช ost.ละคร - Yes'sir Days [Official MV]",
        ),
        entry("h", 99, 250, "คอนเสิร์ต - ใครสักคน [Official MV] Live"),
    ]);
    assert_eq!(
        found,
        [
            "เจ็บ / Yes'sir Days Feat. ฟิล์ม บงกช",
            "ร้อนใจ / Bell Supol",
            "เพราะเธอ / มาช่า วัฒนพานิช"
        ]
    );
}

#[test]
fn a_video_keeps_its_code_and_a_retired_code_is_never_given_to_another() {
    let song = |id: &str| {
        missing(
            &[(
                Order::TitleFirst,
                vec![entry(
                    id,
                    1,
                    200,
                    &format!("เพลง{id} - วง{id} [Official MV]"),
                )],
            )],
            &Known::default(),
            &HashSet::new(),
            &HashSet::new(),
        )
        .remove(0)
    };
    let row = |vid: &str, code| Row {
        vid: vid.into(),
        code,
        secs: 200,
        title: "x".into(),
        artist: "y".into(),
        alias: String::new(),
    };
    let previous = [row("aa", 21001), row("bb", 21002)];
    let retired = BTreeMap::from([(21003, "cc".to_string()), (30009, "karaoke".to_string())]);
    let (rows, left) =
        assign(&[song("dd"), song("cc"), song("aa")], &previous, &retired).expect("codes");
    let codes: Vec<(&str, u32)> = rows.iter().map(|r| (r.vid.as_str(), r.code)).collect();
    assert_eq!(codes, [("aa", 21001), ("cc", 21003), ("dd", 21004)]);
    assert_eq!(left, BTreeMap::from([(21002, "bb".to_string())]));
}
