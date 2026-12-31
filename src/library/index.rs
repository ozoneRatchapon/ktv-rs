//! The song index behind the phone request page's search (`/songs.txt`, built by `examples/songs_index.rs`).

use std::collections::HashSet;
use std::fmt::Write;

use crate::types::Song;

/// One line per song: `code \t title \t artist \t aliases` (aliases space-joined). Tabs and line breaks inside a
/// field become spaces. A song with only an MV (no karaoke yet) has a fifth field, `mv`; one on
/// the Top hits shelf (`hits`) has `hit` there, and those come in the order given. Parsed by `parse_songs` in `public/song_search.js`.
pub fn song_index<'a>(songs: impl IntoIterator<Item = &'a Song>, hits: &[&Song]) -> String {
    let clean = |text: &str| text.replace(['\t', '\n', '\r'], " ");
    let hits: HashSet<&str> = hits.iter().map(|s| s.code.as_str()).collect();
    let mut out = String::new();
    for song in songs {
        let (title, artist, aliases) = (clean(&song.title), clean(&song.artist), clean(&song.aliases.join(" ")));
        let kind = match () {
            _ if super::is_mv_only(&song.channel) => "\tmv",
            _ if hits.contains(song.code.as_str()) => "\thit",
            _ => "",
        };
        let _ = writeln!(out, "{}\t{title}\t{artist}\t{aliases}{kind}", song.code);
    }
    out
}
