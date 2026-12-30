/// A parsed chord symbol, e.g. `F#m7/C#`: root and bass as pitch classes (0 = C), the quality suffix in its
/// canonical spelling, and whether to spell accidentals as flats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    pub root: u8,
    pub quality: &'static str,
    pub bass: Option<u8>,
    pub flats: bool,
}

/// Why a typed chord name was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordParseError {
    Empty,
    /// The root must be a note letter A–G.
    Root,
    /// Not a known chord quality (m, 7, maj7, sus4, dim ...).
    Quality,
    /// The part after `/` must be a note.
    Bass,
}

/// What sounds in part of a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Chord(Chord),
    /// `-` or `N.C.`: nothing.
    Rest,
    /// `.` at the start of a bar: the chord before rings on.
    Hold,
}

/// One chord of a bar and its share of it: `Am . . G` is Am with 3 shares, G with 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub play: Play,
    pub share: u32,
}

/// A named part (Intro, Verse, ...) of bars, played `times` times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub times: u32,
    pub bars: Vec<Vec<Slot>>,
}

/// A song's chords as a musician reads them on stage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SheetErrorKind {
    /// This word is not a chord.
    Chord(String, ChordParseError),
    /// `%` with no bar before it.
    NothingToRepeat,
    /// A `[Section]` line that is not `[name]` or `[name] x2`.
    Section,
    TooManyInBar,
    TooLong,
}

/// What is wrong with a typed sheet, and on which line (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetError {
    pub line: usize,
    pub kind: SheetErrorKind,
}
