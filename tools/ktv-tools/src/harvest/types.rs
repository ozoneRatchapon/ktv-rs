use serde_json::Value;

/// A parsed upload title
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parsed {
    pub title: String,
    pub artist: String,
    pub alias: String,
}

/// One label channel (or set of picked videos) and how to read its titles
#[derive(Clone, Copy)]
pub struct Channel {
    pub name: &'static str,
    /// Uploads page or playlist; `None` = only the pinned `videos`
    pub url: Option<&'static str>,
    /// Single videos picked by the owner (pinned ids: never retired because a search stopped returning them)
    pub videos: &'static [&'static str],
    pub codes: (u32, u32),
    pub intro_skip_secs: u32,
    pub parse: fn(&str) -> Option<Parsed>,
    pub genre: Option<&'static str>,
    pub unofficial: bool,
}

/// What a listing says about one video
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub vid: String,
    pub secs: u32,
    pub title: String,
    /// `None`: hidden by the channel, or an old listing file
    pub views: Option<u64>,
}

/// A song on its way into the library (`code` set by `assign_codes`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub vid: String,
    pub code: Option<u32>,
    pub secs: u32,
    pub title: String,
    pub artist: String,
    pub alias: String,
}

/// A library row: `[video id, code, seconds, title, artist, alias]`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub vid: String,
    pub code: u32,
    pub secs: u32,
    pub title: String,
    pub artist: String,
    pub alias: String,
}

impl Row {
    pub fn from_json(value: &Value) -> Option<Self> {
        let cell = |i: usize| value.get(i);
        let text = |i: usize| cell(i).and_then(Value::as_str).map(str::to_owned);
        let number = |i: usize| {
            cell(i)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        Some(Self {
            vid: text(0)?,
            code: number(1)?,
            secs: number(2)?,
            title: text(3)?,
            artist: text(4)?,
            alias: text(5)?,
        })
    }
}

/// One channel of assets/library.json
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryChannel {
    pub name: String,
    pub intro_skip_secs: u64,
    pub genre: Option<String>,
    pub unofficial: bool,
    /// Official MVs of songs with no karaoke yet (assets/mv_songs.json only)
    pub mv: bool,
    /// Per-song genres from `match_mv`: (video id, genre value)
    pub genres: Vec<(String, Value)>,
    pub songs: Vec<Row>,
}

/// A curated catalog song (assets/catalog.json): only what the harvester compares against
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Curated {
    /// Keypad code (`None` if the file has none)
    pub code: Option<u32>,
    pub youtube_id: String,
    pub title: String,
    pub artist: String,
}
