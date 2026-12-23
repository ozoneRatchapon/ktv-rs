//! A file of the mix as heard: 16-bit WAV or FLAC.

use crate::{flac, mixdown, wav};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Wav,
    Flac,
}

impl Format {
    /// The worker's number for it (`public/stretch.js`).
    pub fn from_code(code: u32) -> Option<Format> {
        match code {
            0 => Some(Format::Wav),
            1 => Some(Format::Flac),
            _ => None,
        }
    }
}

/// `channels` (float, any level) as a 16-bit file: turned down as a whole if it would clip, dithered.
pub fn encode(channels: [&[f32]; 2], sample_rate: u32, format: Format) -> Vec<u8> {
    let [left, right] = mixdown::to_pcm16(channels);
    let pcm = [&left[..], &right[..]];
    match format {
        Format::Wav => wav::encode(pcm, sample_rate),
        Format::Flac => flac::encode(pcm, sample_rate),
    }
}
