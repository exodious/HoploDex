//! Database files: creating, opening and checking a passphrase against the
//! passphrase-keyed SQLCipher format (003 research.md §1, §1a, §2;
//! 003 contracts/database-file.md). Every function takes
//! its path from the caller: nothing here knows where a user keeps their
//! databases.

pub mod cipher;
pub mod raw_file;
pub mod upgrade;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, ErrorCode, OpenFlags, Params, Row};

use crate::commands::CommandError;
use crate::models::rules::MAX_DOCUMENT_BYTES;

use crate::services::machine_settings::MachineIdentity;
use crate::services::passphrase::Passphrase;

/// Versioned SQL migrations, applied in order. Names are stored in
/// `schema_migrations`, which is also the database's data-layout version
/// (003 contracts/database-file.md). Every caller that creates, opens or checks
/// a database uses [`upgrade::build_steps`], which adds a build's test-only
/// steps, never this list itself; it is public for the tests that check the two
/// agree.
pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_initial", include_str!("migrations/0001_initial.sql")),
    ("0002_fts5", include_str!("migrations/0002_fts5.sql")),
    ("0003_seed_firearm_types", include_str!("migrations/0003_seed_firearm_types.sql")),
    ("0004_policy_documents", include_str!("migrations/0004_policy_documents.sql")),
    ("0005_policy_search", include_str!("migrations/0005_policy_search.sql")),
    ("0006_review_dates", include_str!("migrations/0006_review_dates.sql")),
    ("0007_acquisition_type", include_str!("migrations/0007_acquisition_type.sql")),
    ("0008_unscheduled_limits", include_str!("migrations/0008_unscheduled_limits.sql")),
    ("0009_document_indexes", include_str!("migrations/0009_document_indexes.sql")),
    ("0010_storage_locations", include_str!("migrations/0010_storage_locations.sql")),
    ("0011_photo_list_indexes", include_str!("migrations/0011_photo_list_indexes.sql")),
    ("0012_incremental_reclaim", include_str!("migrations/0012_incremental_reclaim.sql")),
    ("0013_photo_storage", include_str!("migrations/0013_photo_storage.sql")),
    ("0014_record_numbers", include_str!("migrations/0014_record_numbers.sql")),
    ("0015_linked_copies", include_str!("migrations/0015_linked_copies.sql")),
    ("0016_remove_lock_settings", include_str!("migrations/0016_remove_lock_settings.sql")),
    ("0017_pending_changes_location", include_str!("migrations/0017_pending_changes_location.sql")),
    ("0018_content_digests", include_str!("migrations/0018_content_digests.sql")),
    (
        "0019_pending_changes_bulk_edit",
        include_str!("migrations/0019_pending_changes_bulk_edit.sql"),
    ),
];

/// The cipher page size, which is also the size of the page-1 probe
/// (003 research.md §1a).
const PAGE_SIZE: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("filesystem error: {0}")]
    Io(#[from] io::Error),
    #[error("could not generate a random value: {0}")]
    Random(#[from] getrandom::Error),
    #[error("a file already exists at {}", .0.display())]
    Exists(PathBuf),
    #[error("{0}")]
    Upgrade(#[from] upgrade::UpgradeError),
}

/// Why a database did not open (003 research.md §2). Each maps to one command
/// error code. None of them is reported after anything was written.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("no file at {}", path.display())]
    NotFound { path: PathBuf },
    #[error("cannot read or write {}", path.display())]
    Unreadable { path: PathBuf },
    #[error("the database is in use by another connection")]
    InUse,
    /// Also a file that is not a HoploDex database: 003 FR-006 does not tell the
    /// two apart.
    #[error("wrong passphrase, or not a HoploDex database")]
    PassphraseIncorrect,
    #[error("the database was last used by a newer version")]
    NewerVersion,
    #[error("the database is open on {machine_name} since {since}")]
    OpenElsewhere { machine_name: String, since: String },
    #[error("the database is a linked copy of another installation")]
    LinkedElsewhere,
    #[error("the database is damaged")]
    Damaged,
    /// Any other failure of a linked copy's part of opening (041 FR-027).
    #[error("a linked copy couldn't be opened: {}", .0.code)]
    LinkedCopy(CommandError),
    #[error("database error: {0}")]
    Internal(rusqlite::Error),
}

impl DbError {
    /// What a log line may say (013 FR-016): SQLite's code, not its text.
    pub fn for_log(&self) -> String {
        match self {
            Self::Sqlite(err) => crate::logging::db_error(err),
            Self::Exists(_) => "a file already exists there".to_owned(),
            Self::Upgrade(err) => err.for_log(),
            Self::Io(_) | Self::Random(_) => self.to_string(),
        }
    }
}

impl OpenError {
    /// What a log line may say (013 FR-014, FR-016): the outcome, not the path,
    /// the other computer's name or SQLite's text its message carries.
    pub fn for_log(&self) -> String {
        match self {
            Self::NotFound { path } => format!("no file at {}", crate::logging::place(path)),
            Self::Unreadable { path } => {
                format!("cannot read or write {}", crate::logging::place(path))
            }
            Self::OpenElsewhere { .. } => "the database is open on another computer".to_owned(),
            Self::Internal(err) => crate::logging::db_error(err),
            other => other.to_string(),
        }
    }

    /// Sorts an SQLite error met while opening into the outcomes above.
    pub(crate) fn classify(err: rusqlite::Error) -> Self {
        match err.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            Some(ErrorCode::NotADatabase) => Self::PassphraseIncorrect,
            Some(ErrorCode::DatabaseCorrupt) => Self::Damaged,
            _ => Self::Internal(err),
        }
    }
}

