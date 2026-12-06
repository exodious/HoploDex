/// This build's version, the one in `Cargo.toml`, `tauri.conf.json` and
/// `package.json` (`tests/app_version_test.rs` keeps them equal). It is what
/// `app_state.last_saved_version` records (008
/// research.md §16).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The timing budget check for the unit tests in `src/`: the integration
/// tests' own, best of three (docs/development/ci.md, "Timing budgets").
#[cfg(test)]
#[path = "../tests/support/budget.rs"]
mod budget;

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
pub mod app_dirs;
pub mod commands;
pub mod commands_list;
pub mod db;
pub mod drops;
pub mod logging;
pub mod models;
pub mod pinch;
pub mod platform;
pub mod services;
pub mod session;
pub mod window_controls;
