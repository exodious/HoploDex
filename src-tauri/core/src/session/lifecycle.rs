//! Opening and closing, as ordered steps (003 data-model.md "Session states and
//! transitions"). The commands in `commands::databases` are thin wrappers
//! over these, and the tests call them directly.

use std::ffi::CStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension};
use serde_json::json;

use crate::commands::CommandError;
use crate::commands::databases::ops::folder_error;
use crate::db;
use crate::models::database::{
    BackupFailureReason, BackupOutcome, ChooserNotice, CloseOutcome, CloseReason, Draft,
    OpenedBackupNote, OperationKind,
};
use crate::services::backups::{self, BackupFailure, BackupJob, BackupKind, Due};
use crate::services::file_swap;
use crate::services::machine_settings::{self, MachineSettings};
use crate::services::passphrase::Passphrase;
use crate::services::rebuild as services_rebuild;
use crate::services::sandbox::Need;
use crate::services::suggestions;
use crate::session::fingerprint::{FileFingerprint, FingerprintCheck};
use crate::session::operations::StoppedOperation;
use crate::session::{
    ImmediateClose, LockGeneration, OpenDatabase, Session, SessionId, SessionInner, SteppedBack,
    pending, rebuild, upgrade,
};

/// How long a sleep or shutdown waits for a close already under way, or
/// for a stopped operation to unwind. The OS allows a few seconds at most
/// (003 research.md §14); what is not done by then is finished on waking.
const IMMEDIATE_WAIT: Duration = Duration::from_secs(10);

/// Creates a database at `path` and makes it the open one, closing any other
/// open database first as a switch.
pub fn create(
    session: &Session,
    machine: &MachineSettings,
    path: &Path,
    passphrase: &Passphrase,
) -> Result<(), CommandError> {
    log::debug!("creating a database at {}", crate::logging::place(path));
    let locks = session.lock_generation();
    // Whatever waits for an upgrade is let go of first (009 research.md §4).
    session.drop_awaiting_upgrade();
    let conn =
        db::create_database(path, passphrase, &machine.identity()).map_err(|err| match err {
            // The folder passed its checks but refused the file itself.
            db::DbError::Io(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                folder_error(path.parent().unwrap_or(path), &err)
            }
            // `create_database` has already removed what it made.
            other => CommandError::from(other).located_at(path),
        })?;
    if session.is_open() {
        // A switch, as in `open`: the other database is closed normally
        // (its preview ends, its backup is made) rather than replaced.
        close_normal(session, session.current_id(), machine, CloseReason::Switched).ok();
    }
    let open = prepare(machine, conn, path)?;
    let id = open.session_id;
    session.install(open);
    honor_locks(session, machine, locks, id)
}

/// Opens the database at `path` with `passphrase` and makes it the open
/// one, closing any other open database first as a switch. A replacement of
/// the file that a crash interrupted is finished or undone first, and what
/// it left beside the database removed once the passphrase has opened it
/// (003 research.md §4). A refused open installs nothing and changes nothing.
/// A database marked open on another computer opens only with `take_over`
/// (003 FR-032). A database in an older layout is not opened: it waits, keyed
/// and unchanged, and the open fails with `UPGRADE_NEEDED` and the id the
/// answer names (009 FR-010; [`upgrade_database`](super::upgrade::upgrade_database)).
pub fn open(
    session: &Session,
    machine: &MachineSettings,
    path: &Path,
    passphrase: &Passphrase,
    take_over: bool,
) -> Result<(), CommandError> {
    open_then(session, machine, path, passphrase, take_over, |_| {})
}

/// [`open`], calling `on_opened` with the database's id once it is installed
/// and a lock that came meanwhile is honored: what the passphrase opened is
/// saved for even when it locks at once (003 FR-018).
pub fn open_then(
    session: &Session,
    machine: &MachineSettings,
    path: &Path,
    passphrase: &Passphrase,
    take_over: bool,
    on_opened: impl FnOnce(&str),
) -> Result<(), CommandError> {
    log::debug!("opening {} (take over: {take_over})", crate::logging::place(path));
    // The generation is read as the slot is emptied, before the key is
    // derived: a sleep, screen lock or shutdown during the derivation raises
    // it, and the database is not put in the slot (009 research.md §4).
    let generation = session.drop_awaiting_upgrade();
    // Likewise any lock, the idle lock included, which the database is
    // locked for once installed (code scanning alert
    // plaintext-lifetime/cwe-362/src-tauri/src/session/lifecycle.rs#lifecycle.open).
    let locks = session.lock_generation();
    if session.is_open() {
        // The frontend closes first itself, to ask about unsaved changes;
        // this covers anything else. It can only fail when nothing is open.
        close_normal(session, session.current_id(), machine, CloseReason::Switched).ok();
    }
    file_swap::finish_interrupted(path);
    let opened = db::open_database(path, passphrase, &machine.identity(), take_over)
        .map_err(|err| CommandError::from(err).located_at(path))?;
    // The passphrase opened it: now what a replacement left beside it can go.
    file_swap::remove_leftovers(path);
    match opened {
        db::Opened::Ready(conn) => {
            let open = prepare(machine, conn, path)?;
            let id = open.session_id;
            let database_id = open.database_id.clone();
            session.install(open);
            // Checked again afterwards, so a lock that comes during
            // `on_opened` gets the same answer.
            let locked = honor_locks(session, machine, locks, id);
            on_opened(&database_id);
            locked.and_then(|()| honor_locks(session, machine, locks, id))?;
            // A comparison copy a stopped process left is deleted (042 FR-025);
            // what other copies wrote is read in the background (042 FR-004).
            if let Some(dir) = path.parent() {
                crate::commands::linked_copies::sweep_compare_scratch(dir, &database_id);
            }
            // An unlinked collection has nothing to read, so it gets no thread:
            // one still querying the database at process exit crashed it.
            let linked = session
                .inspect(id, |open| Ok(crate::services::link::own_copy(&open.conn)?.is_some()))
                .unwrap_or(false);
            if linked {
                let worker = session.clone();
                session.spawn_tracked(move || {
                    let _ = crate::commands::linked_copies::ops::run(
                        &worker,
                        id,
                        crate::commands::linked_copies::Why::Open,
                    );
                });
            }
            Ok(())
        }
        db::Opened::UpgradeDue { conn, steps_due, marker_seen } => Err(upgrade::wait_for_answer(
            session,
            machine,
            conn,
            path,
            steps_due,
            marker_seen,
            generation,
        )),
    }
}

