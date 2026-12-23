//! `stems <song> [--out <dir>] [--cpu] [--guitar-piano] [--best-vocals]`: writes vocals, lead, backing, music, drums,
//! bass and other (.wav), and guitar and piano with `--guitar-piano` (Demucs, which then does the drums and bass too).
//! `--best-vocals` takes the voices out with the RoFormer model: cleaner, slower.
//! `stems serve [--port <n>] [--cpu] [--guitar-piano] [--best-vocals] [--allow-origin <url>]`: the helper for the web
//! app's stem mixer, with the same models.
//! `stems eval <MUSDB18 folder | MoisesDB zip or folder> [--tracks <n>] [--seconds <n>] [--cpu] [--guitar-piano]
//! [--best-vocals]`: scores the ways of splitting against songs whose real stems are known (a Markdown table); with
//! `--guitar-piano` Demucs too, with `--best-vocals` RoFormer too. `--seconds` scores only that long a part of each
//! song (where its backing vocals are loudest).

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use ort::environment::Environment;
use stems::audio::{decode, write_wav};
use stems::eval;
use stems::mask::Masked;
use stems::mdx::SpecModel;
use stems::models::{
    cache_dir, environment, fetch, fetch_demucs, Device, OnnxModel, BASS, DEMUCS, DRUMS, KARAOKE,
    KARAOKE_ROFORMER, ROFORMER, VOCALS,
};
use stems::serve::{serve, work, Jobs, ORIGINS, PORT};
use stems::split::{Pipeline, Stage, WaveStage};
use stems::types::{Error, Instruments, MdxSpec, Quality, Stem, Voices, SAMPLE_RATE};

const USAGE: &str = "usage: stems <song file> [--out <dir>] [--cpu] [--guitar-piano] [--best-vocals]\n       stems serve [--port <n>] [--cpu] [--guitar-piano] [--best-vocals] [--allow-origin <url>]\n       stems eval <MUSDB18 folder | MoisesDB zip or folder> [--tracks <n>] [--seconds <n>] [--cpu] [--guitar-piano] [--best-vocals]";

enum Command {
    Split {
        song: PathBuf,
        out: PathBuf,
        device: Device,
        instruments: Instruments,
        voices: Voices,
    },
    Serve {
        port: u16,
        device: Device,
        instruments: Instruments,
        voices: Voices,
        origins: Vec<String>,
    },
    Eval(EvalArgs),
}

fn parse(mut args: impl Iterator<Item = String>) -> Option<Command> {
    let (mut song, mut out, mut device, mut serving) = (None, None, Device::Accelerated, false);
    let (mut port, mut origins) = (PORT, ORIGINS.map(String::from).to_vec());
    let mut instruments = Instruments::DrumsBass;
    let mut voices = Voices::MdxNet;
    let (mut evaluating, mut tracks, mut seconds) = (false, usize::MAX, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" => out = Some(PathBuf::from(args.next()?)),
            "--cpu" => device = Device::Cpu,
            "--guitar-piano" => instruments = Instruments::GuitarPiano,
            "--best-vocals" => voices = Voices::RoFormer,
            "--port" => port = args.next()?.parse().ok()?,
            "--allow-origin" => origins.push(args.next()?.trim_end_matches('/').to_string()),
            "--tracks" => tracks = args.next()?.parse().ok()?,
            "--seconds" => seconds = Some(args.next()?.parse().ok()?),
            "serve" if song.is_none() => serving = true,
            "eval" if song.is_none() => evaluating = true,
            flag if flag.starts_with('-') => return None,
            _ => song = Some(PathBuf::from(arg)),
        }
    }
    if serving {
        return Some(Command::Serve {
            port,
            device,
            instruments,
            voices,
            origins,
        });
    }
    if evaluating {
        return Some(Command::Eval(EvalArgs {
            path: song?,
            tracks,
            seconds,
            device,
            instruments,
            voices,
        }));
    }
    let song = song?;
    let out = out.unwrap_or_else(|| {
        let name = song.file_stem().unwrap_or_default().to_string_lossy();
        song.with_file_name(format!("{name} (stems)"))
    });
    Some(Command::Split {
        song,
        out,
        device,
        instruments,
        voices,
    })
}

type Models = Pipeline<OnnxModel, OnnxModel>;

/// The models for up to `instruments`, with `voices`, downloaded on first use. `env` must outlive them.
fn load(
    env: &Environment,
    device: Device,
    instruments: Instruments,
    voices: Voices,
) -> Result<Models, Error> {
    let dir = cache_dir();
    let stage = |spec: MdxSpec, quality: Quality| -> Result<Stage<OnnxModel>, Error> {
        Ok(Stage {
            model: OnnxModel::load(env, &fetch(&spec, &dir)?, device)?,
            spec,
            quality,
        })
    };
    // Scored on the 50 MUSDB18 test clips (stems/bench/001_separation.md): overlapping chunks lift Voc FT's vocals
    // 0.14 dB for 1.4 times its time; RoFormer gains nothing from them
    Ok(Pipeline {
        vocals: match voices {
            Voices::MdxNet => stage(
                VOCALS,
                Quality {
                    overlap: 2,
                    denoise: false,
                },
            )?,
            // On the CPU: about a minute for a 3-minute song; Core ML compiles it for 1.5 minutes at every start
            Voices::RoFormer => Stage {
                model: OnnxModel::load(env, &fetch(&ROFORMER, &dir)?, Device::Cpu)?,
                spec: ROFORMER,
                quality: Quality::FAST,
            },
        },
        karaoke: stage(KARAOKE, Quality::FAST)?,
        drums: stage(DRUMS, Quality::FAST)?,
        bass: stage(BASS, Quality::FAST)?,
        // On the CPU: Core ML takes minutes per segment of this graph, or cannot compile it
        demucs: match instruments {
            Instruments::GuitarPiano => Some(WaveStage {
                model: OnnxModel::load(env, &fetch_demucs(&DEMUCS, &dir)?, Device::Cpu)?,
                spec: DEMUCS,
            }),
            Instruments::DrumsBass => None,
        },
    })
}

