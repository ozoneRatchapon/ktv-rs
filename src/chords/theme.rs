//! What a song is about (plan 010 C3b): one word per song, set on its chord sheet, so a medley can tell a story.

use serde::Deserialize;

/// The names public/chords.js and worker/chords.js use, in lower case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Falling for someone, flirting.
    Crush,
    /// Happy or promised love.
    Love,
    /// Missing someone, waiting.
    Longing,
    /// Loving someone who does not love back.
    Unrequited,
    /// Breaking up, regret, betrayal.
    Heartbreak,
    /// Encouragement, moving on.
    Comfort,
    /// A party song, not mainly about love.
    Fun,
}

/// How the subject changes over a join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeStep {
    Same,
    /// The next song could be the next part of the same story.
    Follows,
    Apart,
    /// One of the songs has no theme yet.
    Unknown,
}

impl Theme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Crush => "falling in love",
            Self::Love => "in love",
            Self::Longing => "missing someone",
            Self::Unrequited => "one-sided love",
            Self::Heartbreak => "heartbreak",
            Self::Comfort => "comfort",
            Self::Fun => "fun",
        }
    }

    pub fn step(self, next: Self) -> ThemeStep {
        use Theme::*;
        match (self, next) {
            (a, b) if a == b => ThemeStep::Same,
            (Crush, Love | Unrequited | Fun)
            | (Love, Longing | Heartbreak | Fun)
            | (Longing, Love | Heartbreak)
            | (Unrequited, Longing | Heartbreak | Comfort)
            | (Heartbreak, Longing | Comfort)
            | (Comfort, Crush | Love | Fun)
            | (Fun, Crush) => ThemeStep::Follows,
            _ => ThemeStep::Apart,
        }
    }
}

/// [`Theme::step`] when both are known.
pub fn theme_step(from: Option<Theme>, to: Option<Theme>) -> ThemeStep {
    match (from, to) {
        (Some(from), Some(to)) => from.step(to),
        _ => ThemeStep::Unknown,
    }
}
