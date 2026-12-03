//! Passphrases typed in the native dialog, never in the page (amended
//! 2026-11-04 to 003 FR-007; 003 contracts/ui-databases.md §0): what each
//! flow asks, how a wrong passphrase is asked for again under its field, what
//! Cancel returns, the backup check that keeps its passphrase for the restore,
//! and the dialogs a screen lock, a sleep or a close takes down. Real
//! SQLCipher files in temp directories, through a scripted dialog.

use crate::support;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::databases::ops;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db;
use hoplodex_lib::models::database::{CloseReason, IdlePauseReason};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::passphrase_dialog::{
    self, Answer, Asked, DialogWindow, Event, Field, PassphraseDialog, Request, Retry, Shape, Step,
};
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use support::{
    ManualClock, TEST_PASSPHRASE, TestEvents, other_machine, passphrase, test_session_at,
};
use tempfile::TempDir;

/// One press of the dialog's primary button: the passphrase and, for a
/// change, the current one. `None` is Cancel.
pub(crate) type Press = Option<(&'static str, Option<&'static str>)>;

/// A dialog that answers from a script, records what it was asked and the
/// retries it showed, and cancels once the script runs out.
#[derive(Default)]
pub(crate) struct Scripted {
    script: Mutex<VecDeque<Press>>,
    asked: Mutex<Vec<Request>>,
    retries: Mutex<Vec<Retry>>,
    /// Sends nothing when shown, so a test can take it down.
    silent: bool,
    /// Runs once the first press is sent, while what was typed is tried.
    then: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    closed: AtomicBool,
}

impl Scripted {
    pub(crate) fn answering(script: impl IntoIterator<Item = Press>) -> Arc<Self> {
        Arc::new(Self { script: Mutex::new(script.into_iter().collect()), ..Self::default() })
    }

    pub(crate) fn silent() -> Arc<Self> {
        Arc::new(Self { silent: true, ..Self::default() })
    }

    fn next(&self) -> Event {
        match self.script.lock().unwrap().pop_front().flatten() {
            Some((typed, current)) => Event::Submitted(Answer {
                passphrase: Passphrase::from_typed(typed),
                current: current.map(Passphrase::from_typed),
            }),
            None => Event::Cancelled,
        }
    }

    /// Runs `then` once, when the dialog is shown and its press has been sent.
    pub(crate) fn then(&self, then: impl FnOnce() + Send + 'static) {
        *self.then.lock().unwrap() = Some(Box::new(then));
    }

    pub(crate) fn asked(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }

    fn retries(&self) -> Vec<Retry> {
        self.retries.lock().unwrap().clone()
    }
}

pub(crate) struct ScriptedDialog(pub(crate) Arc<Scripted>);

impl PassphraseDialog for ScriptedDialog {
    fn open(
        &self,
        request: &Request,
        events: Sender<Event>,
    ) -> Result<Box<dyn DialogWindow>, String> {
        self.0.asked.lock().unwrap().push(request.clone());
        if !self.0.silent {
            let _ = events.send(self.0.next());
        }
        let then = self.0.then.lock().unwrap().take();
        if let Some(then) = then {
            then();
        }
        Ok(Box::new(ScriptedWindow { script: Arc::clone(&self.0), events }))
    }
}

struct ScriptedWindow {
    script: Arc<Scripted>,
    events: Sender<Event>,
}

impl DialogWindow for ScriptedWindow {
    fn retry(&self, retry: &Retry) {
        self.script.retries.lock().unwrap().push(retry.clone());
        let _ = self.events.send(self.script.next());
    }

    fn close(&self) {
        self.script.closed.store(true, Ordering::SeqCst);
    }
}

const WRONG: &str = "not the passphrase at all";
const NEW: &str = "a brand new passphrase";

struct World {
    dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Session,
    _events: Arc<TestEvents>,
    clock: Arc<ManualClock>,
}

impl World {
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-11-04T09:00:00-05:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            _config: config,
            session,
            _events: events,
            clock,
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn path_text(&self) -> String {
        self.path().to_string_lossy().into_owned()
    }