/// `2 * bytes` random lowercase hex digits.
pub fn random_hex(bytes: usize) -> Result<String, getrandom::Error> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)?;
    Ok(buffer.iter().map(|b| format!("{b:02x}")).collect())
}

/// `app_state.database_id`, refused as damaged in any form but the one
/// HoploDex writes, `random_hex(16)`'s 32 lowercase hex digits. The id goes
/// into its backups' file names and its keyring entry's name, so one from a
/// file made elsewhere is checked where it is read (code scanning alert
/// paths/cwe-23/src-tauri/src/services/backups.rs#backup_file_name).
pub fn read_database_id(conn: &Connection) -> Result<String, OpenError> {
    let id: String = conn
        .query_row("SELECT database_id FROM app_state", [], |row| row.get(0))
        .map_err(OpenError::classify)?;
    let written = id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if written { Ok(id) } else { Err(OpenError::Damaged) }
}

/// The current time as the database and `machine.json` store it: UTC
/// ISO-8601 to the second.
pub fn now_utc() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// The longest string or blob, and row, SQLite makes or reads on a HoploDex
/// connection: just above the largest attachment, a document, so a value in a
/// database from elsewhere is no larger than one HoploDex would store.
pub const MAX_VALUE_BYTES: i32 = (MAX_DOCUMENT_BYTES + 1024 * 1024) as i32;

/// `query_row` and `execute` with the statement kept, for work repeated once
/// per record: a bulk edit (035) or an apply (041 FR-021).
pub(crate) trait Cached {
    fn cached_row<T, P: Params>(
        &self,
        sql: &str,
        params: P,
        map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T>;

    fn cached_execute<P: Params>(&self, sql: &str, params: P) -> rusqlite::Result<usize>;
}

impl Cached for Connection {
    fn cached_row<T, P: Params>(
        &self,
        sql: &str,
        params: P,
        map: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.prepare_cached(sql)?.query_row(params, map)
    }

    fn cached_execute<P: Params>(&self, sql: &str, params: P) -> rusqlite::Result<usize> {
        self.prepare_cached(sql)?.execute(params)
    }
}

/// Opens the file at `path` for HoploDex, before anything reads it: every
/// connection HoploDex makes to a database, a backup or a copy is opened here,
/// since any of them can be a database from elsewhere. Functions and virtual
/// tables in its schema run only if SQLite calls them harmless
/// (`trusted_schema` off), its SQL can't write the schema or FTS5's tables
/// directly (`SQLITE_DBCONFIG_DEFENSIVE`), and no value is longer than
/// [`MAX_VALUE_BYTES`] (`SQLITE_LIMIT_LENGTH`), a crafted view's included.
/// It also turns on SQLCipher's memory security, for the whole process and
/// for good: every block SQLite frees, decrypted pages and row values among
/// them, is filled with random bytes first, so a lock leaves none of the
/// collection in the heap (003 FR-020; code scanning alert
/// plaintext-lifetime/cwe-244/src-tauri/src/db/mod.rs#configure). SQLCipher is
/// built without `mlock` (`.cargo/config.toml`), so nothing is locked out of swap.
pub fn connect(path: &Path, flags: OpenFlags) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, flags)?;
    // Every statement an apply repeats for each record stays prepared (041 FR-021).
    conn.set_prepared_statement_cache_capacity(256);
    conn.pragma_update(None, "cipher_memory_security", "ON")?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE_BYTES)?;
    Ok(conn)
}

/// Keys a fresh connection and sets everything each connection needs,
/// before its first read: the pinned cipher settings (003 FR-011), foreign keys,
/// secure deletion (constitution V), a journal emptied at each commit, so it
/// holds no copy of what was just deleted (#417), and exclusive locking, so a second
/// copy of HoploDex is told "in use" rather than "wrong passphrase"
/// (003 research.md §2). A busy file is reported at once rather than waited on.
fn configure(conn: &Connection, passphrase: &Passphrase) -> rusqlite::Result<()> {
    cipher::key(conn, "main", passphrase)?;
    cipher::apply_cipher_settings(conn, "main")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    conn.pragma_update(None, "journal_size_limit", 0)?;
    conn.busy_timeout(Duration::ZERO)
}

/// Creates a new database at `path`, which must not exist yet, and returns
/// its open connection holding the file lock. The database has the default
/// settings, a new random identity, nothing waiting to be backed up, and
/// the open marker set to `machine` (003 FR-032).
pub fn create_database(
    path: &Path,
    passphrase: &Passphrase,
    machine: &MachineIdentity,
) -> Result<Connection, DbError> {
    create(path, passphrase, Some(machine))
}

/// The database inside a changes file (041): a new HoploDex database that
/// names no computer.
pub(crate) fn create_exchange(path: &Path, passphrase: &Passphrase) -> Result<Connection, DbError> {
    create(path, passphrase, None)
}

fn create(
    path: &Path,
    passphrase: &Passphrase,
    machine: Option<&MachineIdentity>,
) -> Result<Connection, DbError> {
    // Claiming the path first means an existing file is never opened, let
    // alone written.
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            return Err(DbError::Exists(path.to_owned()));
        }
        Err(err) => return Err(err.into()),
    }
    let created = initialize(path, passphrase, machine);
    if created.is_err() {
        // The file is ours and half made: remove it rather than leave a
        // database that can never open.
        let _ = fs::remove_file(path);
    }
    created
}

