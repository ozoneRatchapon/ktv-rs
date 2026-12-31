//! From listings to library rows: parse, drop what is not a song, one upload per song, stable keypad codes.
use super::channels::KEEP_WITH_OFFICIAL;
use super::text::{re, word_chars_lower};
use super::types::{Channel, Curated, LibraryChannel, Listed, Row, Song};
use crate::pool::par_map;
use crate::types::LinkStatus;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

/// youtube id -> keypad code, in the order a Python dict had it (retired codes first, then the previous library)
pub type OldCodes = IndexMap<String, u32>;
use std::sync::LazyLock;

/// Shorter: teasers and Shorts; longer: longplays and medleys
pub const MIN_SECS: u32 = 60;
pub const MAX_SECS: u32 = 600;
/// A channel that comes back with fewer than this share of its songs is a failed listing, not a label deleting them
pub const MIN_KEPT_SHARE: f64 = 0.8;
/// Channels this small may change freely
pub const SHRINK_CHECK_ABOVE: usize = 20;

/// "มีเสียงร้อง" = with the singer's vocals, i.e. not a karaoke track
static SKIP_WORDS: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)longplay|best hits|song book|medley|non-?stop|รวมเพลง|มีเสียงร้อง"));

/// A karaoke track of one song, by its length and title: not a teaser, a longplay or a version with vocals
pub fn is_karaoke_length_and_kind(item: &Listed) -> bool {
    !SKIP_WORDS.is_match(&item.title) && (MIN_SECS..=MAX_SECS).contains(&item.secs)
}

/// The same song twice in one channel (same title and artist)
pub fn song_key(title: &str, artist: &str) -> String {
    word_chars_lower(&format!("{title}|{artist}"))
}

/// Same song across labels: the title without brackets, and the first artist without guests.
pub fn song_core(title: &str, artist: &str) -> String {
    static BRACKETS: LazyLock<Regex> = LazyLock::new(|| re(r"\([^)]*\)|\[[^\]]*\]"));
    static GUESTS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\s+(?:feat\.?|ft\.?|x|&|และ)\s+"));
    let plain = BRACKETS.replace_all(title, " ");
    let lead = GUESTS.splitn(artist, 2).next().unwrap_or_default();
    format!("{}|{}", word_chars_lower(&plain), word_chars_lower(lead))
}

/// Why `harvest` stops a run
#[derive(Debug, PartialEq, Eq)]
pub enum HarvestError {
    /// A channel lost much of its songs: (name, songs now, songs before)
    CutShort(String, usize, usize),
    /// No free code left in a channel's range: widen it
    RangeFull(String),
}

impl std::fmt::Display for HarvestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CutShort(name, after, before) => {
                write!(f, "{name}: {after} songs, was {before}: the listing looks cut short, nothing written")
            }
            Self::RangeFull(name) => {
                write!(f, "{name}: its code range is full: widen it in channels.rs")
            }
        }
    }
}

/// No free code left in a code range
#[derive(Debug, PartialEq, Eq)]
pub struct RangeFull;

/// Stop the run when a channel lost much of its songs (a refused or cut-short listing would otherwise retire
/// them all).
pub fn check_shrink(name: &str, before: usize, after: usize) -> Result<(), HarvestError> {
    match before > SHRINK_CHECK_ABOVE && (after as f64) < before as f64 * MIN_KEPT_SHARE {
        true => Err(HarvestError::CutShort(name.to_owned(), after, before)),
        false => Ok(()),
    }
}

/// What a channel's harvest needs to know from the songbook as it stands
pub struct Previous<'a> {
    pub curated_ids: &'a HashSet<String>,
    /// youtube id -> code: the previous library and retired codes
    pub old_codes: &'a OldCodes,
    /// the channel's rows in the previous library (video id -> row), for pinned videos not read now
    pub old_rows: Option<&'a HashMap<String, Row>>,
}

