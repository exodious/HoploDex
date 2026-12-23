//! One backup opened for reading while the database is open (031 research.md
//! §1 to §3).
//!
//! The connection is read-only, hardened like every connection
//! ([`db::connect`]), left in SQLite's normal locking mode (the open
//! database's exclusive mode is its own), and `query_only`, so nothing run on
//! it can write. A rollback-journal file is read under shared locks that are
//! dropped after each statement, so another program can open the backup
//! between our reads and nothing here blocks it.
//!
//! A backup in an older layout is read through a copy: copied in chunks to a
//! new file in the app's cache folder, which is encrypted as the backup is,
//! then upgraded with the app's own steps and read as above. The copy is
//! securely deleted when the source closes ([`TempCopy`]'s `Drop`) and at the
//! next start ([`sweep`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OpenFlags};

use crate::commands::CommandError;
use crate::db::{self, OpenError, cipher};
use crate::models::restore::Origin;
use crate::services::backups::{self, CopyError};
use crate::services::passphrase::Passphrase;
use crate::services::{disk_space, scratch, secure_delete};
use crate::session::fingerprint::FileId;

/// The folder inside the app's cache folder where older-layout copies go.
pub const SCRATCH_DIR: &str = "restore-sources";

/// What the open of a source is doing, for the progress it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Copying,
    Checking,
    Upgrading,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Copying => "copying",
            Self::Checking => "checking",
            Self::Upgrading => "upgrading",
        }
    }
}

/// A temporary copy of a backup, which this process created and so may
/// delete: removed securely when dropped, with the journal checking it may
/// leave.
pub struct TempCopy {
    path: PathBuf,
}

impl TempCopy {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        remove(&self.path);
    }
}

fn remove(path: &Path) {
    #[cfg(feature = "upgrade-test-steps")]
    crate::db::upgrade::testing::scratch_delete(path);
    if let Err(err) = secure_delete::secure_delete_file(path)
        && err.kind() != io::ErrorKind::NotFound
    {
        log::warn!("could not remove a restore copy {}: {err}", crate::logging::place(path));
    }
    let mut journal = path.as_os_str().to_owned();
    journal.push("-journal");
    let _ = fs::remove_file(PathBuf::from(journal));
}

/// Removes every copy a run that was killed left behind. Only one copy of the
/// app runs, so at start-up each file in the folder is ours.
pub fn sweep(scratch: &Path) {
    let Ok(entries) = fs::read_dir(scratch) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if scratch::is_plain_file(&path) {
            remove(&path);
        }
    }
}

/// A backup opened for reading. Declared with the connection before its copy,
/// so the connection closes before the copy is deleted (Windows can't delete
/// an open file).
pub struct RestoreSource {
    conn: Connection,
    _temp: Option<TempCopy>,
    id: u64,
    file: FileId,
    made_at: Option<String>,
    size_bytes: u64,
    upgraded: bool,
    origin: Origin,
    name: String,
}

impl RestoreSource {
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// The file's name without its extension.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn is_file(&self, file: &FileId) -> bool {
        self.file == *file
    }

    /// When the backup was made, as `YYYY-MM-DDTHH:MM:SS`, from its stamp or
    /// its file name.
    pub fn made_at(&self) -> Option<&str> {
        self.made_at.as_deref()
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// It was read through a temporary upgraded copy.
    pub fn upgraded(&self) -> bool {
        self.upgraded
    }
}

/// A backup file that passed the checks that need no passphrase.
pub struct Candidate {
    backup: PathBuf,
    size_bytes: u64,
    /// The copy of an open that was stopped, for the caller to delete.
    stopped: Mutex<Option<TempCopy>>,
}

