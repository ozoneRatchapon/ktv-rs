//! Slow down without changing pitch, and change the key without changing speed: WSOLA time stretch and band-limited
//! resampling for the stem mixer (plan 005 S2b, S4b), run in the page's Web Worker as WebAssembly.

pub mod resample;
pub mod wsola;

#[cfg(target_arch = "wasm32")]
mod wasm;
