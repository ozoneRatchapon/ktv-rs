//! The harvester (src/harvest): title parsing, keypad-code rules, file layout, and a golden run whose expected
//! output the first (Python) version wrote from the same listing.
use ktv_tools::harvest::channels::CHANNELS;
use ktv_tools::harvest::parse;
use ktv_tools::harvest::pipeline::{
    assign_codes, check_shrink, drop_covered, harvest, one_per_song, prune_guides, retire_codes,
    song_core, HarvestError, OldCodes, Previous,
};
use ktv_tools::harvest::run::{run, Options, Source};
use ktv_tools::harvest::store::{self, Paths};
use ktv_tools::harvest::types::{Channel, Curated, LibraryChannel, Listed, Parsed, Row, Song};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

fn p(title: &str, artist: &str, alias: &str) -> Option<Parsed> {
    Some(Parsed {
        title: title.into(),
        artist: artist.into(),
        alias: alias.into(),
    })
}

fn row(vid: &str, code: u32, title: &str, artist: &str) -> Row {
    Row {
        vid: vid.into(),
        code,
        secs: 200,
        title: title.into(),
        artist: artist.into(),
        alias: String::new(),
    }
}

fn channel(name: &str, unofficial: bool, songs: Vec<Row>) -> LibraryChannel {
    LibraryChannel {
        name: name.into(),
        intro_skip_secs: 0,
        genre: None,
        unofficial,
        mv: false,
        genres: Vec::new(),
        songs,
    }
}

fn codes(pairs: &[(&str, u32)]) -> OldCodes {
    pairs
        .iter()
        .map(|(vid, code)| ((*vid).to_owned(), *code))
        .collect()
}

fn song(vid: &str, title: &str) -> Song {
    Song {
        vid: vid.into(),
        code: None,
        secs: 200,
        title: title.into(),
        artist: "LOSO".into(),
        alias: String::new(),
    }
}

fn ids(library: &[LibraryChannel]) -> Vec<&str> {
    library
        .iter()
        .flat_map(|ch| ch.songs.iter().map(|r| r.vid.as_str()))
        .collect()
}

#[test]
fn mean_karaoke_version_and_special_version() {
    assert_eq!(
        parse::mean("MEAN - ผู้ชมที่ดี | Viewer [Karaoke]"),
        p("ผู้ชมที่ดี", "MEAN", "Viewer")
    );
    assert_eq!(
        parse::mean("MEAN - ตัวแถม (Extra) l Karaoke เนื้อร้องพร้อมดนตรี Original"),
        p("ตัวแถม (Extra)", "MEAN", "")
    );
    assert_eq!(
        parse::mean("MEAN - ตัวแถม (Extra) l คาราโอเกะ คีย์ผู้หญิง"),
        p("ตัวแถม (Extra) (คีย์ผู้หญิง)", "MEAN", "")
    );
    assert_eq!(parse::mean("Blind Karaoke กับ โปเต้ วงมีน"), None);
    assert_eq!(
        parse::karaoke_version("สิงโต นำโชค - อยู่ต่อเลยได้ไหม Karaoke version"),
        p("อยู่ต่อเลยได้ไหม", "สิงโต นำโชค", "")
    );
    assert_eq!(parse::karaoke_version("สิงโต นำโชค - อยู่ต่อเลยได้ไหม"), None);
    assert_eq!(
        parse::artist_first(
            "BOWKYLION x โจอี้ ภูวศิษฐ์ - นาฬิกาทราย (sign) | SPECIAL VERSION [Official Karaoke]"
        ),
        p(
            "นาฬิกาทราย (sign) (Special Version)",
            "BOWKYLION x โจอี้ ภูวศิษฐ์",
            ""
        )
    );
}

