//! Automatic backups at close, rotation, listing, deleting them all, and a
//! backup opened directly (003 FR-025–FR-029, SC-004, SC-005; 003 research.md §7,
//! §9; 003 data-model.md "Backup files"). Real SQLCipher files in temp
//! directories, a manual clock with its own time zone, and machine settings
//! in a temp config directory.

use crate::support;

use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::mounts::ops as mounts;
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::db;
use hoplodex_lib::models::database::{
    BackupFailureReason, BackupInfo, BackupLocationInput, BackupOutcome, BackupSettingsInput,
    CloseOutcome, CloseReason, ExistingBackupsChoice, NoteKind, OperationKind,
};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::backups;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::machine_settings::{MachineSettings, UnfinishedBackup};
use hoplodex_lib::services::sandbox::{Need, Reach};
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use serde_json::{Value, json};
use support::{ManualClock, TestEvents, passphrase, peek, test_session_at};
use tempfile::TempDir;

/// 14:30:05 on 25 September 2026 in a UTC+2 time zone, 12:30:05 UTC.
const START: &str = "2026-09-25T14:30:05+02:00";

/// A throwaway world on a manual clock: a folder for databases, a config
/// directory for `machine.json`, and a session reporting to a recorder.
struct World {
    dir: TempDir,
    _config: TempDir,
    machine: MachineSettings,
    session: Session,
    events: Arc<TestEvents>,
    clock: Arc<ManualClock>,
}

impl World {
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            dir: TempDir::new().unwrap(),
            machine: MachineSettings::load(config.path()).unwrap(),
            _config: config,
            session,
            events,
            clock,
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn default_folder(&self) -> PathBuf {
        self.dir.path().join("HoploDex backups")
    }

    /// Creates "Mine" and leaves it open.
    fn create(&self) {
        lifecycle::create(&self.session, &self.machine, &self.path(), &passphrase()).unwrap();
    }

    fn open(&self) {
        lifecycle::open(&self.session, &self.machine, &self.path(), &passphrase(), false).unwrap();
    }

    fn close(&self) -> CloseOutcome {
        lifecycle::close_normal(
            &self.session,
            self.session.current_id(),
            &self.machine,
            CloseReason::Closed,
        )
        .unwrap()
    }

    /// A change to the collection: a new firearm.
    fn change(&self) {
        let serial = db::random_hex(4).unwrap();
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Colt", "Python", &serial),
                    false,
                    None,
                )
            })
            .unwrap();
    }

    /// Makes the file about `bytes` bigger, so a copy takes several chunks.
    fn grow(&self, bytes: usize) {
        let filler = db::random_hex(bytes / 2).unwrap();
        self.session
            .write(self.session.current_id(), |conn| {
                conn.execute_batch(db::upgrade::testing::FILLER).unwrap();
                conn.execute("INSERT INTO filler (content) VALUES (?1)", [filler]).unwrap();
                Ok(())
            })
            .unwrap();
    }

    fn database_id(&self) -> String {
        self.session
            .inspect(self.session.current_id(), |open| Ok(open.database_id.clone()))
            .unwrap()
    }

    /// Every firearm's `(id, uid)` in the open database, by id.
    fn firearm_uids(&self) -> Vec<(i64, String)> {
        self.session.read(self.session.current_id(), |conn| Ok(uids(conn))).unwrap()
    }

    fn firearm_count(&self) -> i64 {
        self.session
            .read(self.session.current_id(), |conn| {
                conn.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0))
                    .map_err(CommandError::from_db)
            })
            .unwrap()
    }

    /// `(changes_waiting, last_backup_at)` of the open database.
    fn backup_record(&self) -> (bool, Option<String>) {
        self.session
            .read(self.session.current_id(), |conn| {
                conn.query_row("SELECT changes_waiting, last_backup_at FROM app_state", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .map_err(CommandError::from_db)
            })
            .unwrap()
    }

    fn set_backups(&self, enabled: bool, keep_count: i64, location: BackupLocationInput) {
        // Backups already at an old location stay there, as before 003 FR-026
        // asked about them; backup_location_change_test covers the rest.
        let existing_backups = Some(ExistingBackupsChoice::Leave);
        databases::update_backup_settings(
            &self.session,
            self.session.current_id(),
            &self.machine,
            &BackupSettingsInput { enabled, keep_count, location, existing_backups },
            &Reach::Unconfined,
        )
        .unwrap();
    }

    /// This database's backups in `folder`, newest first.
    fn backups_in(&self, folder: &Path, database_id: &str) -> Vec<BackupInfo> {
        backups::list(folder, database_id).unwrap()
    }

    fn file_names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .map(|entries| {
                entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn next_day(&self) {
        self.clock.advance(jiff::SignedDuration::from_hours(24));
    }
}

fn uids(conn: &rusqlite::Connection) -> Vec<(i64, String)> {
    let mut stmt = conn.prepare("SELECT id, uid FROM firearms ORDER BY id").unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap()
}

fn notices(events: &TestEvents) -> Vec<Value> {
    events.payloads("notice")
}

// --- Close triggers ---------------------------------------------------------

// 003 US3-1
#[test]
fn a_close_after_changes_makes_one_backup_then_clears_the_changes() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();

    let outcome = world.close();

    assert_eq!(outcome, CloseOutcome::backup(BackupOutcome::Made));
    assert_eq!(
        World::file_names(&world.default_folder()),
        vec![format!("Mine 2026-09-25 143005 {}.hoplodex", &id[..8])],
        "one backup, named for the database, the local time and its id"
    );
    world.open();
    assert_eq!(world.backup_record(), (false, Some("2026-09-25T12:30:05Z".to_owned())));
}

// 003 US3-1a
#[test]
fn a_second_close_the_same_day_makes_none_but_the_next_days_close_does() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    world.open();
    world.change();
    world.clock.set("2026-09-25T23:30:00+02:00");
    assert_eq!(world.close().backup, BackupOutcome::AlreadyToday);
    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 1);

    // Still the 25th in UTC, but the 26th where the computer is: a new day
    // (003 US3-1a), with the changes of the last session still waiting.
    world.clock.set("2026-09-26T00:30:00+02:00");
    world.open();
    assert!(world.backup_record().0, "the changes are still waiting");
    assert_eq!(world.close().backup, BackupOutcome::Made);
    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 2);
}

#[test]
fn deleting_all_backups_lifts_the_once_a_day_limit() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    world.open();
    backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    )
    .unwrap();
    world.change();
    world.clock.set("2026-09-25T18:00:00+02:00");

    assert_eq!(world.close().backup, BackupOutcome::Made, "otherwise no backup would be left");
    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 1);
    world.open();
    assert!(!world.backup_record().0, "the changes are in the new backup");
}

#[test]
fn a_backup_from_today_removed_outside_the_app_lifts_the_limit_too() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world.close();
    world.open();
    world.change();
    world.clock.set("2026-09-25T18:00:00+02:00");
    assert_eq!(world.close().backup, BackupOutcome::AlreadyToday);

    let today = world.backups_in(&world.default_folder(), &id);
    fs::remove_file(&today[0].path).unwrap();
    // One from an earlier day doesn't count against today.
    fs::write(
        world.default_folder().join(format!("Mine 2026-09-24 101010 {}.hoplodex", &id[..8])),
        b"",
    )
    .unwrap();
    world.open();

    assert_eq!(world.close().backup, BackupOutcome::Made, "the waiting changes are backed up");
    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 2);
}

#[cfg(unix)]
#[test]
fn an_unreadable_backup_location_keeps_the_once_a_day_limit() {
    let world = World::new();
    world.create();
    let folder = world.dir.path().join("Backups");
    fs::create_dir(&folder).unwrap();
    world.set_backups(true, 5, BackupLocationInput::Custom { path: path_text(&folder) });
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    world.open();
    world.change();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    let outcome = world.close();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(outcome.backup, BackupOutcome::AlreadyToday, "not reported as a failure");
}

#[test]
fn an_unchanged_session_makes_no_backup() {
    let world = World::new();
    world.create();
    assert_eq!(world.close().backup, BackupOutcome::NotDue);
    world.open();
    assert_eq!(world.close().backup, BackupOutcome::NotDue);

    assert!(!world.default_folder().exists(), "no backup folder is made for nothing");
}

#[test]
fn with_backups_off_none_is_made_and_the_existing_ones_are_kept() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world.close();

    world.open();
    world.set_backups(false, 5, BackupLocationInput::Default);
    world.change();
    world.next_day();
    assert_eq!(world.close().backup, BackupOutcome::Off);

    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 1);
    world.open();
    assert!(world.backup_record().0, "the changes stay waiting (003 US3-8)");
}

#[test]
fn a_dropped_connection_leaves_the_changes_waiting_for_the_next_close() {
    let world = World::new();
    world.create();
    world.change();
    // A crash: the connection goes without a close.
    drop(world.session.take(world.session.current_id()));

    world.open();
    assert_eq!(world.backup_record(), (true, None), "003 US3-1b");
    assert_eq!(world.close().backup, BackupOutcome::Made);
}

// --- Rotation and listing ---------------------------------------------------

#[test]
fn rotation_keeps_the_latest_and_deletes_only_once_the_new_backup_is_complete() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.set_backups(true, 3, BackupLocationInput::Default);
    for _ in 0..3 {
        world.change();
        world.close();
        world.open();
        world.next_day();
    }
    let before = world.backups_in(&world.default_folder(), &id);
    assert_eq!(before.len(), 3);

    // While the fourth is being copied, the oldest is still there.
    let counted = Arc::new(Mutex::new(Vec::new()));
    let (folder, database_id, seen) = (world.default_folder(), id.clone(), counted.clone());
    world.events.on_event(move |event, _| {
        if event == "backup:progress" {
            seen.lock().unwrap().push(backups::list(&folder, &database_id).unwrap().len());
        }
    });
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    assert!(counted.lock().unwrap().iter().all(|count| *count == 3), "{counted:?}");
    let after = world.backups_in(&world.default_folder(), &id);
    assert_eq!(after.len(), 3);
    assert!(!after.iter().any(|b| b.path == before[2].path), "the oldest was deleted");
    assert!(!Path::new(&before[2].path).exists());
    assert_eq!(after[1].path, before[0].path);
}

