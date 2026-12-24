use std::sync::OnceLock;

use super::mv::timed_guide;
use super::types::{Library, LibraryFile, LibraryRow, Songbook};
use crate::types::Song;

/// Library song ids: `yt_<youtube id>`, stable across re-harvests (favourites and recents keep working).
pub const ID_PREFIX: &str = "yt_";

static LIBRARY: OnceLock<Songbook> = OnceLock::new();
/// Channels the library marks unofficial (filled by [`parse`]).
static UNOFFICIAL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The song's channel is a fan or MIDI karaoke channel, not a label's (`"unofficial": true` in the library).
pub fn is_unofficial(channel: &str) -> bool {
    UNOFFICIAL.lock().is_ok_and(|names| names.iter().any(|n| n == channel))
}

/// Every unofficial channel in the library.
pub fn unofficial_channels() -> Vec<String> {
    UNOFFICIAL.lock().map(|names| names.clone()).unwrap_or_default()
}

/// Songs from `assets/library.json`, in file order (channel, then code).
pub fn parse(json: &str) -> Result<Vec<Song>, serde_json::Error> {
    let file: LibraryFile = serde_json::from_str(json)?;
    if let Ok(mut names) = UNOFFICIAL.lock() {
        for channel in file.channels.iter().filter(|c| c.unofficial) {
            if !names.contains(&channel.name) {
                names.push(channel.name.clone());
            }
        }
    }
    let songs = file.channels.into_iter().flat_map(|channel| {
        let (name, intro_skip_secs, genre, genres) = (channel.name, channel.intro_skip_secs, channel.genre, channel.genres);
        channel.songs.into_iter().map(move |LibraryRow(youtube_id, code, duration_secs, title, artist, alias)| Song {
            // Genre where the label tells it; otherwise none (the genre chips skip the song)
            category: genres.get(&youtube_id).or(genre.as_ref()).cloned().unwrap_or_default(),
            id: format!("{ID_PREFIX}{youtube_id}"),
            guide: timed_guide(&youtube_id),
            code: code.to_string(),
            title,
            artist,
            aliases: if alias.is_empty() { Vec::new() } else { vec![alias] },
            youtube_id,
            duration_secs,
            // A short song must still start before its end
            intro_skip_secs: intro_skip_secs.min(duration_secs / 4),
            channel: name.clone(),
            is_favorite: false,
        })
    });
    Ok(songs.collect())
}

/// Parse and keep the library for the rest of the page's life; a second call is ignored.
pub fn install(json: &str) -> Result<Library, serde_json::Error> {
    let book = Songbook::new(parse(json)?);
    Ok(Library::new(LIBRARY.get_or_init(|| book)))
}

/// The library once installed, else empty.
pub fn loaded() -> Library {
    LIBRARY.get().map_or_else(Library::default, Library::new)
}