#[test]
fn unofficial_layouts() {
    assert_eq!(
        parse::lipta("ทักครับ - Lipta feat. GUYGEEGEE (KARAOKE)"),
        p("ทักครับ", "Lipta feat. GUYGEEGEE", "")
    );
    assert_eq!(
        parse::lipta("[Karaoke] Lipta - หมอกร้าย feat. Fongbeer & Kob the X factor"),
        p("หมอกร้าย", "Lipta feat. Fongbeer & Kob the X factor", "")
    );
    assert_eq!(
        parse::lipta("Lipta - ไม่คิด [Karaoke]"),
        p("ไม่คิด", "Lipta", "")
    );
    assert_eq!(
        parse::kia("ไอติม (Skibidi) 【คาราโอเกะ】 JUEPAK"),
        p("ไอติม (Skibidi)", "JUEPAK", "")
    );
    assert_eq!(
        parse::kia("ไอติม (Skibidi) 【คีย์ผู้หญิง + 4】【คาราโอเกะ】 JUEPAK"),
        None
    );
    assert_eq!(
        parse::singthai("[KARAOKE] ออกมายัง? - ANATOMY RABBIT | Are you out yet?"),
        p("ออกมายัง?", "ANATOMY RABBIT", "Are you out yet?")
    );
    assert_eq!(
        parse::any_karaoke("ลบไม่ได้ช่วยให้ลืม(คาราโอเกะ)-INK WARUNTORN X BILLKIN"),
        p("ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN X BILLKIN", "")
    );
    assert_eq!(
        parse::any_karaoke("ฉันต้องคู่กับเธอ Room 39  | คาราโอเกะ"),
        p("ฉันต้องคู่กับเธอ", "Room 39", "")
    );
    assert_eq!(
        parse::any_karaoke("ตกหลุมรักรอบที่ล้าน (love u 1m) -  Kinkaworn x Bell Warisara  คาราโอเกะ"),
        p(
            "ตกหลุมรักรอบที่ล้าน (love u 1m)",
            "Kinkaworn x Bell Warisara",
            ""
        )
    );
    assert_eq!(
        parse::artist_first_karaoke("BOWKYLION Ft. Jeff Satur - ลามปาม (circus) |【KARAOKE】"),
        p("ลามปาม (circus)", "BOWKYLION Ft. Jeff Satur", "")
    );
}

#[test]
fn an_official_upload_always_wins() {
    assert_eq!(
        song_core("ลามปาม (circus)", "BOWKYLION Ft. Jeff Satur"),
        song_core("ลามปาม", "BOWKYLION")
    );
    let mut library = vec![
        channel(
            "Label",
            false,
            vec![row("a", 1, "ลบไม่ได้ช่วยให้ลืม (Erase)", "INK WARUNTORN")],
        ),
        channel(
            "Fan",
            true,
            vec![
                row("b", 2, "ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN X BILLKIN"),
                row("c", 3, "เพลงใหม่", "ใครสักคน"),
            ],
        ),
        channel("Fan 2", true, vec![row("d", 4, "เพลงใหม่", "ใครสักคน")]),
    ];
    drop_covered(&mut library, &[]);
    assert_eq!(ids(&library), ["a", "c"]);
}

#[test]
fn a_kept_version_stays_next_to_the_official_one() {
    let mut library = vec![
        channel(
            "Label",
            false,
            vec![row("a", 1, "ลบไม่ได้ช่วยให้ลืม", "INK WARUNTORN")],
        ),
        channel(
            "Fan",
            true,
            vec![row(
                "15wU4UD-PTY",
                2,
                "ลบไม่ได้ช่วยให้ลืม",
                "INK WARUNTORN X BILLKIN",
            )],
        ),
    ];
    drop_covered(&mut library, &[]);
    assert_eq!(ids(&library), ["a", "15wU4UD-PTY"]);
}

#[test]
fn song_keys_drop_thai_marks_as_python_did() {
    // Python's `\W` treats Thai vowel and tone marks as non-word: keys made since the first harvest depend on it
    assert_eq!(ktv_tools::harvest::pipeline::song_key("ที่รัก", "ก"), "ทรกก");
}

