//! `commands::troubleshooting_log`'s Tauri commands. The logic is
//! `hoplodex_core::commands::troubleshooting_log`, re-exported here.

use crate::commands::documents::Opener;
use crate::commands::error::CommandError;
use crate::logging;
use crate::models::troubleshooting_log::{LogState, TroubleshootingLog};
use crate::services::machine_settings::MachineSettings;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::troubleshooting_log::*;

#[tauri::command]
pub async fn get_troubleshooting_log() -> Result<TroubleshootingLog, CommandError> {
    Ok(logging::status())
}

#[tauri::command]
pub async fn set_troubleshooting_log(
    state: LogState,
    machine: State<'_, MachineSettings>,
) -> Result<TroubleshootingLog, CommandError> {
    Ok(set_state(&machine, state))
}

/// The OS's file manager may take a moment, so not on an async thread.
#[tauri::command]
pub async fn show_troubleshooting_log(app: AppHandle) -> Result<(), CommandError> {
    tauri::async_runtime::spawn_blocking(move || {
        let opener = app.state::<Arc<dyn Opener>>();
        show(&**opener, logging::current_path().as_deref())
    })
    .await
    .map_err(|_| CommandError::new("INTERNAL_ERROR", "The log file couldn't be shown."))?
}
