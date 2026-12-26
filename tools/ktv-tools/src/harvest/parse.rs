//! Each label's upload title -> song title, artist and search alias. One function per layout; `None` = not a song
//! (a longplay, a teaser, a title that does not read).
use super::text::{
    loose_dash_once, lstrip_chars, re, split_dash, squash_spaces, strip, strip_chars, title_case,
};
use super::types::Parsed;
use regex::Regex;
use std::sync::LazyLock;

macro_rules! regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| re($pattern));
    };
}

// Kept in the same order and wording as the Python patterns they came from
regex!(TAG, r"\s*\[[^\]]*\]\s*");
regex!(UNCLOSED_TAG, r"\s*\[[^\]]*$"); // "ศิลปิน [ Original Karaoke" (no closing bracket)
                                       // "Uploaded", "Original Karaoke ]", "( Original Karaoke )", "[ Original Karaokeo ]" at the end
regex!(
    TRAILER,
    r"(?i)\s*[\[({]?\s*(Uploaded|Original Karaoke[\p{L}\p{N}_]*)\s*[\])}]?$"
);
regex!(GMM_EVENT, r"\s*\([^)]*GMM GRAMMY[^)]*\)"); // "(ซนซน 40 ปี GMM GRAMMY)"
                                                   // "คาราโอเกะ " before the title; GMM sometimes typed a stray Thai vowel or tone mark ahead of it ("ึคาราโอเกะ")
regex!(
    KARAOKE_PREFIX,
    r"^[\x{0E31}\x{0E34}-\x{0E3A}\x{0E47}-\x{0E4E}]*คาราโอเ+กะ\s*"
);
regex!(
    ROMANISED,
    r"\s*\(([A-Za-z0-9' .,&!?\-]*-[A-Za-z0-9' .,&!?\-]*)\)\s*"
);

fn parsed(
    title: impl Into<String>,
    artist: impl Into<String>,
    alias: impl Into<String>,
) -> Option<Parsed> {
    Some(Parsed {
        title: title.into(),
        artist: artist.into(),
        alias: alias.into(),
    })
}

/// GMM: `คาราโอเกะ ชื่อเพลง (Rom-an-ised) - ศิลปิน [ Original Karaoke ]` (the romanised title becomes the alias).
pub fn gmm(title: &str) -> Option<Parsed> {
    let text = KARAOKE_PREFIX.replace(title, "").replace(" – ", " - ");
    let text = UNCLOSED_TAG
        .replace_all(&TAG.replace_all(&text, " "), "")
        .into_owned();
    let text = GMM_EVENT
        .replace_all(&TRAILER.replace_all(strip(&text), ""), "")
        .into_owned();
    let (text, alias) = match ROMANISED.captures(&text) {
        Some(found) => {
            let whole = found.get(0).expect("match");
            let alias = strip(&squash_spaces(&found[1].replace('-', " "))).to_owned();
            let (head, tail) = (&text[..whole.start()], &text[whole.end()..]);
            // "ชื่อ (Rom-an) - ศิลปิน", or the dash was dropped: "ชื่อ (Rom-an)ศิลปิน"
            let tail = match tail.strip_prefix("- ") {
                Some(rest) => rest,
                None => lstrip_chars(tail, "- "),
            };
            (format!("{head} - {tail}"), alias)
        }
        // the separator missing a space: "ชื่อ -ศิลปิน", "ชื่อ- ศิลปิน"
        None if !text.contains(" - ") => (loose_dash_once(&text), String::new()),
        None => (text, String::new()),
    };
    let (song, artist) = split_dash(&text)?;
    parsed(song, artist, alias)
}

/// MuzikMove: `ชื่อเพลง (Alt) - ศิลปิน [คาราโอเกะ]`.
pub fn title_first(title: &str) -> Option<Parsed> {
    let (song, artist) = split_dash(strip(&TAG.replace_all(title, " ")))?;
    parsed(song, artist, "")
}

/// Whattheduck: `ศิลปิน - ชื่อเพลง (Alt) [Official Karaoke]`; "นาฬิกาทราย (sign) | SPECIAL VERSION" becomes
/// "นาฬิกาทราย (sign) (Special Version)".
pub fn artist_first(title: &str) -> Option<Parsed> {
    regex!(PIPE_VERSION, r"\s*\|\s*(.+)$");
    let (artist, song) = split_dash(strip(&TAG.replace_all(title, " ")))?;
    let song = PIPE_VERSION
        .replace(&song, |found: &regex::Captures| {
            format!(" ({})", title_case(strip(&found[1])))
        })
        .into_owned();
    parsed(song, artist, "")
}

