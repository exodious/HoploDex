//! Listing, restoring and deleting a database's backups, and changing its
//! passphrase (003 contracts/tauri-commands.md "long-running operations";
//! 003 FR-015, FR-016, FR-028, FR-029; 003 research.md §3, §4, §8). The
//! commands are thin; the logic is in [`ops`], which the tests call
//! directly. Each passphrase becomes a [`Passphrase`] at once and is wiped
//! when the command returns (003 FR-007).

pub mod ops {
    use std::collections::HashMap;
    use std::fs::{self, File};
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::MutexGuard;

    use rusqlite::{Connection, OpenFlags};
    use serde_json::json;

    use crate::commands::CommandError;
    use crate::commands::databases::ops as databases_ops;
    use crate::commands::databases::ops::{is_saved, refresh_saved, status};
    use crate::db::{self, OpenError, cipher, raw_file::RawFile};
    use crate::models::database::{
        BackupCheck, BackupList, BackupsDeleted, CheckedBackup, CloseReason, DatabaseStatus,
        OperationKind, PassphraseChanged, PendingState, RestorePhase, UnavailableReason,
        UpgradedNote,
    };
    use crate::services::backups::{self, BackupFailure, BackupJob, BackupKind, CopyError};
    use crate::services::disk_space;
    use crate::services::file_swap;
    use crate::services::link;
    use crate::services::machine_settings::{self, MachineSettings};
    use crate::services::passphrase::{Passphrase, new_passphrase_problem};
    use crate::services::passphrase_dialog::{
        self, Asked, Field, PassphraseDialog, Request, Retry, Shape, Step,
    };
    use crate::services::rebuild::{self, remove_copy};
    use crate::services::sandbox::{Need, Reach};
    use crate::services::scratch;
    use crate::services::secure_delete::{self, WipeControl, Wiped};
    use crate::session::fingerprint::FingerprintCheck;
    use crate::session::lifecycle;
    use crate::session::operations::OperationGuard;
    use crate::session::scoped::Target;
    use crate::session::{
        HeldTarget, OpenDatabase, Session, SessionEvents, SessionId, database_name,
    };

    /// Where a database's backups are and what is there (003 FR-028): the open
    /// database's, or, for one that doesn't open, the folder and id this
    /// computer cached when it last opened it (003 research.md §8). A folder
    /// out of reach is `available: false` with the reason, not an error, and
    /// is not looked into (011 FR-004).
    pub fn list_backups(
        session: &Session,
        machine: &MachineSettings,
        target: Target<'_>,
    ) -> Result<BackupList, CommandError> {
        let (folder, database_id) = match target {
            Target::Open(id) => session.inspect(id, |open| {
                Ok((backup_settings(machine, open)?.folder, open.database_id.clone()))
            })?,
            Target::At(path) => cached_backups_of(machine, Path::new(path))?,
        };
        if session.reach().check(&folder, Need::BackupFolder).is_err() {
            return Ok(BackupList {
                available: false,
                unavailable_reason: Some(UnavailableReason::OutOfReach),
                folder: folder.to_string_lossy().into_owned(),
                backups: Vec::new(),
            });
        }
        let backups = backups::list(&folder, &database_id).unwrap_or_else(|err| {
            log::warn!("could not list the backups in {}: {err}", crate::logging::place(&folder));
            Vec::new()
        });
        Ok(BackupList {
            available: folder.is_dir(),
            unavailable_reason: None,
            folder: folder.to_string_lossy().into_owned(),
            backups,
        })
    }

    /// A database's backup settings as a backup needs them here.
    pub(crate) struct BackupSettings {
        pub(crate) folder: PathBuf,
        /// The default folder, made when missing.
        is_default: bool,
        keep: usize,
    }

    pub(crate) fn backup_settings(
        machine: &MachineSettings,
        open: &OpenDatabase,
    ) -> Result<BackupSettings, CommandError> {
        let (location, keep): (String, i64) = open
            .conn
            .query_row(
                "SELECT backup_location, backup_keep_count FROM collection_settings",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(CommandError::from_db)?;
        let location = machine.backup_location(&open.database_id, &location);
        Ok(BackupSettings {
            folder: backups::resolve_folder(&open.path, location),
            is_default: location == "default",
            keep: usize::try_from(keep).unwrap_or(1),
        })
    }

    fn cached_backups_of(
        machine: &MachineSettings,
        path: &Path,
    ) -> Result<(PathBuf, String), CommandError> {
        machine
            .recent()
            .into_iter()
            .find(|entry| entry.path == path)
            .and_then(|entry| Some((entry.backup_folder?, entry.database_id?)))
            .ok_or_else(|| {
                CommandError::not_found("HoploDex doesn't know where this database's backups are.")
            })
    }

    /// Reports a restore's progress (003 contracts/tauri-commands.md).
    fn progress(events: &dyn SessionEvents, phase: RestorePhase, processed: u64, total: u64) {
        events.emit(
            "restore:progress",
            json!({ "phase": phase, "processed": processed, "total": total }),
        );
    }

    fn stopped() -> CommandError {
        CommandError::operation_stopped(OperationKind::Restore, None, None)
    }

    /// Holds the session for an operation that replaces the open database's
    /// file, once that file is known to still be this session's (003 research.md
    /// §6), as before any write. A file another computer has taken over is
    /// closed as a take-over.
    fn hold_still_ours(
        session: &Session,
        id: SessionId,
    ) -> Result<MutexGuard<'_, Option<OpenDatabase>>, CommandError> {
        let mut slot = session.hold(id)?;
        let open = slot.as_mut().ok_or_else(CommandError::database_closed)?;
        if open.storage_lost {
            return Err(CommandError::database_unavailable(&open.path));
        }
        match open.fingerprint.check(&open.path) {
            FingerprintCheck::Same => Ok(slot),
            FingerprintCheck::Replaced => {
                let open = slot.take().expect("checked above");
                drop(slot);
                lifecycle::close_taken_over(session, open);
                Err(CommandError::database_taken_over())
            }
            FingerprintCheck::Unreachable => {
                open.storage_lost = true;
                Err(CommandError::database_unavailable(&open.path))
            }
        }
    }

    /// Replaces a database with one of its backups (003 FR-028, research.md §8),
    /// opened with that backup's passphrase afterwards. With `database_path`
    /// it restores a database that doesn't open, with nothing open; without
    /// it, the open database, which must be the session the request named.
    ///
    /// A backup in an older layout is refused with `UPGRADE_NEEDED` before
    /// anything is copied, unless `upgrade` says the user was told (009
    /// FR-019): then the restored copy is upgraded before it replaces anything.
    ///
    /// Inside a Flatpak the backup file must be within reach, and, with nothing
    /// open, so must the `databasePath` (whose reach may have changed since it
    /// was last open): both are checked before anything is let go of, copied or
    /// made, the backup file first (011 FR-004, 011 US1-8). The open database
    /// acts on its own path, which `open_database` already found within reach.
    pub fn restore_backup(
        session: &Session,
        machine: &MachineSettings,
        backup_path: &str,
        backup_passphrase: &Passphrase,
        target: Target<'_>,
        upgrade: bool,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        log::debug!("restoring a backup");
        let backup = reach.check(Path::new(backup_path), Need::ReadFile)?;
        let backup = backup.as_path();
        let damaged = match target {
            Target::At(path) => Some(reach.check(Path::new(path), Need::DatabaseFolder)?),
            Target::Open(_) => None,
        };
        // Whatever waits for an upgrade is let go of first (009 research.md §4).
        session.drop_awaiting_upgrade();
        match (target, damaged) {
            (Target::Open(id), _) => {
                restore_open(session, id, machine, backup, backup_passphrase, upgrade, reach)
            }
            (Target::At(path), damaged) => restore_damaged(
                session,
                machine,
                backup,
                backup_passphrase,
                &damaged.unwrap_or_else(|| PathBuf::from(path)),
                upgrade,
            ),
        }
    }

