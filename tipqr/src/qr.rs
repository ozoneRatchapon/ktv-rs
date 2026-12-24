//! QR code as one SVG path, black on white, sized by the page's CSS.

use crate::types::QrPath;
use qrcode::{Color, EcLevel, QrCode};

/// Light border around the code, in modules (the QR spec asks for 4).
pub const QUIET_ZONE: usize = 4;

/// Medium error correction: a PromptPay payload is short (version 3 or 4), so this still gives big modules for a
/// phone at the back of the room, and survives stage lights glaring on part of the screen.
pub fn qr_path(data: &str) -> Option<QrPath> {
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M).ok()?;
    let width = code.width();
    let d = code
        .to_colors()
        .iter()
        .enumerate()
        .filter(|(_, color)| **color == Color::Dark)
        .map(|(i, _)| {
            let (x, y) = (i % width + QUIET_ZONE, i / width + QUIET_ZONE);
            format!("M{x} {y}h1v1h-1z")
        })
        .collect();
    Some(QrPath {
        size: width + 2 * QUIET_ZONE,
        d,
    })
}

/// The whole `<svg>` element for [`qr_path`].
pub fn svg(qr: &QrPath) -> String {
    let QrPath { size, d } = qr;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" shape-rendering="crispEdges" role="img" aria-label="PromptPay QR code"><rect width="{size}" height="{size}" fill="#fff"/><path d="{d}" fill="#000"/></svg>"##
    )
}
