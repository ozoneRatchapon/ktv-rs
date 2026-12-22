//! Sound in through ffmpeg (any file it can read: mp4, mp3, m4a, wav...), out as 32-bit float WAV.

use std::path::Path;
use std::process::Command;

use crate::types::{Error, Stereo, SAMPLE_RATE};

/// The file's audio as 44.1 kHz stereo (mono is doubled).
pub fn decode(path: &Path) -> Result<Stereo, Error> {
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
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
        .output()
        .map_err(|e| {
            Error::Tool(format!(
                "ffmpeg: {e} (install it with `brew install ffmpeg`)"
            ))
        })?;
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