/// RS: `ชื่อเพลง : ศิลปิน [Official Karaoke]`.
pub fn title_colon(title: &str) -> Option<Parsed> {
    let text = TAG.replace_all(title, " ");
    let (song, artist) = strip(&text).split_once(" : ")?;
    parsed(strip(song), strip(artist), "")
}

/// Smallroom: `ศิลปิน - ชื่อเพลง | English title [Karaoke]` (the English title becomes the alias), or
/// `ศิลปิน "ชื่อเพลง" [Karaoke]`.
pub fn smallroom(title: &str) -> Option<Parsed> {
    regex!(QUOTED, r#"^(.+?)\s+"([^"]+)"$"#);
    let text = TAG.replace_all(title, " ").replace(" – ", " - ");
    let text = strip(&text);
    let (artist, song) = match split_dash(text) {
        Some(pair) => pair,
        None => {
            let quoted = QUOTED.captures(text)?;
            (strip(&quoted[1]).to_owned(), strip(&quoted[2]).to_owned())
        }
    };
    let (song, alias) = song.split_once(" | ").unwrap_or((&song, ""));
    parsed(strip(song), artist, strip(alias))
}

// "| OFFICIAL KARAOKE", "OFFICIAL KARAOKE" or "(Official Karaoke)" at the end
regex!(
    LIT_TRAILER,
    r"(?i)\s*(\|\s*|\(\s*)?official karaoke\s*\)?\s*$"
);
regex!(PIANO_VERSION, r"(?i)\s*(visualizer\s+)?piano\s+ver\.?\s*$");
regex!(ENGLISH_PAREN, r"\s*\(([A-Za-z0-9' .,&!?\-]+)\)\s*$");

/// "ชื่อเพลง (English)" -> ("ชื่อเพลง", "English"); a title that is only the brackets stays as it is.
fn english_alias(song: &str) -> (String, String) {
    match ENGLISH_PAREN.captures(song) {
        Some(found) if !strip(&song[..found.get(0).expect("match").start()]).is_empty() => {
            let start = found.get(0).expect("match").start();
            (
                strip(&song[..start]).to_owned(),
                strip(&found[1]).to_owned(),
            )
        }
        _ => (song.to_owned(), String::new()),
    }
}

/// LIT Entertainment / PiXXiE: `[member] PiXXiE - ชื่อเพลง (English) | OFFICIAL KARAOKE` (Scrubb's channel:
/// `Scrubb - ชื่อเพลง (English) (Official Karaoke)`). A piano version keeps "(Piano Ver.)" in the title, so it is
/// not taken for the original.
pub fn lit(title: &str) -> Option<Parsed> {
    let text = LIT_TRAILER.replace_all(title, "");
    let text = strip(&text);
    if text == strip(title) {
        return None;
    }
    let (artist, song) = split_dash(text)?;
    let piano = PIANO_VERSION.is_match(&song);
    let (mut song, alias) = english_alias(&PIANO_VERSION.replace_all(&song, ""));
    if piano {
        song.push_str(" (Piano Ver.)");
    }
    parsed(song, artist, alias)
}

/// Artist names a label spells differently from the artist's own channel
fn artist_spelling(artist: String) -> String {
    match artist.to_lowercase().as_str() {
        "scrubb" => "Scrubb".to_owned(),
        _ => artist,
    }
}

/// TERO MUSIC: `ศิลปิน - ชื่อเพลง | คาราโอเกะ「Hits Karaoke」`.
pub fn tero(title: &str) -> Option<Parsed> {
    regex!(TERO_TRAILER, r"\s*\|\s*คาราโอเกะ\s*「[^」]*」\s*$");
    let text = TERO_TRAILER.replace_all(title, "");
    let text = strip(&text);
    if text == strip(title) {
        return None;
    }
    let (artist, song) = split_dash(text)?;
    parsed(song, artist_spelling(artist), "")
}

/// one31 (drama songs): `ชื่อเพลง [เพลงจากละคร…] - ศิลปิน【OFFICIAL KARAOKE】`, or
/// `oneMV l ชื่อเพลง - ศิลปิน [OPV ละคร] #tag | one31【KARAOKE】`. The drama's name becomes the alias.
pub fn one31(title: &str) -> Option<Parsed> {
    regex!(ONE31_TAG, r"(?i)\s*【\s*(OFFICIAL\s+)?KARAOKE\s*】\s*$");
    regex!(ONE31_DRAMA, r"\s*\[(?:เพลงจากละคร\s*|OPV\s+)([^\]]+)\]\s*");
    regex!(ONE_MV, r"^oneMV\s+l\s+");
    regex!(ONE31_SUFFIX, r"\s*\|\s*one31\s*$");
    regex!(HASHTAG, r"\s*#\S+");
    if !ONE31_TAG.is_match(title) {
        return None;
    }
    let text = ONE31_TAG.replace_all(title, "");
    let text = ONE_MV.replace_all(&text, "");
    let text = ONE31_SUFFIX.replace_all(&text, "");
    let text = HASHTAG.replace_all(&text, "");
    let alias = ONE31_DRAMA
        .captures(&text)
        .map_or(String::new(), |found| strip(&found[1]).to_owned());
    let text = ONE31_DRAMA.replace_all(&text, " ");
    let (song, artist) = split_dash(strip(&text))?;
    parsed(strip_chars(&song, "“”\"' "), artist, alias)
}

/// An artist's own VEVO channel: `Artist - ชื่อเพลง (English) (Official Karaoke) ft. Guest`. Lyric videos and music
/// videos have no "(Official Karaoke)" tag and are skipped. A guest stays in the artist.
pub fn vevo(title: &str) -> Option<Parsed> {
    regex!(
        VEVO_KARAOKE,
        r"(?i)^(.+?)\s+-\s+(.+?)\s*\(Official Karaoke\)(?:\s+ft\.?\s+(.+?))?\s*$"
    );
    let found = VEVO_KARAOKE.captures(strip(title))?;
    let part = |i: usize| {
        found
            .get(i)
            .map_or(String::new(), |m| strip(m.as_str()).to_owned())
    };
    let (artist, song, guest) = (part(1), part(2), part(3));
    let (song, alias) = english_alias(&song);
    let artist = match guest.is_empty() {
        true => artist,
        false => format!("{artist} ft. {guest}"),
    };
    parsed(song, artist, alias)
}

/// Party Tyme Karaoke: `Artist - Title (Karaoke Version)`.
pub fn party_tyme(title: &str) -> Option<Parsed> {
    regex!(PARTY_TYME, r"(?i)^(.+?)\s+-\s+(.+?)\s*\(Karaoke Version\)$");
    let found = PARTY_TYME.captures(strip(title))?;
    parsed(strip(&found[2]), strip(&found[1]), "")
}

/// MEAN band's own channel: `MEAN - ชื่อเพลง | English [Karaoke]`, or with a lowercase L for the pipe. The
/// female-key upload keeps "(คีย์ผู้หญิง)" in the title, so it stays a song of its own beside the original key.
pub fn mean(title: &str) -> Option<Parsed> {
    regex!(
        MEAN_KARAOKE,
        r"(?i)^(MEAN)\s+-\s+(.+?)\s+[|l]\s+(.*?)\s*(?:\[Karaoke\])?$"
    );
    regex!(KARAOKE_WORD, r"(?i)karaoke|คาราโอเกะ");
    let found = MEAN_KARAOKE.captures(strip(title))?;
    let (artist, song, rest) = (&found[1], &found[2], &found[3]);
    let alias = match KARAOKE_WORD.is_match(rest) {
        true => "",
        false => strip(rest),
    };
    let song = match rest.contains("คีย์ผู้หญิง") {
        true => format!("{song} (คีย์ผู้หญิง)"),
        false => song.to_owned(),
    };
    parsed(strip(&song), artist, alias)
}

/// Believe Records: `ศิลปิน - ชื่อเพลง Karaoke version`.
pub fn karaoke_version(title: &str) -> Option<Parsed> {
    regex!(
        KARAOKE_VERSION,
        r"(?i)^(.+?)\s+-\s+(.+?)\s+Karaoke version$"
    );
    let found = KARAOKE_VERSION.captures(strip(title))?;
    parsed(strip(&found[2]), strip(&found[1]), "")
}

/// Lipta's own channel, three layouts: `ทักครับ - Lipta feat. X (KARAOKE)`, `[Karaoke] Lipta - หมอกร้าย feat. X`,
/// `Lipta - ไม่คิด [Karaoke]`. A guest after the title joins the artist.
pub fn lipta(title: &str) -> Option<Parsed> {
    regex!(KARAOKE_TAG, r"(?i)\s*[\[(]\s*karaoke\s*[\])]\s*");
    regex!(GUEST, r"(?i)\s+(feat\.?|ft\.?)\s+(.+)$");
    let text = KARAOKE_TAG.replace_all(title, " ");
    let (left, right) = split_dash(strip(&text))?;
    let (artist, song) = match left.to_lowercase().contains("lipta") {
        true => (left, right),
        false => (right, left),
    };
    match GUEST.captures(&song) {
        Some(guest) => {
            let start = guest.get(0).expect("match").start();
            parsed(
                strip(&song[..start]),
                format!("{artist} feat. {}", strip(&guest[2])),
                "",
            )
        }
        None => parsed(song, artist, ""),
    }
}

/// KIA Midi (unofficial, MIDI arrangements): `ชื่อเพลง 【คาราโอเกะ】 ศิลปิน`. Key-shifted copies (【คีย์ผู้หญิง + 4】)
/// are skipped: one upload per song.
pub fn kia(title: &str) -> Option<Parsed> {
    regex!(KIA_TAG, r"\s*【\s*คาราโอเกะ\s*】\s*");
    if title.contains("คีย์") || !KIA_TAG.is_match(title) {
        return None;
    }
    let mut parts = KIA_TAG.splitn(strip(title), 2);
    let song = strip(parts.next().unwrap_or_default()).to_owned();
    let artist = squash_spaces(strip(parts.next().unwrap_or_default()));
    match song.is_empty() || artist.is_empty() {
        true => None,
        false => parsed(song, artist, ""),
    }
}

/// SINGTHAI (unofficial): `[KARAOKE] ชื่อเพลง - ศิลปิน | English` (the English title becomes the alias).
pub fn singthai(title: &str) -> Option<Parsed> {
    let text = TAG.replace_all(title, " ");
    let text = strip(&text);
    let (text, alias) = match text.split_once(" | ") {
        Some((text, alias)) => (strip(text), strip(alias)),
        None => (text, ""),
    };
    let (song, artist) = split_dash(text)?;
    parsed(song, artist, alias)
}

/// Picked titles no layout reads: written out by hand
const PICKED_NAMES: [(&str, (&str, &str)); 1] = [(
    "ฉันต้องคู่กับเธอ Room 39  | คาราโอเกะ",
    ("ฉันต้องคู่กับเธอ", "Room 39"),
)];

/// Single unofficial uploads picked by the owner, any of: `ชื่อ - ศิลปิน | คาราโอเกะ`, `ชื่อ (คาราโอเกะ)-ศิลปิน`,
/// `ศิลปิน - ชื่อ |【KARAOKE】`, `ชื่อ - ศิลปิน (คาราโอเกะ)`, `ชื่อ - ศิลปิน คาราโอเกะ`. Names are checked by hand when picked.
pub fn any_karaoke(title: &str) -> Option<Parsed> {
    regex!(BRACKETED, r"(?i)[\[(【]\s*(karaoke|คาราโอเกะ)\s*[\])】]");
    regex!(PIPE_TRAILER, r"\s*\|\s*(จอฟ้าคาราโอเกะ|คาราโอเกะ)?\s*$");
    regex!(WORD_TRAILER, r"(?i)\s+(karaoke|คาราโอเกะ)\s*$");
    regex!(PIPE, r"\s*\|\s*");
    regex!(DASH, r"\s*-\s*");
    let text = BRACKETED.replace_all(title, " ");
    let text = PIPE_TRAILER.replace_all(&text, "");
    let text = WORD_TRAILER.replace_all(strip_chars(&text, " |"), "");
    let text = PIPE.replace_all(&text, " ");
    let text = DASH.replacen(&text, 1, " - ");
    if !text.contains(" - ") {
        let picked = strip(title);
        return PICKED_NAMES
            .iter()
            .find(|(raw, _)| *raw == picked)
            .and_then(|(_, (song, artist))| parsed(*song, *artist, ""));
    }
    let (left, right) = split_dash(&squash_spaces(&text))?;
    parsed(left, right, "")
}

/// `ศิลปิน - ชื่อเพลง (Alt) |【KARAOKE】` (Like Music Studio, unofficial).
pub fn artist_first_karaoke(title: &str) -> Option<Parsed> {
    any_karaoke(title).and_then(|found| parsed(found.artist, found.title, ""))
}