/// Locks the database an open, create, restore or upgrade has just installed
/// as the session `installed`, if a lock came since `since` that would have
/// locked it had it been open then ([`Session::lock_due_since`]), as that lock
/// would have: a sleep as an immediate close, any other as a normal one. This
/// computer's lock settings decide (043 FR-008). Only `installed` is closed:
/// another database open by now is left alone (003 FR-033). A database no
/// longer open when this returns ends the command with `DATABASE_CLOSED`, so
/// the page never shows a session that is gone; the chooser has the lock's
/// notice. Called with no operation of the caller's running, which an
/// immediate close would stop and wait for.
pub(crate) fn honor_locks(
    session: &Session,
    machine: &MachineSettings,
    since: LockGeneration,
    installed: SessionId,
) -> Result<(), CommandError> {
    let on_screen_lock = machine.lock_settings().on_screen_lock;
    if let Some(reason) = session.lock_due_since(since, on_screen_lock) {
        log::debug!("a lock came while the database was opened: {reason:?}");
        // With nothing open, a close still under way is waited for.
        let current = session.current_id();
        if current == SessionId::NONE {
            session.wait_closed(IMMEDIATE_WAIT);
        } else if current == installed {
            if reason == CloseReason::Sleep {
                close_immediate(session, machine, reason);
            } else {
                // Refused only when the lock itself found the database and closed it.
                lock_with_staged(session, machine, reason).ok();
            }
        }
        return Err(locked_meanwhile(reason));
    }
    // A screen lock or sleep noted after the reading above found the database
    // and closed it. A "Lock now" noted then names a session that had ended,
    // one a restore replaced, so the database stays open (code scanning alert
    // plaintext-lifetime/cwe-367/src-tauri/src/commands/backups.rs#ops.restore_open).
    if session.current_id() != installed {
        return Err(CommandError::database_closed());
    }
    Ok(())
}

/// The refusal of an open, create or restore whose database was locked as
/// soon as it was installed ([`honor_locks`]), and of a restore that a lock
/// left before it reopened the database.
pub(crate) fn locked_meanwhile(reason: CloseReason) -> CommandError {
    let why = match reason {
        CloseReason::Sleep => "the computer went to sleep",
        CloseReason::ScreenLocked => "the screen locked",
        _ => "it was locked",
    };
    CommandError::new(
        "DATABASE_CLOSED",
        format!("The database opened, and HoploDex locked it at once because {why} meanwhile."),
    )
}

/// Quits (003 research.md §17): whatever waits for an upgrade is dropped, and
/// the open database is closed as a quit. The caller exits the application.
pub fn quit(session: &Session, machine: &MachineSettings) {
    session.drop_awaiting_upgrade();
    session.operations().set_exiting();
    // Before anything that waits for what holds the session (037 FR-013).
    session.operations().stop_with_session();
    close_around_restores(session, || {
        let closing_under_way = {
            let mut closing = session.closing();
            closing.quitting = closing.normal.is_some();
            closing.quitting
        };
        if closing_under_way {
            // A rebuild stops, removing its copy (#417), and the close finishes.
            session.operations().stop_kind(OperationKind::Rebuild);
            session.wait_closed(IMMEDIATE_WAIT);
        } else if session.is_open() {
            // It can only fail when nothing is open any more.
            close_normal(session, session.current_id(), machine, CloseReason::Quit).ok();
        }
    });
    // A closed restore source's copy may still be being securely deleted on
    // its own thread, from an eviction or a lock; the exit that follows must
    // not cut it short (031 FR-029).
    session.wait_restore_drops(IMMEDIATE_WAIT);
    wait_export_removed(session);
}

/// Runs a quit's or a shutdown's `close` once no restore is asking the keyring
/// with the session let go of, closing any other database open by then before
/// it waits. Each further round needs a newly opened database, or a restore
/// that stepped away during the first `close`, so it always ends.
fn close_around_restores(session: &Session, close: impl Fn()) {
    let mut tried = SessionId::NONE;
    let mut first = true;
    loop {
        let waited = session.wait_stepped_back(IMMEDIATE_WAIT, tried);
        close();
        match waited {
            SteppedBack::Another(id) => tried = id,
            SteppedBack::NoneAway
                if first
                    && !matches!(
                        session.wait_stepped_back(Duration::ZERO, tried),
                        SteppedBack::NoneAway
                    ) => {}
            _ => break,
        }
        first = false;
    }
}

/// The exit that follows must not cut short the removal of a part-made export,
/// which a lock before it may have started (037 FR-013).
fn wait_export_removed(session: &Session) {
    if let Some(export) = session.operations().stop_with_session() {
        session.operations().wait_ended(&export, IMMEDIATE_WAIT);
    }
}

