//! `commands::export_database`'s Tauri commands. The logic is
//! `hoplodex_core::commands::export_database`, re-exported here.

use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::services::sandbox::Reach;
use crate::session::grants::PickKind;
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub use hoplodex_core::commands::export_database::*;

#[derive(Debug, Clone, Serialize)]
struct ProgressPayload {
    processed: usize,
    total: usize,
}

/// Asks the user, in the OS's chooser Rust opens, for the folder the new
/// database goes in, and holds it for `export_to_new_database`. `None` when the
/// user cancels.
#[tauri::command]
pub async fn choose_export_database_folder(
    session: ScopedSession,
    chooser: tauri::State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::DatabaseFolder,
        PickKind::DatabaseFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Exports the chosen scope to a new database. The passphrase dialog and the
/// copy block, so not on an async thread.
#[tauri::command]
pub async fn export_to_new_database(
    input: ExportDatabaseInput,
    app: AppHandle,
    session: ScopedSession,
) -> Result<ExportDatabaseResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let machine = app.state::<crate::services::machine_settings::MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        let reach = app.state::<Arc<Reach>>();
        ops::export_to_new_database(
            &session.session,
            session.id,
            &machine,
            &**dialog,
            &reach,
            &input,
            &|processed, total| {
                let _ = app.emit("export_database:progress", ProgressPayload { processed, total });
            },
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not export: {e}")))?
}
