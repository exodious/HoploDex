//! The page's color mode, layout and slideshow options, kept in
//! `machine.json` because the main web view keeps no storage (code scanning
//! alert `plaintext-lifetime/cwe-922`), and the main window's zoom (033).
//! Unscoped: they touch no database. The page reads the appearance at start
//! from `window.__HOPLODEX_APPEARANCE__`, which `main.rs` sets; `main.rs` sets
//! the remembered zoom on the main web view as it is built.

use tauri::{AppHandle, Manager, Runtime, State};

use crate::commands::error::CommandError;
use crate::models::appearance::{Appearance, Zoom, ZoomStep};
use crate::services::machine_settings::MachineSettings;

#[tauri::command]
pub async fn set_appearance(
    appearance: Appearance,
    machine: State<'_, MachineSettings>,
) -> Result<(), CommandError> {
    machine.set_appearance(appearance);
    Ok(())
}

/// Moves the main window's zoom one step and returns it, a percentage (033
/// FR-002, contracts/tauri-commands.md). The page sends only a direction, so
/// it can't set a zoom outside the steps (033 FR-004).
#[tauri::command]
pub async fn zoom(
    step: ZoomStep,
    app: AppHandle,
    machine: State<'_, MachineSettings>,
) -> Result<u16, CommandError> {
    Ok(step_zoom(&app, &machine, step).into())
}

/// The `zoom` command's work, which the macOS View menu's items share.
pub fn step_zoom<R: Runtime>(
    app: &AppHandle<R>,
    machine: &MachineSettings,
    step: ZoomStep,
) -> Zoom {
    let zoom = machine.step_zoom(step, |zoom| set_main_zoom(app, zoom));
    // The return to 100% returns a pinch to 1× too (033 FR-011).
    if step == ZoomStep::Reset
        && let Some(main) = app.get_webview("main")
    {
        crate::pinch::reset(&main);
    }
    zoom
}

/// Sets `zoom` on the main web view; a failure is logged, and the page stays
/// as it was.
pub fn set_main_zoom<R: Runtime>(app: &AppHandle<R>, zoom: Zoom) {
    match app.get_webview("main") {
        Some(main) => {
            if let Err(err) = main.set_zoom(zoom.factor()) {
                log::warn!("the main web view's zoom could not be set: {err}");
            }
        }
        None => log::warn!("no main web view to zoom"),
    }
}
