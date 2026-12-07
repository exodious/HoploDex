//! Exporting records to a new HoploDex database (037). The commands are thin;
//! the logic is in [`ops`], which the tests call directly. Both commands are
//! scoped to the session (008 research.md §2). The new database is made beside
//! the open one and never becomes the open one: it is created, filled through
//! 032's copy, and closed (037 FR-010, FR-012).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::CommandError;
use crate::commands::firearms::ListFirearmsInput;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::services::sandbox::Reach;
use crate::session::grants::PickKind;
use crate::session::scoped::ScopedSession;

/// What `export_to_new_database` takes (037 contracts/tauri-commands.md).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDatabaseInput {
    /// The name, which is also the file's.
    pub name: String,
    /// What `choose_export_database_folder` returned: the folder stays in Rust.
    pub folder_token: String,
    /// `all` or `filtered`, as `export_collection` takes them.
    #[serde(default = "default_scope")]
    pub scope: String,
    pub filter: Option<ListFirearmsInput>,
}

fn default_scope() -> String {
    "all".to_owned()
}

/// What the export wrote and where (037 FR-012).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDatabaseResult {
    pub path: String,
    pub name: String,
    pub firearms: u64,
    pub accessories: u64,
    pub policies: u64,
    pub storage_locations: u64,
    pub photos: u64,
    pub documents: u64,
    pub unmounted: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
struct ProgressPayload {
    processed: usize,
    total: usize,
}

pub mod ops {
    use std::cell::Cell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use rusqlite::Connection;

    use super::*;
    use crate::commands::databases::ops::{folder_error, quoted_name, reachable_new_database};
    use crate::commands::import_export::ops::export_records;
    use crate::db;
    use crate::models::database::{OperationKind, validate_create_location};
    use crate::services::backups;
    use crate::services::export_db;
    use crate::services::machine_settings::MachineSettings;
    use crate::services::passphrase::new_passphrase_problem;
    use crate::services::passphrase_dialog::{self, Asked, Field, Request, Retry, Shape, Step};
    use crate::services::secure_delete::{self, WipeControl};
    use crate::session::operations::OperationGuard;
    use crate::session::{Session, SessionId};

