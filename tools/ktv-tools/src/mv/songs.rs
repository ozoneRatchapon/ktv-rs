//! Songs with an official MV (or lyric video) but no karaoke upload yet (plan 009): the same listings `match_mv`
//! reads, minus every song the library or the curated catalog already has. Written to assets/mv_songs.json in the
//! library's layout, one channel marked `"mv": true`. Metadata only.
use super::listing::Entry;
use super::matching::{artist_keys, kind_of, normalize, Kind};
use crate::harvest::text::{re, split_dash, squash_spaces, strip, strip_chars};
use crate::harvest::types::Row;
use regex::Regex;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

/// Keypad codes for these songs: between the curated catalog's (200xx) and GMM Karaoke's (30001+)
pub const CODES: std::ops::RangeInclusive<u32> = 21001..=29999;
pub const CHANNEL: &str = "Official MV (no karaoke yet)";
/// Shorter is a clip, longer is a short film or a medley
const SECS: std::ops::RangeInclusive<u32> = 120..=600;

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| re($pattern));
    };
}
regex!(BRACKETS, r"【[^】]*】?|「[^」]*」?|\[[^\]]*\]?");
regex!(MV_PREFIX, r"(?i)^\s*(official\s*)?m/?v\s*[:\-]?\s+");
// Smallroom's "ชื่อเพลง | English title", or only "| (OFFICIAL MV)"
regex!(
    PIPE_NOTE,
    r"(?i)official|m/?v\b|lyric|music video|ost|ละคร|ประกอบ|version"
);

/// How a label writes its MV titles
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// `ชื่อเพลง - ศิลปิน`
    TitleFirst,
    /// `ศิลปิน - ชื่อเพลง`
    ArtistFirst,
    /// `ชื่อเพลง : ศิลปิน`, or `ศิลปิน - ชื่อเพลง` when there is no colon
    Colon,
}

/// A title taken apart; `left` / `right` still in the label's order
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    pub left: String,
    pub right: String,
    pub alias: String,
    pub title_first: bool,
}
// "(Official MV)", "(ประกอบละคร ...)", "(ซนซน 40 ปี GMM GRAMMY)", "Official Lyric Video" outside brackets
regex!(
    NOTES,
    r"(?i)\s*\([^)]*(official|lyric|music video|m/?v\b|ประกอบ|ost|gmm grammy|ละคร|ซีรี|ภาพยนตร์)[^)]*\)?|\s*(official\s*)?(m\.?v|music video|lyrics?( video)?)\s*\.?$"
);
regex!(ALIAS, r"\s*\([^)]*\)\s*");
regex!(THAI, r"[\x{0E00}-\x{0E7F}]");

// "ost.อย่าลืมฉัน", "OST มณีพยาบาท" to the end; "Feat. ฟิล์ม บงกช" in a title belongs to the artist
regex!(OST, r"(?i)\s*[(\[]?\bost\b\.?.*$");
regex!(FEAT, r"(?i)\s*[(\[]?\b(?:feat|ft)\b\.?\s*(.+?)[)\]]?$");
// "(JOOX 100x100 SEASON 3 SPECIAL)", "(genie Verse Vol.1)", "(RTSM" (never closed) after an artist
regex!(
    ARTIST_NOTE,
    r"\s*\((?:[^)]*[0-9][^)]*|[^)]*เพลงพิเศษ[^)]*|[^)]*)$|\s*\([^)]*(?:[0-9]|เพลงพิเศษ)[^)]*\)"
);
regex!(NOT_A_NAME, r"(?i)preview|lyrics|\bhd\b");

