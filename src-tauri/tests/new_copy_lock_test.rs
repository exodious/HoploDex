//! A lock or sleep while the passphrase is being changed, or while a linked
//! copy is being made, stops the work instead of waiting for the whole new copy
//! to be written and checked (003 FR-015, FR-037, 041 FR-003). Real encrypted
//! databases. Every lock lands from a progress event or a test hook, and every
//! wait is for the event itself; [`HANG`] only ends a run that would never end.

use crate::linked_copies_deferred_test::{Desk, pair_with};
use crate::linked_copies_support::Folder;
use crate::restore_lock_test::{
    FILL, Lock, SLOW_CHECK_FILL, assert_no_open_file, held_deletes, sleep,
};
use crate::support::{self, ManualClock, TestEvents, passphrase, test_session_at};

use std::ffi::{c_int, c_void};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MadeCopy, MakeLinkedCopy, Why};
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::{LockSettingsInput, PassphraseChanged};
use hoplodex_lib::services::link::{self, CopyState};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::{Connection, ffi};
use tempfile::TempDir;

pub(crate) const HANG: Duration = Duration::from_secs(30);
const NEW_PASSPHRASE: &str = "a much longer passphrase of several words";
/// A large value nothing reads, so most of the file's pages are its own.
const BIG_VALUE: &str =
    "CREATE TABLE filler (content BLOB); INSERT INTO filler VALUES (zeroblob(4000000));";

pub(crate) fn screen_lock(session: &Session, machine: &MachineSettings) {
    lifecycle::screen_locked(session, machine);
}

/// *Lock now* as the app runs it.
pub(crate) fn lock_now(session: &Session, machine: &MachineSettings) {
    databases::lock_database(session, session.current_id(), machine, None).ok();
}

pub(crate) fn quit(session: &Session, machine: &MachineSettings) {
    lifecycle::quit(session, machine);
}

pub(crate) const EVERY_LOCK: [(&str, Lock); 3] =
    [("sleep", sleep), ("screen lock", screen_lock), ("Lock now", lock_now)];

