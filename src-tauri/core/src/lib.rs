//! HoploDex's backend without the desktop shell: the database, the records,
//! the session, the logic behind the commands, backups, restore, import and
//! export. Nothing here depends on Tauri. The desktop crate (`src-tauri`)
//! holds the `#[tauri::command]` wrappers and implements the traits the
//! backend asks the shell through ([`session::SessionEvents`],
//! [`services::chooser::Chooser`], [`services::consent::Consent`],
//! [`services::passphrase_dialog::PassphraseDialog`],
//! [`services::preview::SurfaceFactory`] and [`commands::documents::Opener`]),
//! and re-exports these modules under its own paths.
//!
//! What only the desktop app uses is behind the `desktop` feature, on by
//! default (Cargo.toml says what), so the core also builds without it.

/// This build's version, the one in the app's `Cargo.toml`, `tauri.conf.json`
/// and `package.json` (`tests/app_version_test.rs` keeps them equal). It is
/// what `app_state.last_saved_version` records (008
/// research.md §16).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether the build has the test-only `mock-keyring` feature.
pub const MOCK_KEYRING_FEATURE: bool = cfg!(feature = "mock-keyring");
/// Whether the build has the test-only `test-kdf` feature.
pub const TEST_KDF_FEATURE: bool = cfg!(feature = "test-kdf");
/// Whether the build has the test-only `upgrade-test-steps` feature.
pub const UPGRADE_TEST_STEPS_FEATURE: bool = cfg!(feature = "upgrade-test-steps");

/// Counted work, for the unit tests that check an operation's work grows in
/// step with its input and not with its square: a count says that on any
/// machine at any load, where a time says it only on a quiet one
/// (docs/development/testing.md, "Counted work").
#[cfg(test)]
pub(crate) mod steps {
    thread_local! {
        static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }

    /// Counts `n` steps of work in this thread: a record or a spelling
    /// compared or hashed.
    pub(crate) fn count(n: usize) {
        STEPS.set(STEPS.get() + n as u64);
    }

    /// The steps `work` counted.
    pub(crate) fn of(work: impl FnOnce()) -> u64 {
        let before = STEPS.get();
        work();
        STEPS.get() - before
    }

    /// Checks that `steps_at(2 * size)` is under three times `steps_at(size)`:
    /// work that grows with the input doubles, and work that grows with its
    /// square quadruples.
    pub(crate) fn assert_linear(what: &str, size: usize, steps_at: impl Fn(usize) -> u64) {
        let (once, twice) = (steps_at(size), steps_at(2 * size));
        assert!(once > 0, "{what}: no steps were counted");
        assert!(
            twice < 3 * once,
            "{what}: {once} steps at {size}, {twice} at {}, more than linear",
            2 * size
        );
    }
}

pub mod allocator;
pub mod commands;
pub mod db;
pub mod logging;
pub mod models;
pub mod platform;
pub mod services;
pub mod session;
