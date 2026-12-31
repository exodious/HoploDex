//! A lock or sleep while a backup is restored, while a linked copy is moved
//! here, while an incoming file is checked or while differences from another
//! copy are listed stops the step instead of waiting for it (003 FR-037,
//! 042 FR-025). Real encrypted databases. Every lock lands from a progress
//! event or a test hook, and every wait is for the event itself; [`HANG`] only
//! ends a run that would never end.

use crate::linked_copies_deferred_test::{Desk, pair};
use crate::linked_copies_support::Folder;
use crate::new_copy_lock_test::{
    EVERY_LOCK, HANG, Trip, inside_commit, lock_now, lock_on_screen_lock, quit, reported_stopped,
    screen_lock, wait_for,
};
use crate::restore_lock_test::{FILL, Lock, assert_no_open_file, held_deletes, sleep};
use crate::support::{self, ManualClock, TestEvents, passphrase, test_session_at};

use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MakeLinkedCopy, Why};
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::link::{self, Choice};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::{Connection, ffi};
use tempfile::TempDir;

/// Every lock, Lock now first.
const LOCKS: [(&str, Lock); 3] =
    [("Lock now", lock_now), ("screen lock", screen_lock), ("sleep", sleep)];

fn count_firearms(session: &Session) -> i64 {
    session
        .read(session.current_id(), |conn| {
            conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get(0))
                .map_err(CommandError::from_db)
        })
        .unwrap()
}

/// The names in `dir` containing `part`.
fn names_with(dir: &Path, part: &str) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(part))
        .collect()
}

// -- Restore ------------------------------------------------------------------

/// "Mine", holding one firearm and whatever `fill` adds, backed up, and then
/// given a second firearm that its backup doesn't have.
struct Restoring {
    dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Session,
    events: Arc<TestEvents>,
    backup: PathBuf,
    backups: usize,
}

impl Restoring {
    fn new(fill: &str) -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-12-30T09:00:00+00:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        let mut world = Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            _config: config,
            session,
            events,
            backup: PathBuf::new(),
            backups: 0,
        };
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        lock_on_screen_lock(&world.session, &world.machine);
        world.add("A1", |conn| {
            support::answer_photo_storage(conn);
            conn.execute_batch(fill).unwrap();
        });
        // A close backs it up.
        let id = world.session.current_id();
        lifecycle::close_normal(&world.session, id, &world.machine, CloseReason::Closed).unwrap();
        world.reopen();
        world.add("A2", |_| {});
        // The backup made before restoring must not share the first one's name.
        clock.advance(jiff::SignedDuration::from_secs(60));
        let made = names_with(&world.backup_folder(), "");
        assert_eq!(made.len(), 1, "one backup to restore: {made:?}");
        world.backup = world.backup_folder().join(&made[0]);
        world.backups = made.len();
        world
    }

    fn add(&self, serial: &str, also: impl FnOnce(&Connection)) {
        self.session
            .write(self.session.current_id(), |conn| {
                also(conn);
                let firearm = support::firearm("Colt", "Python", serial);
                firearms::create_firearm(conn, &firearm, false, None).map(|_| ())
            })
            .unwrap();
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn backup_folder(&self) -> PathBuf {
        self.dir.path().join("HoploDex backups")
    }

    fn reopen(&self) {
        lifecycle::open(&self.session, &self.machine, &self.path(), &passphrase(), false).unwrap();
    }

    /// Restores over the open database, or with `damaged` over the closed file.
    fn restore(&self, damaged: bool) -> Result<(), CommandError> {
        let path = self.path();
        let target = if damaged {
            Target::At(path.to_str().unwrap())
        } else {
            Target::Open(self.session.current_id())
        };
        backups::restore_backup(
            &self.session,
            &self.machine,
            self.backup.to_str().unwrap(),
            &passphrase(),
            target,
            false,
            self.session.reach(),
        )
        .map(|_| ())
    }

    fn trip(&self, lock: Lock) -> Trip {
        Trip::new(&self.session, &self.machine, lock)
    }

    /// Lands `trip` as the restore first reports `phase`, and returns the
    /// phases it reports.
    fn lock_at_phase(&self, phase: &'static str, trip: &Trip) -> Arc<Mutex<Vec<String>>> {
        let phases: Arc<Mutex<Vec<String>>> = Arc::default();
        let (seen, trip) = (Arc::clone(&phases), trip.clone());
        self.events.on_event(move |event, payload| {
            if event == "restore:progress" {
                let now = payload["phase"].as_str().unwrap();
                seen.lock().unwrap().push(now.to_owned());
                if now == phase {
                    trip.land();
                }
            }
        });
        phases
    }

    /// No half-made copy and no half-made backup.
    fn assert_nothing_half_made(&self, name: &str) {
        assert!(self.session.wait_restore_drops(HANG), "a delete never ended");
        let left = names_with(self.dir.path(), ".Mine.hoplodex.");
        assert!(left.is_empty(), "{name}: a half-made file is left: {left:?}");
        let made = names_with(&self.backup_folder(), "");
        assert_eq!(made.len(), self.backups, "{name}: {made:?}");
        assert!(made.iter().all(|n| n.ends_with(".hoplodex") && !n.starts_with('.')), "{made:?}");
    }

    /// The closed database still has both firearms and opens as before.
    fn assert_as_it_was(&self, name: &str) {
        self.assert_nothing_half_made(name);
        self.reopen();
        assert_eq!(count_firearms(&self.session), 2, "{name}: the backup replaced the database");
    }
}