#[test]
fn gmm_layouts() {
    assert_eq!(
        parse::gmm("ึคาราโอเกะ โปรดช่วยกันดูแลคนดี - ตั๊กแตน ชลดา [ Original Karaoke ]"),
        p("โปรดช่วยกันดูแลคนดี", "ตั๊กแตน ชลดา", "")
    );
    assert_eq!(
        parse::gmm(
            "คาราโอเกะ อิจฉาภรรยาอ้าย (It-Cha-Pan-Ra-Ya-Ai) - ศิริพร อำไพพงษ์ [ Original Karaoke ]"
        ),
        p("อิจฉาภรรยาอ้าย", "ศิริพร อำไพพงษ์", "It Cha Pan Ra Ya Ai")
    );
    for title in [
        "คาราโอเกะ ขอโทษ - COCKTAIL Original Karaoke",
        "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaoke",
        "คาราโอเกะ ขอโทษ - COCKTAIL  Original Karaoke ]",
        "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaoke }",
        "คาราโอเกะ ขอโทษ - COCKTAIL [ 3 รอบ ] ( Original Karaoke )",
        "คาราโอเกะ ขอโทษ - COCKTAIL [ Original Karaokeo ]",
    ] {
        assert_eq!(parse::gmm(title), p("ขอโทษ", "COCKTAIL", ""), "{title}");
    }
    assert_eq!(
        parse::gmm("คาราโอเกะ เธอคงไม่รู้ -ZAZA"),
        p("เธอคงไม่รู้", "ZAZA", "")
    );
    assert_eq!(
        parse::gmm("คาราโอเกะ เด็กเกินไป- Three Man Down"),
        p("เด็กเกินไป", "Three Man Down", "")
    );
    // a dash inside a word is not a separator, and the romanised title keeps its own
    assert_eq!(parse::gmm("คาราโอเกะ อยู่ไป-ไม่มีเธอ BLACKHEAD"), None);
    assert_eq!(
        parse::gmm("คาราโอเกะ ลาก่อน (La-Gone) Par- T [Original Karaoke]"),
        p("ลาก่อน", "Par- T", "La Gone")
    );
    assert_eq!(
        parse::gmm("คาราโอเกะ หัวใจสะออน (ซนซน 40 ปี GMM GRAMMY)- โจอี้ ภูวศิษฐ์"),
        p("หัวใจสะออน", "โจอี้ ภูวศิษฐ์", "")
    );
    assert_eq!(parse::gmm("คาราโอเกะ ปวดใจ I-ZAX"), None);
}

#[test]
fn other_labels() {
    assert_eq!(
        parse::party_tyme("LeAnn Rimes - Can't Fight The Moonlight (Karaoke Version)"),
        p("Can't Fight The Moonlight", "LeAnn Rimes", "")
    );
    assert_eq!(parse::party_tyme("Can't Fight The Moonlight"), None);
    assert_eq!(
        parse::vevo("Tata Young - อยากเก็บเธอไว้ทั้งสองคน (Official Karaoke)"),
        p("อยากเก็บเธอไว้ทั้งสองคน", "Tata Young", "")
    );
    assert_eq!(
        parse::vevo("Tata Young - ไม่มีทาง (Give It Back To Me) (Official Karaoke)"),
        p("ไม่มีทาง", "Tata Young", "Give It Back To Me")
    );
    assert_eq!(
        parse::vevo("Tata Young - Dangerous (Official Karaoke) ft. Thaitanium"),
        p("Dangerous", "Tata Young ft. Thaitanium", "")
    );
    assert_eq!(
        parse::vevo("Tata Young - ตัวแสบ (Official Lyric Video)"),
        None
    );
    assert_eq!(
        parse::vevo("Tata Young - ยอม (Completely) (Official Music Video)"),
        None
    );
    assert_eq!(
        parse::title_first("ชื่อเพลง - ศิลปิน [คาราโอเกะ]"),
        p("ชื่อเพลง", "ศิลปิน", "")
    );
    assert_eq!(
        parse::artist_first("ศิลปิน - ชื่อเพลง [Official Karaoke]"),
        p("ชื่อเพลง", "ศิลปิน", "")
    );
    assert_eq!(
        parse::title_colon("ใจเหลือเหลือ : Dr.fuu [Official Karaoke]"),
        p("ใจเหลือเหลือ", "Dr.fuu", "")
    );
    assert_eq!(
        parse::title_colon("คนเก่ง : เต๋า สมชาย [Official karaoke]"),
        p("คนเก่ง", "เต๋า สมชาย", "")
    );
    assert_eq!(parse::title_colon("NA"), None);
    assert_eq!(
        parse::tero("scrubb - รอยยิ้ม | คาราโอเกะ「Hits Karaoke」"),
        p("รอยยิ้ม", "Scrubb", "")
    );
    assert_eq!(parse::tero("scrubb - รอยยิ้ม | Official MV"), None);
}

