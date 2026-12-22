//! Stand-ins shared by the tests: a small model shape and models that scale what they are fed.
#![allow(dead_code)]

use ndarray::Array4;
use stems::mdx::SpecModel;
use stems::split::{Pipeline, Stage};
use stems::types::{Error, MdxSpec, Primary};

/// A small model shape so tests run fast: 512-point frames, 16 per chunk.
pub const SMALL: MdxSpec = MdxSpec {
    file: "test.onnx",
    n_fft: 512,
    hop: 128,
    dim_f: 257,
    dim_t: 16,
    compensate: 1.0,
    primary: Primary::Vocals,
    blake3: "",
};

/// Gives back what it is fed, scaled.
pub struct Gain(pub f32);

impl SpecModel for Gain {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        Ok(spec.mapv(|v| v * self.0))
    }
}

/// Voices are 0.75 of the song; the karaoke model keeps 1/3 of those (the backing); drums are 0.4 of the music and
/// bass half of the rest. So, of the song: lead 0.5, backing 0.25, music 0.25, drums 0.1, bass 0.075, other 0.075.
pub fn pipeline() -> Pipeline<Gain> {
    let stage = |gain: f32, primary: Primary| Stage {
        model: Gain(gain),
        spec: MdxSpec { primary, ..SMALL },
    };
    Pipeline {
        vocals: stage(0.75, Primary::Vocals),
        karaoke: stage(1.0 / 3.0, Primary::Instrumental),
        drums: stage(0.4, Primary::Instrument),
        bass: stage(0.5, Primary::Instrument),
    }
}

/// Each stem's share of the song in `pipeline()`, in `Stem::ALL` order.
pub const SHARES: [f32; 7] = [0.75, 0.5, 0.25, 0.25, 0.1, 0.075, 0.075];
