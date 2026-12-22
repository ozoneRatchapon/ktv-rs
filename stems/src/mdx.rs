//! MDX-Net separation: the song in overlapping chunks, each as a spectrogram through the model and back to sound
//! (after UVR's `demix_base`).

use ndarray::Array4;
use rustfft::num_complex::Complex32;

use crate::spec::Stft;
use crate::types::{Error, MdxSpec, Stereo};

/// Anything that maps a `[1, 4, dim_f, dim_t]` spectrogram (left re/im, right re/im) to the same shape.
pub trait SpecModel {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error>;
}

/// The model's primary stem of `mix`, scaled by its `compensate`. `progress` is told each chunk done, and how many.
pub fn separate(
    model: &mut impl SpecModel,
    spec: &MdxSpec,
    mix: &Stereo,
    mut progress: impl FnMut(usize, usize),
) -> Result<Stereo, Error> {
    let len = mix[0].len();
    let (chunk, trim) = (spec.chunk(), spec.trim());
    let keep = chunk - 2 * trim;
    let pad = (keep - len % keep) % keep;
    let padded: [Vec<f32>; 2] = std::array::from_fn(|c| {
        let mut v = vec![0.0; trim];
        v.extend_from_slice(&mix[c]);
        v.resize(trim + len + pad + trim, 0.0);
        v
    });
    let stft = Stft::new(spec.n_fft, spec.hop);
    let mut out: Stereo = [Vec::with_capacity(len + pad), Vec::with_capacity(len + pad)];
    let total = (len + pad) / keep;
    for (n, at) in (0..len + pad).step_by(keep).enumerate() {
        let input = to_spec(
            &stft,
            spec,
            [&padded[0][at..at + chunk], &padded[1][at..at + chunk]],
        );
        let output = model.infer(&input)?;
        if output.shape() != input.shape() {
            return Err(Error::Shape(format!(
                "{:?}, fed {:?}",
                output.shape(),
                input.shape()
            )));
        }
        let waves = from_spec(&stft, spec, &output);
        for (c, wave) in waves.iter().enumerate() {
            out[c].extend(wave[trim..chunk - trim].iter().map(|s| s * spec.compensate));
        }
        progress(n + 1, total);
    }
    for channel in &mut out {
        channel.truncate(len);
    }
    Ok(out)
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