#[test]
fn listing_takes_only_this_databases_backups_newest_first() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let shared = world.dir.path().join("Shared backups");
    fs::create_dir(&shared).unwrap();
    world.set_backups(true, 5, BackupLocationInput::Custom { path: path_text(&shared) });
    for _ in 0..2 {
        world.change();
        world.close();
        world.open();
        world.next_day();
    }
    let id8 = &id[..8];
    for stray in [
        format!("Mine 2026-09-28 101010 {id8}.hoplodex.partial"),
        "Mine 2026-09-28 101010 0badc0de.hoplodex".to_owned(),
        format!("Mine 2026-9-28 1010 {id8}.hoplodex"),
        format!("Mine {id8}.hoplodex"),
        "notes.txt".to_owned(),
    ] {
        fs::write(shared.join(stray), b"not a backup of Mine").unwrap();
    }

    let listed = world.backups_in(&shared, &id);

    let names: Vec<&str> = listed.iter().map(|b| b.file_name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            format!("Mine 2026-09-26 143005 {id8}.hoplodex"),
            format!("Mine 2026-09-25 143005 {id8}.hoplodex"),
        ]
    );
    assert_eq!(listed[0].made_at, "2026-09-26T14:30:05");
    assert_eq!(listed[0].size_bytes, fs::metadata(&listed[0].path).unwrap().len());
    // Renamed in the file manager, it is still this database's.
    let renamed = shared.join(format!("Old name 2026-09-20 080000 {id8}.hoplodex"));
    fs::rename(&listed[1].path, &renamed).unwrap();
    assert_eq!(world.backups_in(&shared, &id)[1].path, path_text(&renamed));
}

// --- Contents of a backup ---------------------------------------------------

#[test]
fn a_backup_opens_with_the_passphrase_without_the_marker_or_pending_changes() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world
        .session
        .write(world.session.current_id(), |conn| {
            conn.execute(
                "INSERT INTO pending_changes (id, kind, mode, target_id, label, form_version,
                                              values_json, saved_at)
                 VALUES (1, 'firearm', 'add', NULL, 'New firearm', 1, '{}', ?1)",
                [db::now_utc()],
            )
            .map_err(CommandError::from_db)
        })
        .unwrap();
    world.close();

    let backup = &world.backups_in(&world.default_folder(), &id)[0];
    let conn = peek(Path::new(&backup.path));
    let (marker, made_at, of_name, backup_id): (Option<String>, String, String, String) = conn
        .query_row(
            "SELECT open_machine_id, backup_made_at, backup_of_name, database_id FROM app_state",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(marker, None);
    assert_eq!(made_at, "2026-09-25T12:30:05Z");
    assert_eq!(of_name, "Mine");
    assert_eq!(backup_id, id, "a backup keeps the identity until opened directly");
    let pending: i64 =
        conn.query_row("SELECT count(*) FROM pending_changes", [], |r| r.get(0)).unwrap();
    assert_eq!(pending, 0);
    let firearms: i64 = conn.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0)).unwrap();
    assert_eq!(firearms, 1);
    assert_eq!(
        World::file_names(&world.default_folder()).len(),
        1,
        "nothing but the backup is left in the folder"
    );
}

#[test]
fn a_backup_opened_directly_becomes_its_own_database() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world.close();
    let backup = PathBuf::from(&world.backups_in(&world.default_folder(), &id)[0].path);

    lifecycle::open(&world.session, &world.machine, &backup, &passphrase(), false).unwrap();

    let new_id = world.database_id();
    assert_ne!(new_id, id, "003 research.md §9: a new identity");
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    let note = status.notes.opened_backup.expect("the opened-backup note");
    assert_eq!(note.backup_of_name, "Mine");
    assert_eq!(note.made_at, "2026-09-25T12:30:05Z");
    databases::dismiss_note(&world.session, world.session.current_id(), NoteKind::OpenedBackup)
        .unwrap();
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!(status.notes.opened_backup, None, "shown once");
    world.close();

    let conn = peek(&backup);
    let (stamp, stored_id): (Option<String>, String) = conn
        .query_row("SELECT backup_made_at, database_id FROM app_state", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((stamp, stored_id), (None, new_id));
}

// --- The upgrade stamp (009 FR-013, 009 data-model.md) ------------------------

/// Sets `app_state.backup_before_upgrade_to` on a backup file by a raw
/// `UPDATE`, as a backup made before an upgrade would carry it.
fn mark_as_made_before_an_upgrade(backup: &Path, version: &str) {
    let conn = rusqlite::Connection::open(backup).expect("could not open the backup");
    conn.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    let changed = conn
        .execute("UPDATE app_state SET backup_before_upgrade_to = ?1", [version])
        .expect("app_state.backup_before_upgrade_to exists");
    assert_eq!(changed, 1);
}

fn stored_upgrade_stamp(conn: &rusqlite::Connection) -> Option<String> {
    conn.query_row("SELECT backup_before_upgrade_to FROM app_state", [], |r| r.get(0)).unwrap()
}

/// 009 FR-013: the stamp that names the version a backup was made before
/// upgrading to is set only in such a backup, and is housekeeping once the
/// file is opened or restored.
#[test]
fn the_upgrade_stamp_is_empty_in_a_new_database_and_cleared_when_a_backup_is_opened_directly() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let in_use = world
        .session
        .read(world.session.current_id(), |conn| Ok(stored_upgrade_stamp(conn)))
        .unwrap();
    assert_eq!(in_use, None, "a database made now has no stamp");
    world.change();
    world.close();
    let backup = PathBuf::from(&world.backups_in(&world.default_folder(), &id)[0].path);
    mark_as_made_before_an_upgrade(&backup, "9.9.9");
    assert_eq!(stored_upgrade_stamp(&peek(&backup)), Some("9.9.9".to_owned()));

    lifecycle::open(&world.session, &world.machine, &backup, &passphrase(), false).unwrap();
    let opened = world
        .session
        .read(world.session.current_id(), |conn| Ok(stored_upgrade_stamp(conn)))
        .unwrap();
    assert_eq!(opened, None, "opening the backup directly clears it");
    world.close();
    assert_eq!(stored_upgrade_stamp(&peek(&backup)), None, "and the file keeps it cleared");
}

#[test]
fn the_upgrade_stamp_is_cleared_when_a_backup_is_restored() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    mark_as_made_before_an_upgrade(Path::new(&backup.path), "9.9.9");

    world.open();
    // The backup made before restoring is named for the minute, so it
    // needs a later one than the backup being restored.
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    let restored = world
        .session
        .read(world.session.current_id(), |conn| Ok(stored_upgrade_stamp(conn)))
        .unwrap();
    assert_eq!(restored, None);
}

/// 003 FR-018: a quit or a shutdown that comes while the keyring is asked
/// during a restore over the open database waits for the keyring's answer, and
/// the database isn't reopened after it.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_while_the_keyring_asks_during_a_restore_waits_and_does_not_reopen_the_database() {
    the_app_ends_while_the_keyring_asks_during_a_restore(lifecycle::quit);
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_shutdown_while_the_keyring_asks_during_a_restore_waits_and_does_not_reopen_the_database() {
    the_app_ends_while_the_keyring_asks_during_a_restore(lifecycle::will_shut_down);
}

/// 003 FR-033: a lock that comes after a shutdown has ended the session a
/// restore stepped away from does not send the page to the chooser again.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_lock_after_a_shutdown_during_a_restore_does_not_leave_for_the_chooser_again() {
    let (world, ended) =
        the_app_ends_while_the_keyring_asks_during_a_restore(lifecycle::will_shut_down);
    lifecycle::will_sleep(&world.session, &world.machine);
    let told = world.events.payloads("session:closed");
    assert_eq!(told.iter().filter(|p| p["sessionId"] == json!(ended)).count(), 1);
    assert!(notices(&world.events).is_empty(), "{:?}", notices(&world.events));
}

/// 003 FR-018: a quit or a shutdown that comes while the keyring is asked
/// during a restore whose page has left for the chooser closes a database that
/// is open, or opened meanwhile, before it waits for the keyring's answer.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_while_the_keyring_asks_closes_the_database_open_at_that_time_first() {
    the_app_ends_while_another_database_is_open(lifecycle::quit, true);
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_shutdown_while_the_keyring_asks_closes_the_database_open_at_that_time_first() {
    the_app_ends_while_another_database_is_open(lifecycle::will_shut_down, true);
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_while_the_keyring_asks_closes_a_database_opened_while_it_waits() {
    the_app_ends_while_another_database_is_open(lifecycle::quit, false);
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_shutdown_while_the_keyring_asks_closes_a_database_opened_while_it_waits() {
    the_app_ends_while_another_database_is_open(lifecycle::will_shut_down, false);
}

/// A restore with a remembered passphrase is held at the keyring, its page
/// leaves for the chooser by a lock, and another database is opened: `end`
/// closes that one while the keyring is still unanswered (opened before `end`
/// starts, or after it is already waiting), then finishes once the keyring
/// answers, and the restore does not reopen its database.
#[cfg(feature = "upgrade-test-steps")]
fn the_app_ends_while_another_database_is_open(
    end: fn(&Session, &MachineSettings),
    open_before_ending: bool,
) {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let other = world.dir.path().join("Other.hoplodex");
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let ending = Arc::new(Mutex::new(None));
    let closed_while_asking = Arc::new(Mutex::new(None));
    let (spawned, seen) = (ending.clone(), closed_while_asking.clone());
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            let machine = MachineSettings::load(&config).unwrap();
            // The page leaves for the chooser.
            lifecycle::screen_locked(&session, &machine);
            let (asleep, ender_machine) =
                (session.clone(), MachineSettings::load(&config).unwrap());
            let start = move || std::thread::spawn(move || end(&asleep, &ender_machine));
            let ender = if open_before_ending {
                lifecycle::create(&session, &machine, &other, &passphrase()).unwrap();
                start()
            } else {
                let ender = start();
                // Long enough for the end to be waiting with nothing open.
                std::thread::sleep(Duration::from_millis(300));
                lifecycle::create(&session, &machine, &other, &passphrase()).unwrap();
                ender
            };
            // Far shorter than the wait for the keyring, so a failure ends here.
            let deadline = Instant::now() + Duration::from_secs(5);
            while session.is_open() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            *seen.lock().unwrap() = Some(!session.is_open() && !ender.is_finished());
            *spawned.lock().unwrap() = Some(ender);
        });

    let err = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let ender = ending.lock().unwrap().take().expect("the app was ending");
    ender.join().unwrap();

    assert_eq!(
        *closed_while_asking.lock().unwrap(),
        Some(true),
        "the other database was closed while the keyring was unanswered"
    );
    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(!world.session.is_open(), "the restore did not reopen its database");
}