/// Wraps a freshly opened connection for the session, warms what the first
/// suggestion reads, and records the open in the recent list, with what this
/// computer should remember about the database. A backup opened directly
/// becomes a database of its own here (003 research.md §9).
pub(crate) fn prepare(
    machine: &MachineSettings,
    conn: Connection,
    path: &Path,
) -> Result<OpenDatabase, CommandError> {
    let opened_backup = take_backup_stamp(&conn).map_err(|err| err.located_at(path))?;
    let location: String = conn
        .query_row("SELECT backup_location FROM collection_settings", [], |row| row.get(0))
        .map_err(|err| CommandError::from_db(err).located_at(path))?;
    // Before the connection goes into the session, so no command waits on
    // it. It is part of the open: the 1s of 003 SC-003 includes it, timed in
    // `performance_test.rs`.
    if let Err(err) = suggestions::warm(&conn) {
        log::warn!("warming the suggestions failed: {}", crate::logging::db_error(&err));
    }
    let mut open = OpenDatabase::new(conn, path)?;
    // How this computer locks, whatever the database holds (043 FR-001).
    open.lock_settings = machine.lock_settings();
    open.notes.opened_backup = opened_backup;
    let location = machine.backup_location(&open.database_id, &location);
    machine.touch_recent(
        path,
        &open.name,
        &open.database_id,
        &backups::resolve_folder(path, location),
    );
    // Kept by the entry only for the same database (042 data-model.md).
    open.exchange.folder = machine.recent_entry(path).and_then(|entry| entry.exchange_folder);
    Ok(open)
}

/// A file carrying a backup stamp was opened other than by a restore. It
/// gets a new identity, so its own backups, rotation and saved passphrase
/// are kept apart from the original's, and the stamp is cleared: both are
/// housekeeping, not a change to back up. Returns the note to show once.
fn take_backup_stamp(conn: &Connection) -> Result<Option<OpenedBackupNote>, CommandError> {
    let stamp: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT backup_made_at, backup_of_name, backup_before_upgrade_to FROM app_state
             WHERE backup_made_at IS NOT NULL",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(CommandError::from_db)?;
    let Some((made_at, of_name, before_upgrade_to)) = stamp else { return Ok(None) };
    let new_id = db::random_hex(16).map_err(|err| {
        log::error!("could not make a database id: {err}");
        CommandError::new("INTERNAL_ERROR", "An unexpected error occurred.")
    })?;
    conn.execute(
        "UPDATE app_state SET database_id = ?1, backup_made_at = NULL, backup_of_name = NULL,
             backup_before_upgrade_to = NULL",
        [new_id],
    )
    .map_err(CommandError::from_db)?;
    Ok(Some(OpenedBackupNote {
        backup_of_name: of_name.unwrap_or_default(),
        made_at,
        before_upgrade_to,
    }))
}

/// The normal close (003 FR-010, FR-022, FR-025, FR-027, FR-032): announce it,
/// make a backup if one is due, clear the open marker (in the same
/// transaction as the backup record), close the connection (which clears
/// the key from memory), and delete this session's decrypted document
/// copies. Refused with `DATABASE_CLOSED`, with nothing closed, when
/// nothing is open or when the open database is not the session `id`: a
/// late close can't end the session opened after it (008 research.md §2).
/// A lock (003 FR-033) is this close, after its unsaved input is kept (see
/// [`lock`]).
///
/// The file is checked first, as before any write (003 research.md §6). If
/// another computer has taken it over, this is a take-over close. If it
/// can't be reached, nothing is written and no backup is made: the open
/// marker stays, which is this computer's own and so is cleared at the next
/// open here.
///
/// After a delete the file is first rebuilt, the backup is made from the new
/// copy, and the copy replaces the file once the connection has closed
/// (#417; [`rebuild`]).
///
/// A sleep or shutdown during the backup turns it into an immediate close
/// from there (003 FR-037, FR-038): the backup is stopped, its changes stay
/// waiting, and this thread finishes the close as [`close_immediate`] would.
pub fn close_normal(
    session: &Session,
    id: SessionId,
    machine: &MachineSettings,
    reason: CloseReason,
) -> Result<CloseOutcome, CommandError> {
    close_after(session, id, machine, reason, None)
}