impl Candidate {
    /// Checks the file is there and a regular file, and is neither the open
    /// database itself nor another name for it. Only `stat`s the paths: closing
    /// any descriptor on the open database's file would drop its POSIX locks
    /// (031 research.md §3).
    pub fn check(backup: &Path, open_database: &Path) -> Result<Self, CommandError> {
        let meta = match fs::metadata(backup) {
            Ok(meta) if meta.is_file() => meta,
            _ => return Err(CommandError::not_found("That file is no longer there.")),
        };
        let file = FileId::of(backup).map_err(|_| CommandError::database_unreadable(backup))?;
        let own = FileId::of(open_database).ok();
        if backups::same_path(backup, open_database) || own.is_some_and(|own| own == file) {
            return Err(CommandError::validation(
                "That is the open database itself.",
                [("backup".to_string(), "That is the open database itself.".to_string())].into(),
            ));
        }
        Ok(Self { backup: backup.to_owned(), size_bytes: meta.len(), stopped: Mutex::default() })
    }

    /// Which file this is, for telling whether it is open already.
    pub fn file(&self) -> Result<FileId, CommandError> {
        FileId::of(&self.backup).map_err(|_| CommandError::database_unreadable(&self.backup))
    }

    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// The copy a stopped [`Self::open`] left, so the caller can delete it off
    /// its thread and a close doesn't wait (003 FR-037). Deleted with `self`
    /// if not taken.
    pub fn take_stopped(&self) -> Option<TempCopy> {
        self.stopped.lock().expect("stopped copy mutex poisoned").take()
    }

    /// Opens the backup with `passphrase`: `PASSPHRASE_INCORRECT` if it
    /// doesn't open it, and the other refusals of a restore (damaged, newer,
    /// in use). `open_database` is the open database's path. `expected_id` is
    /// the open database's id for a backup of it, which a file of another
    /// database is refused for (031 FR-002); `None` accepts any HoploDex
    /// database, as an import does (032 research.md §1).
    pub fn open(
        &self,
        passphrase: &Passphrase,
        open_database: &Path,
        expected_id: Option<&str>,
        scratch_dir: &Path,
        cancel: &dyn Fn() -> bool,
        progress: &mut dyn FnMut(Phase, u64, u64),
    ) -> Result<RestoreSource, CommandError> {
        progress(Phase::Checking, 0, 0);
        let conn = open_read_only(&self.backup, passphrase)?;
        db::check_schema(&conn, open_database).map_err(damaged_or(CommandError::from))?;
        let database_id = db::read_database_id(&conn).map_err(CommandError::from)?;
        if expected_id.is_some_and(|expected| database_id != expected) {
            return Err(CommandError::restore_not_this_database());
        }
        let due = db::upgrade::steps_due(&conn, open_database).map_err(OpenError::classify)?;
        let (conn, temp, upgraded) = if due.is_empty() {
            (conn, None, false)
        } else {
            drop(conn);
            let (conn, temp) = upgraded_copy(self, passphrase, scratch_dir, cancel, progress)?;
            (conn, Some(temp), true)
        };
        conn.pragma_update(None, "query_only", true).map_err(CommandError::from_db)?;
        let stamp: Option<String> = conn
            .query_row("SELECT backup_made_at FROM app_state", [], |row| row.get(0))
            .map_err(CommandError::from_db)?;
        let made_at = stamp.map(|text| text.replace(' ', "T")).or_else(|| {
            self.backup
                .file_name()
                .and_then(|name| backups::made_at_of(&name.to_string_lossy()))
                .map(|made| made.strftime("%Y-%m-%dT%H:%M:%S").to_string())
        });
        Ok(RestoreSource {
            conn,
            _temp: temp,
            id: super::next_source_id(),
            file: self.file()?,
            made_at,
            size_bytes: self.size_bytes,
            upgraded,
            origin: if expected_id.is_some() { Origin::Backup } else { Origin::Other },
            name: self
                .backup
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
        })
    }
}

/// Maps an error found while opening a source the way a restore does.
fn damaged_or(other: impl Fn(OpenError) -> CommandError) -> impl Fn(OpenError) -> CommandError {
    move |err| match err {
        OpenError::Damaged => CommandError::database_damaged(false),
        err => other(err),
    }
}