#[test]
fn lit_official_karaoke() {
    for (title, want) in [
        (
            "PiXXiE - TOXIQUE | OFFICIAL KARAOKE",
            p("TOXIQUE", "PiXXiE", ""),
        ),
        (
            "MABELZ PiXXiE - heartstopper | OFFICIAL KARAOKE",
            p("heartstopper", "MABELZ PiXXiE", ""),
        ),
        (
            "INGKHO PiXXiE - สนทนา (Deep Talk) | OFFICIAL KARAOKE",
            p("สนทนา", "INGKHO PiXXiE", "Deep Talk"),
        ),
        (
            "PiXXiE - มูเตลู (MUTELU) OFFICIAL KARAOKE",
            p("มูเตลู", "PiXXiE", "MUTELU"),
        ),
        (
            "PiXXiE - เด็ด (DED) Official Karaoke",
            p("เด็ด", "PiXXiE", "DED"),
        ),
        (
            "PiXXiE - ติดฝน (rain) VISUALIZER PIANO VER. | OFFICIAL KARAOKE",
            p("ติดฝน (Piano Ver.)", "PiXXiE", "rain"),
        ),
        (
            "PiXXiE - ACHOO! | OFFICIAL KARAOKE",
            p("ACHOO!", "PiXXiE", ""),
        ),
        ("PiXXiE TOXIQUE Official MV", None),
        (
            "Scrubb - ทุกอย่าง (Official Karaoke)",
            p("ทุกอย่าง", "Scrubb", ""),
        ),
        (
            "Scrubb - คู่กัน (Soulmate) (Official Karaoke)",
            p("คู่กัน", "Scrubb", "Soulmate"),
        ),
    ] {
        assert_eq!(parse::lit(title), want, "{title}");
    }
}

#[test]
fn one31_drama_songs_and_smallroom() {
    for (title, want) in [
        (
            "สองใจ [เพลงจากละครวันทอง] - ดา เอ็นโดรฟิน【OFFICIAL KARAOKE】",
            p("สองใจ", "ดา เอ็นโดรฟิน", "วันทอง"),
        ),
        (
            "“พิง” [เพลงจากละครกระเช้าสีดา] - นนท์ ธนนท์【OFFICIAL KARAOKE】",
            p("พิง", "นนท์ ธนนท์", "กระเช้าสีดา"),
        ),
        (
            "รักแท้ [เพลงจากละครคุณชาย] - NuNew【OFFICIAL KARAOKE】",
            p("รักแท้", "NuNew", "คุณชาย"),
        ),
        (
            "oneMV l ฉันมันเป็นคนแบบนี้ - บูม สหรัฐ [OPV ขอเกิดใหม่ใกล้ๆ เธอ] #ต่อแอฟ | one31【KARAOKE】",
            p("ฉันมันเป็นคนแบบนี้", "บูม สหรัฐ", "ขอเกิดใหม่ใกล้ๆ เธอ"),
        ),
        (
            "สองใจ [เพลงจากละครวันทอง] - ดา เอ็นโดรฟิน【OFFICIAL MV】",
            None,
        ),
    ] {
        assert_eq!(parse::one31(title), want, "{title}");
    }
    assert_eq!(
        parse::smallroom("MOOR - แต่งงาน | Will you marry me? [Karaoke]"),
        p("แต่งงาน", "MOOR", "Will you marry me?")
    );
    assert_eq!(
        parse::smallroom("SLUR – เพราะทุกครั้ง | TEARS [Karaoke]"),
        p("เพราะทุกครั้ง", "SLUR", "TEARS")
    );
    assert_eq!(
        parse::smallroom("yarinda \"เพ่ง\" [Karaoke]"),
        p("เพ่ง", "yarinda", "")
    );
    assert_eq!(
        parse::smallroom("LEMONSOUP - บางคน [Karaoke]"),
        p("บางคน", "LEMONSOUP", "")
    );
}

