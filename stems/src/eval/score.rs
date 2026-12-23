//! Each way of splitting run on a song and scored against its real stems.

use std::collections::BTreeMap;
use std::time::Instant;

use super::metrics::{mean, median, sdr};
use super::track::Track;
use crate::demucs::{separate_wave, DemucsSpec, WaveModel};
use crate::mdx::{minus, separate, SpecModel};
use crate::types::{Error, MdxSpec, Primary, Quality, Stem, Stereo};

/// A model scored, the qualities it is run at (a label for each), and for a lead / backing model what it is fed.
pub struct Way<M: SpecModel> {
    pub name: String,
    pub model: M,
    pub spec: MdxSpec,
    pub qualities: Vec<(&'static str, Quality)>,
    pub feeds: Vec<Feed>,
}

/// What a lead / backing model is fed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    /// The voices (as the split does with KARA 2): lead out, backing the rest.
    Voices,
    /// The whole song (as the RoFormer karaoke model was trained): lead out; the backing is the voices without it.
    Song,
}

/// The models scored.
pub struct Models<M: SpecModel, W: WaveModel> {
    /// Voices from the song. The first model at its last quality is what the split uses: the instruments are scored
    /// on the music it leaves.
    pub vocals: Vec<Way<M>>,
    /// Lead from backing, each fed every vocal model's voices (at its last quality) and the real voices.
    pub karaoke: Vec<Way<M>>,
    pub drums: (M, MdxSpec),
    pub bass: (M, MdxSpec),
    /// Demucs, 6 sources (drums, bass, other, vocals, guitar, piano), if loaded.
    pub demucs: Option<(W, DemucsSpec)>,
}

/// Per way of splitting and stem ("vocals: Voc FT overlap 2"), its score on each song; and the seconds each way took.
#[derive(Default)]
pub struct Scores {
    pub sdr: BTreeMap<String, Vec<f64>>,
    pub secs: BTreeMap<String, f64>,
}

impl Scores {
    /// Scores `estimate` against the song's real `stem`, if the song has it.
    fn add(&mut self, label: &str, track: &Track, stem: Stem, estimate: &Stereo) {
        if let Some(truth) = track.get(stem) {
            self.add_against(label, truth, estimate);
        }
    }

    fn add_against(&mut self, label: &str, truth: &Stereo, estimate: &Stereo) {
        self.sdr
            .entry(label.to_string())
            .or_default()
            .push(sdr(truth, estimate));
    }

    fn time<T>(&mut self, label: &str, run: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let out = run();
        *self.secs.entry(label.to_string()).or_default() += started.elapsed().as_secs_f64();
        out
    }

