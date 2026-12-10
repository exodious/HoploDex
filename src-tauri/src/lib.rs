//! The HoploDex desktop app: Tauri and the desktop shell around
//! `hoplodex-core`, whose modules are re-exported here under the same paths.

pub use hoplodex_core::{APP_VERSION, allocator, db, logging, models, session};

// The backend can't tell a shipped build from a test one: only a crate with
// tauri-build has `not(dev)`, which says Tauri's `custom-protocol` is on, and
// `tauri build` turns that on directly, without the app's own `custom-protocol`
// feature. So the test-only features are refused here, by what the core was
// built with, which a feature turned on in it directly can't get past.
const _: () = assert!(
    !(hoplodex_core::MOCK_KEYRING_FEATURE && cfg!(not(dev)) && !cfg!(feature = "e2e")),
    "the `mock-keyring` feature is for `cargo test` and E2E builds only: never with \
     `custom-protocol` (the app's or Tauri's) unless `e2e` brings it"
);
const _: () = assert!(
    !(hoplodex_core::TEST_KDF_FEATURE && (cfg!(not(dev)) || cfg!(feature = "e2e"))),
    "the `test-kdf` feature is for `cargo test` builds only: never with `custom-protocol` (the app's \
     or Tauri's) or `e2e`, and never without debug assertions (a release, E2E or shipped build)"
);
const _: () = assert!(
    !(hoplodex_core::UPGRADE_TEST_STEPS_FEATURE && (cfg!(not(dev)) || cfg!(feature = "e2e"))),
    "the `upgrade-test-steps` feature is for `cargo test` builds only: never with `custom-protocol` \
     (the app's or Tauri's) or `e2e`"
);
// The core records its own package version as the app's.
const _: () = {
    let (core, app) = (APP_VERSION.as_bytes(), env!("CARGO_PKG_VERSION").as_bytes());
    let mut same = core.len() == app.len();
    let mut i = 0;
    while same && i < app.len() {
        same = core[i] == app[i];
        i += 1;
    }
    assert!(same, "hoplodex-core's version differs from the app's: bump core/Cargo.toml too");
};

/// The timing budget check for the unit tests in `src/`: the integration
/// tests' own, best of three (docs/development/ci.md, "Timing budgets").
#[cfg(test)]
#[path = "../tests/support/budget.rs"]
mod budget;

pub mod app_dirs;
pub mod commands;
pub mod commands_list;
pub mod drops;
pub mod hand_off;
pub mod ipc;
pub mod pinch;
pub mod platform;
pub mod services;
pub mod window_controls;
