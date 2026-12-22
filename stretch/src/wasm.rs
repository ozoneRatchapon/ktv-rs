//! The WebAssembly face, plain C ABI (no bindings generator): the worker (`public/stretch.js`) asks for buffers in
//! this module's memory, copies samples in, and reads results out. Lengths are in elements.

use crate::wsola;

/// A zeroed buffer of `len` `T`s, owned by the caller until [`release`].
fn leak<T: Default + Clone>(len: usize) -> *mut T {
    Box::leak(vec![T::default(); len].into_boxed_slice()).as_mut_ptr()
}

/// # Safety
/// `ptr` and `len` come from one [`buffer`] / [`plan_buffer`] call with the same type, not released before.
unsafe fn take<T>(ptr: *mut T, len: usize) -> Box<[T]> {
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) }
}

#[no_mangle]
pub extern "C" fn buffer(len: usize) -> *mut f32 {
    leak(len)
}

#[no_mangle]
pub extern "C" fn plan_buffer(len: usize) -> *mut u32 {
    leak(len)
}

/// # Safety
/// See [`take`].
#[no_mangle]
pub unsafe extern "C" fn release(ptr: *mut f32, len: usize) {
    drop(unsafe { take(ptr, len) });
}

/// # Safety
/// See [`take`].
#[no_mangle]
pub unsafe extern "C" fn release_plan(ptr: *mut u32, len: usize) {
    drop(unsafe { take(ptr, len) });
}

#[no_mangle]
pub extern "C" fn frames(len: usize, rate: f64) -> usize {
    wsola::frames(len, rate)
}

#[no_mangle]
pub extern "C" fn out_length(len: usize, rate: f64) -> usize {
    wsola::out_length(len, rate)
}

/// # Safety
/// Both are buffers of at least `len` samples.
#[no_mangle]
pub unsafe extern "C" fn add_into(mix: *mut f32, channel: *const f32, len: usize) {
    let (mix, channel) = unsafe {
        (
            std::slice::from_raw_parts_mut(mix, len),
            std::slice::from_raw_parts(channel, len),
        )
    };
    wsola::add_into(mix, channel);
}

/// # Safety
/// `mix` holds `len` samples; `plan` has room for `frames(len, rate)`.
#[no_mangle]
pub unsafe extern "C" fn splice_plan(mix: *const f32, len: usize, rate: f64, plan: *mut u32) {
    let (mix, plan) = unsafe {
        (
            std::slice::from_raw_parts(mix, len),
            std::slice::from_raw_parts_mut(plan, wsola::frames(len, rate)),
        )
    };
    wsola::splice_plan_into(mix, rate, plan);
}

/// # Safety
/// `channel` holds `len` samples, `plan` `frames` entries, `out` `out_len` samples.
#[no_mangle]
pub unsafe extern "C" fn apply_plan(
    channel: *const f32,
    len: usize,
    plan: *const u32,
    frames: usize,
    out: *mut f32,
    out_len: usize,
) {
    let (channel, plan, out) = unsafe {
        (
            std::slice::from_raw_parts(channel, len),
            std::slice::from_raw_parts(plan, frames),
            std::slice::from_raw_parts_mut(out, out_len),
        )
    };
    wsola::apply_plan_into(channel, plan, out);
}

#[no_mangle]
pub extern "C" fn pitch_factor(semitones: f64) -> f64 {
    wsola::pitch_factor(semitones)
}

/// # Safety
/// `input` holds `len` samples, `out` `out_len`.
#[no_mangle]
pub unsafe extern "C" fn resample(
    input: *const f32,
    len: usize,
    out: *mut f32,
    out_len: usize,
    step: f64,
) {
    let (input, out) = unsafe {
        (
            std::slice::from_raw_parts(input, len),
            std::slice::from_raw_parts_mut(out, out_len),
        )
    };
    crate::resample::Resampler::new(step).process(input, out, step);
}
