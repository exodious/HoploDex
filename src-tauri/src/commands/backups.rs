//! `commands::backups`'s Tauri commands. The logic is
//! `hoplodex_core::commands::backups`, re-exported here.

use crate::app_dirs;
use crate::commands::CommandError;
use crate::commands::databases::PROBE_DIR;
use crate::commands::databases::ops::known_location;
use crate::ipc::ScopedSession;
use crate::models::database::{
    BackupList, BackupsDeleted, CheckedBackup, DatabaseStatus, PassphraseChanged,
};
use crate::services::machine_settings::MachineSettings;
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::session::scoped::Target;
use crate::session::{Session, SessionId};
use std::sync::Arc;
use tauri::ipc::Request;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::backups::*;

#[tauri::command]
pub async fn list_backups(
    database_path: Option<String>,
    request: Request<'_>,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<BackupList, CommandError> {
    if let Some(path) = &database_path {
        known_location(&machine, path)?;
    }
    let target = Target::from_request(database_path.as_deref(), request.headers())?;
    ops::list_backups(&session, &machine, target)
}

/// What restoring a backup would do, before anything is copied (009 FR-019),
/// asking for its passphrase in the native dialog (amended 2026-11-04).
/// Unscoped like `restore_backup`: with a `database_path` it works on a
/// damaged database with nothing open, and otherwise needs the request's
/// session. The dialog blocks until answered, so not on an async thread.
#[tauri::command]
pub async fn check_backup(
    backup_path: String,
    database_path: Option<String>,
    request: Request<'_>,
    app: AppHandle,
) -> Result<CheckedBackup, CommandError> {
    let open = match Target::from_request(database_path.as_deref(), request.headers())? {
        Target::Open(id) => Some(id),
        Target::At(_) => None,
    };
    if let Some(path) = &database_path {
        known_location(&app.state::<MachineSettings>(), path)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        let target = match (open, database_path.as_deref()) {
            (Some(id), _) => Target::Open(id),
            (None, path) => Target::At(path.unwrap_or_default()),
        };
        ops::check_backup_typed(&session, &machine, &**dialog, &backup_path, target)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not check the backup: {e}")))?
}

/// Restores the backup `check_backup` checked, with the passphrase it kept
/// under `check_id`.
#[tauri::command]
pub async fn restore_backup(
    check_id: u64,
    database_path: Option<String>,
    upgrade: Option<bool>,
    request: Request<'_>,
    session: State<'_, Session>,
    machine: State<'_, MachineSettings>,
) -> Result<DatabaseStatus, CommandError> {
    if let Some(path) = &database_path {
        known_location(&machine, path)?;
    }
    // The open database is restored only in the session the request names.
    let target = Target::from_request(database_path.as_deref(), request.headers())?;
    let check_id = SessionId::from_request(check_id).unwrap_or(SessionId::NONE);
    ops::restore_checked_backup(
        &session,
        &machine,
        check_id,
        target,
        upgrade.unwrap_or(false),
        session.reach(),
    )
}

/// Lets go of the backup `check_backup` checked, and the passphrase it kept:
/// the restore's confirmation was canceled.
#[tauri::command]
pub async fn drop_backup_check(
    check_id: u64,
    session: State<'_, Session>,
) -> Result<(), CommandError> {
    if let Some(id) = SessionId::from_request(check_id) {
        drop(session.take_backup_check(id));
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_all_backups(
    confirmed: bool,
    session: ScopedSession,
    machine: State<'_, MachineSettings>,
) -> Result<BackupsDeleted, CommandError> {
    ops::delete_all_backups(&session.session, session.id, &machine, confirmed)
}

/// The dialog blocks until answered, so not on an async thread.
#[tauri::command]
pub async fn change_passphrase(
    app: AppHandle,
    session: ScopedSession,
) -> Result<PassphraseChanged, CommandError> {
    let scratch = app_dirs::cache_dir(&app).map_err(|err| {
        log::error!("no cache directory for the passphrase check: {err}");
        CommandError::new("INTERNAL_ERROR", "The current passphrase couldn't be checked.")
    })?;
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::change_passphrase_typed(&session, id, &machine, &scratch.join(PROBE_DIR), &**dialog)
    })
    .await
    .map_err(|e| {
        CommandError::new("INTERNAL_ERROR", format!("Could not change the passphrase: {e}"))
    })?
}
