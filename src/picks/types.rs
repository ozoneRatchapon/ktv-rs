use serde::{Deserialize, Serialize};

/// Song ids the singer starred, and the ones they sang lately (newest first).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Picks {
    #[serde(default)]
    pub favourites: Vec<String>,
    #[serde(default)]
    pub recent: Vec<String>,
}

/// Which songs the songbook lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shelf {
    All,
    /// Most viewed first, a few songs per artist (see `top_hits`).
    Hits,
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
            Self::Favourites => "★ Favourites",
            Self::Recent => "Recently sung",
            Self::Duets => "Duets",
            Self::Category(name) => name,
        }
    }
}