    /// What restoring `backup` would do (009 FR-019), before anything is
    /// copied: opens it read-only and reports the version it would be upgraded
    /// for, if it is in an older layout. Refuses as `restore_backup` does
    /// before it copies: `NOT_FOUND`, `PASSPHRASE_INCORRECT`, `DATABASE_DAMAGED`,
    /// `DATABASE_NEWER_VERSION`, and, for a damaged database at `path`, the
    /// refusals that authorize it (#62). Without a path it names the open
    /// session.
    pub fn check_backup(
        session: &Session,
        machine: &MachineSettings,
        backup_path: &str,
        passphrase: &Passphrase,
        target: Target<'_>,
    ) -> Result<BackupCheck, CommandError> {
        let checking = checking_backup(session, machine, backup_path, target)?;
        let inspected = checking.inspect(session, passphrase)?;
        Ok(BackupCheck { upgrade_to: inspected.upgrade_to })
    }

    /// A backup [`check_backup`] has let through the refusals that need no
    /// passphrase, and what its passphrase must then show.
    struct CheckingBackup {
        /// The backup, within reach.
        backup: PathBuf,
        /// The database it would replace.
        database_path: PathBuf,
        /// The id the backup must carry to be the database's own.
        expected_id: String,
    }

    impl CheckingBackup {
        /// Opens the backup with `passphrase`, refusing one that isn't the
        /// database's own.
        fn inspect(
            &self,
            session: &Session,
            passphrase: &Passphrase,
        ) -> Result<InspectedBackup, CommandError> {
            let inspected = inspect_backup(&self.backup, passphrase, &self.database_path)?;
            if inspected.database_id != self.expected_id {
                return Err(not_its_backup());
            }
            refuse_replacing_linked(session, &self.database_path, passphrase)?;
            Ok(inspected)
        }
    }

    /// `check_backup`'s refusals before a passphrase: the backup within reach,
    /// a damaged database's restore authorized and its file replaceable, and
    /// the backup still there.
    fn checking_backup(
        session: &Session,
        machine: &MachineSettings,
        backup_path: &str,
        target: Target<'_>,
    ) -> Result<CheckingBackup, CommandError> {
        // A backup is taken only from the folder Rust keeps for the database's
        // backups, where the dialog lists them from, and any other path is
        // refused before anything looks at it.
        let folder = match target {
            Target::Open(id) => {
                session.inspect(id, |open| Ok(backup_settings(machine, open)?.folder))?
            }
            Target::At(path) => cached_backups_of(machine, Path::new(path))?.0,
        };
        if Path::new(backup_path).parent() != Some(folder.as_path()) {
            return Err(not_its_backup());
        }
        let backup = session.reach().check(Path::new(backup_path), Need::ReadFile)?;
        let (database_path, expected_id) = match target {
            // Only the open database's own backups replace it (code scanning alert
            // ipc-commands/cwe-639/src-tauri/src/commands/backups.rs#ops.restore_open).
            Target::Open(id) => session.inspect(id, |open| {
                refuse_if_linked(&open.conn)?;
                Ok((open.path.clone(), open.database_id.clone()))
            })?,
            Target::At(path) => {
                let path = Path::new(path);
                let expected = authorize_damaged_restore(machine, &backup, path)?;
                replaceable_target(path)?;
                (path.to_owned(), expected)
            }
        };
        backup_len(&backup)?;
        Ok(CheckingBackup { backup, database_path, expected_id })
    }

    /// The backup's length, which must be a file that is there.
    fn backup_len(backup: &Path) -> Result<u64, CommandError> {
        match fs::metadata(backup) {
            Ok(meta) if meta.is_file() => Ok(meta.len()),
            _ => Err(CommandError::not_found("That backup is no longer there.")),
        }
    }

