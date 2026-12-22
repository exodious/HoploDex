//! Remembering a database's passphrase on this computer (003 FR-017–FR-019,
//! SC-008; 003 research.md §10). Real SQLCipher files in temp directories and
//! keyring-core's in-memory store, never the OS keyring: run with
//! `--features mock-keyring`.
#![cfg(feature = "mock-keyring")]

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::support;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::databases::ops::{self, Unlock};
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db;
use hoplodex_lib::models::database::{CloseReason, DatabaseStatus, LockSettingsInput};
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, lifecycle};
use support::{
    ManualClock, TEST_PASSPHRASE, TestEvents, other_machine, passphrase, test_session_at,
};
use tempfile::TempDir;

const SERVICE: &str = "io.github.exodious.HoploDex";
const NEW_PASSPHRASE: &str = "a much longer passphrase of several words";

/// keyring-core's in-memory store is one per process, shared by the tests
/// running beside each other. The E2E keyring file is written from all of it
/// and loaded back into it, which could bring back a passphrase another test
/// had forgotten in between, so that test has the store to itself.
static STORE: RwLock<()> = RwLock::new(());

fn sharing_the_store() -> RwLockReadGuard<'static, ()> {
    STORE.read().unwrap_or_else(PoisonError::into_inner)
}

fn store_to_itself() -> RwLockWriteGuard<'static, ()> {
    STORE.write().unwrap_or_else(PoisonError::into_inner)
}

struct World {
    folder: TempDir,
    _config: TempDir,
    scratch: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    _events: Arc<TestEvents>,
    _store: Option<RwLockReadGuard<'static, ()>>,
    /// The session's clock, which each close moves on a minute: a backup's
    /// name says the second it was made, and the app's KDF no longer keeps
    /// two backups of the same file a second apart (`test-kdf`).
    clock: Arc<ManualClock>,
}

impl World {
    /// A computer whose keyring works.
    fn new() -> Self {
        Self::with_keyring(Keyring::mock(None))
    }

    fn with_keyring(keyring: Keyring) -> Self {
        Self { _store: Some(sharing_the_store()), ..Self::with_the_store_to_itself(keyring) }
    }

    /// For a test that holds [`store_to_itself`].
    fn with_the_store_to_itself(keyring: Keyring) -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-05-01T09:00:00-04:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            folder: TempDir::new().unwrap(),
            scratch: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap().with_keyring(keyring)),
            _config: config,
            session: Arc::new(session),
            _events: events,
            _store: None,
            clock,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(format!("{name}.hoplodex"))
    }

    fn path_text(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    /// Creates `name` with the test passphrase and leaves it open.
    fn create(&self, name: &str) {
        lifecycle::create(&self.session, &self.machine, &self.path(name), &passphrase()).unwrap();
    }

    fn close(&self) {
        lifecycle::close_normal(
            &self.session,
            self.session.current_id(),
            &self.machine,
            CloseReason::Closed,
        )
        .unwrap();
        self.clock.advance(jiff::SignedDuration::from_mins(1));
    }

    fn database_id(&self) -> String {
        self.session
            .inspect(self.session.current_id(), |open| Ok(open.database_id.clone()))
            .unwrap()
    }

    fn open(&self, name: &str, unlock: Unlock<'_>) -> Result<DatabaseStatus, CommandError> {
        ops::open_database(
            &self.session,
            &self.machine,
            &self.path_text(name),
            unlock,
            false,
            &Reach::Unconfined,
        )
    }

    fn open_typed(&self, name: &str, text: &str) -> Result<DatabaseStatus, CommandError> {
        self.open(name, Unlock::typed(&Passphrase::from_input(text.to_owned())))
    }

    fn open_remembering(&self, name: &str) -> DatabaseStatus {
        self.open(name, Unlock::Typed { passphrase: &passphrase(), remember: true }).unwrap()
    }

    fn save(&self, text: &str) -> Result<(), CommandError> {
        let typed = Passphrase::from_input(text.to_owned());
        ops::save_passphrase(
            &self.session,
            self.session.current_id(),
            &self.machine,
            self.scratch.path(),
            &typed,
        )
        .map(|_| ())
    }

    fn saved_flag(&self, name: &str) -> bool {
        self.machine.recent_entry(&self.path(name)).is_some_and(|entry| entry.passphrase_saved)
    }

    fn add_firearm(&self, serial: &str) {
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Colt", "Python", serial),
                    false,
                    None,
                )
                .map(|_| ())
            })
            .unwrap();
    }
}

