//! Songs with an official MV but no karaoke yet, into assets/mv_songs.json (metadata only; nothing is downloaded).
//! Run after harvest_library, so a song that got its karaoke leaves this list.
//!
//! cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin mv_songs -- [--cache DIR] [--skip-embed-check]
//!   --cache DIR  reuse/store the channel listings as DIR/<name>.tsv (listing 30k videos takes minutes)
//!   KTV_ROOT=DIR read and write DIR/assets/... and DIR/tools/... instead of this repo's
use ktv_tools::harvest::store::root;
use ktv_tools::mv::songs_run::{run, Options};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cache = args.iter().position(|a| a == "--cache");
    let options = Options {
        cache: cache.and_then(|i| args.get(i + 1)).map(PathBuf::from),
        check_embed: !args.iter().any(|a| a == "--skip-embed-check"),
    };
    match run(&root(), &options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