/// One channel's songs from its listing. `embed` checks each video's oEmbed status (`None`: skip the check).
pub fn harvest(
    channel: &Channel,
    listed: &[Listed],
    previous: &Previous,
    embed: Option<&(dyn Fn(&str) -> LinkStatus + Sync)>,
) -> Result<LibraryChannel, HarvestError> {
    let mut songs = Vec::new();
    let mut skipped = 0usize;
    let seen: HashSet<&str> = listed.iter().map(|l| l.vid.as_str()).collect();
    for vid in channel.videos.iter().filter(|v| !seen.contains(**v)) {
        if let Some(row) = previous.old_rows.and_then(|rows| rows.get(*vid)) {
            eprintln!("  {vid}: not read now, kept from the previous library");
            songs.push(Song {
                vid: row.vid.clone(),
                code: None,
                secs: row.secs,
                title: row.title.clone(),
                artist: row.artist.clone(),
                alias: row.alias.clone(),
            });
        }
    }
    for item in listed {
        let readable = is_karaoke_length_and_kind(item);
        let parsed = readable.then(|| (channel.parse)(&item.title)).flatten();
        match parsed {
            Some(p)
                if !previous.curated_ids.contains(&item.vid)
                    && !p.title.is_empty()
                    && !p.artist.is_empty() =>
            {
                songs.push(Song {
                    vid: item.vid.clone(),
                    code: None,
                    secs: item.secs,
                    title: p.title,
                    artist: p.artist,
                    alias: p.alias,
                })
            }
            _ => skipped += 1,
        }
    }
    // Embedding is checked before duplicates are dropped, so an unplayable upload never hides a playable one
    if let Some(embed) = embed {
        let statuses = par_map(&songs, 16, |s| embed(&s.vid));
        let before = songs.len();
        // network trouble: keep
        songs = songs
            .into_iter()
            .zip(statuses)
            .filter(|(_, status)| matches!(status, LinkStatus::Ok | LinkStatus::Unreachable))
            .map(|(song, _)| song)
            .collect();
        eprintln!("  {} not embeddable", before - songs.len());
    }
    let unique = one_per_song(songs, previous.old_codes);
    skipped += unique.1;
    let mut songs = unique.0;
    assign_codes(&mut songs, channel.codes, previous.old_codes)
        .map_err(|RangeFull| HarvestError::RangeFull(channel.name.to_owned()))?;
    songs.sort_by_key(|s| s.code);
    eprintln!(
        "{}: {} songs ({skipped} skipped)",
        channel.name,
        songs.len()
    );
    Ok(LibraryChannel {
        name: channel.name.to_owned(),
        intro_skip_secs: u64::from(channel.intro_skip_secs),
        genre: channel.genre.map(str::to_owned),
        unofficial: channel.unofficial,
        mv: false,
        genres: Vec::new(),
        songs: songs
            .into_iter()
            .map(|s| Row {
                vid: s.vid,
                code: s.code.expect("assigned"),
                secs: s.secs,
                title: s.title,
                artist: s.artist,
                alias: s.alias,
            })
            .collect(),
    })
}

/// One upload per song (same title and artist), in listing order, and how many went. The upload that already has
/// a keypad code wins, so a re-upload never takes a song's code (and its timings and scores) away; otherwise the
/// newest (channels list newest first).
pub fn one_per_song(songs: Vec<Song>, old_codes: &OldCodes) -> (Vec<Song>, usize) {
    let mut best: HashMap<String, usize> = HashMap::new();
    for (index, song) in songs.iter().enumerate() {
        let key = song_key(&song.title, &song.artist);
        match best.get(&key) {
            Some(&kept)
                if old_codes.contains_key(&songs[kept].vid)
                    || !old_codes.contains_key(&song.vid) => {}
            _ => {
                best.insert(key, index);
            }
        }
    }
    let chosen: HashSet<usize> = best.into_values().collect();
    let total = songs.len();
    let kept: Vec<Song> = songs
        .into_iter()
        .enumerate()
        .filter(|(i, _)| chosen.contains(i))
        .map(|(_, s)| s)
        .collect();
    let dropped = total - kept.len();
    (kept, dropped)
}

