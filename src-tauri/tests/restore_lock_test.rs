//! What a lock does to the backups open for restoring (031 FR-006, FR-029,
//! US3-5; 031 research.md §7): whatever ends the session, or a screen lock or
//! sleep that leaves the database open, closes every source, and a lock that
//! comes while a backup is being opened keeps it from being installed.
//! `restore_apply_test` adds the lock during an apply.

use crate::support;

use std::ffi::{c_int, c_void};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::db;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput, OperationKind};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::{OpenFlags, ffi};
use support::TEST_PASSPHRASE;

use crate::import_db_sources_test::{OTHER_PASSPHRASE, Other, open_import, other_passphrase};
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::restore_sources_test::{World, fingerprint};

fn set_locks(world: &World, screen: bool) {
    databases::update_lock_settings(
        &world.session,
        world.id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 5, on_screen_lock: screen },
    )
    .unwrap();
}

fn with_two_open(world: &World) {
    world.open_typed(&world.backup(1));
    world.open_typed(&world.backup(2));
    assert_eq!(world.source_count(), 2);
}

/// Opens the database again after a sleep locked it (043 FR-005).
fn reopen(world: &World) {
    if !world.session.is_open() {
        lifecycle::open(
            &world.session,
            &world.machine,
            &world.path(),
            &support::passphrase(),
            false,
        )
        .unwrap();
    }
}

fn closed_events(world: &World) -> Vec<String> {
    world
        .events
        .payloads("restore_sources:closed")
        .into_iter()
        .map(|payload| payload["reason"].as_str().unwrap().to_owned())
        .collect()
}

// 031 FR-029, US3-5: a manual lock closes the database, and every backup with it.
#[test]
fn a_manual_lock_leaves_no_backup_open() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::lock(&world.session, world.id(), &world.machine, CloseReason::LockedByUser, None)
        .unwrap();

    assert!(!world.session.is_open());
    // Nothing of the restore is left for the next session.
    lifecycle::open(&world.session, &world.machine, &world.path(), &support::passphrase(), false)
        .unwrap();
    assert_eq!(world.source_count(), 0);
}

// 031 FR-029: an idle lock, a close and a switch the same.
#[test]
fn an_idle_lock_and_a_close_leave_no_backup_open() {
    for reason in [CloseReason::Idle, CloseReason::Closed] {
        let world = World::new();
        with_two_open(&world);

        lifecycle::close_normal(&world.session, world.id(), &world.machine, reason).unwrap();

        assert!(!world.session.is_open(), "{reason:?}");
        lifecycle::open(
            &world.session,
            &world.machine,
            &world.path(),
            &support::passphrase(),
            false,
        )
        .unwrap();
        assert_eq!(world.source_count(), 0, "{reason:?}");
    }
}

// 031 FR-029: an immediate close, as at a sleep or a shutdown, closes them.
#[test]
fn an_immediate_close_leaves_no_backup_open() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::close_immediate(&world.session, &world.machine, CloseReason::Sleep);

    assert!(!world.session.is_open());
}

// 031 FR-029: a screen lock closes the backups even where the database's
// setting keeps it open, as it drops a held backup check, and says so.
#[test]
fn a_screen_lock_closes_the_backups_even_when_the_database_stays_open() {
    let world = World::new();
    set_locks(&world, false);
    with_two_open(&world);

    lifecycle::screen_locked(&world.session, &world.machine);

    assert!(world.session.is_open(), "the setting keeps the database open");
    assert_eq!(world.source_count(), 0);
    assert_eq!(closed_events(&world), ["screen-lock"]);
}

// 031 FR-029, 043 FR-005: a sleep the same: nothing stops the lock at sleep.
#[test]
fn a_sleep_closes_the_backups_and_locks_the_database() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::will_sleep(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(closed_events(&world), ["sleep"]);
}

// 031 FR-029: a sleep first noticed on waking closes them too, and locks.
#[test]
fn a_sleep_noticed_on_waking_closes_the_backups_too() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::finish_on_wake(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(closed_events(&world), ["sleep"]);
}

