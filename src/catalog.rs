use std::sync::LazyLock;

use crate::library::Library;
use crate::types::Song;

/// Song data lives in `assets/catalog.json` (edited by hand; guide timings come from the in-app
/// Guide Timing Tools' "Copy JSON").
/// Embedded at compile time: no startup fetch, and `cargo test` rejects a malformed file.
/// Guide timing is lined up by ear, not guessed: MV time = offset_secs + rate * karaoke time.
pub const CATALOG_JSON: &str = include_str!("../assets/catalog.json");

static CATALOG: LazyLock<Vec<Song>> =
    LazyLock::new(|| serde_json::from_str(CATALOG_JSON).expect("assets/catalog.json must match Vec<Song>"));

pub fn builtin_catalog() -> &'static [Song] {
    &CATALOG
}

pub fn get_initial_catalog() -> Vec<Song> {
    CATALOG.to_vec()
}

/// First song in the booth's catalog (curated + Add URL), then the full library, that `matches`.
pub fn find_song(catalog: &[Song], library: Library, matches: impl Fn(&Song) -> bool) -> Option<&Song> {
    catalog.iter().chain(library.songs()).find(|s| matches(s))
}

/// Digits in a keypad song code (catalog, library and custom songs alike).
pub const CODE_LEN: usize = 5;

/// The search text as a keypad code, if that is all it is (surrounding spaces allowed): what Enter queues.
pub fn keypad_code(query: &str) -> Option<&str> {
    let code = query.trim();
    (code.len() == CODE_LEN && code.bytes().all(|b| b.is_ascii_digit())).then_some(code)
}

/// Songs added by URL have ids `custom_<youtube id>`.
pub const CUSTOM_ID_PREFIX: &str = "custom_";

pub fn custom_song_id(youtube_id: &str) -> String {
    format!("{CUSTOM_ID_PREFIX}{youtube_id}")
}

/// The curated or library song for this video, if any (songs added by URL do not count),
/// so Add URL can queue the known song instead of making a custom copy of it.
pub fn songbook_video<'a>(catalog: &'a [Song], library: Library, youtube_id: &str) -> Option<&'a Song> {
    find_song(catalog, library, |s| s.youtube_id == youtube_id && !s.id.starts_with(CUSTOM_ID_PREFIX))
}

/// Genre names used by `category` in `assets/catalog.json`.
pub const CATEGORIES: [&str; 6] = ["Rock", "Pop", "Indie", "Modern", "Luk Thung", "Classic 90s"];

/// Keypad codes reserved for songs added by URL; built-in songs stay below this range.
pub const CUSTOM_CODES: std::ops::RangeInclusive<u32> = 90001..=99999;

/// Lowest reserved code not taken by any song in `catalog` (`None` once all 9999 are used).
pub fn next_custom_code(catalog: &[Song]) -> Option<String> {
    let taken: std::collections::HashSet<&str> = catalog.iter().map(|s| s.code.as_str()).collect();
    CUSTOM_CODES.map(|c| c.to_string()).find(|c| !taken.contains(c.as_str()))
}

/// Every code in `CUSTOM_CODES` is taken, so a new custom song cannot get a keypad code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomCodesExhausted;

impl std::fmt::Display for CustomCodesExhausted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (first, last) = (CUSTOM_CODES.start(), CUSTOM_CODES.end());
        write!(f, "all custom song codes ({first}-{last}) are in use")
    }
}

impl std::error::Error for CustomCodesExhausted {}

/// Add a custom song, or refresh it if the same video was added before (it keeps its code).
/// Returns the stored song; fails only for a new video once the reserved code range is exhausted.
pub fn upsert_custom(catalog: &mut Vec<Song>, mut song: Song) -> Result<Song, CustomCodesExhausted> {
    match catalog.iter_mut().find(|s| s.id == song.id) {
        Some(existing) => {
            song.code = existing.code.clone();
            *existing = song.clone();
        }
        None => {
            song.code = next_custom_code(catalog).ok_or(CustomCodesExhausted)?;
            catalog.push(song.clone());
        }
    }
    Ok(song)
}

/// YouTube search for a song missing from the songbook (`<query> karaoke`), so a guest can find one and Add URL it.
pub fn youtube_search_url(query: &str) -> String {
    let wanted = format!("{} karaoke", query.trim());
    let encoded: String = wanted
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("https://www.youtube.com/results?search_query={encoded}")
}

/// A song for two voices: the artist names a guest or a pair ("A x B", "A ft. B", "A feat. B", "A & B", "A และ B"),
/// or the title says duet. Read from the label's own titles, so a duet credited to one name is missed.
pub fn is_duet(song: &Song) -> bool {
    let artist = format!(" {} ", song.artist.to_lowercase());
    let title = song.title.to_lowercase();
    [" x ", " ft. ", " ft ", " feat. ", " feat ", " & ", " และ ", " with "].iter().any(|mark| artist.contains(mark))
        || title.contains("duet")
}

/// Every label (YouTube channel) in the songbook, most songs first.
pub fn channels<'a>(songs: impl IntoIterator<Item = &'a Song>) -> Vec<String> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for song in songs {
        *counts.entry(song.channel.as_str()).or_default() += 1;
    }
    let mut names: Vec<(&str, usize)> = counts.into_iter().filter(|(name, _)| !name.is_empty()).collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    names.into_iter().map(|(name, _)| name.to_string()).collect()
}
