//! Where the songbook data comes from (plan 006 D1): the copy published to R2, served by the Worker at
//! `/api/data/<name>`, so a song added goes live without an app deploy; the copy bundled in this build when the
//! published one is missing, unreachable or unreadable, so a bad upload never empties the songbook.

use std::fmt::Display;

/// The Worker route for a published data file.
pub fn published_url(name: &str) -> String {
    format!("/api/data/{name}")
}

/// Install `published` (already fetched, if it was) with `install`; when that is absent or fails, fetch the bundled
/// copy at `bundled` and install that. `None` when neither works.
pub async fn install_first<T, E: Display>(
    name: &str,
    published: Option<String>,
    bundled: &str,
    install: impl Fn(&str) -> Result<T, E>,
) -> Option<T> {
    if let Some(text) = published {
        match install(&text) {
            Ok(value) => return Some(value),
            Err(err) => dioxus::logger::tracing::warn!("published {name} unreadable, using the bundled copy: {err}"),
        }
    }
    let text = crate::browser::fetch_text(bundled).await?;
    match install(&text) {
        Ok(value) => Some(value),
        Err(err) => {
            dioxus::logger::tracing::warn!("bundled {name} unreadable: {err}");
            None
        }
    }
}