#[test]
fn kept_videos_keep_codes_and_retired_codes_are_never_reused() {
    let old = codes(&[("kept", 30001), ("gone", 30002), ("retired", 30003)]);
    let mut songs = vec![song("new", "ก"), song("kept", "ข")];
    assign_codes(&mut songs, (30001, 30010), &old).expect("room");
    assert_eq!(
        songs
            .iter()
            .map(|s| (s.vid.as_str(), s.code))
            .collect::<Vec<_>>(),
        [("new", Some(30004)), ("kept", Some(30001))]
    );
    let mut back = vec![song("retired", "ก")];
    assign_codes(&mut back, (30001, 30010), &codes(&[("retired", 30003)])).expect("room");
    assert_eq!(back[0].code, Some(30003));
    let mut full = vec![song("a", "ก"), song("b", "ข")];
    assert!(
        assign_codes(&mut full, (1, 1), &codes(&[])).is_err(),
        "a full range is an error, not a reused code"
    );
}

#[test]
fn a_re_upload_never_takes_a_coded_song() {
    // Newest first: the re-upload is listed before the upload that has a code
    let (kept, dropped) = one_per_song(
        vec![
            song("reupload", "ซมซาน"),
            song("old", "ซมซาน"),
            song("other", "เธอคือดวงใจ"),
        ],
        &codes(&[("old", 30001)]),
    );
    assert_eq!(
        kept.iter().map(|s| s.vid.as_str()).collect::<Vec<_>>(),
        ["old", "other"]
    );
    assert_eq!(dropped, 1);
    // Neither has a code yet: the newest wins
    let (kept, _) = one_per_song(vec![song("b", "ซมซาน"), song("a", "ซมซาน")], &codes(&[]));
    assert_eq!(
        kept.iter().map(|s| s.vid.as_str()).collect::<Vec<_>>(),
        ["b"]
    );
}

#[test]
fn retired_codes() {
    let mut retired = BTreeMap::from([(30003, "back".to_owned())]);
    let old = codes(&[("kept", 30001), ("gone", 30002), ("back", 30003)]);
    let library = vec![channel(
        "A",
        false,
        vec![row("kept", 30001, "t", "a"), row("back", 30003, "u", "b")],
    )];
    retire_codes(&old, &library, &mut retired);
    assert_eq!(retired, BTreeMap::from([(30002, "gone".to_owned())]));
    assert_eq!(store::retired_json(&retired), "{\n\"30002\": \"gone\"\n}\n");
    assert_eq!(store::retired_json(&BTreeMap::new()), "{}\n");
}

#[test]
fn library_json_round_trips_genres() {
    let library = vec![
        LibraryChannel {
            genres: vec![
                ("v2".into(), json!("Rock")),
                ("v1".into(), json!("Luk Thung")),
            ],
            intro_skip_secs: 18,
            songs: vec![row("v1", 30001, "t", "a"), row("v2", 30002, "u", "b")],
            ..channel("A", false, vec![])
        },
        LibraryChannel {
            genre: Some("Indie".into()),
            songs: vec![row("v3", 65001, "x", "y")],
            ..channel("B", false, vec![])
        },
    ];
    let text = store::library_json(&library);
    assert!(
        text.contains("\"genres\":{\n    \"v1\":\"Luk Thung\",\n    \"v2\":\"Rock\"\n  }"),
        "sorted, one per line"
    );
    assert!(!text.contains("\"genres\":{}"), "empty maps are left out");
    let dir = scratch("json");
    let path = dir.join("library.json");
    store::write(&path, &text).expect("write");
    assert_eq!(
        store::library_json(&store::read_library(&path).expect("read")),
        text,
        "stable output"
    );
}

#[test]
fn a_channel_that_lost_much_of_its_songs_stops_the_run() {
    assert_eq!(
        check_shrink("Small", 10, 2),
        Ok(()),
        "small channels may change freely"
    );
    assert_eq!(check_shrink("Label", 100, 85), Ok(()));
    assert_eq!(
        check_shrink("Label", 100, 79),
        Err(HarvestError::CutShort("Label".into(), 79, 100))
    );
}

