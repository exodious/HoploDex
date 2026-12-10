//! The rebuild a close or lock makes after a delete (#417): a new copy of the
//! database is written and checked while the old file is still open, the
//! close's backup is made from it, and it replaces the file once the
//! connection is closed, as a passphrase change does with the same key
//! (`services::file_swap`).
//!
//! By then the session holds no database, so no command reaches it. A sleep,
//! a shutdown or a quit abandons the rebuild: the copy is removed, the file is
//! as it was and the rebuild stays due. The key stays in memory until the
//! close ends.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::models::database::{ChooserNotice, OperationKind};
use crate::services::backups;
use crate::services::{disk_space, file_swap, rebuild, scratch, secure_delete};
use crate::session::fingerprint::{FileFingerprint, FingerprintCheck};
use crate::session::{OpenDatabase, Session};

/// The event a rebuild reports on: `{ phase, processed, total }`, the phases
/// `copying`, then `checking` and `replacing` with `total: 0`.
const EVENT: &str = "rebuild:progress";

fn emit(session: &Session, phase: &str, processed: u64, total: u64) {
    session.events().emit(EVENT, json!({ "phase": phase, "processed": processed, "total": total }));
}

/// The chooser says deleted items couldn't be cleared, and will be next time.
fn failed(session: &Session, path: &Path, disk_nearly_full: bool) {
    session.events().notice(ChooserNotice::RebuildFailed {
        database_path: path.to_string_lossy().into_owned(),
        disk_nearly_full,
    });
}

/// Writes and checks the new copy, if a rebuild is due, leaving it attached to
/// `open`'s connection as [`rebuild::COPY`]. `Ok(None)` when none is due, or
/// none could be made, and the close goes on with the file as it is. `Err` is
/// the copy a sleep or shutdown left, for the caller to [`remove`] once the
/// connection is closed, so that the key never waits on the overwrite.
///
/// `backup_folder` is where the close's backup goes, when one is due: on the
/// database's volume, there must be room for it and the copy together.
pub(crate) fn prepare(
    session: &Session,
    open: &OpenDatabase,
    reachable: bool,
    backup_folder: impl FnOnce() -> Option<PathBuf>,
) -> Result<Option<PathBuf>, PathBuf> {
    let due: rusqlite::Result<bool> =
        open.conn.query_row("SELECT rebuild_due FROM app_state", [], |row| row.get(0));
    match due {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(err) => {
            log::error!(
                "could not read whether a rebuild is due: {}",
                crate::logging::db_error(&err)
            );
            return Ok(None);
        }
    }
    if session.abandons_rebuild() {
        return Ok(None);
    }
    if !reachable {
        failed(session, &open.path, false);
        return Ok(None);
    }
    let folder = open.path.parent().unwrap_or(Path::new(""));
    // A length that can't be read fails the copy below.
    let total = rebuild::database_len(&open.conn).unwrap_or(0);
    let backup_folder = backup_folder();
    let mut copies = vec![(folder, total)];
    copies.extend(backup_folder.as_deref().map(|backup| (backup, total)));
    // A backup on another volume that is short of room is the backup's to say.
    if let Err(short) = disk_space::check_room(&copies)
        && short.path == folder
    {
        log::warn!(
            "no room to rebuild {}: {} bytes free",
            crate::logging::place(&open.path),
            short.bytes_available
        );
        failed(session, &open.path, true);
        return Ok(None);
    }
    // Decrypted copies go before the rewrite, not after it.
    session.clear_opened_documents();
    let operation =
        session.operations().begin(OperationKind::Rebuild, Some(open.conn.get_interrupt_handle()));
    let Ok(operation) = operation else {
        log::error!("another operation was running at a close with a rebuild due");
        failed(session, &open.path, false);
        return Ok(None);
    };
    let abandoned = || operation.is_canceled() || session.abandons_rebuild();
    let new = file_swap::new_path(&open.path);
    let interrupt = open.conn.get_interrupt_handle();
    let mut unwanted = false;

    let made = (|| -> Result<(), String> {
        let db = |err: rusqlite::Error| crate::logging::db_error(&err).to_string();
        emit(session, "copying", 0, total);
        // Created exclusively (#63): what is already at that name is not ours.
        scratch::create(&new).map_err(|err| err.to_string())?;
        let prepared = (|| {
            backups::e2e_hold(&abandoned);
            if abandoned() {
                return Err("stopped".to_owned());
            }
            rebuild::watched(
                || {
                    // One that came between two statements was lost.
                    if abandoned() {
                        interrupt.interrupt();
                    }
                    let written = fs::metadata(&new).map_or(0, |meta| meta.len());
                    emit(session, "copying", written.min(total), total);
                },
                || rebuild::write_copy(&open.conn, &new),
            )
            .map_err(db)?;
            emit(session, "copying", total, total);
            emit(session, "checking", 0, 0);
            if abandoned() {
                return Err("stopped".to_owned());
            }
            if !rebuild::is_sound_copy(&open.conn, &new, &abandoned).map_err(db)? {
                return Err("the copy failed its checks".to_owned());
            }
            if abandoned() {
                return Err("stopped".to_owned());
            }
            rebuild::attach(&open.conn, &new).map_err(db)
        })();
        if prepared.is_err() {
            if session.closing_immediately() {
                unwanted = true;
            } else {
                remove(&new);
            }
        }
        prepared
    })();
    match made {
        Ok(()) => Ok(Some(new)),
        Err(why) => {
            // Stopped: the close says what stopped it, if anything does.
            if !abandoned() {
                log::error!("could not rebuild {}: {why}", crate::logging::place(&open.path));
                failed(session, &open.path, false);
            }
            if unwanted { Err(new) } else { Ok(None) }
        }
    }
}

/// Replaces the file at `path`, whose connection is closed, with the copy at
/// `new`, unless the rebuild is abandoned meanwhile or the file is no longer
/// as `ours` found it. `ours` is `None` for a copy that couldn't be finished.
pub(crate) fn replace(session: &Session, path: &Path, new: &Path, ours: Option<FileFingerprint>) {
    let still_ours = ours.is_some_and(|ours| ours.check(path) == FingerprintCheck::Same);
    if still_ours && !session.abandons_rebuild() {
        emit(session, "replacing", 0, 0);
    }
    if !still_ours || session.abandons_rebuild() {
        remove(new);
        if !session.abandons_rebuild() {
            failed(session, path, false);
        }
        return;
    }
    match file_swap::replace(path) {
        Ok(replaced) if !replaced.old_removed => {
            // Removed at the next open (`file_swap::remove_leftovers`).
            log::warn!(
                "the file replaced at {} could not be deleted yet",
                crate::logging::place(path)
            );
        }
        Ok(_) => {}
        Err(err) => {
            log::error!("could not replace {}: {}", crate::logging::place(path), err.code);
            failed(session, path, false);
        }
    }
}

/// Removes an unfinished or unwanted copy, and its journal.
pub(crate) fn remove(new: &Path) {
    if let Err(err) = secure_delete::secure_delete_file(new)
        && err.kind() != io::ErrorKind::NotFound
    {
        log::warn!("could not remove {}: {err}", crate::logging::place(new));
    }
    let mut journal = OsString::from(new);
    journal.push("-journal");
    let _ = fs::remove_file(journal);
}