/// Whether `done` came true before [`HANG`].
pub(crate) fn wait_for(done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > HANG {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

/// A lock landed from inside the work it is to stop.
#[derive(Clone)]
pub(crate) struct Trip {
    session: Session,
    machine: Arc<MachineSettings>,
    lock: Lock,
    thread: Arc<Mutex<Option<JoinHandle<()>>>>,
    took_effect: Arc<AtomicBool>,
}

impl Trip {
    pub(crate) fn new(session: &Session, machine: &Arc<MachineSettings>, lock: Lock) -> Self {
        let (session, machine) = (session.clone(), Arc::clone(machine));
        Self { session, machine, lock, thread: Arc::default(), took_effect: Arc::default() }
    }

    /// The first call starts the lock on a thread of its own and returns once
    /// it has asked the running operation to stop, or, with none running yet,
    /// once it has been taken in. No assertion here, since this also runs
    /// inside SQLite, where a panic aborts: [`finish`](Self::finish) fails a
    /// lock that did neither before [`HANG`].
    pub(crate) fn land(&self) {
        let mut thread = self.thread.lock().unwrap();
        if thread.is_some() {
            return;
        }
        let running = self.session.operations().is_running();
        let seen = self.session.lock_generation();
        let sleeping = std::ptr::fn_addr_eq(self.lock, sleep as Lock);
        let (session, machine, lock) = (self.session.clone(), Arc::clone(&self.machine), self.lock);
        *thread = Some(std::thread::spawn(move || lock(&session, &machine)));
        let took_effect = wait_for(|| {
            if running {
                self.session.operations().is_canceled()
            } else if sleeping {
                self.session.closing_immediately()
            } else {
                self.session.lock_generation() != seen
            }
        });
        self.took_effect.store(took_effect, Ordering::SeqCst);
    }

    pub(crate) fn finish(&self) {
        let thread = self.thread.lock().unwrap().take().expect("the work never reached the point");
        assert!(wait_for(|| thread.is_finished()), "the lock never returned");
        thread.join().unwrap();
        assert!(self.took_effect.load(Ordering::SeqCst), "the lock stopped nothing");
    }
}

/// Calls `run` inside the statements on `conn`, every 1000 of SQLite's steps.
pub(crate) fn inside_statements(conn: &Connection, run: impl Fn() + 'static) {
    unsafe extern "C" fn ran(run: *mut c_void) -> c_int {
        // SAFETY: leaked below, so it outlives the connection.
        let run = unsafe { &*run.cast::<Box<dyn Fn()>>() };
        run();
        0 // The lock's own interrupt is what has to stop it.
    }
    let run: *mut Box<dyn Fn()> = Box::into_raw(Box::new(Box::new(run)));
    // SAFETY: the hook that calls this runs on the thread that has `conn`.
    // By FFI: `Connection::progress_handler` needs it `&mut`.
    unsafe { ffi::sqlite3_progress_handler(conn.handle(), 1000, Some(ran), run.cast()) };
}

/// Lands the lock as `conn` next commits.
pub(crate) fn inside_commit(conn: &Connection, trip: Trip) {
    unsafe extern "C" fn committing(trip: *mut c_void) -> c_int {
        // SAFETY: leaked below, so it outlives the connection.
        unsafe { &*trip.cast::<Trip>() }.land();
        0 // Let the commit go on.
    }
    let trip = Box::into_raw(Box::new(trip));
    // SAFETY: as in `inside_statements`.
    unsafe { ffi::sqlite3_commit_hook(conn.handle(), Some(committing), trip.cast()) };
}

/// The hooks for a new copy in `dir`: the lock lands inside the database check
/// (held there until it has been asked to stop), and `checked` counts the
/// checks that ran to their end.
pub(crate) fn lock_in_the_check(
    dir: &Path,
    trip: &Trip,
    checked: &Arc<AtomicUsize>,
) -> testing::Scope {
    let (trip, checked) = (trip.clone(), Arc::clone(checked));
    testing::scope(dir)
        .at_point(Point::CheckingCopy, move |conn| {
            let trip = trip.clone();
            inside_statements(conn, move || trip.land());
        })
        .at_point(Point::CopyChecked, move |_| {
            checked.fetch_add(1, Ordering::SeqCst);
        })
}

/// Flips one byte in the middle of the file.
fn damage_the_middle(path: &Path) {
    let mut file = fs::OpenOptions::new().read(true).write(true).open(path).unwrap();
    let at = file.metadata().unwrap().len() / 4096 / 2 * 4096 + 100;
    let mut byte = [0];
    file.seek(SeekFrom::Start(at)).unwrap();
    file.read_exact(&mut byte).unwrap();
    byte[0] ^= 1;
    file.seek(SeekFrom::Start(at)).unwrap();
    file.write_all(&byte).unwrap();
}

pub(crate) fn lock_on_screen_lock(session: &Session, machine: &MachineSettings) {
    databases::update_lock_settings(
        session,
        session.current_id(),
        machine,
        &LockSettingsInput { idle_minutes: 30, on_screen_lock: true },
    )
    .unwrap();
}

/// What *Open a database* was told a lock stopped: the operation, and whether
/// it says a lock other than sleep did.
pub(crate) fn reported_stopped(events: &TestEvents) -> Vec<(String, Option<bool>)> {
    events
        .payloads("notice")
        .into_iter()
        .filter(|notice| notice["kind"] == "operationStopped")
        .map(|notice| {
            let by_lock = notice["byLock"].as_bool().filter(|by| *by);
            (notice["operation"].as_str().unwrap().to_owned(), by_lock)
        })
        .collect()
}

// -- Passphrase change --------------------------------------------------------

/// "Mine", open, holding a firearm and whatever `fill` adds.
struct World {
    dir: TempDir,
    _config: TempDir,
    scratch: TempDir,
    machine: Arc<MachineSettings>,
    session: Session,
    events: Arc<TestEvents>,
}

impl World {
    fn new(fill: &str) -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-12-26T09:00:00+00:00");
        let (session, events) = test_session_at(&config.path().join("opened-documents"), clock);
        let world = Self {
            dir: TempDir::new().unwrap(),
            scratch: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            _config: config,
            session,
            events,
        };
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        lock_on_screen_lock(&world.session, &world.machine);
        world
            .session
            .write(world.session.current_id(), |conn| {
                support::answer_photo_storage(conn);
                let firearm = support::firearm("Colt", "Python", "A1");
                firearms::create_firearm(conn, &firearm, false, None)?;
                conn.execute_batch(fill).map_err(CommandError::from_db)
            })
            .unwrap();
        world
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    /// The new copy, while the passphrase is being changed.
    fn new_copy(&self) -> PathBuf {
        self.dir.path().join(".Mine.hoplodex.new")
    }

    fn change(&self) -> Result<PassphraseChanged, CommandError> {
        backups::change_passphrase(
            &self.session,
            self.session.current_id(),
            &self.machine,
            self.scratch.path(),
            &passphrase(),
            &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
        )
    }

    fn open_with(&self, text: &str) -> Result<(), CommandError> {
        let typed = Passphrase::from_input(text.to_owned());
        lifecycle::open(&self.session, &self.machine, &self.path(), &typed, false)
    }

    fn close(&self) {
        let id = self.session.current_id();
        lifecycle::close_normal(
            &self.session,
            id,
            &self.machine,
            hoplodex_lib::models::database::CloseReason::Closed,
        )
        .unwrap();
    }

    /// Of the two passphrases, only `opens` opens the closed database, which
    /// still holds its firearm, and no new copy is left beside it.
    fn assert_opens_only_with(&self, opens: &str, refused: &str) {
        assert!(self.session.wait_restore_drops(HANG), "a delete never ended");
        assert!(!self.new_copy().exists(), "the half-made file is left");
        assert_eq!(self.open_with(refused).unwrap_err().code, "PASSPHRASE_INCORRECT");
        self.open_with(opens).unwrap();
        let firearms: i64 = self
            .session
            .read(self.session.current_id(), |conn| {
                conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get(0))
                    .map_err(CommandError::from_db)
            })
            .unwrap();
        assert_eq!(firearms, 1);
    }

    fn assert_unchanged(&self) {
        self.assert_opens_only_with(support::TEST_PASSPHRASE, NEW_PASSPHRASE);
    }

    /// Changes the passphrase with `lock` landing inside the new copy's check,
    /// which must not run to its end.
    fn change_with_a_lock_in_the_check(&self, name: &str, lock: Lock) {
        let trip = Trip::new(&self.session, &self.machine, lock);
        let checked = Arc::new(AtomicUsize::new(0));
        let hooks = lock_in_the_check(self.dir.path(), &trip, &checked);
        let changed = self.change();
        trip.finish();
        drop(hooks);

        assert_eq!(checked.load(Ordering::SeqCst), 0, "{name}: the check ran to its end");
        assert_eq!(changed.expect_err("the change went through").code, "OPERATION_STOPPED");
        assert!(!self.session.is_open(), "{name} didn't lock");
        if name == "quit" {
            assert!(!self.new_copy().exists(), "quit didn't wait for the overwrite");
        }
    }
}

// 003 FR-037: the check of the re-keyed copy is stopped, not waited for.
#[test]
fn a_sleep_during_the_new_copys_check_stops_the_check() {
    let world = World::new(SLOW_CHECK_FILL);
    world.change_with_a_lock_in_the_check("sleep", sleep);
    world.assert_unchanged();
}

// 003 FR-037, FR-038: a lock stops the change too, while it copies and while it
// checks, rather than waiting for it to finish.
#[test]
fn a_screen_lock_or_lock_now_stops_a_passphrase_change() {
    for (name, lock) in &EVERY_LOCK[1..] {
        let world = World::new(FILL);
        let trip = Trip::new(&world.session, &world.machine, *lock);
        let checks = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&checks);
        let hooks = testing::scope(world.dir.path()).at_point(Point::CheckingCopy, move |_| {
            counting.fetch_add(1, Ordering::SeqCst);
        });
        // The export is what writes the new copy's content.
        world
            .session
            .read(world.session.current_id(), |conn| {
                let (trip, new_copy) = (trip.clone(), world.new_copy());
                inside_statements(conn, move || {
                    if fs::metadata(&new_copy).is_ok_and(|file| file.len() > 64 * 1024) {
                        trip.land();
                    }
                });
                Ok(())
            })
            .unwrap();
        let changed = world.change();
        trip.finish();
        drop(hooks);

        assert_eq!(checks.load(Ordering::SeqCst), 0, "{name}: the copy was finished and checked");
        assert_eq!(changed.expect_err("the change went through").code, "OPERATION_STOPPED");
        assert!(!world.session.is_open(), "{name} didn't lock");
        world.assert_unchanged();

        let world = World::new(SLOW_CHECK_FILL);
        world.change_with_a_lock_in_the_check(name, *lock);
        world.assert_unchanged();
    }
}