// 003 FR-037, FR-028: every lock stops the check of the restored copy, rather
// than waiting for it to finish.
#[test]
fn a_lock_stops_a_restore_in_its_check() {
    for (name, lock) in LOCKS.into_iter().chain([("quit", quit as Lock)]) {
        let world = Restoring::new("");
        let trip = world.trip(lock);
        let landing = trip.clone();
        let (hooks, held) = hold_the_check(world.dir.path(), move || landing.land());
        let restored = world.restore(false);
        trip.finish();
        drop(hooks);

        assert!(!held.finished.load(Ordering::SeqCst), "{name}: the check ran to its end");
        assert_eq!(restored.expect_err("the restore went through").code, "OPERATION_STOPPED");
        assert!(!world.session.is_open(), "{name} didn't lock");
        if name == "quit" {
            let left = names_with(world.dir.path(), ".Mine.hoplodex.");
            assert!(left.is_empty(), "quit didn't wait for the overwrite: {left:?}");
        }
        world.assert_as_it_was(name);
    }
}

// 003 FR-037: the same while the backup is copied, and while the current
// database is backed up before it is replaced.
#[test]
fn a_lock_stops_a_restore_while_it_copies_or_backs_up() {
    for (name, lock) in LOCKS {
        for phase in ["copying", "savingCurrent"] {
            let world = Restoring::new(FILL);
            let trip = world.trip(lock);
            let phases = world.lock_at_phase(phase, &trip);
            let restored = world.restore(false);
            trip.finish();
            world.events.on_event(|_, _| {});

            let phases = phases.lock().unwrap().clone();
            let after = if phase == "copying" { "checking" } else { "replacing" };
            assert!(!phases.iter().any(|p| p == after), "{name} while {phase}: {phases:?}");
            assert_eq!(restored.expect_err("the restore went through").code, "OPERATION_STOPPED");
            assert!(!world.session.is_open(), "{name} didn't lock");
            world.assert_as_it_was(&format!("{name} while {phase}"));
        }
    }
}

