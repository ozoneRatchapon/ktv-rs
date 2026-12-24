//! C ABI for public/tip.js: the page writes the typed number into a [`text_buffer`], asks [`promptpay_check`], then
//! takes the `<svg>` bytes from [`promptpay_svg`] and gives them back with [`release_text`].

use crate::{parse_recipient, payload_with_amount, qr_path, svg};

#[no_mangle]
pub extern "C" fn text_buffer(len: usize) -> *mut u8 {
    Box::leak(vec![0_u8; len].into_boxed_slice()).as_mut_ptr()
}

/// # Safety
/// `ptr` and `len` come from one [`text_buffer`] or [`promptpay_svg`] call, not released before.
#[no_mangle]
pub unsafe extern "C" fn release_text(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// # Safety
/// `ptr` holds `len` bytes.
unsafe fn text<'a>(ptr: *const u8, len: usize) -> &'a str {
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(ptr, len) }).unwrap_or("\u{0}")
}

/// 0 when the number makes a PromptPay QR, else [`crate::RecipientError::code`].
///
/// # Safety
/// `ptr` holds `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn promptpay_check(ptr: *const u8, len: usize) -> u32 {
    match parse_recipient(unsafe { text(ptr, len) }) {
        Ok(_) => 0,
        Err(error) => error.code(),
    }
}

/// The QR's `<svg>` as UTF-8, its length written to `out_len` (4 bytes, any alignment); null when the number is
/// refused.
///
/// # Safety
/// `ptr` holds `len` bytes; `out_len` has 4 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn promptpay_svg(ptr: *const u8, len: usize, out_len: *mut u32) -> *mut u8 {
    unsafe { promptpay_amount_svg(ptr, len, 0, out_len) }
}

/// [`promptpay_svg`] for a set amount in satang (0: none), so the payer's bank app fills it in.
///
/// # Safety
/// `ptr` holds `len` bytes; `out_len` has 4 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn promptpay_amount_svg(
    ptr: *const u8,
    len: usize,
    satang: u32,
    out_len: *mut u32,
) -> *mut u8 {
    let Some(qr) = parse_recipient(unsafe { text(ptr, len) })
        .ok()
        .and_then(|recipient| qr_path(&payload_with_amount(&recipient, Some(satang))))
    else {
        return std::ptr::null_mut();
    };
    let bytes = svg(&qr).into_bytes().into_boxed_slice();
    // An SVG of a few KB always fits
    unsafe { out_len.write_unaligned(bytes.len() as u32) };
    Box::leak(bytes).as_mut_ptr()
}

/// Any text (a link) as a QR `<svg>`, like [`promptpay_svg`]; null when the text is too long for a QR.
///
/// # Safety
/// `ptr` holds `len` bytes; `out_len` has 4 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn text_svg(ptr: *const u8, len: usize, out_len: *mut u32) -> *mut u8 {
    let Some(qr) = qr_path(unsafe { text(ptr, len) }) else {
        return std::ptr::null_mut();
    };
    let bytes = svg(&qr).into_bytes().into_boxed_slice();
    unsafe { out_len.write_unaligned(bytes.len() as u32) };
    Box::leak(bytes).as_mut_ptr()
}
