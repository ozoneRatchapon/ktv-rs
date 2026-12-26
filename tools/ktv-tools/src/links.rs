use crate::types::{CatalogSong, Library, Link, LinkKind, LinkStatus, MvGuide};
use serde_json::Map;
use std::collections::HashMap;

/// Every video the app can play: the curated catalog (karaoke + guide), the full library's karaoke videos
/// and the official videos in mv_guides.json (only those whose karaoke video is in the library).
pub fn all_links(
    catalog: &[CatalogSong],
    library: &Library,
    mv_guides: &Map<String, serde_json::Value>,
) -> Vec<Link> {
    let link = |code: &str, title: &str, artist: &str, kind, video_id: &str| Link {
        code: code.to_owned(),
        title: title.to_owned(),
        artist: artist.to_owned(),
        kind,
        video_id: video_id.to_owned(),
    };
    let mut links: Vec<Link> = catalog
        .iter()
        .map(|s| {
            link(
                &s.code,
                &s.title,
                &s.artist,
                LinkKind::Karaoke,
                &s.youtube_id,
            )
        })
        .collect();
    links.extend(catalog.iter().filter_map(|s| {
        s.guide
            .as_ref()
            .map(|g| link(&s.code, &s.title, &s.artist, LinkKind::Guide, &g.video_id))
    }));
    // Later channels win a duplicate video id, like the dict the Python tool built; first position is kept
    let mut order: Vec<&str> = Vec::new();
    let mut by_video: HashMap<&str, Link> = HashMap::new();
    for row in library.channels.iter().flat_map(|c| &c.songs) {
        if by_video
            .insert(
                &row.0,
                link(
                    &row.1.to_string(),
                    &row.3,
                    &row.4,
                    LinkKind::Library,
                    &row.0,
                ),
            )
            .is_none()
        {
            order.push(&row.0);
        }
    }
    links.extend(order.iter().map(|vid| by_video[vid].clone()));
    for (vid, value) in mv_guides {
        let (Some(song), Ok(guide)) = (
            by_video.get(vid.as_str()),
            serde_json::from_value::<MvGuide>(value.clone()),
        ) else {
            continue;
        };
        links.push(Link {
            kind: LinkKind::Mv,
            video_id: guide.video_id,
            ..song.clone()
        });
    }
    links
}

const FIX_HINT: &str = "\nFix: **karaoke / guide** — replace the video in `assets/catalog.json` (guide: re-time it with the \
in-app Guide Timing Tools and paste its Copy JSON, or remove `guide` so the song falls back to karaoke \
audio). **library** — re-run `cargo run --release --bin harvest_library` (it drops videos that no longer embed; \
their codes are retired). **mv** — re-run `cargo run --release --bin match_mv` (a timed entry must be removed \
or re-timed by hand in `assets/mv_guides.json`).";

/// The Markdown report on stdout (what link-rot.yml turns into an issue body).
pub fn render_report(links: &[Link], statuses: &[LinkStatus]) -> String {
    let dead: Vec<(&Link, u16)> = links
        .iter()
        .zip(statuses)
        .filter_map(|(link, status)| match status {
            LinkStatus::Dead(code) => Some((link, *code)),
            _ => None,
        })
        .collect();
    let unknown = statuses
        .iter()
        .filter(|s| **s == LinkStatus::Unreachable)
        .count();
    let ok = links.len() - dead.len() - unknown;
    let mut out = format!(
        "Checked {} videos: {ok} ok, {} dead, {unknown} unreachable\n",
        links.len(),
        dead.len()
    );
    if dead.is_empty() {
        return out;
    }
    out.push_str("\n| Code | Song | Kind | Video | Status |\n| --- | --- | --- | --- | --- |\n");
    for (link, code) in dead {
        let Link {
            code: song_code,
            title,
            artist,
            kind,
            video_id,
        } = link;
        let reason = LinkStatus::reason(code);
        let kind = kind.label();
        out.push_str(&format!(
            "| {song_code} | {title} — {artist} | {kind} | [{video_id}](https://www.youtube.com/watch?v={video_id}) | {code} {reason} |\n"
        ));
    }
    out.push_str(FIX_HINT);
    out.push('\n');
    out
}
