//! Rank the songbook by the labels' own view counts (metadata only; nothing is downloaded).
//!
//! cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin popularity -- [--listings FILE]
//!   --listings FILE  a `harvest_library --dump-listings` file, instead of asking YouTube again
//!   KTV_ROOT=DIR     read and write DIR/assets/... and DIR/tools/views.tsv instead of this repo's
use ktv_tools::harvest::channels::CHANNELS;
use ktv_tools::harvest::listing::list_videos;
use ktv_tools::harvest::store::{self, root, Paths};
use ktv_tools::popularity::{check_fresh, count_views, popularity_json, today, ViewHistory};
use std::collections::HashMap;
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let replay = args
        .iter()
        .position(|a| a == "--listings")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let paths = Paths::under(&root());
    let listings = match replay {
        Some(path) => store::read_listings(&path)?.into_iter().collect(),
        None => CHANNELS
            .iter()
            .map(|ch| Ok((ch.name.to_owned(), list_videos(ch)?)))
            .collect::<Result<HashMap<_, _>, String>>()?,
    };
    let mut history = match paths.views.exists() {
        true => ViewHistory::parse(
            &std::fs::read_to_string(&paths.views)
                .map_err(|e| format!("{}: {e}", paths.views.display()))?,
        )?,
        false => ViewHistory::default(),
    };
    let songs = count_views(
        &store::read_library(&paths.library)?,
        &store::read_catalog(&paths.catalog)?,
        &listings,
    );
    check_fresh(&history, &songs)?;
    let date = today();
    history.add(&date, &songs);
    let (ranking, rising) = (history.ranking(), history.rising());
    store::write(&paths.views, &history.to_tsv())?;
    store::write(
        &paths.popularity,
        &popularity_json(&date, &ranking, &rising),
    )?;
    eprintln!(
        "ranked {} of {} songs, {} rising, {} dates kept",
        ranking.len(),
        songs.len(),
        rising.len(),
        history.dates.len()
    );
    Ok(())
}