fn initialize(
    path: &Path,
    passphrase: &Passphrase,
    machine: Option<&MachineIdentity>,
) -> Result<Connection, DbError> {
    let conn = connect(path, OpenFlags::default())?;
    configure(&conn, passphrase)?;
    // Before the first table: a delete then returns only the pages it freed.
    conn.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
    upgrade::upgrade(&conn, &upgrade::build_steps(path), None, &mut |_, _| {})?;
    // The settings row goes in before `app_state` exists, so its
    // change-tracking trigger finds no backup record to mark: creating a
    // database is not a change to back up (003 FR-025).
    conn.execute("INSERT INTO collection_settings (id) VALUES (1)", [])?;
    conn.execute(
        "INSERT INTO app_state (id, database_id, created_at, open_machine_id, open_machine_name,
                                open_since, changes_waiting)
         VALUES (1, ?1, ?2, ?3, ?4, CASE WHEN ?3 IS NOT NULL THEN ?2 END, 0)",
        rusqlite::params![
            random_hex(16)?,
            now_utc(),
            machine.map(|m| &m.id),
            machine.map(|m| &m.display_name)
        ],
    )?;
    // A new database was written by this version (008 FR-015).
    record_saved_version(&conn)?;
    Ok(conn)
}

/// Records this build's [`APP_VERSION`](crate::APP_VERSION) as the version
/// that last saved the database (`app_state.last_saved_version`, 008 FR-015,
/// 008 research.md §16). It changes no row when that
/// is already the recorded value, so a caller can count rows changed. Not a
/// change to back up: `app_state` has no change-tracking triggers.
pub fn record_saved_version(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE app_state SET last_saved_version = ?1 WHERE last_saved_version IS NOT ?1",
        [crate::APP_VERSION],
    )
    .map(|_| ())
}

/// What [`open_database`] found (009 research.md §4).
#[derive(Debug)]
pub enum Opened {
    /// Opened: this computer's open marker is set, and the connection holds
    /// the file's exclusive lock.
    Ready(Connection),
    /// The database is in an older layout. It is keyed and holds the file's
    /// write lock, but nothing has been written to it, not even the open
    /// marker: the caller keeps it until the user answers the upgrade
    /// question, and then runs [`upgrade::upgrade`] on it.
    UpgradeDue {
        conn: Connection,
        /// The names of the steps to apply, in order.
        steps_due: Vec<&'static str>,
        /// The open marker found at the question: another computer's when
        /// `take_over` opened a database it had open.
        marker_seen: SeenMarker,
    },
}

impl Opened {
    /// The connection of an open that had nothing to upgrade.
    ///
    /// # Panics
    /// When steps are due: for a caller that knows there are none (a test's
    /// database in the current layout).
    pub fn expect_ready(self) -> Connection {
        match self {
            Self::Ready(conn) => conn,
            Self::UpgradeDue { steps_due, .. } => {
                panic!("expected a database in the current layout, steps are due: {steps_due:?}")
            }
        }
    }

    /// The connection of an open that must have had nothing to upgrade
    /// (a restored copy that was just upgraded; a re-keyed copy), as an
    /// error when steps are due after all.
    pub fn into_ready(self) -> Result<Connection, OpenError> {
        match self {
            Self::Ready(conn) => Ok(conn),
            Self::UpgradeDue { steps_due, .. } => {
                log::error!("steps are due on a database that should be current: {steps_due:?}");
                Err(OpenError::Internal(rusqlite::Error::InvalidQuery))
            }
        }
    }
}

/// The open marker as `app_state` holds it (003 FR-032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenMarker {
    pub machine_id: Option<String>,
    pub machine_name: Option<String>,
    pub since: Option<String>,
}

impl SeenMarker {
    /// Reads the marker of the database on `conn`.
    pub fn read(conn: &Connection) -> rusqlite::Result<Self> {
        conn.query_row(
            "SELECT open_machine_id, open_machine_name, open_since FROM app_state",
            [],
            |row| {
                Ok(Self { machine_id: row.get(0)?, machine_name: row.get(1)?, since: row.get(2)? })
            },
        )
    }

    /// Another computer than `machine` has marked the database open.
    pub fn is_another_computers(&self, machine: &MachineIdentity) -> bool {
        self.machine_id.as_ref().is_some_and(|id| *id != machine.id)
    }
}

