//! `commands::restore`'s Tauri commands. The logic is
//! `hoplodex_core::commands::restore`, re-exported here.

use crate::app_dirs;
use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::session::Session;
use crate::session::grants::PickKind;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::restore::*;

/// Asks the user, in the OS's chooser Rust opens, for a backup file to restore
/// records from, and holds it for `open_restore_source`. `None` when the user
/// cancels.
#[tauri::command]
pub async fn choose_restore_backup_file(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::BackupFile,
        PickKind::BackupFile,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Opens a backup as a restore source. The dialog blocks until answered, so
/// not on an async thread.
#[tauri::command]
pub async fn open_restore_source(
    backup_path: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<crate::models::restore::RestoreSourceInfo, CommandError> {
    let scratch = app_dirs::cache_dir(&app).map_err(|err| {
        log::error!("no cache directory for a restore: {err}");
        CommandError::new("INTERNAL_ERROR", "The backup couldn't be opened.")
    })?;
    let scratch = scratch.join(crate::services::restore::source::SCRATCH_DIR);
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<crate::services::machine_settings::MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::open_restore_source(&session, id, &machine, &**dialog, &scratch, &backup_path)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not open the backup: {e}")))?
}

/// Closes every backup opened for restoring, and deletes any temporary copy.
#[tauri::command]
pub async fn close_restore_sources(session: ScopedSession) -> Result<(), CommandError> {
    ops::close_restore_sources(&session.session, session.id)
}

/// What the backup holds that the database lacks.
#[tauri::command]
pub async fn list_restore_deleted(
    source_id: u64,
    session: ScopedSession,
) -> Result<crate::models::restore::DeletedList, CommandError> {
    ops::list_restore_deleted(&session.session, session.id, source_id)
}

/// Compares one record or policy with the backup.
#[tauri::command]
pub async fn compare_restore(
    source_id: u64,
    target: crate::models::restore::RestoreTarget,
    session: ScopedSession,
) -> Result<crate::models::restore::RestoreComparison, CommandError> {
    ops::compare_restore(&session.session, session.id, source_id, &target)
}

/// One photo's thumbnail from the backup.
#[tauri::command]
pub async fn get_restore_thumbnail(
    source_id: u64,
    photo_backup_id: i64,
    session: ScopedSession,
) -> Result<tauri::ipc::Response, CommandError> {
    ops::get_restore_thumbnail(&session.session, session.id, source_id, photo_backup_id)
        .map(tauri::ipc::Response::new)
}

/// Restores what the user chose from the backup.
#[tauri::command]
pub async fn apply_restore(
    source_id: u64,
    target: crate::models::restore::RestoreTarget,
    chosen_keys: Vec<String>,
    answers: crate::models::restore::Answers,
    confirmed: bool,
    session: ScopedSession,
) -> Result<crate::models::restore::RestoreResult, CommandError> {
    ops::apply_restore(
        &session.session,
        session.id,
        source_id,
        &target,
        &chosen_keys,
        &answers,
        confirmed,
    )
}
