//! Official original-vocal videos for library songs (metadata only; nothing is downloaded).
//!
//! cargo run --release --manifest-path tools/ktv-tools/Cargo.toml --bin match_mv -- [--top N] [--cache DIR]
//!     [--skip-embed-check]
//!   --top N      match the N most-watched songs (default 200)
//!   --cache DIR  reuse/store the channel listings as DIR/<name>.tsv (listing 30k videos takes minutes)
//!   KTV_ROOT=DIR read and write DIR/assets/... and DIR/tools/mv_candidates.json instead of this repo's
use ktv_tools::harvest::store::root;
use ktv_tools::mv::run::{run, Options};
use std::path::PathBuf;
use std::process::ExitCode;

fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let top = match value_of(&args, "--top").map(str::parse) {
        None => 200,
        Some(Ok(top)) => top,
        Some(Err(e)) => {
            eprintln!("--top: {e}");
            return ExitCode::FAILURE;
        }
    };
    let options = Options {
        top,
        cache: value_of(&args, "--cache").map(PathBuf::from),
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