/// [`close_normal`], told of the operation a lock already stopped.
fn close_after(
    session: &Session,
    id: SessionId,
    machine: &MachineSettings,
    reason: CloseReason,
    stopped_before: Option<StoppedOperation>,
) -> Result<CloseOutcome, CommandError> {
    log::debug!("closing the database: {reason:?}");
    // Without the mutex, so a close that is certainly late changes nothing
    // of `closing`; `take` compares again under the mutex.
    if session.current_id() != id {
        return Err(CommandError::database_closed());
    }
    {
        let mut closing = session.closing();
        if closing.immediate.is_some() {
            return Err(CommandError::database_closed());
        }
        closing.normal = session.open_path();
        closing.normal_id = id;
    }
    // A backup still being opened to restore records from holds its key and
    // a copy: it stops before the close goes on, and its operation ends
    // before the close's own backup needs the slot (031 FR-029). So does an
    // export to a new database (037 FR-013), an import's check (032 FR-016), a
    // passphrase change or a restore (003 FR-037) and a linked copy being made
    // (041).
    let stopped =
        session.stop_restore_source_open().or_else(|| session.operations().stop_with_session());
    if let Some(stopped) = &stopped {
        session.operations().wait_ended(stopped, IMMEDIATE_WAIT);
    }
    // The preview is off the screen and out of memory before the close is
    // announced, and the close is announced before anything slow (007 FR-014,
    // research.md §20). A file that was taken over is closed as that instead.
    let leaving =
        session.hold_for_close().as_mut().filter(|open| open.session_id == id).map(|open| {
            let preview = open.end_preview();
            let replaced = !open.storage_lost
                && open.fingerprint.check(&open.path) == FingerprintCheck::Replaced;
            (preview, open.path.clone(), open.lock_settings.idle_minutes, replaced)
        });
    if let Some((preview, path, idle_minutes, replaced)) = leaving {
        drop(preview);
        if !replaced {
            let events = session.events();
            if is_lock(reason) {
                events.notice(ChooserNotice::Closed {
                    reason,
                    database_path: path.to_string_lossy().into_owned(),
                    idle_minutes: (reason == CloseReason::Idle).then_some(idle_minutes),
                });
                // An immediate close that stopped it too says so itself.
                let reported = session
                    .closing()
                    .immediate
                    .as_ref()
                    .is_some_and(|close| close.stopped.is_some());
                if let Some(work) = stopped_before.or(stopped).filter(|op| {
                    matches!(
                        op.kind(),
                        OperationKind::CheckImport
                            | OperationKind::PassphraseChange
                            | OperationKind::MakeLinkedCopy
                            | OperationKind::Restore
                    ) && !op.is_replacing()
                }) && !reported
                {
                    let by_lock = reason != CloseReason::Sleep;
                    events.notice(stopped_notice(&path, &work, by_lock));
                }
            }
            events.emit("session:closing", json!({ "reason": reason, "sessionId": id }));
        }
    }
    // 042 FR-011: this copy's changes go to the exchange folder while the
    // connection is open. Sleep and shutdown do no slow work.
    if !matches!(reason, CloseReason::Sleep | CloseReason::Shutdown) {
        crate::commands::linked_copies::ops::send_at_close(session, id);
    }
    let Some(mut open) = session.take(id) else {
        finish_closing(session);
        return Err(CommandError::database_closed());
    };
    let session_id = open.session_id;
    // A comparison's scratch copy is deleted before anything else of the close
    // (042 FR-025).
    open.exchange.compare = None;
    if matches!(reason, CloseReason::LockedByUser | CloseReason::Idle | CloseReason::ScreenLocked) {
        session.keep_restore_notes(&open);
    }
    // Unsaved input was kept by a lock, or dealt with by the user.
    open.staged_draft = None;
    // Nor does a preview opened while the changes were sent outlast this.
    drop(open.end_preview());
    // Backups open to restore records from go with it, not after its backup
    // (031 FR-029).
    drop(open.restore_sources.take_all());
    let check = if open.storage_lost {
        FingerprintCheck::Unreachable
    } else {
        open.fingerprint.check(&open.path)
    };
    if check == FingerprintCheck::Replaced {
        close_taken_over(session, open);
        finish_closing(session);
        return Ok(CloseOutcome::backup(BackupOutcome::NotAttempted));
    }
    let events = session.events();

    // A sleep or a shutdown never starts a rebuild.
    let (rebuilt, unwanted) = if matches!(reason, CloseReason::Sleep | CloseReason::Shutdown) {
        (None, None)
    } else {
        let backup_folder = || {
            let plan = backup_plan(machine, &open, &session.clock().now()).ok()?;
            (plan.due == Due::Yes).then_some(plan.folder)
        };
        match rebuild::prepare(session, &open, check == FingerprintCheck::Same, backup_folder) {
            Ok(new) => (new, None),
            Err(new) => (None, Some(new)),
        }
    };
    // The file as this close leaves it, for the replacement to check.
    let mut ours = None;

    let outcome = if check == FingerprintCheck::Unreachable {
        backup_failed(session, &open, BackupFailureReason::DatabaseUnreachable)
    } else {
        let now = session.clock().now();
        let source = if rebuilt.is_some() { services_rebuild::COPY_C } else { c"main" };
        let outcome = backup_at_close(session, machine, &open, now.clone(), source);
        if session.closing().immediate.is_some() {
            // A sleep or shutdown stopped the backup: the rest of the close
            // is immediate, and was already announced.
            finish_immediately(session, machine, open);
            if let Some(new) = rebuilt.or(unwanted) {
                services_rebuild::remove_copy(&new);
            }
            finish_closing(session);
            return Ok(outcome);
        }
        // Housekeeping, in one transaction: the backup record when a backup
        // was made, and this computer no longer having the database open.
        // The same in the new copy, which is about to become the file.
        let made = (outcome.backup == BackupOutcome::Made).then(|| backups::utc_text(&now));
        let unchanged = open.fingerprint.check(&open.path) == FingerprintCheck::Same;
        let finished = finish_record(&open, "main", made.as_deref());
        if rebuilt.is_some() {
            let copy_finished = finish_record(&open, services_rebuild::COPY, made.as_deref())
                .and_then(|()| services_rebuild::detach(&open.conn));
            match copy_finished {
                Ok(()) => {
                    ours = FileFingerprint::capture(&open.path).ok().filter(|_| unchanged);
                }
                Err(err) => log::error!(
                    "could not finish the new copy of {}: {}",
                    crate::logging::place(&open.path),
                    crate::logging::db_error(&err)
                ),
            }
        }
        if let Err(err) = finished {
            log::error!(
                "could not finish closing {}: {}",
                crate::logging::place(&open.path),
                crate::logging::db_error(&err)
            );
        }
        outcome
    };
    let path = open.path.clone();
    drop(open);
    // The connection is closed, so the new copy can take the file's place.
    if let Some(new) = rebuilt {
        rebuild::replace(session, &path, &new, ours);
    }
    session.clear_opened_documents();
    session.set_last_closed(&path);
    leave(machine, &path, check == FingerprintCheck::Same);

    // A sleep that came after the backup has already announced the close.
    if !finish_closing(session) {
        events.emit(
            "session:closed",
            json!({
                "reason": reason,
                "databasePath": path.to_string_lossy(),
                "outcome": outcome,
                "sessionId": session_id,
            }),
        );
    }
    Ok(outcome)
}

/// This computer no longer has the database in `schema` open, and, when the
/// close made a backup at `made`, its changes are no longer waiting for one.
fn finish_record(open: &OpenDatabase, schema: &str, made: Option<&str>) -> rusqlite::Result<()> {
    let tx = open.conn.unchecked_transaction()?;
    if let Some(made) = made {
        tx.execute(
            &format!("UPDATE {schema}.app_state SET changes_waiting = 0, last_backup_at = ?1"),
            [made],
        )?;
    }
    tx.execute(
        &format!(
            "UPDATE {schema}.app_state
             SET open_machine_id = NULL, open_machine_name = NULL, open_since = NULL"
        ),
        [],
    )?;
    tx.commit()
}