#[test]
fn a_pinned_video_not_read_now_keeps_its_previous_row() {
    let picks = Channel {
        name: "Picks",
        videos: &["aaaaaaaaaaa", "bbbbbbbbbbb"],
        codes: (79001, 79499),
        ..CHANNELS[14]
    };
    let listed = [Listed {
        vid: "bbbbbbbbbbb".into(),
        secs: 200,
        title: "เพลงบี - ศิลปินบี | คาราโอเกะ".into(),
        views: None,
    }];
    let old_rows = HashMap::from([(
        "aaaaaaaaaaa".to_owned(),
        Row {
            vid: "aaaaaaaaaaa".into(),
            code: 79001,
            secs: 250,
            title: "เพลงเอ".into(),
            artist: "ศิลปินเอ".into(),
            alias: String::new(),
        },
    )]);
    let curated_ids = HashSet::new();
    let old_codes = codes(&[("aaaaaaaaaaa", 79001)]);
    let previous = Previous {
        curated_ids: &curated_ids,
        old_codes: &old_codes,
        old_rows: Some(&old_rows),
    };
    let out = harvest(&picks, &listed, &previous, None).expect("harvest");
    assert_eq!(
        out.songs,
        [
            Row {
                vid: "aaaaaaaaaaa".into(),
                code: 79001,
                secs: 250,
                title: "เพลงเอ".into(),
                artist: "ศิลปินเอ".into(),
                alias: String::new()
            },
            Row {
                vid: "bbbbbbbbbbb".into(),
                code: 79002,
                secs: 200,
                title: "เพลงบี".into(),
                artist: "ศิลปินบี".into(),
                alias: String::new()
            },
        ]
    );
}

#[test]
fn guides_of_songs_that_left_are_dropped() {
    let library = vec![channel("A", false, vec![row("aaaaaaaaaaa", 1, "t", "a")])];
    let guides = vec![
        ("aaaaaaaaaaa".to_owned(), json!({"video_id": "x"})),
        ("gone_gone_1".to_owned(), json!({"video_id": "y"})),
        (
            "curatedvid1".to_owned(),
            json!({"video_id": "z", "offset_secs": -18.2, "rate": 1.0, "auto": true}),
        ),
    ];
    let curated = [Curated {
        code: None,
        youtube_id: "curatedvid1".into(),
        title: String::new(),
        artist: String::new(),
    }];
    let (kept, gone) = prune_guides(guides, &library, &curated);
    assert_eq!(
        kept.iter().map(|(vid, _)| vid.as_str()).collect::<Vec<_>>(),
        ["aaaaaaaaaaa", "curatedvid1"]
    );
    assert_eq!(gone, 1);
    assert_eq!(
        store::guides_json(&kept),
        "{\n  \"aaaaaaaaaaa\": {\"video_id\":\"x\"},\n  \"curatedvid1\": {\"video_id\":\"z\",\"offset_secs\":-18.2,\"rate\":1.0,\"auto\":true}\n}\n",
        "the layout match_mv writes"
    );
}

#[test]
fn shipped_library_has_no_unofficial_song_an_official_upload_has() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let paths = Paths::under(&root);
    let library = store::read_library(&paths.library).expect("library");
    let curated = store::read_catalog(&paths.catalog).expect("catalog");
    let mut checked = library.clone();
    drop_covered(&mut checked, &curated);
    assert_eq!(ids(&checked), ids(&library));
}

/// A fresh scratch directory under the system temp dir
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ktv-harvest-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir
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

/// tests/fixtures/harvest: a sample of every channel's real listing (2026-12-26), replayed from an empty songbook.
/// expected/ is what the Python harvester wrote from it; the output must stay the same bytes.
#[test]
fn golden_run_matches_the_python_harvester() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("harvest");
    let root = scratch("golden");
    copy_dir(&fixture.join("root"), &root);
    let options = Options {
        source: Source::Replay(fixture.join("listing.tsv")),
        dump: Some(root.join("dump.tsv")),
        check_embed: false,
    };
    run(&Paths::under(&root), &options).expect("run");
    for (written, expected) in [
        ("assets/library.json", "library.json"),
        ("tools/retired_codes.json", "retired_codes.json"),
    ] {
        let got = std::fs::read_to_string(root.join(written)).expect("written");
        let want =
            std::fs::read_to_string(fixture.join("expected").join(expected)).expect("expected");
        assert!(got == want, "{written} differs from the Python harvester's");
    }
    let dumped = std::fs::read_to_string(root.join("dump.tsv")).expect("dump");
    assert_eq!(
        dumped,
        std::fs::read_to_string(fixture.join("listing.tsv")).expect("listing"),
        "a dump replays as read"
    );
}