// 031 FR-029: the threads that drop the closed backups are waited for, so no
// process exits with one still running (that crashed, now and then, in the
// SQLCipher teardown): after each way of closing, none is left and no copy
// remains, however many times in a row.
#[test]
fn the_threads_dropping_closed_backups_are_waited_for() {
    let world = World::new();
    set_locks(&world, false);
    for round in 0..30 {
        for close in [
            |w: &World| lifecycle::screen_locked(&w.session, &w.machine),
            |w: &World| lifecycle::will_sleep(&w.session, &w.machine),
            |w: &World| lifecycle::finish_on_wake(&w.session, &w.machine),
        ] {
            reopen(&world);
            with_two_open(&world);
            close(&world);
            assert!(
                world.session.wait_restore_drops(std::time::Duration::from_secs(10)),
                "{round}"
            );
            if world.session.is_open() {
                assert_eq!(world.source_count(), 0);
            }
            assert_eq!(std::fs::read_dir(world.scratch.path()).unwrap().count(), 0);
        }
    }
    // A sixth backup closes the least recently used one, off the thread that
    // opened it: that drop is waited for too.
    reopen(&world);
    for age in 1..=6 {
        world.open_typed(&world.backup(age));
    }
    assert_eq!(world.source_count(), 5);
    assert!(world.session.wait_restore_drops(std::time::Duration::from_secs(10)));
    lifecycle::close_immediate(&world.session, &world.machine, CloseReason::Sleep);
    assert!(!world.session.is_open());
}

// 031 FR-029: a screen lock while the passphrase is being asked takes the
// dialog down and installs nothing; opening again asks as the first time did.
#[test]
fn a_screen_lock_while_asking_installs_nothing() {
    let world = World::new();
    set_locks(&world, false);
    let backup = world.backup(1);
    let script = Scripted::silent();
    let asking = {
        let (session, machine, id) =
            (world.session.clone(), Arc::clone(&world.machine), world.id());
        let (scratch, backup) = (world.scratch.path().to_owned(), backup.clone());
        let dialog = ScriptedDialog(Arc::clone(&script));
        std::thread::spawn(move || {
            hoplodex_lib::commands::restore::ops::open_restore_source(
                &session,
                id,
                &machine,
                &dialog,
                &scratch,
                &backup.to_string_lossy(),
            )
            .unwrap_err()
            .code
        })
    };
    let start = std::time::Instant::now();
    while world.session.prompts().count() == 0 {
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "the dialog never came up");
        std::thread::yield_now();
    }

    lifecycle::screen_locked(&world.session, &world.machine);

    assert_eq!(asking.join().unwrap(), "PASSPHRASE_CANCELED");
    assert_eq!(world.source_count(), 0);
    let again = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    world.open_source(&backup, &again).unwrap();
    assert_eq!(again.asked().len(), 1, "it asks again, as the first time did");
}

// 031 FR-029: a lock that lands after the open began but before it registered
// its operation has nothing to stop it, so the open stops itself before it
// derives a key or reports progress, and installs nothing.
#[test]
fn a_lock_before_the_open_registers_stops_it() {
    let world = World::new();
    set_locks(&world, false);
    let backup = world.backup(1);
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
    script.then(move || lifecycle::screen_locked(&session, &machine));

    let err = world.open_source(&backup, &script).unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELED");
    assert!(world.events.payloads("restore_source:progress").is_empty(), "the open went on");
    assert_eq!(world.source_count(), 0);
}

/// A restore source being opened, as `open_restore_source` is while it copies
/// and upgrades an older backup: it runs until it is asked to stop, and says
/// whether it was.
fn opening_in_flight(world: &World) -> std::thread::JoinHandle<bool> {
    let operations = world.session.operations_handle();
    let (began, running) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let operation = operations.begin(OperationKind::OpenRestoreSource, None).unwrap();
        began.send(()).unwrap();
        let start = std::time::Instant::now();
        while !operation.is_canceled() {
            if start.elapsed() > std::time::Duration::from_secs(10) {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        true
    });
    running.recv().unwrap();
    thread
}

