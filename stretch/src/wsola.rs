//! WSOLA: the output is built from overlapping windowed frames of the input, each taken near where the speed puts it,
//! at the offset that best continues the frame before. The splice points are found once on the mix of all stems and
//! applied to every stem, so the stems stay sample-locked to each other (stretching the stems and adding them up
//! equals stretching the song).

/// Samples per spliced frame (46 ms at 44.1 kHz).
pub const FRAME: usize = 2048;
/// The output step: frames overlap by half.
pub const HOP: usize = FRAME / 2;
/// How far a frame may move from its nominal place to line up with the one before (5.8 ms each way).
pub const SEEK: usize = 256;
/// Correlation runs on the mix averaged over this many samples, then is refined at full rate.
pub const COARSE: usize = 4;

/// Periodic Hann at sample `i`: at half overlap the windows add up to one.
fn window(i: usize) -> f32 {
    0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / FRAME as f64).cos() as f32
}

/// Samples of a `len`-sample signal at `rate` of its speed (0.5 = half speed, twice as long).
pub fn out_length(len: usize, rate: f64) -> usize {
    (len as f64 / rate).round() as usize
}

/// Output frames for a `len`-sample signal at `rate`.
pub fn frames(len: usize, rate: f64) -> usize {
    ((len as f64 / rate / HOP as f64).ceil() as usize).max(1)
}

fn decimate(signal: &[f32], factor: usize) -> Vec<f32> {
    signal
        .chunks_exact(factor)
        .map(|c| c.iter().sum::<f32>() / factor as f32)
        .collect()
}

fn correlation(signal: &[f32], a: usize, b: usize, length: usize, step: usize) -> f32 {
    signal[a..a + length]
        .iter()
        .zip(&signal[b..b + length])
        .step_by(step)
        .map(|(x, y)| x * y)
        .sum()
}

/// Input start of every output frame for `rate`, written into `plan` (`frames(mix.len(), rate)` long). All zero when
/// the mix is shorter than a frame.
pub fn splice_plan_into(mix: &[f32], rate: f64, plan: &mut [u32]) {
    plan.fill(0);
    let Some(last) = mix.len().checked_sub(FRAME).filter(|&l| l > 0) else {
        return;
    };
    let coarse = decimate(mix, COARSE);
    let c_overlap = HOP / COARSE;
    for k in 1..plan.len() {
        let natural = (plan[k - 1] as usize + HOP).min(last);
        let nominal = ((k as f64 * HOP as f64 * rate).round() as usize).min(last);
        let (lo, hi) = (nominal.saturating_sub(SEEK), (nominal + SEEK).min(last));
        let (mut best, mut best_score) = (nominal, f32::NEG_INFINITY);
        let mut c = lo.div_ceil(COARSE);
        while c * COARSE <= hi && c + c_overlap <= coarse.len() {
            let score = correlation(&coarse, natural / COARSE, c, c_overlap, 1);
            if score > best_score {
                (best, best_score) = (c * COARSE, score);
            }
            c += 1;
        }
        best_score = f32::NEG_INFINITY;
        let around = best;
        for p in lo.max(around.saturating_sub(COARSE))..=hi.min(around + COARSE) {
            let score = correlation(mix, natural, p, HOP, 2);
            if score > best_score {
                (best, best_score) = (p, score);
            }
        }
        plan[k] = best as u32;
    }
}

/// [`splice_plan_into`] into a new plan.
pub fn splice_plan(mix: &[f32], rate: f64) -> Vec<u32> {
    let mut plan = vec![0; frames(mix.len(), rate)];
    splice_plan_into(mix, rate, &mut plan);
    plan
}

/// One channel laid out by `plan` into `out`: windowed frames added at every HOP, divided by the windows' sum.
pub fn apply_plan_into(channel: &[f32], plan: &[u32], out: &mut [f32]) {
    out.fill(0.0);
    let window: Vec<f32> = (0..FRAME).map(window).collect();
    let mut weight = vec![0.0f32; out.len()];
    for (k, &from) in plan.iter().enumerate() {
        let (at, from) = (k * HOP, from as usize);
        let n = FRAME
            .min(out.len().saturating_sub(at))
            .min(channel.len().saturating_sub(from));
        for (i, &w) in window.iter().enumerate().take(n) {
            out[at + i] += w * channel[from + i];
            weight[at + i] += w;
        }
    }
    for (sample, w) in out.iter_mut().zip(&weight) {
        if *w > 1e-3 {
            *sample /= w;
        }
    }
}

/// [`apply_plan_into`] into a new `length`-sample channel.
pub fn apply_plan(channel: &[f32], plan: &[u32], length: usize) -> Vec<f32> {
    let mut out = vec![0.0; length];
    apply_plan_into(channel, plan, &mut out);
    out
}

/// Every channel of every stem at `rate` of its speed, same pitch. `stems[stem][channel]`, all the same length.
pub fn stretch(stems: &[Vec<Vec<f32>>], rate: f64) -> Vec<Vec<Vec<f32>>> {
    shift(stems, rate, 0.0)
}

/// How much higher `semitones` sounds (frequency ratio).
pub fn pitch_factor(semitones: f64) -> f64 {
    2f64.powf(semitones / 12.0)
}

/// The WSOLA speed that, played back `factor` times faster, gives `rate`: the stretch first makes room for the
/// resampling that moves the key.
pub fn stretch_rate(rate: f64, factor: f64) -> f64 {
    rate / factor
}

/// Every stem at `rate` of its speed and `semitones` up (down when negative): a WSOLA stretch to `rate / factor`,
/// then read `factor` samples per sample. The same plan and the same resampling for every stem keep them locked.
pub fn shift(stems: &[Vec<Vec<f32>>], rate: f64, semitones: f64) -> Vec<Vec<Vec<f32>>> {
    let len = stems.first().and_then(|s| s.first()).map_or(0, Vec::len);
    let factor = pitch_factor(semitones);
    let stretched = stretch_rate(rate, factor);
    let mut mix = vec![0.0f32; len];
    for channel in stems.iter().flatten() {
        add_into(&mut mix, channel);
    }
    let plan = splice_plan(&mix, stretched);
    let (middle, length) = (out_length(len, stretched), out_length(len, rate));
    let resampler = (semitones != 0.0).then(|| crate::resample::Resampler::new(factor));
    stems
        .iter()
        .map(|channels| {
            channels
                .iter()
                .map(|c| {
                    let wide = apply_plan(c, &plan, middle);
                    match &resampler {
                        Some(r) => {
                            let mut out = vec![0.0; length];
                            r.process(&wide, &mut out, factor);
                            out
                        }
                        None => wide,
                    }
                })
                .collect()
        })
        .collect()
}

/// `mix += channel`, sample by sample.
pub fn add_into(mix: &mut [f32], channel: &[f32]) {
    for (m, c) in mix.iter_mut().zip(channel) {
        *m += c;
    }
}
