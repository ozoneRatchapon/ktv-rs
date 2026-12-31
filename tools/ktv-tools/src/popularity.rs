//! How popular each karaoke song is, from the view counts in the label channels' listings (metadata only).
//! `tools/views.tsv` keeps the last few weeks' counts per keypad code (for "rising" later); the app only gets
//! `assets/popularity.json`: the codes, most viewed first, no numbers.
use crate::harvest::channels::CHANNELS;
use crate::harvest::pipeline::{is_karaoke_length_and_kind, song_key};
use crate::harvest::types::{Curated, LibraryChannel, Listed};
use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

/// Weekly counts kept in tools/views.tsv; older ones drop off (git has them)
pub const KEPT_DATES: usize = 5;
/// Fewer fresh counts than this share of the last run's songs is a failed listing
pub const MIN_FRESH_SHARE: f64 = 0.8;

/// tools/views.tsv: a `code` header with the dates, then one line per song; an unknown count is an empty cell
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewHistory {
    pub dates: Vec<String>,
    pub views: BTreeMap<u32, Vec<Option<u64>>>,
}

impl ViewHistory {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        let dates: Vec<String> = lines
            .next()
            .unwrap_or_default()
            .split('\t')
            .skip(1)
            .map(str::to_owned)
            .collect();
        let views = lines
            .map(|line| {
                let mut cells = line.split('\t');
                let code = cells.next().unwrap_or_default();
                let code = code
                    .parse()
                    .map_err(|e| format!("views: bad code {code:?}: {e}"))?;
                let mut counts: Vec<Option<u64>> = cells.map(|c| c.parse().ok()).collect();
                counts.resize(dates.len(), None);
                Ok((code, counts))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self { dates, views })
    }

    pub fn to_tsv(&self) -> String {
        let mut out = format!("code\t{}\n", self.dates.join("\t"));
        for (code, counts) in &self.views {
            let cells: Vec<String> = counts
                .iter()
                .map(|c| c.map_or_else(String::new, |n| n.to_string()))
                .collect();
            out.push_str(&format!("{code}\t{}\n", cells.join("\t")));
        }
        out
    }

    /// Add `date`'s counts (a second run on one date replaces the first), keeping only songs still in the songbook.
    pub fn add(&mut self, date: &str, songs: &[SongViews]) {
        if let Some(at) = self.dates.iter().position(|d| d == date) {
            self.dates.remove(at);
            self.views.values_mut().for_each(|counts| {
                counts.remove(at);
            });
        }
        let known = self.dates.len();
        let mut views: BTreeMap<u32, Vec<Option<u64>>> = songs
            .iter()
            .map(|song| {
                let mut counts = self
                    .views
                    .remove(&song.code)
                    .unwrap_or_else(|| vec![None; known]);
                counts.push(song.views);
                (song.code, counts)
            })
            .collect();
        self.dates.push(date.to_owned());
        let drop = self.dates.len().saturating_sub(KEPT_DATES);
        self.dates.drain(..drop);
        views.values_mut().for_each(|counts| {
            counts.drain(..drop);
        });
        self.views = views;
    }

