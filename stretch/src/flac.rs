//! A small FLAC encoder for 16-bit stereo: fixed blocks, fixed predictors (orders 0 to 4), partitioned Rice residuals,
//! and per block the best of left/right, left/side, side/right and mid/side. About three quarters of the WAV size on
//! music (ffmpeg, with LPC, gets a few per cent less); lossless, so the file decodes to exactly the 16-bit samples
//! given.

/// Samples per channel per frame (the last frame may be shorter).
pub const BLOCK: usize = 4096;
const BITS: u32 = 16;
const MAX_ORDER: usize = 4;
const MAX_PARTITION_ORDER: u32 = 8;
/// Highest Rice parameter with 4-bit parameters (15 is the escape code).
const MAX_RICE: u32 = 14;

/// A FLAC file of `channels` (equal lengths, samples within 16 bits) at `sample_rate`.
pub fn encode(channels: [&[i32]; 2], sample_rate: u32) -> Vec<u8> {
    let len = channels[0].len().min(channels[1].len());
    let mut out = Bits::default();
    stream_info(&mut out, len as u64, sample_rate);
    for (n, start) in (0..len).step_by(BLOCK).enumerate() {
        let end = (start + BLOCK).min(len);
        frame(
            &mut out,
            n as u64,
            [&channels[0][start..end], &channels[1][start..end]],
            sample_rate,
        );
    }
    out.bytes
}

/// "fLaC" and the one metadata block, STREAMINFO (frame sizes and MD5 left as unknown, which the format allows).
fn stream_info(out: &mut Bits, total: u64, sample_rate: u32) {
    out.bytes.extend_from_slice(b"fLaC");
    out.put(1, 1); // last metadata block
    out.put(0, 7); // STREAMINFO
    out.put(34, 24);
    out.put(BLOCK as u64, 16);
    out.put(BLOCK as u64, 16);
    out.put(0, 24);
    out.put(0, 24);
    out.put(sample_rate as u64, 20);
    out.put(1, 3); // two channels
    out.put((BITS - 1) as u64, 5);
    out.put(total >> 32, 4);
    out.put(total & 0xFFFF_FFFF, 32);
    out.bytes.extend_from_slice(&[0; 16]);
}

/// How the two channels of a frame are stored.
#[derive(Clone, Copy)]
enum Stereo {
    LeftRight,
    LeftSide,
    SideRight,
    MidSide,
}

impl Stereo {
    fn code(self) -> u64 {
        match self {
            Stereo::LeftRight => 0b0001,
            Stereo::LeftSide => 0b1000,
            Stereo::SideRight => 0b1001,
            Stereo::MidSide => 0b1010,
        }
    }
}

fn frame(out: &mut Bits, number: u64, channels: [&[i32]; 2], sample_rate: u32) {
    let n = channels[0].len();
    let [left, right] = channels;
    let side: Vec<i32> = left.iter().zip(right).map(|(l, r)| l - r).collect();
    let mid: Vec<i32> = left.iter().zip(right).map(|(l, r)| (l + r) >> 1).collect();
    let plans = [
        Subframe::plan(left, BITS),
        Subframe::plan(right, BITS),
        Subframe::plan(&side, BITS + 1),
        Subframe::plan(&mid, BITS),
    ];
    let [l, r, s, m] = plans.each_ref().map(|p| p.bits);
    let choices = [
        (Stereo::LeftRight, l + r),
        (Stereo::LeftSide, l + s),
        (Stereo::SideRight, s + r),
        (Stereo::MidSide, m + s),
    ];
    let stereo = choices
        .iter()
        .min_by_key(|(_, bits)| *bits)
        .map_or(Stereo::LeftRight, |c| c.0);
    let start = out.bytes.len();
    header(out, number, n, sample_rate, stereo);
    let [pl, pr, ps, pm] = plans;
    let (first, second) = match stereo {
        Stereo::LeftRight => ((left, pl), (right, pr)),
        Stereo::LeftSide => ((left, pl), (&side[..], ps)),
        Stereo::SideRight => ((&side[..], ps), (right, pr)),
        Stereo::MidSide => ((&mid[..], pm), (&side[..], ps)),
    };
    first.1.write(out, first.0);
    second.1.write(out, second.0);
    out.align();
    let crc = crc16(&out.bytes[start..]);
    out.put(crc as u64, 16);
}

