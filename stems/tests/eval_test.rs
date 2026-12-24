//! The scoring tool's readers and measures: a small dataset laid out like MoisesDB, as a folder and as a zip.

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};

use common::{Gain, SMALL};
use stems::eval::{score, sdr, silent, songs, Feed, Models, Scores, Track, Way};
use stems::types::{MdxSpec, Primary, Quality, Stem, Stereo};

const RATE: u32 = 44_100;

fn tone(hz: f32, len: usize, amp: f32) -> Vec<f32> {
    (0..len)
        .map(|i| (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin() * amp)
        .collect()
}

/// A 16-bit WAV of `channels` at `rate`.
fn wav(channels: &[Vec<f32>], rate: u32) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: channels.len() as u16,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut out = std::io::Cursor::new(Vec::new());
    let mut writer = hound::WavWriter::new(&mut out, spec).unwrap();
    for i in 0..channels[0].len() {
        for ch in channels {
            writer.write_sample((ch[i] * 32_767.0) as i16).unwrap();
        }
    }
    writer.finalize().unwrap();
    out.into_inner()
}

const SECS: usize = 4;

/// One song's files, by name: a lead male voice (440 Hz) all through, background vocals (660 Hz) only in its last
/// second, drums, a mono bass at 22.05 kHz, and a guitar; no piano.
fn song_files(dir: &str) -> Vec<(String, Vec<u8>)> {
    let len = SECS * RATE as usize;
    let late: Vec<f32> = (0..len)
        .map(|i| match i >= len - RATE as usize {
            true => (std::f32::consts::TAU * 660.0 * i as f32 / RATE as f32).sin() * 0.2,
            false => 0.0,
        })
        .collect();
    let json = r#"{"artist": "Band", "song": "Tune", "genre": "pop", "stems": [
        {"stemName": "vocals", "tracks": [
            {"id": "a", "trackType": "lead male singer", "extension": "wav", "has_bleed": false},
            {"id": "b", "trackType": "background vocals", "extension": "wav", "has_bleed": false}]},
        {"stemName": "drums", "tracks": [{"id": "c", "trackType": "kick drum", "extension": "wav"}]},
        {"stemName": "bass", "tracks": [{"id": "d", "trackType": "bass guitar", "extension": "wav"}]},
        {"stemName": "guitar", "tracks": [{"id": "e", "trackType": "acoustic guitar", "extension": "wav"}]}]}"#;
    vec![
        (format!("{dir}data.json"), json.as_bytes().to_vec()),
        (
            format!("{dir}vocals/a.wav"),
            wav(&[tone(440.0, len, 0.3), tone(440.0, len, 0.3)], RATE),
        ),
        (
            format!("{dir}vocals/b.wav"),
            wav(&[late.clone(), late], RATE),
        ),
        (
            format!("{dir}drums/c.wav"),
            wav(&[tone(60.0, len, 0.2), tone(60.0, len, 0.2)], RATE),
        ),
        (
            format!("{dir}bass/d.wav"),
            // Half the song's seconds at half the rate: a quarter of its samples
            wav(&[tone(110.0, len / 4, 0.25)], RATE / 2),
        ),
        (
            format!("{dir}guitar/e.wav"),
            wav(&[tone(330.0, len, 0.1), tone(330.0, len, 0.1)], RATE),
        ),
    ]
}

