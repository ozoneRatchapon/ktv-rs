use std::collections::HashSet;
use std::sync::OnceLock;

use super::mv::timed_guide;
use super::types::{Library, LibraryChannel, LibraryFile, LibraryRow, Songbook};
use crate::search::normalize;
use crate::types::Song;

/// Library song ids: `yt_<youtube id>`, stable across re-harvests (favourites and recents keep working).
pub const ID_PREFIX: &str = "yt_";

static LIBRARY: OnceLock<Songbook> = OnceLock::new();
/// Channels the library marks unofficial (filled by [`parse`]).
static UNOFFICIAL: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// Channels whose videos are MVs, not karaoke (filled the same way).
static MV_ONLY: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The song has only its official MV: no karaoke upload yet (`"mv": true`).
pub fn is_mv_only(channel: &str) -> bool {
    MV_ONLY.lock().is_ok_and(|names| names.iter().any(|n| n == channel))
}

/// What joins the library when it loads: each part may be missing or unreadable, the library alone still loads.
#[derive(Default)]
pub struct Additions<'a> {
    /// `extras.json`: songs the owner approved from requests (plan 006 D4)
    pub approved: Option<&'a str>,
    /// `mv_songs.json`: songs with only an official MV (plan 009)
    pub mv_songs: Option<&'a str>,
    /// `popularity.json`: which songs are viewed most
    pub popularity: Option<&'a str>,
    /// Karaoke video ids the owner took off every screen (`hidden.json`)
    pub hidden: HashSet<String>,
}

fn mark(list: &std::sync::Mutex<Vec<String>>, file: &LibraryFile, marked: fn(&LibraryChannel) -> bool) {
    if let Ok(mut names) = list.lock() {
        for channel in file.channels.iter().filter(|c| marked(c)) {
            if !names.contains(&channel.name) {
                names.push(channel.name.clone());
            }
        }
    }
}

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
    Ok(songs_of(serde_json::from_str(json)?))
}

/// The library, then the approved requests, then the MV-only songs, without the hidden ones. A video is kept once, and
/// an MV leaves when a request brought the same song's karaoke.
pub fn parse_with(json: &str, add: &Additions) -> Result<Vec<Song>, serde_json::Error> {
    let mut file: LibraryFile = serde_json::from_str(json)?;
    let read = |text: Option<&str>| -> Vec<LibraryChannel> {
        text.and_then(|text| serde_json::from_str::<LibraryFile>(text).ok()).map(|f| f.channels).unwrap_or_default()
    };
    let approved = read(add.approved);
    let name = |LibraryRow(_, _, _, title, artist, _): &LibraryRow| (normalize(title), normalize(artist));
    let requested: HashSet<(String, String)> = approved.iter().flat_map(|c| c.songs.iter().map(name)).collect();
    let mut seen: HashSet<String> = file.channels.iter().flat_map(|c| c.songs.iter().map(|LibraryRow(id, ..)| id.clone())).collect();
    for mut channel in approved.into_iter().chain(read(add.mv_songs)) {
        let mv = channel.mv;
        channel.songs.retain(|row| seen.insert(row.0.clone()) && !(mv && requested.contains(&name(row))));
        file.channels.push(channel);
    }
    if !add.hidden.is_empty() {
        for channel in &mut file.channels {
            channel.songs.retain(|LibraryRow(id, ..)| !add.hidden.contains(id));
        }
    }
    file.channels.retain(|c| !c.songs.is_empty());
    Ok(songs_of(file))
}

fn songs_of(file: LibraryFile) -> Vec<Song> {
    mark(&UNOFFICIAL, &file, |c| c.unofficial);
    mark(&MV_ONLY, &file, |c| c.mv);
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
    songs.collect()
}

/// Parse and keep the library for the rest of the page's life; a second call is ignored.
pub fn install(json: &str) -> Result<Library, serde_json::Error> {
    install_with(json, &Additions::default())
}

/// [`install`] with what joins it (see [`parse_with`]).
pub fn install_with(json: &str, add: &Additions) -> Result<Library, serde_json::Error> {
    let book = Songbook::new(parse_with(json, add)?).with_popularity(add.popularity);
    Ok(Library::new(LIBRARY.get_or_init(|| book)))
}

/// The library once installed, else empty.
pub fn loaded() -> Library {
    LIBRARY.get().map_or_else(Library::default, Library::new)
}
