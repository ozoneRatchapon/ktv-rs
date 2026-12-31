//! A channel's uploads from YouTube: `yt-dlp --flat-playlist` prints id, length, title and views (metadata only; nothing
//! is downloaded).
use super::types::{Channel, Listed};
use std::process::Command;

/// The channel's uploads page or playlist and its pinned single videos
pub fn urls(channel: &Channel) -> Vec<String> {
    let pinned = channel
        .videos
        .iter()
        .map(|vid| format!("https://www.youtube.com/watch?v={vid}"));
    channel
        .url
        .map(str::to_owned)
        .into_iter()
        .chain(pinned)
        .collect()
}

/// yt-dlp's `%(id)s\t%(duration)s\t%(title)s\t%(view_count)s` lines (no views: `NA`); a video without a length (a live or upcoming one) is left out.
pub fn parse_lines(stdout: &str) -> Vec<Listed> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut cells = line.splitn(4, '\t');
            let (vid, secs, title) = (cells.next()?, cells.next()?, cells.next()?);
            let secs = secs
                .parse::<f64>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.0)?;
            Some(Listed {
                vid: vid.to_owned(),
                secs: secs as u32,
                title: title.to_owned(),
                views: cells.next().and_then(|v| v.parse().ok()),
            })
        })
        .collect()
}

/// A video yt-dlp cannot read (a single watch page is often refused to a datacenter address) is left out, not
/// fatal: `harvest` keeps a pinned video's previous row, and `check_shrink` stops a run that lost much of a channel.
pub fn list_videos(channel: &Channel) -> Result<Vec<Listed>, String> {
    let done = Command::new("yt-dlp")
        .args([
            "--ignore-errors",
            "--flat-playlist",
            "--print",
            "%(id)s\t%(duration)s\t%(title)s\t%(view_count)s",
        ])
        .args(urls(channel))
        .output()
        .map_err(|e| format!("yt-dlp: {e} (install it: pip install yt-dlp)"))?;
    for line in String::from_utf8_lossy(&done.stderr)
        .lines()
        .filter(|l| l.starts_with("ERROR"))
    {
        eprintln!("  {}", line.chars().take(200).collect::<String>());
    }
    Ok(parse_lines(&String::from_utf8_lossy(&done.stdout)))
}