fn header(out: &mut Bits, number: u64, n: usize, sample_rate: u32, stereo: Stereo) {
    let start = out.bytes.len();
    out.put(0b11_1111_1111_1110, 14); // sync
    out.put(0, 1);
    out.put(0, 1); // fixed block size
    let block_code = match n {
        BLOCK => 0b1100,
        _ => 0b0111, // 16-bit (n - 1) follows
    };
    out.put(block_code, 4);
    out.put(rate_code(sample_rate), 4);
    out.put(stereo.code(), 4);
    out.put(0b100, 3); // 16 bits per sample
    out.put(0, 1);
    utf8(out, number);
    if block_code == 0b0111 {
        out.put((n - 1) as u64, 16);
    }
    let crc = crc8(&out.bytes[start..]);
    out.put(crc as u64, 8);
}

/// The frame header's sample rate code (0: as in STREAMINFO).
fn rate_code(sample_rate: u32) -> u64 {
    match sample_rate {
        88_200 => 1,
        176_400 => 2,
        192_000 => 3,
        8_000 => 4,
        16_000 => 5,
        22_050 => 6,
        24_000 => 7,
        32_000 => 8,
        44_100 => 9,
        48_000 => 10,
        96_000 => 11,
        _ => 0,
    }
}

/// The frame number, coded like UTF-8.
fn utf8(out: &mut Bits, value: u64) {
    if value < 0x80 {
        return out.put(value, 8);
    }
    let extra = match value {
        0..0x800 => 1,
        0x800..0x1_0000 => 2,
        0x1_0000..0x20_0000 => 3,
        0x20_0000..0x400_0000 => 4,
        _ => 5,
    };
    // As many leading ones as bytes, then a zero, then the value's top bits
    let marker = (0xFFu64 << (7 - extra)) & 0xFF;
    out.put(marker | (value >> (6 * extra)), 8);
    for i in (0..extra).rev() {
        out.put(0x80 | ((value >> (6 * i)) & 0x3F), 8);
    }
}

/// How one channel of a frame is coded.
enum Kind {
    Constant,
    Verbatim,
    /// Fixed predictor of this order, its residual in `2^partition_order` partitions with these Rice parameters.
    Fixed {
        order: usize,
        partition_order: u32,
        rice: Vec<u32>,
    },
}

struct Subframe {
    kind: Kind,
    bits_per_sample: u32,
    /// Estimated size, bits.
    bits: u64,
}

impl Subframe {
    /// The smallest coding of `samples` found.
    fn plan(samples: &[i32], bits_per_sample: u32) -> Subframe {
        let n = samples.len();
        let header = 8;
        if samples.iter().all(|&s| s == samples[0]) {
            return Subframe {
                kind: Kind::Constant,
                bits_per_sample,
                bits: header + bits_per_sample as u64,
            };
        }
        let mut best = Subframe {
            kind: Kind::Verbatim,
            bits_per_sample,
            bits: header + n as u64 * bits_per_sample as u64,
        };
        for order in 0..=MAX_ORDER.min(n.saturating_sub(1)) {
            let residual = residual(samples, order);
            let (partition_order, rice, bits) = partitions(&residual, n, order);
            let total = header + (order as u64) * bits_per_sample as u64 + 6 + bits;
            if total < best.bits {
                best = Subframe {
                    kind: Kind::Fixed {
                        order,
                        partition_order,
                        rice,
                    },
                    bits_per_sample,
                    bits: total,
                };
            }
        }
        best
    }

    fn write(&self, out: &mut Bits, samples: &[i32]) {
        let bps = self.bits_per_sample;
        out.put(0, 1);
        match &self.kind {
            Kind::Constant => {
                out.put(0, 6);
                out.put(0, 1);
                out.signed(samples[0], bps);
            }
            Kind::Verbatim => {
                out.put(1, 6);
                out.put(0, 1);
                samples.iter().for_each(|&s| out.signed(s, bps));
            }
            Kind::Fixed {
                order,
                partition_order,
                rice,
            } => {
                out.put(0b001000 | *order as u64, 6);
                out.put(0, 1);
                samples[..*order].iter().for_each(|&s| out.signed(s, bps));
                out.put(0, 2); // Rice, 4-bit parameters
                out.put(*partition_order as u64, 4);
                let residual = residual(samples, *order);
                let size = samples.len() >> partition_order;
                let mut at = 0;
                for (p, &k) in rice.iter().enumerate() {
                    let count = if p == 0 { size - order } else { size };
                    out.put(k as u64, 4);
                    for &r in &residual[at..at + count] {
                        out.rice(fold(r), k);
                    }
                    at += count;
                }
            }
        }
    }
}

