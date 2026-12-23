use ktv_stretch::export::{encode, Format};
use ktv_stretch::flac::BLOCK;
use ktv_stretch::mixdown::{mix, safe_gain, to_pcm16, CEILING};

const RATE: u32 = 44_100;

/// Two tones and a little noise, different per channel: like music to the encoder.
fn music(len: usize, amp: f32) -> [Vec<f32>; 2] {
    let mut seed = 1u32;
    let mut noise = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    };
    std::array::from_fn(|c| {
        (0..len)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let hz = [220.0, 330.0][c];
                amp * (0.6 * (std::f32::consts::TAU * hz * t).sin()
                    + 0.3 * (std::f32::consts::TAU * hz * 2.5 * t).sin()
                    + 0.01 * noise())
            })
            .collect()
    })
}

fn decode_flac(bytes: &[u8]) -> (claxon::metadata::StreamInfo, [Vec<i32>; 2]) {
    let mut reader = claxon::FlacReader::new(bytes).expect("a FLAC stream");
    let info = reader.streaminfo();
    let mut out = [Vec::new(), Vec::new()];
    for (i, s) in reader.samples().enumerate() {
        out[i % 2].push(s.expect("a sample"));
    }
    (info, out)
}

fn wav_samples(bytes: &[u8]) -> [Vec<i32>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for (i, b) in bytes[44..].as_chunks::<2>().0.iter().enumerate() {
        out[i % 2].push(i16::from_le_bytes(*b) as i32);
    }
    out
}

#[test]
fn test_flac_decodes_to_exactly_the_16_bit_samples_at_any_length() {
    for len in [
        1,
        2,
        5,
        4095,
        BLOCK,
        BLOCK + 1,
        3 * BLOCK + 17,
        130 * BLOCK + 3,
    ] {
        let sound = music(len, 0.5);
        let channels = [&sound[0][..], &sound[1][..]];
        let (info, decoded) = decode_flac(&encode(channels, RATE, Format::Flac));
        assert_eq!(info.sample_rate, RATE);
        assert_eq!((info.channels, info.bits_per_sample), (2, 16));
        assert_eq!(info.samples, Some(len as u64));
        assert_eq!(decoded, to_pcm16(channels), "length {len}");
    }
}

#[test]
fn test_flac_handles_silence_a_constant_loud_noise_and_one_side() {
    let len = 2 * BLOCK + 100;
    let mut seed = 7u32;
    let loud: Vec<f32> = (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        })
        .collect();
    let cases: [[Vec<f32>; 2]; 4] = [
        [vec![0.0; len], vec![0.0; len]],
        [vec![0.25; len], vec![-0.25; len]],
        [loud.clone(), loud.iter().rev().copied().collect()],
        [music(len, 0.9)[0].clone(), vec![0.0; len]],
    ];
    for (n, sound) in cases.iter().enumerate() {
        let channels = [&sound[0][..], &sound[1][..]];
        let (_, decoded) = decode_flac(&encode(channels, RATE, Format::Flac));
        assert_eq!(decoded, to_pcm16(channels), "case {n}");
    }
}

#[test]
fn test_flac_is_well_under_the_wav_size_for_music() {
    let sound = music(10 * RATE as usize, 0.5);
    let channels = [&sound[0][..], &sound[1][..]];
    let (flac, wav) = (
        encode(channels, RATE, Format::Flac).len(),
        encode(channels, RATE, Format::Wav).len(),
    );
    assert!(flac * 10 < wav * 7, "flac {flac} of wav {wav}");
}

#[test]
fn test_the_same_left_and_right_store_as_mid_side() {
    let sound = music(BLOCK * 4, 0.5);
    let mono = [&sound[0][..], &sound[0][..]];
    let stereo = [&sound[0][..], &sound[1][..]];
    // The side of a mono mix is silence, so it costs next to nothing
    let (one, two) = (
        encode(mono, RATE, Format::Flac).len(),
        encode(stereo, RATE, Format::Flac).len(),
    );
    assert!(one * 10 < two * 6, "mono {one}, stereo {two}");
}

#[test]
fn test_wav_holds_the_header_and_the_16_bit_samples() {
    let sound = music(1000, 0.5);
    let channels = [&sound[0][..], &sound[1][..]];
    let bytes = encode(channels, 48_000, Format::Wav);
    assert_eq!(bytes.len(), 44 + 1000 * 4);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..16], b"WAVEfmt ");
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        48_000
    );
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
    assert_eq!(wav_samples(&bytes), to_pcm16(channels));
}

#[test]
fn test_samples_land_on_the_nearest_16_bit_step_give_or_take_the_dither() {
    let sound = music(5000, 0.5);
    let pcm = to_pcm16([&sound[0], &sound[1]]);
    for c in 0..2 {
        let worst = sound[c]
            .iter()
            .zip(&pcm[c])
            .map(|(f, &i)| (f * 32_768.0 - i as f32).abs())
            .fold(0.0, f32::max);
        assert!(worst <= 1.5, "channel {c} is {worst} steps off");
    }
    assert_eq!(
        to_pcm16([&[0.0; 10], &[0.0; 10]]),
        [vec![0; 10], vec![0; 10]]
    );
}

#[test]
fn test_the_mix_adds_each_stem_at_its_gain_and_is_turned_down_rather_than_clipped() {
    let a = [vec![0.5f32, -0.5, 0.25], vec![0.1, 0.2, 0.3]];
    let b = [vec![0.5f32, 0.5, 0.5], vec![1.0, 1.0, 1.0]];
    let stems = [[&a[0][..], &a[1][..]], [&b[0][..], &b[1][..]]];
    let out = mix(&stems, &[1.0, 0.5]);
    assert_eq!(out, [vec![0.75, -0.25, 0.5], vec![0.6, 0.7, 0.8]]);
    assert_eq!(mix(&stems, &[0.0, 0.0]), [vec![0.0; 3], vec![0.0; 3]]);
    let loud = mix(&stems, &[1.0, 2.0]);
    let gain = safe_gain([&loud[0], &loud[1]]);
    assert!((gain - CEILING / 2.3).abs() < 1e-6, "gain {gain}");
    let pcm = to_pcm16([&loud[0], &loud[1]]);
    assert!(
        pcm[1][2] >= 32_766,
        "the loudest sample is at the ceiling, not {}",
        pcm[1][2]
    );
    assert_eq!(safe_gain([&out[0], &out[1]]), 1.0);
}