pub fn split_title(title: &str, order: Order) -> Option<Split> {
    let text = BRACKETS.replace_all(title, " ").replace(" – ", " - ");
    let (text, alias) = match text.split_once('|') {
        Some((text, rest)) if PIPE_NOTE.is_match(rest) => (text.to_owned(), String::new()),
        Some((text, rest)) => (text.to_owned(), squash_spaces(strip(rest))),
        None => (text, String::new()),
    };
    let text = MV_PREFIX.replace(strip(&text), "").into_owned();
    let text = squash_spaces(&NOTES.replace_all(strip(&text), ""));
    let colon = match order {
        Order::Colon => text
            .split_once(" : ")
            .map(|(l, r)| (l.to_owned(), r.to_owned())),
        _ => None,
    };
    let title_first = order == Order::TitleFirst || colon.is_some();
    let (left, right) = match colon {
        Some(pair) => pair,
        None => split_dash(&text)?,
    };
    // "ศิลปิน : ชื่อละคร", a second dash: what follows is not part of the name
    let right = right.split(" : ").next().unwrap_or_default();
    let right = right.split(" - ").next().unwrap_or_default();
    let clean = |s: &str| strip_chars(&OST.replace(s, ""), " \t-,|\"“”'").to_owned();
    let (left, right) = (clean(&left), clean(right));
    let named = |s: &str| normalize(s).chars().count() >= 2 && !NOT_A_NAME.is_match(s);
    (named(&left) && named(&right)).then_some(Split {
        left,
        right,
        alias,
        title_first,
    })
}

/// The guest moved from the title to the artist, and notes after the artist dropped
fn tidy(title: &str, artist: &str) -> (String, String) {
    let artist = match ARTIST_NOTE.replace_all(artist, "") {
        kept if kept.trim().is_empty() => artist.to_owned(),
        kept => strip(&kept).to_owned(),
    };
    match FEAT.captures(title) {
        Some(found) if found.get(0).is_some_and(|m| m.start() > 0) => (
            strip(&title[..found.get(0).map_or(0, |m| m.start())]).to_owned(),
            format!("{artist} Feat. {}", strip(&found[1])),
        ),
        _ => (title.to_owned(), artist),
    }
}

/// The title as songs are compared: no bracketed alias, no guest, no tone marks
fn title_key(title: &str) -> String {
    let bare = FEAT.replace(title, "").into_owned();
    match normalize(&ALIAS.replace_all(&bare, " ")) {
        key if key.is_empty() => normalize(title),
        key => key,
    }
}

/// The same name with a letter or two different ("เดวิด อินธี", "เดวิธ อินธี"); short names must match exactly
fn spelled_alike(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let most = (a.len().min(b.len()) / 5).min(2);
    if most == 0 || a.len().abs_diff(b.len()) > most {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != y))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()] <= most
}

/// A word both names have ("BIRD THONGCHAI X POLYCAT", "เบิร์ด ธงไชย x POLYCAT")
fn share_a_word(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    a.intersection(b).next().is_some()
}

struct Singer {
    whole: String,
    keys: BTreeSet<String>,
    /// Its words of five letters and more
    words: BTreeSet<String>,
    thai: bool,
    /// The recording's length: the upload's without its label intro
    secs: u32,
}

impl Singer {
    fn new(artist: &str, secs: u32) -> Self {
        Self {
            whole: normalize(artist),
            keys: artist_keys(artist),
            words: artist
                .split_whitespace()
                .map(normalize)
                .filter(|w| w.chars().count() >= 5)
                .collect(),
            thai: THAI.is_match(artist),
            secs,
        }
    }

    fn is(&self, other: &Self) -> bool {
        self.whole == other.whole
            || self.keys.iter().any(|k| other.whole.contains(k.as_str()))
            || other.keys.iter().any(|k| self.whole.contains(k.as_str()))
            || spelled_alike(&self.whole, &other.whole)
            || share_a_word(&self.words, &other.words)
            // "KALA" and "กะลา": one song title, one length, two scripts. Better to miss a song than to call one
            // that has karaoke "no karaoke yet"
            || (self.thai != other.thai && self.secs.abs_diff(other.secs) <= 30)
    }
}

/// Songs already in the songbook, by title
#[derive(Default)]
pub struct Known {
    by_title: HashMap<String, Vec<Singer>>,
}

impl Known {
    pub fn add(&mut self, title: &str, artist: &str, secs: u32) {
        self.by_title
            .entry(title_key(title))
            .or_default()
            .push(Singer::new(artist, secs));
    }

