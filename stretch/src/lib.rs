//! Slow down without changing pitch: WSOLA time stretch for the stem mixer (plan 005 S2b), run in the page's Web
//! Worker as WebAssembly.

pub mod wsola;

#[cfg(target_arch = "wasm32")]
mod wasm;
