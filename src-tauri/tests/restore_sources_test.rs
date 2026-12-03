//! A backup opened as a restore source (031 FR-002 to FR-007, FR-006, SC-002;
//! 031 research.md §1 to §3): which files open and how, that the passphrase
//! is asked for only when the saved one doesn't open it, that a refused file
//! changes nothing, and that the backup is never written or locked away from
//! anything. Real SQLCipher files in temp directories, a scripted native
//! dialog. `World` is shared by the other `restore_*_test` files.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::db;
use hoplodex_lib::models::restore::RestoreSourceInfo;
use hoplodex_lib::services::backups::{self, BackupKind};
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::clock::Clock;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use support::{ManualClock, TEST_PASSPHRASE, TestEvents, passphrase, test_session_at};
use tempfile::TempDir;

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};

pub(crate) const START: &str = "2026-11-04T09:00:00-05:00";
pub(crate) const NEW_PASSPHRASE: &str = "a brand new passphrase";

/// A throwaway world: a database "Mine" open in a session on a manual clock,
/// a backup folder, a scratch folder for restore copies and a config folder.
pub(crate) struct World {
    pub(crate) dir: TempDir,
    pub(crate) scratch: TempDir,
    _config: TempDir,
    pub(crate) machine: Arc<MachineSettings>,
    pub(crate) session: Session,
    #[allow(dead_code)]
    pub(crate) events: Arc<TestEvents>,
    pub(crate) clock: Arc<ManualClock>,
}

impl Drop for World {
    /// No test process may exit while a thread deleting a closed backup's
    /// copy still runs (031 FR-029).
    fn drop(&mut self) {
        assert!(self.session.wait_restore_drops(std::time::Duration::from_secs(10)));
    }
}

impl World {
    pub(crate) fn new() -> Self {
        Self::with_keyring(Keyring::off())
    }

    pub(crate) fn with_keyring(keyring: Keyring) -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        let world = Self {
            dir: TempDir::new().unwrap(),
            scratch: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap().with_keyring(keyring)),
            _config: config,
            session,
            events,
            clock,
        };
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        world
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    pub(crate) fn folder(&self) -> PathBuf {
        self.dir.path().join("HoploDex backups")
    }

    pub(crate) fn id(&self) -> SessionId {
        self.session.current_id()
    }

    pub(crate) fn database_id(&self) -> String {
        self.session.inspect(self.id(), |open| Ok(open.database_id.clone())).unwrap()
    }

    /// Adds a firearm and returns its row id.
    pub(crate) fn add_firearm(&self, make: &str, model: &str, serial: &str) -> i64 {
        self.session
            .write(self.id(), |conn| {
                firearms::create_firearm(conn, &support::firearm(make, model, serial), false, None)
            })
            .unwrap()
            .id
    }

    /// A byte copy of the open database as it stands, named as a backup of it
    /// made `days_ago` days before the clock, in the backup folder (the file
    /// is closed between writes, so nothing is half written).
    pub(crate) fn backup(&self, days_ago: i64) -> PathBuf {
        fs::create_dir_all(self.folder()).unwrap();
        let made = self.clock.now() - jiff::SignedDuration::from_hours(24 * days_ago);
        let name =
            backups::backup_file_name("Mine", &made, &self.database_id(), BackupKind::Regular);
        let path = self.folder().join(name);
        fs::copy(self.path(), &path).unwrap();
        path
    }

    pub(crate) fn open_source(
        &self,
        backup: &Path,
        script: &Arc<Scripted>,
    ) -> Result<RestoreSourceInfo, CommandError> {
        restore::open_restore_source(
            &self.session,
            self.id(),
            &self.machine,
            &ScriptedDialog(Arc::clone(script)),
            self.scratch.path(),
            &backup.to_string_lossy(),
        )
    }

    /// Opens `backup` with the database's passphrase, typed once.
    pub(crate) fn open_typed(&self, backup: &Path) -> RestoreSourceInfo {
        self.open_source(backup, &Scripted::answering([Some((TEST_PASSPHRASE, None))])).unwrap()
    }

    /// Whether the source `source_id` is still open.
    pub(crate) fn is_open(&self, source_id: u64) -> bool {
        self.session
            .inspect(self.id(), |open| Ok(open.restore_sources.get(source_id).is_ok()))
            .unwrap()
    }

    pub(crate) fn source_count(&self) -> usize {
        self.session.inspect(self.id(), |open| Ok(open.restore_sources.len())).unwrap()
    }

    /// Runs `look` against the source `source_id`.
    pub(crate) fn with_source<T>(&self, source_id: u64, look: impl FnOnce(&Connection) -> T) -> T {
        self.session
            .inspect(self.id(), |open| Ok(look(open.restore_sources.get(source_id)?.conn())))
            .unwrap()
    }

    /// Changes the database's passphrase through the native dialog.
    pub(crate) fn change_passphrase(&self, to: &'static str) {
        let script = Scripted::answering([Some((to, Some(TEST_PASSPHRASE)))]);
        backups_ops::change_passphrase_typed(
            &self.session,
            self.id(),
            &self.machine,
            self.scratch.path(),
            &ScriptedDialog(script),
        )
        .unwrap();
    }
}

