//! Stand-ins shared by the tests: a small model shape and models that scale what they are fed.
#![allow(dead_code)]

use ndarray::{Array3, Array4};
use stems::demucs::{DemucsSpec, WaveModel};
use stems::mdx::SpecModel;
use stems::split::{Pipeline, Stage, WaveStage};
use stems::types::{Error, MdxSpec, Primary, Quality, Stem};

/// A small model shape so tests run fast: 512-point frames, 16 per chunk.
pub const SMALL: MdxSpec = MdxSpec {
    file: "test.onnx",
    url: None,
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

/// A short Demucs segment so tests run fast; the picks of the real 6-source model.
pub const TINY: DemucsSpec = DemucsSpec {
    file: "test.onnx",
    url: "",
    segment: 4000,
    sources: 6,
    picks: [
        (Stem::Drums, 0),
        (Stem::Bass, 1),
        (Stem::Guitar, 4),
        (Stem::Piano, 5),
    ],
    blake3: "",
};

/// Gives each source back as the segment it is fed, scaled by its share.
pub struct Shares(pub Vec<f32>);

impl WaveModel for Shares {
    fn infer(&mut self, mix: &Array3<f32>) -> Result<Array4<f32>, Error> {
        let (channels, len) = (mix.shape()[1], mix.shape()[2]);
        Ok(Array4::from_shape_fn(
            (1, self.0.len(), channels, len),
            |(_, s, c, i)| mix[[0, c, i]] * self.0[s],
        ))
    }
}

/// Voices are 0.75 of the song; the karaoke model keeps 1/3 of those (the backing); drums are 0.4 of the music and
/// bass half of the rest. So, of the song: lead 0.5, backing 0.25, music 0.25, drums 0.1, bass 0.075, other 0.075.
/// With guitar and piano, the Demucs stand-in gives of the music: drums 0.3, bass 0.2, guitar 0.2 and piano 0.1, so of
/// the song 0.075, 0.05, 0.05, 0.025 and other 0.05.
pub fn pipeline() -> Pipeline<Gain, Shares> {
    let stage = |gain: f32, primary: Primary| Stage {
        model: Gain(gain),
        spec: MdxSpec { primary, ..SMALL },
        quality: Quality::FAST,
    };
    Pipeline {
        vocals: stage(0.75, Primary::Vocals),
        karaoke: stage(1.0 / 3.0, Primary::Instrumental),
        drums: stage(0.4, Primary::Instrument),
        bass: stage(0.5, Primary::Instrument),
        demucs: Some(WaveStage {
            model: Shares(vec![0.3, 0.2, 0.15, 0.05, 0.2, 0.1]),
            spec: TINY,
        }),
    }
}

/// Each stem's share of the song in `pipeline()`, in `Stem::of(Instruments::DrumsBass)` order.
pub const SHARES: [f32; 7] = [0.75, 0.5, 0.25, 0.25, 0.1, 0.075, 0.075];

/// With Demucs loaded, drums and bass come from it (0.3 and 0.2 of the music) and other is the rest of the music, in
/// `Stem::of(Instruments::DrumsBass)` order.
pub const DEMUCS_SHARES: [f32; 7] = [0.75, 0.5, 0.25, 0.25, 0.075, 0.05, 0.125];

/// The same with guitar and piano, in `Stem::ALL` order.
pub const GUITAR_SHARES: [f32; 9] = [0.75, 0.5, 0.25, 0.25, 0.075, 0.05, 0.05, 0.025, 0.05];