fn split(
    song: PathBuf,
    out: PathBuf,
    device: Device,
    instruments: Instruments,
    voices: Voices,
) -> Result<(), Error> {
    let started = Instant::now();
    let env = environment()?;
    let mut models = load(&env, device, instruments, voices)?;
    let mix = decode(&song)?;
    let secs = mix[0].len() as f32 / SAMPLE_RATE as f32;
    eprintln!("{} ({secs:.0} s)", song.display());
    let stems = models.split(&mix, instruments, |stem, done, total| {
        let step = match stem {
            Stem::Vocals => "voices / music",
            Stem::Drums => "drums",
            Stem::Bass => "bass / other",
            Stem::Guitar | Stem::Piano => "drums / bass / guitar / piano / other",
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

/// What `stems eval` scores.
struct EvalArgs {
    path: PathBuf,
    tracks: usize,
    seconds: Option<f32>,
    device: Device,
    instruments: Instruments,
    voices: Voices,
}

fn evaluate(args: EvalArgs) -> Result<(), Error> {
    let env = environment()?;
    let cache = cache_dir();
    // MDX-Net and mask models side by side
    let model = |spec: MdxSpec, device: Device| -> Result<Box<dyn SpecModel>, Error> {
        Ok(Box::new(OnnxModel::load(
            &env,
            &fetch(&spec, &cache)?,
            device,
        )?))
    };
    let masked = |spec: MdxSpec| -> Result<Box<dyn SpecModel>, Error> {
        Ok(Box::new(Masked(OnnxModel::load(
            &env,
            &fetch(&spec, &cache)?,
            Device::Cpu,
        )?)))
    };
    let way =
        |name: &str, model: Box<dyn SpecModel>, spec: MdxSpec, feeds: Vec<eval::Feed>| eval::Way {
            name: name.to_string(),
            model,
            spec,
            qualities: vec![("", Quality::FAST)],
            feeds,
        };
    let overlap = Quality {
        overlap: 2,
        denoise: false,
    };
    // The split's own voices first (Voc FT at overlap 2, its default), then the RoFormers if asked for
    let mut vocals = vec![eval::Way {
        qualities: vec![("fast", Quality::FAST), ("overlap 2", overlap)],
        ..way("Voc FT", model(VOCALS, args.device)?, VOCALS, vec![])
    }];
    let mut karaoke = vec![way(
        "KARA 2",
        model(KARAOKE, args.device)?,
        KARAOKE,
        vec![eval::Feed::Voices],
    )];
    if args.voices == Voices::RoFormer {
        // On the CPU, as in the split
        vocals.push(way(
            "RoFormer",
            model(ROFORMER, Device::Cpu)?,
            ROFORMER,
            vec![],
        ));
        karaoke.push(way(
            "RoFormer karaoke",
            masked(KARAOKE_ROFORMER)?,
            KARAOKE_ROFORMER,
            vec![eval::Feed::Voices, eval::Feed::Song],
        ));
    }
    let mut models = eval::Models {
        vocals,
        karaoke,
        drums: (model(DRUMS, args.device)?, DRUMS),
        bass: (model(BASS, args.device)?, BASS),
        demucs: match args.instruments {
            Instruments::GuitarPiano => Some((
                OnnxModel::load(&env, &fetch_demucs(&DEMUCS, &cache)?, Device::Cpu)?,
                DEMUCS,
            )),
            Instruments::DrumsBass => None,
        },
    };
    let (songs, db) = eval::songs(&args.path, args.tracks)?;
    let mut scores = eval::Scores::default();
    for (n, song) in songs.iter().enumerate() {
        let mut track = song.load(db.as_ref())?;
        if let Some(seconds) = args.seconds {
            track.crop(seconds);
        }
        eprintln!("{}/{} {}", n + 1, songs.len(), track.name);
        eval::score(&mut models, &track, &mut scores)?;
    }
    println!("{}", scores.table());
    Ok(())
}

fn serve_forever(
    port: u16,
    device: Device,
    instruments: Instruments,
    voices: Voices,
    origins: Vec<String>,
) -> Result<(), Error> {
    let env = environment()?;
    let models = load(&env, device, instruments, voices)?;
    let (queue, jobs_in) = std::sync::mpsc::channel();
    let jobs = Arc::new(Jobs::new(
        std::env::temp_dir().join("ktv-stems-jobs"),
        queue,
        models.most(),
        voices,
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
        Some(Command::Split {
            song,
            out,
            device,
            instruments,
            voices,
        }) => split(song, out, device, instruments, voices),
        Some(Command::Serve {
            port,
            device,
            instruments,
            voices,
            origins,
        }) => serve_forever(port, device, instruments, voices, origins),
        Some(Command::Eval(args)) => evaluate(args),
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
