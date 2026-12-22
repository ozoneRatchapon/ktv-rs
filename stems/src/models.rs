//! The four MDX-Net models (UVR's public release), fetched once into a local cache, and ONNX Runtime sessions for them.
//! The files carry no licence, so they are downloaded from the release for personal use and never committed.

use std::path::{Path, PathBuf};
use std::process::Command;

use ndarray::{Array4, Ix4};
use ort::environment::Environment;
use ort::ep::ExecutionProviderDispatch;
use ort::session::Session;
use ort::value::TensorRef;

use crate::mdx::SpecModel;
use crate::types::{Error, MdxSpec, Primary};

const RELEASE: &str =
    "https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models";

/// Voices from the rest ("UVR-MDX-NET Voc FT").
pub const VOCALS: MdxSpec = MdxSpec {
    file: "UVR-MDX-NET-Voc_FT.onnx",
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
    n_fft: 16384,
    hop: 1024,
    dim_f: 2048,
    dim_t: 512,
    compensate: 1.035,
    primary: Primary::Instrument,
    blake3: "d34871df9ba23cb29e7d281125036d13fb281799853567f5d0d4548a17523e27",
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
    let path = dir.join(spec.file);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(dir)?;
    let part = path.with_extension("part");
    eprintln!("downloading {} (once)", spec.file);
    let status = Command::new("curl")
        .args(["-fL", "--retry", "2", "--progress-bar", "-o"])
        .arg(&part)
        .arg(format!("{RELEASE}/{}", spec.file))
        .status()?;
    if !status.success() {
        return Err(Error::Tool(format!(
            "curl could not download {} ({status})",
            spec.file
        )));
    }
    let hash = blake3::hash(&std::fs::read(&part)?).to_hex().to_string();
    if hash != spec.blake3 {
        std::fs::remove_file(&part)?;
        return Err(Error::Checksum(format!(
            "{} is {hash}, expected {}",
            spec.file, spec.blake3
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
        let session = Session::builder(env)?
            .with_execution_providers(providers(device))?
            .commit_from_file(path)?;
        Ok(Self { session })
    }
}

impl SpecModel for OnnxModel {
    fn infer(&mut self, spec: &Array4<f32>) -> Result<Array4<f32>, Error> {
        let outputs = self
            .session
            .run(ort::inputs![TensorRef::from_array_view(spec)?])?;
        let out = outputs[0].try_extract_array::<f32>()?;
        out.to_owned()
            .into_dimensionality::<Ix4>()
            .map_err(|e| Error::Shape(format!("{e}")))
    }
}