/// A file's digest and modification time, to show it was left alone.
pub(crate) fn fingerprint(path: &Path) -> (String, std::time::SystemTime) {
    let bytes = fs::read(path).unwrap();
    (format!("{:x}", Sha256::digest(bytes)), fs::metadata(path).unwrap().modified().unwrap())
}

fn temp_copies(world: &World) -> usize {
    fs::read_dir(world.scratch.path())
        .map(|entries| entries.filter_map(Result::ok).filter(|e| e.file_name() != "x").count())
        .unwrap_or(0)
}

fn firearm_count(conn: &Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get(0)).unwrap()
}

fn never_asked() -> Arc<Scripted> {
    Scripted::answering([])
}

// 031 US3-4, FR-003: the saved passphrase opens it with no dialog. Needs the
// keyring stand-in (`--features mock-keyring`, as keyring_test).
#[cfg(feature = "mock-keyring")]
#[test]
fn the_saved_passphrase_opens_a_backup_without_asking() {
    let world = World::with_keyring(Keyring::mock(None));
    world.machine.keyring().save(&world.database_id(), &passphrase()).unwrap();
    world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    let script = never_asked();

    let info = world.open_source(&backup, &script).unwrap();

    assert!(script.asked().is_empty(), "no dialog was shown");
    assert!(!info.upgraded);
    assert_eq!(world.with_source(info.source_id, firearm_count), 1);
}

// 031 FR-003, US3-6: with nothing saved the native dialog asks, and a wrong
// entry is asked for again under the field.
#[test]
fn without_a_saved_passphrase_the_dialog_asks_and_asks_again_after_a_wrong_one() {
    let world = World::new();
    let backup = world.backup(1);
    let script = Scripted::answering([Some(("not it", None)), Some((TEST_PASSPHRASE, None))]);

    let info = world.open_source(&backup, &script).unwrap();

    assert_eq!(script.asked().len(), 1);
    assert_eq!(world.source_count(), 1);
    assert!(info.made_at.is_some());
}

// 031 US3-3: a backup made before the passphrase changed opens with the
// passphrase of that time, and the database's own passphrase is not changed.
#[test]
fn a_backup_from_before_a_passphrase_change_opens_with_the_old_passphrase() {
    let world = World::new();
    let before = world.backup(3);
    world.change_passphrase(NEW_PASSPHRASE);
    let after = world.backup(1);

    // The old backup does not open with the new passphrase, then does with the old.
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None)), Some((TEST_PASSPHRASE, None))]);
    let old = world.open_source(&before, &script).unwrap();
    let new =
        world.open_source(&after, &Scripted::answering([Some((NEW_PASSPHRASE, None))])).unwrap();

    assert_eq!(script.asked().len(), 1);
    assert_ne!(old.source_id, new.source_id);
    assert_eq!(world.source_count(), 2);
}

