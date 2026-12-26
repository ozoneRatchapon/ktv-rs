//! One harvest run: read the songbook, list every channel, write library, guides and retired codes.
use super::channels::CHANNELS;
use super::listing::list_videos;
use super::pipeline::{
    check_shrink, drop_covered, harvest, keep_genres, prune_guides, retire_codes, Previous,
};
use super::store::{self, Paths};
use super::types::{Listed, Row};
use crate::types::LinkStatus;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;

/// Where the listings come from
pub enum Source {
    YouTube,
    /// A `--dump-listings` file, replayed (to compare with another run, or test without the network)
    Replay(PathBuf),
}

pub struct Options {
    pub source: Source,
    /// Also write what was listed
    pub dump: Option<PathBuf>,
    pub check_embed: bool,
}

pub fn run(paths: &Paths, options: &Options) -> Result<(), String> {
    let curated = store::read_catalog(&paths.catalog)?;
    let curated_ids: HashSet<String> = curated.iter().map(|s| s.youtube_id.clone()).collect();
    let mut retired = match paths.retired.exists() {
        true => store::read_retired(&paths.retired)?,
        false => BTreeMap::new(),
    };
    let previous = match paths.library.exists() {
        true => store::read_library(&paths.library)?,
        false => Vec::new(),
    };
    let old_codes = store::old_codes(&retired, &previous);
    let old_rows: HashMap<&str, HashMap<String, Row>> = previous
        .iter()
        .map(|ch| {
            (
                ch.name.as_str(),
                ch.songs
                    .iter()
                    .map(|row| (row.vid.clone(), row.clone()))
                    .collect(),
            )
        })
        .collect();
    let replay = match &options.source {
        Source::Replay(path) => Some(store::read_listings(path)?),
        Source::YouTube => None,
    };
    let mut dump = match &options.dump {
        Some(path) => {
            Some(std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?)
        }
        None => None,
    };
    let embed: &(dyn Fn(&str) -> LinkStatus + Sync) = &crate::oembed::status;
    let mut library = Vec::with_capacity(CHANNELS.len());
    for channel in CHANNELS {
        let listed: Vec<Listed> = match &replay {
            Some(replay) => replay.get(channel.name).cloned().unwrap_or_default(),
            None => list_videos(channel)?,
        };
        if let Some(file) = dump.as_mut() {
            let lines: String = listed
                .iter()
                .map(|item| store::listing_line(channel.name, item))
                .collect();
            file.write_all(lines.as_bytes())
                .map_err(|e| format!("dump: {e}"))?;
        }
        let previous_for = Previous {
            curated_ids: &curated_ids,
            old_codes: &old_codes,
            old_rows: old_rows.get(channel.name),
        };
        library.push(
            harvest(
                channel,
                &listed,
                &previous_for,
                options.check_embed.then_some(embed),
            )
            .map_err(|e| e.to_string())?,
        );
    }
    for ch in &library {
        check_shrink(
            &ch.name,
            old_rows.get(ch.name.as_str()).map_or(0, HashMap::len),
            ch.songs.len(),
        )
        .map_err(|e| e.to_string())?;
    }
    drop_covered(&mut library, &curated);
    let old_genres: HashMap<&str, &[(String, serde_json::Value)]> = previous
        .iter()
        .map(|ch| (ch.name.as_str(), ch.genres.as_slice()))
        .collect();
    for ch in library.iter_mut() {
        let old = old_genres
            .get(ch.name.as_str())
            .copied()
            .unwrap_or_default();
        keep_genres(ch, old);
    }
    let library_text = store::library_json(&library);
    store::write(&paths.library, &library_text)?;
    // Guides for songs that are gone go too
    if paths.guides.exists() {
        let (kept, gone) = prune_guides(store::read_guides(&paths.guides)?, &library, &curated);
        if gone > 0 {
            store::write(&paths.guides, &store::guides_json(&kept))?;
            eprintln!("assets/mv_guides.json: {gone} guides of songs no longer listed dropped");
        }
    }
    retire_codes(&old_codes, &library, &mut retired);
    store::write(&paths.retired, &store::retired_json(&retired))?;
    let total: usize = library.iter().map(|ch| ch.songs.len()).sum();
    eprintln!(
        "wrote {total} songs to assets/library.json ({} KB), {} retired codes",
        library_text.len() / 1024,
        retired.len()
    );
    Ok(())
}