/// What the keyring holds for `database_id`, read straight from the store.
fn stored(database_id: &str) -> Option<String> {
    let entry = keyring_core::Entry::new(SERVICE, &format!("passphrase:{database_id}")).unwrap();
    match entry.get_password() {
        Ok(saved) => Some(saved),
        Err(keyring_core::Error::NoEntry) => None,
        Err(err) => panic!("the keyring failed: {err}"),
    }
}

fn saved_failed(err: &CommandError) -> bool {
    err.code == "PASSPHRASE_INCORRECT"
        && err.details.as_deref().and_then(|d| d["savedPassphraseFailed"].as_bool()) == Some(true)
}

/// A screen lock while a database is opened with "Remember passphrase"
/// ticked, here as another closes for the switch, which locks the database
/// as soon as it opens (003 FR-037): the passphrase that opened it is still
/// saved, as on any open it opened (003 FR-017; code scanning alert
/// plaintext-lifetime/cwe-362/src-tauri/src/session/lifecycle.rs#lifecycle.open).
#[test]
fn a_passphrase_to_remember_is_saved_when_a_screen_lock_locks_the_open_at_once() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    ops::update_lock_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 10, on_screen_lock: true },
    )
    .unwrap();
    world.close();
    world.create("Other");
    let locker = Arc::new(Mutex::new(None));
    let (session, machine, slot) =
        (Arc::clone(&world.session), Arc::clone(&world.machine), Arc::clone(&locker));
    let fired = AtomicBool::new(false);
    world._events.on_event(move |name, payload| {
        if name == "session:closing"
            && payload["reason"] == "switched"
            && !fired.swap(true, Ordering::SeqCst)
        {
            let before = session.lock_generation();
            let (session_, machine_) = (Arc::clone(&session), Arc::clone(&machine));
            *slot.lock().unwrap() =
                Some(thread::spawn(move || lifecycle::screen_locked(&session_, &machine_)));
            let deadline = Instant::now() + Duration::from_secs(10);
            while session.lock_generation() == before {
                assert!(Instant::now() < deadline, "the screen lock never came");
                thread::sleep(Duration::from_millis(1));
            }
        }
    });

    let refused = world
        .open("Main", Unlock::Typed { passphrase: &passphrase(), remember: true })
        .expect_err("locked as soon as it opened");
    locker.lock().unwrap().take().expect("the screen locked").join().unwrap();
    world._events.on_event(|_, _| {});

    assert_eq!(refused.code, "DATABASE_CLOSED", "{refused:?}");
    assert!(!world.session.is_open());
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
    assert!(world.saved_flag("Main"));
}

#[test]
fn saving_a_checked_passphrase_makes_one_entry_holding_it_normalized() {
    let world = World::new();
    // Typed decomposed, as some keyboards send it: e + combining acute.
    let decomposed = "caf\u{65}\u{301} passphrase for the safe";
    lifecycle::create(
        &world.session,
        &world.machine,
        &world.path("Main"),
        &Passphrase::from_input(decomposed.to_owned()),
    )
    .unwrap();
    let id = world.database_id();
    assert_eq!(stored(&id), None, "nothing is saved until asked (003 SC-002)");

    world.save(decomposed).unwrap();

    assert_eq!(stored(&id).as_deref(), Some("caf\u{e9} passphrase for the safe"));
    assert!(world.saved_flag("Main"));
    let status = ops::database_status(&world.session, &world.machine).unwrap();
    assert!(status.passphrase_saved);
    assert!(status.keyring_available);
}

#[test]
fn a_saved_passphrase_opens_its_database_while_another_still_asks() {
    let world = World::new();
    world.create("Saved");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    world.create("Other");
    let other_id = world.database_id();
    world.close();

    let status = world.open("Saved", Unlock::Saved).unwrap();
    assert_eq!(status.name, "Saved");
    assert!(status.passphrase_saved);
    world.close();

    let err = world.open("Other", Unlock::Saved).unwrap_err();
    assert!(saved_failed(&err), "{err:?}");
    assert!(!world.session.is_open());
    assert_eq!(stored(&other_id), None);

    let state = ops::chooser_state(&world.session, &world.machine, None, None, &Reach::Unconfined);
    let saved: Vec<(&str, bool)> =
        state.recent.iter().map(|r| (r.name.as_str(), r.passphrase_saved)).collect();
    assert_eq!(saved, [("Saved", true), ("Other", false)], "most recent first");
    assert!(state.keyring_available);
}

