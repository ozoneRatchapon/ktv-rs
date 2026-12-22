use ktv_stretch::resample::Resampler;
use ktv_stretch::wsola::{
    frames, out_length, pitch_factor, shift, splice_plan, stretch, FRAME, HOP, SEEK,
};
use std::time::Instant;

const RATE: f32 = 44_100.0;

fn tone(hz: f32, secs: f32, amp: f32) -> Vec<f32> {
    (0..(secs * RATE).round() as usize)
        .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / RATE).sin() * amp)
        .collect()
}

fn middle(signal: &[f32]) -> &[f32] {
    &signal[signal.len() / 5..signal.len() * 4 / 5]
}

/// Frequency from upward zero crossings over the middle of the signal (away from the edges).
fn pitch(signal: &[f32]) -> f32 {
    let m = middle(signal);
    let crossings = m.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
    crossings as f32 * RATE / m.len() as f32
}

fn rms(signal: &[f32]) -> f32 {
    let m = middle(signal);
    (m.iter().map(|v| v * v).sum::<f32>() / m.len() as f32).sqrt()
}

#[test]
fn test_a_tone_keeps_its_pitch_and_level_at_each_speed() {
    for rate in [0.9, 0.75, 0.5] {
        let out = &stretch(&[vec![tone(440.0, 2.0, 0.5)]], rate)[0][0];
        assert_eq!(out.len(), (2.0 * RATE as f64 / rate).round() as usize);
        assert!(
            (pitch(out) - 440.0).abs() < 3.0,
            "{rate}: pitch {}",
            pitch(out)
        );
        assert!(
            (rms(out) - 0.5 / 2f32.sqrt()).abs() < 0.03,
            "{rate}: rms {}",
            rms(out)
        );
    }
}

#[test]
fn test_the_stems_stay_locked_to_the_stretched_song() {
    let (a, b) = (tone(220.0, 1.5, 0.5), tone(330.0, 1.5, 0.3));
    let parts = stretch(&[vec![a.clone()], vec![b.clone()]], 0.6);
    let song: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    let whole = &stretch(&[vec![song]], 0.6)[0][0];
    let worst = whole
        .iter()
        .zip(parts[0][0].iter().zip(&parts[1][0]))
        .map(|(s, (x, y))| (s - (x + y)).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1e-5, "differs by {worst}");
}

#[test]
fn test_the_splice_plan_moves_at_the_speed_within_reach() {
    let plan = splice_plan(&tone(300.0, 3.0, 0.5), 0.5);
    for (k, &p) in plan.iter().enumerate().take(plan.len() - 4).skip(1) {
        let nominal = (k as f64 * HOP as f64 * 0.5).round() as i64;
        assert!(
            (p as i64 - nominal).abs() <= SEEK as i64,
            "frame {k} at {p}"
        );
    }
    assert!(
        splice_plan(&vec![0.0; FRAME / 2], 0.5)
            .iter()
            .all(|&p| p == 0),
        "shorter than a frame"
    );
    assert_eq!(frames(0, 0.5), 1);
    assert_eq!(out_length(1000, 0.5), 2000);
}

#[test]
fn test_a_three_minute_song_with_three_stereo_stems_stretches_in_reasonable_time() {
    let len = 180 * RATE as usize;
    let mut seed = 1u32;
    let mut noise = || -> Vec<f32> {
        (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 24) as f32 * 0.2 - 0.1
            })
            .collect()
    };
    let stems: Vec<Vec<Vec<f32>>> = (0..3).map(|_| vec![noise(), noise()]).collect();
    let started = Instant::now();
    let out = stretch(&stems, 0.5);
    let took = started.elapsed();
    assert_eq!(out[2][1].len(), 2 * len);
    eprintln!("3-minute song, 3 stems at 50%: {} ms", took.as_millis());
    // Debug builds are slow; the release wasm is what the page runs
    assert!(took.as_secs() < 60, "{took:?}");
}

#[test]
fn test_a_key_change_moves_the_pitch_and_keeps_the_length_and_level() {
    for (rate, semitones) in [
        (1.0, 2.0),
        (1.0, -3.0),
        (0.75, 5.0),
        (0.5, -6.0),
        (1.0, 6.0),
    ] {
        let out = &shift(&[vec![tone(440.0, 2.0, 0.5)]], rate, semitones)[0][0];
        assert_eq!(out.len(), (2.0 * RATE as f64 / rate).round() as usize);
        let want = 440.0 * pitch_factor(semitones) as f32;
        assert!(
            (pitch(out) - want).abs() < 4.0,
            "{rate} {semitones}: pitch {} want {want}",
            pitch(out)
        );
        assert!(
            (rms(out) - 0.5 / 2f32.sqrt()).abs() < 0.03,
            "{rate} {semitones}: rms {}",
            rms(out)
        );
    }
}

#[test]
fn test_stems_stay_locked_after_a_key_change() {
    let (a, b) = (tone(220.0, 1.5, 0.5), tone(330.0, 1.5, 0.3));
    let parts = shift(&[vec![a.clone()], vec![b.clone()]], 0.8, -2.0);
    let song: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    let whole = &shift(&[vec![song]], 0.8, -2.0)[0][0];
    let worst = whole
        .iter()
        .zip(parts[0][0].iter().zip(&parts[1][0]))
        .map(|(s, (x, y))| (s - (x + y)).abs())
        .fold(0.0, f32::max);
    assert!(worst < 1e-5, "differs by {worst}");
}

#[test]
fn test_reading_faster_drops_what_would_fold_back() {
    // 20 kHz read 1.41x faster would land at 28 kHz, above Nyquist: it must be filtered out, not alias to 16 kHz
    let high = tone(20_000.0, 0.5, 0.5);
    let step = pitch_factor(6.0);
    let mut out = vec![0.0; (high.len() as f64 / step) as usize];
    Resampler::new(step).process(&high, &mut out, step);
    assert!(rms(&out) < 0.005, "alias left: {}", rms(&out));
    // A constant stays the same constant
    let mut flat = vec![0.0; 1000];
    Resampler::new(0.8).process(&vec![0.25; 2000], &mut flat, 0.8);
    assert!(flat[100..900].iter().all(|v| (v - 0.25).abs() < 1e-4));
}

#[test]
fn test_a_three_minute_song_changes_key_in_reasonable_time() {
    let len = 180 * RATE as usize;
    let song: Vec<f32> = (0..len)
        .map(|i| ((i * 7919) % 2000) as f32 / 10_000.0 - 0.1)
        .collect();
    let stems: Vec<Vec<Vec<f32>>> = (0..3).map(|_| vec![song.clone(), song.clone()]).collect();
    let started = Instant::now();
    let out = shift(&stems, 1.0, 3.0);
    let took = started.elapsed();
    assert_eq!(out[0][0].len(), len);
    eprintln!(
        "3-minute song, 3 stems, +3 semitones: {} ms",
        took.as_millis()
    );
    assert!(took.as_secs() < 60, "{took:?}");
}