/// Opens the database at `path` with `passphrase` on `machine`, in
/// 003 research.md §2's order. Nothing is written until every check has passed,
/// so a refused open never changes the file (003 FR-006, FR-014). A database
/// marked open on another computer is refused unless `take_over` is set
/// (003 FR-032). The returned connection holds the file's exclusive lock until
/// it is dropped.
///
/// A database in an older layout is not changed (009 research.md §4): it is
/// returned as [`Opened::UpgradeDue`], holding the file's write lock, for the
/// caller to ask the user before it upgrades it.
pub fn open_database(
    path: &Path,
    passphrase: &Passphrase,
    machine: &MachineIdentity,
    take_over: bool,
) -> Result<Opened, OpenError> {
    // Before SQLite: a missing or inaccessible file.
    match OpenOptions::new().read(true).write(true).open(path) {
        Ok(file) if file.metadata().is_ok_and(|m| m.is_file()) => {}
        Ok(_) => return Err(OpenError::Unreadable { path: path.to_owned() }),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(OpenError::NotFound { path: path.to_owned() });
        }
        Err(_) => return Err(OpenError::Unreadable { path: path.to_owned() }),
    }
    // Without CREATE, so a file removed in the meantime is not recreated.
    let conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .map_err(OpenError::classify)?;

    // Step 1: key, cipher settings and locking mode.
    configure(&conn, passphrase).map_err(OpenError::classify)?;
    // Step 2: the first read. Another copy's lock gives BUSY before the
    // passphrase is even checked; a wrong passphrase gives NOTADB.
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0))
        .map_err(OpenError::classify)?;
    // Step 3, read-only: a HoploDex database, no step this build doesn't know
    // (a newer version changed the data layout), and nothing in its schema
    // but what its steps make, with an id in the one form HoploDex writes.
    check_schema(&conn, path)?;
    read_database_id(&conn)?;
    // A linked copy opens only on its own installation (041 FR-006), with no
    // way to open it anyway.
    if crate::services::link::is_elsewhere(&conn, machine).map_err(OpenError::classify)? {
        return Err(OpenError::LinkedElsewhere);
    }
    // Step 4, read-only: open on another computer. This computer's own
    // marker is one a crash left behind, since the exclusive lock has
    // already shown no other copy here has the file open.
    let marker_seen = SeenMarker::read(&conn).map_err(OpenError::classify)?;
    if marker_seen.is_another_computers(machine) && !take_over {
        return Err(OpenError::OpenElsewhere {
            machine_name: marker_seen.machine_name.unwrap_or_default(),
            since: marker_seen.since.unwrap_or_default(),
        });
    }

    // Step 4b: steps due. Taking the write lock changes nothing, and
    // exclusive locking mode keeps it, so any other connection to the file is
    // refused as "in use" while the user decides (009 research.md §4).
    let steps_due = upgrade::steps_due(&conn, path).map_err(OpenError::classify)?;
    if !steps_due.is_empty() {
        conn.execute_batch("BEGIN EXCLUSIVE; COMMIT").map_err(OpenError::classify)?;
        return Ok(Opened::UpgradeDue { conn, steps_due, marker_seen });
    }

    // Step 5: the housekeeping write. Setting the marker also takes the
    // write lock, which exclusive locking mode then keeps, so any other
    // connection to the file is refused as "in use" from here on.
    set_open_marker(&conn, &upgrade::OpenMarker::now(machine)).map_err(OpenError::classify)?;
    link_opened(&conn, machine)?;
    Ok(Opened::Ready(conn))
}

/// Linked copies' part of opening a database (041), which an upgrade does once
/// it is done.
fn link_opened(conn: &Connection, machine: &MachineIdentity) -> Result<(), OpenError> {
    crate::services::link::opened(conn, machine).map_err(|err| {
        log::error!("a linked copy couldn't be opened: {}", err.code);
        if err.code == "LINK_DAMAGED" { OpenError::Damaged } else { OpenError::LinkedCopy(err) }
    })
}

/// Marks the database open on this computer.
fn set_open_marker(conn: &Connection, marker: &upgrade::OpenMarker) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE app_state SET open_machine_id = ?1, open_machine_name = ?2, open_since = ?3",
        rusqlite::params![marker.machine_id, marker.machine_name, marker.since],
    )
    .map(|_| ())
}

/// Marks the database not open on any computer, as a close does (003 FR-032,
/// FR-040): for an upgrade that finished and then found it was not to open
/// the database (009 FR-016).
pub fn clear_open_marker(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE app_state
         SET open_machine_id = NULL, open_machine_name = NULL, open_since = NULL",
        [],
    )
    .map(|_| ())
}

/// Keys a connection to a copy, without the checks [`check_copy`] makes.
pub(crate) fn key_copy(path: &Path, passphrase: &Passphrase) -> rusqlite::Result<Connection> {
    let conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    cipher::key(&conn, "main", passphrase)?;
    cipher::apply_cipher_settings(&conn, "main")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "secure_delete", "ON")?;
    Ok(conn)
}

/// Opens a copy with the passphrase it should have, and proves it sound
/// before anything is made of it (003 research.md §4): every page's HMAC
/// (`cipher_integrity_check`), then [`check_schema`] (a HoploDex database, no
/// migration this build doesn't know, and only the objects its steps make),
/// then SQLite's own `integrity_check`. Returns the
/// connection so the caller can stamp the copy. Nothing else knows about
/// the copy, so it is not locked exclusively.
pub fn check_copy(path: &Path, passphrase: &Passphrase) -> Result<Connection, OpenError> {
    check_copy_unless(path, passphrase, &|| false)
}

/// [`check_copy`], which `stop` interrupts where SQLite can (003 FR-037).
pub(crate) fn check_copy_unless(
    path: &Path,
    passphrase: &Passphrase,
    stop: &dyn Fn() -> bool,
) -> Result<Connection, OpenError> {
    let conn = key_copy(path, passphrase).map_err(OpenError::classify)?;
    check(conn, path, true, stop)
}

/// [`check_copy`] for a copy that is only read (another copy compared, an older
/// layout opened to import or restore from), which a lock interrupts once
/// `stop` says so (003 FR-037). It leaves out `cipher_integrity_check`, one
/// statement SQLite can't interrupt: every page read is still authenticated.
pub(crate) fn check_read_copy(
    path: &Path,
    passphrase: &Passphrase,
    stop: &dyn Fn() -> bool,
) -> Result<Connection, OpenError> {
    let conn = key_copy(path, passphrase).map_err(OpenError::classify)?;
    // A copy that is only read is overwritten whole, and zeroing what its
    // upgrade frees is most of a `DROP TABLE`, which a lock can't interrupt.
    conn.pragma_update(None, "secure_delete", "OFF").map_err(OpenError::classify)?;
    check(conn, path, false, stop)
}

