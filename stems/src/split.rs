//! The whole split: voices from the music, then the lead voice from the backing voices.

use crate::mdx::{minus, separate, SpecModel};
use crate::types::{Error, MdxSpec, Primary, Stem, Stereo};

/// A model and the shape it was trained on.
pub struct Stage<'a, M: SpecModel> {
    pub model: &'a mut M,
    pub spec: MdxSpec,
}

/// `(primary, rest)` mapped to `(voices, other)` by what the model's output holds.
fn split_by<M: SpecModel>(
    stage: &mut Stage<M>,
    input: &Stereo,
    progress: &mut impl FnMut(usize, usize),
) -> Result<(Stereo, Stereo), Error> {
    let primary = separate(stage.model, &stage.spec, input, &mut *progress)?;
    let rest = minus(input, &primary);
    Ok(match stage.spec.primary {
        Primary::Vocals => (primary, rest),
        Primary::Instrumental => (rest, primary),
    })
}

/// Every stem of `mix`. `vocals` finds the voices; `karaoke` splits those into lead and backing (it keeps the
/// backing with the "instrumental", so fed voices alone it gives the backing voices).
pub fn split_song<V: SpecModel, K: SpecModel>(
    vocals: &mut Stage<V>,
    karaoke: &mut Stage<K>,
    mix: &Stereo,
    mut progress: impl FnMut(Stem, usize, usize),
) -> Result<Vec<(Stem, Stereo)>, Error> {
    let (voices, music) = split_by(vocals, mix, &mut |done, total| {
        progress(Stem::Vocals, done, total)
    })?;
    let (lead, backing) = split_by(karaoke, &voices, &mut |done, total| {
        progress(Stem::Lead, done, total)
    })?;
    Ok(vec![
        (Stem::Vocals, voices),
        (Stem::Lead, lead),
        (Stem::Backing, backing),
        (Stem::Music, music),
    ])
}