    /// Creates "Mine" with the test passphrase and closes it.
    fn create_closed(&self) {
        lifecycle::create(&self.session, &self.machine, &self.path(), &passphrase()).unwrap();
        self.close();
    }

    fn close(&self) {
        lifecycle::close_normal(
            &self.session,
            self.session.current_id(),
            &self.machine,
            CloseReason::Closed,
        )
        .unwrap();
    }

    fn open_typed(
        &self,
        script: &Arc<Scripted>,
        take_over: bool,
    ) -> Result<(), hoplodex_lib::commands::CommandError> {
        let dialog = ScriptedDialog(Arc::clone(script));
        ops::open_database_typed(
            &self.session,
            &self.machine,
            &dialog,
            &self.path_text(),
            false,
            take_over,
        )
        .map(|_| ())
    }
}

#[test]
fn a_wrong_passphrase_is_asked_for_again_under_the_field_until_the_right_one() {
    let world = World::new();
    world.create_closed();
    let script = Scripted::answering([Some((WRONG, None)), Some((TEST_PASSPHRASE, None))]);

    world.open_typed(&script, false).unwrap();

    assert!(world.session.is_open());
    let asked = script.asked();
    assert_eq!(asked.len(), 1, "one dialog, asked again in place");
    assert_eq!(asked[0].title, "Open \u{201C}Mine\u{201D}");
    assert_eq!(asked[0].shape, Shape::Enter);
    assert_eq!(asked[0].primary, "Open");
    let retries = script.retries();
    assert_eq!(retries.len(), 1);
    assert_eq!(retries[0].field, Field::Passphrase);
    assert!(retries[0].message.starts_with("That passphrase didn't open \u{201C}Mine\u{201D}."));
}

#[test]
fn cancel_before_any_try_changes_nothing_and_says_so() {
    let world = World::new();
    world.create_closed();
    let script = Scripted::answering([None]);

    let err = world.open_typed(&script, false).unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELLED");
    assert!(!world.session.is_open());
}

/// 003 US3-6: the chooser offers a restore after a passphrase that didn't
/// open the database, so Cancel after one returns that refusal.
#[test]
fn cancel_after_a_wrong_passphrase_returns_the_refusal() {
    let world = World::new();
    world.create_closed();
    let script = Scripted::answering([Some((WRONG, None)), None]);

    let err = world.open_typed(&script, false).unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_INCORRECT");
    assert!(!world.session.is_open());
}

/// 003 FR-032: typing the passphrase again is the take-over's confirmation,
/// and the dialog names the computer the open found it open on.
#[test]
fn a_take_over_asks_again_naming_the_other_computer() {
    let world = World::new();
    {
        let conn = db::create_database(&world.path(), &passphrase(), &other_machine()).unwrap();
        conn.execute(
            "UPDATE app_state SET open_machine_id = ?1, open_machine_name = ?2, open_since = ?3",
            rusqlite::params![other_machine().id, "Workshop PC", "2026-11-03T14:30:05Z"],
        )
        .unwrap();
    }
    let first = Scripted::answering([Some((TEST_PASSPHRASE, None))]);

    let refused = world.open_typed(&first, false).unwrap_err();
    assert_eq!(refused.code, "DATABASE_OPEN_ELSEWHERE");
    assert!(!world.session.is_open());

    let again = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    world.open_typed(&again, true).unwrap();

    assert!(world.session.is_open());
    let asked = &again.asked()[0];
    assert_eq!(asked.title, "Take over \u{201C}Mine\u{201D}?");
    assert_eq!(asked.primary, "Take over");
    assert!(
        asked.message.contains("Only do this if Workshop PC no longer has"),
        "{}",
        asked.message
    );
}