/// [`check_copy`] for a copy just written from the open database (a passphrase
/// change's, a new linked copy) or a restore's copy of a backup, which a lock
/// interrupts once `stop` says so (003 FR-037). It leaves out `cipher_integrity_check`, as
/// [`check_read_copy`] does, but keeps `secure_delete` on: the caller rewrites
/// rows on this connection, and the copy is kept.
pub(crate) fn check_new_copy(
    path: &Path,
    passphrase: &Passphrase,
    stop: &dyn Fn() -> bool,
) -> Result<Connection, OpenError> {
    let conn = key_copy(path, passphrase).map_err(OpenError::classify)?;
    check(conn, path, false, stop)
}

fn check(
    conn: Connection,
    path: &Path,
    every_page: bool,
    stop: &dyn Fn() -> bool,
) -> Result<Connection, OpenError> {
    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0))
        .map_err(OpenError::classify)?;

    let interrupted = || {
        OpenError::Internal(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_INTERRUPT),
            None,
        ))
    };
    // It returns a row for each page that fails, and none when all pass.
    if every_page {
        #[cfg(feature = "upgrade-test-steps")]
        let _ = upgrade::testing::reach(upgrade::testing::Point::CheckingPages, path, Some(&conn));
        // Nothing interrupts the page check, so a stop asked before it is
        // heeded first (003 FR-037).
        if stop() {
            return Err(interrupted());
        }
        if conn
            .prepare("PRAGMA cipher_integrity_check")
            .and_then(|mut stmt| stmt.query([])?.next().map(|row| row.is_some()))
            .map_err(OpenError::classify)?
        {
            log::error!("the copy {} failed its checks", crate::logging::place(path));
            return Err(OpenError::Damaged);
        }
    }
    // Before `integrity_check`: a file that isn't a HoploDex database, or is
    // a newer one's, is told so, not that it's damaged.
    check_schema(&conn, path)?;
    #[cfg(feature = "upgrade-test-steps")]
    let _ = upgrade::testing::reach(upgrade::testing::Point::CheckingCopy, path, Some(&conn));
    if stop() {
        return Err(interrupted());
    }
    let (conn, integrity) = stoppable(conn, stop, |conn| {
        conn.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
    });
    let integrity = integrity.map_err(OpenError::classify)?;
    #[cfg(feature = "upgrade-test-steps")]
    let _ = upgrade::testing::reach(upgrade::testing::Point::CopyChecked, path, Some(&conn));
    if integrity != "ok" {
        // Not its text: `integrity_check` reports rows and counts (013 FR-016).
        log::error!("the copy {} failed its checks", crate::logging::place(path));
        return Err(OpenError::Damaged);
    }
    Ok(conn)
}