// 003 FR-037: quitting is a lock too.
#[test]
fn a_quit_during_the_new_copys_check_stops_the_change() {
    let world = World::new(SLOW_CHECK_FILL);
    world.change_with_a_lock_in_the_check("quit", quit);
    world.assert_unchanged();
}

// 003 FR-037: the half-made copy is overwritten after the lock, not before it.
#[test]
fn the_lock_does_not_wait_for_the_half_made_files_overwrite() {
    let world = World::new(SLOW_CHECK_FILL);
    let trip = Trip::new(&world.session, &world.machine, sleep);
    let checked = Arc::new(AtomicUsize::new(0));
    let (release, held, hold) = held_deletes();
    let _hooks = lock_in_the_check(world.dir.path(), &trip, &checked).before_scratch_delete(hold);

    std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let changing = scope.spawn(|| world.change());
        held.recv_timeout(HANG).expect("the half-made file's overwrite never reached the hook");
        assert!(
            wait_for(|| changing.is_finished() && !world.session.is_open()),
            "the lock waited for the overwrite"
        );
        assert_no_open_file(world.new_copy().to_str().unwrap());
        assert!(
            !world.session.wait_restore_drops(Duration::ZERO),
            "not a delete that quitting waits for"
        );
        drop(release);
        assert_eq!(changing.join().unwrap().unwrap_err().code, "OPERATION_STOPPED");
    });
    trip.finish();
    world.assert_unchanged();
}

