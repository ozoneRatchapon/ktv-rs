mod common;

use common::{pipeline, Gain, Shares, DEMUCS_SHARES, GUITAR_SHARES, SHARES, SMALL, TINY};
use ndarray::Array4;
use stems::audio::deinterleave;
use stems::demucs::separate_wave;
use stems::mdx::{separate, SpecModel};
use stems::spec::Stft;
use stems::types::{Error, Instruments, MdxSpec, Quality, Stem, Stereo};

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
        let out = separate(&mut Gain(1.0), &SMALL, &mix, Quality::FAST, |_, _| {
            chunks += 1
        })
        .unwrap();
        assert_eq!(chunks, len.div_ceil(keep), "len {len}");
        for c in 0..2 {
            assert!(max_diff(&out[c], &mix[c]) < 1e-4, "len {len} channel {c}");
        }
    }
}

#[test]
fn test_overlap_and_denoise_keep_what_the_model_gives_at_any_length() {
    let keep = SMALL.chunk() - 2 * SMALL.trim();
    for quality in [
        Quality {
            overlap: 2,
            denoise: false,
        },
        Quality {
            overlap: 4,
            denoise: false,
        },
        Quality {
            overlap: 1,
            denoise: true,
        },
        Quality {
            overlap: 2,
            denoise: true,
        },
    ] {
        for len in [700, keep, keep * 3 + 1, 20_000] {
            let mix: Stereo = [tone(440.0, len), tone(660.0, len)];
            let mut runs = 0;
            let out = separate(&mut Gain(0.5), &SMALL, &mix, quality, |_, _| runs += 1).unwrap();
            let chunks = len.div_ceil(keep / quality.overlap);
            assert_eq!(
                runs,
                chunks * if quality.denoise { 2 } else { 1 },
                "{quality:?} len {len}"
            );
            for c in 0..2 {
                let half: Vec<f32> = mix[c].iter().map(|v| v * 0.5).collect();
                assert!(
                    max_diff(&out[c], &half) < 1e-4,
                    "{quality:?} len {len} channel {c}"
                );
            }
        }
    }
}

/// A model that adds the same hiss to whatever it gives back, as a real one adds its own artefacts.
struct Hiss;

impl SpecModel for Hiss {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        Ok(spec.mapv(|v| v * 0.5)
            + &Array4::from_shape_fn(spec.raw_dim(), |(_, c, f, t)| {
                ((c * 7 + f * 13 + t * 31) % 17) as f32 * 0.01 - 0.08
            }))
    }
}

#[test]
fn test_denoise_cancels_what_the_model_adds_either_way() {
    let mix: Stereo = [tone(440.0, 9000), tone(660.0, 9000)];
    let half: Vec<f32> = mix[0].iter().map(|v| v * 0.5).collect();
    let noisy = separate(&mut Hiss, &SMALL, &mix, Quality::FAST, |_, _| {}).unwrap();
    let clean = separate(
        &mut Hiss,
        &SMALL,
        &mix,
        Quality {
            overlap: 1,
            denoise: true,
        },
        |_, _| {},
    )
    .unwrap();
    assert!(max_diff(&noisy[0], &half) > 1e-2, "the stand-in adds hiss");
    assert!(max_diff(&clean[0], &half) < 1e-4);
}