/// The locks (003 FR-033).
fn is_lock(reason: CloseReason) -> bool {
    matches!(
        reason,
        CloseReason::LockedByUser
            | CloseReason::Idle
            | CloseReason::ScreenLocked
            | CloseReason::Sleep
    )
}

/// A normal close has finished, one way or another. An immediate close
/// that began meanwhile has nothing left to do but report the operation it
/// stopped. Returns whether one had begun.
fn finish_closing(session: &Session) -> bool {
    let began = report_stopped(session);
    {
        let mut closing = session.closing();
        closing.normal = None;
        closing.normal_id = SessionId::NONE;
        closing.immediate = None;
        closing.quitting = false;
    }
    session.closing_changed();
    began
}

/// Locks the open database (003 FR-033, FR-035, FR-039): `draft`, the form's
/// unsaved input at this moment, is kept as pending changes inside the
/// database, then the normal close runs with `reason`, making a backup if
/// one is due. No confirmation is asked. If the draft can't be kept, the
/// lock still goes ahead and the chooser says the changes were lost.
///
/// Only the session `id` is locked, and only it gets the draft: a late lock
/// (the session ended, or another is open) is `DATABASE_CLOSED` with
/// nothing written and nothing closed (008 research.md §2).
pub fn lock(
    session: &Session,
    id: SessionId,
    machine: &MachineSettings,
    reason: CloseReason,
    draft: Option<Draft>,
) -> Result<CloseOutcome, CommandError> {
    lock_after(session, id, machine, reason, draft, None)
}

/// [`lock`], told of the operation already stopped to read the draft.
fn lock_after(
    session: &Session,
    id: SessionId,
    machine: &MachineSettings,
    reason: CloseReason,
    draft: Option<Draft>,
    mut stopped: Option<StoppedOperation>,
) -> Result<CloseOutcome, CommandError> {
    log::debug!("locking the database: {reason:?}");
    if let Some(draft) = draft {
        if session.current_id() == id {
            // The draft's write waits for what holds the session (037 FR-013).
            stopped = session.operations().stop_with_session().or(stopped);
        }
        let saved_at = backups::utc_text(&session.clock().now());
        let kept = session.write_housekeeping(id, |conn| {
            pending::write_pending(conn, Some(&draft), false, &saved_at)
        });
        match kept {
            Ok(()) => {}
            // Taken over by another computer: closed already.
            Err(err) if err.code == "DATABASE_TAKEN_OVER" => {
                return Ok(CloseOutcome::backup(BackupOutcome::NotAttempted));
            }
            // Not the open session (any more): not this lock's to make.
            Err(err) if err.code == "DATABASE_CLOSED" => return Err(err),
            Err(err) => {
                log::error!("could not keep the unsaved changes at a lock: {}", err.code);
                if let Some(path) = session.open_path() {
                    session.events().notice(ChooserNotice::PendingChangesLost {
                        database_path: path.to_string_lossy().into_owned(),
                    });
                }
            }
        }
    }
    close_after(session, id, machine, reason, stopped)
}

/// Locks with the draft the frontend last staged: the idle lock and the
/// lock at screen lock, which the backend starts on its own (003 research.md
/// §16).
pub fn lock_with_staged(
    session: &Session,
    machine: &MachineSettings,
    reason: CloseReason,
) -> Result<CloseOutcome, CommandError> {
    // Whatever is open: the backend starts this lock on its own.
    let id = session.current_id();
    // Reading the draft waits for what holds the session (037 FR-013).
    let stopped = session.operations().stop_with_session();
    let draft = session.inspect_mut(id, |open| Ok(open.staged_draft.take()))?;
    lock_after(session, id, machine, reason, draft, stopped)
}

/// The immediate close, at sleep or shutdown (003 FR-037, FR-039; 003 data-model.md
/// "Closing(immediate)"), strictly in this order:
/// 1. stop any running operation, and tell the frontend, which drops the
///    collection from the screen;
/// 2. keep the staged draft as pending changes, clearing the open marker in
///    the same write (the marker alone with no draft);
/// 3. close the connection, clearing the key and collection data from
///    memory;
/// 4. delete decrypted document copies;
/// 5. remove the stopped operation's partial files. Each operation removes
///    its own as it unwinds, and this waits for it to have done so, to say
///    in the chooser how far it got.
///
/// It never makes a backup. A close already under way, whatever its reason,
/// is taken over: its backup is stopped and it finishes from step 2. Returns
/// once the close has finished, or after a few seconds, whatever is left then
/// being finished on waking.
pub fn close_immediate(session: &Session, machine: &MachineSettings, reason: CloseReason) {
    if begin_immediate(session, reason) {
        complete_immediate(session, machine);
    }
    session.wait_closed(IMMEDIATE_WAIT);
}