// 003 FR-037: the half-made copy is overwritten after the lock, not before it.
#[test]
fn a_stopped_restores_copy_is_overwritten_after_the_lock() {
    let world = Restoring::new("");
    let trip = world.trip(sleep);
    let landing = trip.clone();
    let (release, held, hold) = held_deletes();
    let (hooks, _) = hold_the_check(world.dir.path(), move || landing.land());
    let _hooks = hooks.before_scratch_delete(hold);

    std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let restoring = scope.spawn(|| world.restore(false));
        held.recv_timeout(HANG).expect("the half-made copy's overwrite never reached the hook");
        assert!(
            wait_for(|| restoring.is_finished() && !world.session.is_open()),
            "the lock waited for the overwrite"
        );
        assert_no_open_file(world.dir.path().join(".Mine.hoplodex.").to_str().unwrap());
        assert!(
            !world.session.wait_restore_drops(Duration::ZERO),
            "not a delete that quitting waits for"
        );
        drop(release);
        assert_eq!(restoring.join().unwrap().unwrap_err().code, "OPERATION_STOPPED");
    });
    trip.finish();
    world.assert_as_it_was("sleep");
}

// 003 FR-037: once the file is about to be replaced the restore finishes, and
// no one is told it was stopped.
#[test]
fn a_lock_as_the_file_is_replaced_lets_the_restore_finish() {
    for (name, lock) in LOCKS {
        let world = Restoring::new("");
        let trip = world.trip(lock);
        let landing = trip.clone();
        let hooks = testing::scope(world.dir.path())
            .at_point(Point::BeforeReplace, move |_| landing.land());
        let restored = world.restore(false);
        trip.finish();
        drop(hooks);

        if let Err(err) = restored {
            assert_ne!(err.code, "OPERATION_STOPPED", "{name}");
        }
        assert!(!world.session.is_open(), "{name} didn't lock");
        assert_eq!(reported_stopped(&world.events), [], "{name}: reported as stopped");
        assert!(world.session.wait_restore_drops(HANG), "a delete never ended");
        world.reopen();
        assert_eq!(count_firearms(&world.session), 1, "{name}: not restored");
    }
}

// 003 FR-037: *Open a database* says the restore was stopped, and names sleep
// only for a sleep.
#[test]
fn a_stopped_restore_is_told_to_the_chooser() {
    for (name, lock) in LOCKS {
        let world = Restoring::new("");
        let trip = world.trip(lock);
        world.lock_at_phase("checking", &trip);
        let restored = world.restore(false);
        trip.finish();
        world.events.on_event(|_, _| {});

        restored.expect_err("the restore went through");
        assert_eq!(
            reported_stopped(&world.events),
            [("restore".to_owned(), (name != "sleep").then_some(true))],
            "{name}"
        );
    }
}

// 003 FR-037, US3-6: a restore over a database that doesn't open stops too,
// though there is nothing to lock.
#[test]
fn sleep_and_screen_lock_stop_a_restore_over_a_damaged_database() {
    for (name, lock) in &EVERY_LOCK[..2] {
        let world = Restoring::new("");
        let id = world.session.current_id();
        lifecycle::close_normal(&world.session, id, &world.machine, CloseReason::Closed).unwrap();
        let before = fs::read(world.path()).unwrap();
        let trip = world.trip(*lock);
        world.lock_at_phase("checking", &trip);
        let restored = world.restore(true);
        trip.finish();
        world.events.on_event(|_, _| {});

        assert_eq!(restored.expect_err("the restore went through").code, "OPERATION_STOPPED");
        world.assert_nothing_half_made(name);
        assert_eq!(names_with(world.dir.path(), "damaged"), [""; 0], "{name}: set aside");
        assert!(fs::read(world.path()).unwrap() == before, "{name}: the file changed");
    }
}

// 003 FR-037, US3-6: once that file has been replaced, the restore finishes and
// isn't said to have been stopped.
#[test]
fn a_lock_after_a_damaged_databases_file_is_replaced_lets_the_restore_finish() {
    for (name, lock) in &EVERY_LOCK[..2] {
        let world = Restoring::new("");
        let id = world.session.current_id();
        lifecycle::close_normal(&world.session, id, &world.machine, CloseReason::Closed).unwrap();
        let trip = world.trip(*lock);
        let landing = trip.clone();
        let hooks = testing::scope(world.dir.path())
            .at_point(Point::DamagedReplaced, move |_| landing.land());
        let restored = world.restore(true);
        trip.finish();
        drop(hooks);

        if let Err(err) = restored {
            assert_ne!(err.code, "OPERATION_STOPPED", "{name}");
        }
        assert!(!world.session.is_open(), "{name}: left open");
        assert_eq!(reported_stopped(&world.events), [], "{name}: reported as stopped");
        assert!(world.session.wait_restore_drops(HANG), "a delete never ended");
        world.reopen();
        assert_eq!(count_firearms(&world.session), 1, "{name}: not restored");
    }
}

