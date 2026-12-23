//! MDX-Net separation: the song in overlapping chunks, each as a spectrogram through the model and back to sound
//! (after UVR's `demix_base`).

use ndarray::Array4;
use rustfft::num_complex::Complex32;

use crate::spec::Stft;
use crate::types::{Error, MdxSpec, Quality, Stereo};

/// Anything that maps a `[1, 4, dim_f, dim_t]` spectrogram (left re/im, right re/im) to the same shape.
pub trait SpecModel {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error>;
}

/// Models of different kinds side by side (the scoring tool runs MDX-Net and mask models in one list).
impl<S: SpecModel + ?Sized> SpecModel for Box<S> {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        (**self).infer(spec)
    }
}

/// The model's primary stem of `mix`, scaled by its `compensate`. `progress` is told each model run done, and how many.
///
/// The song goes through in chunks; each keeps its middle (the ends see padding). With `quality.overlap` above 1 the
/// chunks start that many times as often and are averaged, each weighted to fade out towards its ends, so no sample
/// rests on one chunk's edge. With `quality.denoise` each chunk also goes through upside down and the two are
/// averaged (UVR's "denoise"): what the model gives back flipped with its input is kept, what it adds either way (its
/// own noise) cancels.
pub fn separate(
    model: &mut impl SpecModel,
    spec: &MdxSpec,
    mix: &Stereo,
    quality: Quality,
    mut progress: impl FnMut(usize, usize),
) -> Result<Stereo, Error> {
    let len = mix[0].len();
    let (chunk, trim) = (spec.chunk(), spec.trim());
    let keep = chunk - 2 * trim;
    let overlap = quality.overlap.max(1);
    let stride = (keep / overlap).max(1);
    let starts: Vec<usize> = (0..len).step_by(stride).collect();
    let padded_len = starts.last().map_or(0, |at| at + chunk);
    let padded: [Vec<f32>; 2] = std::array::from_fn(|c| {
        let mut v = vec![0.0; trim];
        v.extend_from_slice(&mix[c]);
        v.resize(padded_len.max(trim + len), 0.0);
        v
    });
    let weight: Vec<f32> = (0..keep)
        .map(|i| match overlap {
            1 => 1.0,
            _ => (i + 1).min(keep - i) as f32,
        })
        .collect();
    let stft = Stft::new(spec.n_fft, spec.hop);
    let mut out: Stereo = [vec![0.0; len], vec![0.0; len]];
    let mut total_weight = vec![0.0f32; len];
    let runs = starts.len() * if quality.denoise { 2 } else { 1 };
    let mut done = 0;
    for &at in &starts {
        let input = to_spec(
            &stft,
            spec,
            [&padded[0][at..at + chunk], &padded[1][at..at + chunk]],
        );
        let mut output = infer(model, &input)?;
        done += 1;
        progress(done, runs);
        if quality.denoise {
            let flipped = infer(model, &input.mapv(|v| -v))?;
            output = (output - flipped) * 0.5;
            done += 1;
            progress(done, runs);
        }
        let waves = from_spec(&stft, spec, &output);
        let span = keep.min(len - at);
        for (c, wave) in waves.iter().enumerate() {
            for (i, (o, s)) in out[c][at..at + span]
                .iter_mut()
                .zip(&wave[trim..trim + span])
                .enumerate()
            {
                *o += s * spec.compensate * weight[i];
            }
        }
        for (t, w) in total_weight[at..at + span].iter_mut().zip(&weight) {
            *t += w;
        }
    }
    for channel in &mut out {
        for (s, w) in channel.iter_mut().zip(&total_weight) {
            *s /= w;
        }
    }
    Ok(out)
}

/// The model's output for `input`, checked to be the same shape.
fn infer(model: &mut impl SpecModel, input: &Array4<f32>) -> Result<Array4<f32>, Error> {
    let output = model.infer(input)?;
    if output.shape() != input.shape() {
        return Err(Error::Shape(format!(
            "{:?}, fed {:?}",
            output.shape(),
            input.shape()
        )));
    }
    Ok(output)
}

/// `[1, 4, dim_f, dim_t]`: left real, left imaginary, right real, right imaginary; the lowest `dim_f` bins.
fn to_spec(stft: &Stft, spec: &MdxSpec, chunk: [&[f32]; 2]) -> Array4<f32> {
    let bins = stft.bins();
    let mut out = Array4::zeros((1, 4, spec.dim_f, spec.dim_t));
    for (c, channel) in chunk.iter().enumerate() {
        let frames = stft.forward(channel);
        for (t, frame) in frames.chunks_exact(bins).take(spec.dim_t).enumerate() {
            for (f, value) in frame.iter().take(spec.dim_f).enumerate() {
                out[[0, 2 * c, f, t]] = value.re;
                out[[0, 2 * c + 1, f, t]] = value.im;
            }
        }
    }
    out
}

/// One chunk of sound per channel from a model output (bins above `dim_f` are zero).
fn from_spec(stft: &Stft, spec: &MdxSpec, out: &Array4<f32>) -> [Vec<f32>; 2] {
    let bins = stft.bins();
    std::array::from_fn(|c| {
        let mut frames = vec![Complex32::default(); spec.dim_t * bins];
        for t in 0..spec.dim_t {
            for f in 0..spec.dim_f.min(bins) {
                frames[t * bins + f] =
                    Complex32::new(out[[0, 2 * c, f, t]], out[[0, 2 * c + 1, f, t]]);
            }
        }
        stft.inverse(&frames, spec.chunk())
    })
}

/// `a - b`, sample by sample: the other stem.
pub fn minus(a: &Stereo, b: &Stereo) -> Stereo {
    std::array::from_fn(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x - y).collect())
}
