//! `stems <song> [--out <dir>] [--cpu]`: writes vocals.wav, lead.wav, backing.wav and music.wav.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use stems::audio::{decode, write_wav};
use stems::models::{cache_dir, environment, fetch, Device, OnnxModel, KARAOKE, VOCALS};
use stems::split::{split_song, Stage};
use stems::types::{Error, Stem, SAMPLE_RATE};

const USAGE: &str = "usage: stems <song file> [--out <dir>] [--cpu]";

struct Args {
    song: PathBuf,
    out: PathBuf,
    device: Device,
}

fn parse(mut args: impl Iterator<Item = String>) -> Option<Args> {
    let (mut song, mut out, mut device) = (None, None, Device::Accelerated);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next()?)),
            "--cpu" => device = Device::Cpu,
            flag if flag.starts_with('-') => return None,
            _ => song = Some(PathBuf::from(arg)),
        }
    }
    let song = song?;
    let out = out.unwrap_or_else(|| {
        let name = song.file_stem().unwrap_or_default().to_string_lossy();
        song.with_file_name(format!("{name} (stems)"))
    });
    Some(Args { song, out, device })
}

fn run(args: Args) -> Result<(), Error> {
    let started = Instant::now();
    let dir = cache_dir();
    let (vocals_path, karaoke_path) = (fetch(&VOCALS, &dir)?, fetch(&KARAOKE, &dir)?);
    let mix = decode(&args.song)?;
    let secs = mix[0].len() as f32 / SAMPLE_RATE as f32;
    eprintln!("{} ({secs:.0} s)", args.song.display());
    let env = environment()?;
    let mut vocals = OnnxModel::load(&env, &vocals_path, args.device)?;
    let mut karaoke = OnnxModel::load(&env, &karaoke_path, args.device)?;
    let stems = split_song(
        &mut Stage {
            model: &mut vocals,
            spec: VOCALS,
        },
        &mut Stage {
            model: &mut karaoke,
            spec: KARAOKE,
        },
        &mix,
        |stem, done, total| {
            let step = match stem {
                Stem::Vocals => "voices / music",
                _ => "lead / backing",
            };
            eprint!("\r{step}: {done}/{total}   ");
            if done == total {
                eprintln!();
            }
        },
    )?;
    std::fs::create_dir_all(&args.out)?;
    for (stem, sound) in &stems {
        write_wav(&args.out.join(stem.file_name()), sound)?;
    }
    eprintln!(
        "wrote {} in {:.0} s",
        args.out.display(),
        started.elapsed().as_secs_f32()
    );
    Ok(())
}

fn main() -> ExitCode {
    let Some(args) = parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stems: {e}");
            ExitCode::FAILURE
        }
    }
}