/// Step 1 of [`close_immediate`]. The session is taken only after stopping
/// the operation, so a running copy lets go of it. From here on no command
/// reaches the database. Returns whether there was anything to close.
pub fn begin_immediate(session: &Session, reason: CloseReason) -> bool {
    log::debug!("closing at once: {reason:?}");
    let (path, session_id, lock_announced, stopped) = {
        let mut closing = session.closing();
        // Under this lock, so an operation registered after the stop finds the
        // immediate close set below.
        let stopped = session.operations().stop();
        if let Some(send) = &closing.send {
            send.canceled.store(true, Ordering::SeqCst);
            send.interrupt.interrupt();
        }
        if closing.immediate.is_some() {
            return true;
        }
        // A close under way has said so already if it is a lock.
        let lock_announced = closing.normal.is_some();
        let Some(path) = closing.normal.clone().or_else(|| session.open_path()) else {
            return false;
        };
        let session_id =
            if closing.normal.is_some() { closing.normal_id } else { session.current_id() };
        closing.immediate = Some(ImmediateClose {
            path: path.clone(),
            stopped: stopped.clone(),
            completing: false,
        });
        (path, session_id, lock_announced, stopped)
    };
    session.set_last_closed(&path);
    // Before `session:closed`, which is when the frontend drops the
    // collection: the preview goes first, without waiting for the rest of
    // the close (007 FR-014).
    session.end_preview();
    let events = session.events();
    if is_lock(reason) && !lock_announced {
        events.notice(ChooserNotice::Closed {
            reason,
            database_path: path.to_string_lossy().into_owned(),
            idle_minutes: None,
        });
    }
    let mut closed = json!({
        "reason": reason,
        "databasePath": path.to_string_lossy(),
        "sessionId": session_id,
    });
    if let Some(stopped) = &stopped {
        closed["stoppedOperation"] = json!(stopped.kind());
    }
    events.emit("session:closed", closed);
    true
}

/// Steps 2 to 5 of an immediate close that has begun, unless a normal close
/// under way will finish them, or another thread is already doing so.
fn complete_immediate(session: &Session, machine: &MachineSettings) {
    {
        let mut closing = session.closing();
        let normal_under_way = closing.normal.is_some();
        let Some(immediate) = closing.immediate.as_mut() else { return };
        if immediate.completing || normal_under_way {
            return;
        }
        immediate.completing = true;
    }
    let (open, ended) = {
        let mut slot = session.hold_for_close();
        (slot.take(), session.current_id())
    };
    session.forget_open_if(ended);
    if let Some(open) = open {
        // A sleep or shutdown: a lock, as far as the restore's notes go (#240).
        session.keep_restore_notes(&open);
        finish_immediately(session, machine, open);
    }
    report_stopped(session);
    session.closing().immediate = None;
    session.closing_changed();
}

/// Steps 2 to 4 of an immediate close, for the database it took. Nothing is
/// written to a file that can't be reached or that another computer has
/// taken over.
fn finish_immediately(session: &Session, machine: &MachineSettings, mut open: OpenDatabase) {
    let draft = open.staged_draft.take();
    let writable =
        !open.storage_lost && open.fingerprint.check(&open.path) == FingerprintCheck::Same;
    let kept = if writable {
        let saved_at = backups::utc_text(&session.clock().now());
        pending::write_pending(&open.conn, draft.as_ref(), true, &saved_at).map_err(|err| {
            log::error!(
                "could not keep the unsaved changes of {}: {}",
                crate::logging::place(&open.path),
                err.code
            )
        })
    } else {
        Err(())
    };
    if kept.is_err() && draft.is_some() {
        session.events().notice(ChooserNotice::PendingChangesLost {
            database_path: open.path.to_string_lossy().into_owned(),
        });
    }
    let path = open.path.clone();
    drop(open);
    session.clear_opened_documents();
    session.set_last_closed(&path);
    // Last, after everything that clears the collection away (003 FR-037).
    leave(machine, &path, writable);
}

/// Records how this computer left the file at `path` (003 FR-040): its
/// modification time once the connection has closed, or unknown when the
/// file was out of reach or another computer had replaced it, so that a
/// change made there is never taken for this computer's own.
fn leave(machine: &MachineSettings, path: &Path, reachable_and_ours: bool) {
    let modified = if reachable_and_ours { machine_settings::modified_at(path) } else { None };
    machine.set_left_modified(path, modified);
}

/// Step 5 of an immediate close, if one has begun: waits for the operation
/// it stopped to unwind, removing its partial files, then tells the chooser
/// which it was and how far it got (003 FR-037). The close counts as under way
/// until then. Returns whether an immediate close had begun.
fn report_stopped(session: &Session) -> bool {
    let (path, stopped) = match &session.closing().immediate {
        Some(immediate) => (immediate.path.clone(), immediate.stopped.clone()),
        None => return false,
    };
    // A stopped rebuild is silent: it stays due, and the close goes on.
    let Some(stopped) = stopped.filter(|stopped| stopped.kind() != OperationKind::Rebuild) else {
        return true;
    };
    if !session.operations().wait_ended(&stopped, IMMEDIATE_WAIT) {
        log::warn!("the stopped {} is still unwinding", stopped.kind().as_str());
    }
    // A stopped exchange is waited for but not reported: its changes stay
    // waiting. Nor is work past its last check for a stop, which finishes.
    if stopped.kind() != OperationKind::Exchange && !stopped.is_replacing() {
        session.events().notice(stopped_notice(&path, &stopped, false));
    }
    true
}

fn stopped_notice(path: &Path, stopped: &StoppedOperation, by_lock: bool) -> ChooserNotice {
    let kind = stopped.kind();
    ChooserNotice::OperationStopped {
        database_path: path.to_string_lossy().into_owned(),
        operation: kind,
        imported_count: (kind == OperationKind::Import).then(|| stopped.done()),
        deleted_count: (kind == OperationKind::DeleteBackups).then(|| stopped.done()),
        undecided_count: Some(stopped.undecided()).filter(|n| *n > 0),
        unmounted_count: Some(stopped.unmounted()).filter(|n| *n > 0),
        left_behind_count: (kind == OperationKind::MoveBackups).then(|| stopped.done()),
        folder: (kind == OperationKind::MoveBackups).then(|| stopped.folder()).flatten(),
        by_lock: (by_lock
            && matches!(kind, OperationKind::PassphraseChange | OperationKind::Restore))
        .then_some(true),
    }
}