/// Codes from `old_codes` (previous library and retired codes) stay with their video, and none of those codes
/// goes to a different video; new videos take the next free code in the range.
pub fn assign_codes(
    songs: &mut [Song],
    (first, last): (u32, u32),
    old_codes: &OldCodes,
) -> Result<(), RangeFull> {
    let mut taken: HashSet<u32> = old_codes
        .values()
        .copied()
        .filter(|c| (first..=last).contains(c))
        .collect();
    for song in songs.iter_mut() {
        song.code = old_codes
            .get(&song.vid)
            .copied()
            .filter(|c| (first..=last).contains(c));
        taken.extend(song.code);
    }
    let mut free = (first..=last).filter(|c| !taken.contains(c));
    for song in songs.iter_mut().filter(|s| s.code.is_none()) {
        song.code = Some(free.next().ok_or(RangeFull)?);
    }
    Ok(())
}

fn library_ids(library: &[LibraryChannel]) -> HashSet<&str> {
    library
        .iter()
        .flat_map(|ch| ch.songs.iter().map(|row| row.vid.as_str()))
        .collect()
}

/// Update `retired` (code -> youtube id): codes of videos that left the library join it, and a video that came
/// back takes its code out again (`assign_codes` gave it the same code).
pub fn retire_codes(
    old_codes: &OldCodes,
    library: &[LibraryChannel],
    retired: &mut BTreeMap<u32, String>,
) {
    let kept = library_ids(library);
    retired.extend(
        old_codes
            .iter()
            .filter(|(vid, _)| !kept.contains(vid.as_str()))
            .map(|(vid, code)| (*code, vid.clone())),
    );
    retired.retain(|_, vid| !kept.contains(vid.as_str()));
}

/// Guides of songs that left the songbook (a label took the upload down): they would point at nothing. Returns
/// the guides kept, in the same order, and how many went.
pub fn prune_guides(
    guides: Vec<(String, Value)>,
    library: &[LibraryChannel],
    curated: &[Curated],
) -> (Vec<(String, Value)>, usize) {
    let mut known = library_ids(library);
    known.extend(curated.iter().map(|s| s.youtube_id.as_str()));
    let total = guides.len();
    let kept: Vec<(String, Value)> = guides
        .into_iter()
        .filter(|(vid, _)| known.contains(vid.as_str()))
        .collect();
    let gone = total - kept.len();
    (kept, gone)
}

/// Unofficial channels keep only songs that no official channel (or the curated catalog) has, and no earlier
/// unofficial channel has: an official upload always wins (except a version listed in `KEEP_WITH_OFFICIAL`).
pub fn drop_covered(library: &mut [LibraryChannel], curated: &[Curated]) {
    let mut seen: HashSet<String> = curated
        .iter()
        .map(|s| song_core(&s.title, &s.artist))
        .collect();
    seen.extend(library.iter().filter(|ch| !ch.unofficial).flat_map(|ch| {
        ch.songs
            .iter()
            .map(|row| song_core(&row.title, &row.artist))
    }));
    for ch in library.iter_mut().filter(|ch| ch.unofficial) {
        let before = ch.songs.len();
        ch.songs.retain(|row| {
            let core = song_core(&row.title, &row.artist);
            let keep = !seen.contains(&core) || KEEP_WITH_OFFICIAL.contains(&row.vid.as_str());
            if keep {
                seen.insert(core);
            }
            keep
        });
        eprintln!(
            "{}: {} kept, {} have an official upload",
            ch.name,
            ch.songs.len(),
            before - ch.songs.len()
        );
    }
}

/// Per-song genres (from `match_mv`) kept for the songs still listed
pub fn keep_genres(channel: &mut LibraryChannel, old: &[(String, Value)]) {
    let listed: HashSet<&str> = channel.songs.iter().map(|row| row.vid.as_str()).collect();
    channel.genres = old
        .iter()
        .filter(|(vid, _)| listed.contains(vid.as_str()))
        .cloned()
        .collect();
}
