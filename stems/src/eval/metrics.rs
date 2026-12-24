//! The measures and the sample arithmetic of scoring.

use crate::types::Stereo;

/// Signal-to-distortion ratio of `estimate` against `reference`, dB. Lengths may differ by a few samples (codec
/// padding); the shorter counts.
pub fn sdr(reference: &Stereo, estimate: &Stereo) -> f64 {
    const EPS: f64 = 1e-8;
    let (mut signal, mut error) = (EPS, EPS);
    for c in 0..2 {
        for (r, e) in reference[c].iter().zip(&estimate[c]) {
            let (r, e) = (*r as f64, *e as f64);
            signal += r * r;
            error += (r - e) * (r - e);
        }
    }
    10.0 * (signal / error).log10()
}

/// Quieter than -50 dB full scale on average: too little of this stem in the song to score it (the score would be
/// that of the leakage, not of the separation).
pub fn silent(sound: &Stereo) -> bool {
    let (sum, count) = sound
        .iter()
        .fold((0.0f64, 0usize), |(sum, count), channel| {
            (
                sum + channel.iter().map(|s| (*s as f64).powi(2)).sum::<f64>(),
                count + channel.len(),
            )
        });
    count == 0 || sum / (count as f64) < 1e-5
}

/// The middle value (the mean of the two middle ones for an even count); the challenges rank by it, as a few songs
/// with near-silent stems give wild scores.
pub fn median(values: &[f64]) -> f64 {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => f64::NAN,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// `a + b`, sample by sample, as long as the longer (the shorter counts as silence after its end).
pub fn add(a: &Stereo, b: &Stereo) -> Stereo {
    std::array::from_fn(|c| {
        let len = a[c].len().max(b[c].len());
        (0..len)
            .map(|i| a[c].get(i).unwrap_or(&0.0) + b[c].get(i).unwrap_or(&0.0))
            .collect()
    })
}

/// The mean of `parts`, sample by sample.
pub fn mean(parts: &[&Stereo]) -> Stereo {
    let scale = 1.0 / parts.len() as f32;
    std::array::from_fn(|c| {
        (0..parts[0][c].len())
            .map(|i| parts.iter().map(|p| p[c][i]).sum::<f32>() * scale)
            .collect()
    })
}
