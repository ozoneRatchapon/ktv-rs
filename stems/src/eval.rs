//! Scoring separation against songs whose real stems are known (MUSDB18 `.stem.mp4` files): each way of splitting
//! is run on every song and its stems compared with the real ones by signal-to-distortion ratio, in dB (higher is
//! better; the measure of the Music Demixing challenges: the whole song, both channels, at once).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::audio::decode_stream;
use crate::demucs::{separate_wave, DemucsSpec, WaveModel};
use crate::mdx::{minus, separate, SpecModel};
use crate::types::{Error, MdxSpec, Quality, Stereo};

/// A song and its real stems.
pub struct Track {
    pub name: String,
    pub mix: Stereo,
    pub drums: Stereo,
    pub bass: Stereo,
    pub other: Stereo,
    pub vocals: Stereo,
}

impl Track {
    /// A MUSDB18 `.stem.mp4`: mix, drums, bass, other, vocals.
    pub fn load(path: &Path) -> Result<Track, Error> {
        let stream = |n| decode_stream(path, Some(n));
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .trim_end_matches(".stem.mp4")
            .to_string();
        let [mix, drums, bass, other, vocals] = [0, 1, 2, 3, 4].map(stream);
        Ok(Track {
            name,
            mix: mix?,
            drums: drums?,
            bass: bass?,
            other: other?,
            vocals: vocals?,
        })
    }

    /// Everything but the vocals.
    pub fn music(&self) -> Stereo {
        add(&add(&self.drums, &self.bass), &self.other)
    }
}

/// The `.stem.mp4` files under `dir`, sorted, at most `limit`.
pub fn tracks(dir: &Path, limit: usize) -> Result<Vec<PathBuf>, Error> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".stem.mp4"))
        .collect();
    found.sort();
    found.truncate(limit);
    Ok(found)
}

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