/// Finishes, on waking, whatever an immediate close did not get to before
/// the computer slept: steps 1 to 3 before any command is accepted, then
/// the rest (003 FR-037). A sleep the OS gave no usable notice of is only
/// noticed now, and does now what [`will_sleep`] does (003 research.md §14,
/// 043 FR-005).
pub fn finish_on_wake(session: &Session, machine: &MachineSettings) {
    log::debug!("the computer woke");
    session.note_lock(CloseReason::Sleep);
    // However the sleep was noticed, its dialogs go and a passphrase kept for
    // a restore is wiped, as `will_sleep` does (amended 2026-11-04).
    session.prompts().dismiss_all();
    session.drop_backup_check();
    session.close_restore_sources("sleep");
    // As `will_sleep`: a waiting upgrade question goes. Dropped before the
    // running operation is read below, so an upgrade chosen first is by then
    // registered, and stopped.
    session.events().emit("system:clear-passphrase-fields", json!({}));
    session.drop_awaiting_upgrade();
    complete_immediate(session, machine);
    session.wait_closed(IMMEDIATE_WAIT);
    // Read before whether a database is open: an upgrade that ends between the
    // two has installed one.
    let upgrading = session.operations().running_kind() == Some(OperationKind::Upgrade);
    // The lock at sleep can't be turned off (043 FR-005). Without asking the
    // session, which would wait for an export (037 FR-013).
    if upgrading || session.idle().settings().is_some() && session.current_id() != SessionId::NONE {
        close_immediate(session, machine, CloseReason::Sleep);
    } else {
        session.operations().stop_with_session();
    }
}

/// The computer is going to sleep (003 FR-007, FR-037): passphrase fields
/// clear whatever else happens; a close under way becomes immediate; and
/// an open database locks at once (043 FR-005).
pub fn will_sleep(session: &Session, machine: &MachineSettings) {
    log::debug!("the computer is going to sleep");
    session.note_lock(CloseReason::Sleep);
    session.events().emit("system:clear-passphrase-fields", json!({}));
    // A passphrase dialog is emptied and taken down, and a passphrase kept
    // for a restore's confirmation is wiped (amended 2026-11-04).
    session.prompts().dismiss_all();
    session.drop_backup_check();
    session.close_restore_sources("sleep");
    // A database waiting for its upgrade is dropped, which also closes the
    // question in the chooser (009 research.md §4).
    session.drop_awaiting_upgrade();
    let closing = {
        let closing = session.closing();
        closing.normal.is_some() || closing.immediate.is_some()
    };
    // The backup before an upgrade is stopped, as any operation is.
    let upgrading = session.operations().running_kind() == Some(OperationKind::Upgrade);
    if closing || session.idle().settings().is_some() || upgrading {
        close_immediate(session, machine, CloseReason::Sleep);
    } else {
        // An export (037 FR-013) or an import's check (032 FR-016) stops at every sleep.
        session.operations().stop_with_session();
    }
}

/// The screen locked (003 FR-007, FR-038): passphrase fields clear, and with
/// the option on, the open database locks as a normal close.
pub fn screen_locked(session: &Session, machine: &MachineSettings) {
    log::debug!("the screen locked");
    session.note_lock(CloseReason::ScreenLocked);
    session.events().emit("system:clear-passphrase-fields", json!({}));
    session.prompts().dismiss_all();
    session.drop_backup_check();
    session.close_restore_sources("screen-lock");
    session.drop_awaiting_upgrade();
    // An upgrade at work has no open database to lock. It stops nothing and
    // decides at its end whether to open (009 research.md §5).
    session.note_screen_lock_for_upgrade();
    if machine.lock_settings().on_screen_lock {
        // Refused only when nothing is open any more.
        lock_with_staged(session, machine, CloseReason::ScreenLocked).ok();
    } else {
        // The database stays open, but the check's source is closing (031 FR-029).
        session.operations().stop_kind(OperationKind::CheckImport);
    }
}

/// The OS is shutting down or ending the application (003 FR-039): pending
/// changes are kept before the key is cleared and document copies are
/// deleted, and no backup is made.
pub fn will_shut_down(session: &Session, machine: &MachineSettings) {
    log::debug!("the OS is shutting down or ending the app");
    // An upgrade's backup is stopped by the immediate close below, as any
    // operation is.
    session.drop_awaiting_upgrade();
    session.prompts().dismiss_all();
    session.drop_backup_check();
    session.close_restore_sources("closed");
    session.operations().set_exiting();
    close_around_restores(session, || close_immediate(session, machine, CloseReason::Shutdown));
    wait_export_removed(session);
}

/// One tick of the linked copies' timers (042 research.md §3): the quiet
/// stretch after a save and a new file in the exchange folder. Returns the
/// cycle it ran, if any.
pub fn exchange_tick(
    session: &Session,
    _machine: &MachineSettings,
) -> Option<crate::commands::linked_copies::Outcome> {
    crate::commands::linked_copies::ops::tick(session)
}

/// One tick of the idle lock (003 FR-034, research.md §15): locks once the idle
/// duration has passed since the last input. Returns whether it locked.
pub fn idle_tick(session: &Session, machine: &MachineSettings) -> bool {
    // An upgrade question left unanswered for the idle time is dismissed as
    // Cancel; the chooser closes its dialog (009 FR-010).
    let limit = session.idle().duration(machine.lock_settings().idle_minutes);
    if session.drop_unanswered_upgrade(limit) {
        session.events().emit("system:clear-passphrase-fields", json!({}));
    }
    // An exchange of changes, or a linked copy being made, is no reason to
    // hold off the lock (042): a lock stops it.
    let running = session.operations().running_kind().is_some_and(|kind| {
        !matches!(kind, OperationKind::Exchange | OperationKind::MakeLinkedCopy)
    });
    if !session.idle().tick(session.clock().now().timestamp(), running) {
        return false;
    }
    // Which sends the page of a restore that stepped away to the chooser.
    let away = session.is_away();
    session.note_lock(CloseReason::Idle);
    if away {
        return true;
    }
    lock_with_staged(session, machine, CloseReason::Idle).is_ok()
}

