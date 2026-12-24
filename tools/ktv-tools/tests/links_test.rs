use ktv_tools::links::{all_links, render_report};
use ktv_tools::pool::par_map;
use ktv_tools::types::{CatalogSong, Library, LinkKind, LinkStatus};
use serde_json::{json, Map, Value};

fn fixtures() -> (Vec<CatalogSong>, Library, Map<String, Value>) {
    let catalog = serde_json::from_value(json!([
        {"code": "10001", "title": "A", "artist": "X", "youtube_id": "aaaaaaaaaaa", "guide": {"video_id": "ggggggggggg", "offset_secs": -18.0}},
        {"code": "10002", "title": "B", "artist": "Y", "youtube_id": "bbbbbbbbbbb"}
    ]))
    .unwrap();
    let library = serde_json::from_value(json!({"channels": [
        {"name": "c", "songs": [["lib00000001", 30001, 200, "L1", "Z", ""], ["lib00000002", 30002, 210, "L2", "Z", "alias"]]}
    ]}))
    .unwrap();
    let mv = json!({
        "lib00000001": {"video_id": "mvmvmvmvmv1"},
        "notinlibrar": {"video_id": "mvmvmvmvmv2"}
    });
    (catalog, library, mv.as_object().unwrap().clone())
}

#[test]
fn collects_every_playable_video_once() {
    let (catalog, library, mv) = fixtures();
    let links = all_links(&catalog, &library, &mv);
    let seen: Vec<(LinkKind, &str)> = links
        .iter()
        .map(|l| (l.kind, l.video_id.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            (LinkKind::Karaoke, "aaaaaaaaaaa"),
            (LinkKind::Karaoke, "bbbbbbbbbbb"),
            (LinkKind::Guide, "ggggggggggg"),
            (LinkKind::Library, "lib00000001"),
            (LinkKind::Library, "lib00000002"),
            // an official video only counts when its karaoke video is in the library
            (LinkKind::Mv, "mvmvmvmvmv1"),
        ]
    );
    let mv_link = links.last().unwrap();
    assert_eq!(
        (mv_link.code.as_str(), mv_link.title.as_str()),
        ("30001", "L1")
    );
}

#[test]
fn report_lists_only_dead_links_and_names_the_reason() {
    let (catalog, library, mv) = fixtures();
    let links = all_links(&catalog, &library, &mv);
    let mut statuses = vec![LinkStatus::Ok; links.len()];
    statuses[1] = LinkStatus::Dead(404);
    statuses[4] = LinkStatus::Unreachable;
    let report = render_report(&links, &statuses);
    assert!(
        report.starts_with("Checked 6 videos: 4 ok, 1 dead, 1 unreachable\n"),
        "{report}"
    );
    assert!(report.contains("| 10002 | B — Y | karaoke | [bbbbbbbbbbb](https://www.youtube.com/watch?v=bbbbbbbbbbb) | 404 removed |"));
    assert!(report.contains("\nFix: **karaoke / guide**"));
}

#[test]
fn report_is_one_line_when_nothing_is_dead() {
    let (catalog, library, mv) = fixtures();
    let links = all_links(&catalog, &library, &mv);
    let report = render_report(&links, &vec![LinkStatus::Ok; links.len()]);
    assert_eq!(report, "Checked 6 videos: 6 ok, 0 dead, 0 unreachable\n");
}

#[test]
fn par_map_keeps_input_order() {
    let items: Vec<u32> = (0..200).collect();
    assert_eq!(
        par_map(&items, 8, |n| n * 2),
        items.iter().map(|n| n * 2).collect::<Vec<_>>()
    );
    assert!(par_map(&Vec::<u32>::new(), 8, |n| *n).is_empty());
}
