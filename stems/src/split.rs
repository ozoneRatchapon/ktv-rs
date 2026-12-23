//! The whole split: voices from the music, the lead voice from the backing voices, then the instruments from the music.

use crate::demucs::{separate_wave, DemucsSpec, WaveModel};
use crate::mdx::{minus, separate, SpecModel};
use crate::types::{Error, Instruments, MdxSpec, Primary, Quality, Stem, Stereo};

/// A model, the shape it was trained on, and how hard it works.
pub struct Stage<M: SpecModel> {
    pub model: M,
    pub spec: MdxSpec,
    pub quality: Quality,
}

impl<M: SpecModel> Stage<M> {
    /// `(what the step is after, the rest)`: the model's output is either, by its `primary`.
    fn split(
        &mut self,
        input: &Stereo,
        progress: &mut impl FnMut(usize, usize),
    ) -> Result<(Stereo, Stereo), Error> {
        let primary = separate(
            &mut self.model,
            &self.spec,
            input,
            self.quality,
            &mut *progress,
        )?;
        let rest = minus(input, &primary);
        Ok(match self.spec.primary {
            Primary::Vocals | Primary::Instrument => (primary, rest),
            Primary::Instrumental => (rest, primary),
        })
    }
}

/// A Demucs model and its shape.
pub struct WaveStage<W: WaveModel> {
    pub model: W,
    pub spec: DemucsSpec,
}

/// The models of a split.
pub struct Pipeline<M: SpecModel, W: WaveModel> {
    /// Voices from the rest.
    pub vocals: Stage<M>,
    /// Lead from backing; its output is "everything but the lead", so fed voices alone it gives the backing.
    pub karaoke: Stage<M>,
    pub drums: Stage<M>,
    pub bass: Stage<M>,
    /// Drums, bass, guitar and piano when loaded (for drums and bass too, as it does them better than `drums` and
    /// `bass`); needed for [`Instruments::GuitarPiano`].
    pub demucs: Option<WaveStage<W>>,
}

impl<M: SpecModel, W: WaveModel> Pipeline<M, W> {
    /// The most this pipeline can split the music into.
    pub fn most(&self) -> Instruments {
        match self.demucs {
            Some(_) => Instruments::GuitarPiano,
            None => Instruments::DrumsBass,
        }
    }

    /// The stems of `mix` in `Stem::of(instruments)` order. `progress` gets the step (`Stem::Vocals`, `Lead`, then
    /// `Guitar` for the one Demucs step when it is loaded, else `Drums` and `Bass`) and its chunks done and total.
    /// `other` is the music without the instruments taken out, so the instruments and `other` add up to the music.
    pub fn split(
        &mut self,
        mix: &Stereo,
        instruments: Instruments,
        mut progress: impl FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error> {
        if instruments > self.most() {
            return Err(Error::Tool(
                "guitar and piano need the helper started with --guitar-piano".to_string(),
            ));
        }
        let (voices, music) = self
            .vocals
            .split(mix, &mut |d, t| progress(Stem::Vocals, d, t))?;
        let (lead, backing) = self
            .karaoke
            .split(&voices, &mut |d, t| progress(Stem::Lead, d, t))?;
        let wanted = Stem::of(instruments);
        let mut parts = match &mut self.demucs {
            Some(demucs) => {
                let sources = separate_wave(&mut demucs.model, &demucs.spec, &music, |d, t| {
                    progress(Stem::Guitar, d, t)
                })?;
                let picked: Vec<(Stem, Stereo)> = demucs
                    .spec
                    .picks
                    .iter()
                    .filter(|(stem, _)| wanted.contains(stem))
                    .map(|&(stem, index)| (stem, sources[index].clone()))
                    .collect();
                let other = picked
                    .iter()
                    .fold(music.clone(), |rest, (_, part)| minus(&rest, part));
                [picked, vec![(Stem::Other, other)]].concat()
            }
            None => {
                let (drums, no_drums) = self
                    .drums
                    .split(&music, &mut |d, t| progress(Stem::Drums, d, t))?;
                let (bass, other) = self
                    .bass
                    .split(&no_drums, &mut |d, t| progress(Stem::Bass, d, t))?;
                vec![
                    (Stem::Drums, drums),
                    (Stem::Bass, bass),
                    (Stem::Other, other),
                ]
            }
        };
        let mut stems = vec![
            (Stem::Vocals, voices),
            (Stem::Lead, lead),
            (Stem::Backing, backing),
            (Stem::Music, music),
        ];
        stems.append(&mut parts);
        stems.sort_by_key(|(stem, _)| wanted.iter().position(|s| s == stem));
        Ok(stems)
    }
}
