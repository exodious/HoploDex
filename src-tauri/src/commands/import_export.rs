//! `commands::import_export`'s Tauri commands. The logic is
//! `hoplodex_core::commands::import_export`, re-exported here.

use crate::commands::CommandError;
use crate::commands::firearms::ListFirearmsInput;
use crate::ipc::ScopedSession;
use crate::models::database::OperationKind;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::consent::Consent;
use crate::services::disk_space;
use crate::services::sandbox::Reach;
use crate::services::spreadsheet::SpreadsheetFormat;
use crate::session::Session;
use crate::session::grants::PickKind;
use serde::Deserialize;
use std::sync::Arc;
use tauri::{Emitter, Manager};

pub use hoplodex_core::commands::import_export::*;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCollectionInput {
    pub format: String,
    /// What `choose_export_folder` returned: the folder itself stays in Rust.
    pub folder_token: String,
    #[serde(default = "default_scope")]
    pub scope: String,
    pub filter: Option<ListFirearmsInput>,
}

fn default_scope() -> String {
    "all".to_string()
}

fn parse_format(format: &str) -> Result<SpreadsheetFormat, CommandError> {
    match format {
        "csv" => Ok(SpreadsheetFormat::Csv),
        "xlsx" => Ok(SpreadsheetFormat::Xlsx),
        other => Err(CommandError::new("VALIDATION_ERROR", format!("Unsupported format: {other}"))),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
struct ProgressPayload {
    processed: usize,
    total: usize,
}

/// Input for `get_export_scope` (006 contracts/tauri-commands.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetExportScopeInput {
    #[serde(default = "default_scope")]
    pub scope: String,
    pub filter: Option<ListFirearmsInput>,
}

/// Asks the user for the spreadsheets to import, in the OS's chooser, and
/// holds them for `import_collection` (code scanning alert `paths/cwe-73` on
/// `add_document_from_path`). Empty when the user cancels.
#[tauri::command]
pub async fn choose_import_files(
    session: ScopedSession,
    chooser: tauri::State<'_, Arc<dyn Chooser>>,
) -> Result<Vec<ChosenPath>, CommandError> {
    choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::ImportFiles,
        PickKind::ImportFile,
    )
    .await
}

/// Asks the user for the folder to export to, in the OS's chooser, and holds
/// it for `export_collection` (code scanning alert `paths/cwe-73` on
/// `export_collection_stoppable`). `None` when the user cancels.
#[tauri::command]
pub async fn choose_export_folder(
    session: ScopedSession,
    chooser: tauri::State<'_, Arc<dyn Chooser>>,
) -> Result<Option<ChosenPath>, CommandError> {
    let chosen = choose(
        &session.session,
        session.id,
        || session.is_current(),
        chooser.inner().clone(),
        Pick::ExportFolder,
        PickKind::ExportFolder,
    )
    .await?;
    Ok(chosen.into_iter().next())
}

#[tauri::command]
pub async fn get_export_scope(
    input: GetExportScopeInput,
    session: ScopedSession,
) -> Result<ExportScope, CommandError> {
    session.read(|conn| ops::get_export_scope(conn, &input.scope, input.filter.as_ref()))
}

#[tauri::command]
pub async fn export_collection(
    input: ExportCollectionInput,
    app: tauri::AppHandle,
    session: ScopedSession,
) -> Result<ExportResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    let format = parse_format(&input.format)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reach = app.state::<Arc<Reach>>();
        let consent = app.state::<Arc<dyn Consent>>();
        ops::export_to_chosen_folder(
            &session.session,
            session.id,
            &input.folder_token,
            &reach,
            |folder| {
                let confirmed = ops::confirm_export_folder(
                    &session.session,
                    session.id,
                    &**consent,
                    folder,
                    disk_space::is_on_network(folder),
                    &input.scope,
                    input.filter.as_ref(),
                )?;
                // Registered, so a sleep stops it and the idle clock pauses meanwhile.
                let operation = session.session.operations().begin(OperationKind::Export, None)?;
                session.read(|conn| {
                    let records = ops::records_to_write(
                        conn,
                        confirmed,
                        &input.scope,
                        input.filter.as_ref(),
                    )?;

                    let base_name = format!(
                        "hoplodex-export-{}",
                        jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S")
                    );
                    ops::export_collection_stoppable(
                        conn,
                        folder,
                        &base_name,
                        format,
                        &records,
                        &mut |processed, total| {
                            let _ = app.emit(
                                "export_collection:progress",
                                ProgressPayload { processed, total },
                            );
                        },
                        &|| operation.is_canceled(),
                        &reach,
                    )
                })
            },
        )
    })
    .await
    .map_err(|e| CommandError::new("INTERNAL_ERROR", format!("Could not export: {e}")))?
}

/// Input for `save_import_template` (015 contracts/tauri-commands.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveImportTemplateInput {
    pub format: String,
    /// The folder `choose_export_folder` holds the answer to.
    pub folder_token: String,
}