#[test]
fn remembering_at_a_typed_open_writes_the_entry() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.close();

    // An ordinary open saves nothing.
    world.open_typed("Main", TEST_PASSPHRASE).unwrap();
    assert_eq!(stored(&id), None);
    world.close();

    let status = world.open_remembering("Main");
    assert!(status.passphrase_saved);
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
    world.close();
    world.open("Main", Unlock::Saved).unwrap();
}

/// 003 FR-017, FR-018: the recent list's "saved" mark belongs to the database
/// it was saved for. An entry the page re-located onto another database's
/// file (`locate_database`) doesn't get that database's passphrase saved at
/// its open, behind a dialog that never said it would be.
#[test]
fn a_relocated_entry_doesnt_save_another_databases_passphrase() {
    let world = World::new();
    world.create("Saved");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    world.create("Other");
    let other_id = world.database_id();
    world.close();
    world.machine.locate_recent(&world.path("Saved"), &world.path("Other")).unwrap();

    world.open_typed("Other", TEST_PASSPHRASE).unwrap();

    assert_eq!(stored(&other_id), None);
    assert!(!world.saved_flag("Other"), "the mark doesn't pass to another database");
    world.close();
    world.open_typed("Other", TEST_PASSPHRASE).unwrap();
    assert_eq!(stored(&other_id), None);
}

/// code scanning alert key-passphrase/cwe-639/src-tauri/src/commands/databases.rs#ops.open_database:
/// an entry re-located (`locate_database`) has no saved passphrase until the
/// database opens at its new path. Moved onto another file with the same
/// passphrase, the saved one doesn't open it: the native dialog asks, and
/// canceling it opens nothing. Moved onto the database's own file, the
/// dialog asks once, and from then on the saved passphrase opens it again.
#[test]
fn a_relocated_entry_asks_for_the_passphrase_once_before_the_saved_one_opens_it() {
    let world = World::new();
    world.create("Saved");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    world.create("Other");
    world.close();
    let open = |name: &str, script: &Arc<Scripted>| {
        ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(script)),
            &world.path_text(name),
            true,
            false,
            false,
        )
    };

    world.machine.locate_recent(&world.path("Saved"), &world.path("Other")).unwrap();
    assert!(saved_failed(&world.open("Other", Unlock::Saved).unwrap_err()));
    let canceled = Scripted::answering([None]);
    assert_eq!(open("Other", &canceled).unwrap_err().code, "PASSPHRASE_CANCELED");
    assert_eq!(canceled.asked().len(), 1, "the native dialog asks");
    assert!(!world.session.is_open());

    world.machine.locate_recent(&world.path("Other"), &world.path("Saved")).unwrap();
    let typed = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    open("Saved", &typed).unwrap();
    assert_eq!(typed.asked().len(), 1);
    assert_eq!(world.database_id(), id);
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
    assert!(world.saved_flag("Saved"));
    world.close();
    let unasked = Scripted::answering([]);
    open("Saved", &unasked).unwrap();
    assert!(unasked.asked().is_empty(), "the saved passphrase opens it again");
}

/// 003 FR-017: saving the open database's passphrase marks only its own
/// entry. Another database's entry the page moved to its path (and later
/// back) doesn't get the mark, so its next typed open saves nothing.
#[test]
fn saving_marks_only_the_open_databases_own_entry() {
    let world = World::new();
    world.create("Mine");
    let mine_id = world.database_id();
    world.close();
    world.create("Open");
    world.machine.locate_recent(&world.path("Mine"), &world.path("Open")).unwrap();
    world.save(TEST_PASSPHRASE).unwrap();
    world.machine.locate_recent(&world.path("Open"), &world.path("Mine")).unwrap();
    world.close();

    world.open_typed("Mine", TEST_PASSPHRASE).unwrap();

    assert_eq!(stored(&mine_id), None);
    assert!(!world.saved_flag("Mine"));
}

#[test]
fn forgetting_removes_the_entry_for_the_open_database_or_a_listed_one() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();

    let forgotten = ops::forget_saved_passphrase(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap();
    assert!(!forgotten.passphrase_saved);
    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
    assert!(!ops::database_status(&world.session, &world.machine).unwrap().passphrase_saved);

    // From the chooser, with nothing open.
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    ops::forget_saved_passphrase(
        &world.session,
        &world.machine,
        Target::At(&world.path_text("Main")),
    )
    .unwrap();
    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
    assert!(saved_failed(&world.open("Main", Unlock::Saved).unwrap_err()));
}