/// A hardened, keyed, read-only connection that has read the schema once, so a
/// wrong passphrase, a file that isn't a database and one in use are known.
fn open_read_only(path: &Path, passphrase: &Passphrase) -> Result<Connection, CommandError> {
    let opened = (|| {
        let conn =
            db::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        // A backup another program holds is reported at once, not waited on.
        conn.busy_timeout(std::time::Duration::ZERO)?;
        cipher::key(&conn, "main", passphrase)?;
        cipher::apply_cipher_settings(&conn, "main")?;
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0))?;
        Ok(conn)
    })();
    opened.map_err(|err: rusqlite::Error| match OpenError::classify(err) {
        OpenError::Damaged => CommandError::database_damaged(false),
        other => other.into(),
    })
}

/// Copies the backup to a new file in `scratch_dir`, opens it with
/// `passphrase` and upgrades it, leaving it read by the same rules. A stop
/// interrupts the check and the upgrade, and leaves the copy, closed, for
/// [`Candidate::take_stopped`].
fn upgraded_copy(
    candidate: &Candidate,
    passphrase: &Passphrase,
    scratch_dir: &Path,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<(Connection, TempCopy), CommandError> {
    prepare_scratch(scratch_dir)
        .map_err(|err| CommandError::from_io(&err, || copy_failed(&err)))?;
    disk_space::check_room_for_copy(candidate.size_bytes, scratch_dir).map_err(|short| {
        CommandError::insufficient_space(short.bytes_needed, short.bytes_available, &short.path)
    })?;
    let name = format!("{}.hoplodex", db::random_hex(16).map_err(|_| copy_failed_plain())?);
    let path = scratch_dir.join(name);
    let out = scratch::create(&path).map_err(|err| copy_failed(&err))?;
    // The copy is ours from here, and removed on every way out.
    let temp = TempCopy { path };
    let made = fill_copy(&candidate.backup, temp.path(), out, passphrase, cancel, progress);
    if cancel() {
        drop(made);
        *candidate.stopped.lock().expect("stopped copy mutex poisoned") = Some(temp);
        return Err(CommandError::operation_stopped(
            crate::models::database::OperationKind::OpenRestoreSource,
            None,
            None,
        ));
    }
    // Dropped in this order, so the connection closes before its file goes.
    made.map(|conn| (conn, temp))
}

/// The steps of [`upgraded_copy`] that fill the file at `path`.
fn fill_copy(
    backup: &Path,
    path: &Path,
    out: fs::File,
    passphrase: &Passphrase,
    cancel: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Connection, CommandError> {
    let source = fs::File::open(backup).map_err(|err| {
        log::error!("restore: {}: {err}", crate::logging::place(backup));
        CommandError::from_io(&err, || copy_failed(&err))
    })?;
    let copied = backups::copy_chunked(&source, out, cancel, &mut |done, total| {
        progress(Phase::Copying, done, total)
    });
    drop(source);
    match copied {
        Ok(()) => {}
        // `upgraded_copy` sees the stop.
        Err(CopyError::Stopped) => return Err(copy_failed_plain()),
        Err(CopyError::Io(err)) => return Err(copy_failed(&err)),
    }
    progress(Phase::Checking, 0, 0);
    let conn = db::check_read_copy(path, passphrase, cancel).map_err(|err| {
        if cancel() { copy_failed_plain() } else { damaged_or(CommandError::from)(err) }
    })?;
    if db::upgrade::steps_due(&conn, path).map_err(CommandError::from_db)?.is_empty() {
        return Ok(conn);
    }
    progress(Phase::Upgrading, 0, 0);
    let (conn, upgraded) = db::stoppable(conn, cancel, |conn| {
        db::upgrade::upgrade(conn, &db::upgrade::build_steps(path), None, &mut |_, _| {})
    });
    upgraded.map_err(|err| {
        if !cancel() {
            log::error!("a restore copy could not be upgraded: {}", err.for_log());
        }
        CommandError::new(
            "INTERNAL_ERROR",
            "That backup couldn't be read: it could not be brought up to date.",
        )
    })?;
    Ok(conn)
}

fn prepare_scratch(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

fn copy_failed(err: &io::Error) -> CommandError {
    log::error!("restore: the backup couldn't be copied: {err}");
    CommandError::new("INTERNAL_ERROR", "The backup couldn't be copied to read it.")
}

fn copy_failed_plain() -> CommandError {
    CommandError::new("INTERNAL_ERROR", "The backup couldn't be copied to read it.")
}