/// 003 FR-032: a marker that names nothing still reads as a sentence, in the
/// refusal and in the dialog.
#[test]
fn a_marker_with_an_empty_name_reads_sensibly() {
    let world = World::new();
    {
        let conn = db::create_database(&world.path(), &passphrase(), &other_machine()).unwrap();
        conn.execute(
            "UPDATE app_state SET open_machine_id = ?1, open_machine_name = '', open_since = ?2",
            rusqlite::params![other_machine().id, "2026-11-03T14:30:05Z"],
        )
        .unwrap();
    }

    let refused = world.open_typed(&Scripted::answering([Some((TEST_PASSPHRASE, None))]), false);
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, "DATABASE_OPEN_ELSEWHERE");
    assert_eq!(
        refused.message,
        "This database is open on another computer, or was when it last closed there."
    );
    assert_eq!(refused.details_str("machineName").as_deref(), Some("another computer"));

    let script = Scripted::answering([None]);
    world.open_typed(&script, true).unwrap_err();
    let message = &script.asked()[0].message;
    assert!(message.contains("Only do this if another computer no longer has"), "{message}");
}

/// The name and folder are checked before the passphrase is asked for, so a
/// refusal there costs no typing.
#[test]
fn creating_refuses_the_name_or_folder_before_asking_for_a_passphrase() {
    let world = World::new();
    world.create_closed();
    let script = Scripted::answering([Some((NEW, None))]);
    let dialog = ScriptedDialog(Arc::clone(&script));
    let folder = world.dir.path().to_string_lossy().into_owned();

    let exists = ops::create_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &folder,
        "Mine",
        &Reach::Unconfined,
    )
    .unwrap_err();
    let unnamed = ops::create_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &folder,
        "",
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(exists.code, "DATABASE_EXISTS");
    assert_eq!(unnamed.code, "VALIDATION_ERROR");
    assert!(script.asked().is_empty());
}

/// 003 FR-003, FR-004: the dialog asks for the new passphrase twice, with the
/// strength hint and the acknowledgement, and the database opens with it.
#[test]
fn creating_asks_for_a_new_passphrase_and_opens_with_it() {
    let world = World::new();
    let script = Scripted::answering([Some((NEW, None))]);
    let dialog = ScriptedDialog(Arc::clone(&script));
    let folder = world.dir.path().join("New folder").to_string_lossy().into_owned();

    ops::create_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &folder,
        "Fresh",
        &Reach::Unconfined,
    )
    .unwrap();

    let asked = &script.asked()[0];
    assert_eq!(asked.shape, Shape::Choose { current: false, acknowledgement: true });
    assert_eq!(asked.primary, "Create database");
    let path = world.dir.path().join("New folder").join("Fresh.hoplodex");
    world.close();
    lifecycle::open(&world.session, &world.machine, &path, &Passphrase::from_typed(NEW), false)
        .unwrap();
}

#[test]
fn cancelling_the_create_dialog_makes_nothing() {
    let world = World::new();
    let script = Scripted::answering([None]);
    let dialog = ScriptedDialog(Arc::clone(&script));
    let folder = world.dir.path().to_string_lossy().into_owned();

    let err = ops::create_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &folder,
        "Fresh",
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELLED");
    assert!(!world.dir.path().join("Fresh.hoplodex").exists());
}

/// 003 FR-015: a wrong current passphrase is asked for again under its own
/// field, and the change goes ahead once it is right.
#[test]
fn a_change_asks_again_for_a_wrong_current_passphrase() {
    let world = World::new();
    lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
    let scratch = TempDir::new().unwrap();
    let script =
        Scripted::answering([Some((NEW, Some(WRONG))), Some((NEW, Some(TEST_PASSPHRASE)))]);
    let dialog = ScriptedDialog(Arc::clone(&script));

    backups_ops::change_passphrase_typed(
        &world.session,
        world.session.current_id(),
        &world.machine,
        scratch.path(),
        &dialog,
    )
    .unwrap();

    assert_eq!(script.retries()[0].field, Field::Current);
    assert_eq!(script.retries()[0].message, "That isn't the current passphrase.");
    assert_eq!(script.asked()[0].shape, Shape::Choose { current: true, acknowledgement: false });
    world.close();
    lifecycle::open(
        &world.session,
        &world.machine,
        &world.path(),
        &Passphrase::from_typed(NEW),
        false,
    )
    .unwrap();
}

