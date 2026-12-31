use std::collections::HashSet;
use std::sync::LazyLock;

use app::catalog::{builtin_catalog, channels, find_song, is_duet, keypad_code, CUSTOM_CODES};
use app::library::{self, Library, Songbook, ID_PREFIX};
use app::picks::{Picks, Shelf};
use app::search::search;
use app::types::Song;

const LIBRARY_JSON: &str = include_str!("../assets/library.json");
const MV_GUIDES_JSON: &str = include_str!("../assets/mv_guides.json");

/// Parsed once and leaked, as the app keeps it for the page's life (guides first, as the app installs them).
static BOOK: LazyLock<&'static Songbook> = LazyLock::new(|| {
    library::install_guides(MV_GUIDES_JSON, None).expect("assets/mv_guides.json must match MvGuide entries");
    Box::leak(Box::new(Songbook::new(library::parse(LIBRARY_JSON).expect("assets/library.json must parse"))))
});
static SONGS: LazyLock<&'static [Song]> = LazyLock::new(|| lib().songs());

fn lib() -> Library {
    Library::new(*BOOK)
}

fn is_youtube_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[test]
fn test_library_is_well_formed() {
    assert!(SONGS.len() > 1000, "library looks truncated: {} songs", SONGS.len());
    for song in *SONGS {
        assert!(song.id.starts_with(ID_PREFIX), "{}: id prefix", song.id);
        assert!(is_youtube_id(&song.youtube_id), "{}: bad youtube_id", song.id);
        assert_eq!(keypad_code(&song.code), Some(song.code.as_str()), "{}: code must be 5 digits", song.id);
        assert!(!song.title.trim().is_empty() && !song.artist.trim().is_empty(), "{}: empty title/artist", song.id);
        assert!(song.intro_skip_secs < song.duration_secs, "{}: intro skip past the end", song.id);
        assert_eq!(song.guide, app::library::timed_guide(&song.youtube_id), "{}: a guide only from a timed mv_guides entry", song.id);
    }
}

#[test]
fn test_library_ids_and_codes_never_collide_with_the_catalog_or_add_url() {
    let mut ids: HashSet<&str> = builtin_catalog().iter().map(|s| s.id.as_str()).collect();
    let mut codes: HashSet<&str> = builtin_catalog().iter().map(|s| s.code.as_str()).collect();
    let curated_videos: HashSet<&str> = builtin_catalog().iter().map(|s| s.youtube_id.as_str()).collect();
    for song in *SONGS {
        assert!(ids.insert(&song.id), "duplicate id {}", song.id);
        assert!(codes.insert(&song.code), "duplicate code {}", song.code);
        assert!(!curated_videos.contains(song.youtube_id.as_str()), "{}: already in catalog.json", song.id);
        let code: u32 = song.code.parse().unwrap();
        assert!(!CUSTOM_CODES.contains(&code), "{}: code {code} is in the Add URL range", song.id);
    }
}

#[test]
fn test_code_lookup_prefers_the_catalog_then_the_library() {
    let song = &SONGS[SONGS.len() / 2];
    let found = find_song(builtin_catalog(), lib(), |s| s.code == song.code).unwrap();
    assert_eq!(found.id, song.id);
    let curated = &builtin_catalog()[0];
    assert_eq!(find_song(builtin_catalog(), lib(), |s| s.code == curated.code).unwrap().id, curated.id);
    assert!(find_song(builtin_catalog(), Library::default(), |s| s.code == song.code).is_none(), "not loaded yet");
}

#[test]
fn test_shelves_and_search_cover_the_library() {
    let cat = builtin_catalog();
    let mut picks = Picks::default();
    let starred = &SONGS[10];
    picks.toggle_favourite(&starred.id);
    picks.record_sung(&starred.id, 60.0);
    assert_eq!(picks.shelf(cat, lib(), &Shelf::All).len(), cat.len() + SONGS.len());
    assert_eq!(picks.shelf(cat, lib(), &Shelf::Favourites)[0].id, starred.id);
    assert_eq!(picks.shelf(cat, lib(), &Shelf::Recent)[0].id, starred.id);
    let rock = picks.shelf(cat, lib(), &Shelf::Category("Rock"));
    assert!(rock.iter().all(|s| s.category == "Rock"));
    assert!(rock.iter().any(|s| s.id.starts_with(ID_PREFIX)), "labelled library songs join the genre shelf");

    let all = cat.iter().chain(*SONGS);
    let hits = search(all.clone(), lib(), &starred.title);
    assert!(hits.songs.iter().any(|s| s.id == starred.id), "title search finds a library song");
    let with_alias = SONGS.iter().find(|s| !s.aliases.is_empty()).unwrap();
    assert!(search(all, lib(), &with_alias.aliases[0]).songs.iter().any(|s| s.id == with_alias.id), "romanised alias");
}