pub fn add(a: &Stereo, b: &Stereo) -> Stereo {
    std::array::from_fn(|c| a[c].iter().zip(&b[c]).map(|(x, y)| x + y).collect())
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

/// The models scored.
pub struct Models<M: SpecModel, W: WaveModel> {
    pub vocals: (M, MdxSpec),
    /// The slower, better vocal model, if loaded.
    pub roformer: Option<(M, MdxSpec)>,
    pub drums: (M, MdxSpec),
    pub bass: (M, MdxSpec),
    /// Demucs, 6 sources (drums, bass, other, vocals, guitar, piano), if loaded.
    pub demucs: Option<(W, DemucsSpec)>,
}

/// Per way of splitting and stem ("vocals: overlap 2"), its score on each song; and the seconds each way took.
#[derive(Default)]
pub struct Scores {
    pub sdr: BTreeMap<String, Vec<f64>>,
    pub secs: BTreeMap<String, f64>,
}

impl Scores {
    fn add(&mut self, label: &str, reference: &Stereo, estimate: &Stereo) {
        self.sdr
            .entry(label.to_string())
            .or_default()
            .push(sdr(reference, estimate));
    }

    fn time<T>(&mut self, label: &str, run: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let out = run();
        *self.secs.entry(label.to_string()).or_default() += started.elapsed().as_secs_f64();
        out
    }

    /// A Markdown table: each label's median and mean over the songs.
    pub fn table(&self) -> String {
        let mut out =
            String::from("| stem: way | median SDR (dB) | mean | songs |\n|---|---:|---:|---:|\n");
        for (label, values) in &self.sdr {
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            out += &format!(
                "| {label} | {:.2} | {mean:.2} | {} |\n",
                median(values),
                values.len()
            );
        }
        out += "\n| way | seconds, all songs |\n|---|---:|\n";
        for (label, secs) in &self.secs {
            out += &format!("| {label} | {secs:.1} |\n");
        }
        out
    }
}

/// The ways of getting the voices out that are scored.
const VOCAL_WAYS: [(&str, Quality); 4] = [
    ("fast", Quality::FAST),
    (
        "overlap 2",
        Quality {
            overlap: 2,
            denoise: false,
        },
    ),
    (
        "denoise",
        Quality {
            overlap: 1,
            denoise: true,
        },
    ),
    (
        "overlap 2 + denoise",
        Quality {
            overlap: 2,
            denoise: true,
        },
    ),
];

/// Scores every way on `track`, adding to `scores`.
pub fn score<M: SpecModel, W: WaveModel>(
    models: &mut Models<M, W>,
    track: &Track,
    scores: &mut Scores,
) -> Result<(), Error> {
    let music = track.music();
    let quiet = |_: usize, _: usize| {};
    let mut voices: BTreeMap<&str, Stereo> = BTreeMap::new();
    for (way, quality) in VOCAL_WAYS {
        let (model, spec) = &mut models.vocals;
        let out = scores.time(&format!("vocals: {way}"), || {
            separate(model, spec, &track.mix, quality, quiet)
        })?;
        scores.add(&format!("vocals: {way}"), &track.vocals, &out);
        scores.add(&format!("music: {way}"), &music, &minus(&track.mix, &out));
        voices.insert(way, out);
    }
    if let Some((model, spec)) = &mut models.roformer {
        for (way, quality) in [VOCAL_WAYS[0], VOCAL_WAYS[1]] {
            let label = format!("vocals: RoFormer {way}");
            let out = scores.time(&label, || separate(model, spec, &track.mix, quality, quiet))?;
            scores.add(&label, &track.vocals, &out);
            scores.add(
                &format!("music: RoFormer {way}"),
                &music,
                &minus(&track.mix, &out),
            );
        }
    }
    // The instruments from the music as the fast way leaves it, as the split does
    let rest = minus(&track.mix, &voices["fast"]);
    let (model, spec) = &mut models.drums;
    let drums = scores.time("drums + bass: MDX-Net", || {
        separate(model, spec, &rest, Quality::FAST, quiet)
    })?;
    let (model, spec) = &mut models.bass;
    let bass = scores.time("drums + bass: MDX-Net", || {
        separate(model, spec, &minus(&rest, &drums), Quality::FAST, quiet)
    })?;
    scores.add("drums: MDX-Net", &track.drums, &drums);
    scores.add("bass: MDX-Net", &track.bass, &bass);
    scores.add(
        "other: MDX-Net",
        &track.other,
        &minus(&minus(&rest, &drums), &bass),
    );
    let Some((demucs, spec)) = &mut models.demucs else {
        return Ok(());
    };
    // Demucs on the music (as the guitar / piano split runs it) and on the whole song
    let from_music = scores.time("demucs on the music", || {
        separate_wave(demucs, spec, &rest, quiet)
    })?;
    let from_mix = scores.time("demucs on the song", || {
        separate_wave(demucs, spec, &track.mix, quiet)
    })?;
    let (d_drums, d_bass) = (&from_music[0], &from_music[1]);
    scores.add("drums: Demucs", &track.drums, d_drums);
    scores.add("bass: Demucs", &track.bass, d_bass);
    scores.add(
        "other: Demucs (rest)",
        &track.other,
        &minus(&minus(&rest, d_drums), d_bass),
    );
    scores.add("drums: Demucs on the song", &track.drums, &from_mix[0]);
    scores.add("bass: Demucs on the song", &track.bass, &from_mix[1]);
    scores.add(
        "drums: mean of both",
        &track.drums,
        &mean(&[&drums, d_drums]),
    );
    scores.add("bass: mean of both", &track.bass, &mean(&[&bass, d_bass]));
    let d_vocals = &from_mix[3];
    scores.add("vocals: Demucs", &track.vocals, d_vocals);
    for way in ["fast", "overlap 2 + denoise"] {
        let both = mean(&[&voices[way], d_vocals]);
        scores.add(
            &format!("vocals: {way}, mean with Demucs"),
            &track.vocals,
            &both,
        );
        scores.add(
            &format!("music: {way}, mean with Demucs"),
            &music,
            &minus(&track.mix, &both),
        );
    }
    Ok(())
}
