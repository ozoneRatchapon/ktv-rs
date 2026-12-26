//! A channel's videos with view counts (`yt-dlp --flat-playlist`, metadata only), optionally kept in a cache
//! directory as `<name>.tsv`: listing 30k videos takes minutes.
use std::path::Path;
use std::process::Command;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub views: u64,
    pub secs: u32,
    pub title: String,
}

/// `%(id)s\t%(view_count)s\t%(duration)s\t%(title)s` lines; a missing number counts as 0
pub fn parse_lines(text: &str) -> Vec<Entry> {
    let number = |cell: &str| {
        cell.parse::<f64>()
            .ok()
            .filter(|n| *n >= 0.0)
            .map_or(0, |n| n as u64)
    };
    text.lines()
        .filter_map(|line| {
            let mut cells = line.splitn(4, '\t');
            let (id, views, secs, title) =
                (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
            Some(Entry {
                id: id.to_owned(),
                views: number(views),
                secs: u32::try_from(number(secs)).unwrap_or(u32::MAX),
                title: title.to_owned(),
            })
        })
        .collect()
}

pub fn listing(name: &str, url: &str, cache: Option<&Path>) -> Result<Vec<Entry>, String> {
    let path = cache.map(|dir| dir.join(format!("{name}.tsv")));
    if let Some(path) = path.as_deref().filter(|p| p.exists()) {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        return Ok(parse_lines(&text));
    }
    let done = Command::new("yt-dlp")
        .args([
            "--flat-playlist",
            "--print",
            "%(id)s\t%(view_count)s\t%(duration)s\t%(title)s",
            url,
        ])
        .output()
        .map_err(|e| format!("yt-dlp: {e} (install it: pip install yt-dlp)"))?;
    if !done.status.success() {
        return Err(format!(
            "yt-dlp {name}: {}",
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&done.stdout).into_owned();
    if let (Some(dir), Some(path)) = (cache, path) {
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&path, &text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(parse_lines(&text))
}
