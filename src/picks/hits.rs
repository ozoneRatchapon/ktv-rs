//! "Top hits": the karaoke videos people play most, without one artist filling the list.

use std::collections::{HashMap, HashSet};

use crate::library::Library;
use crate::search::normalize;
use crate::types::Song;

/// Songs on the Top hits shelf.
pub const MAX_HITS: usize = 100;
/// Songs of one artist on it.
pub const MAX_PER_ARTIST: usize = 3;

/// Most viewed first; songs with no known views keep their order at the end.
pub fn by_popularity(mut songs: Vec<&Song>, library: Library) -> Vec<&Song> {
    songs.sort_by_cached_key(|s| library.place(s).unwrap_or(usize::MAX));
    songs
}

/// The first artist named, without guests ("A x B", "A feat. B", "A, B"), normalised for comparing.
pub fn lead_artist(artist: &str) -> String {
    let lower = artist.to_lowercase().replace("feat.", " feat. ").replace("ft.", " ft. ");
    let end = [" x ", " feat. ", " feat ", " ft. ", " ft ", " & ", " และ ", ","]
        .iter()
        .filter_map(|mark| lower.find(mark))
        .min()
        .unwrap_or(lower.len());
    normalize(&lower[..end])
}

/// The first [`MAX_HITS`] of `songs` (already most viewed first): at most [`MAX_PER_ARTIST`] per artist, and a song
/// that is there twice (two uploads) once.
pub fn top_hits(songs: Vec<&Song>) -> Vec<&Song> {
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let fits = |song: &&Song| {
        let artist = lead_artist(&song.artist);
        if per_artist.get(&artist).is_some_and(|n| *n >= MAX_PER_ARTIST) || !seen.insert((normalize(&song.title), artist.clone())) {
            return false;
        }
        *per_artist.entry(artist).or_default() += 1;
        true
    };
    songs.into_iter().filter(fits).take(MAX_HITS).collect()
}
