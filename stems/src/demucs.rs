//! Hybrid Transformer Demucs (6 sources): the song in overlapping segments of sound, each through the model, faded
//! together (after the exported model's reference `infer.py`). The model holds its own spectrogram, so it takes and
//! gives back plain samples.

use ndarray::{Array3, Array4};

use crate::types::{Error, Stem, Stereo};

/// Anything that maps a `[1, 2, segment]` stereo segment to `[1, sources, 2, segment]`.
pub trait WaveModel {
    fn infer(&mut self, mix: &Array3<f32>) -> Result<Array4<f32>, Error>;
}

/// A Demucs model: its segment length, how many sources it gives, and where to get it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DemucsSpec {
    pub file: &'static str,
    pub url: &'static str,
    /// Samples per segment the model was exported for.
    pub segment: usize,
    pub sources: usize,
    /// The stems taken from it, by source index; the rest of the music is `Other`.
    pub picks: [(Stem, usize); 4],
    /// blake3 of the published file, checked after a download.
    pub blake3: &'static str,
}

impl DemucsSpec {
    /// Samples two neighbouring segments share, faded across.
    pub fn overlap(&self) -> usize {
        self.segment / 4
    }

    fn stride(&self) -> usize {
        self.segment - self.overlap()
    }
}

/// Every source of `mix`, in the model's order. `progress` is told each segment done, and how many.
pub fn separate_wave(
    model: &mut impl WaveModel,
    spec: &DemucsSpec,
    mix: &Stereo,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<Stereo>, Error> {
    let len = mix[0].len();
    let (segment, overlap, stride) = (spec.segment, spec.overlap(), spec.stride());
    let total = len.saturating_sub(overlap).div_ceil(stride).max(1);
    let mut out: Vec<Stereo> = (0..spec.sources)
        .map(|_| [vec![0.0; len], vec![0.0; len]])
        .collect();
    let mut weight = vec![0.0f32; len];
    for n in 0..total {
        let start = n * stride;
        let end = (start + segment).min(len);
        let mut input = Array3::zeros((1, 2, segment));
        for (c, channel) in mix.iter().enumerate() {
            for (i, sample) in channel[start..end].iter().enumerate() {
                input[[0, c, i]] = *sample;
            }
        }
        let output = model.infer(&input)?;
        if output.shape() != [1, spec.sources, 2, segment] {
            return Err(Error::Shape(format!(
                "{:?}, expected [1, {}, 2, {segment}]",
                output.shape(),
                spec.sources
            )));
        }
        for i in 0..end - start {
            let w = fade(i, segment, overlap, n == 0, end == len);
            weight[start + i] += w;
            for (s, source) in out.iter_mut().enumerate() {
                for (c, channel) in source.iter_mut().enumerate() {
                    channel[start + i] += output[[0, s, c, i]] * w;
                }
            }
        }
        progress(n + 1, total);
    }
    for source in &mut out {
        for channel in source.iter_mut() {
            for (sample, w) in channel.iter_mut().zip(&weight) {
                *sample /= w.max(1e-8);
            }
        }
    }
    Ok(out)
}

/// A segment's weight at its sample `i`: rising over its first `overlap` samples and falling over its last, except at
/// the song's own start and end, where no other segment takes over. Where two overlap, their weights add up to one.
fn fade(i: usize, segment: usize, overlap: usize, first: bool, last: bool) -> f32 {
    let ramp = |k: usize| (k + 1) as f32 / (overlap + 1) as f32;
    let tail = segment - 1 - i;
    let rise = if first || i >= overlap { 1.0 } else { ramp(i) };
    let fall = if last || tail >= overlap {
        1.0
    } else {
        ramp(tail)
    };
    rise.min(fall)
}