    /// The new file while it is being made: removed, with anything SQLite
    /// kept beside it, unless the export finished (037 FR-013).
    struct NewFile<'a> {
        operation: &'a OperationGuard<'a>,
        path: PathBuf,
        conn: Option<Connection>,
        keep: bool,
    }

    impl Drop for NewFile<'_> {
        fn drop(&mut self) {
            drop(self.conn.take());
            if self.keep {
                return;
            }
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let mut name = self.path.clone().into_os_string();
                name.push(suffix);
                let name = PathBuf::from(name);
                // Overwritten first, as a deleted database is, but only its
                // first chunk once the app is exiting; a file another program
                // holds open is unlinked instead (037 FR-013).
                let first = Cell::new(true);
                let cut_short = || !first.replace(false) && self.operation.is_app_exiting();
                let control = WipeControl { progress: None, cancel: Some(&cut_short) };
                if secure_delete::secure_delete_whole_file(&name, control).is_err()
                    && secure_delete::secure_delete_file(&name).is_err()
                {
                    let _ = fs::remove_file(&name);
                }
            }
        }
    }

    /// Exports `scope` of the open database into `<folder>/<name>.hoplodex`, a
    /// new database whose passphrase is chosen in the native dialog (037
    /// FR-002 to FR-013). The folder is the one `choose_export_database_folder`
    /// held under the token; a pick is used up by an export that finishes and
    /// put back by one that doesn't, so the dialog can try again.
    #[allow(clippy::too_many_arguments)]
    pub fn export_to_new_database(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        input: &ExportDatabaseInput,
        progress: &dyn Fn(usize, usize),
    ) -> Result<ExportDatabaseResult, CommandError> {
        let folder = session.take_pick(id, PickKind::DatabaseFolder, &input.folder_token)?;
        let result = export_into(session, id, machine, dialog, reach, &folder, input, progress);
        if result.is_err() {
            session.put_back_pick(id, PickKind::DatabaseFolder, input.folder_token.clone(), folder);
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn export_into(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        reach: &Reach,
        folder: &Path,
        input: &ExportDatabaseInput,
        progress: &dyn Fn(usize, usize),
    ) -> Result<ExportDatabaseResult, CommandError> {
        // The name and folder first, so a refusal costs no typing (037 FR-003).
        let path = validate_create_location(&folder.to_string_lossy(), &input.name)?;
        let path = reachable_new_database(&path, reach)?;
        let (records, open_len) = session.read(id, |conn| {
            let records = export_records(conn, &input.scope, input.filter.as_ref())?;
            let len =
                conn.path().and_then(|file| fs::metadata(file).ok()).map_or(0, |meta| meta.len());
            Ok((records, len))
        })?;
        if records.firearm_ids.is_empty()
            && records.accessory_ids.is_empty()
            && records.policy_ids.is_empty()
        {
            return Err(CommandError::validation(
                "There is nothing to export.",
                Default::default(),
            ));
        }
        // The copy is no bigger than the database it comes from (037 FR-014).
        crate::services::disk_space::check_room_for_copy(
            open_len,
            path.parent().unwrap_or(Path::new("")),
        )?;

        let request = Request {
            shape: Shape::Choose { current: false, acknowledgment: true },
            title: "Choose a passphrase".to_owned(),
            message: format!(
                "{} opens only with this passphrase. Choose one you will remember: nobody can \
                 reset it.",
                quoted_name(&path)
            ),
            primary: "Export".to_owned(),
            busy: "Creating\u{2026}".to_owned(),
        };
        let mut created = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            if let Some(problem) = new_passphrase_problem(&answer.passphrase) {
                return Step::Retry(Retry {
                    field: Field::Passphrase,
                    message: problem.to_owned(),
                });
            }
            // Registered before there is a file, so a lock, close or sleep
            // stops it and the idle clock pauses meanwhile (037 FR-013,
            // FR-015). Only the empty database is made while the dialog is up;
            // the copy runs once it has closed, so its progress can be seen.
            created = Some(session.operations().begin(OperationKind::Export, None).and_then(
                |operation| {
                    operation.set_stops_with_session();
                    match db::create_database(&path, &answer.passphrase, &machine.identity()) {
                        Ok(conn) => Ok((operation, conn)),
                        Err(db::DbError::Io(err))
                            if err.kind() == std::io::ErrorKind::PermissionDenied =>
                        {
                            Err(folder_error(path.parent().unwrap_or(&path), &err))
                        }
                        Err(err) => Err(CommandError::from(err).located_at(&path)),
                    }
                },
            ));
            Step::Done
        });
        let (operation, conn) = match (asked, created) {
            (Asked::Done, Some(made)) => made?,
            _ => return Err(CommandError::passphrase_canceled()),
        };
        // Declared after `operation`, so a half-made file goes before the
        // operation ends and a close waiting on it never runs ahead.
        let mut new_file =
            NewFile { operation: &operation, path: path.clone(), conn: Some(conn), keep: false };
        let target = new_file.conn.as_ref().expect("just made");
        let open_path = session.open_path().unwrap_or_default();

        let today = crate::services::review_dates::day(crate::services::review_dates::today());
        // The copy's errors are the new file's, so they pass through the read
        // as its value: the open database is not blamed for them (037 FR-010).
        let copied = session
            .read(id, |source| {
                Ok(export_db::copy(source, target, &records, &today, progress, &|| {
                    operation.is_canceled()
                }))
            })?
            .and_then(|copied| {
                finish(machine, target, &path, &open_path, &operation).map(|()| copied)
            })
            .map_err(|err| err.located_at(&path))?;
        new_file.keep = true;
        Ok(ExportDatabaseResult {
            path: path.to_string_lossy().into_owned(),
            name: crate::session::database_name(&path),
            firearms: copied.firearms,
            accessories: copied.accessories,
            policies: copied.policies,
            storage_locations: copied.storage_locations,
            photos: copied.photos,
            documents: copied.documents,
            unmounted: copied.unmounted,
        })
    }

    /// Marks the new database not open on any computer, as a close does, and
    /// lists it among the databases this computer has opened, below the open
    /// one since it was never opened, with no passphrase saved for it
    /// (037 FR-012). A stop that came by now leaves it unlisted.
    fn finish(
        machine: &MachineSettings,
        conn: &Connection,
        path: &Path,
        open_path: &Path,
        operation: &OperationGuard<'_>,
    ) -> Result<(), CommandError> {
        db::clear_open_marker(conn).map_err(CommandError::from_db)?;
        let (database_id, location): (String, String) = conn
            .query_row(
                "SELECT (SELECT database_id FROM app_state),
                        (SELECT backup_location FROM collection_settings)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(CommandError::from_db)?;
        if operation.is_canceled() {
            return Err(CommandError::operation_stopped(OperationKind::Export, None, None));
        }
        let location = machine.backup_location(&database_id, &location);
        machine.touch_recent(
            path,
            &crate::session::database_name(path),
            &database_id,
            &backups::resolve_folder(path, location),
        );
        machine.list_below(path, open_path);
        Ok(())
    }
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