// 003 US2-5
#[test]
fn removing_a_database_from_the_list_forgets_its_passphrase() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();

    ops::remove_recent_database(&world.machine, &world.path_text("Main"));

    assert_eq!(stored(&id), None);
    assert!(world.machine.recent().is_empty());
    assert!(world.path("Main").is_file(), "the file itself is never touched");
}

#[test]
fn a_stale_saved_passphrase_is_reported_then_replaced_by_the_next_typed_one() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    // The passphrase was changed on another computer.
    keyring_core::Entry::new(SERVICE, &format!("passphrase:{id}"))
        .unwrap()
        .set_password("what it used to be, long ago")
        .unwrap();

    let err = world.open("Main", Unlock::Saved).unwrap_err();
    assert!(saved_failed(&err), "{err:?}");
    assert!(!world.session.is_open());

    let status = world.open_typed("Main", TEST_PASSPHRASE).unwrap();
    assert!(status.passphrase_saved);
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
    world.close();
    world.open("Main", Unlock::Saved).unwrap();
}

/// 003 FR-032: an open with the saved passphrase that finds the database open
/// on another computer names that computer in the take-over's dialog.
#[test]
fn a_saved_open_found_elsewhere_names_the_other_computer_at_the_take_over() {
    let world = World::new();
    world.create("Main");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    drop(db::open_database(&world.path("Main"), &passphrase(), &other_machine(), false).unwrap());

    let err = world.open("Main", Unlock::Saved).unwrap_err();
    assert_eq!(err.code, "DATABASE_OPEN_ELSEWHERE");

    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    ops::open_database_typed(
        &world.session,
        &world.machine,
        &ScriptedDialog(Arc::clone(&script)),
        &world.path_text("Main"),
        false,
        true,
    )
    .unwrap();
    let message = &script.asked()[0].message;
    assert!(message.contains("Only do this if Workshop PC no longer has"), "{message}");
}

/// 003 FR-032: the saved passphrase doesn't stand in for the take-over's
/// confirmation, whatever the page sends. Only typing it in the native dialog
/// takes the database over; without a take-over it opens without asking.
#[test]
fn a_take_over_with_the_saved_passphrase_still_needs_the_native_confirmation() {
    let world = World::new();
    world.create("Main");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    drop(db::open_database(&world.path("Main"), &passphrase(), &other_machine(), false).unwrap());
    let open = |script: &Arc<Scripted>, take_over: bool| {
        ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(script)),
            &world.path_text("Main"),
            true,
            false,
            take_over,
        )
    };

    let unasked = Scripted::answering([]);
    let err = open(&unasked, false).unwrap_err();
    assert_eq!(err.code, "DATABASE_OPEN_ELSEWHERE");
    assert!(unasked.asked().is_empty());

    let canceled = Scripted::answering([None]);
    let err = open(&canceled, true).unwrap_err();
    assert_eq!(err.code, "PASSPHRASE_CANCELED");
    assert!(!world.session.is_open());
    assert_eq!(canceled.asked()[0].title, "Take over \u{201C}Main\u{201D}?");

    let confirmed = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    open(&confirmed, true).unwrap();
    assert!(world.session.is_open());
    assert_eq!(confirmed.asked()[0].primary, "Take over");
}

#[test]
fn a_passphrase_change_updates_the_saved_one_and_a_restore_sets_the_backups() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.add_firearm("A1");
    world.save(TEST_PASSPHRASE).unwrap();
    // The close makes a backup, with the test passphrase.
    world.close();
    world.open("Main", Unlock::Saved).unwrap();

    let changed = backups_ops::change_passphrase(
        &world.session,
        world.session.current_id(),
        &world.machine,
        world.scratch.path(),
        &passphrase(),
        &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
    )
    .unwrap();
    assert!(changed.passphrase_saved);
    assert_eq!(stored(&id).as_deref(), Some(NEW_PASSPHRASE));
    world.close();
    world.open("Main", Unlock::Saved).unwrap();

    let listed = backups_ops::list_backups(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap();
    let backup = &listed.backups.last().expect("the first close made a backup").path;
    let restored = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        backup,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();
    assert!(restored.passphrase_saved);
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE), "the backup's passphrase");
    world.close();
    world.open("Main", Unlock::Saved).unwrap();
}

