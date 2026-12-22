//! Band-limited resampling (windowed sinc, polyphase table): reads a signal `step` input samples per output sample, so
//! a step above one plays it faster and higher. Used after a WSOLA stretch to change the key without changing the
//! speed.

/// Zero crossings of the sinc on each side, at the full cut-off (more when the cut-off is lowered).
const ZEROS: usize = 8;
/// Fractional positions the kernel is tabled at; a read uses the nearest.
const PHASES: usize = 512;

/// The kernel for one `step`, tabled.
pub struct Resampler {
    /// Taps on each side of the read position.
    half: usize,
    /// `PHASES + 1` rows of `2 * half` weights.
    table: Vec<f32>,
}

/// Kaiser window, beta 8, at `x` in -1..1.
fn kaiser(x: f64) -> f64 {
    const BETA: f64 = 8.0;
    bessel_i0(BETA * (1.0 - x * x).max(0.0).sqrt()) / bessel_i0(BETA)
}

fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..32 {
        term *= (x / (2.0 * k as f64)).powi(2);
        sum += term;
    }
    sum
}

fn sinc(x: f64) -> f64 {
    match x.abs() < 1e-9 {
        true => 1.0,
        false => (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x),
    }
}

impl Resampler {
    /// For reading `step` input samples per output sample. Above one the cut-off drops below the new Nyquist, so
    /// nothing folds back.
    pub fn new(step: f64) -> Self {
        let cutoff = 0.97 / step.max(1.0);
        let half = (ZEROS as f64 / cutoff).ceil() as usize;
        let mut table = Vec::with_capacity((PHASES + 1) * 2 * half);
        for p in 0..=PHASES {
            let phase = p as f64 / PHASES as f64;
            let row: Vec<f64> = (0..2 * half)
                .map(|k| {
                    let d = k as f64 - (half as f64 - 1.0) - phase;
                    cutoff * sinc(cutoff * d) * kaiser(d / half as f64)
                })
                .collect();
            // Each row sums to one: a constant stays the same constant
            let sum: f64 = row.iter().sum();
            table.extend(row.iter().map(|w| (w / sum) as f32));
        }
        Self { half, table }
    }

    /// `out[j]` = `input` read at `j * step` (zero past either end).
    pub fn process(&self, input: &[f32], out: &mut [f32], step: f64) {
        let taps = 2 * self.half;
        for (j, sample) in out.iter_mut().enumerate() {
            let at = j as f64 * step;
            let i = at.floor() as isize;
            let row = ((at - i as f64) * PHASES as f64).round() as usize;
            let weights = &self.table[row * taps..(row + 1) * taps];
            let first = i - (self.half as isize - 1);
            *sample = match first >= 0 && (first as usize + taps) <= input.len() {
                true => {
                    let window = &input[first as usize..first as usize + taps];
                    window.iter().zip(weights).map(|(x, w)| x * w).sum()
                }
                false => weights
                    .iter()
                    .enumerate()
                    .filter_map(|(k, w)| {
                        let n = first + k as isize;
                        (n >= 0 && (n as usize) < input.len()).then(|| input[n as usize] * w)
                    })
                    .sum(),
            };
        }
    }
}
