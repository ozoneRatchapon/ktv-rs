//! Slow down without changing pitch, and change the key without changing speed: WSOLA time stretch and band-limited
//! resampling for the stem mixer (plan 005 S2b, S4b), run in the page's Web Worker as WebAssembly; and the mix as heard
//! as a WAV or FLAC file (M1).

pub mod export;
pub mod flac;
pub mod mixdown;
pub mod resample;
pub mod wav;
pub mod wsola;

#[cfg(target_arch = "wasm32")]
mod wasm;
