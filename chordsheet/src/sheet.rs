//! The typed form of a sheet. One line per phrase:
//!
//! ```text
//! [Verse] x2
//! Am | F | C | G
//! Am . G . | F | % | -
//! ```
//!
//! With `|`, each cell is a bar and its chords share it evenly; `.` gives the chord before it one more share. A line
//! without `|` is one bar per chord (`Am F C G`). `%` repeats the bar before, `-` or `N.C.` is silence. Anything that
//! is not a chord is refused, so a sheet cannot carry lyrics.

use std::fmt;
use std::str::FromStr;

use crate::types::{Chord, Play, Section, Sheet, SheetError, SheetErrorKind, Slot};

/// Characters in a typed sheet.
pub const MAX_TEXT: usize = 4000;
/// Characters in a section's name.
pub const MAX_NAME: usize = 24;
pub const MAX_REPEATS: u32 = 16;
/// Shares in one bar.
pub const MAX_SLOTS: u32 = 16;
/// Bars in playing order, repeats included.
pub const MAX_BARS: usize = 1000;

fn parse_section(line: &str) -> Option<(String, u32)> {
    let (name, after) = line.strip_prefix('[')?.split_once(']')?;
    let name = name.trim();
    if name.chars().count() > MAX_NAME || name.contains('[') {
        return None;
    }
    let times = match after.trim() {
        "" => 1,
        count => count
            .trim_start_matches(['x', 'X', '×'])
            .trim()
            .parse()
            .ok()?,
    };
    (1..=MAX_REPEATS)
        .contains(&times)
        .then(|| (name.to_string(), times))
}

fn parse_bar(words: &[&str]) -> Result<Vec<Slot>, SheetErrorKind> {
    let mut bar: Vec<Slot> = Vec::new();
    for word in words {
        let play = match (*word, bar.last_mut()) {
            (".", Some(slot)) => {
                slot.share += 1;
                continue;
            }
            (".", None) => Play::Hold,
            ("-" | "N.C." | "NC", _) => Play::Rest,
            (name, _) => match name.parse::<Chord>() {
                Ok(chord) => Play::Chord(chord),
                Err(error) => {
                    return Err(SheetErrorKind::Chord(
                        name.chars().take(MAX_NAME).collect(),
                        error,
                    ))
                }
            },
        };
        bar.push(Slot { play, share: 1 });
    }
    match bar.iter().map(|s| s.share).sum::<u32>() {
        0..=MAX_SLOTS => Ok(bar),
        _ => Err(SheetErrorKind::TooManyInBar),
    }
}

impl FromStr for Sheet {
    type Err = SheetError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.chars().count() > MAX_TEXT {
            return Err(SheetError {
                line: 1,
                kind: SheetErrorKind::TooLong,
            });
        }
        let mut sheet = Self::default();
        let mut last_bar: Option<Vec<Slot>> = None;
        for (i, line) in text.lines().enumerate() {
            let fail = |kind| SheetError { line: i + 1, kind };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') {
                let (name, times) =
                    parse_section(line).ok_or_else(|| fail(SheetErrorKind::Section))?;
                sheet.sections.push(Section {
                    name,
                    times,
                    bars: Vec::new(),
                });
                continue;
            }
            let cells: Vec<Vec<&str>> = if line.contains('|') {
                line.split('|')
                    .map(|cell| cell.split_whitespace().collect())
                    .collect()
            } else {
                line.split_whitespace().map(|word| vec![word]).collect()
            };
            if sheet.sections.is_empty() {
                sheet.sections.push(Section {
                    name: String::new(),
                    times: 1,
                    bars: Vec::new(),
                });
            }
            // An empty cell is the space outside `| ... |` or a doubled bar line
            for cell in cells.iter().filter(|cell| !cell.is_empty()) {
                let bar = match cell.as_slice() {
                    ["%"] => last_bar
                        .clone()
                        .ok_or_else(|| fail(SheetErrorKind::NothingToRepeat))?,
                    words => parse_bar(words).map_err(fail)?,
                };
                last_bar = Some(bar.clone());
                if let Some(section) = sheet.sections.last_mut() {
                    section.bars.push(bar);
                }
            }
            if sheet.bar_count() > MAX_BARS {
                return Err(fail(SheetErrorKind::TooLong));
            }
        }
        sheet.sections.retain(|s| !s.bars.is_empty());
        Ok(sheet)
    }
}

impl Sheet {
    /// Bars in playing order, repeats included.
    pub fn bar_count(&self) -> usize {
        self.sections
            .iter()
            .map(|s| s.bars.len() * s.times as usize)
            .sum()
    }
}

impl fmt::Display for SheetErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Chord(word, _) => write!(
                f,
                "“{word}” is not a chord. Only chords go here, no lyrics (e.g. Am, F#m7, G/B)"
            ),
            Self::NothingToRepeat => {
                f.write_str("% repeats the bar before it, and there is none yet")
            }
            Self::Section => write!(
                f,
                "A section is [Name] or [Name] x2 (up to {MAX_NAME} letters, x{MAX_REPEATS})"
            ),
            Self::TooManyInBar => f.write_str("Too many chords in one bar"),
            Self::TooLong => f.write_str("This sheet is too long"),
        }
    }
}

impl fmt::Display for SheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line {}: {}", self.line, self.kind)
    }
}

impl std::error::Error for SheetError {}
