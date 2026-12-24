use serde::Deserialize;

/// Result of an oEmbed lookup: 200 = public + embeddable, 401 = embedding disabled,
/// 400/403/404 = removed or private.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkStatus {
    Ok,
    Dead(u16),
    /// Network trouble, not link rot
    Unreachable,
}

impl LinkStatus {
    pub fn from_http(code: u16) -> Self {
        match code {
            200 => Self::Ok,
            other => Self::Dead(other),
        }
    }

    pub fn reason(code: u16) -> &'static str {
        match code {
            401 => "embedding disabled",
            400 => "removed or invalid",
            403 => "private",
            404 => "removed",
            _ => "",
        }
    }
}

/// Which file a video comes from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Karaoke,
    Guide,
    Library,
    Mv,
}

impl LinkKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Karaoke => "karaoke",
            Self::Guide => "guide",
            Self::Library => "library",
            Self::Mv => "mv",
        }
    }
}

/// One video the app can play, with the song it belongs to
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub code: String,
    pub title: String,
    pub artist: String,
    pub kind: LinkKind,
    pub video_id: String,
}

#[derive(Debug, Deserialize)]
pub struct CatalogGuide {
    pub video_id: String,
}

/// The fields of a `catalog.json` entry the link check needs
#[derive(Debug, Deserialize)]
pub struct CatalogSong {
    pub code: String,
    pub title: String,
    pub artist: String,
    pub youtube_id: String,
    #[serde(default)]
    pub guide: Option<CatalogGuide>,
}

/// `[video id, code, secs, title, artist, alias]`, one row of `library.json`
#[derive(Debug, Deserialize)]
pub struct LibraryRow(
    pub String,
    pub u32,
    pub u32,
    pub String,
    pub String,
    pub String,
);

#[derive(Debug, Deserialize)]
pub struct LibraryChannel {
    pub songs: Vec<LibraryRow>,
}

#[derive(Debug, Deserialize)]
pub struct Library {
    pub channels: Vec<LibraryChannel>,
}

#[derive(Debug, Deserialize)]
pub struct MvGuide {
    pub video_id: String,
}
