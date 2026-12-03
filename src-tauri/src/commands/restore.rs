//! Restoring individual records from a backup (031). The commands are thin;
//! the logic is in [`ops`], which the tests call directly. Every command is
//! scoped to the session (008 research.md §2): a request names its session,
//! and a late one changes nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tauri::{AppHandle, Manager, State};

use crate::app_dirs;
use crate::commands::CommandError;
use crate::services::chooser::{Chooser, ChosenPath, Pick, choose};
use crate::services::passphrase_dialog::PassphraseDialog;
use crate::session::Session;
use crate::session::grants::PickKind;
use crate::session::scoped::ScopedSession;

pub mod ops {
    /// A photo's thumbnail in the backup, from `idx_photos_summary` alone: in the row
    /// it comes after the original (0011_photo_list_indexes.sql; `query_plan_test`).
    pub const RESTORE_THUMBNAIL_SQL: &str =
        "SELECT thumbnail_bytes FROM photos INDEXED BY idx_photos_summary WHERE id = :id";

    use super::*;

    use crate::commands::backups::ops::backup_settings;
    use crate::models::database::OperationKind;
    use crate::models::restore::{
        Answers, DeletedItem, DeletedList, DeletedPolicy, Kind, Mode, RestoreComparison,
        RestoreResult, RestoreSourceInfo, RestoreTarget,
    };
    use crate::services::machine_settings::MachineSettings;
    use crate::services::passphrase::Passphrase;
    use crate::services::passphrase_dialog::{self, Asked, Field, Request, Retry, Shape, Step};
    use crate::services::restore::compare::Action;
    use crate::services::restore::source::{Candidate, Phase};
    use crate::services::restore::{apply, compare};
    use crate::services::sandbox::Need;
    use crate::session::SessionId;
    use rusqlite::{OptionalExtension, named_params};
    use std::collections::HashSet;

    /// Opens the backup at `backup_path` as a restore source of the session
    /// `id` (031 FR-002 to FR-007): a file `list_backups` listed (in the
    /// backup folder) or one the user picked in `choose_restore_backup_file`.
    /// The saved passphrase is tried first, and only if it doesn't open the
    /// backup is the native dialog asked, as many times as it takes
    /// (031 research.md §1). A lock, screen lock or sleep while it is open,
    /// asking or copying wins: nothing is kept.
    pub fn open_restore_source(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        scratch_dir: &Path,
        backup_path: &str,
    ) -> Result<RestoreSourceInfo, CommandError> {
        log::debug!("opening a restore source");
        let (open_path, database_id, folder) = session.inspect(id, |open| {
            Ok((
                open.path.clone(),
                open.database_id.clone(),
                backup_settings(machine, open)?.folder,
            ))
        })?;
        let chosen = Path::new(backup_path);
        let picked =
            if chosen.parent() == Some(folder.as_path()) {
                None
            } else {
                // Only a file the user picked, or one the listing names, is taken.
                Some(session.take_pick_at(id, PickKind::BackupFile, chosen).map_err(|_| {
                    CommandError::not_found("That backup is not one that was chosen.")
                })?)
            };
        let result = open_chosen(
            session,
            id,
            machine,
            dialog,
            scratch_dir,
            chosen,
            &open_path,
            &Opening { expected_id: Some(&database_id), saved_id: Some(&database_id) },
        );
        if result.is_err()
            && let Some(token) = picked
        {
            session.put_back_pick(id, PickKind::BackupFile, token, chosen.into());
        }
        result
    }

