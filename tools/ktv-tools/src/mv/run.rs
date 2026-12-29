//! One run: match the most-watched songs, write tools/mv_candidates.json (every match, for review), tag genres in
//! assets/library.json and merge assets/mv_guides.json.
//!
//! An MV's timing (offset / rate) is not measured (that needs the audio, which YouTube's terms rule out), so MV
//! candidates start unchecked: a curator lines each one up by ear in the app's Guide Timing Tools.
use super::audio::{self, Found, Song};
use super::guides::{merge, Checked};
use super::listing::listing;
use super::matching::{kind_of, Pool, Video, Wanted};
use crate::harvest::channels::CHANNELS;
use crate::harvest::store::{self, Paths};
use crate::harvest::types::{LibraryChannel, Row};
use crate::pool::par_map;
use crate::types::LinkStatus;
use serde::Serialize;
use serde_json::{ser::PrettyFormatter, Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// A karaoke channel and the official channels of the labels whose songs it carries
struct Source {
    name: &'static str,
    karaoke: (&'static str, &'static str),
    originals: &'static [(&'static str, &'static str)],
    /// Its videos are a fixed intro + the studio recording, so official audio can be auto-timed
    timed_by_audio: bool,
}

const SOURCES: &[Source] = &[Source {
    name: "GMM Karaoke",
    karaoke: (
        "karaoke_gmm",
        "https://www.youtube.com/channel/UCHmKRqvKPYVx23RJ8uF6AtA/videos",
    ),
    originals: &[
        ("mv_gmmgrammy", "https://www.youtube.com/@GMMGrammy/videos"),
        ("mv_genierock", "https://www.youtube.com/@genierock/videos"),
        (
            "mv_grammygold",
            "https://www.youtube.com/channel/UCFWsjsN53Sqvg2pWhSFmWBQ/videos",
        ),
        // GMM sub-labels, found by searching the songs the three above missed
        (
            "mv_genelab",
            "https://www.youtube.com/channel/UCiJcM95iuhvQoGkmz30eV1w/videos",
        ),
        (
            "mv_whitemusic",
            "https://www.youtube.com/channel/UCNdqGgAK2u-EucN4IAIqP7Q/videos",
        ),
        (
            "mv_werecords",
            "https://www.youtube.com/channel/UCpvy4PMVogmhpE8jVjC9m_Q/videos",
        ),
    ],
    timed_by_audio: true,
}];

pub struct Options {
    /// How many of the most-watched songs to match
    pub top: usize,
    /// Reuse/store the channel listings (and audio lookups) here
    pub cache: Option<PathBuf>,
    pub check_embed: bool,
}

#[derive(Serialize)]
struct Stats {
    top: usize,
    matched: usize,
    embeddable: usize,
    mv_pool: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    official_audio: Option<usize>,
}

#[derive(Serialize)]
struct Candidate {
    karaoke_id: String,
    code: u32,
    title: String,
    artist: String,
    karaoke_views: u64,
    karaoke_secs: u32,
    video_id: String,
    video_title: String,
    video_channel: String,
    video_kind: &'static str,
    video_views: u64,
    video_secs: u32,
}

#[derive(Serialize)]
struct Report {
    stats: Map<String, Value>,
    candidates: Vec<Candidate>,
}

fn wanted(row: &Row) -> Wanted {
    Wanted {
        title: row.title.clone(),
        artist: row.artist.clone(),
        secs: row.secs,
    }
}

/// The labels' own channels, as (listing name, url)
pub(super) fn original_channels() -> impl Iterator<Item = (&'static str, &'static str)> {
    SOURCES.iter().flat_map(|s| s.originals.iter().copied())
}

fn originals(source: &Source, cache: Option<&Path>) -> Result<Pool, String> {
    let mut videos = Vec::new();
    for (name, url) in source.originals {
        videos.extend(listing(name, url, cache)?.into_iter().filter_map(|e| {
            let kind = kind_of(&e.title)?;
            Some(Video {
                id: e.id,
                views: e.views,
                secs: e.secs,
                title: e.title,
                channel: (*name).to_owned(),
                kind,
            })
        }));
    }
    Ok(Pool::new(videos))
}

/// Whether each video still plays in the app (`Unreachable` = network trouble: unknown)
pub(super) fn statuses(ids: &[&str], check: bool) -> Vec<LinkStatus> {
    match check {
        true => par_map(ids, 16, |id| crate::oembed::status(id)),
        false => vec![LinkStatus::Ok; ids.len()],
    }
}

/// One source channel: its candidates, stats and what it checked
fn match_channel(
    source: &Source,
    channel: &LibraryChannel,
    pool: &Pool,
    options: &Options,
) -> Result<(Vec<Candidate>, Stats, Checked), String> {
    let cache = options.cache.as_deref();
    let views: HashMap<String, u64> = listing(source.karaoke.0, source.karaoke.1, cache)?
        .into_iter()
        .map(|e| (e.id, e.views))
        .collect();
    let views_of = |row: &Row| views.get(&row.vid).copied().unwrap_or(0);
    let mut picked: Vec<&Row> = channel.songs.iter().collect();
    picked.sort_by_key(|row| std::cmp::Reverse(views_of(row)));
    picked.truncate(options.top);
    let matched: Vec<(&Row, &Video)> = picked
        .iter()
        .filter_map(|row| pool.best(&wanted(row)).map(|video| (*row, video)))
        .collect();
    let ids: Vec<&str> = matched.iter().map(|(_, v)| v.id.as_str()).collect();
    let playable = statuses(&ids, options.check_embed);
    let mut checked: BTreeSet<String> = picked.iter().map(|row| row.vid.clone()).collect();
    for ((row, _), status) in matched.iter().zip(&playable) {
        if *status == LinkStatus::Unreachable {
            checked.remove(&row.vid);
        }
    }
    let candidates: Vec<Candidate> = matched
        .iter()
        .zip(&playable)
        .filter(|(_, status)| **status == LinkStatus::Ok)
        .map(|((row, video), _)| Candidate {
            karaoke_id: row.vid.clone(),
            code: row.code,
            title: row.title.clone(),
            artist: row.artist.clone(),
            karaoke_views: views_of(row),
            karaoke_secs: row.secs,
            video_id: video.id.clone(),
            video_title: video.title.clone(),
            video_channel: video.channel.clone(),
            video_kind: video.kind.name(),
            video_views: video.views,
            video_secs: video.secs,
        })
        .collect();
    let embeddable_count = candidates.len();
    let stats = |found: &Found| Stats {
        top: picked.len(),
        matched: matched.len(),
        embeddable: embeddable_count,
        mv_pool: pool.len(),
        official_audio: source
            .timed_by_audio
            .then(|| found.values().flatten().count()),
    };
    let mut found = Found::new();
    if source.timed_by_audio {
        let songs: Vec<Song> = picked
            .iter()
            .map(|row| Song {
                id: row.vid.clone(),
                title: row.title.clone(),
                artist: row.artist.clone(),
                alias: row.alias.clone(),
                secs: row.secs,
            })
            .collect();
        let path = cache.map(|dir| dir.join(format!("audio_{}.json", source.karaoke.0)));
        found = audio::find_all(
            &songs,
            path.as_deref(),
            6,
            audio::MAX_FAILED_IN_A_ROW,
            &audio::find,
        )?;
        let tracks: Vec<&str> = found.values().flatten().map(String::as_str).collect();
        let status: HashMap<String, LinkStatus> = tracks
            .iter()
            .map(|id| (*id).to_owned())
            .zip(statuses(&tracks, options.check_embed))
            .collect();
        // a track that could not be checked stays undecided; one that no longer embeds counts as no track
        found.retain(|_, track| {
            track
                .as_ref()
                .is_none_or(|id| status[id] != LinkStatus::Unreachable)
        });
        for track in found.values_mut() {
            if track
                .as_ref()
                .is_some_and(|id| status[id] != LinkStatus::Ok)
            {
                *track = None;
            }
        }
    }
    let stats = stats(&found);
    let suggestions = candidates
        .iter()
        .map(|c| (c.karaoke_id.clone(), c.video_id.clone()))
        .collect();
    let decided = Checked {
        songs: checked,
        suggestions,
        audio: found,
    };
    Ok((candidates, stats, decided))
}

fn report_json(report: &Report) -> Result<String, String> {
    let mut out = Vec::new();
    let mut serializer =
        serde_json::Serializer::with_formatter(&mut out, PrettyFormatter::with_indent(b" "));
    report
        .serialize(&mut serializer)
        .map_err(|e| e.to_string())?;
    out.push(b'\n');
    String::from_utf8(out).map_err(|e| e.to_string())
}

pub fn run(root: &Path, options: &Options) -> Result<(), String> {
    let paths = Paths::under(root);
    let mut library = store::read_library(&paths.library)?;
    let mut report = Report {
        stats: Map::new(),
        candidates: Vec::new(),
    };
    let mut checked = Checked::default();
    let mut pools: Vec<(&str, Pool)> = Vec::new();
    for channel in &library {
        let Some(source) = SOURCES.iter().find(|s| s.name == channel.name) else {
            continue;
        };
        let pool = originals(source, options.cache.as_deref())?;
        let (candidates, stats, decided) = match_channel(source, channel, &pool, options)?;
        report.stats.insert(
            channel.name.clone(),
            serde_json::to_value(stats).map_err(|e| e.to_string())?,
        );
        report.candidates.extend(candidates);
        checked.songs.extend(decided.songs);
        checked.suggestions.extend(decided.suggestions);
        checked.audio.extend(decided.audio);
        pools.push((source.name, pool));
    }
    store::write(
        &root.join("tools").join("mv_candidates.json"),
        &report_json(&report)?,
    )?;
    // Tag every library song (not only the most-watched) with its label's genre
    for channel in library.iter_mut() {
        channel.genre = CHANNELS
            .iter()
            .find(|c| c.name == channel.name)
            .and_then(|c| c.genre)
            .map(str::to_owned);
        let Some((_, pool)) = pools.iter().find(|(name, _)| *name == channel.name) else {
            continue;
        };
        channel.genres = channel
            .songs
            .iter()
            .filter_map(|row| {
                pool.genre(&wanted(row))
                    .map(|g| (row.vid.clone(), Value::from(g)))
            })
            .collect();
        eprintln!("{}: genre for {} songs", channel.name, channel.genres.len());
    }
    store::write(&paths.library, &store::library_json(&library))?;
    let guides = match paths.guides.exists() {
        true => store::read_guides(&paths.guides)?,
        false => Vec::new(),
    };
    let merged = merge(&guides, &checked);
    store::write(&paths.guides, &store::guides_json(&merged))?;
    let auto = merged
        .iter()
        .filter(|(_, g)| g.get("auto").is_some())
        .count();
    let hand = merged
        .iter()
        .filter(|(_, g)| g.get("auto").is_none() && g.get("offset_secs").is_some())
        .count();
    eprintln!(
        "{} assets/mv_guides.json: {} songs, {hand} hand-timed, {auto} auto-timed (official audio)",
        Value::Object(report.stats),
        merged.len()
    );
    Ok(())
}
