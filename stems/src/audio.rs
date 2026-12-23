//! Sound in through ffmpeg (any file it can read: mp4, mp3, m4a, wav...), out as 32-bit float WAV.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::types::{Error, Stereo, SAMPLE_RATE};

/// The file's audio as 44.1 kHz stereo (mono is doubled).
pub fn decode(path: &Path) -> Result<Stereo, Error> {
    decode_stream(path, None)
}

/// The file's audio stream `stream` (by its index in the file; `None`: the one ffmpeg picks) as 44.1 kHz stereo. A
/// MUSDB18 `.stem.mp4` holds the mix in stream 0, then drums, bass, other and vocals.
pub fn decode_stream(path: &Path, stream: Option<usize>) -> Result<Stereo, Error> {
    let map = stream.map(|n| format!("0:{n}"));
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(map.iter().flat_map(|m| ["-map", m.as_str()]));
    run_ffmpeg(command, None)
}

/// A whole file's bytes (a WAV inside a zip, say) as 44.1 kHz stereo, fed to ffmpeg on its standard input.
pub fn decode_bytes(bytes: &[u8]) -> Result<Stereo, Error> {
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-i", "pipe:0"]);
    run_ffmpeg(command, Some(bytes))
}

/// Runs `command` (ffmpeg with its input set) to raw 44.1 kHz stereo float on its standard output.
fn run_ffmpeg(mut command: Command, input: Option<&[u8]>) -> Result<Stereo, Error> {
    let missing = |e: std::io::Error| {
        Error::Tool(format!(
            "ffmpeg: {e} (install it with `brew install ffmpeg`)"
        ))
    };
    command
        .args([
            "-vn",
            "-f",
            "f32le",
            "-ac",
            "2",
            "-ar",
            &SAMPLE_RATE.to_string(),
            "-",
        ])
        .stdin(match input {
            Some(_) => Stdio::piped(),
            None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(missing)?;
    // Written from another thread: ffmpeg's output would fill its pipe while this one still writes
    let writer = match (input, child.stdin.take()) {
        (Some(bytes), Some(mut stdin)) => {
            let bytes = bytes.to_vec();
            Some(std::thread::spawn(move || {
                // ffmpeg may stop reading early (a bad file); its own error says why
                let _ = stdin.write_all(&bytes);
            }))
        }
        _ => None,
    };
    let output = child.wait_with_output().map_err(missing)?;
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    if !output.status.success() {
        return Err(Error::Tool(format!(
            "ffmpeg: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(deinterleave(&output.stdout))
}

/// Interleaved little-endian f32 pairs to two channels.
pub fn deinterleave(bytes: &[u8]) -> Stereo {
    let samples = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b));
    let (mut left, mut right) = (
        Vec::with_capacity(bytes.len() / 8),
        Vec::with_capacity(bytes.len() / 8),
    );
    for (i, s) in samples.enumerate() {
        match i % 2 {
            0 => left.push(s),
            _ => right.push(s),
        }
    }
    right.resize(left.len(), 0.0);
    [left, right]
}

pub fn write_wav(path: &Path, sound: &Stereo) -> Result<(), Error> {
    let format = hound::WavSpec {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, format)?;
    for (l, r) in sound[0].iter().zip(&sound[1]) {
        writer.write_sample(*l)?;
        writer.write_sample(*r)?;
    }
    writer.finalize()?;
    Ok(())
}