// -- Moving a linked copy here ------------------------------------------------

/// Desk A with nothing open, and a linked copy of its collection to move here.
struct Moving {
    a: Desk,
    _folder: Folder,
    out: TempDir,
}

impl Moving {
    fn new(fill: &str) -> Self {
        let folder = Folder::new();
        let a = Desk::empty();
        lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
        a.session
            .write(a.id(), |conn| {
                support::answer_photo_storage(conn);
                conn.execute_batch(fill).map_err(CommandError::from_db)
            })
            .unwrap();
        lock_on_screen_lock(&a.session, &a.machine);
        linked::set_exchange_folder(&a.session, &a.machine, a.id(), folder.path()).unwrap();
        let moving = Self { a, _folder: folder, out: TempDir::new().unwrap() };
        linked::make_linked_copy(
            &moving.a.session,
            &moving.a.machine,
            moving.a.id(),
            &passphrase(),
            MakeLinkedCopy {
                this_name: Some("Desk A".into()),
                name: "Desk C".into(),
                destination: moving.path(),
            },
        )
        .unwrap();
        databases::lock_database(&moving.a.session, moving.a.id(), &moving.a.machine, None)
            .unwrap();
        moving
    }

    fn path(&self) -> PathBuf {
        self.out.path().join("Desk C.hoplodex")
    }

    fn move_here(&self) -> Result<(), CommandError> {
        linked::move_linked_copy_here(&self.a.session, &self.a.machine, &self.path(), &passphrase())
    }

    fn trip(&self, lock: Lock) -> Trip {
        Trip::new(&self.a.session, &self.a.machine, lock)
    }
}

// 042 FR-014, 003 FR-037: a stopped move changes nothing.
#[test]
fn a_stopped_move_here_leaves_the_copy_as_it_was() {
    for (name, lock) in [("screen lock", screen_lock as Lock), ("sleep", sleep as Lock)] {
        let moving = Moving::new("");
        let before = fs::read(moving.path()).unwrap();
        let trip = moving.trip(lock);
        let landing = trip.clone();
        let (hooks, held) = hold_the_check(moving.out.path(), move || landing.land());
        let moved = moving.move_here();
        trip.finish();
        drop(hooks);

        assert!(!held.finished.load(Ordering::SeqCst), "{name}: the check ran to its end");
        let err = moved.expect_err("the copy was moved");
        assert_eq!(err.code, "OPERATION_STOPPED", "{name}");
        assert_eq!(err.message, "The move was stopped. Nothing was changed.", "{name}");
        assert!(fs::read(moving.path()).unwrap() == before, "{name}: the copy changed");
    }
}

// 042 FR-014: a stop that comes as the check ends is still seen before the keys
// change.
#[test]
fn a_lock_as_the_moves_check_ends_leaves_the_copy_as_it_was() {
    for (name, lock) in [("screen lock", screen_lock as Lock), ("sleep", sleep as Lock)] {
        let moving = Moving::new("");
        let before = fs::read(moving.path()).unwrap();
        let trip = moving.trip(lock);
        let landing = trip.clone();
        let hooks =
            testing::scope(moving.out.path()).at_point(Point::CopyChecked, move |_| landing.land());
        let moved = moving.move_here();
        trip.finish();
        drop(hooks);

        assert_eq!(moved.expect_err("the copy was moved").code, "OPERATION_STOPPED", "{name}");
        assert!(fs::read(moving.path()).unwrap() == before, "{name}: the copy changed");
    }
}