/// What the fixed predictor of `order` misses, from sample `order` on.
fn residual(x: &[i32], order: usize) -> Vec<i32> {
    (order..x.len())
        .map(|i| match order {
            0 => x[i],
            1 => x[i] - x[i - 1],
            2 => x[i] - 2 * x[i - 1] + x[i - 2],
            3 => x[i] - 3 * x[i - 1] + 3 * x[i - 2] - x[i - 3],
            _ => x[i] - 4 * x[i - 1] + 6 * x[i - 2] - 4 * x[i - 3] + x[i - 4],
        })
        .collect()
}

/// Signed to unsigned for Rice coding: 0, -1, 1, -2, 2... as 0, 1, 2, 3, 4...
fn fold(r: i32) -> u32 {
    ((r << 1) ^ (r >> 31)) as u32
}

/// The best partition order for `residual` (of a block of `n` after a predictor of `order`), its Rice parameters and
/// the estimated bits of the partitions.
fn partitions(residual: &[i32], n: usize, order: usize) -> (u32, Vec<u32>, u64) {
    // Finest usable level: partitions of equal size, each longer than the warm-up
    let mut finest = 0;
    while finest < MAX_PARTITION_ORDER
        && n.is_multiple_of(1 << (finest + 1))
        && (n >> (finest + 1)) > order
    {
        finest += 1;
    }
    let size = n >> finest;
    let mut sums: Vec<(u64, u64)> = (0..1usize << finest)
        .map(|p| {
            let (from, to) = match p {
                0 => (0, size - order),
                _ => (p * size - order, (p + 1) * size - order),
            };
            let part = &residual[from..to];
            (
                part.len() as u64,
                part.iter().map(|&r| fold(r) as u64).sum(),
            )
        })
        .collect();
    let mut best: Option<(u32, Vec<u32>, u64)> = None;
    for level in (0..=finest).rev() {
        let (rice, bits): (Vec<u32>, Vec<u64>) = sums.iter().map(|&(c, s)| rice_for(c, s)).unzip();
        let total = bits.iter().sum::<u64>() + 4 * rice.len() as u64;
        if best.as_ref().is_none_or(|b| total < b.2) {
            best = Some((level, rice, total));
        }
        sums = sums
            .chunks(2)
            .map(|p| {
                (
                    p[0].0 + p.get(1).map_or(0, |q| q.0),
                    p[0].1 + p.get(1).map_or(0, |q| q.1),
                )
            })
            .collect();
    }
    best.unwrap_or((0, vec![0], 0))
}

/// The Rice parameter for `count` folded values summing to `sum`, and their estimated bits.
fn rice_for(count: u64, sum: u64) -> (u32, u64) {
    (0..=MAX_RICE)
        .map(|k| (k, count * (k as u64 + 1) + (sum >> k)))
        .min_by_key(|&(_, bits)| bits)
        .unwrap_or((0, 0))
}

/// Bits, most significant first.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    /// The low `bits` (up to 32) of `value`.
    fn put(&mut self, value: u64, bits: u32) {
        if bits == 0 {
            return;
        }
        self.acc = (self.acc << bits) | (value & ((1u64 << bits) - 1));
        self.n += bits;
        while self.n >= 8 {
            self.n -= 8;
            self.bytes.push((self.acc >> self.n) as u8);
        }
        self.acc &= (1u64 << self.n) - 1;
    }

    fn signed(&mut self, value: i32, bits: u32) {
        self.put(value as i64 as u64, bits);
    }

    fn rice(&mut self, value: u32, k: u32) {
        let mut q = value >> k;
        while q >= 32 {
            self.put(0, 32);
            q -= 32;
        }
        self.put(1, q + 1);
        self.put(value as u64, k);
    }

    /// Zeros to the next byte.
    fn align(&mut self) {
        if self.n > 0 {
            self.put(0, 8 - self.n);
        }
    }
}

const fn crc_table(poly: u16, width: u32) -> [u16; 256] {
    let mut table = [0u16; 256];
    let top = 1u16 << (width - 1);
    let mask = if width == 16 {
        0xFFFF
    } else {
        (1u16 << width) - 1
    };
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u16) << (width - 8);
        let mut b = 0;
        while b < 8 {
            crc = if crc & top != 0 {
                (crc << 1) ^ poly
            } else {
                crc << 1
            };
            b += 1;
        }
        table[i] = crc & mask;
        i += 1;
    }
    table
}

const CRC8: [u16; 256] = crc_table(0x07, 8);
const CRC16: [u16; 256] = crc_table(0x8005, 16);

fn crc8(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0u8, |crc, &b| CRC8[(crc ^ b) as usize] as u8)
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |crc, &b| {
        (crc << 8) ^ CRC16[((crc >> 8) as u8 ^ b) as usize]
    })
}
