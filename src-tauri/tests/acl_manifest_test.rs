//! 007 research.md §5: Tauri counts every registered custom protocol as local,
//! and with no app manifest a local page may call every app command. So
//! `build.rs` gives `tauri_build` an app manifest naming every command
//! (`COMMANDS`), and `capabilities/default.json` allows each one on the
//! `main` window only. These read the shipped files and fail unless the
//! three lists agree, so a command can't be registered without a permission
//! or allowed without being registered, and the preview surface (window
//! `preview`) is never granted anything.

use std::collections::BTreeSet;
use std::path::PathBuf;

use hoplodex_lib::commands_list::COMMANDS;
use serde_json::Value;

fn manifest_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
}

/// The command names `generate_handler!` in `main.rs` registers.
fn registered_commands() -> BTreeSet<String> {
    let source = std::fs::read_to_string(manifest_path("src/main.rs")).unwrap();
    let start = source.find("generate_handler![").expect("main.rs has generate_handler!")
        + "generate_handler![".len();
    let end = start + source[start..].find(']').expect("generate_handler! is closed");
    source[start..end]
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| entry.rsplit("::").next().unwrap().to_string())
        .collect()
}

/// The permission Tauri generates for an app command.
fn permission_for(command: &str) -> String {
    format!("allow-{}", command.replace('_', "-"))
}

fn capabilities() -> Vec<(String, Value)> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(manifest_path("capabilities")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        found.push((path.display().to_string(), value));
    }
    assert!(!found.is_empty(), "no capability files");
    found
}

fn permission_names(capability: &Value) -> Vec<String> {
    capability["permissions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| p.as_str().or_else(|| p["identifier"].as_str()).unwrap().to_string())
        .collect()
}

fn missing(label: &str, from: &BTreeSet<String>, to: &BTreeSet<String>) -> Vec<String> {
    from.difference(to).map(|name| format!("{name} (missing from {label})")).collect()
}

#[test]
fn commands_handler_and_capability_name_the_same_commands() {
    let listed: BTreeSet<String> = COMMANDS.iter().map(|c| c.to_string()).collect();
    assert_eq!(listed.len(), COMMANDS.len(), "COMMANDS names a command twice");
    let registered = registered_commands();

    let mut allowed = BTreeSet::new();
    for (_, capability) in capabilities() {
        for name in permission_names(&capability) {
            if name.starts_with("allow-") {
                allowed.insert(name);
            }
        }
    }
    let permissions: BTreeSet<String> = listed.iter().map(|c| permission_for(c)).collect();
    let registered_permissions: BTreeSet<String> =
        registered.iter().map(|c| permission_for(c)).collect();

    let mut problems = Vec::new();
    problems.extend(missing("COMMANDS", &registered, &listed));
    problems.extend(missing("generate_handler!", &listed, &registered));
    problems.extend(missing("capabilities/default.json", &permissions, &allowed));
    // A plain `allow-…` permission is an app command's; plugins' are prefixed
    // (`core:`).
    problems.extend(missing("COMMANDS and generate_handler!", &allowed, &permissions));
    problems.extend(missing("capabilities/default.json", &registered_permissions, &allowed));
    assert!(problems.is_empty(), "the command lists disagree:\n  {}", problems.join("\n  "));
}

#[test]
fn every_capability_is_for_the_main_web_view_alone() {
    // Tauri allows a command to every web view in a window the capability
    // names (`resolve_access` matches `windows` against the web view's
    // window), and the preview surface is a child web view of the main
    // window: so a capability names the web view, never the window. Found by
    // the surface check on macOS, where the surface's page was answered.
    for (path, capability) in capabilities() {
        assert_eq!(
            capability["webviews"],
            serde_json::json!(["main"]),
            "{path}: a capability must name exactly the main web view (the preview surface gets none)"
        );
        assert!(
            capability.get("windows").is_none(),
            "{path}: a capability must not name windows: every web view in one is allowed"
        );
    }
}

/// The page's only uses of Tauri's own commands: listening for events (the
/// backend's, and Tauri's file drops), setting the window's title, and the
/// slideshow's full screen (030 research.md §3), and the zoom the prototype
/// (379) adds for its hotkeys. No
/// `core:default` or `dialog:default`, which grant far more; an E2E build adds
/// `core:event:allow-emit` at run time for its specs (main.rs).
#[test]
fn the_page_gets_only_the_plugin_permissions_it_uses() {
    let mut granted = BTreeSet::new();
    for (_, capability) in capabilities() {
        granted.extend(permission_names(&capability).into_iter().filter(|p| p.contains(':')));
    }
    let expected: BTreeSet<String> = [
        "core:event:allow-listen",
        "core:event:allow-unlisten",
        "core:window:allow-is-fullscreen",
        "core:window:allow-set-fullscreen",
        "core:webview:allow-set-webview-zoom",
        "core:window:allow-set-title",
    ]
    .map(String::from)
    .into();
    assert_eq!(granted, expected, "the capabilities' plugin permissions changed");
}
