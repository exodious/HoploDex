//! `commands::import_database`'s Tauri commands. The logic is
//! `hoplodex_core::commands::import_database`, re-exported here.

use crate::app_dirs;
use crate::commands::CommandError;
use crate::ipc::ScopedSession;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::session::Session;
use crate::session::grants::PickKind;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub use hoplodex_core::commands::import_database::*;

/// Lets the user pick a database file to import records from, and holds it
/// for `open_import_source`. `None` when the user cancels.
#[tauri::command]
pub async fn choose_import_database_file(
    session: ScopedSession,
    chooser: State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::DatabaseFile,
        PickKind::ImportDatabase,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

/// Opens another database as a source. The passphrase dialog blocks until
/// answered, so not on an async thread.
#[tauri::command]
pub async fn open_import_source(
    database_path: String,
    app: AppHandle,
    session: ScopedSession,
) -> Result<crate::models::restore::RestoreSourceInfo, CommandError> {
    let scratch = app_dirs::cache_dir(&app).map_err(|err| {
        log::error!("no cache directory for an import: {err}");
        CommandError::new("INTERNAL_ERROR", "The database couldn't be opened.")
    })?;
    let scratch = scratch.join(crate::services::restore::source::SCRATCH_DIR);
    let id = session.id;
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let machine = app.state::<crate::services::machine_settings::MachineSettings>();
        let dialog = app.state::<Arc<dyn PassphraseDialog>>();
        ops::open_import_source(&session, id, &machine, &**dialog, &scratch, &database_path)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not open the database: {e}")))?
}

/// Lists and searches the other database's records.
#[tauri::command]
pub async fn list_import_records(
    source_id: u64,
    query: String,
    kind: crate::models::restore::Kind,
    hide_here: bool,
    limit: usize,
    session: ScopedSession,
) -> Result<crate::models::import_database::ImportList, CommandError> {
    ops::list_import_records(
        &session.session,
        session.id,
        source_id,
        &query,
        kind,
        hide_here,
        limit,
    )
}

/// Plans the import without saving anything.
#[tauri::command]
pub async fn check_import(
    source_id: u64,
    choices: Vec<crate::models::import_database::ImportChoice>,
    session: ScopedSession,
) -> Result<crate::models::import_database::ImportCheck, CommandError> {
    let (open, id) = (session.session.clone(), session.id);
    // The questions are asked, not answered, here: a check assumes no policy is copied.
    tauri::async_runtime::spawn_blocking(move || {
        ops::check_import(&open, id, source_id, &choices, &Default::default())
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not check the import: {e}")))?
}

/// Copies what the user chose from the other database.
#[tauri::command]
pub async fn apply_import(
    source_id: u64,
    choices: Vec<crate::models::import_database::ImportChoice>,
    answers: crate::models::import_database::ImportAnswers,
    confirmed: bool,
    session: ScopedSession,
) -> Result<crate::models::import_database::ImportResult, CommandError> {
    let (open, id) = (session.session.clone(), session.id);
    tauri::async_runtime::spawn_blocking(move || {
        ops::apply_import(&open, id, source_id, &choices, &answers, confirmed)
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not import: {e}")))?
}