// 031 FR-029: a lock, a close and a switch stop a backup that is still being
// opened, so its key and temporary copy don't outlive them, and the close
// goes on after it has ended.
#[test]
fn a_lock_and_a_close_stop_a_backup_still_being_opened() {
    for reason in [CloseReason::LockedByUser, CloseReason::Idle, CloseReason::Closed] {
        let world = World::new();
        let opening = opening_in_flight(&world);

        lifecycle::close_normal(&world.session, world.id(), &world.machine, reason).unwrap();

        assert!(opening.join().unwrap(), "{reason:?} didn't stop it");
        assert!(!world.session.is_open(), "{reason:?}");
    }
}

// 031 FR-029: a screen lock and a sleep stop it where the database stays open.
#[test]
fn a_screen_lock_and_a_sleep_stop_a_backup_still_being_opened() {
    let world = World::new();
    set_locks(&world, false);

    let opening = opening_in_flight(&world);
    lifecycle::screen_locked(&world.session, &world.machine);
    assert!(opening.join().unwrap(), "a screen lock didn't stop it");

    let opening = opening_in_flight(&world);
    lifecycle::will_sleep(&world.session, &world.machine);
    assert!(opening.join().unwrap(), "a sleep didn't stop it");
    assert!(!world.session.is_open(), "a sleep locks the database");
}

// 031 FR-029: only the opening of a backup is stopped by it; another
// operation, here a backup, runs on.
#[test]
fn a_screen_lock_leaves_another_operation_running() {
    let world = World::new();
    set_locks(&world, false);
    let operation = world.session.operations().begin(OperationKind::Backup, None).unwrap();

    lifecycle::screen_locked(&world.session, &world.machine);

    assert!(!operation.is_canceled());
}

// 031 FR-029: a quit returns only after the copy of a closed backup is deleted,
// where an eviction or a lock handed that to a thread of its own, so the exit
// that follows doesn't cut the delete short.
#[test]
fn a_quit_waits_for_a_closed_backups_copy_to_be_deleted() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let world = World::new();
    let finished = Arc::new(AtomicBool::new(false));
    let deleting = Arc::clone(&finished);
    world.session.spawn_tracked(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        deleting.store(true, Ordering::SeqCst);
    });

    lifecycle::quit(&world.session, &world.machine);

    assert!(finished.load(Ordering::SeqCst), "the quit returned before the delete finished");
    assert!(!world.session.is_open());
}

// 031 FR-029, SC-005: an apply that is stopped part way (a sleep, a shutdown)
// leaves the collection exactly as it was, whatever it had written by then.
#[test]
fn a_stopped_apply_leaves_nothing_of_itself() {
    use crate::restore_compare_test::{current, keys};
    use hoplodex_lib::models::restore::{Answers, Kind};
    use hoplodex_lib::services::restore::{apply, compare};
    use std::collections::HashSet;

    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            hoplodex_lib::commands::photos::ops::add_photo(
                conn,
                hoplodex_lib::models::record::RecordRef::Firearm(id),
                &support::sample_png_bytes(),
                "a.png",
            )
        })
        .unwrap();
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |c| {
            c.execute("DELETE FROM photos", [])
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    world.edit(id, |f| f.notes = Some("later".into()));
    let source = world.open_typed(&backup).source_id;
    let all: Vec<String> = keys(&world.compare(source, &current(Kind::Firearm, id)))
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert!(all.len() >= 2);

    let stopped = world
        .session
        .write_open(world.id(), |open| {
            let src = open.restore_sources.get(source)?.conn();
            let plan =
                compare::compare(&open.conn, src, &current(Kind::Firearm, id), "2026-12-01")?;
            let chosen: HashSet<String> = all.iter().cloned().collect();
            // Stopped before any attachment: the field write has been made by then.
            Ok(apply::apply(&open.conn, src, &plan, &chosen, &Answers::default(), &|| true))
        })
        .unwrap();

    assert_eq!(stopped.unwrap_err().code, "OPERATION_STOPPED");
    assert_eq!(world.firearm(id).notes.as_deref(), Some("later"), "the field write was undone too");
}

// -- A lock during the check or the upgrade of a copy (#455) ------------------

