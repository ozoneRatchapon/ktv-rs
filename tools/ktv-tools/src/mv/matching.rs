//! Which video is a song's official original: it names the title and the artist, is an MV or lyric video (not a
//! teaser, live, cover, remix...), and runs about as long as the karaoke version.
use crate::harvest::text::{is_py_space, re, strip};
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// A label's own channel tells a song's genre where the label keeps to one (names from catalog::CATEGORIES);
/// GMM GRAMMY OFFICIAL and the other sub-labels mix genres, so their songs get none
const GENRE_BY_CHANNEL: [(&str, &str); 2] =
    [("mv_grammygold", "Luk Thung"), ("mv_genierock", "Rock")];

static MV: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)official\s*m\.?v|music\s*video|【\s*m\.?v\s*】|\[\s*m\.?v\s*\]"));
static LYRIC: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)lyric"));
static NOT_ORIGINAL: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)teaser|behind|longplay|long play|playlist|รวมเพลง|karaoke|คาราโอเกะ|โอเกะ|live|concert|",
        r"คอนเสิร์ต|acoustic|cover|remix|instrumental|highlight|scoop|spot|demo|reaction|ver\.|version|",
        r"re-mv|เกิดทัน|ติดเทรนด์|shorts|#"
    ))
});
static THAI_MARKS: LazyLock<Regex> = LazyLock::new(|| re(r"[\x{0E47}-\x{0E4D}]"));
/// Anything but a letter or a number (Thai vowel signs are marks, so they go too)
static NOT_ALNUM: LazyLock<Regex> = LazyLock::new(|| re(r"[^\p{L}\p{N}]+"));

/// What a video is, best first
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Mv,
    Lyric,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mv => "mv",
            Self::Lyric => "lyric",
        }
    }
}

/// `None` = not a candidate
pub fn kind_of(title: &str) -> Option<Kind> {
    if NOT_ORIGINAL.is_match(title) {
        return None;
    }
    [(Kind::Mv, &MV), (Kind::Lyric, &LYRIC)]
        .into_iter()
        .find(|(_, pattern)| pattern.is_match(title))
        .map(|(kind, _)| kind)
}

/// Lower-case letters and digits, Thai tone marks dropped (close to src/search/normalize.rs)
pub fn normalize(text: &str) -> String {
    let lower = THAI_MARKS.replace_all(text, "").to_lowercase();
    NOT_ALNUM.replace_all(&lower, "").into_owned()
}

/// Where "X Feat. Y", "X x Y", "X & Y" or "X, Y" starts to name a second artist: Python's
/// `\s*(?:\bfeat\.?|\bft\.?|\bx\b|&|,)\s*`, whose `\b` counts letters, numbers and `_` only (not Thai marks).
fn second_artist_at(artist: &str) -> Option<usize> {
    let word = |c: char| c == '_' || (!NOT_ALNUM.is_match(c.encode_utf8(&mut [0; 4])));
    let mut before: Option<char> = None;
    for (at, c) in artist.char_indices() {
        let rest = &artist[at..];
        let starts = |token: &str| {
            rest.get(..token.len())
                .is_some_and(|s| s.eq_ignore_ascii_case(token))
        };
        let boundary = !before.is_some_and(word);
        let separator = c == '&'
            || c == ','
            || (boundary && (starts("feat") || starts("ft")))
            || (boundary && starts("x") && !rest[1..].chars().next().is_some_and(word));
        if separator {
            return Some(at);
        }
        before = Some(c);
    }
    None
}

/// The full artist, the lead artist without features, and the lead's first word (MV titles spell names
/// differently); short ones are dropped. The song title must match as well.
pub fn artist_keys(artist: &str) -> BTreeSet<String> {
    let main = match second_artist_at(artist) {
        Some(at) => artist[..at].trim_end_matches(is_py_space),
        None => artist,
    };
    let first = main
        .split(is_py_space)
        .find(|w| !w.is_empty())
        .unwrap_or(main);
    [artist, main, first]
        .into_iter()
        .map(normalize)
        .filter(|key| key.chars().count() >= 3)
        .collect()
}

/// The fields of a song that matching reads
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub title: String,
    pub artist: String,
    pub secs: u32,
}

/// An official video of a label channel
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    pub views: u64,
    pub secs: u32,
    pub title: String,
    /// The listing it came from (`mv_gmmgrammy`, ...)
    pub channel: String,
    pub kind: Kind,
}

/// Videos with their titles normalized once: thousands of songs are matched against them
pub struct Pool {
    videos: Vec<(Video, String)>,
}

impl Pool {
    pub fn new(videos: Vec<Video>) -> Self {
        Self {
            videos: videos
                .into_iter()
                .map(|v| {
                    let text = normalize(&v.title);
                    (v, text)
                })
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.videos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.videos.is_empty()
    }

    /// The best kind, then the most watched
    pub fn best(&self, song: &Wanted) -> Option<&Video> {
        // "คลื่น (Kleun)": the English alias in brackets is often missing from the MV title
        static ALIAS: LazyLock<Regex> = LazyLock::new(|| re(r"\s*\([^)]*\)\s*$"));
        let bare = ALIAS.replace(&song.title, "");
        let title = normalize(match bare.is_empty() {
            true => strip(&song.title),
            false => &bare,
        });
        if title.chars().count() < 2 {
            return None;
        }
        let artists = artist_keys(&song.artist);
        // MVs may add a story intro or outro; the timing offset absorbs it
        let fits = |secs: u32| {
            (i64::from(song.secs) - 40..=i64::from(song.secs) + 200).contains(&i64::from(secs))
        };
        self.videos
            .iter()
            .filter(|(v, text)| {
                fits(v.secs)
                    && text.contains(&title)
                    && artists.iter().any(|a| text.contains(a.as_str()))
            })
            .map(|(v, _)| v)
            .min_by_key(|v| (v.kind, std::cmp::Reverse(v.views)))
    }

    /// The genre of the song's official video, when it is on a single-genre label's channel
    pub fn genre(&self, song: &Wanted) -> Option<&'static str> {
        let video = self.best(song)?;
        GENRE_BY_CHANNEL
            .iter()
            .find(|(channel, _)| *channel == video.channel)
            .map(|(_, genre)| *genre)
    }
}