// 003 FR-037: a lock that arrives while the current passphrase is still being
// checked stops the change that is about to start.
#[test]
fn a_sleep_before_the_copy_starts_stops_the_change() {
    for (name, lock) in EVERY_LOCK {
        let world = World::new("");
        let trip = Trip::new(&world.session, &world.machine, lock);
        let landing = trip.clone();
        // The first report comes before the current passphrase is checked.
        world.events.on_event(move |event, payload| {
            if event == "passphrase_change:progress" && payload["processed"] == 0 {
                landing.land();
            }
        });
        let checks = Arc::new(AtomicUsize::new(0));
        let counting = Arc::clone(&checks);
        let hooks = testing::scope(world.dir.path()).at_point(Point::CheckingCopy, move |_| {
            counting.fetch_add(1, Ordering::SeqCst);
        });
        let changed = world.change();
        trip.finish();
        drop(hooks);
        world.events.on_event(|_, _| {});

        assert_eq!(checks.load(Ordering::SeqCst), 0, "{name}: the whole copy was made");
        changed.expect_err("the change went through");
        assert!(!world.session.is_open(), "{name} didn't lock");
        assert_eq!(
            reported_stopped(&world.events),
            [("passphraseChange".to_owned(), (name != "sleep").then_some(true))],
            "{name}"
        );
        world.assert_unchanged();
    }
}

