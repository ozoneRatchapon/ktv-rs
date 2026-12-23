//! The mix as heard (plan 005 M1): every stem at its gain, added up, then 16-bit samples for a file.

/// Highest 16-bit sample as a fraction of full scale; a louder mix is turned down to it as a whole, not clipped.
pub const CEILING: f32 = 32_767.0 / 32_768.0;

/// `mix += channel * gain`, sample by sample (the shorter length).
pub fn add_scaled(mix: &mut [f32], channel: &[f32], gain: f32) {
    for (m, c) in mix.iter_mut().zip(channel) {
        *m += c * gain;
    }
}

/// `stems` (each `[left, right]`) at `gains`, added up; as long as the first stem.
pub fn mix(stems: &[[&[f32]; 2]], gains: &[f32]) -> [Vec<f32>; 2] {
    let len = stems.first().map_or(0, |s| s[0].len());
    std::array::from_fn(|c| {
        let mut out = vec![0.0; len];
        for (stem, &gain) in stems.iter().zip(gains) {
            if gain != 0.0 {
                add_scaled(&mut out, stem[c], gain);
            }
        }
        out
    })
}

/// The gain that brings the loudest sample of `channels` down to [`CEILING`]; 1 when it is not over.
pub fn safe_gain(channels: [&[f32]; 2]) -> f32 {
    let peak = channels
        .iter()
        .flat_map(|ch| ch.iter())
        .fold(0.0f32, |p, s| p.max(s.abs()));
    match peak > CEILING {
        true => CEILING / peak,
        false => 1.0,
    }
}

/// Triangular dither noise of ±1 step, from a fixed seed so the same mix gives the same file.
struct Dither(u32);

impl Dither {
    fn next(&mut self) -> f32 {
        // xorshift32
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x as f32 / u32::MAX as f32
    }

    fn triangular(&mut self) -> f32 {
        self.next() - self.next()
    }
}

/// 16-bit samples of `channels`, turned down by [`safe_gain`] if needed and dithered. Exact silence stays silent.
pub fn to_pcm16(channels: [&[f32]; 2]) -> [Vec<i32>; 2] {
    let gain = safe_gain(channels) * 32_768.0;
    let mut dither = Dither(0x9E37_79B9);
    std::array::from_fn(|c| {
        channels[c]
            .iter()
            .map(|&s| match s == 0.0 {
                true => 0,
                false => (s * gain + dither.triangular())
                    .round()
                    .clamp(-32_768.0, 32_767.0) as i32,
            })
            .collect()
    })
}
