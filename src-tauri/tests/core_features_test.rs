//! The core's `desktop` feature, on by default, holds the dependencies only the
//! desktop app uses: without default features none of them is built.

use std::path::Path;
use std::process::Command;

/// The names of `hoplodex-core`'s normal dependencies, as cargo resolves them
/// for this OS with the flags `extra`.
fn core_dependencies(extra: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--package", "hoplodex-core"])
        .args(["--edges", "normal", "--prefix", "none", "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .args(extra)
        .output()
        .expect("cargo runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
        .collect()
}

#[test]
fn the_core_without_default_features_leaves_out_the_desktop_dependencies() {
    let without = core_dependencies(&["--no-default-features"]);
    assert!(without.iter().any(|name| name == "keyring-core"), "no dependencies listed");
    for desktop_only in ["keyring", "landlock", "oo7", "zbus"] {
        assert!(!without.iter().any(|name| name == desktop_only), "{desktop_only} is built");
    }
    assert!(core_dependencies(&[]).iter().any(|name| name == "keyring"));
}
