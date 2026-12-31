use std::collections::HashMap;

use app::catalog::builtin_catalog;
use app::library::{parse, Library, PopularityFile, Songbook};
use app::picks::{by_popularity, lead_artist, top_hits, Picks, Shelf, MAX_HITS, MAX_PER_ARTIST};
use app::search::search;
use app::types::Song;

const POPULARITY: &str = include_str!("../assets/popularity.json");

fn shipped() -> Library {
    let songs = parse(include_str!("../assets/library.json")).expect("library");
    Library::new(Box::leak(Box::new(Songbook::new(songs).with_popularity(Some(POPULARITY)))))
}

/// A small library: (code, title, artist) in file order, ranked by `codes`.
fn small(rows: &[(u32, &str, &str)], codes: &[u32]) -> Library {
    let rows: Vec<String> = rows.iter().map(|(code, title, artist)| format!(r#"["vid{code:08}",{code},200,"{title}","{artist}",""]"#)).collect();
    let json = format!(r#"{{"channels":[{{"name":"Label","intro_skip_secs":0,"songs":[{}]}}]}}"#, rows.join(","));
    let ranking = format!(r#"{{"as_of":"2026-12-31","codes":{codes:?}}}"#);
    Library::new(Box::leak(Box::new(Songbook::new(parse(&json).expect("rows")).with_popularity(Some(&ranking)))))
}

fn codes<'a>(songs: &[&'a Song]) -> Vec<&'a str> {
    songs.iter().map(|s| s.code.as_str()).collect()
}

#[test]
fn test_shipped_ranking_covers_the_songbook_once() {
    let file: PopularityFile = serde_json::from_str(POPULARITY).expect("popularity.json");
    let distinct: std::collections::HashSet<_> = file.codes.iter().collect();
    assert_eq!(distinct.len(), file.codes.len(), "a code is ranked once");
    let lib = shipped();
    let all = || builtin_catalog().iter().chain(lib.songs());
    let known = all().filter(|s| lib.place(s).is_some()).count();
    assert!(known * 10 >= all().count() * 8, "only {known} songs ranked");
}

#[test]
fn test_shipped_top_hits_are_full_and_no_artist_fills_them() {
    let lib = shipped();
    let hits = top_hits(Picks::default().shelf(builtin_catalog(), lib, &Shelf::Hits));
    assert_eq!(hits.len(), MAX_HITS);
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    for (i, song) in hits.iter().enumerate() {
        println!("{:>3} {} {} - {} ({})", i + 1, song.code, song.title, song.artist, song.channel);
        *per_artist.entry(lead_artist(&song.artist)).or_default() += 1;
    }
    assert!(per_artist.values().all(|n| *n <= MAX_PER_ARTIST));
}

#[test]
fn test_top_hits_limit_an_artist_and_drop_a_second_upload() {
    let rows = [(1, "a", "LOSO"), (2, "b", "LOSO feat. X"), (3, "c", "Loso"), (4, "d", "LOSO"), (5, "e", "Palmy"), (6, "E", "PALMY")];
    let lib = small(&rows, &[1, 2, 3, 4, 5, 6]);
    assert_eq!(codes(&top_hits(lib.songs().iter().collect())), ["1", "2", "3", "5"]);
}

#[test]
fn test_rising_shelf_needs_two_weeks_and_keeps_its_own_order() {
    let lib = small(&[(1, "a", "x"), (2, "b", "y"), (3, "c", "z")], &[1, 2, 3]);
    assert!(!lib.has_rising(), "a file without the list");
    let book = Songbook::new(lib.songs().to_vec()).with_popularity(Some(r#"{"as_of":"2027-01-07","codes":[1,2,3],"rising":[3,1]}"#));
    let lib = Library::new(Box::leak(Box::new(book)));
    assert!(lib.has_rising());
    assert_eq!(codes(&Picks::default().shelf(&[], lib, &Shelf::Rising)), ["3", "1"]);
}

#[test]
fn test_lead_artist() {
    let same = lead_artist("เสก โลโซ");
    assert_eq!(lead_artist("เสก โลโซ, เบิร์ด ธงไชย"), same);
    assert_eq!(lead_artist("เสก โลโซ Feat.ตั๊กแตน"), same);
    assert_eq!(lead_artist("Max"), "max", "an x inside a name is no guest");
}

#[test]
fn test_genres_and_unknown_views() {
    let lib = small(&[(1, "a", "x"), (2, "b", "y"), (3, "c", "z")], &[3]);
    assert_eq!(codes(&by_popularity(lib.songs().iter().collect(), lib)), ["3", "1", "2"], "unknown views keep their order, last");
    assert_eq!(codes(&Picks::default().shelf(&[], lib, &Shelf::Hits)), ["3"]);
    assert_eq!(codes(&Picks::default().shelf(&[], lib, &Shelf::All)), ["1", "2", "3"], "All keeps file order");
}

#[test]
fn test_search_puts_the_more_viewed_song_first_among_equal_matches_only() {
    let lib = small(&[(11, "รักเธอ", "x"), (12, "รักเขา", "y"), (13, "รัก", "z"), (14, "คนรัก", "w")], &[14, 12, 11, 13]);
    assert_eq!(codes(&search(lib.songs(), lib, "รัก").songs), ["13", "12", "11", "14"], "a better match beats views");
    assert_eq!(codes(&search(lib.songs(), lib, "1").songs), ["11", "12", "13", "14"], "a code typed so far keeps code order");
    // Songs the user added by URL stay first among equals
    let mut own = lib.songs()[0].clone();
    (own.id, own.code) = ("custom_abc".into(), "90001".into());
    assert_eq!(codes(&search(std::iter::once(&own).chain(lib.songs()), lib, "รักเ").songs), ["90001", "12", "11"]);
}

#[test]
fn test_unreadable_ranking_ranks_nothing() {
    let book = Songbook::new(builtin_catalog().to_vec()).with_popularity(Some("not json"));
    let lib = Library::new(Box::leak(Box::new(book)));
    assert!(lib.songs().iter().all(|s| lib.place(s).is_none()));
}