/// Runs `end` from another thread while the keyring is asked during a restore
/// over the open database: it must not return while the keyring's call is
/// held, must return once it ends, and the restore must not reopen the
/// database.
#[cfg(feature = "upgrade-test-steps")]
fn the_app_ends_while_the_keyring_asks_during_a_restore(
    end: fn(&Session, &MachineSettings),
) -> (World, SessionId) {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.open();
    let ended = world.session.current_id();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let ending = Arc::new(Mutex::new(None));
    let returned_while_asking = Arc::new(Mutex::new(None));
    let (spawned, seen) = (ending.clone(), returned_while_asking.clone());
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            let (asleep, machine) = (session.clone(), MachineSettings::load(&config).unwrap());
            let ender = std::thread::spawn(move || end(&asleep, &machine));
            // Long enough for an end that doesn't wait to have returned.
            std::thread::sleep(Duration::from_millis(500));
            *seen.lock().unwrap() = Some(ender.is_finished());
            *spawned.lock().unwrap() = Some(ender);
        });

    let err = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let ender = ending.lock().unwrap().take().expect("the app was ending");
    ender.join().unwrap();

    assert_eq!(*returned_while_asking.lock().unwrap(), Some(false), "it waited for the keyring");
    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(!world.session.is_open());
    // The restored file is how this computer left it, for the chooser's
    // "changed since" (003 FR-040).
    let left = world.machine.recent_entry(&world.path()).unwrap().left_modified_at;
    assert!(left.is_some());
    assert_eq!(left, hoplodex_lib::services::machine_settings::modified_at(&world.path()));
    (world, ended)
}

/// Whether `done` becomes true within `limit`.
#[cfg(feature = "upgrade-test-steps")]
fn within(limit: Duration, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while !done() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Creates a database at `path` with one backup and leaves it closed.
#[cfg(feature = "upgrade-test-steps")]
fn closed_with_a_backup(world: &World, path: &Path) -> String {
    lifecycle::create(&world.session, &world.machine, path, &passphrase()).unwrap();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    world.backups_in(&world.default_folder(), &id).remove(0).path
}

/// 003 FR-018: a quit ends after its usual wait when a restore that failed to
/// reopen left a session id current with nothing open.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_ends_after_its_wait_when_a_session_id_is_current_with_nothing_open() {
    use db::upgrade::testing::Point;
    let world = World::new();
    let other = world.dir.path().join("Other.hoplodex");
    let other_backup = closed_with_a_backup(&world, &other);
    let backup = closed_with_a_backup(&world, &world.path());
    world.open();
    let id = world.database_id();
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let first = world.session.current_id();
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let left_over = Arc::new(Mutex::new(None));
    let ending = Arc::new(Mutex::new(None));
    let ended_while_asking = Arc::new(Mutex::new(None));
    let (found, spawned, seen) = (left_over.clone(), ending.clone(), ended_while_asking.clone());
    let new = hoplodex_lib::services::file_swap::new_path(&other);
    let _scope = db::upgrade::testing::scope(world.dir.path())
        .at_point(Point::BeforeReplace, move |conn| {
            if conn.path().is_some_and(|path| path.ends_with("Other.hoplodex")) {
                fs::write(&new, b"no database").unwrap();
            }
        })
        .before_passphrase_refresh(move || {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                return;
            }
            let machine = MachineSettings::load(&config).unwrap();
            lifecycle::screen_locked(&session, &machine);
            lifecycle::open(&session, &machine, &other, &passphrase(), false).unwrap();
            let failed = backups_ops::restore_backup(
                &session,
                &machine,
                &other_backup,
                &passphrase(),
                Target::Open(session.current_id()),
                false,
                &Reach::Unconfined,
            )
            .is_err();
            *found.lock().unwrap() = Some((failed, session.is_open(), session.current_id()));
            let session = session.clone();
            let ender = std::thread::spawn(move || lifecycle::quit(&session, &machine));
            *seen.lock().unwrap() = Some(within(Duration::from_secs(20), || ender.is_finished()));
            *spawned.lock().unwrap() = Some(ender);
        });

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::Open(first),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let ender = ending.lock().unwrap().take().expect("the app was ending");
    assert!(within(Duration::from_secs(30), || ender.is_finished()), "the quit ends");
    ender.join().unwrap();

    let (failed, open, current) = left_over.lock().unwrap().expect("the second restore ran");
    assert!(failed && !open, "the second restore failed to reopen its database");
    assert_ne!(current, SessionId::default());
    assert_eq!(
        *ended_while_asking.lock().unwrap(),
        Some(true),
        "the quit ended while the keyring was unanswered"
    );
}

/// 003 FR-018: a quit or a shutdown that comes before the keyring is asked,
/// while the restore still holds the database, waits for the keyring's answer
/// too.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_before_the_keyring_is_asked_during_a_restore_waits_for_its_answer() {
    the_app_ends_before_the_keyring_is_asked(lifecycle::quit);
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_shutdown_before_the_keyring_is_asked_during_a_restore_waits_for_its_answer() {
    the_app_ends_before_the_keyring_is_asked(lifecycle::will_shut_down);
}

#[cfg(feature = "upgrade-test-steps")]
fn the_app_ends_before_the_keyring_is_asked(end: fn(&Session, &MachineSettings)) {
    use db::upgrade::testing::Point;
    let world = World::new();
    let backup = closed_with_a_backup(&world, &world.path());
    world.open();
    let id = world.database_id();
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let ending = Arc::new(Mutex::new(None::<std::thread::JoinHandle<()>>));
    let returned_while_asking = Arc::new(Mutex::new(None));
    let (spawned, waited, seen) = (ending.clone(), ending.clone(), returned_while_asking.clone());
    let _scope = db::upgrade::testing::scope(world.dir.path())
        .at_point(Point::BeforeReplace, move |_| {
            let (session, machine) = (session.clone(), MachineSettings::load(&config).unwrap());
            *spawned.lock().unwrap() = Some(std::thread::spawn(move || end(&session, &machine)));
            // Long enough for the end to be waiting for the database.
            std::thread::sleep(Duration::from_millis(300));
        })
        .before_passphrase_refresh(move || {
            // Long enough for an end that doesn't wait to have returned.
            std::thread::sleep(Duration::from_millis(500));
            *seen.lock().unwrap() = waited.lock().unwrap().as_ref().map(|e| e.is_finished());
        });

    let err = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let ender = ending.lock().unwrap().take().expect("the app was ending");
    assert!(within(Duration::from_secs(30), || ender.is_finished()), "the app ends");
    ender.join().unwrap();

    assert_eq!(*returned_while_asking.lock().unwrap(), Some(false), "it waited for the keyring");
    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(!world.session.is_open(), "the restore did not reopen its database");
}

/// 003 FR-018: a quit waits for every restore still asking the keyring, one
/// that began after another's page left for the chooser not ending the wait.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_quit_waits_for_a_restore_still_asking_after_a_later_one_has_finished() {
    let world = World::new();
    let other = world.dir.path().join("Other.hoplodex");
    let mut backups = Vec::new();
    for path in [world.path(), other.clone()] {
        backups.push(closed_with_a_backup(&world, &path));
        lifecycle::open(&world.session, &world.machine, &path, &passphrase(), false).unwrap();
        let id = world.database_id();
        world.machine.set_passphrase_saved(&path, &id, true);
        world.close();
    }
    let later_backup = backups.remove(1);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let first = world.session.current_id();
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let ending = Arc::new(Mutex::new(None));
    let closed_while_asking = Arc::new(Mutex::new(None));
    let (spawned, seen) = (ending.clone(), closed_while_asking.clone());
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                return;
            }
            let machine = MachineSettings::load(&config).unwrap();
            lifecycle::screen_locked(&session, &machine);
            lifecycle::open(&session, &machine, &other, &passphrase(), false).unwrap();
            backups_ops::restore_backup(
                &session,
                &machine,
                &later_backup,
                &passphrase(),
                Target::Open(session.current_id()),
                false,
                &Reach::Unconfined,
            )
            .unwrap();
            let asleep = session.clone();
            let ender = std::thread::spawn(move || lifecycle::quit(&asleep, &machine));
            let closed = within(Duration::from_secs(5), || !session.is_open());
            // Long enough for an end that doesn't wait to have returned.
            std::thread::sleep(Duration::from_millis(500));
            *seen.lock().unwrap() = Some(closed && !ender.is_finished());
            *spawned.lock().unwrap() = Some(ender);
        });

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backups[0],
        &passphrase(),
        Target::Open(first),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let ender = ending.lock().unwrap().take().expect("the app was ending");
    assert!(within(Duration::from_secs(30), || ender.is_finished()), "the quit ends");
    ender.join().unwrap();

    assert_eq!(
        *closed_while_asking.lock().unwrap(),
        Some(true),
        "the second database was closed, and the quit still waited for the first restore"
    );
    assert!(!world.session.is_open());
}

/// 003 FR-033: a lock that comes while the keyring is asked during a restore
/// over the open database reaches a database opened meanwhile.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_screen_lock_while_the_keyring_asks_during_a_restore_closes_a_database_opened_meanwhile() {
    a_lock_while_the_keyring_asks_reaches_a_database_opened_meanwhile(|session, machine, _| {
        lifecycle::screen_locked(session, machine)
    });
}

#[cfg(feature = "upgrade-test-steps")]
#[test]
fn an_idle_lock_while_the_keyring_asks_during_a_restore_closes_a_database_opened_meanwhile() {
    a_lock_while_the_keyring_asks_reaches_a_database_opened_meanwhile(|session, machine, clock| {
        clock.advance(jiff::SignedDuration::from_hours(2));
        assert!(lifecycle::idle_tick(session, machine));
    });
}

#[cfg(feature = "upgrade-test-steps")]
fn a_lock_while_the_keyring_asks_reaches_a_database_opened_meanwhile(
    lock: fn(&Session, &MachineSettings, &ManualClock),
) {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let other = world.dir.path().join("Other.hoplodex");
    let (session, config, clock) =
        (world.session.clone(), world._config.path().to_owned(), world.clock.clone());
    let open_after = Arc::new(Mutex::new(None));
    let seen = open_after.clone();
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            let machine = MachineSettings::load(&config).unwrap();
            lifecycle::create(&session, &machine, &other, &passphrase()).unwrap();
            lock(&session, &machine, &clock);
            *seen.lock().unwrap() = Some(session.is_open());
        });

    let err = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(err.code, "DATABASE_CLOSED");
    assert_eq!(*open_after.lock().unwrap(), Some(false), "the database opened meanwhile is locked");
    assert!(!world.session.is_open());
}

