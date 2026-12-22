//! `stems <song> [--out <dir>] [--cpu]`: writes vocals, lead, backing, music, drums, bass and other (.wav).
//! `stems serve [--port <n>] [--cpu] [--allow-origin <url>]`: the helper for the web app's stem mixer.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use ort::environment::Environment;
use stems::audio::{decode, write_wav};
use stems::models::{
    cache_dir, environment, fetch, Device, OnnxModel, BASS, DRUMS, KARAOKE, VOCALS,
};
use stems::serve::{serve, work, Jobs, ORIGINS, PORT};
use stems::split::{Pipeline, Stage};
use stems::types::{Error, MdxSpec, Stem, SAMPLE_RATE};

const USAGE: &str = "usage: stems <song file> [--out <dir>] [--cpu]\n       stems serve [--port <n>] [--cpu] [--allow-origin <url>]";

enum Command {
    Split {
        song: PathBuf,
        out: PathBuf,
        device: Device,
    },
    Serve {
        port: u16,
        device: Device,
        origins: Vec<String>,
    },
}

fn parse(mut args: impl Iterator<Item = String>) -> Option<Command> {
    let (mut song, mut out, mut device, mut serving) = (None, None, Device::Accelerated, false);
    let (mut port, mut origins) = (PORT, ORIGINS.map(String::from).to_vec());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next()?)),
            "--cpu" => device = Device::Cpu,
            "--port" => port = args.next()?.parse().ok()?,
            "--allow-origin" => origins.push(args.next()?.trim_end_matches('/').to_string()),
            "serve" if song.is_none() => serving = true,
            flag if flag.starts_with('-') => return None,
            _ => song = Some(PathBuf::from(arg)),
        }
    }
    if serving {
        return Some(Command::Serve {
            port,
            device,
            origins,
        });
    }
    let song = song?;
    let out = out.unwrap_or_else(|| {
        let name = song.file_stem().unwrap_or_default().to_string_lossy();
        song.with_file_name(format!("{name} (stems)"))
    });
    Some(Command::Split { song, out, device })
}

/// All four models, downloaded on first use. `env` must outlive them.
fn load(env: &Environment, device: Device) -> Result<Pipeline<OnnxModel>, Error> {
    let dir = cache_dir();
    let stage = |spec: MdxSpec| -> Result<Stage<OnnxModel>, Error> {
        Ok(Stage {
            model: OnnxModel::load(env, &fetch(&spec, &dir)?, device)?,
            spec,
        })
    };
    Ok(Pipeline {
        vocals: stage(VOCALS)?,
        karaoke: stage(KARAOKE)?,
        drums: stage(DRUMS)?,
        bass: stage(BASS)?,
    })
}

fn split(song: PathBuf, out: PathBuf, device: Device) -> Result<(), Error> {
    let started = Instant::now();
    let env = environment()?;
    let mut models = load(&env, device)?;
    let mix = decode(&song)?;
    let secs = mix[0].len() as f32 / SAMPLE_RATE as f32;
    eprintln!("{} ({secs:.0} s)", song.display());
    let stems = models.split(&mix, |stem, done, total| {
        let step = match stem {
            Stem::Vocals => "voices / music",
            Stem::Drums => "drums",
            Stem::Bass => "bass / other",
            _ => "lead / backing",
        };
        eprint!("\r{step}: {done}/{total}   ");
        if done == total {
            eprintln!();
        }
    })?;
    std::fs::create_dir_all(&out)?;
    for (stem, sound) in &stems {
        write_wav(&out.join(stem.file_name()), sound)?;
    }
    eprintln!(
        "wrote {} in {:.0} s",
        out.display(),
        started.elapsed().as_secs_f32()
    );
    Ok(())
}

fn serve_forever(port: u16, device: Device, origins: Vec<String>) -> Result<(), Error> {
    let env = environment()?;
    let models = load(&env, device)?;
    let (queue, jobs_in) = std::sync::mpsc::channel();
    let jobs = Arc::new(Jobs::new(
        std::env::temp_dir().join("ktv-stems-jobs"),
        queue,
    )?);
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| Error::Tool(format!("port {port}: {e}")))?;
    let worker = Arc::clone(&jobs);
    std::thread::spawn(move || work(worker, jobs_in, models));
    eprintln!(
        "stems helper on http://127.0.0.1:{port} for {}",
        origins.join(", ")
    );
    eprintln!("open the stem mixer (/stems.html) in the web app; Ctrl+C to stop");
    serve(server, jobs, origins);
    Ok(())
}

fn main() -> ExitCode {
    let result = match parse(std::env::args().skip(1)) {
        Some(Command::Split { song, out, device }) => split(song, out, device),
        Some(Command::Serve {
            port,
            device,
            origins,
        }) => serve_forever(port, device, origins),
        None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("stems: {e}");
            ExitCode::FAILURE
        }
    }
}
