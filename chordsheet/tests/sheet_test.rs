use ktv_chordsheet::{view, wasm::answer, Key, Play, Sheet, SheetErrorKind, MAX_TEXT};

fn sheet(text: &str) -> Sheet {
    text.parse().unwrap()
}

fn names(text: &str, key: Option<&str>, shift: i32) -> Vec<Vec<String>> {
    let v = view(&sheet(text), key.map(|k| k.parse().unwrap()), shift);
    v.sections
        .iter()
        .flat_map(|s| s.bars.iter())
        .map(|bar| bar.iter().map(|(name, _)| name.clone()).collect())
        .collect()
}

#[test]
fn bars_come_from_bar_lines_or_one_per_chord() {
    let with_lines = sheet("| Am | F | C | G |");
    assert_eq!(with_lines, sheet("Am F C G"));
    assert_eq!(with_lines.sections[0].bars.len(), 4);
    assert_eq!(with_lines.sections[0].name, "");
}

#[test]
fn dots_share_a_bar_percent_repeats_it_and_rests_are_silent() {
    let s = sheet("Am . . G | % | - | . F");
    let shares: Vec<Vec<u32>> = s.sections[0]
        .bars
        .iter()
        .map(|b| b.iter().map(|x| x.share).collect())
        .collect();
    assert_eq!(shares, [vec![3, 1], vec![3, 1], vec![1], vec![1, 1]]);
    assert_eq!(s.sections[0].bars[2][0].play, Play::Rest);
    assert_eq!(s.sections[0].bars[3][0].play, Play::Hold);
}

#[test]
fn sections_repeat_in_playing_order() {
    let v = view(
        &sheet("[Intro]\nC G\n\n[ท่อนฮุก] x2\nAm F\n[Empty]\n"),
        None,
        0,
    );
    assert_eq!(
        v.sections
            .iter()
            .map(|s| (s.name.as_str(), s.times))
            .collect::<Vec<_>>(),
        [("Intro", 1), ("ท่อนฮุก", 2)]
    );
    assert_eq!(v.order, [[0, 0], [0, 1], [1, 0], [1, 1], [1, 0], [1, 1]]);
}

#[test]
fn lyrics_and_slips_are_refused_with_their_line() {
    let line = |text: &str| text.parse::<Sheet>().unwrap_err().line;
    assert_eq!(line("Am F\nรักเธอ"), 2);
    assert_eq!(line("[Verse\nAm"), 1);
    assert_eq!(line("[Verse] x99\nAm"), 1);
    assert_eq!(line("%"), 1);
    assert_eq!(
        "%".parse::<Sheet>().unwrap_err().kind,
        SheetErrorKind::NothingToRepeat
    );
    assert!("C ".repeat(MAX_TEXT).parse::<Sheet>().is_err());
    assert!(
        format!("[A] x16\n{}", "C ".repeat(100))
            .parse::<Sheet>()
            .is_err(),
        "1,600 bars"
    );
}

#[test]
fn moved_chords_are_spelled_for_the_new_key() {
    // G up 3 is Bb: flats, though the sheet was typed with sharps
    assert_eq!(
        names("G D/F# Em C", Some("G"), 3),
        [["Bb"], ["F/A"], ["Gm"], ["Eb"]]
    );
    assert_eq!(
        names("F Bb C F", Some("F"), 2),
        [["G"], ["C"], ["D"], ["G"]]
    );
    assert_eq!(
        names("F Bb C F", Some("F"), -1),
        [["E"], ["A"], ["B"], ["E"]]
    );
    assert_eq!(
        names("A# F", Some("F"), 0),
        [["A#"], ["F"]],
        "as typed until moved"
    );
    assert_eq!(names("A# F", Some("F"), 12), [["A#"], ["F"]]);
}

#[test]
fn the_key_is_worked_out_from_the_chords() {
    let guess = |text: &str| sheet(text).guess_key().map(|k| k.to_string());
    assert_eq!(guess("C F G C"), Some("C".to_string()));
    assert_eq!(guess("D G A D"), Some("D".to_string()));
    assert_eq!(guess("C F"), None, "too little to say");
}

#[test]
fn keys_read_and_move() {
    let key = |k: &str| k.parse::<Key>();
    for name in ["C", "Db", "F#", "Bb", "Am", "F#m", "Ebm"] {
        assert_eq!(key(name).unwrap().to_string(), name);
    }
    assert_eq!(key("Am").unwrap().transposed(-2).to_string(), "Gm");
    assert!(key("H").is_err() && key("Am7").is_err() && key("").is_err());
}

#[test]
fn the_page_gets_json_or_the_line_to_fix() {
    assert_eq!(
        answer("C\n[A] x2\nC . G", 2),
        r#"{"key":"D","guess":null,"sections":[{"name":"A","times":2,"bars":[[["D",1]],[["",1]],[["A",1]]]}],"order":[[0,0],[0,1],[0,2],[0,0],[0,1],[0,2]]}"#
    );
    let error: serde_json::Value = serde_json::from_str(&answer("\nC\nla la", 0)).unwrap();
    assert_eq!(error["line"], 2);
    assert_eq!(
        answer("", 0),
        r#"{"key":null,"guess":null,"sections":[],"order":[]}"#
    );
}
