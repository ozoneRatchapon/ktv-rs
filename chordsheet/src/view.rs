//! A sheet as the page draws it: chord names in the chosen key, and the bars in playing order.

use serde::Serialize;

use crate::key::{add_chord, Key, MIN_KEY_MARKS};
use crate::types::{Chord, Play, Sheet, Slot};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SheetView {
    /// The key shown (the sheet's key moved by the shift), when it is known.
    pub key: Option<String>,
    /// The sheet's key worked out from its chords, before the shift: offered when none was given.
    pub guess: Option<String>,
    pub sections: Vec<SectionView>,
    /// `[section, bar]` of every bar in playing order.
    pub order: Vec<[usize; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionView {
    pub name: String,
    pub times: u32,
    /// Each bar's `(text, share)`; a rest is `–`, a chord held over from the bar before is empty.
    pub bars: Vec<Vec<(String, u32)>>,
}

impl Sheet {
    /// The key that fits the chords best, by how long each sounds (repeats counted).
    pub fn guess_key(&self) -> Option<Key> {
        let mut weights = [0.0; 12];
        let mut chords = 0;
        for section in &self.sections {
            for bar in &section.bars {
                let whole: u32 = bar.iter().map(|s| s.share).sum();
                for slot in bar {
                    if let Play::Chord(chord) = slot.play {
                        let bars = f64::from(slot.share) / f64::from(whole.max(1));
                        add_chord(&mut weights, &chord, bars * f64::from(section.times));
                        chords += 1;
                    }
                }
            }
        }
        (chords >= MIN_KEY_MARKS)
            .then(|| Key::best_fit(&weights))
            .flatten()
    }
}

/// `sheet` moved `shift` semitones. Moved chords are spelled the way the new key is written (Bb, not A#, in F);
/// unmoved ones as they were typed.
pub fn view(sheet: &Sheet, key: Option<Key>, shift: i32) -> SheetView {
    let guess = sheet.guess_key();
    let flats = key.or(guess).map(|k| k.transposed(shift).flats());
    let name = |chord: Chord| match shift.rem_euclid(12) {
        0 => chord.to_string(),
        _ => Chord {
            flats: flats.unwrap_or(chord.flats),
            ..chord.transposed(shift)
        }
        .to_string(),
    };
    let text = |slot: &Slot| match slot.play {
        Play::Chord(chord) => name(chord),
        Play::Rest => "–".to_string(),
        Play::Hold => String::new(),
    };
    let sections = sheet
        .sections
        .iter()
        .map(|s| SectionView {
            name: s.name.clone(),
            times: s.times,
            bars: s
                .bars
                .iter()
                .map(|bar| bar.iter().map(|slot| (text(slot), slot.share)).collect())
                .collect(),
        })
        .collect();
    let order = sheet
        .sections
        .iter()
        .enumerate()
        .flat_map(|(s, section)| {
            (0..section.times).flat_map(move |_| (0..section.bars.len()).map(move |b| [s, b]))
        })
        .collect();
    SheetView {
        key: key.map(|k| k.transposed(shift).to_string()),
        guess: guess.map(|k| k.to_string()),
        sections,
        order,
    }
}
