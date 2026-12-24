//! A song with its real stems, wherever it came from.

use std::collections::BTreeMap;
use std::path::Path;

use super::metrics::silent;
use super::moisesdb::{Moises, MoisesSong};
use super::musdb;
use crate::mdx::minus;
use crate::types::{Error, Stem, Stereo, SAMPLE_RATE};

/// A song and its real stems. `truth` holds only stems the song has enough of to score.
pub struct Track {
    pub name: String,
    pub mix: Stereo,
    pub truth: BTreeMap<Stem, Stereo>,
}

impl Track {
    /// A song from `mix` and its stems, all brought to the mix's length; silent stems are left out.
    pub fn new(
        name: String,
        mix: Stereo,
        stems: impl IntoIterator<Item = (Stem, Stereo)>,
    ) -> Track {
        let len = mix[0].len();
        let truth = stems
            .into_iter()
            .map(|(stem, sound)| (stem, fit(sound, len)))
            .filter(|(_, sound)| !silent(sound))
            .collect();
        Track { name, mix, truth }
    }

    /// The real `stem`, if the song has it.
    pub fn get(&self, stem: Stem) -> Option<&Stereo> {
        self.truth.get(&stem)
    }

    /// The real rest of the music once drums, bass, guitar and piano are out (what `other` is in a guitar / piano
    /// split); `None` without real guitar and piano.
    pub fn other_without_guitar_piano(&self) -> Option<Stereo> {
        let other = self.get(Stem::Other)?;
        let (guitar, piano) = (self.get(Stem::Guitar)?, self.get(Stem::Piano)?);
        let rest = minus(&minus(other, guitar), piano);
        (!silent(&rest)).then_some(rest)
    }

    /// Only `seconds` of the song: where its backing vocals are loudest if it has some (they come and go, and the
    /// lead / backing split is what such a part tests), else where the voices are, else the middle. Stems that fall
    /// silent in that part are left out.
    pub fn crop(&mut self, seconds: f32) {
        let len = self.mix[0].len();
        let span = ((seconds * SAMPLE_RATE as f32) as usize).min(len);
        if span == len {
            return;
        }
        let guide = [Stem::Backing, Stem::Vocals]
            .into_iter()
            .find_map(|stem| self.truth.get(&stem));
        let start = match guide {
            Some(sound) => loudest(sound, span),
            None => (len - span) / 2,
        };
        let cut = |sound: &Stereo| -> Stereo {
            std::array::from_fn(|c| sound[c][start..start + span].to_vec())
        };
        self.mix = cut(&self.mix);
        self.truth = std::mem::take(&mut self.truth)
            .into_iter()
            .map(|(stem, sound)| (stem, cut(&sound)))
            .filter(|(_, sound)| !silent(sound))
            .collect();
    }
}

/// `sound` cut or padded with silence to `len` samples.
fn fit(mut sound: Stereo, len: usize) -> Stereo {
    for channel in &mut sound {
        channel.resize(len, 0.0);
    }
    sound
}

/// Where the `span` samples of `sound` with the most energy start, on a one-second grid.
fn loudest(sound: &Stereo, span: usize) -> usize {
    let step = SAMPLE_RATE as usize;
    let len = sound[0].len();
    let energy = |from: usize| -> f64 {
        sound
            .iter()
            .map(|ch| {
                ch[from..from + span]
                    .iter()
                    .map(|s| (*s as f64).powi(2))
                    .sum::<f64>()
            })
            .sum()
    };
    (0..=len - span)
        .step_by(step)
        .max_by(|a, b| energy(*a).total_cmp(&energy(*b)))
        .unwrap_or(0)
}

/// Where a song comes from.
pub enum Song {
    Musdb(std::path::PathBuf),
    Moises(MoisesSong),
}

impl Song {
    pub fn load(&self, moises: Option<&Moises>) -> Result<Track, Error> {
        match (self, moises) {
            (Song::Musdb(path), _) => musdb::load(path),
            (Song::Moises(song), Some(db)) => db.load(song),
            (Song::Moises(_), None) => Err(Error::Tool(
                "a MoisesDB song without its dataset".to_string(),
            )),
        }
    }
}

/// The songs at `path`, sorted, at most `limit`: a folder of MUSDB18 `.stem.mp4` files, or MoisesDB (its zip, or the
/// folder it unpacks to). For MoisesDB also the opened dataset, which the songs are read from.
pub fn songs(path: &Path, limit: usize) -> Result<(Vec<Song>, Option<Moises>), Error> {
    let musdb = musdb::songs(path)?;
    let (mut songs, moises) = match musdb.is_empty() {
        false => (musdb.into_iter().map(Song::Musdb).collect::<Vec<_>>(), None),
        true => {
            let db = Moises::open(path)?;
            (db.songs().into_iter().map(Song::Moises).collect(), Some(db))
        }
    };
    songs.truncate(limit);
    Ok((songs, moises))
}