// 003 FR-015: once the old file is being replaced the change finishes, and no
// one is told it was stopped.
#[test]
fn a_sleep_after_the_point_of_no_return_reports_no_stop() {
    for (name, lock) in &EVERY_LOCK[..2] {
        let world = World::new("");
        let database_id: String = world
            .session
            .read(world.session.current_id(), |conn| {
                conn.query_row("SELECT database_id FROM app_state", [], |row| row.get(0))
                    .map_err(CommandError::from_db)
            })
            .unwrap();
        // So that the keyring is asked once the file has been replaced.
        world.machine.set_passphrase_saved(&world.path(), &database_id, true);
        let trip = Trip::new(&world.session, &world.machine, *lock);
        let landing = trip.clone();
        let hooks =
            testing::scope(world.dir.path()).before_passphrase_refresh(move || landing.land());
        let changed = world.change();
        trip.finish();
        drop(hooks);

        changed.unwrap_or_else(|err| panic!("{name}: the change failed: {}", err.code));
        assert!(!world.session.is_open(), "{name} didn't lock");
        assert_eq!(reported_stopped(&world.events), [], "{name}: reported as stopped");
        world.assert_opens_only_with(NEW_PASSPHRASE, support::TEST_PASSPHRASE);
    }
}

// 003 FR-015: the copy is proved sound before it replaces anything.
#[test]
fn a_damaged_new_copy_is_still_refused_by_a_passphrase_change() {
    let world = World::new(BIG_VALUE);
    let new_copy = world.new_copy();
    let hooks = testing::scope(world.dir.path())
        .at_point(Point::CheckingCopy, move |_| damage_the_middle(&new_copy));

    let refused = world.change().expect_err("a damaged copy replaced the database");
    drop(hooks);

    assert!(refused.message.contains("didn't pass its checks"), "{}", refused.message);
    world.close();
    world.assert_unchanged();
}

// -- Linked copies ------------------------------------------------------------

/// Desk A's open collection, linked to Desk B or not yet linked at all.
struct Copies {
    folder: Folder,
    a: Desk,
    _b: Option<Desk>,
    out: TempDir,
}

impl Copies {
    fn linked() -> Self {
        let folder = Folder::new();
        let (a, b) = pair_with(&folder, |_| {});
        lock_on_screen_lock(&a.session, &a.machine);
        Self { folder, a, _b: Some(b), out: TempDir::new().unwrap() }
    }

    fn unlinked() -> Self {
        let folder = Folder::new();
        let a = Desk::empty();
        lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
        a.session
            .write(a.id(), |conn| {
                support::answer_photo_storage(conn);
                Ok(())
            })
            .unwrap();
        lock_on_screen_lock(&a.session, &a.machine);
        linked::set_exchange_folder(&a.session, &a.machine, a.id(), folder.path()).unwrap();
        Self { folder, a, _b: None, out: TempDir::new().unwrap() }
    }

    fn fill(&self, sql: &str) {
        self.a
            .session
            .write(self.a.id(), |conn| conn.execute_batch(sql).map_err(CommandError::from_db))
            .unwrap();
    }

    fn destination(&self) -> PathBuf {
        self.out.path().join("Desk C.hoplodex")
    }

    fn make(&self) -> Result<MadeCopy, CommandError> {
        linked::make_linked_copy(
            &self.a.session,
            &self.a.machine,
            self.a.id(),
            &passphrase(),
            MakeLinkedCopy {
                this_name: self._b.is_none().then(|| "Desk A".into()),
                name: "Desk C".into(),
                destination: self.destination(),
            },
        )
    }

    fn trip(&self, lock: Lock) -> Trip {
        Trip::new(&self.a.session, &self.a.machine, lock)
    }

    fn reopen(&self) {
        let a = &self.a;
        lifecycle::open(&a.session, &a.machine, &a.path, &passphrase(), false).unwrap();
        linked::set_exchange_folder(&a.session, &a.machine, a.id(), self.folder.path()).unwrap();
    }

    fn state_of_desk_c(&self, desk: &Desk) -> Option<CopyState> {
        let state = linked::get_link_state(&desk.session, desk.id()).unwrap();
        state.copies.iter().find(|copy| copy.name == "Desk C").map(|copy| copy.state)
    }

    /// Makes Desk C with `lock` landing inside its check, which must not run to
    /// its end, and leaves no file.
    fn make_with_a_lock_in_the_check(&self, name: &str, lock: Lock) {
        let trip = self.trip(lock);
        let checked = Arc::new(AtomicUsize::new(0));
        let hooks = lock_in_the_check(self.out.path(), &trip, &checked);
        let made = self.make();
        trip.finish();
        drop(hooks);

        assert_eq!(checked.load(Ordering::SeqCst), 0, "{name}: the check ran to its end");
        made.expect_err("the copy was made");
        assert!(!self.a.session.is_open(), "{name} didn't lock");
        if name == "quit" {
            assert!(!self.destination().exists(), "quit didn't wait for the overwrite");
        }
        assert!(self.a.session.wait_restore_drops(HANG), "a delete never ended");
        assert!(!self.destination().exists(), "{name}: a file is left");
    }
}