// 031 US3-2, FR-006: five are open at once, and a sixth closes the one used
// least recently, never refusing: reading from one counts as using it.
#[test]
fn a_sixth_backup_closes_the_one_used_least_recently() {
    let world = World::new();
    let ids: Vec<u64> =
        (1..=5).map(|days| world.open_typed(&world.backup(days)).source_id).collect();
    assert_eq!(world.source_count(), 5);
    // The first was read from last, so the second is the one used least.
    assert_eq!(world.with_source(ids[0], firearm_count), 0, "the first is still readable");

    let sixth = world.open_typed(&world.backup(6));

    assert_eq!(sixth.closed_source_ids, [ids[1]], "the one used least recently was closed");
    assert_eq!(world.source_count(), 5, "never more than five");
    assert!(!world.is_open(ids[1]));
    for kept in [ids[0], ids[2], ids[3], ids[4], sixth.source_id] {
        assert!(world.is_open(kept));
    }

    // The closed one opens again, as any backup does (the typed passphrase
    // here), and closes the next one used least recently: the loop above read
    // them in turn, so that is the first it read.
    let again = world.open_typed(&world.backup(2));
    assert_eq!(again.closed_source_ids, [ids[0]]);
    assert_ne!(again.source_id, ids[1], "a closed source's id is never reused");
    assert_eq!(world.source_count(), 5);
}

// 031 FR-007: the same backup is not opened twice.
#[test]
fn the_same_backup_is_not_opened_twice() {
    let world = World::new();
    let backup = world.backup(1);
    world.open_typed(&backup);

    let err = world.open_source(&backup, &never_asked()).unwrap_err();

    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(world.source_count(), 1);
}

// 031 FR-004, SC-002: reading a backup writes nothing to it and lets another
// program open it exclusively meanwhile.
#[test]
fn a_backup_is_never_written_or_locked_against_others() {
    let world = World::new();
    world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    let before = fingerprint(&backup);
    let info = world.open_typed(&backup);

    world.with_source(info.source_id, |conn| {
        firearm_count(conn);
        conn.query_row("SELECT count(*) FROM photos", [], |row| row.get::<_, i64>(0)).unwrap();
        // A write on the source is refused: it is read-only.
        assert!(conn.execute("DELETE FROM firearms", []).is_err());
    });
    // Another connection takes the backup exclusively while the source idles.
    let other = db::connect(&backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&other, "main", &passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&other, "main").unwrap();
    other.pragma_update(None, "locking_mode", "EXCLUSIVE").unwrap();
    other.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0)).unwrap();
    drop(other);

    assert_eq!(fingerprint(&backup), before, "the backup's bytes and time are unchanged");
}

// 031 FR-007: a backup another program holds exclusively is reported in use.
#[test]
fn a_backup_in_use_is_reported_as_in_use() {
    let world = World::new();
    let backup = world.backup(1);
    let holder = db::connect(&backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&holder, "main", &passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&holder, "main").unwrap();
    // Another copy of the app that has the file open and has written to it.
    holder.execute_batch("BEGIN EXCLUSIVE").unwrap();

    let err = world
        .open_source(&backup, &Scripted::answering([Some((TEST_PASSPHRASE, None))]))
        .unwrap_err();

    assert!(matches!(err.code.as_str(), "DATABASE_IN_USE"), "{}", err.code);
    drop(holder);
    assert_eq!(world.source_count(), 0);
}

// 031 FR-004: the open database's own file, a link to it and another name for
// it are refused before they are read, and its lock is untouched.
#[test]
fn the_open_database_itself_is_refused_and_keeps_its_lock() {
    let world = World::new();
    let own = world.path();
    let hard = world.dir.path().join("Hard.hoplodex");
    fs::hard_link(&own, &hard).unwrap();
    #[allow(unused_mut)] // only the unix build adds the symlink
    let mut paths = vec![own.clone(), hard];
    #[cfg(unix)]
    {
        let soft = world.dir.path().join("Soft.hoplodex");
        std::os::unix::fs::symlink(&own, &soft).unwrap();
        paths.push(soft);
    }
    for path in paths {
        world.session.hold_pick(world.id(), PickKind::BackupFile, path.clone()).unwrap();
        let err = world.open_source(&path, &never_asked()).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{}", path.display());
    }

    // Its lock survived: a second connection still can't take the file.
    let second = db::connect(&own, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&second, "main", &passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&second, "main").unwrap();
    second.busy_timeout(std::time::Duration::ZERO).unwrap();
    let busy = second.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0));
    assert!(busy.is_err(), "the open database is still locked against a second connection");
    assert_eq!(world.source_count(), 0);
}