    /// The same title by the same artist, however either one spells the name
    pub fn has(&self, title: &str, artist: &str, secs: u32) -> bool {
        let singer = Singer::new(artist, secs);
        self.by_title
            .get(&title_key(title))
            .is_some_and(|songs| songs.iter().any(|other| singer.is(other)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Original {
    pub vid: String,
    pub secs: u32,
    pub title: String,
    pub artist: String,
    pub alias: String,
    pub views: u64,
    pub kind: Kind,
}

/// Every song of the listings that `known` lacks: the MV before the lyric video, then the most watched one.
/// `artists` are names the songbook uses, to tell "ศิลปิน - ชื่อเพลง" uploads from the usual order; `used` are videos
/// already matched to a karaoke song.
pub fn missing(
    listings: &[(Order, Vec<Entry>)],
    known: &Known,
    artists: &HashSet<String>,
    used: &HashSet<String>,
) -> Vec<Original> {
    let read: Vec<(&Entry, Kind, Split)> = listings
        .iter()
        .flat_map(|(order, entries)| entries.iter().map(move |e| (*order, e)))
        .filter(|(_, e)| SECS.contains(&e.secs) && !used.contains(&e.id))
        .filter_map(|(order, e)| Some((e, kind_of(&e.title)?, split_title(&e.title, order)?)))
        .collect();
    // A name in the artist's place on three uploads is an artist, even one with no karaoke song
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, _, split) in &read {
        let artist = match split.title_first {
            true => &split.right,
            false => &split.left,
        };
        *seen.entry(normalize(artist)).or_default() += 1;
    }
    let is_artist = |s: &str| {
        let key = normalize(s);
        artists.contains(&key) || seen.get(&key).is_some_and(|n| *n >= 3)
    };
    let mut found: Vec<Original> = read
        .into_iter()
        .map(|(e, kind, split)| {
            let (title, artist) = match split.title_first {
                true => (split.left, split.right),
                false => (split.right, split.left),
            };
            // An upload the other way round
            let (title, artist) = match is_artist(&title) && !is_artist(&artist) {
                true => (artist, title),
                false => (title, artist),
            };
            let (title, artist) = tidy(&title, &artist);
            Original {
                vid: e.id.clone(),
                secs: e.secs,
                title,
                artist,
                alias: split.alias,
                views: e.views,
                kind,
            }
        })
        .filter(|s| !known.has(&s.title, &s.artist, s.secs))
        .collect();
    found.sort_by_key(|s| (s.kind, Reverse(s.views)));
    let mut kept = Known::default();
    found.retain(|s| {
        let new = !kept.has(&s.title, &s.artist, s.secs);
        if new {
            kept.add(&s.title, &s.artist, s.secs);
        }
        new
    });
    // Thai songs first, each group by how much it is watched: new codes go to the ones most likely asked for
    found.sort_by_key(|s| (!THAI.is_match(&s.title), Reverse(s.views)));
    found
}

/// Rows in code order. A video keeps the code it had (`previous`, `retired`: code -> video); new ones follow the
/// highest code ever given out. Also the codes that left, to retire.
pub fn assign(
    songs: &[Original],
    previous: &[Row],
    retired: &BTreeMap<u32, String>,
) -> Result<(Vec<Row>, BTreeMap<u32, String>), String> {
    let mut codes: HashMap<&str, u32> = retired
        .iter()
        .filter(|(code, _)| CODES.contains(code))
        .map(|(code, vid)| (vid.as_str(), *code))
        .collect();
    codes.extend(previous.iter().map(|row| (row.vid.as_str(), row.code)));
    let mut next = codes.values().max().map_or(*CODES.start(), |max| max + 1);
    let mut rows = Vec::with_capacity(songs.len());
    for song in songs {
        let code = match codes.get(song.vid.as_str()) {
            Some(code) => *code,
            None => {
                next += 1;
                next - 1
            }
        };
        if !CODES.contains(&code) {
            return Err(format!("out of keypad codes at {}", song.title));
        }
        rows.push(Row {
            vid: song.vid.clone(),
            code,
            secs: song.secs,
            title: song.title.clone(),
            artist: song.artist.clone(),
            alias: song.alias.clone(),
        });
    }
    rows.sort_by_key(|row| row.code);
    let kept: HashSet<&str> = rows.iter().map(|row| row.vid.as_str()).collect();
    let left = previous
        .iter()
        .filter(|row| !kept.contains(row.vid.as_str()))
        .map(|row| (row.code, row.vid.clone()))
        .collect();
    Ok((rows, left))
}
