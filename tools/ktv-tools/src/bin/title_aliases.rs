//! Search aliases from the official karaoke video titles (see `ktv_tools::aliases`).
//!
//! Usage: title_aliases           (print proposed aliases)
//!        title_aliases --write   (store them in assets/catalog.json, keeping its format)
use ktv_tools::{aliases, assets, oembed, pool};
use serde_json::{Map, Value};
use std::process::ExitCode;

fn run(write: bool) -> Result<(), String> {
    let catalog: Vec<Map<String, Value>> = assets::load("catalog.json")?;
    let titles = pool::par_map(&catalog, 8, |song| {
        let video_id = song
            .get("youtube_id")
            .and_then(Value::as_str)
            .ok_or("song without youtube_id")?;
        oembed::video_title(video_id)
    });
    let mut updated = Vec::with_capacity(catalog.len());
    for (song, title) in catalog.iter().zip(titles) {
        let song_title = song
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let code = song.get("code").and_then(Value::as_str).unwrap_or_default();
        let found = aliases::aliases_for(song_title, &title?);
        match found.is_empty() {
            true => println!("{code}  {song_title}  ->  -"),
            false => println!("{code}  {song_title}  ->  {found:?}"),
        }
        updated.push(Value::Object(aliases::with_aliases(song, &found)));
    }
    if write {
        let with = updated
            .iter()
            .filter(|s| s.get("aliases").is_some())
            .count();
        let path = assets::assets_dir().join("catalog.json");
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(&updated).map_err(|e| e.to_string())? + "\n";
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| e.to_string())?;
        println!("wrote {with} songs with aliases");
    }
    Ok(())
}

fn main() -> ExitCode {
    let write = std::env::args().skip(1).any(|arg| arg == "--write");
    match run(write) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