    /// A Markdown table: each label's median and mean over the songs that have that stem.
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

/// `(lead, backing)` of `voices` by a lead / backing model, whichever its output is.
fn lead_backing<M: SpecModel>(
    way: &mut Way<M>,
    quality: Quality,
    voices: &Stereo,
) -> Result<(Stereo, Stereo), Error> {
    let out = separate(&mut way.model, &way.spec, voices, quality, |_, _| {})?;
    let rest = minus(voices, &out);
    Ok(match way.spec.primary {
        // Its output is everything but the lead
        Primary::Instrumental => (rest, out),
        Primary::Vocals | Primary::Instrument => (out, rest),
    })
}

/// Scores every way on `track`, adding to `scores`.
pub fn score<M: SpecModel, W: WaveModel>(
    models: &mut Models<M, W>,
    track: &Track,
    scores: &mut Scores,
) -> Result<(), Error> {
    let quiet = |_: usize, _: usize| {};
    // Voices: every model at every quality; the last quality of each is fed on
    let mut voices: Vec<(String, Stereo)> = Vec::new();
    for way in &mut models.vocals {
        let mut last = None;
        for (quality_name, quality) in way.qualities.clone() {
            let label = format!("{} {quality_name}", way.name)
                .trim_end()
                .to_string();
            let out = scores.time(&format!("vocals: {label}"), || {
                separate(&mut way.model, &way.spec, &track.mix, quality, quiet)
            })?;
            scores.add(&format!("vocals: {label}"), track, Stem::Vocals, &out);
            scores.add(
                &format!("music: {label}"),
                track,
                Stem::Music,
                &minus(&track.mix, &out),
            );
            last = Some(out);
        }
        if let Some(out) = last {
            voices.push((way.name.clone(), out));
        }
    }
    let real = track
        .get(Stem::Vocals)
        .map(|v| ("the real voices".to_string(), v.clone()));
    // Only songs with a real lead or backing can score it (MUSDB18 has one vocal stem)
    let scored = [Stem::Lead, Stem::Backing]
        .iter()
        .any(|s| track.get(*s).is_some());
    for way in models.karaoke.iter_mut().filter(|_| scored) {
        let quality = way.qualities.last().map_or(Quality::FAST, |q| q.1);
        for feed in way.feeds.clone() {
            match feed {
                Feed::Voices => {
                    for (from, sound) in voices.iter().chain(real.iter()) {
                        let label = format!("{} on {from}", way.name);
                        let (lead, backing) = scores
                            .time(&format!("lead / backing: {}", way.name), || {
                                lead_backing(way, quality, sound)
                            })?;
                        scores.add(&format!("lead: {label}"), track, Stem::Lead, &lead);
                        scores.add(&format!("backing: {label}"), track, Stem::Backing, &backing);
                    }
                }
                // The lead straight from the song; the backing is then the voices without it
                Feed::Song => {
                    let (lead, _) = scores
                        .time(&format!("lead / backing: {} on the song", way.name), || {
                            lead_backing(way, quality, &track.mix)
                        })?;
                    scores.add(
                        &format!("lead: {} on the song", way.name),
                        track,
                        Stem::Lead,
                        &lead,
                    );
                    for (from, sound) in voices.iter().chain(real.iter()) {
                        let label = format!("backing: {from} minus {} on the song", way.name);
                        scores.add(&label, track, Stem::Backing, &minus(sound, &lead));
                    }
                }
            }
        }
    }
    let Some((_, split_voices)) = voices.first() else {
        return Ok(());
    };
    // The instruments from the music the split's voices leave
    let rest = minus(&track.mix, split_voices);
    let (model, spec) = &mut models.drums;
    let drums = scores.time("drums + bass: MDX-Net", || {
        separate(model, spec, &rest, Quality::FAST, quiet)
    })?;
    let (model, spec) = &mut models.bass;
    let bass = scores.time("drums + bass: MDX-Net", || {
        separate(model, spec, &minus(&rest, &drums), Quality::FAST, quiet)
    })?;
    scores.add("drums: MDX-Net", track, Stem::Drums, &drums);
    scores.add("bass: MDX-Net", track, Stem::Bass, &bass);
    scores.add(
        "other: MDX-Net",
        track,
        Stem::Other,
        &minus(&minus(&rest, &drums), &bass),
    );
    let Some((demucs, spec)) = &mut models.demucs else {
        return Ok(());
    };
    let sources = scores.time("demucs on the music", || {
        separate_wave(demucs, spec, &rest, quiet)
    })?;
    let [d_drums, d_bass, _, _, guitar, piano] = [0, 1, 2, 3, 4, 5].map(|i| &sources[i]);
    scores.add("drums: Demucs", track, Stem::Drums, d_drums);
    scores.add("bass: Demucs", track, Stem::Bass, d_bass);
    scores.add(
        "drums: mean of both",
        track,
        Stem::Drums,
        &mean(&[&drums, d_drums]),
    );
    scores.add(
        "bass: mean of both",
        track,
        Stem::Bass,
        &mean(&[&bass, d_bass]),
    );
    let other = minus(&minus(&rest, d_drums), d_bass);
    scores.add("other: Demucs (rest)", track, Stem::Other, &other);
    scores.add("guitar: Demucs", track, Stem::Guitar, guitar);
    scores.add("piano: Demucs", track, Stem::Piano, piano);
    if let Some(truth) = track.other_without_guitar_piano() {
        let estimate = minus(&minus(&other, guitar), piano);
        scores.add_against(
            "other (guitar / piano out): Demucs (rest)",
            &truth,
            &estimate,
        );
    }
    Ok(())
}
