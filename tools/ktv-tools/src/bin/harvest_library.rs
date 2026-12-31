//! Build assets/library.json from the labels' own karaoke channels (metadata only; nothing is downloaded).
//!
//! cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin harvest_library -- [--skip-embed-check]
//!     [--dump-listings FILE | --listings FILE]
//!   --dump-listings FILE  also write what yt-dlp listed (channel, id, seconds, title, views per line, tab-separated)
//!   --listings FILE       read that file instead of asking YouTube (a replay)
//!   KTV_ROOT=DIR          read and write DIR/assets/... and DIR/tools/retired_codes.json instead of this repo's
use ktv_tools::harvest::run::{run, Options, Source};
use ktv_tools::harvest::store::{root, Paths};
use std::path::PathBuf;
use std::process::ExitCode;

fn value_of(args: &[String], flag: &str) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = Options {
        source: value_of(&args, "--listings").map_or(Source::YouTube, Source::Replay),
        dump: value_of(&args, "--dump-listings"),
        check_embed: !args.iter().any(|a| a == "--skip-embed-check"),
    };
    match run(&Paths::under(&root()), &options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