/// Runs `work` on `conn` on a thread of its own, interrupting its statement for
/// as long as `stop`, asked on this thread, says so. Asked again and again:
/// SQLite forgets an interrupt that arrives between two statements.
pub(crate) fn stoppable<T: Send>(
    conn: Connection,
    stop: &dyn Fn() -> bool,
    work: impl FnOnce(&Connection) -> T + Send,
) -> (Connection, T) {
    let interrupt = conn.get_interrupt_handle();
    std::thread::scope(|scope| {
        let running = scope.spawn(move || {
            let done = work(&conn);
            (conn, done)
        });
        while !running.is_finished() {
            if stop() {
                interrupt.interrupt();
            }
            std::thread::park_timeout(std::time::Duration::from_millis(2));
        }
        running.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// Decides whether the database on `conn`, which may come from elsewhere, can
/// be read, reading nothing but its schema until that schema is shown to be
/// HoploDex's own:
///
/// 1. `PassphraseIncorrect` unless it has the runner's own `schema_migrations`
///    table, as [`upgrade::SCHEMA_MIGRATIONS`] makes it, and an `app_state`
///    table;
/// 2. `NewerVersion` when that names a step this build doesn't have (for the
///    database at `path`: [`upgrade::build_steps`]);
/// 3. `Damaged` unless it has exactly the tables, views, triggers and indexes
///    the steps it records make, by type, name and table, against those steps
///    applied to an empty in-memory database. Not by SQL text: SQLite writes
///    some of it itself (FTS5's tables, an `ALTER TABLE`'s rewrite), so
///    another SQLite version could write it differently, and a database only
///    HoploDex wrote holds no other (attack-surface.md's Threat model);
/// 4. `PassphraseIncorrect` without the `app_state` row.
pub(crate) fn check_schema(conn: &Connection, path: &Path) -> Result<(), OpenError> {
    // `mut` only for the test hooks' filler table.
    #[cfg_attr(not(feature = "upgrade-test-steps"), allow(unused_mut))]
    let mut found = schema(conn).map_err(OpenError::classify)?;
    let expected = Connection::open_in_memory().map_err(OpenError::Internal)?;
    expected.execute_batch(upgrade::SCHEMA_MIGRATIONS).map_err(OpenError::Internal)?;
    let runners = schema(&expected).map_err(OpenError::Internal)?;
    let app_state = found.iter().any(|[kind, name, ..]| {
        kind.as_deref() == Some("table") && name.as_deref() == Some("app_state")
    });
    if !app_state || !runners.iter().all(|object| found.contains(object)) {
        return Err(OpenError::PassphraseIncorrect);
    }

    // One name at a time, stopping at the first unknown one, so no more than
    // the build's steps are kept.
    let build = upgrade::build_steps(path);
    let mut applied = Vec::new();
    let mut names =
        conn.prepare("SELECT name FROM schema_migrations").map_err(OpenError::classify)?;
    let mut rows = names.query([]).map_err(OpenError::classify)?;
    while let Some(row) = rows.next().map_err(OpenError::classify)? {
        let name: String = row.get(0).map_err(OpenError::classify)?;
        match build.iter().position(|(known, _)| *known == name) {
            Some(step) => applied.push(step),
            None => return Err(OpenError::NewerVersion),
        }
    }
    for (step, (_, sql)) in build.iter().enumerate() {
        if applied.contains(&step) {
            expected.execute_batch(sql).map_err(OpenError::Internal)?;
        }
    }

    #[cfg(feature = "upgrade-test-steps")]
    found.retain(|object| !upgrade::testing::is_filler(object));
    if found != schema(&expected).map_err(OpenError::Internal)? {
        log::error!("the database's schema is not the one its steps make");
        return Err(OpenError::Damaged);
    }
    let has_row: bool = conn
        .query_row("SELECT EXISTS (SELECT 1 FROM app_state WHERE id = 1)", [], |row| row.get(0))
        .map_err(OpenError::classify)?;
    if !has_row {
        return Err(OpenError::PassphraseIncorrect);
    }
    Ok(())
}

/// Every object in a database's schema, in order: its type, name and table.
fn schema(conn: &Connection) -> rusqlite::Result<Vec<[Option<String>; 3]>> {
    conn.prepare("SELECT type, name, tbl_name FROM sqlite_schema ORDER BY type, name")?
        .query_map([], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))?
        .collect()
}

/// Checks `candidate` against the database open on `conn`, whose file is
/// locked against any second connection (003 research.md §1a): the file's first
/// page, ciphertext only, is copied into `scratch_dir` and opened with the
/// candidate, and page 1's HMAC check decides. The probe is deleted whatever
/// the result. The page is read through the connection's own file handle
/// ([`raw_file`]), so the database keeps its lock, and is never written.
pub fn verify_passphrase(
    conn: &Connection,
    candidate: &Passphrase,
    scratch_dir: &Path,
) -> Result<bool, DbError> {
    fs::create_dir_all(scratch_dir)?;
    let probe = scratch_dir.join(format!("probe-{}.hoplodex", random_hex(8)?));
    let result = probe_first_page(conn, &probe, candidate);
    let _ = fs::remove_file(&probe);
    result
}

fn probe_first_page(
    conn: &Connection,
    probe: &Path,
    candidate: &Passphrase,
) -> Result<bool, DbError> {
    let file = raw_file::RawFile::of(conn)?;
    let mut first_page = vec![0u8; PAGE_SIZE.min(file.size()? as usize)];
    file.read_exact_at(&mut first_page, 0)?;
    OpenOptions::new().write(true).create_new(true).open(probe)?.write_all(&first_page)?;

    let conn = connect(probe, OpenFlags::default())?;
    cipher::key(&conn, "main", candidate)?;
    cipher::apply_cipher_settings(&conn, "main")?;
    match conn.query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0)) {
        Ok(_) => Ok(true),
        Err(err) => match err.sqlite_error_code() {
            Some(ErrorCode::NotADatabase) => Ok(false),
            // Page 1 decrypted and authenticated; SQLite then notices the
            // rest of the file is missing. That is the probe working.
            Some(ErrorCode::DatabaseCorrupt) => Ok(true),
            _ => Err(err.into()),
        },
    }
}

/// Gives the space a delete freed back to the filesystem
/// (`PRAGMA incremental_vacuum`), so a deleted photo, document or storage
/// location (#366) leaves no oversized file behind (Constitution V). Call after
/// the `DELETE` has committed. Only the freed pages move, not the whole file
/// (#417); what a delete can leave in the unused space of other pages goes when
/// the next close or lock rebuilds the file (`app_state.rebuild_due`,
/// `services::rebuild`).
///
/// The delete itself has already succeeded and `secure_delete` has already
/// zeroed the content, so a failure here is logged and not reported as a
/// failed delete.
pub fn reclaim_freed_space(conn: &Connection) {
    reclaim(conn);
}

/// [`reclaim_freed_space`] after deleting a firearm, an accessory or an
/// insurance policy, which also had an entry in its full-text index. FTS5 records a delete as a marker beside the old
/// entry, both holding the deleted words, until its segments are merged; the
/// merge (`optimize`) drops both, so no word of a deleted firearm stays in
/// the file (004 SC-005, research.md §14).
/// Both indexes are merged, since a delete cascades through a mount and
/// either record's words may be in either one (006 SC-006). A deleted
/// document's file name is in a third one,
/// `document_names_fts`, which a document delete and a cascade from either
/// record both touch (007 research.md §19), so it is
/// merged too, and so is the policies' own (024 FR-012; 024 research.md §4).
/// Failures are logged, as in [`reclaim_freed_space`].
pub fn reclaim_deleted_record(conn: &Connection) {
    for index in ["firearms_fts", "accessories_fts", "document_names_fts", "insurance_policies_fts"]
    {
        if let Err(err) =
            conn.cached_execute(&format!("INSERT INTO {index} ({index}) VALUES ('optimize')"), [])
        {
            log::warn!(
                "could not merge the search index {index} after a delete: {}",
                crate::logging::db_error(&err)
            );
        }
    }
    reclaim(conn);
}

