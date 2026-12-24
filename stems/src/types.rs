use std::fmt;

/// Sample rate every model expects; the input is resampled to it on decode.
pub const SAMPLE_RATE: u32 = 44_100;

/// Two channels of equal length, left then right.
pub type Stereo = [Vec<f32>; 2];

/// What a model's output holds; the rest of its input is the other stem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primary {
    /// The vocals of the input.
    Vocals,
    /// The input without its (lead) vocals.
    Instrumental,
    /// The one instrument the model is for (drums, bass).
    Instrument,
}

/// An MDX-Net model: its spectrogram shape and where to get it (parameters from UVR's model data).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MdxSpec {
    pub file: &'static str,
    /// Where to download it; `None`: UVR's public release.
    pub url: Option<&'static str>,
    pub n_fft: usize,
    pub hop: usize,
    /// Lowest bins fed to the model; the ones above are zero in its output.
    pub dim_f: usize,
    /// Frames per chunk.
    pub dim_t: usize,
    /// Gain the model's output is scaled by.
    pub compensate: f32,
    pub primary: Primary,
    /// blake3 of the published file, checked after a download.
    pub blake3: &'static str,
}

/// How hard an MDX-Net model works on a song (see `mdx::separate`): more runs, cleaner stems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quality {
    /// Chunks per stretch of song: 1 (each sample from one chunk), 2 (from two, averaged)...
    pub overlap: usize,
    /// Also run each chunk upside down and average, cancelling the model's own noise.
    pub denoise: bool,
}

impl Quality {
    /// One run per chunk, no overlap.
    pub const FAST: Quality = Quality {
        overlap: 1,
        denoise: false,
    };
}

impl MdxSpec {
    /// Samples per chunk: `dim_t` frames.
    pub fn chunk(&self) -> usize {
        self.hop * (self.dim_t - 1)
    }

    /// Samples dropped at each end of a chunk's output (the window there sees padding).
    pub fn trim(&self) -> usize {
        self.n_fft / 2
    }
}

/// The parts a song is split into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stem {
    /// Every voice: lead and backing.
    Vocals,
    Lead,
    Backing,
    /// Everything but the voices.
    Music,
    Drums,
    Bass,
    /// Only with [`Instruments::GuitarPiano`].
    Guitar,
    /// Only with [`Instruments::GuitarPiano`].
    Piano,
    /// The music without the instruments split out: guitars, keys, strings, synths...
    Other,
}

/// How far the music is split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Instruments {
    /// Drums, bass and the rest (MDX-Net; quick).
    #[default]
    DrumsBass,
    /// Drums, bass, guitar, piano and the rest (Demucs 6 sources; about a third of the song's length on the CPU).
    GuitarPiano,
}

/// Which model takes the voices out of the song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voices {
    /// UVR MDX-Net Voc FT (quick).
    #[default]
    MdxNet,
    /// Mel-Band RoFormer: about 1.5 dB cleaner on MUSDB18, slower, and a 464 MB model.
    RoFormer,
}

impl Stem {
    pub const ALL: [Stem; 9] = [
        Stem::Vocals,
        Stem::Lead,
        Stem::Backing,
        Stem::Music,
        Stem::Drums,
        Stem::Bass,
        Stem::Guitar,
        Stem::Piano,
        Stem::Other,
    ];

    /// The stems a split gives, in `ALL` order.
    pub fn of(instruments: Instruments) -> Vec<Stem> {
        Stem::ALL
            .into_iter()
            .filter(|s| {
                instruments == Instruments::GuitarPiano || !matches!(s, Stem::Guitar | Stem::Piano)
            })
            .collect()
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Stem::Vocals => "vocals.wav",
            Stem::Lead => "lead.wav",
            Stem::Backing => "backing.wav",
            Stem::Music => "music.wav",
            Stem::Drums => "drums.wav",
            Stem::Bass => "bass.wav",
            Stem::Guitar => "guitar.wav",
            Stem::Piano => "piano.wav",
            Stem::Other => "other.wav",
        }
    }

    pub fn from_file_name(name: &str) -> Option<Stem> {
        Stem::ALL.into_iter().find(|s| s.file_name() == name)
    }
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Wav(hound::Error),
    Ort(ort::Error),
    /// ffmpeg or curl failed; holds what it said.
    Tool(String),
    /// A model gave back a different shape than it was fed.
    Shape(String),
    /// A downloaded model is not the published file.
    Checksum(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Wav(e) => write!(f, "wav: {e}"),
            Error::Ort(e) => write!(f, "onnx runtime: {e}"),
            Error::Tool(e) => write!(f, "{e}"),
            Error::Shape(e) => write!(f, "model output: {e}"),
            Error::Checksum(e) => write!(f, "checksum: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<hound::Error> for Error {
    fn from(e: hound::Error) -> Self {
        Error::Wav(e)
    }
}

impl<R> From<ort::Error<R>> for Error
where
    ort::Error: From<ort::Error<R>>,
{
    fn from(e: ort::Error<R>) -> Self {
        Error::Ort(e.into())
    }
}
