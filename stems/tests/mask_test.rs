//! Mask models seen as spectrogram models (`stems::mask`): the packing in and out, and the complex product.

use ndarray::{Array4, ArrayD, IxDyn};
use stems::mask::{Masked, TensorModel};
use stems::mdx::SpecModel;
use stems::types::Error;

/// Gives back one complex mask value for every bin, frame and channel.
struct Constant(f32, f32);

impl TensorModel for Constant {
    fn run(&mut self, input: &ArrayD<f32>) -> Result<ArrayD<f32>, Error> {
        let (frames, packed) = (input.shape()[1], input.shape()[2]);
        Ok(ArrayD::from_shape_fn(
            IxDyn(&[1, 1, packed / 2, frames, 2]),
            |i| match i[4] {
                0 => self.0,
                _ => self.1,
            },
        ))
    }
}

/// Checks the input is frames first: `t * bins * 4 + (2f + c) * 2 + k` holds left / right, real / imaginary.
struct Probe;

impl TensorModel for Probe {
    fn run(&mut self, input: &ArrayD<f32>) -> Result<ArrayD<f32>, Error> {
        let (frames, packed) = (input.shape()[1], input.shape()[2]);
        for t in 0..frames {
            for i in 0..packed {
                let (f, c, k) = (i / 4, (i / 2) % 2, i % 2);
                let want = match f {
                    0 => 0.0,
                    _ => value(c * 2 + k, f, t),
                };
                assert_eq!(input[[0, t, i]], want, "t {t} bin {f} channel {c} part {k}");
            }
        }
        Constant(1.0, 0.0).run(input)
    }
}

fn value(ck: usize, f: usize, t: usize) -> f32 {
    (ck * 1000 + f * 10 + t) as f32
}

fn spec(bins: usize, frames: usize) -> Array4<f32> {
    Array4::from_shape_fn((1, 4, bins, frames), |(_, ck, f, t)| value(ck, f, t))
}

#[test]
fn test_the_spectrogram_goes_in_frames_first_and_a_mask_of_one_gives_it_back() {
    let input = spec(5, 3);
    let out = Masked(Probe).infer(&input).unwrap();
    for ((_, ck, f, t), v) in out.indexed_iter() {
        let want = match f {
            0 => 0.0,
            _ => input[[0, ck, f, t]],
        };
        assert_eq!(*v, want, "{ck} {f} {t}");
    }
}

#[test]
fn test_the_stem_is_the_complex_product_of_spectrogram_and_mask() {
    let input = spec(4, 2);
    // Times i: (a + bi) i = -b + ai
    let out = Masked(Constant(0.0, 1.0)).infer(&input).unwrap();
    for c in 0..2 {
        for f in 1..4 {
            for t in 0..2 {
                assert_eq!(out[[0, 2 * c, f, t]], -input[[0, 2 * c + 1, f, t]]);
                assert_eq!(out[[0, 2 * c + 1, f, t]], input[[0, 2 * c, f, t]]);
            }
        }
    }
}

/// A mask of the wrong shape.
struct Wrong;

impl TensorModel for Wrong {
    fn run(&mut self, _: &ArrayD<f32>) -> Result<ArrayD<f32>, Error> {
        Ok(ArrayD::zeros(IxDyn(&[1, 1, 3, 3, 2])))
    }
}

#[test]
fn test_a_mask_of_the_wrong_shape_is_an_error() {
    let err = Masked(Wrong).infer(&spec(4, 2)).unwrap_err();
    assert!(err.to_string().contains("mask"), "{err}");
}
