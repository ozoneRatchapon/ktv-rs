//! Python string semantics the harvester's names depend on (tools/harvest_library.py was the first version, and a
//! song's key, hence its keypad code, must come out the same).
use regex::Regex;
use std::sync::LazyLock;

/// A regex compiled once. Patterns are constants, so a bad one is a programming error.
pub fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}"))
}

/// Python's `str.isspace()`: Unicode White_Space plus the four ASCII separators `\x1c`..`\x1f`.
pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// `str.strip()`
pub fn strip(text: &str) -> &str {
    text.trim_matches(is_py_space)
}

/// `str.strip(chars)`
pub fn strip_chars<'a>(text: &'a str, chars: &str) -> &'a str {
    text.trim_matches(|c| chars.contains(c))
}

/// `str.lstrip(chars)`
pub fn lstrip_chars<'a>(text: &'a str, chars: &str) -> &'a str {
    text.trim_start_matches(|c| chars.contains(c))
}

/// `str.title()`: a letter after a cased letter goes lower case, any other letter upper case.
pub fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut after_cased = false;
    for c in text.chars() {
        match after_cased {
            true => out.extend(c.to_lowercase()),
            false => out.extend(c.to_uppercase()),
        }
        after_cased = c.is_lowercase() || c.is_uppercase();
    }
    out
}

/// Python's `\W+`: anything but a letter, a number or `_`. Thai vowel and tone marks are not letters there (they are
/// marks), so `re.sub(r"\W+", "", "ที่รัก")` is "ทรก"; song keys were always made that way.
static NON_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[^\p{L}\p{N}_]+"));

/// `re.sub(r"\W+", "", text.lower())`
pub fn word_chars_lower(text: &str) -> String {
    NON_WORD.replace_all(&text.to_lowercase(), "").into_owned()
}

/// `re.sub(r"\s+", " ", text)`
pub fn squash_spaces(text: &str) -> String {
    static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
    SPACES.replace_all(text, " ").into_owned()
}

/// The first `(?<=\S)\s+-(?=[^\s-])|(?<=[^\s-])-\s+(?=\S)` in `text` made " - " (the regex crate has no
/// lookaround): "ชื่อ -ศิลปิน" and "ชื่อ- ศิลปิน" become "ชื่อ - ศิลปิน".
pub fn loose_dash_once(text: &str) -> String {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|&(_, c)| c);
    let byte = |i: usize| chars.get(i).map_or(text.len(), |&(b, _)| b);
    for i in 1..chars.len() {
        let before = chars[i - 1].1;
        let current = chars[i].1;
        // `\s+-(?=[^\s-])` after a non-space
        if is_py_space(current) && !is_py_space(before) {
            let mut j = i;
            while at(j).is_some_and(is_py_space) {
                j += 1;
            }
            if at(j) == Some('-') && at(j + 1).is_some_and(|c| !is_py_space(c) && c != '-') {
                return format!("{} - {}", &text[..byte(i)], &text[byte(j + 1)..]);
            }
        }
        // `-\s+(?=\S)` after a character that is neither a space nor a dash
        if current == '-' && !is_py_space(before) && before != '-' {
            let mut k = i + 1;
            while at(k).is_some_and(is_py_space) {
                k += 1;
            }
            if k > i + 1 && at(k).is_some_and(|c| !is_py_space(c)) {
                return format!("{} - {}", &text[..byte(i)], &text[byte(k)..]);
            }
        }
    }
    text.to_owned()
}

/// `text.split(" - ", 1)`, both sides stripped, when the text has the separator.
pub fn split_dash(text: &str) -> Option<(String, String)> {
    text.split_once(" - ")
        .map(|(left, right)| (strip(left).to_owned(), strip(right).to_owned()))
}
