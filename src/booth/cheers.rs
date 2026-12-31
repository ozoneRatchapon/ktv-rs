//! 👏 ❤️ 🔥 from guests' phones for the song on stage.

use serde::Deserialize;

/// What one message from a phone adds (the phone gathers taps; worker/protocol.js caps them).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct CheerCount {
    #[serde(default)]
    pub clap: u8,
    #[serde(default)]
    pub heart: u8,
    #[serde(default)]
    pub fire: u8,
}

/// All cheers for one queue entry (a medley's parts count together).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cheers {
    entry: u64,
    clap: u32,
    heart: u32,
    fire: u32,
}

impl Cheers {
    /// Add to the count of `entry`, which starts from nothing when another song is on stage than last time.
    pub fn add(&mut self, entry: u64, more: CheerCount) {
        if self.entry != entry {
            *self = Self { entry, ..Self::default() };
        }
        self.clap = self.clap.saturating_add(more.clap.into());
        self.heart = self.heart.saturating_add(more.heart.into());
        self.fire = self.fire.saturating_add(more.fire.into());
    }

    /// Each kind and its count for `entry`: zeros when the cheers were for another song.
    pub fn of(&self, entry: u64) -> [(&'static str, u32); 3] {
        let mine = if self.entry == entry { *self } else { Self::default() };
        [("👏", mine.clap), ("❤️", mine.heart), ("🔥", mine.fire)]
    }

    pub fn total(&self, entry: u64) -> u32 {
        self.of(entry).iter().fold(0, |sum, (_, n)| sum.saturating_add(*n))
    }
}