/// Runs `act`, with the session, the machine settings and the database's
/// path, each time the keyring is about to be asked to save a passphrase of a
/// database in the world's folder.
fn while_the_keyring_asks(
    world: &World,
    act: fn(&Session, &MachineSettings, &str),
) -> db::upgrade::testing::Scope {
    let (session, machine) = (world.session.clone(), world.machine.clone());
    let path = world.path_text("Main");
    db::upgrade::testing::scope(world.folder.path())
        .before_passphrase_refresh(move || act(&session, &machine, &path))
}

fn forget(session: &Session, machine: &MachineSettings, path: &str) {
    ops::forget_saved_passphrase(session, machine, Target::At(path)).unwrap();
}

fn remove(_: &Session, machine: &MachineSettings, path: &str) {
    ops::remove_recent_database(machine, path);
}

/// A saved database, closed, with a backup of it.
fn saved_and_backed_up(world: &World) -> (String, String) {
    world.create("Main");
    let id = world.database_id();
    world.add_firearm("A1");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    world.open("Main", Unlock::Saved).unwrap();
    let backup = backups_ops::list_backups(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap()
    .backups
    .last()
    .expect("the first close made a backup")
    .path
    .clone();
    (id, backup)
}

/// 003 FR-018: the keyring's late answer doesn't keep a passphrase the user
/// forgot, or of a database the user removed from the list, while it was
/// asked: after a typed open to remember it, ...
#[test]
fn a_database_removed_while_the_keyring_asks_after_an_open_keeps_no_passphrase() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.close();
    let _scope = while_the_keyring_asks(&world, remove);

    world.open_remembering("Main");

    assert_eq!(stored(&id), None);
    assert!(world.machine.recent_entry(&world.path("Main")).is_none());
}

/// ... after a typed open that refreshes a saved one, ...
#[test]
fn a_passphrase_forgotten_while_the_keyring_asks_after_an_open_is_not_kept() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    let _scope = while_the_keyring_asks(&world, forget);

    world.open_typed("Main", TEST_PASSPHRASE).unwrap();

    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
}

/// ... after a restore over the open database, ...
#[test]
fn a_passphrase_forgotten_while_the_keyring_asks_after_a_restore_is_not_kept() {
    let world = World::new();
    let (id, backup) = saved_and_backed_up(&world);
    let _scope = while_the_keyring_asks(&world, forget);

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
}

/// ... and after a restore of a database that no longer opens.
#[test]
fn a_passphrase_forgotten_while_the_keyring_asks_after_a_damaged_restore_is_not_kept() {
    let world = World::new();
    let (id, backup) = saved_and_backed_up(&world);
    world.close();
    let _scope = while_the_keyring_asks(&world, forget);

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::At(&world.path_text("Main")),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
}

#[test]
fn a_change_without_a_saved_passphrase_saves_nothing() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    let changed = backups_ops::change_passphrase(
        &world.session,
        world.session.current_id(),
        &world.machine,
        world.scratch.path(),
        &passphrase(),
        &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
    )
    .unwrap();
    assert!(!changed.passphrase_saved);
    assert_eq!(stored(&id), None);
}