// 041 FR-003: a lock after the other copies are told stops before the new copy
// is written, and the list keeps it as removed, as a failed copy is.
#[test]
fn a_lock_after_the_others_are_told_makes_no_copy() {
    for (name, lock) in EVERY_LOCK {
        let copies = Copies::linked();
        let trip = copies.trip(lock);
        let landing = trip.clone();
        // The file that tells the others has its name.
        let hook = link::testing::run_at(link::Step::Renamed, move || landing.land());
        let made = copies.make();
        trip.finish();
        drop(hook);

        made.expect_err("the copy was made");
        assert!(!copies.a.session.is_open(), "{name} didn't lock");
        assert!(copies.a.session.wait_restore_drops(HANG), "a delete never ended");
        assert!(!copies.destination().exists(), "{name}: a file is left");
        let told = reported_stopped(&copies.a.events);
        assert_eq!(told.len(), 1, "{name}: {told:?}");
        assert_eq!(told[0].0, "makeLinkedCopy", "{name}");
        copies.reopen();
        assert_eq!(copies.state_of_desk_c(&copies.a), Some(CopyState::Removed), "{name}");

        let b = copies._b.as_ref().unwrap();
        for _ in 0..3 {
            copies.a.accept_all();
            copies.a.exchange(Why::Now);
            b.accept_all();
            b.exchange(Why::Now);
        }
        assert_eq!(copies.state_of_desk_c(b), Some(CopyState::Removed), "{name}: B");
    }
}

// 041 FR-003, 003 FR-037: the new linked copy's check is stopped, not waited for.
#[test]
fn a_lock_during_the_linked_copys_check_stops_it() {
    for (name, lock) in EVERY_LOCK {
        let copies = Copies::linked();
        copies.fill(SLOW_CHECK_FILL);
        copies.make_with_a_lock_in_the_check(name, lock);
    }
}

// 041 FR-003, 003 FR-037: quitting is a lock too.
#[test]
fn a_quit_during_the_linked_copys_check_stops_it() {
    let copies = Copies::linked();
    copies.fill(SLOW_CHECK_FILL);
    copies.make_with_a_lock_in_the_check("quit", quit);
}

// 041 FR-003: a copy that passed its check is made, whatever locks after it.
#[test]
fn a_lock_after_the_linked_copys_check_keeps_the_copy() {
    for (name, lock) in EVERY_LOCK {
        let copies = Copies::linked();
        let trip = copies.trip(lock);
        let landing = trip.clone();
        // The first commit on the checked copy.
        let hooks = testing::scope(copies.out.path()).at_point(Point::CopyChecked, move |conn| {
            inside_commit(conn, landing.clone());
        });
        let made = copies.make();
        trip.finish();
        drop(hooks);

        made.unwrap_or_else(|err| panic!("{name}: the copy was taken back: {}", err.code));
        assert!(!copies.a.session.is_open(), "{name} didn't lock");
        assert!(copies.destination().exists(), "{name}: no file");
        assert_eq!(reported_stopped(&copies.a.events), [], "{name}: reported as stopped");
    }
}

// 041 FR-003: stopping the first copy takes the link back.
#[test]
fn a_stopped_first_linked_copy_leaves_the_collection_unlinked() {
    let copies = Copies::unlinked();
    copies.fill(SLOW_CHECK_FILL);
    copies.make_with_a_lock_in_the_check("Lock now", lock_now);

    copies.reopen();
    let state = linked::get_link_state(&copies.a.session, copies.a.id()).unwrap();
    assert!(!state.linked);
    assert!(state.copies.is_empty());
}