fn reclaim(conn: &Connection) {
    // The pragma frees one page for each step, so it is stepped to the end.
    let freed = conn.prepare_cached("PRAGMA incremental_vacuum").and_then(|mut stmt| {
        let mut rows = stmt.query([])?;
        while rows.next()?.is_some() {}
        Ok(())
    });
    if let Err(err) = freed {
        log::warn!("could not return the space a delete freed: {}", crate::logging::db_error(&err));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSPHRASE: &str = "unit test passphrase";

    fn machine() -> MachineIdentity {
        MachineIdentity { id: "0".repeat(32), display_name: "Unit test".into() }
    }

    fn passphrase(text: &str) -> Passphrase {
        Passphrase::from_input(text.into())
    }

    /// A created, an opened and a checked database's connections all come from
    /// `connect`: no untrusted schema, defensive, no value past the limit, and
    /// SQLCipher's memory security on (code scanning alert
    /// plaintext-lifetime/cwe-244/src-tauri/src/db/mod.rs#configure).
    #[test]
    fn every_connection_is_hardened() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("test.hoplodex");
        let hardened = |conn: &Connection| {
            let memory_security: String =
                conn.pragma_query_value(None, "cipher_memory_security", |r| r.get(0)).unwrap();
            assert_eq!(memory_security, "1");
            assert!(!conn.db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA).unwrap());
            assert!(conn.db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE).unwrap());
            assert_eq!(conn.limit(Limit::SQLITE_LIMIT_LENGTH).unwrap(), MAX_VALUE_BYTES);
            let past = conn.query_row("SELECT zeroblob(?1)", [MAX_VALUE_BYTES + 1], |r| {
                r.get::<_, Vec<u8>>(0)
            });
            assert_eq!(past.unwrap_err().sqlite_error_code(), Some(ErrorCode::TooBig));
        };

        hardened(&create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap());
        let opened = open_database(&db_path, &passphrase(PASSPHRASE), &machine(), false)
            .unwrap()
            .expect_ready();
        hardened(&opened);
        drop(opened);
        hardened(&check_copy(&db_path, &passphrase(PASSPHRASE)).unwrap());
    }

    /// A crafted database whose schema isn't the one its steps make is refused,
    /// by an open and a copy's check alike, reading nothing but its schema
    /// first: a view where `document_attachments` was, which `connect`'s
    /// hardening lets return 4 rows of 30 MiB from a file of a few hundred KiB
    /// with no bound on their number; a trigger the open
    /// marker's write would fire; a table of another name whose index
    /// `integrity_check` would take hours to work out; an index on `app_state`
    /// recorded under another case of its name; and a `schema_migrations` view
    /// that never ends.
    #[test]
    fn a_schema_its_steps_dont_make_is_refused() {
        const ROW: usize = 30 * 1024 * 1024;
        const SLOW: &str = "instr(hex(zeroblob(15000000)), hex(zeroblob(7500000)) || ''1'')";
        let crafts = [
            format!(
                "DROP TABLE document_attachments;
                 CREATE VIEW document_attachments AS
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n LIMIT 4)
                 SELECT i AS id, zeroblob({ROW}) AS content FROM n;"
            ),
            "CREATE TRIGGER app_state_crafted AFTER UPDATE ON app_state BEGIN SELECT 1; END;"
                .to_owned(),
            format!(
                "CREATE TABLE other (x); INSERT INTO other VALUES (1);
                 CREATE INDEX other_x ON other (x);
                 PRAGMA writable_schema = ON;
                 UPDATE sqlite_schema SET sql = 'CREATE INDEX other_x ON other ({SLOW})'
                 WHERE name = 'other_x';"
            ),
            "CREATE INDEX app_state_crafted ON app_state (open_since);
             PRAGMA writable_schema = ON;
             UPDATE sqlite_schema SET tbl_name = 'APP_STATE' WHERE name = 'app_state_crafted';"
                .to_owned(),
            "DROP TABLE schema_migrations;
             CREATE VIEW schema_migrations AS
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n)
             SELECT '0001_initial' AS name FROM n;"
                .to_owned(),
        ];
        for (index, craft) in crafts.iter().enumerate() {
            let dir = tempfile::TempDir::new().unwrap();
            let db_path = dir.path().join("crafted.hoplodex");
            drop(create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap());
            // Not `connect`: `SQLITE_DBCONFIG_DEFENSIVE` refuses `writable_schema`.
            let crafter = Connection::open(&db_path).unwrap();
            cipher::key(&crafter, "main", &passphrase(PASSPHRASE)).unwrap();
            cipher::apply_cipher_settings(&crafter, "main").unwrap();
            crafter.execute_batch(craft).unwrap();
            drop(crafter);
            if index == 0 {
                // Without the check: every row reaches memory, each within the limit.
                let conn = connect(&db_path, OpenFlags::default()).unwrap();
                cipher::key(&conn, "main", &passphrase(PASSPHRASE)).unwrap();
                cipher::apply_cipher_settings(&conn, "main").unwrap();
                let mut stmt = conn.prepare("SELECT content FROM document_attachments").unwrap();
                let sizes: Vec<usize> = stmt
                    .query_map([], |row| row.get::<_, Vec<u8>>(0).map(|content| content.len()))
                    .unwrap()
                    .collect::<rusqlite::Result<_>>()
                    .unwrap();
                assert_eq!(sizes, [ROW; 4]);
                assert!(fs::metadata(&db_path).unwrap().len() < 1024 * 1024);
            }

            let refused = |err: Option<&OpenError>| match index {
                4 => matches!(err, Some(OpenError::PassphraseIncorrect)),
                _ => matches!(err, Some(OpenError::Damaged)),
            };
            let opened = open_database(&db_path, &passphrase(PASSPHRASE), &machine(), false);
            assert!(refused(opened.as_ref().err()), "craft {index}: {opened:?}");
            let checked = check_copy(&db_path, &passphrase(PASSPHRASE));
            assert!(refused(checked.as_ref().err()), "craft {index}: {checked:?}");
        }
    }

    /// The same objects written as other SQL text, as another SQLite version
    /// could write them, are not damaged: an open and a copy's check accept them.
    #[test]
    fn a_schema_written_as_other_text_opens() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("rewritten.hoplodex");
        drop(create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap());
        // Not `connect`: `SQLITE_DBCONFIG_DEFENSIVE` refuses `writable_schema`.
        let crafter = Connection::open(&db_path).unwrap();
        cipher::key(&crafter, "main", &passphrase(PASSPHRASE)).unwrap();
        cipher::apply_cipher_settings(&crafter, "main").unwrap();
        let rewritten = crafter
            .execute_batch(
                "PRAGMA writable_schema = ON;
                 UPDATE sqlite_schema SET sql = 'CREATE   TABLE' || substr(sql, 13)
                 WHERE name = 'app_state' AND sql LIKE 'CREATE TABLE %';",
            )
            .and_then(|()| {
                crafter.query_row(
                    "SELECT sql LIKE 'CREATE   TABLE %' FROM sqlite_schema WHERE name = 'app_state'",
                    [],
                    |row| row.get::<_, bool>(0),
                )
            })
            .unwrap();
        assert!(rewritten);
        drop(crafter);

        drop(
            open_database(&db_path, &passphrase(PASSPHRASE), &machine(), false)
                .unwrap()
                .expect_ready(),
        );
        check_copy(&db_path, &passphrase(PASSPHRASE)).unwrap();
    }

    /// A copy that is only read doesn't journal and zero what a step drops,
    /// which would hold a lock's stop up in the upgrade (003 FR-037, #455); a
    /// copy that replaces a database still does.
    #[test]
    fn only_a_replacing_copy_journals_what_it_drops() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("test.hoplodex");
        let created = create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap();
        created
            .execute_batch(
                "CREATE TABLE filler (content TEXT);
                 INSERT INTO filler VALUES (hex(zeroblob(4000000)));",
            )
            .unwrap();
        // `integrity_check` passes it; `check_schema` in a test build too.
        drop(created);
        let journaled = |conn: Connection| {
            conn.execute_batch("BEGIN IMMEDIATE; DROP TABLE filler").unwrap();
            let journal = std::fs::metadata(dir.path().join("test.hoplodex-journal"));
            let bytes = journal.map_or(0, |file| file.len());
            conn.execute_batch("ROLLBACK").unwrap();
            bytes
        };

        let read = check_read_copy(&db_path, &passphrase(PASSPHRASE), &|| false).unwrap();
        assert!(journaled(read) < 1_000_000);
        assert!(journaled(check_copy(&db_path, &passphrase(PASSPHRASE)).unwrap()) > 8_000_000);
    }

    #[test]
    fn creates_migrates_and_reopens_a_real_temp_database() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("test.hoplodex");

        let conn = create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap();
        let type_count: i64 =
            conn.query_row("SELECT count(*) FROM firearm_types", [], |r| r.get(0)).unwrap();
        assert_eq!(type_count, 5, "seed migration should insert 5 firearm types");
        drop(conn);

        // Reopening must succeed and must not re-apply (and thus fail to
        // re-insert unique-constrained) migrations.
        let conn2 = open_database(&db_path, &passphrase(PASSPHRASE), &machine(), false)
            .unwrap()
            .expect_ready();
        let type_count2: i64 =
            conn2.query_row("SELECT count(*) FROM firearm_types", [], |r| r.get(0)).unwrap();
        assert_eq!(type_count2, 5);
    }

    #[test]
    fn wrong_passphrase_on_reopen_fails() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("test.hoplodex");
        drop(create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap());

        let result = open_database(&db_path, &passphrase("another passphrase"), &machine(), false);
        assert!(matches!(result, Err(OpenError::PassphraseIncorrect)), "{result:?}");
    }

    /// The C API key (`cipher::key`) fails as `PRAGMA key` did: the same
    /// `OpenError` for the right passphrase, a wrong one, an empty one and a
    /// schema that isn't there (003 FR-007).
    #[test]
    fn keying_through_the_c_api_classifies_errors_as_the_pragma_did() {
        let dir = tempfile::TempDir::new().unwrap();
        let db_path = dir.path().join("test.hoplodex");
        drop(create_database(&db_path, &passphrase(PASSPHRASE), &machine()).unwrap());

        let read = |schema: &str, text: &str, through_c_api: bool| {
            let conn = Connection::open(&db_path).unwrap();
            let keyed = if through_c_api {
                cipher::key(&conn, schema, &passphrase(text))
            } else {
                conn.pragma_update(Some(schema), "key", text)
            };
            keyed
                .and_then(|()| cipher::apply_cipher_settings(&conn, "main"))
                .and_then(|()| {
                    conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get::<_, i64>(0))
                })
                .map_err(OpenError::classify)
        };
        for (schema, text) in [
            ("main", PASSPHRASE),
            ("main", "another passphrase"),
            ("main", ""),
            ("nosuch", PASSPHRASE),
        ] {
            let (c_api, pragma) = (read(schema, text, true), read(schema, text, false));
            assert_eq!(
                c_api.as_ref().map_err(std::mem::discriminant),
                pragma.as_ref().map_err(std::mem::discriminant),
                "{schema} {text}: {c_api:?} against {pragma:?}"
            );
        }
        assert!(matches!(read("main", PASSPHRASE, true), Ok(n) if n > 0));
        assert!(matches!(
            read("main", "another passphrase", true),
            Err(OpenError::PassphraseIncorrect)
        ));
    }
}