#[test]
fn test_output_is_scaled_by_compensate_and_bins_above_dim_f_are_dropped() {
    let mix: Stereo = [tone(440.0, 9000), tone(440.0, 9000)];
    let silent = separate(&mut Gain(0.0), &SMALL, &mix, Quality::FAST, |_, _| {}).unwrap();
    assert_eq!(rms(&silent[0]), 0.0);
    let louder = separate(
        &mut Gain(1.0),
        &MdxSpec {
            compensate: 2.0,
            ..SMALL
        },
        &mix,
        Quality::FAST,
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
    let kept = separate(&mut Gain(1.0), &low, &mix, Quality::FAST, |_, _| {}).unwrap();
    let cut = separate(&mut Gain(1.0), &low, &high, Quality::FAST, |_, _| {}).unwrap();
    // Away from the tone's hard start and stop, which carry high frequencies of their own
    let inside = 512..8500;
    assert!(max_diff(&kept[0][inside.clone()], &mix[0][inside.clone()]) < 1e-4);
    assert!(rms(&cut[0][inside]) < 1e-3);
}

#[test]
fn test_pipeline_takes_lead_from_voices_and_drums_and_bass_from_the_music() {
    let mix: Stereo = [tone(440.0, 9000), tone(220.0, 9000)];
    let mut seen = Vec::new();
    let mut models = pipeline();
    models.demucs = None;
    let stems = models
        .split(&mix, Instruments::DrumsBass, |stem, done, total| {
            seen.push((stem, done == total))
        })
        .unwrap();
    let names: Vec<Stem> = stems.iter().map(|(s, _)| *s).collect();
    assert_eq!(names, Stem::of(Instruments::DrumsBass));
    assert!(!names.contains(&Stem::Guitar));
    for ((stem, sound), share) in stems.iter().zip(SHARES) {
        let expected: Vec<f32> = mix[0].iter().map(|v| v * share).collect();
        assert!(max_diff(&sound[0], &expected) < 1e-3, "{stem:?}");
    }
    for step in [Stem::Vocals, Stem::Lead, Stem::Drums, Stem::Bass] {
        assert!(seen.contains(&(step, true)), "{step:?} finished");
    }
}

#[test]
fn test_with_demucs_loaded_drums_and_bass_come_from_it_even_without_guitar_and_piano() {
    let mix: Stereo = [tone(440.0, 9000), tone(220.0, 9000)];
    let mut seen = Vec::new();
    let stems = pipeline()
        .split(&mix, Instruments::DrumsBass, |stem, done, total| {
            seen.push((stem, done == total))
        })
        .unwrap();
    let names: Vec<Stem> = stems.iter().map(|(s, _)| *s).collect();
    assert_eq!(names, Stem::of(Instruments::DrumsBass));
    for ((stem, sound), share) in stems.iter().zip(DEMUCS_SHARES) {
        let expected: Vec<f32> = mix[0].iter().map(|v| v * share).collect();
        assert!(max_diff(&sound[0], &expected) < 1e-3, "{stem:?}");
    }
    assert!(seen.contains(&(Stem::Guitar, true)), "the one Demucs step");
    assert!(!seen
        .iter()
        .any(|(s, _)| matches!(s, Stem::Drums | Stem::Bass)));
}

#[test]
fn test_guitar_and_piano_come_from_demucs_and_other_is_the_rest_of_the_music() {
    let mix: Stereo = [tone(440.0, 9000), tone(220.0, 9000)];
    let mut seen = Vec::new();
    let stems = pipeline()
        .split(&mix, Instruments::GuitarPiano, |stem, done, total| {
            seen.push((stem, done == total))
        })
        .unwrap();
    let names: Vec<Stem> = stems.iter().map(|(s, _)| *s).collect();
    assert_eq!(names, Stem::ALL);
    for ((stem, sound), share) in stems.iter().zip(GUITAR_SHARES) {
        let expected: Vec<f32> = mix[1].iter().map(|v| v * share).collect();
        assert!(max_diff(&sound[1], &expected) < 1e-3, "{stem:?}");
    }
    assert!(seen.contains(&(Stem::Guitar, true)));
    assert!(
        !seen.iter().any(|(s, _)| *s == Stem::Drums),
        "no MDX-Net drums step"
    );

    let mut without = pipeline();
    without.demucs = None;
    assert_eq!(without.most(), Instruments::DrumsBass);
    let refused = without.split(&mix, Instruments::GuitarPiano, |_, _, _| {});
    assert!(refused.unwrap_err().to_string().contains("--guitar-piano"));
}

#[test]
fn test_demucs_segments_fade_into_each_other_without_a_seam_at_any_length() {
    let mut keep = Shares(vec![1.0; 6]);
    // Shorter than a segment, exactly one, between, and many
    for len in [
        1,
        999,
        TINY.segment,
        TINY.segment + 1,
        3 * TINY.segment + 17,
    ] {
        let mix: Stereo = [tone(330.0, len), tone(550.0, len)];
        let mut steps = Vec::new();
        let sources = separate_wave(&mut keep, &TINY, &mix, |done, total| {
            steps.push((done, total))
        })
        .unwrap();
        assert_eq!(sources.len(), 6);
        for source in &sources {
            for c in 0..2 {
                assert!(max_diff(&source[c], &mix[c]) < 1e-5, "length {len}");
            }
        }
        let total = steps.last().unwrap().1;
        assert_eq!(steps.len(), total);
        assert!(
            (total - 1) * (TINY.segment - TINY.overlap()) < len.max(1),
            "no segment past the end at {len}"
        );
    }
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
