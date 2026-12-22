use ndarray::Array4;
use stems::audio::deinterleave;
use stems::mdx::{separate, SpecModel};
use stems::spec::Stft;
use stems::split::{split_song, Stage};
use stems::types::{Error, MdxSpec, Primary, Stem, Stereo};

/// A small model shape so tests run fast: 512-point frames, 16 per chunk.
const SMALL: MdxSpec = MdxSpec {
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
struct Gain(f32);

impl SpecModel for Gain {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        Ok(spec.mapv(|v| v * self.0))
    }
}

fn tone(hz: f32, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / 44_100.0).sin() * 0.5)
        .collect()
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

fn rms(a: &[f32]) -> f32 {
    (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt()
}

#[test]
fn test_stft_round_trip_gives_the_signal_back() {
    let stft = Stft::new(512, 128);
    let signal: Vec<f32> = tone(440.0, 4000)
        .iter()
        .zip(tone(3000.0, 4000))
        .map(|(a, b)| a + b * 0.3)
        .collect();
    let spectrum = stft.forward(&signal);
    assert_eq!(spectrum.len(), stft.frames(signal.len()) * stft.bins());
    assert!(max_diff(&stft.inverse(&spectrum, signal.len()), &signal) < 1e-4);
}

#[test]
fn test_a_model_that_keeps_everything_returns_the_mix_at_any_length() {
    let keep = SMALL.chunk() - 2 * SMALL.trim();
    for len in [700, keep, keep * 3, keep * 3 + 1, 20_000] {
        let mix: Stereo = [tone(440.0, len), tone(660.0, len)];
        let mut chunks = 0;
        let out = separate(&mut Gain(1.0), &SMALL, &mix, |_, _| chunks += 1).unwrap();
        assert_eq!(chunks, len.div_ceil(keep), "len {len}");
        for c in 0..2 {
            assert!(max_diff(&out[c], &mix[c]) < 1e-4, "len {len} channel {c}");
        }
    }
}

#[test]
fn test_output_is_scaled_by_compensate_and_bins_above_dim_f_are_dropped() {
    let mix: Stereo = [tone(440.0, 9000), tone(440.0, 9000)];
    let silent = separate(&mut Gain(0.0), &SMALL, &mix, |_, _| {}).unwrap();
    assert_eq!(rms(&silent[0]), 0.0);
    let louder = separate(
        &mut Gain(1.0),
        &MdxSpec {
            compensate: 2.0,
            ..SMALL
        },
        &mix,
        |_, _| {},
    )
    .unwrap();
    assert!(
        max_diff(
            &louder[0],
            &mix[0].iter().map(|v| v * 2.0).collect::<Vec<_>>()
        ) < 1e-3
    );
    // The lowest 64 of 257 bins reach up to about 5.5 kHz: a 440 Hz tone passes, a 15 kHz one does not
    let low = MdxSpec { dim_f: 64, ..SMALL };
    let high: Stereo = [tone(15_000.0, 9000), tone(15_000.0, 9000)];
    let kept = separate(&mut Gain(1.0), &low, &mix, |_, _| {}).unwrap();
    let cut = separate(&mut Gain(1.0), &low, &high, |_, _| {}).unwrap();
    // Away from the tone's hard start and stop, which carry high frequencies of their own
    let inside = 512..8500;
    assert!(max_diff(&kept[0][inside.clone()], &mix[0][inside.clone()]) < 1e-4);
    assert!(rms(&cut[0][inside]) < 1e-3);
}

#[test]
fn test_split_song_takes_lead_from_voices_and_the_rest_is_music() {
    let mix: Stereo = [tone(440.0, 9000), tone(220.0, 9000)];
    // Voices are 0.75 of the mix; the karaoke model keeps 1/3 of those as backing
    let mut vocals = Gain(0.75);
    let mut karaoke = Gain(1.0 / 3.0);
    let mut seen = Vec::new();
    let stems = split_song(
        &mut Stage {
            model: &mut vocals,
            spec: SMALL,
        },
        &mut Stage {
            model: &mut karaoke,
            spec: MdxSpec {
                primary: Primary::Instrumental,
                ..SMALL
            },
        },
        &mix,
        |stem, done, total| seen.push((stem, done == total)),
    )
    .unwrap();
    let names: Vec<Stem> = stems.iter().map(|(s, _)| *s).collect();
    assert_eq!(names, Stem::ALL);
    let scaled = |k: f32| mix[0].iter().map(|v| v * k).collect::<Vec<_>>();
    let [voices, lead, backing, music] = [0, 1, 2, 3].map(|i| &stems[i].1[0]);
    assert!(max_diff(voices, &scaled(0.75)) < 1e-3);
    assert!(max_diff(backing, &scaled(0.25)) < 1e-3);
    assert!(max_diff(lead, &scaled(0.5)) < 1e-3);
    assert!(max_diff(music, &scaled(0.25)) < 1e-3);
    assert!(seen.contains(&(Stem::Vocals, true)) && seen.contains(&(Stem::Lead, true)));
}

#[test]
fn test_deinterleave_splits_pairs_and_pads_an_odd_tail() {
    let bytes: Vec<u8> = [1.0f32, -1.0, 0.5, 0.25, 2.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    assert_eq!(
        deinterleave(&bytes),
        [vec![1.0, 0.5, 2.0], vec![-1.0, 0.25, 0.0]]
    );
}