/// The database installed meanwhile is the session's, with its own state: its
/// id is current, its idle clock runs and its path is set.
#[cfg(feature = "upgrade-test-steps")]
fn assert_second_database_kept_its_state(world: &World, second: &Path) {
    assert!(world.session.is_open(), "the second database is open");
    assert_ne!(world.session.current_id(), SessionId::default());
    assert!(world.session.idle().idle_minutes().is_some(), "its idle clock runs");
    assert_eq!(world.session.open_path().as_deref(), Some(second));
}

/// A lock always reaches the open database: the session state is cleared only
/// for the session it belongs to, so a page leaving for the chooser leaves a
/// database installed at that moment alone.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_restore_page_leaving_for_the_chooser_keeps_the_state_of_a_database_installed_at_that_step() {
    use db::upgrade::testing::Clearing;
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let second = world.dir.path().join("Other.hoplodex");
    let (session, config, clock) =
        (world.session.clone(), world._config.path().to_owned(), world.clock.clone());
    let (installed, path) = (Arc::new(Mutex::new(None)), second.clone());
    let seen = installed.clone();
    let _scope = db::upgrade::testing::scope(world.dir.path())
        .before_session_clear({
            let (session, config) = (world.session.clone(), world._config.path().to_owned());
            move |clearing| {
                assert_eq!(clearing, Clearing::Leave);
                let machine = MachineSettings::load(&config).unwrap();
                lifecycle::create(&session, &machine, &path, &passphrase()).unwrap();
                *seen.lock().unwrap() = Some(session.current_id());
            }
        })
        .before_passphrase_refresh(move || {
            let machine = MachineSettings::load(&config).unwrap();
            clock.advance(jiff::SignedDuration::from_hours(2));
            assert!(lifecycle::idle_tick(&session, &machine));
        });

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();

    let second_id = installed.lock().unwrap().expect("a database was installed at the step");
    assert_eq!(world.session.current_id(), second_id);
    assert_second_database_kept_its_state(&world, &second);
    lifecycle::will_sleep(&world.session, &world.machine);
    assert!(!world.session.is_open(), "a later sleep closes it");
}

/// The same for a database taken from the session: one installed at that
/// step keeps its state.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn taking_a_database_keeps_the_state_of_one_installed_at_that_step() {
    use db::upgrade::testing::Clearing;
    let world = World::new();
    world.create();
    let first = world.session.current_id();
    let second = world.dir.path().join("Other.hoplodex");
    let installed = Arc::new(Mutex::new(None));
    let (seen, path) = (installed.clone(), second.clone());
    let _scope = db::upgrade::testing::scope(world.dir.path()).before_session_clear({
        let (session, config) = (world.session.clone(), world._config.path().to_owned());
        move |clearing| {
            assert_eq!(clearing, Clearing::Take);
            // Once: the later lock closes the second database by a take too.
            if seen.lock().unwrap().is_some() {
                return;
            }
            let machine = MachineSettings::load(&config).unwrap();
            lifecycle::create(&session, &machine, &path, &passphrase()).unwrap();
            *seen.lock().unwrap() = Some(session.current_id());
        }
    });

    let taken = world.session.take(first).expect("the first database was open");
    drop(taken);

    let second_id = installed.lock().unwrap().expect("a database was installed at the step");
    assert_eq!(world.session.current_id(), second_id);
    assert_second_database_kept_its_state(&world, &second);
    lifecycle::screen_locked(&world.session, &world.machine);
    assert!(!world.session.is_open(), "a later screen lock closes it");
}

/// 003 FR-037: a sleep that comes once a restore is replacing the file locks,
/// and doesn't say the restore was stopped and the database left as it was.
#[test]
fn a_sleep_while_the_file_is_replaced_does_not_report_the_restore_stopped() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.open();
    world.change();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let sleeper = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&sleeper);
    let _scope = db::upgrade::testing::scope(world.dir.path()).at_point(
        db::upgrade::testing::Point::BeforeReplace,
        move |_| {
            let (session, machine) = (session.clone(), MachineSettings::load(&config).unwrap());
            let asleep = session.clone();
            *slot.lock().unwrap() =
                Some(std::thread::spawn(move || lifecycle::will_sleep(&asleep, &machine)));
            let deadline = Instant::now() + Duration::from_secs(10);
            while !session.closing_immediately() {
                assert!(Instant::now() < deadline, "the sleep never began");
                std::thread::sleep(Duration::from_millis(1));
            }
        },
    );

    let err = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    sleeper.lock().unwrap().take().expect("the sleep came").join().unwrap();

    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(!world.session.is_open());
    let kinds: Vec<_> = notices(&world.events).iter().map(|n| n["kind"].clone()).collect();
    assert_eq!(kinds, ["closed"], "the lock is reported, and nothing as stopped");
    world.open();
    assert_eq!(world.firearm_count(), 1, "the restore was applied");
}

/// 003 FR-018, FR-034: an idle lock while the keyring is asked after an open
/// is a lock too, and the open says so.
#[test]
fn an_idle_lock_while_the_keyring_asks_after_an_open_is_reported_as_a_lock() {
    let world = World::new();
    world.create();
    world.close();

    let err = lifecycle::open_then(
        &world.session,
        &world.machine,
        &world.path(),
        &passphrase(),
        false,
        |_| {
            world.clock.advance(jiff::SignedDuration::from_hours(1));
            assert!(lifecycle::idle_tick(&world.session, &world.machine));
        },
    )
    .unwrap_err();

    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(err.message.contains("locked it at once"), "{err:?}");
    assert!(!world.session.is_open());
}

/// 003 FR-033, FR-037: a keyring that answers after a sleep has locked the
/// opened database leaves alone what was started since, such as an upgrade.
#[test]
fn a_late_keyring_answer_after_a_sleep_does_not_stop_a_later_operation() {
    let world = World::new();
    world.create();
    world.close();
    let mut later = None;

    let err = lifecycle::open_then(
        &world.session,
        &world.machine,
        &world.path(),
        &passphrase(),
        false,
        |_| {
            lifecycle::will_sleep(&world.session, &world.machine);
            later = Some(world.session.operations().begin(OperationKind::Upgrade, None).unwrap());
        },
    )
    .unwrap_err();

    assert!(err.message.contains("locked it at once"), "{err:?}");
    assert!(later.is_some());
    assert!(!world.session.operations().is_canceled());
}

/// 003 FR-028 (#240): a database opened again from the chooser, while the
/// keyring is still asked, already says which backup's passphrase it opens
/// with, and says it only once.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn an_open_while_the_keyring_asks_after_a_lock_names_the_backups_passphrase() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);
    world.machine.set_passphrase_saved(&world.path(), &id, true);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let ended = world.session.current_id();
    let (session, config, path) =
        (world.session.clone(), world._config.path().to_owned(), world.path());
    let shown = Arc::new(Mutex::new(None));
    let found = shown.clone();
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            let machine = MachineSettings::load(&config).unwrap();
            databases::lock_database(&session, ended, &machine, None).ok();
            lifecycle::open(&session, &machine, &path, &passphrase(), false).unwrap();
            let status = databases::database_status(&session, &machine).unwrap();
            *found.lock().unwrap() = Some(status.notes.restored_with_passphrase_of.is_some());
        });

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(ended),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(*shown.lock().unwrap(), Some(true));
    world.close();
    world.open();
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!(status.notes.restored_with_passphrase_of, None);
}

/// 003 FR-033: a restore whose keyring answers late leaves alone a later
/// restore that is still asking, so a lock still reaches the later one's page.
#[cfg(feature = "upgrade-test-steps")]
#[test]
fn a_late_keyring_answer_does_not_stop_a_lock_reaching_a_later_restore() {
    let world = World::new();
    let other = world.dir.path().join("Other.hoplodex");
    let mut backups = Vec::new();
    for path in [world.path(), other.clone()] {
        lifecycle::create(&world.session, &world.machine, &path, &passphrase()).unwrap();
        let id = world.database_id();
        world.change();
        assert_eq!(world.close().backup, BackupOutcome::Made);
        backups.push(world.backups_in(&world.default_folder(), &id).remove(0).path);
        world.machine.set_passphrase_saved(&path, &id, true);
    }
    let later_backup = backups.remove(1);
    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    let first = world.session.current_id();
    let (session, config) = (world.session.clone(), world._config.path().to_owned());
    let (asked, asking) = std::sync::mpsc::channel();
    let (answer, answered) = std::sync::mpsc::channel::<()>();
    let (asking, answered) = (Mutex::new(asking), Mutex::new(answered));
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let later = Arc::new(Mutex::new(None));
    let spawned = later.clone();
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                asked.send(()).unwrap();
                answered.lock().unwrap().recv().unwrap();
                return;
            }
            let machine = MachineSettings::load(&config).unwrap();
            databases::lock_database(&session, first, &machine, None).ok();
            lifecycle::open(&session, &machine, &other, &passphrase(), false).unwrap();
            let id = session.current_id();
            let (session, backup) = (session.clone(), later_backup.clone());
            let restore = std::thread::spawn(move || {
                backups_ops::restore_backup(
                    &session,
                    &machine,
                    &backup,
                    &passphrase(),
                    Target::Open(id),
                    false,
                    &Reach::Unconfined,
                )
                .map(|_| ())
            });
            *spawned.lock().unwrap() = Some((id, restore));
            asking.lock().unwrap().recv_timeout(Duration::from_secs(60)).unwrap();
        });

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backups[0],
        &passphrase(),
        Target::Open(first),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    let (id, restore) = later.lock().unwrap().take().unwrap();
    databases::lock_database(&world.session, id, &world.machine, None).ok();
    let told = world.events.payloads("session:closed").iter().any(|p| p["sessionId"] == json!(id));
    answer.send(()).unwrap();
    restore.join().unwrap().unwrap_err();

    assert!(told, "the lock sent the later restore's page to the chooser at once");
}

// --- Failures, skips and progress -------------------------------------------

fn assert_failed_and_waiting(world: &World, outcome: CloseOutcome, reason: BackupFailureReason) {
    assert_eq!(
        outcome,
        CloseOutcome { backup: BackupOutcome::Failed, failure_reason: Some(reason) }
    );
    assert_eq!(
        notices(&world.events).last(),
        Some(&json!({
            "kind": "backupFailed",
            "databasePath": path_text(&world.path()),
            "reason": reason,
        }))
    );
    world.open();
    assert!(world.backup_record().0, "the changes stay waiting");
}

