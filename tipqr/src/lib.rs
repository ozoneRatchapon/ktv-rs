//! PromptPay tip QR for the band backdrop page (/tip.html).

mod promptpay;
mod qr;
mod types;
#[cfg(feature = "ffi")]
pub mod wasm;

pub use promptpay::{crc16, parse_recipient, payload};
pub use qr::{qr_path, svg, QUIET_ZONE};
pub use types::{QrPath, Recipient, RecipientError};
