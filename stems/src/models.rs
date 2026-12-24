//! The four MDX-Net models (UVR's public release), the RoFormer vocal model and the Demucs one, fetched once into a
//! local cache, and ONNX Runtime sessions for them. The MDX-Net files carry no licence, so they are downloaded from the
//! release for personal use; no model is committed.

use std::path::{Path, PathBuf};
use std::process::Command;

use ndarray::{Array3, Array4, ArrayD, Ix4};
use ort::environment::Environment;
use ort::ep::ExecutionProviderDispatch;
use ort::session::builder::AutoDevicePolicy;
use ort::session::Session;
use ort::value::TensorRef;

use crate::demucs::{DemucsSpec, WaveModel};
use crate::mask::TensorModel;
use crate::mdx::SpecModel;
use crate::types::{Error, MdxSpec, Primary, Stem};

const RELEASE: &str =
    "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models";

/// Voices from the rest ("UVR-MDX-NET Voc FT").
pub const VOCALS: MdxSpec = MdxSpec {
    file: "UVR-MDX-NET-Voc_FT.onnx",
    url: None,
    n_fft: 7680,
    hop: 1024,
    dim_f: 3072,
    dim_t: 256,
    compensate: 1.021,
    primary: Primary::Vocals,
    blake3: "16f961b7e7df6c5cb1cbbe5fd9221b8b51b69277372340b09a3302bdf966ef60",
};

/// Lead voice from backing voices ("UVR-MDX-NET Karaoke 2"); its output is everything but the lead.
pub const KARAOKE: MdxSpec = MdxSpec {
    file: "UVR_MDXNET_KARA_2.onnx",
    url: None,
    n_fft: 5120,
    hop: 1024,
    dim_f: 2048,
    dim_t: 256,
    compensate: 1.065,
    primary: Primary::Instrumental,
    blake3: "d5d1017ba1249c57ed5076be36a20338a61a95d026487730115f4bbaa30e1596",
};

/// Drums from the rest (KUIELab MDX-Net, Music Demixing Challenge 2021, via UVR's release).
pub const DRUMS: MdxSpec = MdxSpec {
    file: "kuielab_a_drums.onnx",
    url: None,
    n_fft: 4096,
    hop: 1024,
    dim_f: 2048,
    dim_t: 512,
    compensate: 1.035,
    primary: Primary::Instrument,
    blake3: "730c6dd2d836542b3d483818765fb43339f4fb8db31577959ffec27901515080",
};

/// Bass from the rest (KUIELab MDX-Net).
pub const BASS: MdxSpec = MdxSpec {
    file: "kuielab_a_bass.onnx",
    url: None,
    n_fft: 16384,
    hop: 1024,
    dim_f: 2048,
    dim_t: 512,
    compensate: 1.035,
    primary: Primary::Instrument,
    blake3: "d34871df9ba23cb29e7d281125036d13fb281799853567f5d0d4548a17523e27",
};

/// Voices from the rest, cleaner and slower than [`VOCALS`] (Mel-Band RoFormer by Kimberley Jensen, MIT; ONNX
/// with float16 weights by audiojs). Spectrogram in and out like MDX-Net, all 1025 bins, 8 s per chunk.
pub const ROFORMER: MdxSpec = MdxSpec {
    file: "mel-roformer.fp16.onnx",
    url: Some("https://huggingface.co/audiojs/mel-roformer/resolve/main/mel-roformer.fp16.onnx"),
    n_fft: 2048,
    hop: 441,
    dim_f: 1025,
    dim_t: 801,
    compensate: 1.0,
    primary: Primary::Vocals,
    blake3: "3324d37b366cf7f29a719050d2a04d75a0d51087f4630832664452de4ce73950",
};

/// The lead voice from the song (Mel-Band RoFormer karaoke by aufr33 and viperx, MIT; the float32 ONNX export by
/// bdsqlsz, which runs 8 s in about 3.5 s on an M5 Pro's CPU where the float16 one takes 6.3 s, same SDR). A mask
/// model ([`crate::mask::Masked`]): its output is the lead, the rest of its input the backing (fed voices) or
/// everything but the lead (fed the song).
pub const KARAOKE_ROFORMER: MdxSpec = MdxSpec {
    file: "mel-roformer-karaoke.fp32.onnx",
    url: Some(
        "https://huggingface.co/bdsqlsz/mel_band_roformer_karaoke_aufr33-ONNX/resolve/main/model.onnx",
    ),
    n_fft: 2048,
    hop: 441,
    dim_f: 1025,
    dim_t: 801,
    compensate: 1.0,
    primary: Primary::Vocals,
    blake3: "525c6adff0ad0fffaef7ac5d52b70e65729c8f4f35e22fdf0781afd5070977fb",
};