#[test]
fn a_missing_backup_location_still_closes_and_leaves_the_changes_waiting() {
    let world = World::new();
    world.create();
    let gone = world.dir.path().join("Unplugged drive/Backups");
    world.set_backups(true, 5, BackupLocationInput::Custom { path: path_text(&gone) });
    world.change();

    let outcome = world.close();

    assert!(!world.session.is_open(), "the close went ahead");
    assert!(!gone.exists(), "a missing custom folder is not made");
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::LocationUnavailable);
}

#[cfg(unix)]
#[test]
fn an_unwritable_backup_location_fails_the_backup() {
    let world = World::new();
    world.create();
    let locked = world.dir.path().join("Read only");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    world.set_backups(true, 5, BackupLocationInput::Custom { path: path_text(&locked) });
    world.change();

    let outcome = world.close();

    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(World::file_names(&locked).is_empty());
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::LocationUnavailable);
}

#[test]
fn a_file_already_at_the_partial_name_fails_the_backup_and_is_left_alone() {
    // #63: the partial's name is predictable, so what is at it is not ours.
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    fs::create_dir_all(world.default_folder()).unwrap();
    let planted = world
        .default_folder()
        .join(format!("Mine 2026-09-25 143005 {}.hoplodex.partial", &id[..8]));
    fs::write(&planted, b"somebody else's file").unwrap();

    let outcome = world.close();

    assert_eq!(fs::read(&planted).unwrap(), b"somebody else's file", "not truncated or removed");
    assert_eq!(world.machine.unfinished_backup(), None, "nothing is recorded to sweep");
    assert_eq!(World::file_names(&world.default_folder()).len(), 1, "and no backup was made");
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::Io);
}

#[cfg(unix)]
#[test]
fn a_symlink_at_the_partial_name_is_not_followed_by_the_backup() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    fs::create_dir_all(world.default_folder()).unwrap();
    let victim = world.dir.path().join("victim.txt");
    fs::write(&victim, b"precious").unwrap();
    let planted = world
        .default_folder()
        .join(format!("Mine 2026-09-25 143005 {}.hoplodex.partial", &id[..8]));
    std::os::unix::fs::symlink(&victim, &planted).unwrap();

    let outcome = world.close();

    assert_eq!(fs::read(&victim).unwrap(), b"precious");
    assert!(fs::symlink_metadata(&planted).is_ok(), "the link is not ours to remove");
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::Io);
}

/// The ways the rename into the final name can go: the OS's no-replace rename,
/// a hard link (a file system without one), and a check then a rename (one
/// without links either) (009 research.md §17).
fn each_rename_mechanism(test: impl Fn(&str)) {
    test("native");
    {
        let _no_native = backups::testing::fail_native_rename();
        test("hard link");
        let _no_links = backups::testing::fail_hard_links();
        test("check then rename");
    }
}

#[test]
fn a_file_at_the_final_name_is_kept_and_the_backup_fails_with_no_partial_left() {
    // 009 research.md §17: "never ... replacing what is there". The name is
    // predictable from the clock, so something may be there.
    each_rename_mechanism(|how| {
        let world = World::new();
        world.create();
        let id = world.database_id();
        world.change();
        fs::create_dir_all(world.default_folder()).unwrap();
        let taken = format!("Mine 2026-09-25 143005 {}.hoplodex", &id[..8]);
        fs::write(world.default_folder().join(&taken), b"somebody else's backup").unwrap();

        let outcome = world.close();

        let folder = world.default_folder();
        assert_eq!(fs::read(folder.join(&taken)).unwrap(), b"somebody else's backup", "{how}");
        assert_eq!(World::file_names(&folder), vec![taken], "{how}: no .partial is left");
        assert_eq!(world.machine.unfinished_backup(), None, "{how}");
        assert_failed_and_waiting(&world, outcome, BackupFailureReason::Io);
    });
}

#[test]
fn finalize_never_replaces_a_file_and_otherwise_renames() {
    // 009 research.md §17, tested at the function every backup and every
    // copied move goes through.
    each_rename_mechanism(|how| {
        let dir = TempDir::new().unwrap();
        let (partial, taken) = (dir.path().join("a.partial"), dir.path().join("a"));
        fs::write(&partial, b"the copy").unwrap();
        fs::write(&taken, b"already there").unwrap();

        let err = backups::finalize(&partial, &taken).unwrap_err();

        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists, "{how}");
        assert_eq!(fs::read(&taken).unwrap(), b"already there", "{how}");
        assert_eq!(fs::read(&partial).unwrap(), b"the copy", "{how}: the caller removes it");

        fs::remove_file(&taken).unwrap();
        backups::finalize(&partial, &taken).unwrap();
        assert_eq!(fs::read(&taken).unwrap(), b"the copy", "{how}");
        assert!(!partial.exists(), "{how}: the partial is gone");
    });
}

#[cfg(unix)]
#[test]
fn finalize_does_not_follow_or_replace_a_dangling_link_at_the_final_name() {
    // 009 research.md §17.
    each_rename_mechanism(|how| {
        let dir = TempDir::new().unwrap();
        let (partial, taken) = (dir.path().join("a.partial"), dir.path().join("a"));
        fs::write(&partial, b"the copy").unwrap();
        std::os::unix::fs::symlink(dir.path().join("nowhere"), &taken).unwrap();

        let err = backups::finalize(&partial, &taken).unwrap_err();

        assert_eq!(err.kind(), std::io::ErrorKind::AlreadyExists, "{how}");
        assert!(fs::symlink_metadata(&taken).unwrap().is_symlink(), "{how}");
        assert!(!dir.path().join("nowhere").exists(), "{how}: not followed");
    });
}

#[test]
fn a_full_backup_location_fails_the_backup() {
    let world = World::new();
    world.create();
    world.change();
    let size = fs::metadata(world.path()).unwrap().len();
    // Just under the file size + 5%.
    let _space = disk_space::testing::fake_available_space(move |_| Some(size + size / 20 - 1));

    let outcome = world.close();

    assert!(World::file_names(&world.default_folder()).is_empty());
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::InsufficientSpace);
}

#[test]
fn skipping_during_the_copy_removes_the_partial_file_and_leaves_the_changes_waiting() {
    let world = World::new();
    world.create();
    world.change();
    world.grow(3 << 20);
    let operations = world.session.operations_handle();
    world.events.on_event(move |event, payload| {
        if event == "backup:progress" && payload["processed"].as_u64().unwrap() > 0 {
            databases::skip_backup(&operations);
        }
    });

    let outcome = world.close();

    assert_eq!(outcome, CloseOutcome::backup(BackupOutcome::Skipped));
    assert!(World::file_names(&world.default_folder()).is_empty(), "no .partial is left");
    assert_eq!(world.machine.unfinished_backup(), None);
    world.open();
    assert!(world.backup_record().0);
}

// Unix only: Windows refuses to rename a file SQLite has open, which is
// how this test makes the file unreachable.
#[cfg(unix)]
#[test]
fn a_close_with_the_file_unreachable_makes_no_backup_and_writes_nothing() {
    let world = World::new();
    world.create();
    world.change();
    let aside = world.dir.path().join("aside.hoplodex");
    fs::rename(world.path(), &aside).unwrap();
    let refused = world.session.write(world.session.current_id(), |_| Ok(()));
    assert_eq!(refused.unwrap_err().code, "DATABASE_UNAVAILABLE");
    fs::rename(&aside, world.path()).unwrap();
    let before = fs::read(world.path()).unwrap();

    let outcome = world.close();

    assert_eq!(fs::read(world.path()).unwrap(), before, "nothing is written");
    assert!(!world.default_folder().exists());
    assert_failed_and_waiting(&world, outcome, BackupFailureReason::DatabaseUnreachable);
}

#[test]
fn the_unfinished_backup_is_recorded_while_it_runs_and_cleared_after() {
    let world = World::new();
    world.create();
    world.change();
    let seen = Arc::new(Mutex::new(None));
    let (record, config) = (seen.clone(), world._config.path().to_owned());
    world.events.on_event(move |event, _| {
        if event == "backup:progress" && record.lock().unwrap().is_none() {
            // What a crash here would leave in machine.json.
            let machine = MachineSettings::load(&config).unwrap();
            *record.lock().unwrap() = machine.unfinished_backup();
        }
    });

    world.close();

    let recorded: Option<UnfinishedBackup> = seen.lock().unwrap().take();
    let recorded = recorded.expect("recorded before the copy");
    assert_eq!(recorded.database_path, world.path());
    assert!(recorded.partial_path.to_string_lossy().ends_with(".hoplodex.partial"));
    assert_eq!(world.machine.unfinished_backup(), None);
}

#[test]
fn a_backup_left_unfinished_is_swept_at_the_next_launch() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    // A crash midway through a copy leaves this behind.
    fs::create_dir_all(world.default_folder()).unwrap();
    let partial = world
        .default_folder()
        .join(format!("Mine 2026-09-25 143005 {}.hoplodex.partial", &id[..8]));
    fs::write(&partial, b"half a backup").unwrap();
    world.machine.set_unfinished_backup(UnfinishedBackup {
        database_path: world.path(),
        partial_path: partial.clone(),
        started_at: "2026-09-25T12:30:05Z".into(),
        before_upgrade: false,
    });
    drop(world.session.take(world.session.current_id()));

    backups::sweep_unfinished(&world.machine);

    assert!(!partial.exists());
    assert_eq!(world.machine.unfinished_backup(), None);
    assert_eq!(
        world.machine.take_notices(),
        vec![hoplodex_lib::models::database::ChooserNotice::BackupFailed {
            database_path: path_text(&world.path()),
            reason: BackupFailureReason::Interrupted,
        }]
    );
    // 003 SC-004: the database is whole, the changes wait, and the next close
    // backs them up.
    world.open();
    assert_eq!(world.firearm_count(), 1);
    assert!(world.backup_record().0);
    assert_eq!(world.close().backup, BackupOutcome::Made);
}

