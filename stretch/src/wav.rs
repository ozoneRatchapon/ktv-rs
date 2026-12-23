//! 16-bit PCM WAV bytes.

/// A stereo 16-bit WAV file of `channels` (equal lengths, samples within 16 bits).
pub fn encode(channels: [&[i32]; 2], sample_rate: u32) -> Vec<u8> {
    let frames = channels[0].len().min(channels[1].len());
    let data = (frames * 4) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // channels
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 4).to_le_bytes()); // bytes per second
    out.extend_from_slice(&4u16.to_le_bytes()); // bytes per frame
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for i in 0..frames {
        for channel in channels {
            out.extend_from_slice(&(channel[i] as i16).to_le_bytes());
        }
    }
    out
}
