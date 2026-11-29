/// This build's version, the one in `Cargo.toml`, `tauri.conf.json` and
/// `package.json` (`tests/app_version_test.rs` keeps them equal). It is what
/// `app_state.last_saved_version` records (008
/// research.md §16).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `assert!` for a timing budget in a unit test, skipped under CI (`CI=true`):
/// the rule of `support::assert_budget!` in `tests/support/mod.rs`, for the
/// tests in `src/` (docs/development/ci.md). Defined before the modules, so
/// every one of them has it.
#[cfg(test)]
macro_rules! assert_budget {
    ($($arg:tt)+) => {
        if std::env::var_os("CI").is_none_or(|ci| ci != "true") {
            assert!($($arg)+);
        }
    };
}

pub mod allocator;
pub mod app_dirs;
pub mod commands;
pub mod commands_list;
pub mod db;
pub mod drops;
pub mod logging;
pub mod models;
pub mod platform;
pub mod services;
pub mod session;
pub mod window_controls;