// 031 FR-002: a file picked outside the backup folder opens, once, and a path
// the user never picked or listed does not.
#[test]
fn only_a_listed_or_picked_file_opens() {
    let world = World::new();
    let elsewhere = TempDir::new().unwrap();
    let copy = elsewhere.path().join("Kept on a USB stick.hoplodex");
    fs::copy(world.path(), &copy).unwrap();

    let err = world.open_source(&copy, &never_asked()).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");

    world.session.hold_pick(world.id(), PickKind::BackupFile, copy.clone()).unwrap();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    world.open_source(&copy, &script).unwrap();
    assert_eq!(world.source_count(), 1);
}

// 031 FR-007: files that are not this database's backup are refused with
// their reasons, nothing is left open and a normal save still works.
#[test]
fn damaged_foreign_and_newer_files_are_refused_and_change_nothing() {
    let world = World::new();
    let good = world.backup(1);
    let bytes = fs::read(&good).unwrap();
    fs::create_dir_all(world.folder()).unwrap();
    let named = |tag: &str, days: i64| {
        let made = world.clock.now() - jiff::SignedDuration::from_hours(24 * days);
        let name =
            backups::backup_file_name("Mine", &made, &world.database_id(), BackupKind::Regular);
        world.folder().join(name.replace(".hoplodex", &format!(" {tag}.hoplodex")))
    };

    // Truncated.
    let truncated = named("truncated", 2);
    fs::write(&truncated, &bytes[..bytes.len() / 3]).unwrap();
    // Not a database at all.
    let text = named("text", 3);
    fs::write(&text, b"this is not a database, it is only text").unwrap();
    // Empty.
    let empty = named("empty", 4);
    fs::write(&empty, b"").unwrap();
    // Another database's.
    let other = {
        let config = TempDir::new().unwrap();
        let (session, _) = test_session_at(&config.path().join("od"), ManualClock::at(START));
        let machine = MachineSettings::load(config.path()).unwrap();
        let path = world.dir.path().join("Other.hoplodex");
        lifecycle::create(&session, &machine, &path, &passphrase()).unwrap();
        let copy = named("other", 5);
        lifecycle::close_normal(
            &session,
            session.current_id(),
            &machine,
            hoplodex_lib::models::database::CloseReason::Closed,
        )
        .unwrap();
        fs::copy(&path, &copy).unwrap();
        copy
    };
    // A later layout than this build knows.
    let newer = named("newer", 6);
    fs::copy(&good, &newer).unwrap();
    {
        let conn = db::connect(&newer, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        db::cipher::key(&conn, "main", &passphrase()).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (name, applied_at) VALUES ('9999_from_the_future', 'now')",
            [],
        )
        .unwrap();
    }

    for (file, code) in [
        (&truncated, &["DATABASE_DAMAGED", "PASSPHRASE_CANCELLED"][..]),
        (&text, &["PASSPHRASE_CANCELLED"]),
        (&empty, &["PASSPHRASE_CANCELLED"]),
        (&other, &["RESTORE_NOT_THIS_DATABASE"]),
        (&newer, &["DATABASE_NEWER_VERSION"]),
    ] {
        let before = fingerprint(file);
        let err = world
            .open_source(file, &Scripted::answering([Some((TEST_PASSPHRASE, None))]))
            .unwrap_err();
        assert!(code.contains(&err.code.as_str()), "{}: {}", file.display(), err.code);
        assert_eq!(fingerprint(file), before, "{} was left alone", file.display());
    }

    assert_eq!(world.source_count(), 0);
    world.add_firearm("Colt", "Python", "STILL-WORKS");
}

// 031 FR-006: closing the sources closes every one and leaves no copy.
#[test]
fn closing_the_sources_closes_every_one() {
    let world = World::new();
    world.open_typed(&world.backup(1));
    world.open_typed(&world.backup(2));
    assert_eq!(world.source_count(), 2);

    restore::close_restore_sources(&world.session, world.id()).unwrap();
    restore::close_restore_sources(&world.session, world.id()).unwrap();

    assert_eq!(world.source_count(), 0);
    assert_eq!(temp_copies(&world), 0);
}

// 031 FR-006: a request naming another session changes nothing.
#[test]
fn a_late_request_for_another_session_is_refused() {
    let world = World::new();
    world.open_typed(&world.backup(1));
    let late = SessionId::from_request(world.id().get() + 100).unwrap();

    let err = restore::close_restore_sources(&world.session, late).unwrap_err();

    assert_eq!(err.code, "DATABASE_CLOSED");
    assert_eq!(world.source_count(), 1);
}