#[test]
fn a_change_to_the_same_passphrase_is_asked_for_again() {
    let world = World::new();
    lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
    let scratch = TempDir::new().unwrap();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, Some(TEST_PASSPHRASE))), None]);
    let dialog = ScriptedDialog(Arc::clone(&script));

    let err = backups_ops::change_passphrase_typed(
        &world.session,
        world.session.current_id(),
        &world.machine,
        scratch.path(),
        &dialog,
    )
    .unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELLED");
    assert_eq!(script.retries()[0].field, Field::Passphrase);
}

/// Makes a backup of the open "Mine" at its next close, reopens it, and
/// returns the backup's path.
fn backed_up(world: &World) -> String {
    lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
    world
        .session
        .write(world.session.current_id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Colt", "Python", "A1"), false, None)
                .map(|_| ())
        })
        .unwrap();
    world.close();
    world.clock.advance(jiff::SignedDuration::from_hours(1));
    lifecycle::open(&world.session, &world.machine, &world.path(), &passphrase(), false).unwrap();
    let id = world
        .session
        .inspect(world.session.current_id(), |open| Ok(open.database_id.clone()))
        .unwrap();
    let folder = world.dir.path().join("HoploDex backups");
    hoplodex_lib::services::backups::list(&folder, &id).unwrap()[0].path.clone()
}

/// 009 FR-019: the backup is checked in the dialog, and the passphrase that
/// opened it is kept under the check's id for the one restore that follows.
#[test]
fn a_checked_backup_keeps_its_passphrase_for_one_restore() {
    let world = World::new();
    let backup = backed_up(&world);
    let id = world.session.current_id();
    let script = Scripted::answering([Some((WRONG, None)), Some((TEST_PASSPHRASE, None))]);
    let dialog = ScriptedDialog(Arc::clone(&script));

    let checked = backups_ops::check_backup_typed(
        &world.session,
        &world.machine,
        &dialog,
        &backup,
        Target::Open(id),
    )
    .unwrap();

    assert_eq!(checked.upgrade_to, None);
    assert_eq!(script.asked()[0].title, "Restore from a backup");
    assert!(
        script.asked()[0].message.contains("the database had on November 4, 2026"),
        "{}",
        script.asked()[0].message
    );
    assert!(script.retries()[0].message.starts_with("That passphrase didn't open the backup"));
    backups_ops::restore_checked_backup(
        &world.session,
        &world.machine,
        checked.check_id,
        Target::Open(id),
        false,
        &Reach::Unconfined,
    )
    .unwrap();
    let again = backups_ops::restore_checked_backup(
        &world.session,
        &world.machine,
        checked.check_id,
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    assert_eq!(again.code, "OPERATION_STOPPED");
}

/// 003 FR-007: a screen lock wipes a passphrase kept for a restore's
/// confirmation, and the restore then changes nothing.
#[test]
fn a_screen_lock_drops_a_checked_backup() {
    let world = World::new();
    let backup = backed_up(&world);
    let id = world.session.current_id();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let dialog = ScriptedDialog(Arc::clone(&script));
    let checked = backups_ops::check_backup_typed(
        &world.session,
        &world.machine,
        &dialog,
        &backup,
        Target::Open(id),
    )
    .unwrap();

    lifecycle::screen_locked(&world.session, &world.machine);

    let err = backups_ops::restore_checked_backup(
        &world.session,
        &world.machine,
        checked.check_id,
        Target::Open(id),
        false,
        &Reach::Unconfined,
    )
    .unwrap_err();
    assert_eq!(err.code, "OPERATION_STOPPED");
}

/// 003 FR-007: a screen lock that comes while the backup is being checked
/// wins: the passphrase it was checked with isn't kept after the lock.
#[test]
fn a_screen_lock_while_a_backup_is_checked_keeps_nothing() {
    let world = World::new();
    let backup = backed_up(&world);
    let id = world.session.current_id();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
    *script.then.lock().unwrap() =
        Some(Box::new(move || lifecycle::screen_locked(&session, &machine)));
    let dialog = ScriptedDialog(Arc::clone(&script));

    let err = backups_ops::check_backup_typed(
        &world.session,
        &world.machine,
        &dialog,
        &backup,
        Target::Open(id),
    )
    .unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELLED");
}

/// 003 FR-007: a sleep noticed only on waking, and an immediate close (as at
/// a take-over), wipe a passphrase kept for a restore, as a lock does.
#[test]
fn a_wake_or_an_immediate_close_drops_a_checked_backup() {
    let events: [fn(&Session, &MachineSettings); 2] =
        [lifecycle::finish_on_wake, |session, machine| {
            lifecycle::close_immediate(session, machine, CloseReason::Sleep)
        }];
    for event in events {
        let world = World::new();
        let backup = backed_up(&world);
        let id = world.session.current_id();
        let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
        let dialog = ScriptedDialog(Arc::clone(&script));
        let checked = backups_ops::check_backup_typed(
            &world.session,
            &world.machine,
            &dialog,
            &backup,
            Target::Open(id),
        )
        .unwrap();

        event(&world.session, &world.machine);

        assert!(world.session.take_backup_check(checked.check_id).is_none());
    }
}

/// A dialog stays up until answered: run on a thread of its own, as the
/// commands run it, while the test takes it down.
fn open_in_background(world: &World, script: &Arc<Scripted>) -> std::thread::JoinHandle<String> {
    let (session, machine, path) =
        (world.session.clone(), Arc::clone(&world.machine), world.path_text());
    let dialog = ScriptedDialog(Arc::clone(script));
    std::thread::spawn(move || {
        ops::open_database_typed(&session, &machine, &dialog, &path, false, false).unwrap_err().code
    })
}

fn wait_until_up(world: &World) {
    let start = std::time::Instant::now();
    while world.session.prompts().count() == 0 {
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "the dialog never came up");
        std::thread::yield_now();
    }
}