/// Two more upgrade steps, so a file in a scoped folder is in an older layout.
/// Each runs long enough for a stop to reach it part way, and changes nothing.
pub(crate) const LONG_STEPS: &[(&str, &str)] = &[
    (
        "9103_test_long_step",
        "UPDATE app_state SET changes_waiting = changes_waiting WHERE (WITH RECURSIVE n(i) AS
         (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200000) SELECT count(*) FROM n) > 0;",
    ),
    (
        "9104_test_long_step_again",
        "UPDATE app_state SET changes_waiting = changes_waiting WHERE (WITH RECURSIVE n(i) AS
         (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200000) SELECT count(*) FROM n) > 0;",
    ),
];

/// Rows for a database check to work through, in the plain table a test build
/// allows beside the schema.
pub(crate) const FILL: &str = "CREATE TABLE IF NOT EXISTS filler (content TEXT);
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
    INSERT INTO filler SELECT hex(randomblob(200)) FROM n;";

pub(crate) type Lock = fn(&Session, &MachineSettings);

/// Rows whose constraint `integrity_check` works out again for each: seconds of
/// one running statement, from a small file.
pub(crate) const SLOW_CHECK_FILL: &str = "PRAGMA ignore_check_constraints = 1;
    CREATE TABLE filler (content TEXT CHECK (length(hex(zeroblob(200000))) > 0));
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
    INSERT INTO filler SELECT i FROM n;
    PRAGMA ignore_check_constraints = 0;";

/// Upgrade steps whose second is one statement running for seconds.
pub(crate) const SLOW_STEPS: &[(&str, &str)] = &[
    ("9103_test_short_step", "SELECT 1;"),
    (
        "9104_test_slow_step",
        "UPDATE app_state SET changes_waiting = changes_waiting WHERE (WITH RECURSIVE n(i) AS
         (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000000) SELECT count(*) FROM n) > 0;",
    ),
];

pub(crate) fn lock_now(session: &Session, machine: &MachineSettings) {
    let reason = CloseReason::LockedByUser;
    lifecycle::lock(session, session.current_id(), machine, reason, None).unwrap();
}

pub(crate) fn sleep(session: &Session, machine: &MachineSettings) {
    lifecycle::will_sleep(session, machine);
}

/// A lock landed from inside the work it is to stop.
#[derive(Clone)]
pub(crate) struct LockInside {
    session: Session,
    machine: Arc<MachineSettings>,
    lock: Lock,
    thread: Arc<Mutex<Option<JoinHandle<Duration>>>>,
    landed: Arc<Mutex<Option<Instant>>>,
}

impl LockInside {
    pub(crate) fn new(session: &Session, machine: &Arc<MachineSettings>, lock: Lock) -> Self {
        let (session, machine) = (session.clone(), Arc::clone(machine));
        Self { session, machine, lock, thread: Arc::default(), landed: Arc::default() }
    }

    /// The first call starts the lock on a thread of its own, and returns once
    /// it has asked the running operation to stop. Later calls do nothing.
    pub(crate) fn land(&self) {
        let mut thread = self.thread.lock().unwrap();
        if thread.is_some() {
            return;
        }
        let (session, machine, lock) = (self.session.clone(), Arc::clone(&self.machine), self.lock);
        let start = Instant::now();
        *self.landed.lock().unwrap() = Some(start);
        *thread = Some(std::thread::spawn(move || {
            lock(&session, &machine);
            start.elapsed()
        }));
        while !self.session.operations().is_canceled() {
            assert!(start.elapsed() < Duration::from_secs(10), "the lock never asked it to stop");
            std::thread::yield_now();
        }
    }

    /// Lands the lock from inside the next long statement on `conn`, which is
    /// held there until it has been asked to stop: it can't end first.
    pub(crate) fn land_in_statement(&self, conn: &rusqlite::Connection) {
        unsafe extern "C" fn land(inside: *mut c_void) -> c_int {
            // SAFETY: leaked below, so it outlives the connection.
            unsafe { &*inside.cast::<LockInside>() }.land();
            0 // The lock's own interrupt is what has to stop it.
        }
        let inside: *mut LockInside = Box::leak(Box::new(self.clone()));
        // SAFETY: the hook that calls this runs on the thread that has `conn`.
        // By FFI: `Connection::progress_handler` needs it `&mut`.
        unsafe { ffi::sqlite3_progress_handler(conn.handle(), 1000, Some(land), inside.cast()) };
    }