/// Whether a close's backup is due (003 FR-025), where it goes and how many
/// are kept there.
struct BackupPlan {
    due: Due,
    folder: PathBuf,
    /// The folder is the default one, made if missing.
    make_folder: bool,
    keep: i64,
}

fn backup_plan(
    machine: &MachineSettings,
    open: &OpenDatabase,
    now: &jiff::ZonedDateTime,
) -> rusqlite::Result<BackupPlan> {
    let (changes_waiting, last_backup_at, enabled, keep, location) = open.conn.query_row(
        "SELECT a.changes_waiting, a.last_backup_at, s.backups_enabled, s.backup_keep_count,
                s.backup_location
         FROM app_state a, collection_settings s",
        [],
        |row| {
            Ok((
                row.get::<_, bool>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, bool>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        },
    )?;
    let location = machine.backup_location(&open.database_id, &location);
    let folder = backups::resolve_folder(&open.path, location);
    let kept_from = |today| backups::has_backup_made_on(&folder, &open.database_id, today);
    let due = backups::is_due(enabled, changes_waiting, last_backup_at.as_deref(), now, kept_from);
    Ok(BackupPlan { due, make_folder: location == "default", folder, keep })
}

/// The backup step of a normal close (003 FR-025, FR-027): made only when due,
/// reporting `backup:progress`, and skippable through the operations
/// registry. A failure is reported in the chooser and leaves the changes
/// waiting for the next close.
fn backup_at_close(
    session: &Session,
    machine: &MachineSettings,
    open: &OpenDatabase,
    now: jiff::ZonedDateTime,
    source: &CStr,
) -> CloseOutcome {
    log::debug!("deciding on a backup at close");
    // A sleep or shutdown came first: it starts no backup (003 FR-037).
    if session.closing_immediately() {
        return CloseOutcome::backup(BackupOutcome::Skipped);
    }
    let plan = match backup_plan(machine, open, &now) {
        Ok(plan) => plan,
        Err(err) => {
            log::error!(
                "could not read the backup record of {}: {}",
                crate::logging::place(&open.path),
                crate::logging::db_error(&err)
            );
            return backup_failed(session, open, BackupFailureReason::Io);
        }
    };
    match plan.due {
        Due::Off => return CloseOutcome::backup(BackupOutcome::Off),
        Due::NothingChanged => return CloseOutcome::backup(BackupOutcome::NotDue),
        Due::AlreadyToday => return CloseOutcome::backup(BackupOutcome::AlreadyToday),
        Due::Yes => {}
    }
    let Ok(operation) = session.operations().begin(OperationKind::Backup, None) else {
        log::error!(
            "another operation was running at the close of {}",
            crate::logging::place(&open.path)
        );
        return backup_failed(session, open, BackupFailureReason::Io);
    };
    // A quit also stops a backup of the rebuilt copy, so the copy is removed
    // before the app exits.
    let from_copy = source == services_rebuild::COPY_C;
    let events = session.events();
    let mut progress = |processed: u64, total: u64| {
        events.emit(
            "backup:progress",
            json!({
                "processed": processed,
                "total": total,
                "showNow": backups::shows_progress_at_once(total),
            }),
        );
    };
    let made = backups::make_backup_of(
        machine,
        source,
        BackupJob {
            conn: &open.conn,
            database_path: &open.path,
            name: &open.name,
            database_id: &open.database_id,
            folder: &plan.folder,
            reach: session.reach(),
            need: Need::BackupFolder,
            make_folder: plan.make_folder,
            now,
            kind: BackupKind::Regular,
            cancel: &|| operation.is_canceled() || (from_copy && session.abandons_rebuild()),
            progress: &mut progress,
        },
    );
    match made {
        Ok(_) => {
            let keep = usize::try_from(plan.keep).unwrap_or(1);
            backups::rotate(machine, &open.path, &plan.folder, &open.database_id, keep, None);
            CloseOutcome::backup(BackupOutcome::Made)
        }
        Err(BackupFailure::Stopped) => CloseOutcome::backup(BackupOutcome::Skipped),
        Err(failure) => {
            let reason = failure.reason().unwrap_or(BackupFailureReason::Io);
            backup_failed(session, open, reason)
        }
    }
}

/// A backup that could not be made: the chooser says so, with the reason
/// (003 FR-027), and the changes stay waiting.
fn backup_failed(
    session: &Session,
    open: &OpenDatabase,
    reason: BackupFailureReason,
) -> CloseOutcome {
    session.events().notice(ChooserNotice::BackupFailed {
        database_path: open.path.to_string_lossy().into_owned(),
        reason,
    });
    CloseOutcome { backup: BackupOutcome::Failed, failure_reason: Some(reason) }
}

/// Another computer has taken the database over (003 FR-032): tell the user,
/// then let go of it without writing anything more, so no backup and no
/// marker clear. The frontend is told first, so it drops the collection
/// view before anything else happens.
pub(crate) fn close_taken_over(session: &SessionInner, mut open: OpenDatabase) {
    drop(open.end_preview());
    log::warn!("{} was taken over by another computer", crate::logging::place(&open.path));
    let path = open.path.to_string_lossy().into_owned();
    let events = session.events();
    events.notice(ChooserNotice::TakenOver { database_path: path.clone() });
    events.emit(
        "session:closed",
        json!({
            "reason": CloseReason::TakenOver,
            "databasePath": path,
            "sessionId": open.session_id,
        }),
    );
    session.set_last_closed(&open.path);
    session.forget_open_if(open.session_id);
    drop(open);
    session.clear_opened_documents();
}