/// 003 FR-007: a screen lock or a sleep empties and takes down a passphrase
/// dialog, whatever it was for, and the idle lock waits while one is up.
#[test]
fn a_screen_lock_or_a_sleep_takes_a_dialog_down() {
    let world = World::new();
    world.create_closed();
    for event in [lifecycle::screen_locked, lifecycle::will_sleep] {
        let script = Scripted::silent();
        let asking = open_in_background(&world, &script);
        wait_until_up(&world);
        assert!(world.session.idle().is_paused(IdlePauseReason::NativeDialog));

        event(&world.session, &world.machine);

        assert_eq!(asking.join().unwrap(), "PASSPHRASE_CANCELLED");
        assert_eq!(world.session.prompts().count(), 0);
        assert!(!world.session.idle().is_paused(IdlePauseReason::NativeDialog));
    }
}

/// A dialog for the open database (a change) goes when it closes, however it
/// closes: a lock, or an immediate close as at a sleep noticed only on
/// waking or a take-over, which don't go through a lock.
#[test]
fn closing_a_database_takes_down_the_dialogs_for_it() {
    for immediate in [false, true] {
        let world = World::new();
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        let id = world.session.current_id();
        let scratch = TempDir::new().unwrap();
        let script = Scripted::silent();
        let changing = {
            let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
            let dialog = ScriptedDialog(Arc::clone(&script));
            let scratch = scratch.path().to_owned();
            std::thread::spawn(move || {
                backups_ops::change_passphrase_typed(&session, id, &machine, &scratch, &dialog)
                    .unwrap_err()
                    .code
            })
        };
        wait_until_up(&world);

        if immediate {
            lifecycle::close_immediate(&world.session, &world.machine, CloseReason::Sleep);
        } else {
            world.close();
        }

        assert_eq!(changing.join().unwrap(), "PASSPHRASE_CANCELLED", "immediate: {immediate}");
    }
}