// 042 FR-014: a move past its last check for a stop is finished.
#[test]
fn a_lock_after_the_moves_check_does_not_undo_it() {
    for (name, lock) in [("screen lock", screen_lock as Lock), ("sleep", sleep as Lock)] {
        let moving = Moving::new("");
        let trip = moving.trip(lock);
        let landing = trip.clone();
        // The first commit on the checked copy, where its keys change.
        let hooks = testing::scope(moving.out.path()).at_point(Point::CopyChecked, move |conn| {
            inside_commit(conn, landing.clone());
        });
        let moved = moving.move_here();
        trip.finish();
        drop(hooks);

        moved.unwrap_or_else(|err| panic!("{name}: the move was taken back: {}", err.code));
        let conn = support::peek(&moving.path());
        let moved_at: i64 = conn
            .query_row(
                "SELECT count(*) FROM link_copy WHERE name = 'Desk C' AND moved_at IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(moved_at, 1, "{name}: not moved");
    }
}

// -- The check of an incoming file --------------------------------------------

/// What [`hold_the_check`] saw.
#[derive(Default)]
struct Held {
    landed: AtomicBool,
    /// The held check went on to its end.
    finished: AtomicBool,
}

/// Holds the first database check under `dir` at a running statement, lands
/// `stop` there, and lets it go on only once it has been interrupted: a check
/// that nothing interrupts goes on after [`HANG`], and runs to its end.
fn hold_the_check(
    dir: &Path,
    stop: impl Fn() + Send + Sync + 'static,
) -> (testing::Scope, Arc<Held>) {
    struct Inside {
        db: *mut ffi::sqlite3,
        stop: Arc<dyn Fn() + Send + Sync>,
        held: Arc<Held>,
    }
    unsafe extern "C" fn ran(inside: *mut c_void) -> c_int {
        // SAFETY: leaked below, so it outlives the connection.
        let inside = unsafe { &*inside.cast::<Inside>() };
        if !inside.held.landed.swap(true, Ordering::SeqCst) {
            (inside.stop)();
            let start = Instant::now();
            // SAFETY: the connection running this statement.
            while unsafe { ffi::sqlite3_is_interrupted(inside.db) } == 0 && start.elapsed() < HANG {
                std::thread::yield_now();
            }
        }
        0 // The stop's own interrupt is what has to end it.
    }

    let held: Arc<Held> = Arc::default();
    let stop: Arc<dyn Fn() + Send + Sync> = Arc::new(stop);
    // The check runs on a thread of its own; its end is reported on the one
    // that asked for it.
    let checking: Arc<Mutex<Option<ThreadId>>> = Arc::default();
    let scope = testing::scope(dir)
        .at_point(Point::CheckingCopy, {
            let (held, checking) = (Arc::clone(&held), Arc::clone(&checking));
            move |conn| {
                let mut checking = checking.lock().unwrap();
                if checking.is_some() {
                    return;
                }
                *checking = Some(std::thread::current().id());
                // SAFETY: the handle is only kept while `conn` runs statements.
                let db = unsafe { conn.handle() };
                let inside =
                    Box::new(Inside { db, stop: Arc::clone(&stop), held: Arc::clone(&held) });
                let inside = Box::into_raw(inside);
                // SAFETY: the hook that calls this runs on the thread that has `conn`.
                unsafe { ffi::sqlite3_progress_handler(db, 100, Some(ran), inside.cast()) };
            }
        })
        .at_point(Point::CopyChecked, {
            let held = Arc::clone(&held);
            move |_| {
                if *checking.lock().unwrap() == Some(std::thread::current().id()) {
                    held.finished.store(true, Ordering::SeqCst);
                }
            }
        });
    (scope, held)
}

/// How many new records A sends.
const INCOMING: usize = 100;

/// Two linked copies, A's new records waiting for B.
fn waiting() -> (Folder, Desk, Desk) {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    lock_on_screen_lock(&b.session, &b.machine);
    for i in 0..INCOMING {
        a.add("Anvil", &format!("IN-{i}"));
    }
    a.exchange(Why::Now);
    (folder, a, b)
}

// 041 FR-021, 003 FR-037: an incoming file's check is stopped, not waited for,
// and the file is neither refused nor lost.
#[test]
fn a_lock_stops_the_check_of_an_incoming_file() {
    for (name, lock) in LOCKS {
        let (folder, _a, b) = waiting();
        let trip = Trip::new(&b.session, &b.machine, lock);
        let landing = trip.clone();
        let (hooks, held) = hold_the_check(b.path.parent().unwrap(), move || landing.land());
        let cycle = linked::exchange(&b.session, &b.machine, Why::Now).unwrap();
        trip.finish();
        drop(hooks);

        assert!(held.landed.load(Ordering::SeqCst), "no file was checked");
        assert!(!held.finished.load(Ordering::SeqCst), "{name}: the check ran to its end");
        assert_eq!(cycle.result, Cycle::Nothing, "{name}");
        assert!(!b.session.is_open(), "{name} didn't lock");

        lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
        linked::set_exchange_folder(&b.session, &b.machine, b.id(), folder.path()).unwrap();
        b.exchange(Why::Now);
        assert!(b.has_serial("IN-0"), "{name}: the changes never arrived");
    }

    // Stopped with the database left open: nothing is said to be wrong with the
    // file.
    let (_folder, _a, b) = waiting();
    let session = b.session.clone();
    let (hooks, held) = hold_the_check(b.path.parent().unwrap(), move || {
        session.operations().stop_with_session();
    });
    linked::exchange(&b.session, &b.machine, Why::Now).unwrap();
    drop(hooks);

    assert!(held.landed.load(Ordering::SeqCst), "no file was checked");
    assert!(!held.finished.load(Ordering::SeqCst), "the check ran to its end");
    let state = linked::get_link_state(&b.session, b.id()).unwrap();
    assert!(state.refused.is_empty() && state.refused_more == 0, "the file was refused");
    b.exchange(Why::Now);
    assert!(b.has_serial("IN-0"), "the changes never arrived");
}

// 041 FR-021, 003 FR-037: comparing what an incoming file holds looks for a
// stop between records.
#[test]
fn a_lock_stops_comparing_an_incoming_file() {
    for (name, lock) in LOCKS {
        let (folder, _a, b) = waiting();
        let trip = Trip::new(&b.session, &b.machine, lock);
        let landing = trip.clone();
        let compared = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&compared);
        let hook = link::testing::run_at(link::Step::IncomingRecord, move || {
            if count.fetch_add(1, Ordering::SeqCst) == 0 {
                landing.land();
            }
        });
        let cycle = linked::exchange(&b.session, &b.machine, Why::Now).unwrap();
        trip.finish();
        drop(hook);

        let compared = compared.load(Ordering::SeqCst);
        assert!(compared < INCOMING, "{name}: every record was compared");
        assert_eq!(cycle.result, Cycle::Nothing, "{name}");
        assert!(!b.session.is_open(), "{name} didn't lock");

        lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
        linked::set_exchange_folder(&b.session, &b.machine, b.id(), folder.path()).unwrap();
        b.exchange(Why::Now);
        assert!(b.has_serial("IN-0"), "{name}: the changes never arrived");
    }
}