    /// Keys a read-only connection and reads from it once.
    fn open_read_only(path: &Path, passphrase: &Passphrase) -> rusqlite::Result<Connection> {
        let conn = db::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        cipher::key(&conn, "main", passphrase)?;
        cipher::apply_cipher_settings(&conn, "main")?;
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0))?;
        Ok(conn)
    }

    /// Neither a linked collection nor a backup of one is restored whole (041
    /// FR-041).
    fn linked_refusal() -> CommandError {
        CommandError::new(
            "LINK_RESTORE_REFUSED",
            "A linked collection can't be replaced by a backup. Restore records from the backup \
             instead, or open it on its own as a separate, unlinked collection.",
        )
    }

    fn refuse_if_linked(conn: &Connection) -> Result<(), CommandError> {
        if link::is_linked(conn).map_err(CommandError::from_db)? {
            return Err(linked_refusal());
        }
        Ok(())
    }

    /// [`refuse_if_linked`] for the database at `path`: read through the
    /// session when it has that one open, else with the backup's passphrase.
    /// One that can't be read leaves the backup to decide.
    fn refuse_replacing_linked(
        session: &Session,
        path: &Path,
        passphrase: &Passphrase,
    ) -> Result<(), CommandError> {
        let open = session.inspect(session.current_id(), |open| {
            Ok((open.path == path).then(|| refuse_if_linked(&open.conn)))
        });
        if let Ok(Some(checked)) = open {
            return checked;
        }
        match open_read_only(path, passphrase).and_then(|conn| link::is_linked(&conn)) {
            Ok(true) => Err(linked_refusal()),
            _ => Ok(()),
        }
    }

    /// What a read-only look at a backup found.
    struct InspectedBackup {
        /// The database id stored inside the backup, which is what says
        /// whose backup it is (the file's name is only a convenience).
        database_id: String,
        /// The version it is upgraded for when restored: `Some` when steps
        /// are due on it (009 FR-019).
        upgrade_to: Option<String>,
    }

    /// Opens the backup read-only before anything is copied, so a wrong
    /// passphrase, a damaged file and a newer layout are refused at once. The
    /// steps due are those of the build for the database it would replace, at
    /// `database_path` (009 research.md §9).
    fn inspect_backup(
        backup: &Path,
        passphrase: &Passphrase,
        database_path: &Path,
    ) -> Result<InspectedBackup, CommandError> {
        let checked = (|| {
            let conn = open_read_only(backup, passphrase).map_err(OpenError::classify)?;
            db::check_schema(&conn, database_path)?;
            let database_id = db::read_database_id(&conn)?;
            let linked = link::is_linked(&conn).map_err(OpenError::classify)?;
            let due = db::upgrade::steps_due(&conn, database_path).map_err(OpenError::classify)?;
            Ok((database_id, !due.is_empty(), linked))
        })();
        match checked {
            Ok((_, _, true)) => Err(linked_refusal()),
            Ok((database_id, due, false)) => Ok(InspectedBackup {
                database_id,
                upgrade_to: due.then(|| crate::APP_VERSION.to_owned()),
            }),
            Err(OpenError::Damaged) => Err(CommandError::database_damaged(false)),
            Err(other) => Err(other.into()),
        }
    }

    /// A restored copy, ready to replace the database.
    struct RestoredCopy {
        /// When the backup was made, from its stamp.
        made_at: Option<String>,
        /// Steps were due on the copy and it was upgraded.
        upgraded: bool,
    }

    /// Copies the backup to `.<file>.new` beside the database, opens it with
    /// its passphrase, proves it sound and stamps it as the restored
    /// database: nothing waiting to be backed up (its content is a backup),
    /// no backup stamp, no open marker, and its identity kept. When `upgrade`
    /// is set and the copy is in an older layout, it is then upgraded, here
    /// and not in the database it will replace (009 research.md §9). The copy
    /// is created exclusively: whatever is already at that name is not ours
    /// and stays, and the restore fails (#63). On any later failure the copy,
    /// which is ours, is removed, and after a stop without making the lock
    /// wait for that (003 FR-037).
    fn prepare_restored_copy(
        session: &Session,
        operation: &OperationGuard,
        backup: &Path,
        target: &Path,
        new: &Path,
        passphrase: &Passphrase,
        upgrade: Option<RestoreUpgrade>,
    ) -> Result<RestoredCopy, CommandError> {
        let out = scratch::create(new).map_err(|err| io_failure(new, &err))?;
        let prepared =
            copy_check_and_stamp(session, operation, backup, out, new, passphrase, upgrade);
        if prepared.is_err() {
            if operation.is_canceled() {
                delete_after_stop(session, target);
                return Err(stopped());
            }
            remove_copy(new);
        }
        prepared
    }

    /// Where a restore that may upgrade its copy stands (009 FR-019).
    #[derive(Clone, Copy)]
    struct RestoreUpgrade<'a> {
        /// Where the backup restored from is, for `UPGRADE_FAILED`.
        backup: &'a Path,
        at_backup_location: bool,
    }

    fn copy_check_and_stamp(
        session: &Session,
        operation: &OperationGuard,
        backup: &Path,
        out: File,
        new: &Path,
        passphrase: &Passphrase,
        upgrade: Option<RestoreUpgrade>,
    ) -> Result<RestoredCopy, CommandError> {
        let events = session.events();
        let source = File::open(backup).map_err(|err| io_failure(backup, &err))?;
        let copied =
            backups::copy_chunked(&source, out, &|| operation.is_canceled(), &mut |done, total| {
                progress(events, RestorePhase::Copying, done, total)
            });
        match copied {
            Ok(()) => {}
            Err(CopyError::Stopped) => return Err(stopped()),
            Err(CopyError::Io(err)) => return Err(io_failure(new, &err)),
        }

        progress(events, RestorePhase::Checking, 0, 0);
        let mut conn =
            db::check_new_copy(new, passphrase, &|| operation.is_canceled()).map_err(|err| {
                match err {
                    OpenError::Damaged => CommandError::database_damaged(false),
                    other => other.into(),
                }
            })?;
        let made_at: Option<String> = conn
            .query_row("SELECT backup_made_at FROM app_state", [], |row| row.get(0))
            .map_err(CommandError::from_db)?;
        conn.execute_batch(
            "BEGIN;
             UPDATE app_state
             SET changes_waiting = 0, backup_made_at = NULL, backup_of_name = NULL,
                 backup_before_upgrade_to = NULL,
                 open_machine_id = NULL, open_machine_name = NULL, open_since = NULL;
             DELETE FROM pending_changes;
             COMMIT;",
        )
        .map_err(CommandError::from_db)?;
        let mut upgraded = false;
        if let Some(upgrade) = upgrade
            && !db::upgrade::steps_due(&conn, new).map_err(CommandError::from_db)?.is_empty()
        {
            // An older database is first switched to incremental reclaim (#417).
            let upgrade_failed = |err: db::upgrade::UpgradeError| {
                CommandError::upgrade_error(err, upgrade.backup, upgrade.at_backup_location, new)
            };
            if operation.is_canceled() {
                return Err(stopped());
            }
            // A lock interrupts both, but for what SQLite can't (003 FR-037).
            let (upgrading, done) = db::stoppable(conn, &|| operation.is_canceled(), |conn| {
                rebuild::switch_in_place(conn, new, &mut |done, total| {
                    progress(events, RestorePhase::Rewriting, done, total)
                })?;
                progress(events, RestorePhase::Upgrading, 0, 0);
                db::upgrade::upgrade(conn, &db::upgrade::build_steps(new), None, &mut |_, _| {})
            });
            conn = upgrading;
            if operation.is_canceled() {
                return Err(stopped());
            }
            done.map_err(upgrade_failed)?;
            upgraded = true;
        }
        drop(conn);
        if operation.is_canceled() {
            return Err(stopped());
        }
        Ok(RestoredCopy { made_at, upgraded })
    }

    fn io_failure(path: &Path, err: &io::Error) -> CommandError {
        log::error!("restore: {}: {err}", crate::logging::place(path));
        CommandError::from_io(err, || {
            CommandError::new("INTERNAL_ERROR", "The backup couldn't be copied.")
        })
    }

    fn restore_open(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        backup: &Path,
        passphrase: &Passphrase,
        upgrade: bool,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        // Before any key is derived: a lock from here on locks what the
        // restore reopens (code scanning alert
        // plaintext-lifetime/cwe-367/src-tauri/src/commands/backups.rs#ops.restore_open).
        let locks = session.lock_generation();
        let operation = session.operations().begin(OperationKind::Restore, None)?;
        // A lock, a sleep or a quit stops it, until the file is about to be
        // replaced (003 FR-037).
        operation.set_stops_with_session();
        let events = session.events();
        let mut slot = hold_still_ours(session, id)?;
        let open = slot.as_mut().expect("held open");
        refuse_if_linked(&open.conn)?;
        let settings = backup_settings(machine, open)?;
        let path = open.path.clone();
        // Where the file is replaced, which a link may put elsewhere.
        let target = file_swap::target_of(&path);
        let database_folder = target.parent().unwrap_or(Path::new("")).to_owned();

        // 1. Before anything is written: the backup location, and room for
        // the restored copy and the "before restoring" backup.
        backups::check_location(&settings.folder, settings.is_default, Need::BackupFolder, reach)
            .map_err(|problem| {
            CommandError::backup_location_unavailable(&settings.folder, problem.as_reason())
        })?;
        let restored_len = backup_len(backup)?;
        let current_len = RawFile::of(&open.conn)
            .and_then(|file| file.size())
            .map_err(|err| io_failure(&path, &err))?;
        disk_space::check_room(&[
            (&database_folder, restored_len),
            (&settings.folder, current_len),
        ])?;
        // The bar shows at once (003 SC-005); checking the passphrase derives a
        // key, which takes longer than the 100 ms feedback budget.
        progress(events, RestorePhase::Copying, 0, restored_len);
        let inspected = inspect_backup(backup, passphrase, &path)?;
        // Again here, since the page names the backup: only the open
        // database's own replaces it, as `check_backup` said.
        if inspected.database_id != open.database_id {
            return Err(not_its_backup());
        }
        // Before anything is copied: the user was not told it is upgraded.
        let upgrade_to = inspected.upgrade_to.as_deref();
        if let Some(version) = upgrade_to.filter(|_| !upgrade) {
            return Err(CommandError::upgrade_needed_to_restore(version));
        }
        let at_backup_location =
            backups::same_path(backup.parent().unwrap_or(backup), &settings.folder);

        // 2. The restored copy, known good (and, if it needs it, upgraded)
        // before the current database is touched.
        let new = file_swap::new_path(&target);
        let restored = prepare_restored_copy(
            session,
            &operation,
            backup,
            &target,
            &new,
            passphrase,
            upgrade.then_some(RestoreUpgrade { backup, at_backup_location }),
        )?;

        // 3. The "before restoring" backup, whatever the once-a-day limit
        // and even with automatic backups off: it makes the restore
        // undoable (003 FR-028). Without it there is no restore.
        progress(events, RestorePhase::SavingCurrent, 0, current_len);
        let (saved, overwrite) = backups::make_backup_leaving_stopped(
            machine,
            BackupJob {
                conn: &open.conn,
                database_path: &path,
                name: &open.name,
                database_id: &open.database_id,
                folder: &settings.folder,
                reach,
                need: Need::BackupFolder,
                make_folder: settings.is_default,
                now: session.clock().now(),
                kind: BackupKind::Regular,
                cancel: &|| operation.is_canceled(),
                progress: &mut |done, total| {
                    progress(events, RestorePhase::SavingCurrent, done, total)
                },
            },
        );
        match saved {
            Ok(_) => {}
            Err(BackupFailure::Stopped) => {
                delete_after_stop(session, &target);
                if let Some(overwrite) = overwrite {
                    session.spawn_tracked(overwrite);
                }
                return Err(stopped());
            }
            Err(failure) => {
                log::error!(
                    "the backup before restoring {} failed: {}",
                    crate::logging::place(&path),
                    failure.for_log()
                );
                remove_copy(&new);
                return Err(CommandError::restore_canceled());
            }
        }

        // 4. Close, replace and reopen with the backup's passphrase.
        progress(events, RestorePhase::Replacing, 0, 0);
        // The last point a stop is heeded: from here the restore finishes.
        if operation.is_canceled() {
            delete_after_stop(session, &target);
            return Err(stopped());
        }
        operation.set_replacing(true);
        #[cfg(feature = "upgrade-test-steps")]
        crate::db::upgrade::testing::reach(
            crate::db::upgrade::testing::Point::BeforeReplace,
            &path,
            Some(&open.conn),
        )?;
        let database_id = open.database_id.clone();
        let ended_session = open.session_id;
        // Its file is about to be replaced, so nothing more is written to it.
        drop(slot.take());
        session.clear_opened_documents();
        if let Err(err) = file_swap::replace(&path) {
            operation.set_replacing(false);
            // The original is unchanged, but closed, and the backend never
            // holds its passphrase (003 FR-007): the user opens it again.
            session.forget_open();
            session.set_last_closed(&path);
            events.emit(
                "session:closed",
                json!({
                    "reason": CloseReason::Closed,
                    "databasePath": path.to_string_lossy(),
                    "sessionId": ended_session,
                }),
            );
            return Err(err);
        }
        // Recorded now, since a lock may keep the database from being reopened
        // and so closed; a reopen clears it (003 FR-040).
        machine.set_left_modified(&path, machine_settings::modified_at(&path));
        backups::rotate(
            machine,
            &path,
            &settings.folder,
            &database_id,
            settings.keep,
            Some(backup),
        );
        // A saved passphrase now opens it only if it is the backup's, so it is
        // refreshed, before the database is reopened (003 FR-018). Meanwhile
        // the ended session and the operation are let go of, and a lock sends
        // the page to the chooser at once.
        let mut operation = Some(operation);
        if is_saved(machine, &path, &database_id) {
            session.step_away(
                ended_session,
                &path,
                &database_id,
                restored.made_at.clone(),
                locks,
                machine.lock_settings(),
            );
            operation = None;
            drop(slot);
            session.leave_if_due();
            refresh_saved(machine, &path, &database_id, passphrase);
            // Taken before stepping back, so a lock from here on finds either
            // the page away or the database once it is back.
            slot = session.hold_for_close();
            let left = session.step_back(ended_session);
            // Not reopened after a lock, or when the session ended otherwise
            // meanwhile (a shutdown, another database opened), or the app is
            // quitting: with nothing open, the quit didn't wait for this.
            if left.is_some()
                || session.current_id() != ended_session
                || session.operations().is_exiting()
            {
                if left.is_none() {
                    session.keep_restored_passphrase_note(&database_id, restored.made_at);
                }
                return Err(
                    left.map_or_else(CommandError::database_closed, lifecycle::locked_meanwhile)
                );
            }
        }
        let conn =
            db::open_database(&path, passphrase, &machine.identity(), false)?.into_ready()?;
        let mut reopened = lifecycle::prepare(machine, conn, &path)?;
        reopened.notes.restored_with_passphrase_of = restored.made_at;
        reopened.notes.upgraded =
            restored.upgraded.then(|| upgraded_note(backup, at_backup_location));
        let status = status(&reopened, machine, session.clock().now().timestamp(), reach);
        session.reinstalled(&reopened);
        let reopened_session = reopened.session_id;
        *slot = Some(reopened);
        drop(slot);
        drop(operation);
        if let Err(err) = lifecycle::honor_locks(session, machine, locks, reopened_session) {
            // The page still shows the session the restore ended, which no
            // close announced: it goes to the chooser, with the lock's notice.
            events.emit(
                "session:closed",
                json!({
                    "reason": CloseReason::Closed,
                    "databasePath": path.to_string_lossy(),
                    "sessionId": ended_session,
                }),
            );
            return Err(err);
        }
        status
    }

    /// The note an open or a restore that upgraded the database shows once,
    /// for a restore with the backup restored from (009 FR-017).
    fn upgraded_note(backup: &Path, at_backup_location: bool) -> UpgradedNote {
        UpgradedNote {
            version: crate::APP_VERSION.to_owned(),
            backup_path: backup.to_string_lossy().into_owned(),
            at_backup_location,
        }
    }

    /// Whether the restore may replace `path` with `backup`, decided only
    /// from what the backend knows, never from the web view's say-so: `path`
    /// must be a database on the recent list that this computer has opened
    /// (its id and backup folder are cached then), and `backup` must be in
    /// that backup folder, where the dialog lists them from. An entry the
    /// web view re-located (`locate_database`) is refused until the database
    /// has opened at its new path, since only that shows the file there is
    /// the one the id and folder were cached from. Returns the database id
    /// the backup must carry (SECURITY: issue #62).
    fn authorize_damaged_restore(
        machine: &MachineSettings,
        backup: &Path,
        path: &Path,
    ) -> Result<String, CommandError> {
        if machine.recent().iter().any(|entry| entry.path == path && entry.located) {
            let message = "HoploDex hasn't opened this database where it was found yet, so it \
                           won't restore a backup over that file.";
            return Err(CommandError::validation(
                message,
                HashMap::from([("databasePath".to_owned(), message.to_owned())]),
            ));
        }
        let (folder, database_id) = cached_backups_of(machine, path)?;
        if backup.parent() != Some(folder.as_path()) {
            return Err(not_its_backup());
        }
        Ok(database_id)
    }

    fn not_its_backup() -> CommandError {
        let message = "That isn't one of this database's backups.";
        CommandError::validation(
            message,
            HashMap::from([("backupPath".to_owned(), message.to_owned())]),
        )
    }

    /// What is at the file a restore replaces: `true` for a regular file,
    /// `false` for nothing (the restore puts the database back). A symlink,
    /// a directory or anything else is refused, and a symlink is never
    /// followed.
    fn replaceable_target(path: &Path) -> Result<bool, CommandError> {
        let message = "That isn't a database file, so it can't be replaced.";
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_file() => Ok(true),
            Ok(_) => Err(CommandError::validation(
                message,
                HashMap::from([("databasePath".to_owned(), message.to_owned())]),
            )),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(err) => {
                log::error!("could not look at {}: {err}", crate::logging::place(path));
                Err(CommandError::replace_failed(path))
            }
        }
    }

    /// Restores a database that no longer opens (003 US3-6). No "before
    /// restoring" backup can be made of it, so it is kept, renamed
    /// `<name> damaged <YYYY-MM-DD HHMMSS>.hoplodex` beside the restored
    /// database, and only the room for the restored copy is needed.
    ///
    /// The target is authorized first ([`authorize_damaged_restore`]), then
    /// the backup must be this database's (by the id inside it), and the
    /// target must be a regular file or nothing, checked again right before
    /// it is renamed aside and the file renamed is checked once more
    /// (issue #62).
    fn restore_damaged(
        session: &Session,
        machine: &MachineSettings,
        backup: &Path,
        passphrase: &Passphrase,
        path: &Path,
        upgrade: bool,
    ) -> Result<DatabaseStatus, CommandError> {
        // Before any key is derived: a lock from here on locks what the
        // restore opens (code scanning alert
        // plaintext-lifetime/cwe-362/src-tauri/src/session/lifecycle.rs#lifecycle.open).
        let locks = session.lock_generation();
        // Before anything is closed or written.
        let expected_id = authorize_damaged_restore(machine, backup, path)?;
        replaceable_target(path)?;
        // Before anything is closed, too: the backup may need an upgrade the
        // user was not told of, or be another database's.
        let restored_len = backup_len(backup)?;
        let inspected = inspect_backup(backup, passphrase, path)?;
        if inspected.database_id != expected_id {
            return Err(not_its_backup());
        }
        refuse_replacing_linked(session, path, passphrase)?;
        if let Some(version) = inspected.upgrade_to.as_deref().filter(|_| !upgrade) {
            return Err(CommandError::upgrade_needed_to_restore(version));
        }
        if session.is_open() {
            lifecycle::close_normal(session, session.current_id(), machine, CloseReason::Switched)
                .ok();
        }
        let operation = session.operations().begin(OperationKind::Restore, None)?;
        operation.set_stops_with_session();
        // A sleep or a screen lock that came while the key was derived, before
        // there was anything to stop.
        if session.lock_due_since(locks, machine.lock_settings().on_screen_lock).is_some() {
            return Err(stopped());
        }
        let events = session.events();
        let database_folder = path.parent().unwrap_or(Path::new("")).to_owned();
        disk_space::check_room_for_copy(restored_len, &database_folder)?;
        progress(events, RestorePhase::Copying, 0, restored_len);
        let new = file_swap::new_path(path);
        // The backup is in the folder cached for this database (authorized).
        let restored = prepare_restored_copy(
            session,
            &operation,
            backup,
            path,
            &new,
            passphrase,
            upgrade.then_some(RestoreUpgrade { backup, at_backup_location: true }),
        )?;

        progress(events, RestorePhase::Replacing, 0, 0);
        // The last point a stop is heeded: from here the restore finishes.
        if operation.is_canceled() {
            delete_after_stop(session, path);
            return Err(stopped());
        }
        operation.set_replacing(true);
        let now = session.clock().now();
        let kept = database_folder.join(format!(
            "{} damaged {}.{}",
            database_name(path),
            now.strftime("%Y-%m-%d %H%M%S"),
            crate::models::database::DATABASE_EXTENSION,
        ));
        let set_aside = match set_aside_and_replace(path, &kept, &new) {
            Ok(set_aside) => set_aside,
            Err(err) => {
                remove_copy(&new);
                return Err(err);
            }
        };
        #[cfg(feature = "upgrade-test-steps")]
        if let Ok(none) = Connection::open_in_memory() {
            // No database is open here, and a test's hook takes a connection.
            let _ = crate::db::upgrade::testing::reach(
                crate::db::upgrade::testing::Point::DamagedReplaced,
                path,
                Some(&none),
            );
        }
        // Before the restored database is opened (003 FR-018). `expected_id` is
        // the backup's, so the database's.
        refresh_saved(machine, path, &expected_id, passphrase);
        let conn = db::open_database(path, passphrase, &machine.identity(), false)?.into_ready()?;
        let mut reopened = lifecycle::prepare(machine, conn, path)?;
        reopened.notes.restored_with_passphrase_of = restored.made_at;
        reopened.notes.upgraded = restored.upgraded.then(|| upgraded_note(backup, true));
        reopened.notes.damaged_file_kept_at =
            set_aside.then(|| kept.to_string_lossy().into_owned());
        let reopened_session = reopened.session_id;
        session.install(reopened);
        drop(operation);
        lifecycle::honor_locks(session, machine, locks, reopened_session)?;
        crate::commands::databases::ops::database_status(session, machine)
    }

    /// Renames the file at `path` (when there is one) to `kept`, then the
    /// restored copy `new` to `path`. std has no rename that refuses to
    /// follow a swap, so the target is looked at again right before the
    /// first rename and what was renamed is looked at after it: anything
    /// but a regular file is put back and the restore refused. The restored
    /// copy is not removed here. Returns whether a file was set aside.
    /// Nothing already at `kept` is overwritten.
    fn set_aside_and_replace(path: &Path, kept: &Path, new: &Path) -> Result<bool, CommandError> {
        let set_aside = replaceable_target(path)?;
        // `new` must still be the copy this restore made (#63): not swapped
        // for a link or given other names, which would be moved into the
        // database's place.
        if !scratch::is_plain_file(new) {
            log::error!(
                "{} is not a plain file of ours: not restoring",
                crate::logging::place(new)
            );
            return Err(CommandError::replace_failed(path));
        }
        if set_aside {
            if fs::symlink_metadata(kept).is_ok() {
                log::error!("{} is already there", crate::logging::place(kept));
                return Err(CommandError::replace_failed(path));
            }
            if let Err(err) = fs::rename(path, kept) {
                log::error!("could not set {} aside: {err}", crate::logging::place(path));
                return Err(CommandError::replace_failed(path));
            }
            if !fs::symlink_metadata(kept).is_ok_and(|meta| meta.file_type().is_file()) {
                log::error!(
                    "{} was swapped for something else, put back",
                    crate::logging::place(path)
                );
                let _ = fs::rename(kept, path);
                return Err(CommandError::replace_failed(path));
            }
        }
        if set_aside {
            file_swap::carry_permissions(kept, new);
        }
        // Nothing may have appeared at `path` meanwhile, for the rename
        // would replace a file.
        if fs::symlink_metadata(path).is_ok() || fs::rename(new, path).is_err() {
            log::error!("could not put the restored copy at {}", crate::logging::place(path));
            if set_aside {
                let _ = fs::rename(kept, path);
            }
            return Err(CommandError::replace_failed(path));
        }
        Ok(set_aside)
    }

    /// Reports a passphrase change's progress (003 contracts/tauri-commands.md).
    fn change_progress(events: &dyn SessionEvents, phase: &str, processed: u64, total: u64) {
        events.emit(
            "passphrase_change:progress",
            json!({ "phase": phase, "processed": processed, "total": total }),
        );
    }

    fn change_stopped() -> CommandError {
        CommandError::operation_stopped(OperationKind::PassphraseChange, None, None)
    }

    fn change_io_failure(path: &Path, err: &io::Error) -> CommandError {
        log::error!("passphrase change: {}: {err}", crate::logging::place(path));
        CommandError::from_io(err, || {
            CommandError::new(
                "INTERNAL_ERROR",
                "The copy with the new passphrase couldn't be made.",
            )
        })
    }

    /// The new passphrase's field error when it is the current one.
    const SAME_PASSPHRASE: &str = "Choose a passphrase different from the current one.";

    /// Changes the open database's passphrase (003 FR-015, FR-016; 003 research.md
    /// §3, §4): a copy keyed with `new` is made beside it, proved sound and
    /// complete, and only then put in its place in one step, and the
    /// previous file is securely deleted. Until that step the database is
    /// untouched, so a failure or a stop leaves it opening with `current`
    /// and all its content, and the copy is removed. Either passphrase is
    /// held for this operation only (003 FR-007). `scratch_dir` takes the
    /// page-1 probe that checks `current` (003 research.md §1a).
    pub fn change_passphrase(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        scratch_dir: &Path,
        current: &Passphrase,
        new: &Passphrase,
    ) -> Result<PassphraseChanged, CommandError> {
        log::debug!("changing the passphrase");
        change(session, id, machine, Some(scratch_dir), current, new)
    }

    /// [`change_passphrase`], with `current` checked against the file first
    /// when `scratch_dir` is given, or already checked (the dialog's step)
    /// when it isn't.
    fn change(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        scratch_dir: Option<&Path>,
        current: &Passphrase,
        new: &Passphrase,
    ) -> Result<PassphraseChanged, CommandError> {
        // 1. The new passphrase follows the rules for setting one (003 FR-003),
        // and is a change: copying the file to the key it already has would
        // only cost the time.
        let problem =
            new_passphrase_problem(new).or_else(|| new.same_as(current).then_some(SAME_PASSPHRASE));
        if let Some(problem) = problem {
            return Err(CommandError::validation(
                "Check the new passphrase.",
                HashMap::from([("newPassphrase".to_owned(), problem.to_owned())]),
            ));
        }
        let mut slot = hold_still_ours(session, id)?;
        let open = slot.as_mut().expect("held open");
        // The copy would carry the row (003 FR-039), and a form still opening is
        // not the moment to re-key the file.
        if open.pending != PendingState::None {
            return Err(CommandError::pending_changes_unresolved());
        }

        // 2. Room for a second copy beside the database (003 FR-016).
        let path = open.path.clone();
        let len = RawFile::of(&open.conn)
            .and_then(|file| file.size())
            .map_err(|err| change_io_failure(&path, &err))?;
        // Where the file is replaced, which a link may put elsewhere.
        let target = file_swap::target_of(&path);
        disk_space::check_room_for_copy(len, target.parent().unwrap_or(Path::new("")))?;

        // The bar gets its total now (003 SC-005): the check below derives a
        // key, which takes longer than the 100 ms feedback budget.
        let total = rebuild::database_len(&open.conn).map_err(CommandError::from_db)?;

        // 3. From here a lock, a sleep or a quit stops it (003 FR-037),
        // interrupting the export.
        let operation = session
            .operations()
            .begin(OperationKind::PassphraseChange, Some(open.conn.get_interrupt_handle()))?;
        operation.set_stops_with_session();
        let events = session.events();
        change_progress(events, "copying", 0, total);

        // 4. The current passphrase, against the file's first page. A stop
        // that arrived meanwhile wins over whatever it interrupted.
        let checked = scratch_dir.map_or(Ok(()), |dir| check_current(&open.conn, current, dir));
        if operation.is_canceled() {
            return Err(change_stopped());
        }
        checked?;

        // 5–7. The copy, stamped and proved sound.
        let new_copy = file_swap::new_path(&target);
        // The session's connection can't create files, only attach one that
        // exists. Created exclusively (#63): a symlink or file already at
        // that name is not followed, truncated or removed, and the change
        // fails.
        scratch::create(&new_copy).map_err(|err| change_io_failure(&new_copy, &err))?;
        let prepared = rekeyed_copy(&open.conn, &operation, events, &new_copy, new, total)
            .and_then(|()| check_rekeyed_copy(&open.conn, &operation, events, &new_copy, new));
        if let Err(err) = prepared {
            if operation.is_canceled() {
                delete_after_stop(session, &target);
                return Err(change_stopped());
            }
            remove_copy(&new_copy);
            return Err(err);
        }

        // 8. Close and replace. What the session knows about the database
        // outlives its connection.
        change_progress(events, "replacing", 0, 0);
        // The last point a stop is heeded: from here the change finishes, and
        // is not reported as stopped.
        if operation.is_canceled() {
            delete_after_stop(session, &target);
            return Err(change_stopped());
        }
        operation.set_replacing(true);
        let notes = std::mem::take(&mut open.notes);
        let staged_draft = open.staged_draft.take();
        drop(slot.take());
        let replaced = file_swap::replace(&path);
        if replaced.is_err() {
            operation.set_replacing(false);
        }

        // 9. Reopen with the passphrase the file now has: the new one, or,
        // when the replacement was refused, the current one.
        let reopen_with = if replaced.is_ok() { new } else { current };
        let reopened = db::open_database(&path, reopen_with, &machine.identity(), false)
            .and_then(db::Opened::into_ready)
            .map_err(CommandError::from)
            .and_then(|conn| lifecycle::prepare(machine, conn, &path));
        let database_id = match reopened {
            Ok(mut reopened) => {
                // The same open, re-keyed: it keeps its session id (008
                // research.md §1), so what the frontend holds stays valid.
                reopened.session_id = id;
                reopened.notes = notes;
                reopened.staged_draft = staged_draft;
                let database_id = reopened.database_id.clone();
                session.reinstalled(&reopened);
                *slot = Some(reopened);
                database_id
            }
            Err(err) => {
                // Closed, and the backend keeps no passphrase (003 FR-007): the
                // user opens it again.
                log::error!(
                    "could not reopen {} after changing its passphrase",
                    crate::logging::place(&path)
                );
                session.forget_open();
                session.set_last_closed(&path);
                events.emit(
                    "session:closed",
                    json!({
                        "reason": CloseReason::Closed,
                        "databasePath": path.to_string_lossy(),
                        "sessionId": id,
                    }),
                );
                return Err(replaced.err().unwrap_or(err));
            }
        };
        let replaced = replaced?;
        Ok(PassphraseChanged {
            old_file_removed: replaced.old_removed,
            old_file_path: (!replaced.old_removed)
                .then(|| replaced.old_path.to_string_lossy().into_owned()),
            // A saved passphrase follows the change (003 FR-018, US4-7).
            passphrase_saved: refresh_saved(machine, &path, &database_id, new),
        })
    }

    /// Fills the empty `.<file>.new` the caller created, keyed with `new`, by
    /// `sqlcipher_export` into an attachment (003 research.md §3), reporting its
    /// size as it grows, and stamps it: no open marker, no pending changes, and a change waiting
    /// to be backed up, since backups made before now keep the old
    /// passphrase (003 FR-025, research.md §5).
    fn rekeyed_copy(
        conn: &Connection,
        operation: &OperationGuard,
        events: &dyn SessionEvents,
        new_copy: &Path,
        new: &Passphrase,
        total: u64,
    ) -> Result<(), CommandError> {
        let Some(copy_path) = new_copy.to_str() else {
            return Err(change_io_failure(
                new_copy,
                &io::Error::new(io::ErrorKind::InvalidInput, "the path is not UTF-8"),
            ));
        };
        // An empty key, then the real one through the C API, so the new
        // passphrase never becomes SQL text (003 FR-007).
        conn.execute("ATTACH DATABASE ?1 AS rekey KEY ''", [copy_path])
            .map_err(CommandError::from_db)?;

        let copied = cipher::key(conn, "rekey", new)
            .and_then(|()| cipher::apply_cipher_settings(conn, "rekey"))
            .and_then(|()| conn.execute_batch("PRAGMA rekey.auto_vacuum = 2"))
            .and_then(|()| {
                backups::e2e_hold(&|| operation.is_canceled());
                // SQLite forgets an interrupt as the next statement starts, so
                // one that arrived while the new key was derived is asked for
                // here.
                if operation.is_canceled() {
                    return Err(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_INTERRUPT),
                        None,
                    ));
                }
                export_reporting_size(conn, events, new_copy, total)
            })
            .and_then(|()| {
                conn.execute_batch(
                    "BEGIN;
                     UPDATE rekey.app_state
                     SET open_machine_id = NULL, open_machine_name = NULL, open_since = NULL,
                         changes_waiting = 1, rebuild_due = 0;
                     DELETE FROM rekey.pending_changes;
                     COMMIT;",
                )
            });
        if !conn.is_autocommit() {
            let _ = conn.execute_batch("ROLLBACK");
        }
        let detached = conn.execute("DETACH DATABASE rekey", []).map(|_| ());
        match copied.and(detached) {
            Ok(()) if !operation.is_canceled() => {
                change_progress(events, "copying", total, total);
                Ok(())
            }
            Ok(()) => Err(change_stopped()),
            Err(_) if operation.is_canceled() => Err(change_stopped()),
            Err(err) => Err(CommandError::from_db(err)),
        }
    }

    /// `SELECT sqlcipher_export('rekey')`, with a thread reporting the size
    /// of the copy against `total`: the copy only grows, so the bar is honest,
    /// if uneven.
    fn export_reporting_size(
        conn: &Connection,
        events: &dyn SessionEvents,
        new_copy: &Path,
        total: u64,
    ) -> rusqlite::Result<()> {
        rebuild::watched(
            || {
                let written = fs::metadata(new_copy).map_or(0, |meta| meta.len());
                change_progress(events, "copying", written.min(total), total);
            },
            || conn.query_row("SELECT sqlcipher_export('rekey')", [], |_| Ok(())),
        )
    }

    /// Opens the copy on its own with the new passphrase and proves it sound
    /// (003 research.md §4) and complete: every table has as many rows as the
    /// database it was copied from, which is idle meanwhile.
    fn check_rekeyed_copy(
        conn: &Connection,
        operation: &OperationGuard,
        events: &dyn SessionEvents,
        new_copy: &Path,
        new: &Passphrase,
    ) -> Result<(), CommandError> {
        change_progress(events, "checking", 0, 0);
        let not_sound = || {
            CommandError::new(
                "INTERNAL_ERROR",
                "The copy with the new passphrase didn't pass its checks, so the passphrase was \
                 not changed.",
            )
        };
        let copy = db::check_new_copy(new_copy, new, &|| operation.is_canceled());
        if operation.is_canceled() {
            return Err(change_stopped());
        }
        let copy = copy.map_err(|err| {
            log::error!("the copy with the new passphrase failed its checks: {}", err.for_log());
            not_sound()
        })?;
        let expected = rebuild::row_counts(conn, "main").map_err(CommandError::from_db)?;
        let found = rebuild::row_counts(&copy, "main").map_err(CommandError::from_db)?;
        drop(copy);
        if found != expected {
            log::error!("the copy with the new passphrase has other row counts");
            return Err(not_sound());
        }
        if operation.is_canceled() {
            return Err(change_stopped());
        }
        Ok(())
    }

    /// Overwrites the half-made copy of a stopped change after the lock that
    /// stopped it, not before: quitting waits for it (003 FR-037). It is moved
    /// aside first, since the same close's rewrite after a delete (#417) needs
    /// its name. A file already there is not replaced.
    fn delete_after_stop(session: &Session, target: &Path) {
        let mut copy = file_swap::new_path(target);
        let aside = file_swap::aside_path(target);
        if fs::symlink_metadata(&aside).is_err() && fs::rename(&copy, &aside).is_ok() {
            copy = aside;
        }
        session.spawn_tracked(move || crate::commands::linked_copies::delete_scratch(&copy));
    }

    /// `current` against the open file's first page (003 research.md §1a).
    fn check_current(
        conn: &Connection,
        current: &Passphrase,
        scratch_dir: &Path,
    ) -> Result<(), CommandError> {
        match db::verify_passphrase(conn, current, scratch_dir) {
            Ok(true) => Ok(()),
            Ok(false) => Err(CommandError::passphrase_incorrect(None, None)
                .on_field("currentPassphrase", CURRENT_REFUSED)),
            Err(err) => {
                log::error!("could not check the current passphrase: {}", err.for_log());
                Err(CommandError::new(
                    "INTERNAL_ERROR",
                    "The current passphrase couldn't be checked.",
                ))
            }
        }
    }

    const CURRENT_REFUSED: &str = "That isn't the current passphrase.";

    /// Changes the open database's passphrase, both typed in the native
    /// dialog (amended 2026-11-04 to 003 FR-015 and 003
    /// contracts/ui-databases.md §8). The current passphrase is checked while the dialog waits, and
    /// asked for again when it is wrong; the change itself starts once the
    /// dialog has closed, so its progress shows in the page.
    pub fn change_passphrase_typed(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        scratch_dir: &Path,
        dialog: &dyn PassphraseDialog,
    ) -> Result<PassphraseChanged, CommandError> {
        session.inspect(id, |_| Ok(()))?;
        let request = Request {
            shape: Shape::Choose { current: true, acknowledgment: false },
            title: "Change passphrase".to_owned(),
            message: "Backups and copies made before now will still open with the current \
                      passphrase."
                .to_owned(),
            primary: "Change passphrase".to_owned(),
            busy: "Checking the current passphrase\u{2026}".to_owned(),
        };
        let mut typed = None;
        let mut failed = None;
        let asked = passphrase_dialog::ask(session, dialog, Some(id), &request, |answer| {
            let Some(current) = answer.current else {
                return Step::Retry(Retry {
                    field: Field::Current,
                    message: "Enter the current passphrase.".to_owned(),
                });
            };
            let problem = new_passphrase_problem(&answer.passphrase)
                .or_else(|| answer.passphrase.same_as(&current).then_some(SAME_PASSPHRASE));
            if let Some(problem) = problem {
                return Step::Retry(Retry {
                    field: Field::Passphrase,
                    message: problem.to_owned(),
                });
            }
            match session.inspect(id, |open| check_current(&open.conn, &current, scratch_dir)) {
                Ok(()) => {
                    typed = Some((current, answer.passphrase));
                    Step::Done
                }
                Err(err) if err.code == "PASSPHRASE_INCORRECT" => Step::Retry(Retry {
                    field: Field::Current,
                    message: CURRENT_REFUSED.to_owned(),
                }),
                Err(err) => {
                    failed = Some(err);
                    Step::Done
                }
            }
        });
        if let Some(err) = failed {
            return Err(err);
        }
        match (asked, typed) {
            (Asked::Done, Some((current, new))) => {
                change(session, id, machine, None, &current, &new)
            }
            _ => Err(CommandError::passphrase_canceled()),
        }
    }

    /// Opens the backup at `backup_path` with a passphrase typed in the native
    /// dialog, and says what restoring it would do (amended 2026-11-04 to 009
    /// FR-019; 003 contracts/ui-databases.md §9). Everything that needs no
    /// passphrase is refused before the dialog shows. The dialog stays up while
    /// each passphrase is tried; the one that opens the backup is kept, wiped
    /// when dropped, under the returned `checkId` for the restore that follows
    /// the confirmation, and goes at Cancel, a screen lock, a sleep or a close.
    pub fn check_backup_typed(
        session: &Session,
        machine: &MachineSettings,
        dialog: &dyn PassphraseDialog,
        backup_path: &str,
        target: Target<'_>,
    ) -> Result<CheckedBackup, CommandError> {
        let checking = checking_backup(session, machine, backup_path, target)?;
        let (held_target, bound) = match target {
            Target::Open(id) => (HeldTarget::Open(id), Some(id)),
            Target::At(path) => (HeldTarget::At(path.to_owned()), None),
        };
        let whose = match &held_target {
            HeldTarget::At(_) => databases_ops::quoted_name(&checking.database_path),
            HeldTarget::Open(_) => "the database".to_owned(),
        };
        let made = checking
            .backup
            .file_name()
            .and_then(|name| backups::made_at_of(&name.to_string_lossy()))
            .map(|made| made.strftime("%B %-d, %Y at %-I:%M:%S %p").to_string());
        let when = match &made {
            Some(made) => format!("had on {made}"),
            None => "had when this backup was made".to_owned(),
        };
        let request = Request {
            shape: Shape::Enter,
            title: "Restore from a backup".to_owned(),
            message: format!(
                "Enter the passphrase {whose} {when}. After restoring, it opens with that \
                 passphrase."
            ),
            primary: "Continue".to_owned(),
            busy: "Checking the backup\u{2026}".to_owned(),
        };
        // A screen lock, sleep or close while the backup is checked wins.
        let generation = session.backup_check_generation();
        let mut outcome = None;
        let asked =
            passphrase_dialog::ask(session, dialog, bound, &request, |answer| {
                match checking.inspect(session, &answer.passphrase) {
                    Err(err) if err.code == "PASSPHRASE_INCORRECT" => Step::Retry(Retry {
                        field: Field::Passphrase,
                        message: match &made {
                            Some(made) => {
                                format!("That passphrase didn't open the backup from {made}.")
                            }
                            None => "That passphrase didn't open this backup.".to_owned(),
                        },
                    }),
                    Err(err) => {
                        outcome = Some(Err(err));
                        Step::Done
                    }
                    Ok(inspected) => {
                        let held = session.hold_backup_check(
                            backup_path.to_owned(),
                            held_target.clone(),
                            answer.passphrase,
                            generation,
                        );
                        outcome = Some(match held {
                            Some(check_id) => {
                                Ok(CheckedBackup { check_id, upgrade_to: inspected.upgrade_to })
                            }
                            None => Err(CommandError::passphrase_canceled()),
                        });
                        Step::Done
                    }
                }
            });
        match (asked, outcome) {
            (Asked::Done, Some(result)) => result,
            _ => Err(CommandError::passphrase_canceled()),
        }
    }

    /// Restores the backup `check_backup_typed` checked under `check_id`,
    /// with the passphrase it kept, which goes with this call whatever
    /// happens (003 FR-028). A check that is gone, or was for another target,
    /// is `OPERATION_STOPPED`, with nothing changed.
    pub fn restore_checked_backup(
        session: &Session,
        machine: &MachineSettings,
        check_id: SessionId,
        target: Target<'_>,
        upgrade: bool,
        reach: &Reach,
    ) -> Result<DatabaseStatus, CommandError> {
        let held =
            session.take_backup_check(check_id).filter(|held| match (&held.target, target) {
                (HeldTarget::Open(held), Target::Open(id)) => *held == id,
                (HeldTarget::At(held), Target::At(path)) => held == path,
                _ => false,
            });
        let Some(held) = held else {
            return Err(CommandError::new(
                "OPERATION_STOPPED",
                "The restore was stopped. Nothing has been changed.",
            ));
        };
        restore_backup(
            session,
            machine,
            &held.backup_path,
            &held.passphrase,
            target,
            upgrade,
            reach,
        )
    }

    /// Deletes every backup of the open database (003 FR-029, US3-4): only the
    /// files its listing names, never another database's in a shared
    /// folder, each by secure deletion. One that can't be deleted is left
    /// and reported. A sleep stops it between files, and a file whose
    /// overwrite was under way is removed without finishing (003 FR-037).
    /// Deleting backups is not a change to the collection.
    pub fn delete_all_backups(
        session: &Session,
        id: SessionId,
        machine: &MachineSettings,
        confirmed: bool,
    ) -> Result<BackupsDeleted, CommandError> {
        if !confirmed {
            return Err(CommandError::confirmation_required(
                "Confirm deleting all backups of this database.",
            ));
        }
        let (folder, database_id) = session.inspect(id, |open| {
            Ok((backup_settings(machine, open)?.folder, open.database_id.clone()))
        })?;
        delete_backups_in(session, &folder, &database_id)
    }

    /// Deletes every backup of the database `database_id` in `folder`, as
    /// [`delete_all_backups`] does: the current location's, or the old one's
    /// when the location changes (003 FR-026). Registered as `deleteBackups`, so
    /// a sleep stops it between files.
    pub(crate) fn delete_backups_in(
        session: &Session,
        folder: &Path,
        database_id: &str,
    ) -> Result<BackupsDeleted, CommandError> {
        let operation = session.operations().begin(OperationKind::DeleteBackups, None)?;
        let listed = backups::list(folder, database_id).unwrap_or_default();
        let total = listed.len() as u64;
        let mut deleted = 0;
        let mut failed_paths = Vec::new();
        for (index, backup) in listed.iter().enumerate() {
            if operation.is_canceled() {
                return Err(CommandError::operation_stopped(
                    OperationKind::DeleteBackups,
                    None,
                    Some(deleted),
                ));
            }
            let wiped = secure_delete::secure_delete_whole_file(
                Path::new(&backup.path),
                WipeControl { progress: None, cancel: Some(&|| operation.is_canceled()) },
            );
            match wiped {
                Ok(Wiped::Deleted | Wiped::Stopped) => {
                    deleted += 1;
                    operation.record_done(deleted);
                }
                Err(err) => {
                    log::warn!(
                        "could not delete the backup {}: {err}",
                        crate::logging::place(Path::new(&backup.path))
                    );
                    failed_paths.push(backup.path.clone());
                }
            }
            session.events().emit(
                "backups_delete:progress",
                json!({ "processed": index as u64 + 1, "total": total }),
            );
        }
        if operation.is_canceled() && deleted < total {
            return Err(CommandError::operation_stopped(
                OperationKind::DeleteBackups,
                None,
                Some(deleted),
            ));
        }
        Ok(BackupsDeleted { deleted_count: deleted, failed_paths })
    }
}
