//! C ABI for public/chords.js: the page writes `<key or nothing>\n<sheet text>` into a [`text_buffer`], takes the
//! JSON from [`sheet_json`] and gives both back with [`release_text`].

use crate::{view, Key, Sheet};

#[no_mangle]
pub extern "C" fn text_buffer(len: usize) -> *mut u8 {
    Box::leak(vec![0_u8; len].into_boxed_slice()).as_mut_ptr()
}

/// # Safety
/// `ptr` and `len` come from one [`text_buffer`] or [`sheet_json`] call, not released before.
#[no_mangle]
pub unsafe extern "C" fn release_text(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// The answer for the page: a [`crate::SheetView`], or `{"error": "...", "line": n}`.
pub fn answer(input: &str, shift: i32) -> String {
    let (key, text) = input.split_once('\n').unwrap_or((input, ""));
    match text.parse::<Sheet>() {
        Ok(sheet) => {
            serde_json::to_string(&view(&sheet, key.parse::<Key>().ok(), shift)).unwrap_or_default()
        }
        Err(error) => {
            serde_json::json!({ "error": error.to_string(), "line": error.line }).to_string()
        }
    }
}

/// [`answer`] as UTF-8, its length written to `out_len` (4 bytes, any alignment).
///
/// # Safety
/// `ptr` holds `len` bytes; `out_len` has 4 writable bytes.
#[no_mangle]
pub unsafe extern "C" fn sheet_json(
    ptr: *const u8,
    len: usize,
    shift: i32,
    out_len: *mut u32,
) -> *mut u8 {
    let input = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr, len) });
    let bytes = answer(&input, shift).into_bytes().into_boxed_slice();
    // At most a few hundred KB (MAX_BARS): always fits
    unsafe { out_len.write_unaligned(bytes.len() as u32) };
    Box::leak(bytes).as_mut_ptr()
}