    /// Where a source comes from, for opening it: a backup of the open database
    /// (031 FR-002) or any other HoploDex database (032 research.md §1, §2).
    pub(crate) struct Opening<'a> {
        /// The open database's id for a backup of it, which a file of another
        /// database is refused for; `None` accepts any HoploDex database.
        pub expected_id: Option<&'a str>,
        /// The database id whose saved passphrase is tried first: the open
        /// database's for a backup, the other database's (from its recent
        /// entry) for another one, and `None` when none is saved.
        pub saved_id: Option<&'a str>,
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn open_chosen(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        scratch_dir: &Path,
        chosen: &Path,
        open_path: &Path,
        opening: &Opening,
    ) -> Result<RestoreSourceInfo, CommandError> {
        let backup: PathBuf = session.reach().check(chosen, Need::ReadFile)?;
        let candidate = Candidate::check(&backup, open_path)?;
        let file = candidate.file()?;
        if session.inspect(id, |open| Ok(open.restore_sources.holds(&file)))? {
            return Err(CommandError::validation(
                "That file is open already.",
                [("backup".to_string(), "That file is open already.".to_string())].into(),
            ));
        }
        // A lock, screen lock or sleep from here on wins (as `hold_backup_check`).
        let generation = session.lock_generation();
        let events = session.events();
        let attempt = |passphrase: &Passphrase| {
            let operation = session.operations().begin(OperationKind::OpenRestoreSource, None)?;
            // A lock that came before this was registered had nothing to stop:
            // stop here, before a key is derived or a copy made.
            if session.lock_generation() != generation {
                return Err(CommandError::passphrase_cancelled());
            }
            candidate.open(
                passphrase,
                open_path,
                opening.expected_id,
                scratch_dir,
                &|| operation.is_cancelled(),
                &mut |phase: Phase, processed, total| {
                    events.emit(
                        "restore_source:progress",
                        json!({ "phase": phase.as_str(), "processed": processed, "total": total }),
                    );
                },
            )
        };
        let opened = match opening.saved_id.and_then(|saved| machine.keyring().load(saved)) {
            Some(saved) => match attempt(&saved) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => None,
                other => Some(other),
            },
            None => None,
        };
        let source = match opened {
            Some(result) => result?,
            None => ask_and_open(session, id, dialog, &backup, opening, &attempt)?,
        };
        let mut info = RestoreSourceInfo {
            source_id: source.id(),
            origin: source.origin(),
            name: source.name().to_owned(),
            made_at: source.made_at().map(str::to_owned),
            size_bytes: source.size_bytes(),
            upgraded: source.upgraded(),
            closed_source_ids: Vec::new(),
        };
        let (_, evicted) = session.inspect_mut(id, |open| {
            if session.lock_generation() != generation {
                return Err(CommandError::passphrase_cancelled());
            }
            Ok(open.restore_sources.install(source))
        })?;
        // The one used least recently was closed to make room: the page is
        // told which, and its copy is deleted off this thread (031 FR-006).
        if let Some(evicted) = evicted {
            info.closed_source_ids.push(evicted.id());
            session.drop_in_background(evicted);
        }
        Ok(info)
    }

    /// Asks in the native dialog until a passphrase opens the backup or the
    /// user cancels.
    fn ask_and_open(
        session: &Session,
        id: SessionId,
        dialog: &dyn PassphraseDialog,
        backup: &Path,
        opening: &Opening,
        attempt: &dyn Fn(
            &Passphrase,
        ) -> Result<crate::services::restore::RestoreSource, CommandError>,
    ) -> Result<crate::services::restore::RestoreSource, CommandError> {
        let other = opening.expected_id.is_none();
        // A name from the file system, cleaned and cut as every name the dialog shows is.
        let name = crate::services::consent::display_name(
            &backup.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default(),
        );
        let made = backup
            .file_name()
            .and_then(|name| crate::services::backups::made_at_of(&name.to_string_lossy()))
            .map(|made| made.strftime("%B %-d, %Y at %-I:%M:%S %p").to_string());
        let message = match &made {
            _ if other => format!("Enter the passphrase of \u{201c}{name}\u{201d}."),
            Some(made) => {
                format!(
                    "Enter the passphrase the database had on {made}, when this backup was made."
                )
            }
            None => "Enter the passphrase the database had when this backup was made.".to_owned(),
        };
        let request = Request {
            shape: Shape::Enter,
            title: if other { "Open another database" } else { "Open a backup" }.to_owned(),
            message,
            primary: "Continue".to_owned(),
            busy: if other {
                "Checking the database\u{2026}"
            } else {
                "Checking the backup\u{2026}"
            }
            .to_owned(),
        };
        let mut outcome = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            match attempt(&answer.passphrase) {
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => Step::Retry(Retry {
                    field: Field::Passphrase,
                    message: match &made {
                        _ if other => {
                            format!("That passphrase didn't open \u{201c}{name}\u{201d}.")
                        }
                        Some(made) => {
                            format!("That passphrase didn't open the backup from {made}.")
                        }
                        None => "That passphrase didn't open this backup.".to_owned(),
                    },
                }),
                result => {
                    outcome = Some(result);
                    Step::Done
                }
            }
        });
        match (asked, outcome) {
            (Asked::Done, Some(result)) => result,
            _ => Err(CommandError::passphrase_cancelled()),
        }
    }

    /// Runs `look` on the open database's connection and the source's, for a
    /// read: refused while pending changes wait, as every collection read is.
    pub(crate) fn reading<T>(
        session: &Session,
        id: SessionId,
        source_id: u64,
        look: impl FnOnce(&rusqlite::Connection, &rusqlite::Connection) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        session.inspect(id, |open| {
            if open.pending == crate::models::database::PendingState::Unresolved {
                return Err(CommandError::pending_changes_unresolved());
            }
            look(&open.conn, open.restore_sources.get(source_id)?.conn())
        })
    }

    fn today() -> String {
        crate::services::review_dates::day(crate::services::review_dates::today())
    }

    /// What the backup holds that the database lacks (031 FR-009): two passes
    /// over the `uid`s, since the two files are separate connections.
    pub fn list_restore_deleted(
        session: &Session,
        id: SessionId,
        source_id: u64,
    ) -> Result<DeletedList, CommandError> {
        reading(session, id, source_id, |conn, source| {
            let missing = |kind: Kind| -> Result<Vec<(i64, String)>, CommandError> {
                let table = compare::table(kind);
                let now: HashSet<String> = conn
                    .prepare(&format!("SELECT uid FROM {table}"))
                    .and_then(|mut stmt| stmt.query_map([], |row| row.get(0))?.collect())
                    .map_err(CommandError::from_db)?;
                let rows: Vec<(i64, String)> = source
                    .prepare(&format!("SELECT id, uid FROM {table} ORDER BY id"))
                    .and_then(|mut stmt| {
                        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
                    })
                    .map_err(CommandError::from_db)?;
                Ok(rows.into_iter().filter(|(_, uid)| !now.contains(uid)).collect())
            };
            let count = |table: &str, column: &str, id: i64| -> u64 {
                source
                    .query_row(
                        &format!("SELECT count(*) FROM {table} WHERE {column} = :id"),
                        named_params! { ":id": id },
                        |row| row.get::<_, i64>(0),
                    )
                    .unwrap_or(0) as u64
            };
            let items = |kind: Kind| -> Result<Vec<DeletedItem>, CommandError> {
                let column = if kind == Kind::Accessory { "accessory_id" } else { "firearm_id" };
                missing(kind)?
                    .into_iter()
                    .map(|(backup_id, _)| {
                        let map = compare::record_map(source, kind, backup_id)?;
                        Ok(DeletedItem {
                            backup_id,
                            label: compare::describe(&map, kind),
                            photo_count: count("photos", column, backup_id),
                            document_count: count("document_attachments", column, backup_id),
                        })
                    })
                    .collect()
            };
            let policies = missing(Kind::Policy)?
                .into_iter()
                .map(|(backup_id, _)| {
                    let map = compare::record_map(source, Kind::Policy, backup_id)?;
                    let text = |key: &str| {
                        map.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
                    };
                    Ok(DeletedPolicy {
                        backup_id,
                        label: compare::describe(&map, Kind::Policy),
                        start_date: text("effectiveStartDate"),
                        end_date: text("effectiveEndDate"),
                    })
                })
                .collect::<Result<Vec<_>, CommandError>>()?;
            Ok(DeletedList {
                firearms: items(Kind::Firearm)?,
                accessories: items(Kind::Accessory)?,
                policies,
            })
        })
    }

    /// Compares one record or policy with the backup (031 FR-008 to FR-013).
    pub fn compare_restore(
        session: &Session,
        id: SessionId,
        source_id: u64,
        target: &RestoreTarget,
    ) -> Result<RestoreComparison, CommandError> {
        reading(session, id, source_id, |conn, source| {
            Ok(compare::compare(conn, source, target, &today())?.public)
        })
    }

    /// One photo's thumbnail from the backup.
    pub fn get_restore_thumbnail(
        session: &Session,
        id: SessionId,
        source_id: u64,
        photo: i64,
    ) -> Result<Vec<u8>, CommandError> {
        reading(session, id, source_id, |_, source| {
            source
                .query_row(RESTORE_THUMBNAIL_SQL, named_params! { ":id": photo }, |row| row.get(0))
                .optional()
                .map_err(CommandError::from_db)?
                .ok_or_else(|| CommandError::not_found("That photo is not in the backup."))
        })
    }

    /// Restores what the user chose (031 FR-014 to FR-016, FR-021): the
    /// comparison is made again here, so only keys it lists are taken, and
    /// everything is saved or nothing is. A restore that replaces a value
    /// needs `confirmed`.
    pub fn apply_restore(
        session: &Session,
        id: SessionId,
        source_id: u64,
        target: &RestoreTarget,
        chosen: &[String],
        answers: &Answers,
        confirmed: bool,
    ) -> Result<RestoreResult, CommandError> {
        let operation = session.operations().begin(OperationKind::RestoreRecords, None)?;
        let chosen: HashSet<String> = chosen.iter().cloned().collect();
        session.write_open(id, |open| {
            let source = open.restore_sources.get(source_id)?.conn();
            let plan = compare::compare(&open.conn, source, target, &today())?;
            // What is replaced: a changed record's values, and, in either mode,
            // a record taken off another policy or another host (031 FR-015).
            let replaces = plan.actions.iter().any(|(key, action)| {
                chosen.contains(key)
                    && match action {
                        Action::Group(_) | Action::Coverage | Action::MainPhoto(_) => true,
                        Action::Mount(_) => plan.public.mode == Mode::Changed,
                        Action::PolicyRecord(..) | Action::MountedItem(..) => plan
                            .public
                            .differences
                            .iter()
                            .any(|d| &d.key == key && !d.chosen_at_first),
                        _ => false,
                    }
            });
            if replaces && !confirmed {
                return Err(CommandError::confirmation_required(
                    "Confirm replacing what is on the record with what the backup holds.",
                ));
            }
            apply::apply(&open.conn, source, &plan, &chosen, answers, &|| operation.is_cancelled())
        })
    }

    /// Closes every source of the session `id`, deleting any temporary copy.
    /// Idempotent: nothing open is not an error.
    pub fn close_restore_sources(session: &Session, id: SessionId) -> Result<(), CommandError> {
        let taken = session.inspect_mut(id, |open| Ok(open.restore_sources.take_all()))?;
        drop(taken);
        Ok(())
    }
}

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
