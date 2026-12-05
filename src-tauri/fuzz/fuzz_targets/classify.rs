//! `classify` and `classify_header` on an arbitrary file name and content
//! (007 FR-016). An input is the name, a NUL, then the file's bytes; one with
//! no NUL is a name alone, for an empty file. The header check gets the first
//! `HEADER_BYTES`, as a file attached from its path is first read.
//!
//! A single allocation over `MAX_ALLOCATION` aborts, so libFuzzer records the
//! input: its own `-malloc_limit_mb` needs a sanitizer's malloc hooks.
#![no_main]

use std::alloc::{GlobalAlloc, Layout, System};

use hoplodex_lib::services::document_types::{HEADER_BYTES, classify, classify_header};
use libfuzzer_sys::fuzz_target;

const MAX_ALLOCATION: usize = 128 << 20;

struct Limited;

fn check(size: usize) {
    if size > MAX_ALLOCATION {
        std::process::abort();
    }
}

unsafe impl GlobalAlloc for Limited {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        check(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        check(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        check(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Limited = Limited;

fuzz_target!(|input: &[u8]| {
    let (name, bytes) = match input.iter().position(|&b| b == 0) {
        Some(at) => (&input[..at], &input[at + 1..]),
        None => (input, &[][..]),
    };
    let name = String::from_utf8_lossy(name);
    let _ = classify_header(&name, &bytes[..bytes.len().min(HEADER_BYTES)]);
    let _ = classify(&name, bytes);
});
