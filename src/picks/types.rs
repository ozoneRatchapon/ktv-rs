use serde::{Deserialize, Serialize};

/// How many times a song was sung on this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SungCount {
    pub song_id: String,
    pub times: u32,
}

/// Song ids the singer starred, and the ones they sang lately (newest first).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Picks {
    #[serde(default)]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub recent: Vec<String>,
    /// Last sung first.
    #[serde(default)]
    pub sung: Vec<SungCount>,
}

/// Which songs the songbook lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shelf {
    All,
    /// Most viewed first, a few songs per artist (see `top_hits`).
    Hits,
    /// Views growing fastest, a few songs per artist (`top_hits` too).
    Rising,
    /// Sung most often on this device.
    MostSung,
    Favourites,
    /// Newest first.
    Recent,
    /// Two voices: a guest artist or a duo (see `catalog::is_duet`).
    Duets,
    Category(&'static str),
}

impl Shelf {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Hits => "🔥 Top hits",
            Self::Rising => "📈 Rising",
            Self::MostSung => "🎤 Sung most here",
            Self::Favourites => "★ Favourites",
            Self::Recent => "Recently sung",
            Self::Duets => "Duets",
            Self::Category(name) => name,
        }
    }
}