    /// When the lock landed.
    pub(crate) fn landed(&self) -> Instant {
        self.landed.lock().unwrap().expect("the lock hasn't landed")
    }

    /// Waits for the lock to have landed and returned. Returns how long it took.
    pub(crate) fn finish(&self) -> Duration {
        let start = Instant::now();
        loop {
            if let Some(thread) = self.thread.lock().unwrap().take() {
                return thread.join().unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(30), "the work never reached the point");
            std::thread::yield_now();
        }
    }
}

/// The records of the open collection, to show a stopped open changed none.
pub(crate) fn collection_rows(session: &Session) -> Vec<String> {
    session
        .read(session.current_id(), |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT uid || '|' || make || '|' || model || '|' || coalesce(serial_number, '')
                         || '|' || coalesce(notes, '') || '|' || updated_at
                     FROM firearms ORDER BY uid",
                )
                .map_err(CommandError::from_db)?;
            stmt.query_map([], |row| row.get(0))
                .and_then(Iterator::collect)
                .map_err(CommandError::from_db)
        })
        .unwrap()
}

/// A hook that holds each scratch delete until the sender is dropped.
pub(crate) fn held_deletes()
-> (mpsc::Sender<()>, mpsc::Receiver<()>, impl Fn(&Path) + Send + Sync + 'static) {
    let (release, released) = mpsc::channel::<()>();
    let (holding, held) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    (release, held, move |_: &Path| {
        holding.send(()).ok();
        // Longer than the close waits for anything, and bounded so a failure ends.
        released.lock().unwrap().recv_timeout(Duration::from_secs(40)).ok();
    })
}

