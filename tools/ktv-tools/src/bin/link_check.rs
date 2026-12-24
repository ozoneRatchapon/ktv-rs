//! Link-rot check: every video the app plays must still be embeddable (catalog, library, mv_guides).
//! Exit 1 and a Markdown report on stdout if any link is dead.
//!
//! Usage: cargo run --quiet --release --manifest-path tools/ktv-tools/Cargo.toml --bin link_check
use ktv_tools::{
    assets, links, oembed, pool,
    types::{CatalogSong, Library, Link, LinkStatus},
};
use serde_json::{Map, Value};
use std::process::ExitCode;

fn main() -> ExitCode {
    let loaded = (|| {
        let catalog: Vec<CatalogSong> = assets::load("catalog.json")?;
        let library: Library = assets::load("library.json")?;
        let mv_guides: Map<String, Value> = assets::load("mv_guides.json")?;
        Ok::<_, String>(links::all_links(&catalog, &library, &mv_guides))
    })();
    let links = match loaded {
        Ok(links) => links,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let statuses = pool::par_map(&links, 16, |link: &Link| oembed::status(&link.video_id));
    print!("{}", links::render_report(&links, &statuses));
    for (link, status) in links.iter().zip(&statuses) {
        if *status == LinkStatus::Unreachable {
            eprintln!(
                "unreachable (network): {} {} {}",
                link.code,
                link.kind.label(),
                link.video_id
            );
        }
    }
    match statuses.iter().any(|s| matches!(s, LinkStatus::Dead(_))) {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    }
}
