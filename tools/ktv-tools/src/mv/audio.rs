//! Auto-timing from the official audio track (metadata only; nothing is played, recorded or downloaded).
//!
//! A GMM Karaoke video is an 18 s channel intro followed by the studio recording. The label's official audio track on
//! YouTube Music is that same recording with nothing before it, so the guide lines up at a fixed offset. Checked
//! against the hand-timed catalog (2026-09-27): where the track matches the karaoke length (16-22 s shorter), 11 of
//! 12 hand timings lie within 0.3 s of -18.2 s and the 12th within 0.9 s; every track outside the window was rejected.
//!
//! Only the first YouTube Music song result for "title artist" is taken (a looser pick once chose another artist's
//! cover); it must be a music track, carry the song's Thai or romanised title, not be another version, and fit.
use super::matching::normalize;
use crate::harvest::text::{re, strip};
use regex::Regex;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::process::Command;
use std::sync::{mpsc, LazyLock, Mutex};
use std::time::Duration;

/// GMM Karaoke intro, measured on the hand-timed catalog
pub const OFFSET_SECS: f64 = -18.2;
/// Karaoke length minus track length that means "same recording after the intro"
const GAP: std::ops::RangeInclusive<i64> = 16..=22;
/// Attempts per yt-dlp call before the song counts as failed (not as "no track")
const TRIES: u32 = 3;
/// Songs looked up between cache saves, so an interrupted run resumes
const CHECKPOINT: usize = 100;
/// YouTube is blocking or the network is down: stop instead of burning the queue
pub const MAX_FAILED_IN_A_ROW: usize = 25;

static OTHER_VERSION: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)live|remix|cover|acoustic|อคูสติก|อะคูสติก|version|เวอร์ชั่น|instrumental|karaoke|",
        r"backing|big band|sped|slowed|demo|ost\.? ver"
    ))
});

pub fn is_other_version(title: &str) -> bool {
    OTHER_VERSION.is_match(title)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub alias: String,
    pub secs: u32,
}

/// yt-dlp failed (rate limit, network): the song is unknown, not trackless, and is retried on the next run
#[derive(Debug)]
pub struct LookupFailed(pub String);

/// The title without a bracketed English name or tag: "เธอ (Tur)" -> "เธอ", normalized
pub fn base(title: &str) -> String {
    static BRACKET: LazyLock<Regex> = LazyLock::new(|| re(r"\s*[(\[]"));
    normalize(BRACKET.splitn(title, 2).next().unwrap_or_default())
}

/// Percent-encoding as Python's `urllib.parse.quote` (keeps `/`)
pub fn quote(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' | b'/' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn yt_dlp(args: &[&str]) -> Result<String, LookupFailed> {
    let mut error = String::new();
    for attempt in 0..TRIES {
        let done = Command::new("yt-dlp")
            .args(args)
            .output()
            .map_err(|e| LookupFailed(e.to_string()))?;
        if done.status.success() {
            return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
        }
        let stderr = String::from_utf8_lossy(&done.stderr);
        error = stderr
            .trim()
            .lines()
            .last()
            .map_or_else(|| done.status.to_string(), str::to_owned);
        if attempt + 1 < TRIES {
            std::thread::sleep(Duration::from_secs(5 << attempt));
        }
    }
    Err(LookupFailed(error))
}

/// The video id of the song's official audio track, if it has one
pub fn find(song: &Song) -> Result<Option<String>, LookupFailed> {
    let query = quote(&format!("{} {}", song.title, song.artist));
    let search = format!("https://music.youtube.com/search?q={query}#songs");
    let first = yt_dlp(&[
        "--flat-playlist",
        "--playlist-end",
        "1",
        "--print",
        "%(id)s\t%(title)s",
        &search,
    ])?;
    let Some((vid, title)) = strip(&first).split_once('\t') else {
        return Ok(None);
    };
    let wanted = base(title);
    let matches =
        wanted == base(&song.title) || (!song.alias.is_empty() && wanted == normalize(&song.alias));
    if !matches || is_other_version(title) {
        return Ok(None);
    }
    let meta = yt_dlp(&[
        "--skip-download",
        "--print",
        "%(duration)s\t%(track)s",
        "--",
        vid,
    ])?;
    let cells: Vec<&str> = strip(&meta).split('\t').collect();
    let [duration, track] = cells[..] else {
        return Ok(None);
    };
    if ["NA", ""].contains(&duration) || ["NA", ""].contains(&track) || is_other_version(track) {
        return Ok(None);
    }
    let Ok(secs) = duration.parse::<f64>() else {
        return Ok(None);
    };
    let gap = i64::from(song.secs) - secs as i64;
    Ok(GAP.contains(&gap).then(|| vid.to_owned()))
}

/// karaoke id -> official audio id, or `None` when there is no track
pub type Found = BTreeMap<String, Option<String>>;

fn save(path: &Path, cached: &Found) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string(cached).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Looks `songs` up on `workers` threads; results are cached (a lookup is two requests per song). A failed lookup
/// is neither cached nor returned, so the song keeps whatever timing it has and is retried next run. The cache is
/// saved every `CHECKPOINT` songs; after `give_up_after` failures in a row the remaining songs are skipped.
pub fn find_all(
    songs: &[Song],
    cache_path: Option<&Path>,
    workers: usize,
    give_up_after: usize,
    lookup: &(dyn Fn(&Song) -> Result<Option<String>, LookupFailed> + Sync),
) -> Result<Found, String> {
    let mut cached: Found = match cache_path.filter(|p| p.exists()) {
        Some(path) => {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => Found::new(),
    };
    let todo: Vec<&Song> = songs
        .iter()
        .filter(|s| !cached.contains_key(&s.id))
        .collect();
    let total = todo.len();
    let queue = Mutex::new(todo.into_iter().collect::<VecDeque<_>>());
    let (sender, results) = mpsc::channel();
    let saved = std::thread::scope(|scope| -> Result<(), String> {
        for _ in 0..workers.min(total) {
            let sender = sender.clone();
            let queue = &queue;
            scope.spawn(move || loop {
                let Some(song) = queue.lock().expect("queue lock").pop_front() else {
                    return;
                };
                if sender.send((song, lookup(song))).is_err() {
                    return;
                }
            });
        }
        drop(sender);
        let (mut failed, mut in_a_row) = (0, 0);
        for (n, (song, result)) in results.iter().enumerate().map(|(n, r)| (n + 1, r)) {
            match result {
                Err(LookupFailed(error)) => {
                    failed += 1;
                    in_a_row += 1;
                    eprintln!("official audio: {} failed: {error}", song.id);
                    if in_a_row == give_up_after {
                        eprintln!(
                            "official audio: {in_a_row} failures in a row, skipping the rest"
                        );
                        queue.lock().expect("queue lock").clear();
                    }
                }
                Ok(hit) => {
                    in_a_row = 0;
                    cached.insert(song.id.clone(), hit);
                    if let Some(path) = cache_path.filter(|_| n % CHECKPOINT == 0) {
                        save(path, &cached)?;
                        eprintln!("official audio: {n}/{total} looked up, {failed} failed");
                    }
                }
            }
        }
        Ok(())
    });
    saved?;
    if let Some(path) = cache_path {
        save(path, &cached)?;
    }
    Ok(songs
        .iter()
        .filter_map(|s| cached.get(&s.id).map(|v| (s.id.clone(), v.clone())))
        .collect())
}