/// No file of this process whose path holds `part` is open: no connection to a
/// scratch copy, and so no key, outlives the work that was stopped.
pub(crate) fn assert_no_open_file(part: &str) {
    #[cfg(target_os = "linux")]
    {
        let open = fs::read_dir("/proc/self/fd")
            .unwrap()
            .flatten()
            .filter_map(|fd| fs::read_link(fd.path()).ok())
            .any(|path| path.to_string_lossy().contains(part));
        assert!(!open, "the scratch copy is still open while its overwrite is held");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = part;
}

/// Flips a byte in one page of the closed database at `path`: in a page nothing
/// uses (`unused`), which only SQLCipher's page check reports, or in one holding
/// data, which `integrity_check` reports too. The data is a large value nothing
/// reads, so only a check of the file finds it.
pub(crate) fn damage_a_page(path: &Path, passphrase: &Passphrase, unused: bool) {
    let keyed = |file: &Path| {
        let conn = db::connect(file, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        db::cipher::key(&conn, "main", passphrase).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn
    };
    let conn = keyed(path);
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS filler (content TEXT);
         INSERT INTO filler VALUES (zeroblob(1000000));",
    )
    .unwrap();
    if unused {
        conn.execute_batch("DELETE FROM filler").unwrap();
    }
    drop(conn);
    let whole = fs::read(path).unwrap();
    let probe = path.with_extension("probe");
    for page in (1..whole.len() / 4096).rev() {
        let mut bytes = whole.clone();
        bytes[page * 4096 + 100] ^= 1;
        fs::write(&probe, &bytes).unwrap();
        let conn = keyed(&probe);
        let page_check_fails =
            conn.prepare("PRAGMA cipher_integrity_check").and_then(|mut s| s.exists([])).unwrap();
        let database_check_passes = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .is_ok_and(|result| result == "ok");
        let records_read = conn
            .query_row("SELECT count(notes) FROM firearms", [], |row| row.get::<_, i64>(0))
            .is_ok();
        drop(conn);
        if page_check_fails && records_read && database_check_passes == unused {
            fs::write(path, &bytes).unwrap();
            fs::remove_file(&probe).unwrap();
            return;
        }
    }
    panic!("no such page to damage");
}

/// Opens an older backup to restore from (`import` false), or an older database
/// to import from, with a lock landing at `point` in its scratch copy. Returns
/// how often `end` was reached afterwards.
fn lock_while_opening_an_older_file(import: bool, point: Point, end: Point, lock: Lock) -> usize {
    let world = World::new();
    set_locks(&world, true);
    world.add_firearm("Colt", "Python", "A1");
    let fill = |conn: &rusqlite::Connection| conn.execute_batch(FILL).unwrap();
    world
        .session
        .write(world.id(), |conn| {
            fill(conn);
            Ok(())
        })
        .unwrap();
    let chosen = if import {
        Other::make(&world, "Older", &other_passphrase(), fill).path
    } else {
        world.backup(1)
    };
    let before = collection_rows(&world.session);
    assert!(!before.is_empty(), "nothing to compare");
    let file = fingerprint(&chosen);
    let inside = LockInside::new(&world.session, &world.machine, lock);
    let reached = Arc::new(AtomicUsize::new(0));
    let here = testing::scope(world.dir.path()).extra_steps(LONG_STEPS);
    let copies = testing::scope(world.scratch.path())
        .extra_steps(LONG_STEPS)
        .at_point(point, {
            let inside = inside.clone();
            move |_| inside.land()
        })
        .at_point(end, {
            let reached = Arc::clone(&reached);
            move |_| {
                reached.fetch_add(1, Ordering::SeqCst);
            }
        });

    let typed = if import { OTHER_PASSPHRASE } else { TEST_PASSPHRASE };
    let script = Scripted::answering([Some((typed, None))]);
    let opened = if import {
        open_import(&world, &chosen, &script)
    } else {
        world.open_source(&chosen, &script)
    };
    inside.finish();
    drop((here, copies));

    opened.expect_err("the open went on past the lock");
    assert!(world.session.wait_restore_drops(Duration::from_secs(30)));
    assert_eq!(fs::read_dir(world.scratch.path()).unwrap().count(), 0, "a scratch copy is left");
    assert_eq!(fingerprint(&chosen), file, "the chosen file changed");
    assert!(!world.session.is_open(), "the lock left the collection open");
    reopen(&world);
    assert_eq!(collection_rows(&world.session), before, "the collection changed");
    assert_eq!(world.source_count(), 0);
    reached.load(Ordering::SeqCst)
}

// 031 FR-029, 003 FR-037 (#455): a lock stops the check of an older backup's copy.
#[test]
fn a_lock_stops_the_check_of_an_older_backup() {
    let ran_on =
        lock_while_opening_an_older_file(false, Point::CheckingCopy, Point::CopyChecked, lock_now);
    assert_eq!(ran_on, 0, "the check ran to its end after the lock");
}

// 031 FR-029, 003 FR-037 (#455): a sleep stops its upgrade, which never commits.
#[test]
fn a_sleep_stops_the_upgrade_of_an_older_backup() {
    let ran_on =
        lock_while_opening_an_older_file(false, Point::AfterStep(1), Point::BeforeCommit, sleep);
    assert_eq!(ran_on, 0, "the upgrade went on to commit after the lock");
}

// 032 FR-016, 003 FR-037 (#455): a lock stops the check of an older database to
// import from.
#[test]
fn a_lock_stops_the_check_of_an_older_database_to_import_from() {
    let ran_on =
        lock_while_opening_an_older_file(true, Point::CheckingCopy, Point::CopyChecked, lock_now);
    assert_eq!(ran_on, 0, "the check ran to its end after the lock");
}

// 032 FR-016, 003 FR-037 (#455): a sleep stops its upgrade.
#[test]
fn a_sleep_stops_the_upgrade_of_an_older_database_to_import_from() {
    let ran_on =
        lock_while_opening_an_older_file(true, Point::AfterStep(1), Point::BeforeCommit, sleep);
    assert_eq!(ran_on, 0, "the upgrade went on to commit after the lock");
}

// 003 FR-037 (#455): the close doesn't wait for the scratch copy to be overwritten.
#[test]
fn a_sleep_does_not_wait_for_an_older_databases_scratch_copy_to_be_overwritten() {
    let world = World::new();
    set_locks(&world, true);
    let other = Other::make(&world, "Older", &other_passphrase(), |conn| {
        conn.execute_batch(FILL).unwrap();
    });
    let inside = LockInside::new(&world.session, &world.machine, sleep);
    let (release, held, hold) = held_deletes();
    let _here = testing::scope(world.dir.path()).extra_steps(LONG_STEPS);
    let _copies = testing::scope(world.scratch.path())
        .extra_steps(LONG_STEPS)
        .at_point(Point::CheckingCopy, {
            let inside = inside.clone();
            move |_| inside.land()
        })
        .before_scratch_delete(hold);
    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);

    std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let opening = scope.spawn(|| open_import(&world, &other.path, &script));
        held.recv_timeout(Duration::from_secs(30)).expect("the scratch copy was never deleted");

        assert_no_open_file(&world.scratch.path().canonicalize().unwrap().to_string_lossy());
        // The sleep itself may wait for the overwrite, so it isn't joined yet.
        while world.session.is_open() || world.session.operations().is_running() {
            assert!(
                inside.landed().elapsed() < Duration::from_secs(30),
                "the close waited for the overwrite"
            );
            std::thread::yield_now();
        }
        assert_eq!(
            fs::read_dir(world.scratch.path()).unwrap().count(),
            1,
            "the delete wasn't held"
        );
        assert!(
            !world.session.wait_restore_drops(Duration::from_millis(100)),
            "a quit would not wait for the overwrite"
        );
        drop(release);
        opening.join().unwrap().expect_err("the open went on past the sleep");
        inside.finish();
    });

    assert!(world.session.wait_restore_drops(Duration::from_secs(30)));
    assert_eq!(fs::read_dir(world.scratch.path()).unwrap().count(), 0, "the scratch copy is left");
}