/// Saves a blank import spreadsheet in the folder picked with
/// `choose_export_folder` (015 FR-001, FR-007), taken by its token as
/// `export_collection` takes it: used up when the save succeeds, put back
/// when it fails (015 FR-009).
#[tauri::command]
pub async fn save_import_template(
    input: SaveImportTemplateInput,
    app: tauri::AppHandle,
    session: ScopedSession,
) -> Result<ImportTemplateResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    let format = parse_format(&input.format)?;
    tauri::async_runtime::spawn_blocking(move || {
        let reach = app.state::<Arc<Reach>>();
        ops::export_to_chosen_folder(
            &session.session,
            session.id,
            &input.folder_token,
            &reach,
            |folder| session.read(|conn| ops::save_import_template(conn, folder, format, &reach)),
        )
    })
    .await
    .map_err(|e| {
        CommandError::new("INTERNAL_ERROR", format!("Could not save the blank spreadsheet: {e}"))
    })?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCollectionInput {
    /// One file to three: the firearm, accessory and policy tables (006 FR-022,
    /// 016 FR-007), as the tokens `choose_import_files` returned for them.
    pub file_tokens: Vec<String>,
}

/// What `import_collection:progress` reports (008 contracts/tauri-commands.md):
/// the bytes of the files read, then the rows saved.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum ImportPhase {
    Reading,
    Importing,
}

#[derive(Debug, Clone, serde::Serialize)]
struct ImportProgressPayload {
    phase: ImportPhase,
    /// The base name of the file being read (`"reading"`); empty while rows
    /// are saved.
    file: String,
    processed: u64,
    total: u64,
}

#[tauri::command]
pub async fn import_collection(
    input: ImportCollectionInput,
    app: tauri::AppHandle,
    session: ScopedSession,
    reach: tauri::State<'_, Arc<Reach>>,
) -> Result<ImportResult, CommandError> {
    if !session.is_current() {
        return Err(CommandError::database_closed());
    }
    ops::import_chosen_files(&session.session, session.id, &input.file_tokens, |files| {
        // Registered, so a sleep stops it and the idle clock pauses meanwhile.
        let operation = session.session.operations().begin(OperationKind::Import, None)?;
        // The reading is the phase `cancel_import` may stop.
        operation.set_user_stoppable(true);
        let helper_exe = std::env::current_exe().map_err(|err| {
            log::error!("could not find the import reader's program: {err}");
            CommandError::new("INTERNAL_ERROR", "The import reader could not be started.")
        })?;
        // Phase one: the files are read in the import helper without the
        // session's lock, so a lock goes ahead at once and ends the reading
        // (008 research.md §11). Only the user's stop is `OPERATION_STOPPED`; a
        // sleep's or the session's ending is `DATABASE_CLOSED`.
        let mut last_percent = None;
        let mut last_file = String::new();
        let tables = ops::read_import_files(
            &helper_exe,
            &files,
            &operation,
            &|| session.is_current(),
            &mut |file, processed, total| {
                // At most once per percent: a big file reports far oftener. The
                // first report of each file always goes, so the dialog names it.
                let percent = (processed * 100).checked_div(total);
                if processed < total && percent == last_percent && file == last_file {
                    return;
                }
                last_percent = percent;
                if file != last_file {
                    last_file = file.to_owned();
                }
                let _ = app.emit(
                    "import_collection:progress",
                    ImportProgressPayload {
                        phase: ImportPhase::Reading,
                        file: file.to_owned(),
                        processed,
                        total,
                    },
                );
            },
            &reach,
        )?;
        operation.set_user_stoppable(false);
        // Phase two: the rows are saved under the session's lock, as before.
        ops::import_in_session(
            &session.session,
            session.id,
            tables,
            &mut |processed, total| {
                let _ = app.emit(
                    "import_collection:progress",
                    ImportProgressPayload {
                        phase: ImportPhase::Importing,
                        file: String::new(),
                        processed: processed as u64,
                        total: total as u64,
                    },
                );
            },
            &|| operation.is_canceled(),
            &|imported| operation.record_done(imported),
        )
    })
}

/// Stops the running import if it is still reading its files (008 research.md
/// §11); does nothing otherwise.
#[tauri::command]
pub async fn cancel_import(session: tauri::State<'_, Session>) -> Result<(), CommandError> {
    ops::cancel_import(session.operations());
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveImportConflictsInput {
    pub import_session_id: String,
    pub resolutions: Vec<ConflictResolution>,
    pub apply_to_remaining: Option<String>,
}

#[tauri::command]
pub async fn resolve_import_conflicts(
    input: ResolveImportConflictsInput,
    session: ScopedSession,
) -> Result<ResolveResult, CommandError> {
    ops::resolve_in_session(
        &session.session,
        session.id,
        &input.import_session_id,
        &input.resolutions,
        input.apply_to_remaining.as_deref(),
    )
}
