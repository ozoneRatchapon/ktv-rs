//! The pause between songs: time to hand over the mic, while the next singer's name shows.

use serde::{Deserialize, Serialize};

/// How long the booth waits before the next queued song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SongBreak {
    Off,
    Short,
    #[default]
    Medium,
    Long,
}

impl SongBreak {
    pub const fn secs(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Short => 5,
            Self::Medium => 8,
            Self::Long => 10,
        }
    }

    /// Queue tab button: Off → 5 s → 8 s → 10 s → Off.
    pub const fn next(self) -> Self {
        match self {
            Self::Off => Self::Short,
            Self::Short => Self::Medium,
            Self::Medium => Self::Long,
            Self::Long => Self::Off,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Off => "Break: Off".to_string(),
            on => format!("Break: {} s", on.secs()),
        }
    }
}

/// A break going on after the song with this queue id. It is over as soon as another song is on stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rest {
    pub after: u64,
    /// The countdown waits (someone is still looking for the mic).
    pub held: bool,
}

/// Milliseconds left after `elapsed` more; a held countdown stands still.
pub fn count_down(left_ms: f64, elapsed_ms: f64, held: bool) -> f64 {
    match held {
        true => left_ms,
        false => (left_ms - elapsed_ms.max(0.0)).max(0.0),
    }
}
