use std::collections::HashMap;

use super::hits::by_popularity;
use super::types::{Picks, Shelf, SungCount};
use crate::library::Library;
use crate::types::Song;

/// Recently sung songs kept (older ones drop off).
pub const MAX_RECENT: usize = 20;
/// A song counts as sung after this long on stage (a quick skip does not).
pub const MIN_SUNG_SECS: f64 = 30.0;

/// Songs whose times sung are kept.
pub const MAX_COUNTED: usize = 500;

impl Picks {
    pub fn is_favourite(&self, song_id: &str) -> bool {
        self.favourites.iter().any(|id| id == song_id)
    }

    pub fn toggle_favourite(&mut self, song_id: &str) {
        match self.favourites.iter().position(|id| id == song_id) {
            Some(i) => {
                self.favourites.remove(i);
            }
            None => self.favourites.push(song_id.to_string()),
        }
    }

    /// Note a song left the stage after `secs`; only real takes (≥ [`MIN_SUNG_SECS`]) count.
    pub fn record_sung(&mut self, song_id: &str, secs: f64) {
        if secs < MIN_SUNG_SECS {
            return;
        }
        self.recent.retain(|id| id != song_id);
        self.recent.insert(0, song_id.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// Count a song that was sung for at least half its length (people skip a long outro); a cut-off song or a part of
    /// a medley is not one more time.
    pub fn count_sung(&mut self, song: &Song, secs: f64) {
        if secs < MIN_SUNG_SECS.max(f64::from(song.duration_secs) / 2.0) {
            return;
        }
        let times = match self.sung.iter().position(|s| s.song_id == song.id) {
            Some(i) => self.sung.remove(i).times.saturating_add(1),
            None => 1,
        };
        // Full: the song sung fewest times goes, the longest ago of those
        if self.sung.len() >= MAX_COUNTED {
            if let Some(i) = (0..self.sung.len()).rev().min_by_key(|&i| self.sung[i].times) {
                self.sung.remove(i);
            }
        }
        self.sung.insert(0, SungCount { song_id: song.id.clone(), times });
    }

    /// Times `song_id` was sung on this device.
    pub fn times_sung(&self, song_id: &str) -> u32 {
        self.sung.iter().find(|s| s.song_id == song_id).map_or(0, |s| s.times)
    }

    /// Most often first; equal counts: the one sung last first.
    fn most_sung<'a>(&self, songs: impl Iterator<Item = &'a Song>) -> Vec<&'a Song> {
        let mut order: Vec<&SungCount> = self.sung.iter().collect();
        order.sort_by_key(|s| std::cmp::Reverse(s.times));
        let places: HashMap<&str, usize> = order.iter().enumerate().map(|(i, s)| (s.song_id.as_str(), i)).collect();
        let mut found: Vec<(usize, &Song)> = songs.filter_map(|s| Some((*places.get(s.id.as_str())?, s))).collect();
        found.sort_by_key(|(place, _)| *place);
        found.into_iter().map(|(_, s)| s).collect()
    }

    /// Songs on a shelf: catalog then library order, except Recent (newest first), MostSung and the genres and Hits (most
    /// viewed first; `top_hits` then cuts Hits down, after the label filter).
    /// Unknown ids (e.g. a library song before the library has loaded) are skipped.
    pub fn shelf<'a>(&self, catalog: &'a [Song], library: Library, shelf: &Shelf) -> Vec<&'a Song> {
        let songs = catalog.iter().chain(library.songs());
        match shelf {
            Shelf::All => songs.collect(),
            Shelf::Hits => by_popularity(songs.filter(|s| library.place(s).is_some()).collect(), library),
            Shelf::Rising => {
                let mut found: Vec<(usize, &Song)> = songs.filter_map(|s| Some((library.rising_place(s)?, s))).collect();
                found.sort_by_key(|(place, _)| *place);
                found.into_iter().map(|(_, s)| s).collect()
            }
            Shelf::Category(name) => by_popularity(songs.filter(|s| s.category == *name).collect(), library),
            Shelf::Duets => songs.filter(|s| crate::catalog::is_duet(s)).collect(),
            Shelf::MostSung => self.most_sung(songs),
            Shelf::Favourites => songs.filter(|s| self.is_favourite(&s.id)).collect(),
            Shelf::Recent => self.recent.iter().filter_map(|id| songs.clone().find(|s| &s.id == id)).collect(),
        }
    }
}
