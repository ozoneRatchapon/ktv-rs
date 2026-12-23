//! Models that give a complex mask rather than a spectrogram (the Mel-Band RoFormer karaoke export): the spectrogram
//! goes in frames first, `[1, frames, bins * 2 channels * 2 (re, im)]`, and a mask comes out
//! `[1, 1, bins * 2 channels, frames, 2]`; the stem is the spectrogram times the mask, bin by bin. Wrapped as a
//! [`SpecModel`], so it runs through the same chunks and STFT as the MDX-Net models (`mdx::separate`).

use ndarray::{Array3, Array4, ArrayD, Ix5};

use crate::mdx::SpecModel;
use crate::types::Error;

/// Any model run on a tensor of any shape (ONNX Runtime, or a stand-in in the tests).
pub trait TensorModel {
    fn run(&mut self, input: &ArrayD<f32>) -> Result<ArrayD<f32>, Error>;
}

/// A mask model seen as a spectrogram model.
pub struct Masked<T: TensorModel>(pub T);

impl<T: TensorModel> SpecModel for Masked<T> {
    /// `spec`: `[1, 4, bins, frames]` (left re, left im, right re, right im), all bins of the STFT. The lowest bin
    /// (0 Hz) is zeroed going in, as the model was trained (`zero_dc`).
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        let (bins, frames) = (spec.shape()[2], spec.shape()[3]);
        let packed = Array3::from_shape_fn((1, frames, bins * 4), |(_, t, i)| {
            let (f, c, k) = (i / 4, (i / 2) % 2, i % 2);
            match f {
                0 => 0.0,
                _ => spec[[0, 2 * c + k, f, t]],
            }
        });
        let mask = self
            .0
            .run(&packed.into_dyn())?
            .into_dimensionality::<Ix5>()
            .map_err(|e| Error::Shape(format!("mask: {e}")))?;
        if mask.shape() != [1, 1, bins * 2, frames, 2] {
            return Err(Error::Shape(format!(
                "mask {:?}, fed {bins} bins and {frames} frames",
                mask.shape()
            )));
        }
        Ok(Array4::from_shape_fn(
            (1, 4, bins, frames),
            |(_, ck, f, t)| {
                let (c, k) = (ck / 2, ck % 2);
                if f == 0 {
                    return 0.0;
                }
                let (a, b) = (spec[[0, 2 * c, f, t]], spec[[0, 2 * c + 1, f, t]]);
                let (mr, mi) = (mask[[0, 0, 2 * f + c, t, 0]], mask[[0, 0, 2 * f + c, t, 1]]);
                match k {
                    0 => a * mr - b * mi,
                    _ => a * mi + b * mr,
                }
            },
        ))
    }
}