// 032 FR-004 (#455): damage in an older database's data is still refused.
#[test]
fn an_older_database_with_damaged_data_is_refused_for_import() {
    let world = World::new();
    let other = Other::empty(&world, "Damaged");
    damage_a_page(&other.path, &other_passphrase(), false);
    let _here = testing::scope(world.dir.path()).extra_steps(LONG_STEPS);
    let _copies = testing::scope(world.scratch.path()).extra_steps(LONG_STEPS);

    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);
    let err = open_import(&world, &other.path, &script).expect_err("a damaged file was opened");

    assert_eq!(err.code, "DATABASE_DAMAGED");
    assert!(world.session.wait_restore_drops(Duration::from_secs(30)));
    assert_eq!(world.source_count(), 0);
}

/// Opens an older database to import from, whose `fill` or `steps` keep one
/// statement running, with Lock now landing while it does. `end` is reached
/// only if that statement ran to its end. An older backup opens through the same
/// `upgraded_copy`.
fn lock_while_a_statement_runs(
    fill: &str,
    steps: &'static [(&'static str, &'static str)],
    point: Point,
    end: Point,
) {
    let world = World::new();
    set_locks(&world, true);
    let other = Other::make(&world, "Older", &other_passphrase(), |conn| {
        conn.execute_batch(fill).unwrap();
    });
    let inside = LockInside::new(&world.session, &world.machine, lock_now);
    let reached = Arc::new(AtomicUsize::new(0));
    let here = testing::scope(world.dir.path()).extra_steps(steps);
    let copies = testing::scope(world.scratch.path())
        .extra_steps(steps)
        .at_point(point, {
            let inside = inside.clone();
            move |conn| inside.land_in_statement(conn)
        })
        .at_point(end, {
            let reached = Arc::clone(&reached);
            move |_| {
                reached.fetch_add(1, Ordering::SeqCst);
            }
        });

    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);
    let opened = open_import(&world, &other.path, &script);
    inside.finish();
    drop((here, copies));

    opened.expect_err("the open went on past the lock");
    assert!(world.session.wait_restore_drops(Duration::from_secs(30)));
    assert_eq!(reached.load(Ordering::SeqCst), 0, "the statement ran to its end after the lock");
}

// 032 FR-016, 003 FR-037 (#455): a lock interrupts the running database check.
#[test]
fn a_lock_while_an_older_databases_check_runs_stops_it() {
    lock_while_a_statement_runs(
        SLOW_CHECK_FILL,
        LONG_STEPS,
        Point::CheckingCopy,
        Point::CopyChecked,
    );
}

// 032 FR-016, 003 FR-037 (#455): a lock interrupts a running upgrade step.
#[test]
fn a_lock_while_an_older_databases_upgrade_step_runs_stops_it() {
    lock_while_a_statement_runs(FILL, SLOW_STEPS, Point::AfterStep(1), Point::AfterStep(2));
}
