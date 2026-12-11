//! Rewriting a database so nothing deleted is left in it (#417): the copy a
//! close or lock makes after a delete (`session::rebuild`), and the one-time
//! switch of an older database to incremental reclaim. A new file holds only
//! what is live; a delete's `secure_delete` and `incremental_vacuum` can leave
//! old copies of rows in the unused space of pages SQLite rearranged.

use std::collections::BTreeMap;
use std::ffi::{CStr, OsString};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rusqlite::{Connection, ffi};

use crate::db::cipher;
use crate::services::{disk_space, file_swap, secure_delete};

/// The schema name the copy is attached under.
pub const COPY: &str = "fresh";

/// [`COPY`], for SQLite's C interface.
pub const COPY_C: &CStr = c"fresh";

/// How often a rewrite's progress is read.
const POLL_EVERY: Duration = Duration::from_millis(100);

/// Removes a copy that isn't wanted, and the journal checking it may leave.
pub fn remove_copy(new: &Path) {
    if let Err(err) = secure_delete::secure_delete_file(new)
        && err.kind() != io::ErrorKind::NotFound
    {
        log::warn!("could not remove {}: {err}", crate::logging::place(new));
    }
    let mut journal = new.as_os_str().to_owned();
    journal.push("-journal");
    let _ = fs::remove_file(journal);
}

/// Attaches the file at `copy` to `conn`. With no `KEY` clause SQLCipher keys
/// it as the main database, salt included, so the backend needs no passphrase
/// and the copy opens with the database's own.
pub fn attach(conn: &Connection, copy: &Path) -> rusqlite::Result<()> {
    let copy = copy.to_str().ok_or_else(|| rusqlite::Error::InvalidPath(copy.to_owned()))?;
    conn.execute("ATTACH DATABASE ?1 AS fresh", [copy])?;
    cipher::apply_cipher_settings(conn, COPY)
}

pub fn detach(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute("DETACH DATABASE fresh", []).map(|_| ())
}

/// Writes the database open on `conn` to the file `to`, which is empty or not
/// there yet: keyed as it is, with incremental reclaim on and no rebuild due.
pub fn write_copy(conn: &Connection, to: &Path) -> rusqlite::Result<()> {
    attach(conn, to)?;
    let copied = conn
        .execute_batch("PRAGMA fresh.auto_vacuum = 2")
        .and_then(|()| conn.query_row("SELECT sqlcipher_export('fresh')", [], |_| Ok(())))
        .and_then(|()| conn.execute_batch("UPDATE fresh.app_state SET rebuild_due = 0"));
    let detached = detach(conn);
    copied.and(detached)
}

/// Whether the copy at `copy` is sound and complete: every page
/// authenticates, SQLite's check passes, and every table has as many rows as
/// the database on `conn`, which is idle meanwhile. `stopped` is asked between
/// those steps, and `true` gives up with `false`.
pub fn is_sound_copy(
    conn: &Connection,
    copy: &Path,
    stopped: &dyn Fn() -> bool,
) -> rusqlite::Result<bool> {
    attach(conn, copy)?;
    let sound = (|| {
        // It returns a row for each page that fails, and none when all pass.
        let page_failed =
            conn.prepare("PRAGMA fresh.cipher_integrity_check")?.query([])?.next()?.is_some();
        if stopped() {
            return Ok(false);
        }
        let integrity: String =
            conn.query_row("PRAGMA fresh.integrity_check", [], |row| row.get(0))?;
        if stopped() {
            return Ok(false);
        }
        let found = row_counts(conn, COPY)?;
        if stopped() {
            return Ok(false);
        }
        Ok(!page_failed && integrity == "ok" && found == row_counts(conn, "main")?)
    })();
    let detached = detach(conn);
    sound.and_then(|sound| detached.map(|()| sound))
}

/// The row count of every table in `schema`, the search index's shadow tables
/// included. The index itself is left out: counting an external-content FTS5
/// table reads its content table.
pub fn row_counts(conn: &Connection, schema: &str) -> rusqlite::Result<BTreeMap<String, i64>> {
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM pragma_table_list WHERE schema = ?1 AND type IN ('table', 'shadow')",
        )?
        .query_map([schema], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    tables
        .into_iter()
        .map(|table| {
            let quoted = table.replace('"', "\"\"");
            let count = conn.query_row(
                &format!("SELECT count(*) FROM {schema}.\"{quoted}\""),
                [],
                |row| row.get(0),
            )?;
            Ok((table, count))
        })
        .collect()
}

/// The bytes the database on `conn` takes: its pages.
pub fn database_len(conn: &Connection) -> rusqlite::Result<u64> {
    let len: i64 = conn.query_row(
        "SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()",
        [],
        |row| row.get(0),
    )?;
    Ok(u64::try_from(len).unwrap_or(0))
}

/// Runs `work` while another thread calls `tick` every [`POLL_EVERY`].
pub fn watched<T>(mut tick: impl FnMut() + Send, work: impl FnOnce() -> T) -> T {
    let (finished, wait) = mpsc::channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            while let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(POLL_EVERY) {
                tick();
            }
        });
        let done = work();
        drop(finished);
        done
    })
}

/// Switches the database on `conn`, at `path`, to incremental reclaim, if it
/// isn't yet, by rebuilding it in place (`VACUUM`), which needs no passphrase
/// to reopen it. SQLite builds the new database in memory, then writes it back
/// with the old pages in the journal: `progress` hears the first from SQLite's
/// memory use and the second from the journal's size, each as long as the
/// database. The rewrite can't be stopped once under way.
pub fn switch_in_place(
    conn: &Connection,
    path: &Path,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> rusqlite::Result<()> {
    let mode: i64 = conn.query_row("PRAGMA auto_vacuum", [], |row| row.get(0))?;
    if mode == 2 {
        return Ok(());
    }
    // SQLite writes beside the file a link leads to, except on Windows, where
    // it does not follow the link.
    let path = &if cfg!(windows) { path.to_owned() } else { file_swap::target_of(path) };
    let len = database_len(conn)?;
    let folder = path.parent().unwrap_or(Path::new(""));
    if disk_space::check_room_for_copy(len, folder).is_err() {
        log::error!("no room to rewrite {}", crate::logging::place(path));
        return Err(rusqlite::Error::SqliteFailure(ffi::Error::new(ffi::SQLITE_FULL), None));
    }
    let total = len * 2;
    progress(0, total);
    let mut journal = OsString::from(path);
    journal.push("-journal");
    let before = memory_used();
    let mut done = 0;
    let rewritten = {
        let progress = &mut *progress;
        watched(
            move || {
                let written = match fs::metadata(&journal) {
                    Ok(meta) if meta.len() > 0 => len + meta.len().min(len),
                    Ok(_) => memory_used().saturating_sub(before).min(len),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {
                        memory_used().saturating_sub(before).min(len)
                    }
                    Err(_) => 0,
                };
                // The bar never goes back.
                if written > done {
                    done = written;
                    progress(done, total);
                }
            },
            || conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM"),
        )
    };
    rewritten?;
    progress(total, total);
    Ok(())
}

/// The bytes SQLite holds now, for every connection in the process.
fn memory_used() -> u64 {
    // SAFETY: takes no argument and only reads SQLite's own counter.
    u64::try_from(unsafe { ffi::sqlite3_memory_used() }).unwrap_or(0)
}