/// A dialog for a database that closed before it came up isn't shown.
#[test]
fn a_dialog_for_a_database_that_closed_isnt_shown() {
    let world = World::new();
    lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
    let id = world.session.current_id();
    world.close();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let request = Request {
        shape: Shape::Enter,
        title: "Remember this database's passphrase?".to_owned(),
        message: String::new(),
        primary: "Remember passphrase".to_owned(),
        busy: String::new(),
    };

    let asked = passphrase_dialog::ask(
        &world.session,
        &ScriptedDialog(Arc::clone(&script)),
        Some(id),
        &request,
        |_| Step::Done,
    );

    assert_eq!(asked, Asked::Cancelled);
    assert!(script.asked().is_empty());
}

/// A step that panics, as on a poisoned lock while a passphrase is tried,
/// still takes the dialog down, so it isn't left busy holding what was typed.
#[test]
fn a_panicking_step_still_closes_the_dialog() {
    let world = World::new();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let request = Request {
        shape: Shape::Enter,
        title: "Open \u{201C}Mine\u{201D}".to_owned(),
        message: String::new(),
        primary: "Open".to_owned(),
        busy: String::new(),
    };

    let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        passphrase_dialog::ask(
            &world.session,
            &ScriptedDialog(Arc::clone(&script)),
            None,
            &request,
            |_| panic!("the step failed"),
        )
    }));

    assert!(asked.is_err());
    assert!(script.closed.load(Ordering::SeqCst));
    assert_eq!(world.session.prompts().count(), 0);
}

/// 003 FR-017: asked to remember, the Open dialog says what that gives away
/// and its button says so, since the page's word isn't the user's.
#[test]
fn opening_to_remember_says_so_in_the_dialog() {
    let world = World::new();
    world.create_closed();
    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    let dialog = ScriptedDialog(Arc::clone(&script));

    let _ = ops::open_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &world.path_text(),
        true,
        false,
    );

    let asked = &script.asked()[0];
    assert_eq!(asked.primary, "Open and remember");
    assert!(asked.message.contains(ops::REMEMBER_FACTS), "{}", asked.message);
}

// --- Locations only Rust holds ------------------------------------------------

impl World {
    /// `folder`, as `choose_database_folder`'s chooser answers it with nothing
    /// open.
    fn picked_folder(&self, folder: &std::path::Path) -> String {
        self.session
            .hold_pick(SessionId::NONE, PickKind::DatabaseFolder, folder.to_owned())
            .unwrap()
    }

    fn create_chosen(
        &self,
        script: &Arc<Scripted>,
        token: Option<&str>,
        suggested: &std::path::Path,
    ) -> Result<(), hoplodex_lib::commands::CommandError> {
        let dialog = ScriptedDialog(Arc::clone(script));
        ops::create_database_chosen(
            &self.session,
            &self.machine,
            &dialog,
            token,
            suggested,
            "Fresh",
            &Reach::Unconfined,
        )
        .map(|_| ())
    }
}

#[test]
fn a_new_database_goes_only_in_a_folder_picked_in_the_chooser_rust_opened_once() {
    let world = World::new();
    let picked = world.dir.path().join("Picked");
    let suggested = world.dir.path().join("Suggested");
    let other_kind =
        world.session.hold_pick(SessionId::NONE, PickKind::ExportFolder, picked.clone()).unwrap();
    let script = Scripted::answering([Some((NEW, None)), Some((NEW, None))]);

    for token in [picked.to_string_lossy().into_owned(), "0123abcd".to_owned(), other_kind] {
        let refused = world.create_chosen(&script, Some(&token), &suggested).unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR");
    }
    assert!(script.asked().is_empty(), "refused before the passphrase is asked for");

    let token = world.picked_folder(&picked);
    world.create_chosen(&script, Some(&token), &suggested).unwrap();
    assert!(picked.join("Fresh.hoplodex").is_file());
    assert!(!suggested.exists());
    world.close();
    // Used up.
    assert_eq!(
        world.create_chosen(&script, Some(&token), &suggested).unwrap_err().code,
        "VALIDATION_ERROR"
    );
}

#[test]
fn without_a_picked_folder_a_new_database_goes_in_the_suggested_one() {
    let world = World::new();
    let suggested = world.dir.path().join("Suggested");
    let script = Scripted::answering([Some((NEW, None))]);

    world.create_chosen(&script, None, &suggested).unwrap();

    assert!(suggested.join("Fresh.hoplodex").is_file());
}

