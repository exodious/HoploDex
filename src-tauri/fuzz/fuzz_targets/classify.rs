//! `classify` and `classify_header` on an arbitrary file name and content
//! (007 FR-016). An input is the name, a NUL, then the file's bytes; one with
//! no NUL is a name alone, for an empty file. The header check gets the first
//! `HEADER_BYTES`, as a file attached from its path is first read.
#![no_main]

use hoplodex_lib::services::document_types::{HEADER_BYTES, classify, classify_header};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| {
    let (name, bytes) = match input.iter().position(|&b| b == 0) {
        Some(at) => (&input[..at], &input[at + 1..]),
        None => (input, &[][..]),
    };
    let name = String::from_utf8_lossy(name);
    let _ = classify_header(&name, &bytes[..bytes.len().min(HEADER_BYTES)]);
    let _ = classify(&name, bytes);
});