    /// Codes whose views grew most since the latest run at least [`MIN_RISING_DAYS`] ago: new views against the square
    /// root of the old count, so neither a big song nor one with ten views wins by its size alone. A change within
    /// YouTube's rounding does not count. Empty until there are two such runs.
    pub fn rising(&self) -> Vec<u32> {
        let days: Vec<Option<u64>> = self.dates.iter().map(|d| day_number(d)).collect();
        let Some((last, Some(today))) = days.iter().copied().enumerate().next_back() else {
            return Vec::new();
        };
        let old_enough = |day: &Option<u64>| day.is_some_and(|d| d + MIN_RISING_DAYS <= today);
        let Some(first) = days.iter().rposition(old_enough) else {
            return Vec::new();
        };
        let mut found: Vec<(f64, u32)> = self
            .views
            .iter()
            .filter_map(|(code, counts)| {
                let (before, now) = (counts[first]?, counts[last]?);
                let new = now.checked_sub(before)?;
                (new >= MIN_NEW_VIEWS && new >= 2 * rounding(now))
                    .then(|| (new as f64 / (before as f64 + 1_000.0).sqrt(), *code))
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        found
            .into_iter()
            .take(MAX_RISING)
            .map(|(_, code)| code)
            .collect()
    }

    /// Codes by their newest known count, most viewed first (equal counts: lower code first)
    pub fn ranking(&self) -> Vec<u32> {
        let mut ranked: Vec<(u64, u32)> = self
            .views
            .iter()
            .filter_map(|(code, counts)| Some((counts.iter().rev().find_map(|c| *c)?, *code)))
            .collect();
        ranked.sort_by_key(|&(views, code)| (std::cmp::Reverse(views), code));
        ranked.into_iter().map(|(_, code)| code).collect()
    }
}

/// Songs offered as rising, before the app's limit per artist
pub const MAX_RISING: usize = 200;
/// The change is measured over at least this many days, a week as a rule (two runs close together say nothing)
const MIN_RISING_DAYS: u64 = 3;
/// Fewer new views than this is noise
const MIN_NEW_VIEWS: u64 = 100;

/// The step YouTube rounds a count of this size to: 1,600, 658K, 1.3M, 11M
fn rounding(views: u64) -> u64 {
    match views {
        0..=999 => 1,
        1_000..=9_999 => 100,
        10_000..=999_999 => 1_000,
        1_000_000..=9_999_999 => 100_000,
        _ => 1_000_000,
    }
}

/// Days from 1970-01-01 of a `YYYY-MM-DD` date (Howard Hinnant's `days_from_civil`)
fn day_number(date: &str) -> Option<u64> {
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<u64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let (era, yoe) = (year / 400, year % 400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    (era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy).checked_sub(719_468)
}

/// A songbook song and its views today (`None`: not in any listing)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SongViews {
    pub code: u32,
    pub views: Option<u64>,
}

/// Each song's views: its own video's, or a re-upload's of the same song in the same channel when that has more.
pub fn count_views(
    library: &[LibraryChannel],
    curated: &[Curated],
    listings: &HashMap<String, Vec<Listed>>,
) -> Vec<SongViews> {
    let mut by_video: HashMap<&str, u64> = HashMap::new();
    let mut by_song: HashMap<(&str, String), u64> = HashMap::new();
    let mut keys: HashMap<&str, (&str, String)> = HashMap::new();
    for channel in CHANNELS {
        for item in listings.get(channel.name).into_iter().flatten() {
            let Some(views) = item.views else { continue };
            by_video.insert(&item.vid, views);
            let song = is_karaoke_length_and_kind(item)
                .then(|| (channel.parse)(&item.title))
                .flatten();
            if let Some(song) = song {
                let key = (channel.name, song_key(&song.title, &song.artist));
                let best = by_song.entry(key.clone()).or_default();
                *best = views.max(*best);
                keys.insert(&item.vid, key);
            }
        }
    }
    let views_of = |vid: &str| {
        let own = by_video.get(vid).copied();
        own.max(keys.get(vid).and_then(|key| by_song.get(key)).copied())
    };
    let library = library.iter().flat_map(|ch| &ch.songs);
    let picked = curated.iter().filter_map(|s| {
        Some(SongViews {
            code: s.code?,
            views: views_of(&s.youtube_id),
        })
    });
    picked
        .chain(library.map(|row| SongViews {
            code: row.code,
            views: views_of(&row.vid),
        }))
        .collect()
}

/// Stop before a refused or cut-short listing empties the ranking.
pub fn check_fresh(history: &ViewHistory, songs: &[SongViews]) -> Result<(), String> {
    let before = history
        .views
        .values()
        .filter(|counts| counts.last().is_some_and(Option::is_some))
        .count();
    let fresh = songs.iter().filter(|s| s.views.is_some()).count();
    match fresh == 0 || (fresh as f64) < before as f64 * MIN_FRESH_SHARE {
        true => Err(format!(
            "views for {fresh} songs, was {before}: the listing looks cut short, nothing written"
        )),
        false => Ok(()),
    }
}

/// assets/popularity.json
pub fn popularity_json(date: &str, codes: &[u32], rising: &[u32]) -> String {
    let list = |codes: &[u32]| {
        codes
            .chunks(20)
            .map(|c| c.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
            .collect::<Vec<_>>()
            .join(",\n")
    };
    format!(
        "{{\"as_of\":\"{date}\",\"codes\":[\n{}\n],\"rising\":[\n{}\n]}}\n",
        list(codes),
        list(rising)
    )
}

/// `YYYY-MM-DD` of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`)
pub fn civil_date(days: u64) -> String {
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Today in UTC
pub fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    civil_date(secs / 86_400)
}