#[test]
fn test_precomputed_key_only_for_the_library_s_own_entries() {
    let song = &SONGS[42];
    assert_eq!(lib().search_key(song), Some(app::search::search_key(song).as_str()));
    assert_eq!(lib().search_key(&song.clone()), None, "a copy (e.g. in the queue) is normalised on the fly");
    assert_eq!(lib().search_key(&builtin_catalog()[0]), None);
    assert_eq!(Library::default().search_key(song), None);
}

#[test]
fn test_malformed_library_is_an_error_not_a_panic() {
    assert!(library::parse("{}").is_err());
    assert!(library::parse(r#"{"channels":[{"name":"x","intro_skip_secs":0,"songs":[["id",1]]}]}"#).is_err());
    let one = r#"{"channels":[{"name":"GMM Karaoke","intro_skip_secs":18,"songs":[["abcdefghijk",30001,64,"t","a",""]]}]}"#;
    let songs = library::parse(one).unwrap();
    assert_eq!((songs[0].intro_skip_secs, songs[0].aliases.len()), (16, 0), "intro capped on a short song");
}

#[test]
fn test_songbook_video_finds_curated_and_library_but_not_custom() {
    use app::catalog::{custom_song_id, songbook_video};
    let curated = &builtin_catalog()[0];
    let listed = &SONGS[0];
    let custom = Song { id: custom_song_id("zzzzzzzzzzz"), youtube_id: "zzzzzzzzzzz".to_string(), ..curated.clone() };
    let catalog: Vec<Song> = builtin_catalog().iter().cloned().chain([custom]).collect();

    assert_eq!(songbook_video(&catalog, lib(), &curated.youtube_id).map(|s| &s.id), Some(&curated.id));
    assert_eq!(songbook_video(&catalog, lib(), &listed.youtube_id).map(|s| &s.id), Some(&listed.id));
    assert_eq!(songbook_video(&catalog, lib(), "zzzzzzzzzzz"), None, "an Add URL song is not a songbook song");
    assert_eq!(songbook_video(&catalog, Library::default(), &listed.youtube_id), None, "library not loaded yet");
}

#[test]
fn test_retired_codes_are_not_reused() {
    let retired: std::collections::HashMap<String, String> =
        serde_json::from_str(include_str!("../tools/retired_codes.json")).expect("tools/retired_codes.json must parse");
    for song in *SONGS {
        if let Some(vid) = retired.get(&song.code) {
            assert_eq!(vid, &song.youtube_id, "code {} was retired from {vid}, now given to {}", song.code, song.title);
        }
    }
}

#[test]
fn test_mv_guides_point_at_library_songs() {
    use app::library::{guides, suggested_video, timed_guide};
    let by_video: std::collections::HashMap<&str, &Song> = SONGS.iter().map(|s| (s.youtube_id.as_str(), s)).collect();
    let guides = guides().expect("installed with the library");
    assert!(!guides.is_empty());
    for (karaoke_id, guide) in guides {
        let song = by_video.get(karaoke_id.as_str()).unwrap_or_else(|| panic!("{karaoke_id}: not a library song"));
        assert!(is_youtube_id(&guide.video_id), "{karaoke_id}: bad video id {}", guide.video_id);
        assert_ne!(&guide.video_id, karaoke_id, "{karaoke_id}: the guide must be a different video");
        match guide.offset_secs {
            // Timed: the library song carries it, so its Vocal button shows
            Some(_) => {
                assert_eq!(song.guide, timed_guide(karaoke_id), "{karaoke_id}");
                assert_eq!(suggested_video(karaoke_id), None);
            }
            None => {
                assert_eq!(song.guide, None, "{karaoke_id}: an unchecked suggestion must not reach singers");
                assert_eq!(suggested_video(karaoke_id), Some(guide.video_id.as_str()));
            }
        }
    }
}

#[test]
fn test_every_label_keeps_its_code_range() {
    let ranges = [
        ("GMM Karaoke", 30001..=49999),
        ("Whattheduck", 50001..=54999),
        ("Muzik Move Karaoke", 55001..=59999),
        ("RS Music", 60001..=64999),
        ("Smallroom Karaoke", 65001..=69999),
        ("LIT Entertainment", 70001..=70999),
        ("one31", 71001..=71999),
        ("SCRUBB MUSIC TUBE", 72001..=72999),
        ("TERO MUSIC", 73001..=73999),
        ("Tata Young VEVO", 74001..=74999),
        ("Party Tyme Karaoke", 75001..=75999),
    ];
    for (channel, range) in ranges {
        let songs: Vec<&Song> = SONGS.iter().filter(|s| s.channel == channel).collect();
        assert!(!songs.is_empty(), "{channel}: no songs");
        for song in songs {
            let code: u32 = song.code.parse().unwrap();
            assert!(range.contains(&code), "{channel}: {} has code {code}", song.title);
        }
    }
}

#[test]
fn test_library_genres_are_known_and_label_based() {
    use app::catalog::CATEGORIES;
    let file: app::library::LibraryFile = serde_json::from_str(LIBRARY_JSON).unwrap();
    for channel in &file.channels {
        let ids: HashSet<&str> = channel.songs.iter().map(|row| row.0.as_str()).collect();
        for (vid, genre) in &channel.genres {
            assert!(ids.contains(vid.as_str()), "{}: genre for unknown video {vid}", channel.name);
            assert!(CATEGORIES.contains(&genre.as_str()), "{}: unknown genre {genre}", channel.name);
        }
    }
    for song in *SONGS {
        assert!(song.category.is_empty() || CATEGORIES.contains(&song.category.as_str()), "{}: {}", song.title, song.category);
    }
    let count = |channel: &str, genre: &str| SONGS.iter().filter(|s| s.channel == channel && s.category == genre).count();
    let smallroom = SONGS.iter().filter(|s| s.channel == "Smallroom Karaoke").count();
    assert_eq!(count("Smallroom Karaoke", "Indie"), smallroom, "Smallroom is an indie label");
    assert!(count("GMM Karaoke", "Luk Thung") > 1000 && count("GMM Karaoke", "Rock") > 300);
}

#[test]
fn test_genre_chip_now_lists_library_songs() {
    let shelf = Picks::default().shelf(builtin_catalog(), lib(), &Shelf::Category("Luk Thung"));
    let from_library = shelf.iter().filter(|s| s.id.starts_with(ID_PREFIX)).count();
    assert!(from_library > 1000, "{from_library} library songs under Luk Thung");
}

#[test]
fn test_auto_timed_guides_are_gmm_official_audio_at_the_intro_offset() {
    use app::library::{auto_timed, guides};
    let _ = *SONGS;
    for (karaoke_id, guide) in guides().expect("installed with the library").iter().filter(|(_, g)| g.auto) {
        let song = SONGS.iter().find(|s| &s.youtube_id == karaoke_id).unwrap();
        assert_eq!(song.channel, "GMM Karaoke", "{karaoke_id}: only GMM has the fixed intro");
        assert_eq!((guide.offset_secs, guide.rate), (Some(-18.2), Some(1.0)), "{karaoke_id}");
        assert!(auto_timed(karaoke_id));
        assert!(song.guide.is_some(), "{karaoke_id}: an auto-timed song has its Vocal button");
    }
}

#[test]
fn test_song_index_for_the_phone_page_has_every_song_once_with_four_fields() {
    use app::catalog::builtin_catalog;
    let library = app::library::parse(include_str!("../assets/library.json")).expect("library parses");
    let lib = app::library::Library::new(Box::leak(Box::new(app::library::Songbook::new(library))));
    let songs: Vec<_> = builtin_catalog().iter().chain(lib.songs()).collect();
    let index = app::library::song_index(songs.iter().copied(), &[]);
    let lines: Vec<&str> = index.lines().collect();
    assert_eq!(lines.len(), songs.len());
    assert!(lines.iter().all(|line| line.split('\t').count() == 4), "four fields per line");
    let codes: std::collections::HashSet<&str> = lines.iter().map(|l| l.split('\t').next().unwrap_or_default()).collect();
    assert_eq!(codes.len(), lines.len(), "codes are unique, so a tapped result requests one song");
    assert!(index.contains("10004\tรักไม่ไหวแล้วโว้ย\tโจอี้ ภูวศิษฐ์\t"), "booth codes and titles");
}

#[test]
fn label_search_lists_that_label_after_songs_that_match_themselves() {
    let songs = builtin_catalog().iter().chain(lib().songs());
    let hits = search(songs, lib(), "smallroom").songs;
    let smallroom = hits.iter().filter(|s| s.channel == "Smallroom Karaoke").count();
    assert!(smallroom >= 200, "{smallroom} Smallroom songs");
    // Two letters never list a whole label
    let short = search(builtin_catalog().iter().chain(lib().songs()), lib(), "sm").songs;
    assert!(short.iter().filter(|s| s.channel == "Smallroom Karaoke").count() < 50);
}

#[test]
fn every_label_is_listed_once_biggest_first() {
    let all = channels(builtin_catalog().iter().chain(lib().songs()));
    assert_eq!(all.first().map(String::as_str), Some("GMM Karaoke"));
    assert!(all.iter().any(|c| c == "MEAN") && all.iter().any(|c| c == "Believe Records"));
    assert_eq!(all.len(), all.iter().collect::<HashSet<_>>().len());
}

#[test]
fn duets_shelf_has_guest_and_pair_songs_only() {
    let duets = Picks::default().shelf(builtin_catalog(), lib(), &Shelf::Duets);
    assert!(duets.len() > 100, "{} duets", duets.len());
    assert!(duets.iter().all(|s| is_duet(s)));
    let pair = |artist: &str| Song { artist: artist.to_string(), ..builtin_catalog()[0].clone() };
    assert!(is_duet(&pair("ไผ่ พงศธร x ต่าย อรทัย")));
    assert!(is_duet(&pair("ไอซ์ ศรัณยู Feat  Bamm")));
    assert!(is_duet(&pair("BOWKYLION Ft. NONT TANONT")));
    assert!(is_duet(&pair("กอล์ฟ & ไมค์")));
    assert!(!is_duet(&pair("Bodyslam")));
    assert!(!is_duet(&pair("Xavier")));
}

#[test]
fn unofficial_channels_are_marked_and_can_be_left_out() {
    let _ = lib();
    assert!(library::is_unofficial("SINGTHAI") && library::is_unofficial("KIA Midi"));
    assert!(!library::is_unofficial("GMM Karaoke"));
    let settings = app::types::AppSettings { hide_unofficial: true, ..Default::default() };
    assert!(settings.hidden_labels().iter().any(|c| c == "SINGTHAI"));
    assert!(app::types::AppSettings::default().hidden_labels().is_empty());
}

fn approved(text: Option<&str>) -> app::library::Additions<'_> {
    app::library::Additions { approved: text, ..Default::default() }
}

#[test]
fn mv_songs_keep_to_their_codes_and_have_no_karaoke_in_the_library() {
    let file: app::library::LibraryFile = serde_json::from_str(include_str!("../assets/mv_songs.json")).expect("mv_songs.json");
    let mut taken: HashSet<String> = SONGS.iter().chain(builtin_catalog()).flat_map(|s| [s.code.clone(), s.youtube_id.clone()]).collect();
    assert!(file.channels.iter().all(|c| c.mv && !c.unofficial));
    let rows: Vec<_> = file.channels.iter().flat_map(|c| &c.songs).collect();
    assert!(rows.len() > 1000, "the list looks truncated: {}", rows.len());
    for app::library::LibraryRow(id, code, secs, title, artist, _) in rows {
        assert!((21001..=29999).contains(code), "{id}: code {code}");
        assert!(taken.insert(code.to_string()) && taken.insert(id.clone()), "{id} / {code} taken");
        assert!(is_youtube_id(id) && (120..=600).contains(secs) && !title.is_empty() && !artist.is_empty(), "{id}");
    }
}

#[test]
fn mv_songs_come_last_are_marked_and_leave_when_a_request_brings_the_karaoke() {
    let library = r#"{"channels":[{"name":"Label","intro_skip_secs":0,"songs":[["aaaaaaaaaaa",30001,200,"หนึ่ง","ก",""]]}]}"#;
    let extras = r#"{"channels":[{"name":"Requested","intro_skip_secs":0,"songs":[["bbbbbbbbbbb",85001,0,"สอง","ข",""]]}]}"#;
    let mvs = r#"{"channels":[{"name":"MVs","intro_skip_secs":0,"mv":true,"songs":[["ccccccccccc",21001,200,"สอง","ข",""],["ddddddddddd",21002,200,"สาม","ค",""]]}]}"#;
    let add = app::library::Additions { approved: Some(extras), mv_songs: Some(mvs), ..Default::default() };
    let songs = app::library::parse_with(library, &add).unwrap();
    assert_eq!(songs.iter().map(|s| s.code.as_str()).collect::<Vec<_>>(), ["30001", "85001", "21002"]);
    assert!(app::library::is_mv_only("MVs") && !app::library::is_mv_only("Label"));
    let index = app::library::song_index(&songs, &[&songs[1], &songs[2]]);
    assert_eq!(index.lines().map(|l| l.split('\t').count()).collect::<Vec<_>>(), [4, 5, 5]);
    let kinds: Vec<_> = index.lines().map(|l| l.split('\t').nth(4).unwrap_or_default()).collect();
    assert_eq!(kinds, ["", "hit", "mv"], "the phone page tells an MV from karaoke, and knows the top hits");
}

#[test]
fn approved_requests_join_after_the_library_once_and_bad_extras_are_ignored() {
    let library = r#"{"channels":[{"name":"Label","intro_skip_secs":0,"songs":[["aaaaaaaaaaa",1001,200,"เพลงหนึ่ง","ศิลปิน",""]]}]}"#;
    let extras = r#"{"channels":[
        {"name":"Requested","intro_skip_secs":0,"songs":[["aaaaaaaaaaa",85001,0,"ซ้ำ","x",""]]},
        {"name":"Requested (unofficial)","intro_skip_secs":0,"unofficial":true,"songs":[["bbbbbbbbbbb",85002,0,"เพลงขอ","วง",""]]}]}"#;
    let songs = app::library::parse_with(library, &approved(Some(extras))).unwrap();
    let ids: Vec<(&str, &str)> = songs.iter().map(|s| (s.youtube_id.as_str(), s.code.as_str())).collect();
    assert_eq!(ids, [("aaaaaaaaaaa", "1001"), ("bbbbbbbbbbb", "85002")], "the library's own copy wins; the request joins last");
    assert_eq!(songs[1].channel, "Requested (unofficial)");
    assert!(app::library::is_unofficial("Requested (unofficial)"));
    assert_eq!(app::library::parse_with(library, &approved(Some("{oops"))).unwrap().len(), 1);
    assert_eq!(app::library::parse_with(library, &approved(None)).unwrap().len(), 1);
}

#[test]
fn the_approved_requests_backup_keeps_to_its_codes() {
    // tools/extras_backup.json: the weekly copy of R2 extras.json (absent until a request was approved)
    let Ok(text) = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tools/extras_backup.json")) else { return };
    let file: app::library::LibraryFile = serde_json::from_str(&text).expect("the backup parses as a library file");
    let library_codes: HashSet<u32> = SONGS.iter().filter_map(|s| s.code.parse().ok()).collect();
    for row in file.channels.iter().flat_map(|c| &c.songs) {
        let app::library::LibraryRow(id, code, ..) = row;
        assert!((85001..=89999).contains(code), "{id}: code {code} outside the requests range");
        assert!(!library_codes.contains(code) || SONGS.iter().any(|s| s.youtube_id == *id), "{id}: code {code} taken by another song");
        assert!(is_youtube_id(id), "{id}: bad video id");
    }
}
