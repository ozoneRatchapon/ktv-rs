//! The whole split: voices from the music, the lead voice from the backing voices, then drums and bass from the music.

use crate::mdx::{minus, separate, SpecModel};
use crate::types::{Error, MdxSpec, Primary, Stem, Stereo};

/// A model and the shape it was trained on.
pub struct Stage<M: SpecModel> {
    pub model: M,
    pub spec: MdxSpec,
}

impl<M: SpecModel> Stage<M> {
    /// `(what the step is after, the rest)`: the model's output is either, by its `primary`.
    fn split(
        &mut self,
        input: &Stereo,
        progress: &mut impl FnMut(usize, usize),
    ) -> Result<(Stereo, Stereo), Error> {
        let primary = separate(&mut self.model, &self.spec, input, &mut *progress)?;
        let rest = minus(input, &primary);
        Ok(match self.spec.primary {
            Primary::Vocals | Primary::Instrument => (primary, rest),
            Primary::Instrumental => (rest, primary),
        })
    }
}

/// The four models of a split.
pub struct Pipeline<M: SpecModel> {
    /// Voices from the rest.
    pub vocals: Stage<M>,
    /// Lead from backing; its output is "everything but the lead", so fed voices alone it gives the backing.
    pub karaoke: Stage<M>,
    pub drums: Stage<M>,
    pub bass: Stage<M>,
}

impl<M: SpecModel> Pipeline<M> {
    /// Every stem of `mix`, in `Stem::ALL` order. `progress` gets the step (`Stem::Vocals`, `Lead`, `Drums`, `Bass`) and
    /// its chunks done and total. `other` is the music without drums and bass, so drums + bass + other = music.
    pub fn split(
        &mut self,
        mix: &Stereo,
        mut progress: impl FnMut(Stem, usize, usize),
    ) -> Result<Vec<(Stem, Stereo)>, Error> {
        let (voices, music) = self
            .vocals
            .split(mix, &mut |d, t| progress(Stem::Vocals, d, t))?;
        let (lead, backing) = self
            .karaoke
            .split(&voices, &mut |d, t| progress(Stem::Lead, d, t))?;
        let (drums, no_drums) = self
            .drums
            .split(&music, &mut |d, t| progress(Stem::Drums, d, t))?;
        let (bass, other) = self
            .bass
            .split(&no_drums, &mut |d, t| progress(Stem::Bass, d, t))?;
        Ok(vec![
            (Stem::Vocals, voices),
            (Stem::Lead, lead),
            (Stem::Backing, backing),
            (Stem::Music, music),
            (Stem::Drums, drums),
            (Stem::Bass, bass),
            (Stem::Other, other),
        ])
    }
}