#[test]
fn the_first_progress_arrives_at_once_and_says_whether_to_show_the_bar() {
    // A database of its own each try, so a slow try can be measured again.
    support::assert_budget("003 SC-005: the first progress", Duration::from_millis(100), || {
        let world = World::new();
        world.create();
        world.change();
        let closing_at = Arc::new(Mutex::new(None::<Instant>));
        let first_progress = Arc::new(Mutex::new(None::<Duration>));
        let (closing, progress) = (closing_at.clone(), first_progress.clone());
        world.events.on_event(move |event, _| match event {
            "session:closing" => *closing.lock().unwrap() = Some(Instant::now()),
            "backup:progress" if progress.lock().unwrap().is_none() => {
                let since = closing.lock().unwrap().unwrap().elapsed();
                *progress.lock().unwrap() = Some(since);
            }
            _ => {}
        });

        world.close();

        let first = &world.events.payloads("backup:progress")[0];
        let total = fs::metadata(world.path()).unwrap().len();
        assert_eq!(first, &json!({ "processed": 0, "total": total, "showNow": false }));
        let last = world.events.payloads("backup:progress").pop().unwrap();
        assert_eq!(last["processed"], json!(total));
        first_progress.lock().unwrap().expect("a backup:progress event")
    });
    // At 50 MiB/s, more than 50 MiB takes over a second: the bar shows at once.
    assert!(!backups::shows_progress_at_once(50 << 20));
    assert!(backups::shows_progress_at_once((50 << 20) + 1));
}

// --- Interruption points (003 SC-004) ---------------------------------------

/// Stops the backup of a changed, multi-chunk database when `stop_here`
/// says so, then checks nothing was lost or left behind, and that the next
/// allowed close makes the backup.
fn interrupted_backup(stop_here: fn(u64, u64) -> bool) {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world.grow(3 << 20);
    let operations = world.session.operations_handle();
    world.events.on_event(move |event, payload| {
        if event == "backup:progress" {
            let processed = payload["processed"].as_u64().unwrap();
            let total = payload["total"].as_u64().unwrap();
            if stop_here(processed, total) {
                operations.stop_running();
            }
        }
    });

    let outcome = world.close();

    assert_eq!(outcome.backup, BackupOutcome::Skipped);
    assert!(backups::list(&world.default_folder(), &id).unwrap().is_empty());
    backups::sweep_unfinished(&world.machine);
    assert!(World::file_names(&world.default_folder()).is_empty(), "no .partial is left");
    world.events.on_event(|_, _| {});
    world.open();
    assert_eq!(world.firearm_count(), 1);
    assert!(world.backup_record().0, "the changes stay waiting");
    assert_eq!(world.close().backup, BackupOutcome::Made);
}

#[test]
fn a_backup_stopped_before_the_first_chunk_loses_nothing() {
    interrupted_backup(|processed, _| processed == 0);
}

#[test]
fn a_backup_stopped_midway_through_the_copy_loses_nothing() {
    interrupted_backup(|processed, total| processed > 0 && processed < total);
}

#[test]
fn a_backup_stopped_at_finalize_loses_nothing() {
    // The last progress event comes after the last chunk; the stop is then
    // noticed after the stamp, before the rename.
    interrupted_backup(|processed, total| processed == total);
}

// --- Deleting all backups (003 FR-029, US3-4) -------------------------------

/// "Mine" with three backups made over three days, left open.
fn with_three_backups(world: &World) -> Vec<BackupInfo> {
    world.create();
    for _ in 0..3 {
        world.change();
        world.close();
        world.open();
        world.next_day();
    }
    let listed = world.backups_in(&world.default_folder(), &world.database_id());
    assert_eq!(listed.len(), 3);
    listed
}

#[test]
fn deleting_all_backups_needs_confirming() {
    let world = World::new();
    with_three_backups(&world);

    let refused = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        false,
    );

    assert_eq!(refused.unwrap_err().code, "CONFIRMATION_REQUIRED");
    assert_eq!(world.backups_in(&world.default_folder(), &world.database_id()).len(), 3);
}

#[test]
fn deleting_all_backups_deletes_every_one_and_nothing_else() {
    let world = World::new();
    let listed = with_three_backups(&world);
    world.events.take();
    let unrelated = world.default_folder().join("my notes.txt");
    fs::write(&unrelated, b"keep me").unwrap();
    let other = world.default_folder().join("Other 2026-09-20 101010 0badc0de.hoplodex");
    fs::write(&other, b"another database's backup").unwrap();
    let record = world.backup_record();
    let before = fs::read(world.path()).unwrap();

    let deleted = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    )
    .unwrap();

    assert_eq!(deleted.deleted_count, 3);
    assert!(deleted.failed_paths.is_empty());
    for backup in &listed {
        assert!(!Path::new(&backup.path).exists());
    }
    assert_eq!(
        world.events.payloads("backups_delete:progress"),
        vec![
            json!({ "processed": 1, "total": 3 }),
            json!({ "processed": 2, "total": 3 }),
            json!({ "processed": 3, "total": 3 }),
        ]
    );
    assert_eq!(fs::read(&unrelated).unwrap(), b"keep me");
    assert!(other.exists());
    assert_eq!(fs::read(world.path()).unwrap(), before, "the database is untouched");
    assert_eq!(world.backup_record(), record, "deleting backups is not a change (003 FR-025)");

    // The next due close backs up as usual.
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
}

#[cfg(unix)]
#[test]
fn a_backup_that_cannot_be_deleted_is_reported_and_the_rest_still_go() {
    let world = World::new();
    let listed = with_three_backups(&world);
    let stuck = Path::new(&listed[1].path);
    fs::set_permissions(stuck, fs::Permissions::from_mode(0o444)).unwrap();

    let deleted = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    )
    .unwrap();

    assert_eq!(deleted.deleted_count, 2);
    assert_eq!(deleted.failed_paths, vec![listed[1].path.clone()]);
    assert!(stuck.exists());
    assert!(!Path::new(&listed[0].path).exists());
    assert!(!Path::new(&listed[2].path).exists());
}

#[test]
fn deleting_all_backups_can_be_stopped_between_files() {
    let world = World::new();
    with_three_backups(&world);
    let operations = world.session.operations_handle();
    world.events.on_event(move |event, payload| {
        if event == "backups_delete:progress" && payload["processed"] == json!(1) {
            operations.stop_running();
        }
    });

    let stopped = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    )
    .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(
        stopped.details.as_deref(),
        Some(&json!({ "operation": "deleteBackups", "deletedCount": 1 }))
    );
    assert_eq!(world.backups_in(&world.default_folder(), &world.database_id()).len(), 2);
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// --- Record identifiers (006 FR-019, research.md §23) -------------------------

#[test]
fn every_firearms_identifier_is_equal_in_the_backup_and_after_restoring_it() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.change();
    world.change();
    let before = world.firearm_uids();
    assert_eq!(before.len(), 2);
    assert_ne!(before[0].1, before[1].1);
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);

    assert_eq!(uids(&peek(Path::new(&backup.path))), before, "the backup holds them");

    world.open();
    world.change();
    assert_eq!(world.firearm_uids().len(), 3);
    // The backup made before restoring is named for the minute, so it
    // needs a later one than the backup being restored.
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(world.firearm_uids(), before, "restoring brings the same identifiers back");
}

// --- Accessories (006 FR-025, research.md §23) -------------------------------

/// What an accessory and its photo are, as stored: `(id, uid, make, serial
/// number, thumbnail photo id)` of every accessory by id.
type StoredAccessory = (i64, String, Option<String>, Option<String>, Option<i64>);

/// `(id, firearm id, accessory id, original bytes)` of every photo by id.
type StoredPhoto = (i64, Option<i64>, Option<i64>, Vec<u8>);

fn stored_accessories(conn: &rusqlite::Connection) -> Vec<StoredAccessory> {
    let mut stmt = conn
        .prepare(
            "SELECT id, uid, make, serial_number, thumbnail_photo_id FROM accessories ORDER BY id",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn stored_photos(conn: &rusqlite::Connection) -> Vec<StoredPhoto> {
    let mut stmt = conn
        .prepare("SELECT id, firearm_id, accessory_id, original_bytes FROM photos ORDER BY id")
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

impl World {
    /// An accessory with a photo; returns the accessory's id.
    fn add_accessory_with_photo(&self, serial: &str) -> i64 {
        let input = json!({
            "accessoryKindId": 1,
            "make": "Leupold",
            "model": "VX-5HD",
            "serialNumber": serial,
            "status": "active",
        });
        self.session
            .write(self.session.current_id(), |conn| {
                let id = accessories::create_accessory(
                    conn,
                    &serde_json::from_value(input.clone()).unwrap(),
                    None,
                )?
                .id;
                support::answer_photo_storage(conn);
                photos::add_photo(
                    conn,
                    RecordRef::Accessory(id),
                    &support::sample_png_bytes(),
                    "scope.png",
                )?;
                Ok(id)
            })
            .unwrap()
    }

    fn accessory_state(&self) -> (Vec<StoredAccessory>, Vec<StoredPhoto>) {
        self.session
            .read(self.session.current_id(), |conn| {
                Ok((stored_accessories(conn), stored_photos(conn)))
            })
            .unwrap()
    }
}

#[test]
fn an_accessory_its_photo_and_its_identifier_survive_a_backup_and_a_restore_of_it() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let accessory = world.add_accessory_with_photo("ACC-1");
    world.change();
    let before = world.accessory_state();
    assert_eq!(before.0.len(), 1);
    assert_eq!(before.0[0].0, accessory);
    assert_eq!(before.0[0].1.len(), 36, "it has an identifier");
    assert!(before.0[0].4.is_some(), "its first photo is its thumbnail");
    assert_eq!(before.1.len(), 1);
    assert_eq!(before.1[0].1, None);
    assert_eq!(before.1[0].2, Some(accessory), "the photo is owned by the accessory");
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);

    let in_backup = (
        stored_accessories(&peek(Path::new(&backup.path))),
        stored_photos(&peek(Path::new(&backup.path))),
    );
    assert_eq!(in_backup, before, "the backup holds the accessory, its photo and its identifier");

    world.open();
    // Change the collection after the backup: another accessory, and the
    // first one gone.
    world.add_accessory_with_photo("ACC-2");
    world
        .session
        .write(world.session.current_id(), |conn| {
            accessories::delete_accessory(conn, accessory, true).map(|_| ())
        })
        .unwrap();
    assert_ne!(world.accessory_state(), before);
    // The backup made before restoring is named for the minute, so it
    // needs a later one than the backup being restored.
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(
        world.accessory_state(),
        before,
        "restoring brings back the accessory, its photo and the same identifier"
    );
}

// --- Mounts (006 FR-025) -------------------------------------------------------------------

/// `(item firearm, item accessory, host firearm, host accessory)` of every
/// mount by id.
type StoredMount = (Option<i64>, Option<i64>, Option<i64>, Option<i64>);

fn stored_mounts(conn: &rusqlite::Connection) -> Vec<StoredMount> {
    let mut stmt = conn
        .prepare(
            "SELECT item_firearm_id, item_accessory_id, host_firearm_id, host_accessory_id
             FROM mounts ORDER BY id",
        )
        .unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

impl World {
    /// A firearm; returns its id.
    fn add_firearm(&self, serial: &str) -> i64 {
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Colt", "Python", serial),
                    false,
                    None,
                )
                .map(|firearm| firearm.id)
            })
            .unwrap()
    }

    /// `mount_record` of `item` on `host`, or off whatever it is on.
    fn mount(&self, item: RecordRef, host: Option<RecordRef>) {
        let input = json!({ "item": item, "host": host });
        self.session
            .write(self.session.current_id(), |conn| {
                mounts::mount_record(conn, &serde_json::from_value(input.clone()).unwrap())
                    .map(|_| ())
            })
            .unwrap();
    }

    fn mount_state(&self) -> Vec<StoredMount> {
        self.session.read(self.session.current_id(), |conn| Ok(stored_mounts(conn))).unwrap()
    }
}

