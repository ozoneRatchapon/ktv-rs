//! The files the harvester reads and writes, in the exact layout the Python version wrote (one song per line, so a
//! re-harvest diffs as added / removed / changed songs).
use super::pipeline::OldCodes;
use super::types::{Curated, LibraryChannel, Listed, Row};
use indexmap::IndexMap;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where the songbook lives: `KTV_ROOT`, or this repository
pub fn root() -> PathBuf {
    std::env::var_os("KTV_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
        })
}

pub struct Paths {
    pub catalog: PathBuf,
    pub library: PathBuf,
    /// karaoke video id -> original-vocal guide (`match_mv`)
    pub guides: PathBuf,
    /// Songs with only an official MV (`mv_songs`)
    pub mv_songs: PathBuf,
    /// {"code": "youtube id it belonged to"}
    pub retired: PathBuf,
    /// Keypad codes, most viewed first (`popularity`)
    pub popularity: PathBuf,
    /// The last weeks' view counts per code (`popularity`)
    pub views: PathBuf,
}

impl Paths {
    pub fn under(root: &Path) -> Self {
        Self {
            catalog: root.join("assets").join("catalog.json"),
            library: root.join("assets").join("library.json"),
            guides: root.join("assets").join("mv_guides.json"),
            mv_songs: root.join("assets").join("mv_songs.json"),
            retired: root.join("tools").join("retired_codes.json"),
            popularity: root.join("assets").join("popularity.json"),
            views: root.join("tools").join("views.tsv"),
        }
    }
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn read_catalog(path: &Path) -> Result<Vec<Curated>, String> {
    let songs = read_json(path)?;
    let field = |song: &Value, key: &str| {
        song.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    Ok(songs
        .as_array()
        .ok_or_else(|| format!("{}: not a list", path.display()))?
        .iter()
        .map(|song| Curated {
            code: field(song, "code").parse().ok(),
            youtube_id: field(song, "youtube_id"),
            title: field(song, "title"),
            artist: field(song, "artist"),
        })
        .collect())
}

pub fn read_library(path: &Path) -> Result<Vec<LibraryChannel>, String> {
    let library = read_json(path)?;
    let channels = library["channels"]
        .as_array()
        .ok_or_else(|| format!("{}: no channels", path.display()))?;
    channels
        .iter()
        .map(|ch| {
            let songs = ch["songs"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            Ok(LibraryChannel {
                name: ch["name"].as_str().unwrap_or_default().to_owned(),
                intro_skip_secs: ch["intro_skip_secs"].as_u64().unwrap_or_default(),
                genre: ch.get("genre").and_then(Value::as_str).map(str::to_owned),
                unofficial: ch
                    .get("unofficial")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
                mv: ch.get("mv").and_then(Value::as_bool).unwrap_or_default(),
                genres: ch
                    .get("genres")
                    .and_then(Value::as_object)
                    .map(|g| {
                        g.iter()
                            .map(|(vid, genre)| (vid.clone(), genre.clone()))
                            .collect()
                    })
                    .unwrap_or_default(),
                songs: songs
                    .iter()
                    .map(|row| {
                        Row::from_json(row)
                            .ok_or_else(|| format!("{}: bad row {row}", path.display()))
                    })
                    .collect::<Result<_, String>>()?,
            })
        })
        .collect()
}

/// tools/retired_codes.json: code -> youtube id
pub fn read_retired(path: &Path) -> Result<BTreeMap<u32, String>, String> {
    let codes = read_json(path)?;
    let object = codes
        .as_object()
        .ok_or_else(|| format!("{}: not an object", path.display()))?;
    object
        .iter()
        .map(|(code, vid)| {
            let code = code
                .parse::<u32>()
                .map_err(|e| format!("{}: {code}: {e}", path.display()))?;
            Ok((code, vid.as_str().unwrap_or_default().to_owned()))
        })
        .collect()
}

/// A returning video gets its retired code back; the previous library wins otherwise
pub fn old_codes(retired: &BTreeMap<u32, String>, previous: &[LibraryChannel]) -> OldCodes {
    let mut codes: OldCodes = retired
        .iter()
        .map(|(code, vid)| (vid.clone(), *code))
        .collect();
    codes.extend(
        previous
            .iter()
            .flat_map(|ch| ch.songs.iter().map(|row| (row.vid.clone(), row.code))),
    );
    codes
}

pub fn read_guides(path: &Path) -> Result<Vec<(String, Value)>, String> {
    match read_json(path)? {
        Value::Object(guides) => Ok(guides.into_iter().collect()),
        _ => Err(format!("{}: not an object", path.display())),
    }
}

fn compact(value: &impl serde::Serialize) -> String {
    serde_json::to_string(value).expect("JSON values serialize")
}

fn row_json(row: &Row) -> String {
    compact(&(
        &row.vid,
        row.code,
        row.secs,
        &row.title,
        &row.artist,
        &row.alias,
    ))
}

/// assets/library.json: one song (and one per-song genre) per line
pub fn library_json(library: &[LibraryChannel]) -> String {
    let channels: Vec<String> = library
        .iter()
        .map(|ch| {
            let mut head = format!(
                "  {{\"name\":{},\"intro_skip_secs\":{}",
                compact(&ch.name),
                ch.intro_skip_secs
            );
            if ch.unofficial {
                head.push_str(",\"unofficial\":true");
            }
            if ch.mv {
                head.push_str(",\"mv\":true");
            }
            if let Some(genre) = ch.genre.as_deref().filter(|g| !g.is_empty()) {
                head.push_str(&format!(",\"genre\":{}", compact(&genre)));
            }
            if !ch.genres.is_empty() {
                let mut genres: Vec<&(String, Value)> = ch.genres.iter().collect();
                genres.sort_by(|a, b| a.0.cmp(&b.0));
                let lines: Vec<String> = genres
                    .iter()
                    .map(|(vid, g)| format!("    {}:{}", compact(vid), compact(g)))
                    .collect();
                head.push_str(&format!(",\"genres\":{{\n{}\n  }}", lines.join(",\n")));
            }
            let rows: Vec<String> = ch
                .songs
                .iter()
                .map(|row| format!("    {}", row_json(row)))
                .collect();
            format!("{head},\"songs\":[\n{}\n  ]}}", rows.join(",\n"))
        })
        .collect();
    format!("{{\"channels\":[\n{}\n]}}\n", channels.join(",\n"))
}

/// assets/mv_guides.json (`match_mv` writes the same layout): one song per line
pub fn guides_json(guides: &[(String, Value)]) -> String {
    let rows: Vec<String> = guides
        .iter()
        .map(|(vid, guide)| format!("  {}: {}", compact(vid), compact(guide)))
        .collect();
    format!("{{\n{}\n}}\n", rows.join(",\n"))
}

/// tools/retired_codes.json, as Python's `json.dumps(..., indent=0)` wrote it
pub fn retired_json(retired: &BTreeMap<u32, String>) -> String {
    match retired.is_empty() {
        true => "{}\n".to_owned(),
        false => {
            let rows: Vec<String> = retired
                .iter()
                .map(|(code, vid)| format!("{}: {}", compact(&code.to_string()), compact(vid)))
                .collect();
            format!("{{\n{}\n}}\n", rows.join(",\n"))
        }
    }
}

/// A listing file (`--dump-listings`): channel name -> videos in listing order
pub fn read_listings(path: &Path) -> Result<IndexMap<String, Vec<Listed>>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut by_channel: IndexMap<String, Vec<Listed>> = IndexMap::new();
    for line in text.lines() {
        let mut cells = line.splitn(5, '\t');
        let (Some(name), Some(vid), Some(secs), Some(title)) =
            (cells.next(), cells.next(), cells.next(), cells.next())
        else {
            return Err(format!("{}: bad line {line:?}", path.display()));
        };
        let secs = secs
            .parse()
            .map_err(|e| format!("{}: {secs}: {e}", path.display()))?;
        by_channel.entry(name.to_owned()).or_default().push(Listed {
            vid: vid.to_owned(),
            secs,
            title: title.to_owned(),
            views: cells.next().and_then(|v| v.parse().ok()),
        });
    }
    Ok(by_channel)
}

/// One listing line, as `read_listings` reads it back
pub fn listing_line(channel: &str, item: &Listed) -> String {
    let views = item.views.map_or_else(String::new, |n| format!("\t{n}"));
    format!(
        "{channel}\t{}\t{}\t{}{views}\n",
        item.vid, item.secs, item.title
    )
}
