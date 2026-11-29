//! The Athletic Standard core as WebAssembly (D312).
//!
//! The module exports three functions and imports nothing:
//!
//! - `ath_alloc(len) -> ptr`: room for a request of `len` bytes.
//! - `ath_call(ptr, len) -> u64`: answer the UTF-8 JSON request at `ptr`. The
//!   answer's address is the high 32 bits and its length the low 32 bits.
//!   The request's room is freed.
//! - `ath_free(ptr, len)`: free an answer once it is read.
//!
//! Requests and answers are those of `athleticstandard_core::engine`. The
//! wrapper adds no logic, so the WebAssembly build and the native program give
//! the same results.

/// Room for `len` bytes, owned by the caller until passed to `ath_call` or `ath_free`.
#[no_mangle]
pub extern "C" fn ath_alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let pointer = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    pointer
}

/// Free room `ath_alloc` gave, or an answer `ath_call` returned.
///
/// # Safety
/// `pointer` and `len` must be one room or answer from this module, freed once.
#[no_mangle]
pub unsafe extern "C" fn ath_free(pointer: *mut u8, len: usize) {
    drop(Vec::from_raw_parts(pointer, 0, len.max(1)));
}

/// Answer one request.
///
/// # Safety
/// `pointer` and `len` must be a room from `ath_alloc` holding `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn ath_call(pointer: *mut u8, len: usize) -> u64 {
    let request = Vec::from_raw_parts(pointer, len, len.max(1));
    let answer = match std::str::from_utf8(&request) {
        Ok(text) => athleticstandard_core::engine::call_text(text),
        Err(_) => r#"{"ok":false,"error":"the request is not UTF-8"}"#.to_string(),
    };
    // A boxed slice's capacity is its length, so `ath_free` frees it exactly.
    let bytes = answer.into_bytes().into_boxed_slice();
    let length = bytes.len() as u64;
    let address = Box::into_raw(bytes) as *mut u8 as u64;
    (address << 32) | length
}
