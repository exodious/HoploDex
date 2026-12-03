//! Importing records from another HoploDex database (032). The commands are
//! thin; the logic is in [`ops`], which the tests call directly. Every command
//! is scoped to the session (008 research.md §2): a request names its session,
//! and a late one changes nothing. The other database is a 031 restore source,
//! read-only, so nothing here ever writes it (032 FR-015).

use std::path::Path;
use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::app_dirs;
use crate::commands::CommandError;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::session::Session;
use crate::session::grants::PickKind;
use crate::session::scoped::ScopedSession;

pub mod ops {
    use super::*;

    use crate::commands::restore::ops::{Opening, open_chosen, reading};
    use crate::models::database::OperationKind;
    use crate::models::import_database::{
        ImportAnswers, ImportCheck, ImportChoice, ImportList, ImportResult,
    };
    use crate::models::restore::Kind;
    use crate::models::restore::RestoreSourceInfo;
    use crate::services::import_db;
    use crate::services::import_db::apply::{self as import_apply, RunMode};
    use crate::services::machine_settings::MachineSettings;
    use crate::session::SessionId;

    /// Opens the database at `database_path` as a source of the session `id`
    /// (032 FR-001 to FR-005): a path in this computer's recent list or one
    /// `choose_import_database_file` picked, which is taken once and put back if
    /// the open fails. The other database's own saved passphrase is tried first,
    /// found through its recent entry, and only if that does not open it is the
    /// native dialog asked (032 research.md §2, §3).
    pub fn open_import_source(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        scratch_dir: &Path,
        database_path: &str,
    ) -> Result<RestoreSourceInfo, CommandError> {
        log::debug!("opening an import source");
        let open_path = session.inspect(id, |open| Ok(open.path.clone()))?;
        let chosen = Path::new(database_path);
        let listed = machine.recent_entry(chosen);
        let picked = if listed.is_some() {
            None
        } else {
            // Only a file the user picked, or one the recent list names, is taken.
            Some(session.take_pick_at(id, PickKind::ImportDatabase, chosen).map_err(|_| {
                CommandError::not_found("That database is not one that was listed or chosen.")
            })?)
        };
        // The saved passphrase is only tried for a file the recent list says one
        // was saved for, under that file's own database id, and not for an entry
        // re-located since it last opened, as `open_database` does.
        let saved_id = listed
            .as_ref()
            .filter(|e| e.passphrase_saved && !e.located)
            .and_then(|e| e.database_id.clone());
        let result = open_chosen(
            session,
            id,
            machine,
            dialog,
            scratch_dir,
            chosen,
            &open_path,
            &Opening { expected_id: None, saved_id: saved_id.as_deref() },
        );
        if result.is_err()
            && let Some(token) = picked
        {
            session.put_back_pick(id, PickKind::ImportDatabase, token, chosen.into());
        }
        result
    }

    /// Plans the import without saving anything: the policy questions, what
    /// replacing would change, what arrives unmounted, what is refused and the
    /// notes (032 FR-014; 032 contracts/tauri-commands.md).
    pub fn check_import(
        session: &Session,
        id: SessionId,
        source_id: u64,
        choices: &[ImportChoice],
        answers: &ImportAnswers,
    ) -> Result<ImportCheck, CommandError> {
        session.trial_open(id, |open| {
            let source = open.restore_sources.get(source_id)?.conn();
            let today = crate::services::review_dates::day(crate::services::review_dates::today());
            let ran = import_apply::run(
                &open.conn,
                source,
                choices,
                answers,
                RunMode::Check,
                &today,
                &|| false,
            )?;
            Ok(ran.check)
        })
    }

    /// Copies what the user chose, all or nothing, as the operation
    /// `ImportRecords` (032 FR-008 to FR-014): the check is made again here, so
    /// an unanswered policy question or a refusal saves nothing, and replacing
    /// needs `confirmed`. Never writes the source.
    pub fn apply_import(
        session: &Session,
        id: SessionId,
        source_id: u64,
        choices: &[ImportChoice],
        answers: &ImportAnswers,
        confirmed: bool,
    ) -> Result<ImportResult, CommandError> {
        let operation = session.operations().begin(OperationKind::ImportRecords, None)?;
        session.write_open(id, |open| {
            let source = open.restore_sources.get(source_id)?.conn();
            let today = crate::services::review_dates::day(crate::services::review_dates::today());
            let ran = import_apply::run(
                &open.conn,
                source,
                choices,
                answers,
                RunMode::Apply { confirmed },
                &today,
                &|| operation.is_cancelled(),
            )?;
            Ok(ran.result)
        })
    }

    /// Lists and searches the source (032 FR-006, FR-009): the first `limit`
    /// rows of `kind` matching `query`, counts per kind, and the total matched.
    /// Reads only; refused while pending changes wait, as every collection read is.
    pub fn list_import_records(
        session: &Session,
        id: SessionId,
        source_id: u64,
        query: &str,
        kind: Kind,
        hide_here: bool,
        limit: usize,
    ) -> Result<ImportList, CommandError> {
        reading(session, id, source_id, |conn, source| {
            let today = crate::services::review_dates::day(crate::services::review_dates::today());
            import_db::list(conn, source, query, kind, hide_here, limit, &today)
        })
    }
}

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