#[test]
fn a_mount_of_an_accessory_on_a_firearm_and_of_a_firearm_on_an_accessory_survive_a_backup_and_a_restore_of_it()
 {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let optic = world.add_accessory_with_photo("ACC-1");
    let case = world.add_accessory_with_photo("ACC-2");
    let rifle = world.add_firearm("F-1");
    let pistol = world.add_firearm("F-2");
    world.mount(RecordRef::Accessory(optic), Some(RecordRef::Firearm(rifle)));
    world.mount(RecordRef::Firearm(pistol), Some(RecordRef::Accessory(case)));
    let before = world.mount_state();
    assert_eq!(
        before,
        [(None, Some(optic), Some(rifle), None), (Some(pistol), None, None, Some(case))],
        "an accessory on a firearm, then a firearm on an accessory"
    );
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let backup = world.backups_in(&world.default_folder(), &id).remove(0);

    assert_eq!(stored_mounts(&peek(Path::new(&backup.path))), before, "the backup holds both");

    world.open();
    // Change the mounts after the backup: both off, and one new.
    world.mount(RecordRef::Accessory(optic), None);
    world.mount(RecordRef::Firearm(pistol), None);
    world.mount(RecordRef::Accessory(case), Some(RecordRef::Firearm(rifle)));
    assert_ne!(world.mount_state(), before);
    // The backup made before restoring is named for the minute, so it
    // needs a later one than the backup being restored.
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(world.mount_state(), before, "restoring brings both mounts back, and only them");
}

// --- Backups made before an upgrade (009 FR-013, FR-014; 009 research.md §6) ----

impl World {
    /// Makes the backup an upgrade to `version` would make first, as
    /// `upgrade_database` does: the open database, the clock's time, the
    /// default folder, no rotation. Returns its path.
    fn make_before_upgrade(&self, version: &str) -> PathBuf {
        let made = self
            .session
            .inspect(self.session.current_id(), |open| {
                Ok(backups::make_backup(
                    &self.machine,
                    backups::BackupJob {
                        conn: &open.conn,
                        database_path: &open.path,
                        name: &open.name,
                        database_id: &open.database_id,
                        folder: &self.default_folder(),
                        reach: self.session.reach(),
                        need: Need::BackupFolder,
                        make_folder: true,
                        now: self.session.clock().now(),
                        kind: backups::BackupKind::BeforeUpgrade { to_version: version },
                        cancel: &|| false,
                        progress: &mut |_, _| {},
                    },
                ))
            })
            .unwrap();
        made.unwrap_or_else(|failure| panic!("the backup before an upgrade failed: {failure:?}"))
    }

    /// One day of a history: a regular backup made by a close with changes,
    /// or one made before an upgrade. The database is open afterwards.
    fn day(&self, step: &Step) {
        self.next_day();
        match step {
            Step::Regular => {
                self.change();
                assert_eq!(self.close().backup, BackupOutcome::Made);
                self.open();
            }
            Step::BeforeUpgrade(version) => {
                self.make_before_upgrade(version);
            }
        }
    }

    /// The backups of the database `id` left in the default folder, newest
    /// first, each as the number of days since the 25th of September it was
    /// made on, then `R` (regular) or `B` (made before an upgrade): `"4B"` is
    /// the one made before an upgrade on the fourth [`World::day`].
    fn labels(&self, id: &str) -> Vec<String> {
        let start = jiff::civil::date(2026, 9, 25);
        self.backups_in(&self.default_folder(), id)
            .into_iter()
            .map(|b| {
                let made = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%S", &b.made_at);
                let days = (made.unwrap().date() - start).get_days();
                let kind = if b.before_upgrade_to.is_some() { "B" } else { "R" };
                format!("{days}{kind}")
            })
            .collect()
    }
}

enum Step {
    Regular,
    BeforeUpgrade(&'static str),
}

use Step::{BeforeUpgrade as B, Regular as R};

/// "Mine" with `keep` backups kept, one `history` step a day from the 26th of
/// September, and what is left, as [`World::labels`] gives it.
fn left_after(keep: i64, history: &[Step]) -> Vec<String> {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.set_backups(true, keep, BackupLocationInput::Default);
    for step in history {
        world.day(step);
    }
    world.labels(&id)
}

// 009 FR-013
#[test]
fn a_backup_before_an_upgrade_is_named_for_the_version_and_listed_with_it() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    for (second, version) in [(5, "0.2.0"), (6, "1.0.0-beta.1"), (7, "1.0.0+build.5")] {
        let made = world.make_before_upgrade(version);
        assert_eq!(
            made.file_name().unwrap().to_string_lossy(),
            format!("Mine 2026-09-25 14300{second} {} before {version}.hoplodex", &id[..8]),
            "named for the database, the local time, its id and the version"
        );
        world.clock.advance(jiff::SignedDuration::from_secs(1));
    }
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    let listed = world.backups_in(&world.default_folder(), &id);

    let found: Vec<(&str, Option<&str>)> =
        listed.iter().map(|b| (b.made_at.as_str(), b.before_upgrade_to.as_deref())).collect();
    assert_eq!(
        found,
        vec![
            ("2026-09-25T14:30:08", None),
            ("2026-09-25T14:30:07", Some("1.0.0+build.5")),
            ("2026-09-25T14:30:06", Some("1.0.0-beta.1")),
            ("2026-09-25T14:30:05", Some("0.2.0")),
        ],
        "beforeUpgradeTo for these, null for the regular one"
    );
    for backup in &listed {
        assert_eq!(
            stored_upgrade_stamp(&peek(Path::new(&backup.path))),
            backup.before_upgrade_to,
            "the stamp in the file says what its name says"
        );
    }
}

// 009 FR-013, 009 research.md §6
#[test]
fn a_database_named_like_the_suffix_is_not_taken_for_a_backup_made_before_an_upgrade() {
    let world = World::new();
    let path = world.dir.path().join("Guns before 1.0.0.hoplodex");
    lifecycle::create(&world.session, &world.machine, &path, &passphrase()).unwrap();
    let id = world.database_id();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    lifecycle::open(&world.session, &world.machine, &path, &passphrase(), false).unwrap();
    world.clock.advance(jiff::SignedDuration::from_secs(1));
    world.make_before_upgrade("0.2.0");

    let listed = world.backups_in(&world.default_folder(), &id);

    let found: Vec<(String, Option<String>)> =
        listed.into_iter().map(|b| (b.file_name, b.before_upgrade_to)).collect();
    assert_eq!(
        found,
        vec![
            (
                format!("Guns before 1.0.0 2026-09-25 143006 {} before 0.2.0.hoplodex", &id[..8]),
                Some("0.2.0".to_owned())
            ),
            (format!("Guns before 1.0.0 2026-09-25 143005 {}.hoplodex", &id[..8]), None),
        ],
        "the regular backup of a database called \"Guns before 1.0.0\" has no version"
    );
}

// 009 FR-014
#[test]
fn rotation_with_keep_one_leaves_the_newest_backup_before_an_upgrade_outside_the_count() {
    // The first day's is the only one before an upgrade: it stays whatever its age.
    assert_eq!(left_after(1, &[B("0.2.0"), R, R, R, R]), ["5R", "1B"]);
    // An older one is outside the count only while it is the newest; the
    // fourth day's takes its place, and the first day's rotates as any other.
    assert_eq!(left_after(1, &[B("0.2.0"), R, R, B("0.3.0"), R]), ["5R", "4B"]);
}

// 009 FR-014
#[test]
fn rotation_with_keep_three_keeps_the_newest_one_before_an_upgrade_besides_the_three() {
    assert_eq!(left_after(3, &[B("0.2.0"), R, R, B("0.3.0"), R, R]), ["6R", "5R", "4B", "3R"]);
}

// 009 FR-014
#[test]
fn an_older_backup_before_an_upgrade_counts_towards_the_kept_ones_while_they_are_few() {
    // Four backups, three of them counted: the first day's is among the
    // counted ones because the third day's, not it, is the newest made before
    // an upgrade.
    assert_eq!(left_after(3, &[B("0.2.0"), R, B("0.3.0"), R]), ["4R", "3B", "2R", "1B"]);
}

// 009 research.md §6
#[test]
fn a_backup_before_an_upgrade_is_never_the_days_backup() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let today = jiff::civil::date(2026, 9, 25);
    world.make_before_upgrade("0.2.0");
    assert!(
        !backups::has_backup_made_on(&world.default_folder(), &id, today),
        "the only backup of the day is one made before an upgrade"
    );
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    assert!(backups::has_backup_made_on(&world.default_folder(), &id, today));

    // The day's regular backup is gone, and only the one before the upgrade
    // is left: the changes are in no regular backup, so a close makes one.
    let regular = world.backups_in(&world.default_folder(), &id);
    let regular = regular.iter().find(|b| b.before_upgrade_to.is_none()).unwrap();
    fs::remove_file(&regular.path).unwrap();
    world.open();
    world.change();
    assert!(!backups::has_backup_made_on(&world.default_folder(), &id, today));

    assert_eq!(world.close().backup, BackupOutcome::Made, "not AlreadyToday");
    assert_eq!(world.labels(&id), ["0R", "0B"]);
}

