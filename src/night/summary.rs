use std::cmp::Reverse;

use super::log::NightLog;
use crate::score::{leaderboard_since, TakeResult};

/// One singer's night.
#[derive(Debug, Clone, PartialEq)]
pub struct SingerRow {
    pub name: String,
    /// Titles in the order they were sung.
    pub songs: Vec<String>,
    /// Best tuning score and the song it was for, when the mic was on.
    pub best: Option<(u8, String)>,
    /// Cheers from phones over all their songs.
    pub cheers: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NightSummary {
    pub started_ms: f64,
    pub ended_ms: f64,
    /// Every song sung, with or without a name.
    pub songs: usize,
    /// Best score first, then who sang the most.
    pub singers: Vec<SingerRow>,
    /// Songs nobody put a name on.
    pub unnamed: usize,
}

impl NightSummary {
    /// `None` until a song has been sung.
    pub fn of(log: &NightLog, scores: &[TakeResult]) -> Option<Self> {
        let (first, last) = (log.songs.first()?, log.songs.last()?);
        let mut singers: Vec<SingerRow> = Vec::new();
        for song in &log.songs {
            let Some(name) = &song.singer else { continue };
            let singer = row(&mut singers, name);
            singer.songs.push(song.title.clone());
            singer.cheers = singer.cheers.saturating_add(song.cheers);
        }
        for leader in leaderboard_since(scores, first.at_ms) {
            let best = leader.best.score().map(|score| (score, leader.best.title.clone()));
            let singer = row(&mut singers, &leader.singer);
            singer.best = best;
            // Named on a duet's result card only: the queue did not know who sang
            if singer.songs.is_empty() {
                singer.songs.push(leader.best.title.clone());
            }
        }
        singers.sort_by_key(|s| Reverse((s.best.as_ref().map(|b| b.0), s.songs.len())));
        Some(Self {
            started_ms: first.at_ms,
            ended_ms: last.at_ms,
            songs: log.songs.len(),
            unnamed: log.songs.iter().filter(|s| s.singer.is_none()).count(),
            singers,
        })
    }

    /// The best score of the night.
    pub fn top_score(&self) -> Option<(&str, u8, &str)> {
        let top = self.singers.first()?;
        top.best.as_ref().map(|(score, title)| (top.name.as_str(), *score, title.as_str()))
    }

    /// Who sang the most songs; `None` when nobody sang more than one, or two singers tie.
    pub fn most_songs(&self) -> Option<(&str, usize)> {
        let most = self.singers.iter().map(|s| s.songs.len()).max().filter(|&n| n > 1)?;
        let mut busiest = self.singers.iter().filter(|s| s.songs.len() == most);
        match (busiest.next(), busiest.next()) {
            (Some(one), None) => Some((&one.name, most)),
            _ => None,
        }
    }

    /// Who got the most cheers; `None` when nobody cheered, or two singers tie.
    pub fn most_cheered(&self) -> Option<(&str, u32)> {
        let most = self.singers.iter().map(|s| s.cheers).max().filter(|&n| n > 0)?;
        let mut loved = self.singers.iter().filter(|s| s.cheers == most);
        match (loved.next(), loved.next()) {
            (Some(one), None) => Some((&one.name, most)),
            _ => None,
        }
    }

    /// "24 songs · 6 singers · 3 h 20 min"
    pub fn headline(&self) -> String {
        let mut parts = vec![count(self.songs, "song")];
        if !self.singers.is_empty() {
            parts.push(count(self.singers.len(), "singer"));
        }
        parts.extend(length_text(self.ended_ms - self.started_ms));
        parts.join(" · ")
    }

    /// "+5 songs with no name"; `None` when every song has one.
    pub fn unnamed_text(&self) -> Option<String> {
        (self.unnamed > 0).then(|| format!("+{} with no name", count(self.unnamed, "song")))
    }

    /// The summary as a message to paste into a chat.
    pub fn text(&self, room: &str, date: &str) -> String {
        let mut lines = vec![format!("🎤 {room} · {date}"), self.headline()];
        if let Some((name, score, title)) = self.top_score() {
            lines.push(format!("🏆 {name}: {score} ({title})"));
        }
        if let Some((name, songs)) = self.most_songs() {
            lines.push(format!("🔥 {name}: {songs} songs"));
        }
        if let Some((name, cheers)) = self.most_cheered() {
            lines.push(format!("👏 {name}: {}", count(cheers as usize, "cheer")));
        }
        lines.push(String::new());
        for singer in &self.singers {
            let songs = singer.songs.join(", ");
            lines.push(format!("{}: {songs}", singer.name));
        }
        lines.extend(self.unnamed_text());
        lines.join("\n").trim_end().to_string()
    }
}

fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        _ => format!("{n} {one}s"),
    }
}

/// The singer's row (names match in any case), added when new.
fn row<'a>(singers: &'a mut Vec<SingerRow>, name: &str) -> &'a mut SingerRow {
    let key = name.to_lowercase();
    let at = singers.iter().position(|s| s.name.to_lowercase() == key).unwrap_or_else(|| {
        singers.push(SingerRow { name: name.to_string(), songs: Vec::new(), best: None, cheers: 0 });
        singers.len() - 1
    });
    &mut singers[at]
}

/// "3 h 20 min"; `None` under a minute.
pub fn length_text(ms: f64) -> Option<String> {
    let minutes = (ms / 60_000.0) as u64;
    match (minutes / 60, minutes % 60) {
        (0, 0) => None,
        (0, m) => Some(format!("{m} min")),
        (h, 0) => Some(format!("{h} h")),
        (h, m) => Some(format!("{h} h {m} min")),
    }
}