// -- Listing differences ------------------------------------------------------

const RECORDS: usize = 5;

/// Two linked copies that differ in the notes of [`RECORDS`] firearms.
struct Differing {
    a: Desk,
    b: Desk,
    _folder: Folder,
}

impl Differing {
    fn new() -> Self {
        let folder = Folder::new();
        let (a, b) = pair(&folder);
        for i in 0..RECORDS {
            a.add("Anvil", &format!("D-{i}"));
        }
        for _ in 0..3 {
            a.exchange(Why::Now);
            b.accept_all();
            b.exchange(Why::Now);
            a.accept_all();
        }
        b.session
            .write(b.id(), |conn| {
                conn.execute("UPDATE firearms SET notes = 'from B'", [])
                    .map_err(CommandError::from_db)
            })
            .unwrap();
        lock_on_screen_lock(&a.session, &a.machine);
        Self { a, b, _folder: folder }
    }

    fn compare(
        &self,
    ) -> Result<Vec<hoplodex_lib::commands::linked_copies::Conflict>, CommandError> {
        linked::compare_other_copy(&self.a.session, self.a.id(), &self.b.path, &passphrase())
    }

    /// Counts the records listed from here on, landing `trip` at the `at`th.
    fn listing(&self, at: usize, trip: Option<&Trip>) -> (link::testing::Stop, Arc<AtomicUsize>) {
        let listed = Arc::new(AtomicUsize::new(0));
        let (count, trip) = (Arc::clone(&listed), trip.cloned());
        let hook = link::testing::run_at(link::Step::ListingRecord, move || {
            if count.fetch_add(1, Ordering::SeqCst) + 1 == at
                && let Some(trip) = &trip
            {
                trip.land();
            }
        });
        (hook, listed)
    }