/// Drums, bass, other, vocals, guitar and piano (Hybrid Transformer Demucs, 6 sources, MIT; exported to ONNX by
/// StemSplit).
pub const DEMUCS: DemucsSpec = DemucsSpec {
    file: "htdemucs_6s.onnx",
    url: "https://huggingface.co/StemSplitio/htdemucs-6s-onnx/resolve/main/htdemucs_6s.onnx",
    segment: 343_980,
    sources: 6,
    // Its sources: drums, bass, other, vocals, guitar, piano
    picks: [
        (Stem::Drums, 0),
        (Stem::Bass, 1),
        (Stem::Guitar, 4),
        (Stem::Piano, 5),
    ],
    blake3: "d1c09e7660c87eb774955076e542b6a0fec2bacd4ffb8234c01b00e51a1c008b",
};

/// Where models are kept: `$STEMS_MODELS`, else `~/.cache/ktv-stems`.
pub fn cache_dir() -> PathBuf {
    match std::env::var_os("STEMS_MODELS") {
        Some(dir) => PathBuf::from(dir),
        None => {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache/ktv-stems")
        }
    }
}

/// The model's file, downloaded and checked on first use.
pub fn fetch(spec: &MdxSpec, dir: &Path) -> Result<PathBuf, Error> {
    let url = match spec.url {
        Some(url) => url.to_string(),
        None => format!("{RELEASE}/{}", spec.file),
    };
    download(spec.file, &url, spec.blake3, dir)
}

/// The Demucs model's file, downloaded and checked on first use.
pub fn fetch_demucs(spec: &DemucsSpec, dir: &Path) -> Result<PathBuf, Error> {
    download(spec.file, spec.url, spec.blake3, dir)
}

fn download(file: &str, url: &str, blake3: &str, dir: &Path) -> Result<PathBuf, Error> {
    let path = dir.join(file);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(dir)?;
    let part = path.with_extension("part");
    eprintln!("downloading {file} (once)");
    let status = Command::new("curl")
        .args(["-fL", "--retry", "2", "--progress-bar", "-o"])
        .arg(&part)
        .arg(url)
        .status()?;
    if !status.success() {
        return Err(Error::Tool(format!(
            "curl could not download {file} ({status})"
        )));
    }
    let hash = blake3::hash(&std::fs::read(&part)?).to_hex().to_string();
    if hash != blake3 {
        std::fs::remove_file(&part)?;
        return Err(Error::Checksum(format!(
            "{file} is {hash}, expected {blake3}"
        )));
    }
    std::fs::rename(&part, &path)?;
    Ok(path)
}

/// Core ML on a Mac; elsewhere ONNX Runtime's CPU kernels.
fn providers(device: Device) -> Vec<ExecutionProviderDispatch> {
    match device {
        #[cfg(target_os = "macos")]
        Device::Accelerated => vec![ort::ep::CoreML::default()
            .with_model_format(ort::ep::coreml::ModelFormat::MLProgram)
            .build()],
        _ => vec![],
    }
}

/// Where the model runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// Core ML (Neural Engine / GPU) where it can take the graph, CPU for the rest.
    Accelerated,
    Cpu,
}

/// The process's ONNX Runtime environment, shared by every model.
pub fn environment() -> Result<Environment, Error> {
    Ok(ort::init().with_name("stems").build()?)
}

pub struct OnnxModel {
    session: Session,
}

impl OnnxModel {
    /// `env` from [`environment`]: ONNX Runtime allows one per process.
    pub fn load(env: &Environment, path: &Path, device: Device) -> Result<Self, Error> {
        let builder = Session::builder(env)?;
        // Left alone, ONNX Runtime on a Mac puts Core ML in by itself, which cannot compile every graph
        let builder = match device {
            Device::Accelerated => builder,
            Device::Cpu => builder.with_auto_device(AutoDevicePolicy::PreferCPU)?,
        };
        let session = builder
            .with_execution_providers(providers(device))?
            .commit_from_file(path)?;
        Ok(Self { session })
    }
}

impl TensorModel for OnnxModel {
    fn run(&mut self, input: &ArrayD<f32>) -> Result<ArrayD<f32>, Error> {
        let outputs = self
            .session
            .run(ort::inputs![TensorRef::from_array_view(input)?])?;
        Ok(outputs[0].try_extract_array::<f32>()?.to_owned())
    }
}

/// The model's output for `input` as 4 dimensions.
fn run4(model: &mut OnnxModel, input: ArrayD<f32>) -> Result<Array4<f32>, Error> {
    model
        .run(&input)?
        .into_dimensionality::<Ix4>()
        .map_err(|e| Error::Shape(format!("{e}")))
}

impl SpecModel for OnnxModel {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        run4(self, spec.clone().into_dyn())
    }
}

impl WaveModel for OnnxModel {
    fn infer(&mut self, mix: &Array3<f32>) -> Result<Array4<f32>, Error> {
        run4(self, mix.clone().into_dyn())
    }
}
