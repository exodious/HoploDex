//! What the backend knows of the operating system's notices, which the
//! desktop app's listeners hear.

use std::sync::atomic::{AtomicBool, Ordering};

static SCREEN_LOCK_SUPPORTED: AtomicBool = AtomicBool::new(false);

/// Whether this desktop tells applications that the screen locked (003 FR-038),
/// as found when the listener started. Always false before then, as in the
/// tests.
pub fn screen_lock_supported() -> bool {
    SCREEN_LOCK_SUPPORTED.load(Ordering::SeqCst)
}

/// Set by the listener, when it starts.
pub fn set_screen_lock_supported(supported: bool) {
    SCREEN_LOCK_SUPPORTED.store(supported, Ordering::SeqCst);
}
