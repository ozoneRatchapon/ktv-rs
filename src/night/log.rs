use serde::{Deserialize, Serialize};

use crate::booth::Requester;
use crate::picks::MIN_SUNG_SECS;
use crate::types::QueueItem;

/// A song this long after the one before starts a new night.
pub const NIGHT_GAP_MS: f64 = 6.0 * 60.0 * 60.0 * 1000.0;
/// Songs kept (far more than a night holds).
pub const MAX_SONGS: usize = 300;
/// A take's score arrives within this long of its song leaving the stage.
const SAME_TAKE_MS: f64 = 5000.0;

/// A song someone sang, or a whole medley.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SungSong {
    /// When it left the stage (ms since the epoch).
    pub at_ms: f64,
    /// Its place in the queue: the same for every part of one medley.
    pub entry: u64,
    pub song_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub singer: Option<String>,
    #[serde(default)]
    pub medley: bool,
    /// Cheers from phones.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cheers: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The songs of the latest night, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NightLog {
    #[serde(default)]
    pub songs: Vec<SungSong>,
}

/// Auto-DJ played it and nobody took the mic: not a song someone sang.
pub fn is_unattended(item: &QueueItem) -> bool {
    item.requester == Requester::AutoDj.label() && item.singer.is_none()
}

impl NightLog {
    /// Note that `item` left the stage after `secs`. A song cut off early is left out, and so is one Auto-DJ played to
    /// an empty mic; a medley counts once.
    pub fn record(&mut self, item: &QueueItem, secs: f64, now_ms: f64) {
        let medley = item.part.is_some();
        if is_unattended(item) || (!medley && secs < MIN_SUNG_SECS) {
            return;
        }
        if self.songs.last().is_some_and(|s| now_ms - s.at_ms > NIGHT_GAP_MS) {
            self.songs.clear();
        }
        let entry = item.entry_id();
        match self.songs.last_mut() {
            Some(last) if medley && last.medley && last.entry == entry => {
                last.at_ms = now_ms;
                last.singer = item.singer.clone();
            }
            _ => self.songs.push(SungSong {
                at_ms: now_ms,
                entry,
                song_id: item.song.id.clone(),
                title: item.entry_title().to_string(),
                singer: item.singer.clone(),
                medley,
                cheers: 0,
            }),
        }
        let extra = self.songs.len().saturating_sub(MAX_SONGS);
        self.songs.drain(..extra);
    }

    /// All the cheers `entry` got, once it has left the stage (some come after its last note).
    pub fn cheered(&mut self, entry: u64, cheers: u32) {
        if let Some(song) = self.songs.last_mut().filter(|s| s.entry == entry) {
            song.cheers = cheers;
        }
    }

    /// A name typed on the result card of the take that ended at `sung_at_ms` goes on its song too.
    pub fn name(&mut self, song_id: &str, sung_at_ms: f64, name: Option<&str>) {
        let same = |s: &&mut SungSong| !s.medley && s.song_id == song_id && (s.at_ms - sung_at_ms).abs() < SAME_TAKE_MS;
        if let Some(song) = self.songs.iter_mut().rev().find(same) {
            song.singer = name.map(str::to_string);
        }
    }
}