/// A temp folder holding the dataset unpacked and a zip of it (inside a top folder, as an archive often has).
fn dataset(name: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("stems-eval-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let folder = root.join("moisesdb");
    let mut files = song_files("provider/0002/");
    files.extend(song_files("provider/0001/"));
    for (name, bytes) in &files {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let zip_path = root.join("moisesdb.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, bytes) in &files {
        zip.start_file(format!("moisesdb_v0.1/{name}"), options)
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    (folder, zip_path)
}

fn max_diff(a: &Stereo, b: &Stereo) -> f32 {
    (0..2)
        .flat_map(|c| a[c].iter().zip(&b[c]).map(|(x, y)| (x - y).abs()))
        .fold(0.0, f32::max)
}

fn load_all(path: &Path) -> Vec<Track> {
    let (found, db) = songs(path, usize::MAX).unwrap();
    found.iter().map(|s| s.load(db.as_ref()).unwrap()).collect()
}

#[test]
fn test_moisesdb_songs_load_the_same_from_the_folder_and_the_zip() {
    let (folder, zip) = dataset("load");
    let (from_folder, from_zip) = (load_all(&folder), load_all(&zip));
    assert_eq!(from_folder.len(), 2);
    for (a, b) in from_folder.iter().zip(&from_zip) {
        assert_eq!(a.name, "Band - Tune");
        assert_eq!(
            a.truth.keys().collect::<Vec<_>>(),
            b.truth.keys().collect::<Vec<_>>()
        );
        assert!(max_diff(&a.mix, &b.mix) == 0.0);
    }
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn test_lead_backing_music_and_other_follow_from_the_tracks() {
    let (folder, _) = dataset("truth");
    let track = &load_all(&folder)[0];
    let len = SECS * RATE as usize;
    assert_eq!(track.mix[0].len(), len, "the longest stem's length");
    let stems: Vec<Stem> = track.truth.keys().copied().collect();
    // No piano in the song, so none to score
    assert_eq!(
        stems,
        [
            Stem::Vocals,
            Stem::Lead,
            Stem::Backing,
            Stem::Music,
            Stem::Drums,
            Stem::Bass,
            Stem::Guitar,
            Stem::Other
        ]
    );
    let lead = track.get(Stem::Lead).unwrap();
    let backing = track.get(Stem::Backing).unwrap();
    let vocals = track.get(Stem::Vocals).unwrap();
    let both: Stereo = std::array::from_fn(|c| {
        lead[c]
            .iter()
            .zip(&backing[c])
            .map(|(a, b)| a + b)
            .collect()
    });
    assert!(max_diff(&both, vocals) < 1e-6);
    // 16-bit files, so within a step or two
    assert!(max_diff(lead, &[tone(440.0, len, 0.3), tone(440.0, len, 0.3)]) < 2e-4);
    // The mono 22.05 kHz bass is on both sides at 44.1 kHz, over the first half only
    let bass = track.get(Stem::Bass).unwrap();
    assert_eq!(bass[0], bass[1]);
    assert!(bass[0][len / 2 + 2000..].iter().all(|s| s.abs() < 1e-3));
    // Other is the music without drums and bass: here the guitar
    let other = track.get(Stem::Other).unwrap();
    assert!(max_diff(other, track.get(Stem::Guitar).unwrap()) < 1e-6);
    let mut music = track.mix.clone();
    for c in 0..2 {
        for (m, v) in music[c].iter_mut().zip(&vocals[c]) {
            *m -= v;
        }
    }
    assert!(max_diff(&music, track.get(Stem::Music).unwrap()) < 1e-6);
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn test_a_cropped_song_keeps_the_part_with_backing_vocals() {
    let (folder, _) = dataset("crop");
    let mut track = load_all(&folder).remove(0);
    track.crop(1.0);
    assert_eq!(track.mix[0].len(), RATE as usize);
    // The last second, where the background vocals are
    assert!(track.get(Stem::Backing).is_some());
    let mut short = load_all(&folder).remove(0);
    short.crop(60.0);
    assert_eq!(
        short.mix[0].len(),
        SECS * RATE as usize,
        "longer than the song: all of it"
    );
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}

#[test]
fn test_sdr_and_silence() {
    let a: Stereo = [tone(440.0, 1000, 0.5), tone(440.0, 1000, 0.5)];
    let half: Stereo = std::array::from_fn(|c| a[c].iter().map(|v| v * 0.5).collect());
    // Off by half of itself: a quarter of the power, 6 dB
    assert!((sdr(&a, &half) - 6.02).abs() < 0.01);
    assert!(sdr(&a, &a) > 100.0);
    assert!(silent(&[vec![1e-3; 100], vec![1e-3; 100]]));
    assert!(!silent(&a));
}

#[test]
fn test_scoring_covers_lead_and_backing_when_the_song_has_them() {
    let (folder, _) = dataset("score");
    let track = load_all(&folder).remove(0);
    let way = |name: &str, primary: Primary, gain: f32| Way {
        name: name.to_string(),
        model: Gain(gain),
        spec: MdxSpec { primary, ..SMALL },
        qualities: vec![("", Quality::FAST)],
        feeds: vec![Feed::Voices, Feed::Song],
    };
    let mut models: Models<Gain, common::Shares> = Models {
        vocals: vec![way("keep", Primary::Vocals, 1.0)],
        karaoke: vec![way("half", Primary::Instrumental, 0.5)],
        drums: (Gain(0.5), SMALL),
        bass: (Gain(0.5), SMALL),
        demucs: None,
    };
    let mut scores = Scores::default();
    score(&mut models, &track, &mut scores).unwrap();
    let labels: Vec<&String> = scores.sdr.keys().collect();
    for want in [
        "lead: half on keep",
        "lead: half on the real voices",
        "backing: half on the real voices",
        "lead: half on the song",
        "backing: keep minus half on the song",
        "backing: the real voices minus half on the song",
        "vocals: keep",
        "drums: MDX-Net",
    ] {
        assert!(labels.iter().any(|l| *l == want), "{want} in {labels:?}");
    }
    assert!(
        !labels.iter().any(|l| l.starts_with("piano")),
        "no real piano"
    );
    let _ = std::fs::remove_dir_all(folder.parent().unwrap());
}
