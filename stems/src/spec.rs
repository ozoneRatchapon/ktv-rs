//! Short-time Fourier transform matching `torch.stft` / `torch.istft` with `center=True`, reflect padding and a periodic
//! Hann window: the transform the MDX-Net models were trained on.

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

pub struct Stft {
    n_fft: usize,
    hop: usize,
    window: Vec<f32>,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
}

impl Stft {
    pub fn new(n_fft: usize, hop: usize) -> Self {
        let mut planner = FftPlanner::new();
        let window = (0..n_fft)
            .map(|k| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / n_fft as f32).cos())
            .collect();
        Self {
            n_fft,
            hop,
            window,
            forward: planner.plan_fft_forward(n_fft),
            inverse: planner.plan_fft_inverse(n_fft),
        }
    }

    /// Frequency bins per frame: 0 Hz up to Nyquist.
    pub fn bins(&self) -> usize {
        self.n_fft / 2 + 1
    }

    /// Frames for a signal of `len` samples: frame `t` is centred on sample `t * hop`.
    pub fn frames(&self, len: usize) -> usize {
        1 + len / self.hop
    }

    /// Spectrum of one channel, frame-major (`frames * bins`). The signal must be longer than half a window.
    pub fn forward(&self, signal: &[f32]) -> Vec<Complex32> {
        let (half, bins, frames) = (self.n_fft / 2, self.bins(), self.frames(signal.len()));
        let last = signal.len() as isize - 1;
        let mut out = Vec::with_capacity(frames * bins);
        let mut buf = vec![Complex32::default(); self.n_fft];
        for t in 0..frames {
            for (k, slot) in buf.iter_mut().enumerate() {
                let i = (t * self.hop + k) as isize - half as isize;
                let i = match i {
                    i if i < 0 => -i,
                    i if i > last => 2 * last - i,
                    i => i,
                };
                *slot = Complex32::new(signal[i as usize] * self.window[k], 0.0);
            }
            self.forward.process(&mut buf);
            out.extend_from_slice(&buf[..bins]);
        }
        out
    }

    /// Signal of `len` samples back from a frame-major spectrum (`frames * bins`, as `forward` returns).
    pub fn inverse(&self, spectrum: &[Complex32], len: usize) -> Vec<f32> {
        let (n, half, bins) = (self.n_fft, self.n_fft / 2, self.bins());
        let frames = spectrum.len() / bins;
        let span = n + self.hop * frames.saturating_sub(1);
        let (mut sum, mut weight) = (vec![0.0f32; span], vec![0.0f32; span]);
        let mut buf = vec![Complex32::default(); n];
        let scale = 1.0 / n as f32;
        for (t, frame) in spectrum.chunks_exact(bins).enumerate() {
            buf[..bins].copy_from_slice(frame);
            for k in 1..n - bins + 1 {
                buf[n - k] = frame[k].conj();
            }
            self.inverse.process(&mut buf);
            let at = t * self.hop;
            for (k, value) in buf.iter().enumerate() {
                sum[at + k] += value.re * scale * self.window[k];
                weight[at + k] += self.window[k] * self.window[k];
            }
        }
        (half..half + len)
            .map(|i| match weight.get(i) {
                Some(&w) if w > 1e-8 => sum[i] / w,
                _ => 0.0,
            })
            .collect()
    }
}
