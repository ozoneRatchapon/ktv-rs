//! One run of `mv_songs`: list the labels' channels, keep what the songbook lacks, write assets/mv_songs.json.
use super::listing::listing;
use super::matching::normalize;
use super::run::{original_channels, statuses};
use super::songs::{assign, missing, Known, Order, CHANNEL};
use crate::harvest::store::{self, Paths};
use crate::harvest::types::{LibraryChannel, Row};
use crate::types::LinkStatus;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Other labels' own channels (their karaoke is in the library too, or they have none)
const LABELS: &[(&str, &str, Order)] = &[
    (
        "mv_rsmusic",
        "https://www.youtube.com/channel/UC8GkZ5dlOrw-yN_nkOAIzPA/videos",
        Order::Colon,
    ),
    (
        "mv_smallroom",
        "https://www.youtube.com/channel/UC1T-ZwcYVQB6EpqOQD10tmw/videos",
        Order::ArtistFirst,
    ),
    (
        "mv_whattheduck",
        "https://www.youtube.com/channel/UCkKeG3Vz6R0JZowsYE2hMHQ/videos",
        Order::ArtistFirst,
    ),
    (
        "mv_spicydisc",
        "https://www.youtube.com/@spicydisc/videos",
        Order::ArtistFirst,
    ),
    (
        "mv_loveis",
        "https://www.youtube.com/channel/UCrNFXmtWRFgbMHYJpjS3_0g/videos",
        Order::ArtistFirst,
    ),
    (
        "mv_tero",
        "https://www.youtube.com/channel/UC8B2ycLfajO3h0_ked1qcXQ/videos",
        Order::ArtistFirst,
    ),
    (
        "mv_boxx",
        "https://www.youtube.com/channel/UCk-hrmSLwSsp4OE_s5f1_Sg/videos",
        Order::TitleFirst,
    ),
];

pub struct Options {
    /// Reuse/store the channel listings here
    pub cache: Option<PathBuf>,
    pub check_embed: bool,
}

pub fn run(root: &Path, options: &Options) -> Result<(), String> {
    let paths = Paths::under(root);
    let library = store::read_library(&paths.library)?;
    let catalog = store::read_catalog(&paths.catalog)?;
    let previous: Vec<Row> = match paths.mv_songs.exists() {
        true => store::read_library(&paths.mv_songs)?
            .into_iter()
            .flat_map(|ch| ch.songs)
            .collect(),
        false => Vec::new(),
    };
    let mut retired = store::read_retired(&paths.retired)?;

    let (mut known, mut artists) = (Known::default(), HashSet::new());
    let mut used: HashSet<String> = HashSet::new();
    let songs = library
        .iter()
        .flat_map(|ch| {
            let intro = u32::try_from(ch.intro_skip_secs).unwrap_or_default();
            ch.songs
                .iter()
                .map(move |r| (&r.vid, &r.title, &r.artist, r.secs.saturating_sub(intro)))
        })
        .chain(
            catalog
                .iter()
                .map(|s| (&s.youtube_id, &s.title, &s.artist, 0)),
        );
    for (vid, title, artist, secs) in songs {
        known.add(title, artist, secs);
        artists.insert(normalize(artist));
        used.insert(vid.clone());
    }
    for (_, guide) in store::read_guides(&paths.guides)? {
        used.extend(
            guide
                .get("video_id")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
        );
    }

    let channels = original_channels()
        .map(|(name, url)| (name, url, Order::TitleFirst))
        .chain(LABELS.iter().copied());
    let mut listings = Vec::new();
    for (name, url, order) in channels {
        listings.push((order, listing(name, url, options.cache.as_deref())?));
    }
    let found = missing(&listings, &known, &artists, &used);
    let ids: Vec<&str> = found.iter().map(|s| s.vid.as_str()).collect();
    let before: HashSet<&str> = previous.iter().map(|r| r.vid.as_str()).collect();
    let status = statuses(&ids, options.check_embed);
    let playable: Vec<_> = found
        .iter()
        .zip(&status)
        .filter(|(song, status)| match status {
            LinkStatus::Ok => true,
            LinkStatus::Dead(_) => false,
            // Network trouble: an old song stays, a new one waits for the next run
            LinkStatus::Unreachable => before.contains(song.vid.as_str()),
        })
        .map(|(song, _)| song.clone())
        .collect();
    let (rows, left) = assign(&playable, &previous, &retired)?;
    let added = rows
        .iter()
        .filter(|r| !before.contains(r.vid.as_str()))
        .count();
    eprintln!(
        "{} videos listed, {} songs without karaoke, {} play here: {} songs (+{added} / -{})",
        listings.iter().map(|(_, e)| e.len()).sum::<usize>(),
        found.len(),
        playable.len(),
        rows.len(),
        left.len()
    );
    retired.retain(|_, vid| !rows.iter().any(|r| r.vid == *vid));
    retired.extend(left);
    let channel = LibraryChannel {
        name: CHANNEL.to_owned(),
        intro_skip_secs: 0,
        genre: None,
        unofficial: false,
        mv: true,
        genres: Vec::new(),
        songs: rows,
    };
    store::write(&paths.mv_songs, &store::library_json(&[channel]))?;
    store::write(&paths.retired, &store::retired_json(&retired))
}