    fn reopen(&self) {
        let a = &self.a;
        lifecycle::open(&a.session, &a.machine, &a.path, &passphrase(), false).unwrap();
    }

    fn taken(&self) -> i64 {
        self.a
            .session
            .read(self.a.id(), |conn| {
                conn.query_row("SELECT count(*) FROM firearms WHERE notes = 'from B'", [], |row| {
                    row.get(0)
                })
                .map_err(CommandError::from_db)
            })
            .unwrap()
    }

    fn assert_no_comparison_copy(&self) {
        assert!(self.a.session.wait_restore_drops(HANG), "a delete never ended");
        let left = names_with(self.a.path.parent().unwrap(), ".compare-");
        assert!(left.is_empty(), "a comparison's copy is left: {left:?}");
    }
}

// 042 FR-025, 003 FR-037: listing the differences looks for a stop between
// records, when comparing and both times it is listed as they are taken.
#[test]
fn a_lock_stops_listing_differences() {
    for (name, lock) in LOCKS {
        // Comparing.
        let copies = Differing::new();
        let trip = Trip::new(&copies.a.session, &copies.a.machine, lock);
        let (hook, listed) = copies.listing(1, Some(&trip));
        let compared = copies.compare();
        trip.finish();
        drop(hook);
        assert!(listed.load(Ordering::SeqCst) < RECORDS, "{name}: compare listed everything");
        assert!(compared.is_err(), "{name}: compare returned rows");
        copies.assert_no_comparison_copy();

        // How many records one whole listing looks at.
        copies.reopen();
        let (hook, listed) = copies.listing(0, None);
        copies.compare().unwrap();
        drop(hook);
        let whole = listed.load(Ordering::SeqCst);
        assert!(whole >= RECORDS, "{whole}");
        linked::discard_other_copy(&copies.a.session, copies.a.id()).unwrap();

        // Taking: the listing before anything is saved (1st record), the
        // apply's own, and the one that counts what was taken.
        for (at, saved) in [(1, false), (whole + 1, false), (2 * whole + 1, true)] {
            let copies = Differing::new();
            let choices: BTreeMap<String, Choice> = copies
                .compare()
                .unwrap()
                .into_iter()
                .map(|row| (row.key, Choice::Theirs))
                .collect();
            let trip = Trip::new(&copies.a.session, &copies.a.machine, lock);
            let (hook, listed) = copies.listing(at, Some(&trip));
            let applied = linked::apply_other_copy(
                &copies.a.session,
                &copies.a.machine,
                copies.a.id(),
                choices,
            );
            trip.finish();
            drop(hook);

            let listed = listed.load(Ordering::SeqCst);
            assert!(listed < at - 1 + whole, "{name}: listed on to {listed} after {at}");
            assert_eq!(applied.is_ok(), saved, "{name} at {at}");
            copies.assert_no_comparison_copy();
            copies.reopen();
            let taken = if saved { RECORDS as i64 } else { 0 };
            assert_eq!(copies.taken(), taken, "{name} at {at}");
        }
    }
}