#[test]
fn a_backup_opened_directly_does_not_inherit_the_saved_passphrase() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();
    world.add_firearm("A1");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    world.open("Main", Unlock::Saved).unwrap();
    let listed = backups_ops::list_backups(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap();
    let backup = PathBuf::from(&listed.backups[0].path);
    world.close();

    // It opens like any database, with its own new identity (003 research.md §9).
    ops::open_database(
        &world.session,
        &world.machine,
        &backup.to_string_lossy(),
        Unlock::typed(&passphrase()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();
    let backup_id = world.database_id();
    assert_ne!(backup_id, id);
    assert!(!ops::database_status(&world.session, &world.machine).unwrap().passphrase_saved);
    assert_eq!(stored(&backup_id), None);
    world.close();

    let err = ops::open_database(
        &world.session,
        &world.machine,
        &backup.to_string_lossy(),
        Unlock::Saved,
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    assert!(saved_failed(&err), "{err:?}");
    assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE), "the original's is kept");
}

#[test]
fn saving_a_wrong_passphrase_is_refused_by_the_first_page_check() {
    let world = World::new();
    world.create("Main");
    let id = world.database_id();

    let err = world.save("not the passphrase of this one").unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_INCORRECT");
    assert!(err.field_errors.as_ref().is_some_and(|f| f.contains_key("passphrase")));
    assert_eq!(stored(&id), None);
    assert!(!world.saved_flag("Main"));
    // The database stays open and usable.
    world.add_firearm("A1");
}

// 003 US5-4
#[test]
fn without_a_keyring_nothing_is_saved_and_everything_else_works() {
    // The in-memory store is installed anyway, so `stored` can look in it.
    // Under nextest this test has a process to itself, and the unavailable
    // keyring never installs one.
    Keyring::mock(None);
    let world = World::with_keyring(Keyring::off());
    let state = ops::chooser_state(&world.session, &world.machine, None, None, &Reach::Unconfined);
    assert!(!state.keyring_available);

    world.create("Main");
    let id = world.database_id();
    let err = world.save(TEST_PASSPHRASE).unwrap_err();
    assert_eq!(err.code, "KEYRING_UNAVAILABLE");
    assert!(!ops::database_status(&world.session, &world.machine).unwrap().keyring_available);
    world.close();

    // Asking to remember at open still opens it, without saving.
    let status = world.open_remembering("Main");
    assert!(!status.passphrase_saved);
    assert_eq!(stored(&id), None);
    world.add_firearm("A1");
    world.close();
    assert!(saved_failed(&world.open("Main", Unlock::Saved).unwrap_err()));
    world.open_typed("Main", TEST_PASSPHRASE).unwrap();
}

/// The pre-feature entry keys the developer's real database (003 research.md
/// §10). A mock error is put on it: any read, write or delete would consume
/// the error, so finding it still there proves nothing touched the entry.
#[test]
fn the_pre_feature_sqlcipher_key_entry_is_never_touched() {
    let world = World::new();
    let old = keyring_core::Entry::new(SERVICE, "sqlcipher-key").unwrap();
    old.set_password("the old random key").unwrap();
    let mock: &keyring_core::mock::Cred = old.as_any().downcast_ref().unwrap();
    mock.set_error(keyring_core::Error::Invalid("untouched".into(), "sentinel".into()));

    world.create("Main");
    world.save(TEST_PASSPHRASE).unwrap();
    world.close();
    ops::chooser_state(&world.session, &world.machine, None, None, &Reach::Unconfined);
    world.open("Main", Unlock::Saved).unwrap();
    backups_ops::change_passphrase(
        &world.session,
        world.session.current_id(),
        &world.machine,
        world.scratch.path(),
        &passphrase(),
        &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
    )
    .unwrap();
    ops::forget_saved_passphrase(
        &world.session,
        &world.machine,
        Target::Open(world.session.current_id()),
    )
    .unwrap();
    world.close();
    world
        .open(
            "Main",
            Unlock::Typed {
                passphrase: &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
                remember: true,
            },
        )
        .unwrap();
    world.close();
    ops::remove_recent_database(&world.machine, &world.path_text("Main"));

    let untouched = old.get_password().unwrap_err();
    assert!(matches!(untouched, keyring_core::Error::Invalid(ref what, _) if what == "untouched"));
    assert_eq!(old.get_password().unwrap(), "the old random key");
}

/// E2E builds keep the in-memory keyring in a file between launches, so a
/// saved passphrase outlives a relaunch there.
#[test]
fn an_e2e_keyring_file_keeps_saved_passphrases_between_launches() {
    let _alone = store_to_itself();
    let files = TempDir::new().unwrap();
    let file = files.path().join("keyring.json");
    let world = World::with_the_store_to_itself(Keyring::mock(Some(file.clone())));
    world.create("Main");
    let id = world.database_id();
    world.save(TEST_PASSPHRASE).unwrap();
    let written = fs::read_to_string(&file).unwrap();
    assert!(written.contains(&format!("passphrase:{id}")), "{written}");
    assert!(!written.contains("sqlcipher-key"));

    // The next launch starts from the file.
    keyring_core::Entry::new(SERVICE, &format!("passphrase:{id}"))
        .unwrap()
        .delete_credential()
        .unwrap();
    let relaunched = Keyring::mock(Some(file.clone()));
    assert_eq!(
        relaunched.load(&id).map(|p| p.as_str().to_owned()).as_deref(),
        Some(TEST_PASSPHRASE)
    );

    relaunched.forget(&id).unwrap();
    assert!(!fs::read_to_string(&file).unwrap().contains(&id));
}
