use serde::Deserialize;

use std::collections::HashMap;

use crate::search::search_key;
use crate::types::Song;

/// `assets/library.json`, written by the harvester (`tools/ktv-tools`, `--bin harvest_library`): every official karaoke upload of each label.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LibraryFile {
    pub channels: Vec<LibraryChannel>,
}

/// One label's channel; its songs share the channel name and intro skip.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LibraryChannel {
    pub name: String,
    pub intro_skip_secs: u32,
    /// Every song's genre, for a label that keeps to one (Smallroom: Indie).
    #[serde(default)]
    pub genre: Option<String>,
    /// Per-song genre by karaoke video id, from the label channel its official video is on (tools/ktv-tools, --bin match_mv).
    #[serde(default)]
    pub genres: std::collections::HashMap<String, String>,
    /// A fan or MIDI karaoke channel, not the label's: shown as "Unofficial", only for songs no label has.
    #[serde(default)]
    pub unofficial: bool,
    /// The labels' own MVs of songs with no karaoke upload yet (`assets/mv_songs.json`, plan 009): original voice,
    /// mostly without lyrics.
    #[serde(default)]
    pub mv: bool,
    pub songs: Vec<LibraryRow>,
}

/// A song as a compact JSON array: `[youtube_id, code, duration_secs, title, artist, alias]` (alias may be "").
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LibraryRow(pub String, pub u32, pub u32, pub String, pub String, pub String);

/// `assets/popularity.json` (`tools/ktv-tools`, `--bin popularity`): keypad codes, most viewed karaoke video first.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PopularityFile {
    pub as_of: String,
    pub codes: Vec<u32>,
    /// Codes whose views grew most lately, fastest first; none until two weekly runs.
    #[serde(default)]
    pub rising: Vec<u32>,
}

/// Library songs with their search keys, worked out once: normalising 8000 titles per keystroke took ~20 ms.
#[derive(Debug)]
pub struct Songbook {
    songs: Vec<Song>,
    keys: Vec<String>,
    /// Keypad code -> place by views, 0 = most viewed (`assets/popularity.json`)
    places: HashMap<String, usize>,
    /// Keypad code -> place among the rising songs.
    rising: HashMap<String, usize>,
}

impl Songbook {
    pub fn new(songs: Vec<Song>) -> Self {
        let keys = songs.iter().map(search_key).collect();
        Self { songs, keys, places: HashMap::new(), rising: HashMap::new() }
    }

    /// With the songs' places by views; an unreadable file ranks nothing.
    pub fn with_popularity(mut self, json: Option<&str>) -> Self {
        let file: Option<PopularityFile> = json.and_then(|text| serde_json::from_str(text).ok());
        let places = |codes: Vec<u32>| codes.into_iter().enumerate().map(|(place, code)| (code.to_string(), place)).collect();
        if let Some(file) = file {
            (self.places, self.rising) = (places(file.codes), places(file.rising));
        }
        self
    }
}

/// The loaded library (or none yet), compared by identity: it is set once, so props holding it never diff 8000 songs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Library(Option<&'static Songbook>);

impl Library {
    pub fn new(book: &'static Songbook) -> Self {
        Self(Some(book))
    }

    pub fn songs(self) -> &'static [Song] {
        self.0.map_or(&[], |book| book.songs.as_slice())
    }

    /// The song's place by views (0 = most viewed), curated songs too; `None` when unknown.
    pub fn place(self, song: &Song) -> Option<usize> {
        self.0?.places.get(&song.code).copied()
    }

    /// The song's place among the ones whose views grow fastest.
    pub fn rising_place(self, song: &Song) -> Option<usize> {
        self.0?.rising.get(&song.code).copied()
    }

    /// Rising songs are known (two weekly view counts were taken).
    pub fn has_rising(self) -> bool {
        self.0.is_some_and(|book| !book.rising.is_empty())
    }

    /// The precomputed [`search_key`] when `song` is one of this library's own entries (not a copy).
    /// O(1): the entry's index follows from its address in the library's slice.
    pub fn search_key(self, song: &Song) -> Option<&'static str> {
        let book = self.0?;
        let (start, song) = (book.songs.as_ptr() as usize, song as *const Song as usize);
        let index = song.checked_sub(start)? / std::mem::size_of::<Song>();
        (index < book.songs.len() && start + index * std::mem::size_of::<Song>() == song).then(|| book.keys[index].as_str())
    }
}

impl PartialEq for Library {
    fn eq(&self, other: &Self) -> bool {
        match (self.0, other.0) {
            (Some(a), Some(b)) => std::ptr::eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        }
    }
}