// 003 FR-037: the half-made copy is overwritten after the lock, not before it.
#[test]
fn the_lock_does_not_wait_for_the_half_made_copys_overwrite() {
    let copies = Copies::unlinked();
    copies.fill(SLOW_CHECK_FILL);
    let trip = copies.trip(sleep);
    let checked = Arc::new(AtomicUsize::new(0));
    let (release, held, hold) = held_deletes();
    let _hooks = lock_in_the_check(copies.out.path(), &trip, &checked).before_scratch_delete(hold);

    std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let making = scope.spawn(|| copies.make());
        held.recv_timeout(HANG).expect("the half-made copy's overwrite never reached the hook");
        assert!(
            wait_for(|| making.is_finished() && !copies.a.session.is_open()),
            "the lock waited for the overwrite"
        );
        assert_no_open_file(copies.destination().to_str().unwrap());
        assert!(
            !copies.a.session.wait_restore_drops(Duration::ZERO),
            "not a delete that quitting waits for"
        );
        drop(release);
        making.join().unwrap().expect_err("the copy was made");
    });
    trip.finish();
    assert!(copies.a.session.wait_restore_drops(HANG));
    assert!(!copies.destination().exists());
}

// 041 FR-003: a new copy is proved sound.
#[test]
fn a_damaged_new_copy_is_still_refused_as_a_linked_copy() {
    let copies = Copies::unlinked();
    copies.fill(BIG_VALUE);
    let destination = copies.destination();
    let hooks = testing::scope(copies.out.path())
        .at_point(Point::CheckingCopy, move |_| damage_the_middle(&destination));

    copies.make().expect_err("a damaged copy was kept");
    drop(hooks);

    assert!(!copies.destination().exists());
}

// 041 FR-003: nor is one whose every page reads but whose content is wrong.
#[test]
fn a_logically_damaged_linked_copy_is_refused() {
    let copies = Copies::unlinked();
    copies.fill("CREATE TABLE filler (n INTEGER CHECK (n > 0)); INSERT INTO filler VALUES (1);");
    let hooks = testing::scope(copies.out.path()).at_point(Point::CheckingCopy, |conn| {
        conn.execute_batch(
            "PRAGMA ignore_check_constraints = 1; UPDATE filler SET n = -1;
             PRAGMA ignore_check_constraints = 0;",
        )
        .unwrap();
    });

    copies.make().expect_err("a damaged copy was kept");
    drop(hooks);

    assert!(!copies.destination().exists());
}

// -- What *Open a database* is told -------------------------------------------

#[test]
fn a_stopped_change_or_copy_is_reported_to_open_a_database() {
    for (name, lock) in EVERY_LOCK {
        // A sleep keeps the sentence it has always had.
        let by_lock = (name != "sleep").then_some(true);
        let world = World::new(SLOW_CHECK_FILL);
        world.change_with_a_lock_in_the_check(name, lock);
        assert_eq!(
            reported_stopped(&world.events),
            [("passphraseChange".to_owned(), by_lock)],
            "{name}"
        );

        let copies = Copies::unlinked();
        copies.fill(SLOW_CHECK_FILL);
        copies.make_with_a_lock_in_the_check(name, lock);
        let told = reported_stopped(&copies.a.events);
        assert_eq!(told.len(), 1, "{name}: {told:?}");
        assert_eq!(told[0].0, "makeLinkedCopy", "{name}");
    }
}

// An exchange nobody asked to hear about stays quiet when a lock stops it.
#[test]
fn a_stopped_background_exchange_is_not_reported() {
    for (name, lock) in EVERY_LOCK {
        let copies = Copies::linked();
        copies.a.add("Anvil", "Z1");
        let trip = copies.trip(lock);
        let landing = trip.clone();
        let hook = link::testing::run_at(link::Step::NumberTaken, move || landing.land());
        let cycle = linked::exchange(&copies.a.session, &copies.a.machine, Why::Now).unwrap();
        trip.finish();
        drop(hook);

        assert_eq!(cycle.result, Cycle::Nothing, "{name}: the exchange wasn't stopped");
        assert!(!copies.a.session.is_open(), "{name} didn't lock");
        assert_eq!(reported_stopped(&copies.a.events), [], "{name}");
    }
}
