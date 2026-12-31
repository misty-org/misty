// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! The WASM bridge: JSON in, JSON out, through linear memory. No bindgen: the editor's loader
//! (misty-ui's `desktop/canvas/database/formula/engine.ts`) calls `misty_canvas_alloc`, writes UTF-8 JSON,
//! calls `misty_canvas_call(op, ptr, len)`, reads `(ptr << 32) | len` back and frees both buffers.

use std::alloc::{Layout, alloc, dealloc};

#[unsafe(no_mangle)]
pub extern "C" fn misty_canvas_alloc(len: usize) -> *mut u8 {
    // SAFETY: a non-zero size with byte alignment is a valid layout.
    unsafe { alloc(Layout::from_size_align_unchecked(len.max(1), 1)) }
}

/// # Safety
/// `ptr` and `len` come from `misty_canvas_alloc` or `misty_canvas_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misty_canvas_free(ptr: *mut u8, len: usize) {
    unsafe { dealloc(ptr, Layout::from_size_align_unchecked(len.max(1), 1)) }
}

/// # Safety
/// `ptr..ptr+len` is a buffer from `misty_canvas_alloc` holding UTF-8 JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn misty_canvas_call(op: u32, ptr: *const u8, len: usize) -> u64 {
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let input: serde_json::Value = serde_json::from_slice(bytes).unwrap_or(serde_json::Value::Null);
    let out = serde_json::to_vec(&crate::dispatch(op, &input)).unwrap_or_default();
    let n = out.len();
    let p = misty_canvas_alloc(n);
    // SAFETY: `p` has room for `n` bytes.
    unsafe { std::ptr::copy_nonoverlapping(out.as_ptr(), p, n) };
    ((p as u64) << 32) | n as u64
}
