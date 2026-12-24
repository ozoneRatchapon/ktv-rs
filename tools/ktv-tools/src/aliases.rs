//! Search aliases from the official karaoke video titles, so "rak mai wai" finds "รักไม่ไหวแล้วโว้ย".
//!
//! GMM Karaoke titles carry the channel's own romanisation in parentheses, e.g.
//! "คาราโอเกะ รักไม่ไหวแล้วโว้ย (Rak-Mai-Wai-Laew-Voi) - ...". Only Latin-letter parentheses that are not
//! already part of the song title become an alias ("Rak Mai Wai Laew Voi").
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::OnceLock;

fn romanised() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\(([A-Za-z][A-Za-z' -]*[A-Za-z])\)").expect("valid regex"))
}

fn letters(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn aliases_for(song_title: &str, video_title: &str) -> Vec<String> {
    let song_letters = letters(song_title);
    let mut found: Vec<String> = Vec::new();
    for capture in romanised().captures_iter(video_title) {
        let alias = capture[1]
            .replace('-', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !song_letters.contains(&letters(&alias)) && !found.contains(&alias) {
            found.push(alias);
        }
    }
    found
}

/// Same key order as `Song` in src/types.rs: aliases right after artist, omitted when empty.
pub fn with_aliases(song: &Map<String, Value>, aliases: &[String]) -> Map<String, Value> {
    let mut out = Map::new();
    for (key, value) in song {
        if key == "aliases" {
            continue;
        }
        out.insert(key.clone(), value.clone());
        if key == "artist" && !aliases.is_empty() {
            out.insert(
                "aliases".into(),
                aliases.iter().cloned().map(Value::from).collect(),
            );
        }
    }
    out
}