#[test]
fn a_create_that_fails_leaves_its_picked_folder_to_try_again() {
    let world = World::new();
    let picked = world.dir.path().join("Picked");
    let token = world.picked_folder(&picked);
    let script = Scripted::answering([None, Some((NEW, None))]);

    let cancelled = world.create_chosen(&script, Some(&token), &picked).unwrap_err();
    assert_eq!(cancelled.code, "PASSPHRASE_CANCELLED");
    world.create_chosen(&script, Some(&token), &picked).unwrap();

    assert!(picked.join("Fresh.hoplodex").is_file());
}

/// A path that starts with two slashes is a server's on Windows; on Linux and
/// macOS the same spelling names this computer's own file, so the rule can be
/// shown on a real database here.
#[cfg(unix)]
#[test]
fn a_server_path_opens_only_from_the_chooser_rust_opened_or_the_recent_list() {
    let world = World::new();
    world.create_closed();
    ops::remove_recent_database(&world.machine, &world.path_text());
    let spelled = format!("/{}", world.path_text());
    let open = |script: &Arc<Scripted>| {
        ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(script)),
            &spelled,
            false,
            false,
            false,
        )
        .map(|_| ())
    };
    let script = Scripted::answering([None, Some((TEST_PASSPHRASE, None))]);

    let refused = open(&script).unwrap_err();
    assert_eq!(refused.code, "VALIDATION_ERROR");
    assert!(script.asked().is_empty(), "refused before anything looks at it");

    world
        .session
        .hold_pick(SessionId::NONE, PickKind::DatabaseFile, spelled.clone().into())
        .unwrap();
    // A cancelled open leaves the pick to try again.
    assert_eq!(open(&script).unwrap_err().code, "PASSPHRASE_CANCELLED");
    open(&script).unwrap();
    assert!(world.session.is_open());
    world.close();

    // The recent list holds it now.
    let again = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    open(&again).unwrap();
    world.close();
    ops::known_location(&world.machine, &spelled).unwrap();
    assert_eq!(
        ops::known_location(&world.machine, r"\\server\share\Mine.hoplodex").unwrap_err().code,
        "VALIDATION_ERROR"
    );
}

/// Locate… takes a server or device path only as the chooser Rust opened
/// answered it, and uses that answer up; the entry then opens from the recent
/// list without another pick (code scanning alert #85). Spelled as on Linux
/// and macOS, as above.
#[cfg(unix)]
#[test]
fn a_server_path_is_located_only_from_the_chooser_rust_opened() {
    let world = World::new();
    world.create_closed();
    let found = world.dir.path().join("found").join("Mine.hoplodex");
    std::fs::create_dir_all(found.parent().unwrap()).unwrap();
    std::fs::rename(world.path(), &found).unwrap();
    let spelled = format!("/{}", found.to_string_lossy());
    let locate = || {
        ops::locate_database(
            &world.session,
            &world.machine,
            &world.path_text(),
            &spelled,
            &Reach::Unconfined,
        )
    };

    assert_eq!(locate().unwrap_err().code, "VALIDATION_ERROR");
    assert!(world.machine.recent_entry(&world.path()).is_some(), "the entry is where it was");

    world
        .session
        .hold_pick(SessionId::NONE, PickKind::DatabaseFile, spelled.clone().into())
        .unwrap();
    let located = locate().unwrap();
    assert_eq!(located.path, spelled);
    assert!(located.available);
    assert!(
        world
            .session
            .take_pick_at(SessionId::NONE, PickKind::DatabaseFile, std::path::Path::new(&spelled))
            .is_err(),
        "the pick is used up"
    );

    let script = Scripted::answering([Some((TEST_PASSPHRASE, None))]);
    ops::open_database_requested(
        &world.session,
        &world.machine,
        &ScriptedDialog(Arc::clone(&script)),
        &spelled,
        false,
        false,
        false,
    )
    .unwrap();
    assert!(world.session.is_open());
    world.close();
}
