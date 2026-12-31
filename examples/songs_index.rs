//! Song index for the phone request page (`/songs.txt`, format in `app::library::song_index`): the curated
//! catalog, then the full library, with the booth's own codes. Run by tools/build_web.sh:
//! `cargo run --quiet --example songs_index > dist/songs.txt`.

use std::io::{self, Write};

use app::catalog::builtin_catalog;
use app::picks::{by_popularity, top_hits, Picks, Shelf};
use app::library::{parse_with, song_index, Additions, Library, Songbook};

fn main() -> io::Result<()> {
    let add = Additions { mv_songs: Some(include_str!("../assets/mv_songs.json")), ..Default::default() };
    let library = parse_with(include_str!("../assets/library.json"), &add).map_err(io::Error::other)?;
    // Library wants the songbook for the whole run (the app keeps it in a static)
    let lib = Library::new(Box::leak(Box::new(Songbook::new(library).with_popularity(Some(include_str!("../assets/popularity.json"))))));
    // Most viewed first: the phone page lists equal matches in file order
    let songs = by_popularity(builtin_catalog().iter().chain(lib.songs()).collect(), lib);
    // The same list as the booth's Top hits
    let hits = top_hits(Picks::default().shelf(builtin_catalog(), lib, &Shelf::Hits));
    io::stdout().lock().write_all(song_index(songs.iter().copied(), &hits).as_bytes())
}