// 009 FR-013
#[test]
fn deleting_all_backups_removes_the_ones_made_before_an_upgrade_too() {
    let world = World::new();
    with_three_backups(&world);
    let id = world.database_id();
    let before_upgrade = world.make_before_upgrade("0.2.0");
    assert!(before_upgrade.exists());
    assert_eq!(world.labels(&id).len(), 4);

    let deleted = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    )
    .unwrap();

    assert_eq!(deleted.deleted_count, 4);
    assert!(deleted.failed_paths.is_empty());
    assert!(!before_upgrade.exists());
    assert!(world.labels(&id).is_empty());
}

// 009 FR-013
#[test]
fn moving_the_backup_location_moves_the_ones_made_before_an_upgrade_too() {
    let world = World::new();
    world.create();
    world.day(&R);
    // A second later, so the one before the upgrade is the newest.
    world.clock.advance(jiff::SignedDuration::from_secs(1));
    let before_upgrade = world.make_before_upgrade("0.2.0");
    let bytes = fs::read(&before_upgrade).unwrap();
    let id = world.database_id();
    let elsewhere = world.dir.path().join("Elsewhere");
    fs::create_dir(&elsewhere).unwrap();

    databases::update_backup_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &BackupSettingsInput {
            enabled: true,
            keep_count: 5,
            location: BackupLocationInput::Custom { path: path_text(&elsewhere) },
            existing_backups: Some(ExistingBackupsChoice::Move),
        },
        &Reach::Unconfined,
    )
    .unwrap();

    assert!(world.backups_in(&world.default_folder(), &id).is_empty(), "none left behind");
    let moved = backups::list(&elsewhere, &id).unwrap();
    assert_eq!(moved.len(), 2);
    assert_eq!(moved[0].before_upgrade_to.as_deref(), Some("0.2.0"));
    assert_eq!(moved[1].before_upgrade_to, None);
    assert_eq!(
        fs::read(elsewhere.join(before_upgrade.file_name().unwrap())).unwrap(),
        bytes,
        "byte for byte, under the same name"
    );
}

// --- Backups bound to this computer (code scanning alerts 88 and 105) ---------

/// Writes to the closed database at `path` as its author could, outside the
/// app: a file from elsewhere carries whatever its author stored.
fn author_writes(path: &Path, sql: &str, value: &str) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    conn.execute(sql, [value]).unwrap();
}

/// The open database's backup location as the settings dialog gets it.
fn shown_location(world: &World) -> Value {
    let settings = world
        .session
        .inspect(world.session.current_id(), |open| {
            databases::collection_settings(&world.machine, open, &Reach::Unconfined)
        })
        .unwrap();
    serde_json::to_value(settings.backups.location).unwrap()
}

// Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
#[test]
fn a_backup_location_the_file_arrived_with_is_not_used_until_it_is_chosen_here() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.close();
    let elsewhere = world.dir.path().join("Elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    author_writes(
        &world.path(),
        "UPDATE collection_settings SET backups_enabled = 1, backup_location = ?1",
        &path_text(&elsewhere),
    );
    author_writes(&world.path(), "UPDATE app_state SET changes_waiting = ?1", "1");

    world.open();

    let cached = world.machine.recent_entry(&world.path()).unwrap().backup_folder;
    assert_eq!(cached, Some(world.default_folder()), "the chooser lists the default folder");
    assert_eq!(
        shown_location(&world),
        json!({
            "kind": "default",
            "path": path_text(&world.default_folder()),
            "available": true,
            "chosenElsewhere": true,
        })
    );
    // Saving the other settings keeps the location stored for the computer
    // that chose it, and still doesn't use it here.
    databases::update_backup_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &BackupSettingsInput {
            enabled: true,
            keep_count: 3,
            location: BackupLocationInput::Saved,
            existing_backups: None,
        },
        &Reach::Unconfined,
    )
    .unwrap();
    assert_eq!(shown_location(&world)["chosenElsewhere"], true);
    assert_eq!(world.close().backup, BackupOutcome::Made);
    assert_eq!(world.backups_in(&world.default_folder(), &id).len(), 1);
    assert!(World::file_names(&elsewhere).is_empty(), "nothing is written there");
    let stored: String = peek(&world.path())
        .query_row("SELECT backup_location FROM collection_settings", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, path_text(&elsewhere));

    // Chosen here, it is used.
    world.open();
    world.set_backups(true, 3, BackupLocationInput::Custom { path: path_text(&elsewhere) });
    assert_eq!(shown_location(&world)["kind"], "custom");
    assert_eq!(shown_location(&world).get("chosenElsewhere"), None);
    world.next_day();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    assert_eq!(world.backups_in(&elsewhere, &id).len(), 1);
    let cached = world.machine.recent_entry(&world.path()).unwrap().backup_folder;
    assert_eq!(cached, Some(elsewhere));
}

// Code scanning alert database-files/cwe-639/src-tauri/src/services/backups.rs#rotate
#[test]
fn a_database_copying_another_ones_id_never_rotates_that_ones_backups() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    for _ in 0..3 {
        world.change();
        assert_eq!(world.close().backup, BackupOutcome::Made);
        world.open();
        world.next_day();
    }
    world.close();
    let mine = world.backups_in(&world.default_folder(), &id);
    assert_eq!(mine.len(), 3);
    // A file from elsewhere, saved beside it, that stores Mine's whole id (so
    // its backups carry the same 8 digits in their names) and keeps one.
    let crafted = world.dir.path().join("Crafted.hoplodex");
    lifecycle::create(&world.session, &world.machine, &crafted, &passphrase()).unwrap();
    world.set_backups(true, 1, BackupLocationInput::Default);
    world.close();
    author_writes(&crafted, "UPDATE app_state SET database_id = ?1", &id);

    lifecycle::open(&world.session, &world.machine, &crafted, &passphrase(), false).unwrap();
    world.next_day();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);

    let listed = world.backups_in(&world.default_folder(), &id);
    for backup in &mine {
        assert!(listed.contains(backup), "Mine's {} is still there", backup.file_name);
    }
    assert_eq!(listed.len(), 4, "Mine's three and the crafted one's newest");
    let crafted_made = world.machine.made_backups(&crafted, &id);
    assert_eq!(crafted_made.len(), 1, "only its own newest is recorded as its own");

    // And Mine's own rotation leaves the crafted one's backup alone.
    world.open();
    world.set_backups(true, 1, BackupLocationInput::Default);
    world.next_day();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let left: Vec<String> = world
        .backups_in(&world.default_folder(), &id)
        .into_iter()
        .map(|backup| backup.file_name)
        .collect();
    assert_eq!(left.len(), 2, "Mine's newest and the crafted one's: {left:?}");
    assert!(left.contains(&crafted_made[0]));
}

// Code scanning alert database-files/cwe-639/src-tauri/src/services/backups.rs#rotate
#[test]
fn a_backup_this_computer_did_not_make_is_listed_and_restorable_but_never_rotated() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    world.set_backups(true, 1, BackupLocationInput::Default);
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    let elsewhere = world.backups_in(&world.default_folder(), &id).remove(0);
    // As one 0.1.0 made, or one made on another computer: not recorded here.
    world.machine.keep_made_backups(&world.path(), &id, |_| false);

    for _ in 0..2 {
        world.open();
        world.next_day();
        world.change();
        assert_eq!(world.close().backup, BackupOutcome::Made);
    }

    let listed = world.backups_in(&world.default_folder(), &id);
    let names: Vec<&str> = listed.iter().map(|b| b.file_name.as_str()).collect();
    assert_eq!(
        names,
        [format!("Mine 2026-09-27 143005 {}.hoplodex", &id[..8]), elsewhere.file_name.clone()],
        "the newest kept, the unrecorded one listed beside it, outside the count"
    );
    assert_eq!(
        world.machine.made_backups(&world.path(), &id),
        [listed[0].file_name.clone()],
        "the record forgets what rotation deleted"
    );

    world.open();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &elsewhere.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();
    assert_eq!(world.firearm_count(), 1, "the first day's collection is back");
    assert!(Path::new(&elsewhere.path).exists(), "a restore never rotates it away");
}

/// Restores `backup` over the open database, an hour on so the backup made
/// first is named for a later minute.
fn restore(world: &World, backup: &str) {
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        backup,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();
}

/// After a restore brought back `chosen`, a location chosen here earlier:
/// the dialogs show it, and the next backup goes to it.
fn assert_used_after_restore(world: &World, id: &str, chosen: &Path) {
    let shown = shown_location(world);
    assert_eq!(shown["kind"], "custom");
    assert_eq!(shown["path"], json!(path_text(chosen)));
    assert_eq!(shown.get("chosenElsewhere"), None, "it was chosen on this computer");
    let listed = backups_ops::list_backups(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap();
    assert_eq!(listed.folder, path_text(chosen), "the restore dialog lists it");
    let before = world.backups_in(chosen, id).len();
    world.next_day();
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    assert_eq!(world.backups_in(chosen, id).len(), before + 1);
}

// Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
#[test]
fn a_location_chosen_here_then_changed_is_still_used_when_a_restore_brings_it_back() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let (first, second) = (world.dir.path().join("First"), world.dir.path().join("Second"));
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    world.set_backups(true, 3, BackupLocationInput::Custom { path: path_text(&first) });
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    world.open();
    databases::update_backup_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &BackupSettingsInput {
            enabled: true,
            keep_count: 3,
            location: BackupLocationInput::Custom { path: path_text(&second) },
            existing_backups: Some(ExistingBackupsChoice::Move),
        },
        &Reach::Unconfined,
    )
    .unwrap();
    let older = world.backups_in(&second, &id).remove(0);

    restore(&world, &older.path);

    assert_used_after_restore(&world, &id, &first);
}

// Code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder
#[test]
fn a_location_chosen_here_then_left_for_the_default_is_still_used_when_a_restore_brings_it_back() {
    let world = World::new();
    world.create();
    let id = world.database_id();
    let chosen = world.dir.path().join("Chosen");
    fs::create_dir(&chosen).unwrap();
    world.set_backups(true, 3, BackupLocationInput::Custom { path: path_text(&chosen) });
    world.change();
    assert_eq!(world.close().backup, BackupOutcome::Made);
    world.open();
    world.set_backups(true, 3, BackupLocationInput::Default);
    let older = world.backups_in(&chosen, &id).remove(0);

    restore(&world, &older.path);

    assert_used_after_restore(&world, &id, &chosen);
}
