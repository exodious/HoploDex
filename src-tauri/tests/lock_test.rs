//! Locking (003 FR-033–FR-038, SC-010; 003 research.md §14, §15): "lock now", the
//! idle lock on a manual clock, the lock at sleep with the operations it
//! stops, a sleep during a close, finishing on waking, the lock at screen
//! lock and the OS shutdown. Real SQLCipher files in temp directories; the
//! OS's notices are the lifecycle calls `main.rs` makes for them, some from
//! another thread while an operation runs, as they arrive in the app.

use crate::linked_copies_apply_lock_test::on_write;
#[cfg(feature = "mock-keyring")]
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::{preview_support, support};

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::import_export::ops::IMPORT_BATCH_ROWS;
use hoplodex_lib::commands::import_export::{ImportFile, ImportSessionStore, ops as import_export};
use hoplodex_lib::commands::preview::ops as preview;
use hoplodex_lib::db;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::{
    BackupInfo, BackupLocationInput, BackupOutcome, BackupSettingsInput, BackupSettingsSaved,
    CloseReason, Draft, DraftKind, DraftMode, ExistingBackupsChoice, IdlePauseReason, LockSettings,
    LockSettingsInput, OperationKind, ReviewSettingsInput,
};
use hoplodex_lib::platform::WakeWatchdog;
use hoplodex_lib::services::backups;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, lifecycle};
use preview_support::{SurfaceLog, TestPreview, wait_until_gone};
use serde_json::{Value, json};
use support::{
    ManualClock, TEST_PASSPHRASE, TestEvents, document_fixture, passphrase, peek, test_session_at,
};
use tempfile::TempDir;

/// 14:30:05 on 25 September 2026 in a UTC+2 time zone.
const START: &str = "2026-09-25T14:30:05+02:00";

const NEW_PASSPHRASE: &str = "a different and longer passphrase";

/// A throwaway world on a manual clock, shared with the threads that bring
/// the OS's notices.
pub(crate) struct World {
    pub(crate) dir: TempDir,
    pub(crate) config: TempDir,
    pub(crate) machine: Arc<MachineSettings>,
    pub(crate) session: Arc<Session>,
    pub(crate) events: Arc<TestEvents>,
    pub(crate) clock: Arc<ManualClock>,
}

impl World {
    pub(crate) fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(
                session.with_web_view_folders(vec![config.path().join("main-webview")]),
            ),
            config,
            events,
            clock,
        }
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    pub(crate) fn path_text(&self) -> String {
        self.path().to_string_lossy().into_owned()
    }

    pub(crate) fn backup_folder(&self) -> PathBuf {
        self.dir.path().join("HoploDex backups")
    }

    /// Creates "Mine" and leaves it open.
    pub(crate) fn create(&self) {
        lifecycle::create(&self.session, &self.machine, &self.path(), &passphrase()).unwrap();
    }

    pub(crate) fn open_with(&self, typed: &str) -> Result<(), CommandError> {
        let typed = Passphrase::from_input(typed.to_owned());
        lifecycle::open(&self.session, &self.machine, &self.path(), &typed, false)
    }

    pub(crate) fn open(&self) {
        self.open_with(TEST_PASSPHRASE).unwrap();
    }

    /// A change to the collection: a new firearm.
    pub(crate) fn change(&self) -> i64 {
        let serial = db::random_hex(4).unwrap();
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Glock", "19", &serial),
                    false,
                    None,
                )
                .map(|created| created.id)
            })
            .unwrap()
    }

    /// Makes the file about `bytes` bigger, so a copy takes several chunks.
    pub(crate) fn grow(&self, bytes: usize) {
        let filler = db::random_hex(bytes / 2).unwrap();
        self.session
            .write(self.session.current_id(), |conn| {
                conn.execute_batch(db::upgrade::testing::FILLER).unwrap();
                conn.execute("INSERT INTO filler (content) VALUES (?1)", [filler]).unwrap();
                Ok(())
            })
            .unwrap();
    }

    pub(crate) fn firearm_count(&self) -> i64 {
        self.session
            .read(self.session.current_id(), |conn| {
                conn.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0))
                    .map_err(CommandError::from_db)
            })
            .unwrap()
    }

    pub(crate) fn database_id(&self) -> String {
        self.session
            .inspect(self.session.current_id(), |open| Ok(open.database_id.clone()))
            .unwrap()
    }

    /// A decrypted document copy, as `open_document` leaves one.
    pub(crate) fn opened_document(&self) -> PathBuf {
        let folder = self.config.path().join("opened-documents");
        fs::create_dir_all(&folder).unwrap();
        let copy = folder.join("receipt.pdf");
        fs::write(&copy, b"%PDF-1.4 decrypted").unwrap();
        copy
    }

    /// A minidump WebView2's Crashpad wrote into the main web view's data
    /// folder, which can hold some of a crashed process's memory (#166).
    pub(crate) fn web_view_crash_report(&self) -> PathBuf {
        let reports = self.config.path().join("main-webview/EBWebView/Crashpad/reports");
        fs::create_dir_all(&reports).unwrap();
        let report = reports.join("report.dmp");
        fs::write(&report, b"a crashed web process's memory").unwrap();
        report
    }

    pub(crate) fn set_lock(&self, idle_minutes: i64, on_screen_lock: bool) {
        databases::update_lock_settings(
            &self.session,
            self.session.current_id(),
            &self.machine,
            &LockSettingsInput { idle_minutes, on_screen_lock },
        )
        .unwrap();
    }

    /// The closed file's pending changes, backup record and open marker.
    pub(crate) fn closed_file(&self) -> (i64, bool, bool) {
        peek(&self.path())
            .query_row(
                "SELECT (SELECT count(*) FROM pending_changes), changes_waiting,
                        open_machine_id IS NOT NULL
                 FROM app_state",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    pub(crate) fn closed_reasons(&self) -> Vec<Value> {
        self.events.payloads("session:closed").into_iter().map(|p| p["reason"].clone()).collect()
    }

    /// The `sessionId` of each `event` payload recorded, in order (008
    /// FR-004: the session that is ending).
    pub(crate) fn session_ids_of(&self, event: &str) -> Vec<Value> {
        self.events.payloads(event).into_iter().map(|p| p["sessionId"].clone()).collect()
    }

    pub(crate) fn notices(&self) -> Vec<Value> {
        self.events.payloads("notice")
    }

    pub(crate) fn minutes(&self, minutes: i64) {
        self.clock.advance(jiff::SignedDuration::from_mins(minutes));
    }

    pub(crate) fn seconds(&self, seconds: i64) {
        self.clock.advance(jiff::SignedDuration::from_secs(seconds));
    }

    pub(crate) fn tick(&self) -> bool {
        lifecycle::idle_tick(&self.session, &self.machine)
    }

    pub(crate) fn note_activity(&self) {
        databases::note_activity(&self.session);
    }

    /// The OS says the computer is going to sleep, from its own thread, as
    /// it does while an operation runs here. Returns once the lock's first
    /// step has asked the operation to stop.
    pub(crate) fn sleep_from_another_thread(&self) -> JoinHandle<()> {
        let (session, machine) = (Arc::clone(&self.session), Arc::clone(&self.machine));
        let open = self.session.current_id();
        let sleeper = thread::spawn(move || lifecycle::will_sleep(&session, &machine));
        let deadline = Instant::now() + Duration::from_secs(10);
        // The close shows as immediate only until it ends, which it can do
        // between two looks from a thread that isn't the operation's; the
        // session it closed stays gone.
        while !self.session.closing_immediately() && self.session.current_id() == open {
            assert!(Instant::now() < deadline, "the sleep never began");
            thread::sleep(Duration::from_millis(1));
        }
        sleeper
    }

    /// Makes the sleep arrive at the first `event` that `when` picks, from
    /// the thread running the operation.
    pub(crate) fn sleep_at(
        self: &Arc<Self>,
        event: &'static str,
        when: impl Fn(&Value) -> bool + Send + Sync + 'static,
    ) -> Arc<Mutex<Option<JoinHandle<()>>>> {
        let sleeper = Arc::new(Mutex::new(None));
        let (world, slot, fired) = (Arc::clone(self), Arc::clone(&sleeper), AtomicBool::new(false));
        self.events.on_event(move |name, payload| {
            if name == event && when(payload) && !fired.swap(true, Ordering::SeqCst) {
                *slot.lock().unwrap() = Some(world.sleep_from_another_thread());
            }
        });
        sleeper
    }
}

/// Joins the thread that sleeps or locks, then the thread a lock or sleep
/// leaves to close the restore sources once an operation lets go of the
/// session: a test process that exits with one running can crash in the
/// SQLCipher teardown (031 FR-029).
pub(crate) fn join(world: &World, sleeper: &Mutex<Option<JoinHandle<()>>>) {
    sleeper.lock().unwrap().take().expect("the sleep came").join().unwrap();
    assert!(world.session.wait_restore_drops(Duration::from_secs(10)));
}

fn edit_draft(id: i64) -> Draft {
    Draft {
        form_version: 1,
        kind: DraftKind::Firearm,
        mode: DraftMode::Edit,
        target_id: Some(id),
        label: "Glock 19 (edit)".into(),
        values: json!({ "notes": "half typed" }),
    }
}

fn stopped_notice(world: &World, operation: &str, extra: Value) -> Value {
    let mut notice = json!({
        "kind": "operationStopped",
        "databasePath": world.path_text(),
        "operation": operation,
    });
    notice.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    notice
}

// --- Lock now (003 FR-033, FR-035) -------------------------------------------

#[test]
fn a_lock_deletes_the_crash_reports_webview2_left() {
    let world = World::new();
    world.create();
    let report = world.web_view_crash_report();

    databases::lock_database(&world.session, world.session.current_id(), &world.machine, None)
        .unwrap();

    assert!(!report.exists(), "WebView2's crash reports go with the decrypted copies (#166)");
}

#[test]
fn lock_now_keeps_the_draft_then_closes_like_a_normal_close() {
    let world = World::new();
    world.create();
    let id = world.change();
    let copy = world.opened_document();
    let ending = json!(world.session.current_id().get());
    assert_ne!(ending, json!(0));

    let outcome = databases::lock_database(
        &world.session,
        world.session.current_id(),
        &world.machine,
        Some(edit_draft(id)),
    )
    .unwrap();

    assert_eq!(outcome.backup, BackupOutcome::Made, "a due backup is made");
    assert!(!world.session.is_open());
    assert!(!copy.exists(), "decrypted document copies are deleted");
    let (pending, changes_waiting, marked) = world.closed_file();
    assert_eq!(pending, 1);
    assert!(!changes_waiting);
    assert!(!marked, "the open marker is cleared");
    assert_eq!(world.closed_reasons(), vec![json!("lockedByUser")]);
    assert_eq!(world.session_ids_of("session:closing"), vec![ending.clone()]);
    assert_eq!(world.session_ids_of("session:closed"), vec![ending]);
    assert!(world.notices().contains(&json!({
        "kind": "closed",
        "reason": "lockedByUser",
        "databasePath": world.path_text(),
    })));
    let chooser =
        databases::chooser_state(&world.session, &world.machine, None, None, &Reach::Unconfined);
    assert_eq!(chooser.selected_path, Some(world.path_text()), "the locked database is selected");
    world.open();
    assert_eq!(world.firearm_count_after_discard(), 1);
}

impl World {
    pub(crate) fn firearm_count_after_discard(&self) -> i64 {
        databases::resolve_pending_changes(
            &self.session,
            self.session.current_id(),
            hoplodex_lib::models::database::PendingAction::Discard,
        )
        .unwrap();
        self.firearm_count()
    }
}

#[test]
fn lock_now_with_nothing_open_is_refused() {
    let world = World::new();

    let refused =
        databases::lock_database(&world.session, world.session.current_id(), &world.machine, None)
            .unwrap_err();

    assert_eq!(refused.code, "DATABASE_CLOSED");
}

// --- The idle lock (003 FR-034, FR-035, SC-010) ------------------------------

#[test]
fn the_idle_lock_locks_between_ten_and_eleven_minutes_after_the_last_input() {
    let world = World::new();
    world.create();
    world.note_activity();

    world.minutes(9);
    world.seconds(59);
    assert!(!world.tick());
    assert!(world.session.is_open());

    world.seconds(1);
    assert!(world.tick());
    assert!(!world.session.is_open());
    assert_eq!(world.closed_reasons(), vec![json!("idle")]);
    assert!(world.notices().contains(&json!({
        "kind": "closed",
        "reason": "idle",
        "databasePath": world.path_text(),
        "idleMinutes": 10,
    })));
}

#[test]
fn input_starts_the_idle_time_again() {
    let world = World::new();
    world.create();

    world.minutes(9);
    world.note_activity();
    world.minutes(9);
    assert!(!world.tick(), "only nine minutes since the last input");
    world.minutes(1);
    assert!(world.tick());
}

#[test]
fn a_running_operation_pauses_the_idle_clock_and_it_starts_again_after() {
    let world = World::new();
    world.create();

    {
        let _deleting =
            world.session.operations().begin(OperationKind::DeleteBackups, None).unwrap();
        world.minutes(30);
        assert!(!world.tick());
    }
    assert!(!world.tick(), "the idle time starts again once it has finished");
    world.minutes(9);
    assert!(!world.tick());
    world.minutes(1);
    assert!(world.tick());
}

#[test]
fn a_native_dialog_pauses_the_idle_clock_and_it_starts_again_after() {
    let world = World::new();
    world.create();

    databases::set_idle_paused(&world.session, IdlePauseReason::NativeDialog, true);
    world.minutes(30);
    assert!(!world.tick());
    databases::set_idle_paused(&world.session, IdlePauseReason::NativeDialog, false);
    world.minutes(9);
    assert!(!world.tick());
    world.minutes(1);
    assert!(world.tick());
}

#[test]
fn a_jump_in_wall_time_longer_than_the_duration_locks_at_the_next_tick() {
    let world = World::new();
    world.create();

    // Asleep for half an hour, with no notice of it.
    world.minutes(30);

    assert!(world.tick());
    assert!(!world.session.is_open());
}

#[test]
fn saving_the_lock_settings_starts_the_idle_time_again() {
    let world = World::new();
    world.create();

    world.minutes(9);
    world.set_lock(10, false);
    world.minutes(9);
    assert!(!world.tick());
    world.set_lock(1, false);
    world.minutes(1);
    assert!(world.tick(), "the new duration applies at once");
}

// 043 US2-6: a choice reported as not saved is not in force either.
#[test]
fn a_lock_choice_that_fails_is_not_applied_043_us2_6() {
    let world = World::new();
    world.create();
    let id = world.session.current_id();
    // The reply can no longer be read from the database.
    world
        .session
        .write(id, |conn| {
            conn.execute("DELETE FROM collection_settings", [])
                .map(|_| ())
                .map_err(CommandError::from_db)
        })
        .unwrap();

    let input = LockSettingsInput { idle_minutes: 1, on_screen_lock: false };
    databases::update_lock_settings(&world.session, id, &world.machine, &input).unwrap_err();

    assert_eq!(world.machine.lock_settings(), LockSettings::default());
    world.minutes(1);
    assert!(!world.tick());
}

#[test]
fn the_idle_lock_keeps_its_settings_on_this_computer() {
    let world = World::new();
    world.create();
    world.set_lock(2, true);
    lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    )
    .unwrap();

    world.open();

    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!((status.settings.lock.idle_minutes, status.settings.lock.on_screen_lock), (2, true));
    world.minutes(2);
    assert!(world.tick());
}

// --- The review periods (023 FR-013) -----------------------------------------

#[test]
fn the_review_periods_start_at_a_year_and_are_kept_in_the_database_023_us4_1_us4_4() {
    let world = World::new();
    world.create();
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!(
        (status.settings.review.value_months, status.settings.review.verification_months),
        (12, 12)
    );
    let saved = databases::update_review_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &ReviewSettingsInput { value_months: 24, verification_months: 6 },
    )
    .unwrap();
    assert_eq!((saved.review.value_months, saved.review.verification_months), (24, 6));
    let waiting: bool = world
        .session
        .inspect(world.session.current_id(), |open| {
            open.conn
                .query_row("SELECT changes_waiting FROM app_state", [], |r| r.get(0))
                .map_err(CommandError::from_db)
        })
        .unwrap();
    assert!(waiting, "a change to the collection (023 FR-013, 003 FR-025)");
    lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    )
    .unwrap();
    world.open();
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!(
        (status.settings.review.value_months, status.settings.review.verification_months),
        (24, 6)
    );
}

#[test]
fn a_review_period_is_one_of_six_023_fr_013() {
    let world = World::new();
    world.create();
    for (value_months, verification_months) in [(0, 12), (12, 7), (120, 12)] {
        let refused = databases::update_review_settings(
            &world.session,
            world.session.current_id(),
            &world.machine,
            &ReviewSettingsInput { value_months, verification_months },
        )
        .unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR", "{value_months}, {verification_months}");
    }
    for months in [3, 6, 12, 24, 36, 60] {
        databases::update_review_settings(
            &world.session,
            world.session.current_id(),
            &world.machine,
            &ReviewSettingsInput { value_months: months, verification_months: months },
        )
        .unwrap();
    }
}

// --- Sleep (003 FR-037) ------------------------------------------------------

#[test]
fn a_sleep_announces_the_close_before_the_connection_closes() {
    let world = World::new();
    world.create();
    let open_when_announced = Arc::new(Mutex::new(Vec::new()));
    let (seen, session) = (Arc::clone(&open_when_announced), Arc::clone(&world.session));
    world.events.on_event(move |event, _| {
        if event == "session:closed" {
            seen.lock().unwrap().push(session.is_open());
        }
    });

    lifecycle::will_sleep(&world.session, &world.machine);

    assert_eq!(*open_when_announced.lock().unwrap(), vec![true]);
    assert!(!world.session.is_open());
}

#[test]
fn a_sleep_makes_no_backup_and_leaves_the_changes_waiting() {
    let world = World::new();
    world.create();
    let id = world.change();
    databases::stage_pending_changes(
        &world.session,
        world.session.current_id(),
        Some(edit_draft(id)),
    )
    .unwrap();
    let copy = world.opened_document();
    let ending = json!(world.session.current_id().get());

    lifecycle::will_sleep(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(world.session_ids_of("session:closed"), vec![ending]);
    assert!(world.events.payloads("backup:progress").is_empty());
    assert!(!world.backup_folder().exists(), "no backup is started");
    assert!(!copy.exists());
    assert_eq!(
        world.closed_file(),
        (1, true, false),
        "draft kept, changes waiting, marker cleared"
    );
    assert_eq!(world.closed_reasons(), vec![json!("sleep")]);
    assert!(world.notices().contains(&json!({
        "kind": "closed",
        "reason": "sleep",
        "databasePath": world.path_text(),
    })));
}

#[test]
fn a_sleep_stops_an_import_after_the_row_in_progress() {
    let world = World::new();
    world.create();
    let file = world.dir.path().join("import.csv");
    let rows: Vec<String> =
        (1..=5).map(|n| support::csv_firearm("Colt", "Python", &format!("P{n}"), &[])).collect();
    fs::write(&file, support::csv_file(&rows)).unwrap();
    let store = ImportSessionStore::new();

    let operation = world.session.operations().begin(OperationKind::Import, None).unwrap();
    let mut sleeper = None;
    let imported = world.session.write(world.session.current_id(), |conn| {
        import_export::import_collection_stoppable(
            conn,
            support::read_import(&file, SpreadsheetFormat::Csv),
            &store,
            &mut |processed, _| {
                if processed == 2 && sleeper.is_none() {
                    sleeper = Some(world.sleep_from_another_thread());
                }
            },
            &|| operation.is_canceled(),
            &|count| operation.record_done(count),
        )
    });
    drop(operation);
    sleeper.unwrap().join().unwrap();

    let stopped = imported.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(stopped.details.as_deref().unwrap()["importedCount"], json!(2));
    assert!(!world.session.is_open());
    assert!(world.notices().contains(&stopped_notice(
        &world,
        "import",
        json!({ "importedCount": 2 })
    )));
    world.open();
    assert_eq!(world.firearm_count(), 2, "the rows imported before the stop are kept");
}

/// A firearm file of `rows` rows, written in the world's folder.
fn import_file_of(world: &World, rows: usize) -> PathBuf {
    let file = world.dir.path().join("import.csv");
    let rows: Vec<String> =
        (1..=rows).map(|n| support::csv_firearm("Colt", "Python", &format!("P{n}"), &[])).collect();
    fs::write(&file, support::csv_file(&rows)).unwrap();
    file
}

#[test]
fn a_sleep_part_way_through_an_import_s_batch_keeps_and_counts_its_rows() {
    // Issue #96: rows are committed in batches; the one in progress is
    // committed before the database closes.
    const STOP_AFTER: usize = IMPORT_BATCH_ROWS + IMPORT_BATCH_ROWS / 2;
    let world = World::new();
    world.create();
    let file = import_file_of(&world, 2 * IMPORT_BATCH_ROWS);
    let operation = world.session.operations().begin(OperationKind::Import, None).unwrap();
    let mut sleeper = None;

    let imported = import_export::import_in_session(
        &world.session,
        world.session.current_id(),
        support::read_import(&file, SpreadsheetFormat::Csv),
        &mut |processed, _| {
            if processed == STOP_AFTER {
                sleeper = Some(world.sleep_from_another_thread());
            }
        },
        &|| operation.is_canceled(),
        &|count| operation.record_done(count),
    );
    drop(operation);
    sleeper.unwrap().join().unwrap();

    let stopped = imported.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(stopped.details.as_deref().unwrap()["importedCount"], json!(STOP_AFTER));
    assert!(!world.session.is_open());
    assert!(world.notices().contains(&stopped_notice(
        &world,
        "import",
        json!({ "importedCount": STOP_AFTER })
    )));
    world.open();
    assert_eq!(world.firearm_count(), STOP_AFTER as i64);
}

#[test]
fn a_lock_during_an_import_waits_for_it_and_keeps_every_row() {
    const ROWS: usize = 2 * IMPORT_BATCH_ROWS + 10;
    let world = World::new();
    world.create();
    let file = import_file_of(&world, ROWS);
    let operation = world.session.operations().begin(OperationKind::Import, None).unwrap();
    let id = world.session.current_id();
    let mut locker = None;

    let imported = import_export::import_in_session(
        &world.session,
        id,
        support::read_import(&file, SpreadsheetFormat::Csv),
        &mut |processed, _| {
            if processed == IMPORT_BATCH_ROWS + 1 {
                let (session, machine) = (Arc::clone(&world.session), Arc::clone(&world.machine));
                locker = Some(thread::spawn(move || {
                    lifecycle::lock(&session, id, &machine, CloseReason::LockedByUser, None)
                }));
            }
        },
        &|| operation.is_canceled(),
        &|count| operation.record_done(count),
    );
    drop(operation);
    locker.unwrap().join().unwrap().unwrap();

    assert_eq!(imported.unwrap().imported_count, ROWS, "a lock stops no import");
    assert!(!world.session.is_open());
    world.open();
    assert_eq!(world.firearm_count(), ROWS as i64);
}

#[test]
fn a_sleep_while_matching_rows_are_resolved_names_the_undecided_ones_in_its_notice() {
    // Issue #249: only a sleep or shutdown stops a resolution (a lock waits
    // for it), and the chooser's notice is where the user sees what it left.
    let world = Arc::new(World::new());
    world.create();
    const ROWS: usize = 1000;
    let file = world.dir.path().join("import.csv");
    let rows: Vec<String> =
        (1..=ROWS).map(|n| support::csv_firearm("Colt", "Python", &format!("P{n}"), &[])).collect();
    fs::write(&file, support::csv_file(&rows)).unwrap();
    let id = world.session.current_id();
    let import = |open: &hoplodex_lib::session::OpenDatabase| {
        import_export::import_collection(
            &open.conn,
            support::read_import(&file, SpreadsheetFormat::Csv),
            &open.imports,
            &mut |_, _| {},
        )
    };
    world.session.write_open(id, import).unwrap();
    let again = world.session.write_open(id, import).unwrap();
    assert_eq!(again.conflicts.len(), ROWS);

    // The sleep lands while the second row is being saved.
    let sleeper: Arc<Mutex<Option<JoinHandle<()>>>> = Arc::default();
    let hook = {
        // Weak: the hook lives as long as the process.
        let (world, sleeper) = (Arc::downgrade(&world), Arc::clone(&sleeper));
        let mut saved = 0;
        move |_, table: &str| {
            if table == "firearms" {
                saved += 1;
                if saved == 2 {
                    let world = world.upgrade().unwrap();
                    *sleeper.lock().unwrap() = Some(world.sleep_from_another_thread());
                }
            }
        }
    };
    world
        .session
        .write_open(id, |open| {
            on_write(&open.conn, hook);
            Ok(())
        })
        .unwrap();
    let stopped = import_export::resolve_in_session(
        &world.session,
        id,
        &again.session_id,
        &[],
        Some("overwrite"),
    )
    .unwrap_err();
    join(&world, &sleeper);

    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    let details = stopped.details.as_deref().unwrap();
    let (saved, undecided) =
        (details["importedCount"].as_u64().unwrap(), details["undecidedCount"].as_u64().unwrap());
    assert!(undecided > 0, "stopped before the last conflict");
    assert_eq!(saved + undecided, ROWS as u64);
    assert!(world.notices().contains(&stopped_notice(
        &world,
        "import",
        json!({ "importedCount": saved, "undecidedCount": undecided })
    )));
}

/// An import reading a large valid file when `go` closes the collection from
/// this thread (008 T051, research.md §11): the close goes ahead without
/// waiting for the reading, and the reading ends within a second with
/// `DATABASE_CLOSED`, never `OPERATION_STOPPED` (which only `cancel_import`
/// gives), with nothing imported and the helper gone.
fn a_close_during_the_reading_of(way: &str, go: impl Fn(&World) + Sync) {
    // One at a time: "the helper is gone" looks at every import helper this
    // process has started.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _serial = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // A collection of its own each try, so a slow try can be measured again.
    support::assert_budget(&format!("{way}: the reading ended"), Duration::from_secs(1), || {
        let world = World::new();
        world.create();
        // The lock at screen lock on, so a screen lock applies.
        world.set_lock(10, true);
        let file = world.dir.path().join("large.csv");
        support::hostile_spreadsheets::large_valid_csv(&file, 25_000);
        let files = [ImportFile { file_path: file, format: SpreadsheetFormat::Csv }];
        let session_id = world.session.current_id();
        // The reading holds at 5% until the close has happened.
        let (held, reading) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();

        let (outcome, went_ahead_in, ended_in) = thread::scope(|scope| {
            // Owned here, so a failed assertion releases the reading.
            let release = release;
            let reader = scope.spawn(|| {
                let (held, released) = (held, released);
                let mut holding = true;
                let operation =
                    world.session.operations().begin(OperationKind::Import, None).unwrap();
                operation.set_user_stoppable(true);
                let started = Instant::now();
                let outcome = import_export::read_import_files(
                    Path::new(env!("CARGO_BIN_EXE_hoplodex")),
                    &files,
                    &operation,
                    &|| world.session.current_id() == session_id,
                    &mut |_, done, total| {
                        if holding && done * 100 >= total * 5 {
                            holding = false;
                            held.send(()).unwrap();
                            released.recv_timeout(Duration::from_secs(60)).ok();
                        }
                    },
                    &Reach::Unconfined,
                );
                let ended = Instant::now();
                drop(operation);
                (outcome, started, ended)
            });
            reading.recv_timeout(Duration::from_secs(60)).expect("the reading never got going");
            let closing = Instant::now();
            // On a thread of its own: a sleep waits a while for the stopped
            // reading to end, and this one is held.
            let (go, theirs) = (&go, &world);
            let going = scope.spawn(move || {
                go(theirs);
                closing.elapsed()
            });
            while world.session.is_open() {
                assert!(
                    closing.elapsed() < Duration::from_secs(30),
                    "{way}: the close waited for the reading"
                );
                thread::sleep(Duration::from_millis(1));
            }
            drop(release);
            let went_ahead_in = going.join().unwrap();
            let (outcome, _, ended) = reader.join().unwrap();
            (outcome, went_ahead_in, ended.duration_since(closing))
        });

        let error = outcome.expect_err("the reading was ended");
        assert_eq!(error.code, "DATABASE_CLOSED", "{way}: {error:?}");
        println!("{way}: the close took {went_ahead_in:?}, the reading ended after {ended_in:?}");
        assert!(
            preview_support::wait_for(Duration::from_secs(3), || {
                preview_support::helper_children_of("--import-helper").is_empty()
            }),
            "{way}: the import helper is gone"
        );
        world.open();
        assert_eq!(world.firearm_count(), 0, "{way}: nothing was imported");
        ended_in
    });
}

#[test]
fn a_screen_lock_during_the_reading_goes_ahead_and_the_import_ends_closed() {
    a_close_during_the_reading_of("screen lock", |w| {
        lifecycle::screen_locked(&w.session, &w.machine)
    });
}

#[test]
fn a_sleep_during_the_reading_goes_ahead_and_the_import_ends_closed() {
    a_close_during_the_reading_of("sleep", |w| lifecycle::will_sleep(&w.session, &w.machine));
}

#[test]
fn a_quit_during_the_reading_goes_ahead_and_the_import_ends_closed() {
    a_close_during_the_reading_of("quit", |w| {
        lifecycle::close_normal(&w.session, w.session.current_id(), &w.machine, CloseReason::Quit)
            .unwrap();
    });
}

#[test]
fn cancel_import_stops_only_an_import_that_is_reading() {
    let world = World::new();
    world.create();
    let operations = world.session.operations();

    // Nothing running: nothing happens.
    import_export::cancel_import(operations);

    // An import saving its rows is not stopped by it (only a sleep stops that).
    let saving = operations.begin(OperationKind::Import, None).unwrap();
    import_export::cancel_import(operations);
    assert!(!saving.is_canceled() && !saving.is_stopped_by_user());
    drop(saving);

    // Another kind of operation is never stopped by it.
    let export = operations.begin(OperationKind::Export, None).unwrap();
    export.set_user_stoppable(true);
    import_export::cancel_import(operations);
    assert!(!export.is_canceled());
    drop(export);

    // An import reading its files is, and the stop is the user's.
    let reading = operations.begin(OperationKind::Import, None).unwrap();
    reading.set_user_stoppable(true);
    import_export::cancel_import(operations);
    assert!(reading.is_canceled() && reading.is_stopped_by_user());
    drop(reading);

    // A sleep's stop is not the user's.
    let sleeping = operations.begin(OperationKind::Import, None).unwrap();
    operations.stop_running();
    assert!(sleeping.is_canceled() && !sleeping.is_stopped_by_user());
}

#[test]
fn a_sleep_abandons_an_export_and_removes_what_it_wrote() {
    let world = World::new();
    world.create();
    let ids = [world.change(), world.change(), world.change()];
    let destination = TempDir::new().unwrap();

    let operation = world.session.operations().begin(OperationKind::Export, None).unwrap();
    let mut sleeper = None;
    let exported = world.session.read(world.session.current_id(), |conn| {
        import_export::export_collection_stoppable(
            conn,
            destination.path(),
            "export",
            SpreadsheetFormat::Csv,
            &support::firearm_records(&ids),
            &mut |processed, _| {
                if processed == 1 && sleeper.is_none() {
                    sleeper = Some(world.sleep_from_another_thread());
                }
            },
            &|| operation.is_canceled(),
            &Reach::Unconfined,
        )
    });
    drop(operation);
    sleeper.unwrap().join().unwrap();

    assert_eq!(exported.unwrap_err().code, "OPERATION_STOPPED");
    assert_eq!(fs::read_dir(destination.path()).unwrap().count(), 0, "no partial export is left");
    assert!(world.notices().contains(&stopped_notice(&world, "export", json!({}))));
}

#[test]
fn a_sleep_interrupts_a_passphrase_change_and_the_old_passphrase_still_opens() {
    let world = Arc::new(World::new());
    world.create();
    world.grow(3 << 20);
    let count = world.firearm_count();
    let sleeper = world.sleep_at("passphrase_change:progress", |payload| {
        payload["phase"] == "copying" && payload["processed"].as_u64().unwrap() > 0
    });

    let changed = backups_ops::change_passphrase(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &world.config.path().join("probes"),
        &passphrase(),
        &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
    );
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    assert_eq!(changed.unwrap_err().code, "OPERATION_STOPPED");
    assert!(!world.session.is_open());
    assert!(world.notices().contains(&stopped_notice(&world, "passphraseChange", json!({}))));
    let leftovers: Vec<_> = fs::read_dir(world.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "Mine.hoplodex")
        .collect();
    assert!(leftovers.is_empty(), "no partial copy is left: {leftovers:?}");
    assert_eq!(world.open_with(NEW_PASSPHRASE).unwrap_err().code, "PASSPHRASE_INCORRECT");
    world.open();
    assert_eq!(world.firearm_count(), count);
}

#[test]
fn a_sleep_abandons_a_restore_and_leaves_the_database_as_it_was() {
    let world = Arc::new(World::new());
    world.create();
    world.change();
    lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    )
    .unwrap();
    world.open();
    world.change();
    let count = world.firearm_count();
    let backup = backups::list(&world.backup_folder(), &world.database_id()).unwrap().remove(0);
    let sleeper = world.sleep_at("restore:progress", |_| true);

    let restored = backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup.path,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    );
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    assert_eq!(restored.unwrap_err().code, "OPERATION_STOPPED");
    assert!(!world.session.is_open());
    assert!(world.notices().contains(&stopped_notice(&world, "restore", json!({}))));
    world.open();
    assert_eq!(world.firearm_count(), count, "the database is as it was");
}

#[test]
fn a_sleep_stops_deleting_the_backups_between_files() {
    let world = Arc::new(World::new());
    world.create();
    for _ in 0..3 {
        world.change();
        lifecycle::close_normal(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        )
        .unwrap();
        world.open();
        world.clock.advance(jiff::SignedDuration::from_hours(24));
    }
    let id = world.database_id();
    assert_eq!(backups::list(&world.backup_folder(), &id).unwrap().len(), 3);
    let sleeper = world.sleep_at("backups_delete:progress", |payload| payload["processed"] == 1);

    let deleted = backups_ops::delete_all_backups(
        &world.session,
        world.session.current_id(),
        &world.machine,
        true,
    );
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    let stopped = deleted.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(stopped.details.as_deref().unwrap()["deletedCount"], json!(1));
    let left = backups::list(&world.backup_folder(), &id).unwrap();
    assert_eq!(left.len(), 2, "the rest are still there");
    for backup in &left {
        let firearms: i64 = peek(Path::new(&backup.path))
            .query_row("SELECT count(*) FROM firearms", [], |row| row.get(0))
            .unwrap();
        assert!(firearms > 0, "{} is whole", backup.file_name);
    }
    assert!(world.notices().contains(&stopped_notice(
        &world,
        "deleteBackups",
        json!({ "deletedCount": 1 })
    )));
}

/// "Mine" with three backups in its default folder, each made on its own
/// day, left open; each several chunks long when `large`. Oldest first.
fn with_three_backups(world: &World, large: bool) -> Vec<(BackupInfo, Vec<u8>)> {
    world.create();
    if large {
        world.grow(3 * 1024 * 1024);
    }
    for _ in 0..3 {
        world.change();
        lifecycle::close_normal(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        )
        .unwrap();
        world.open();
        world.clock.advance(jiff::SignedDuration::from_hours(24));
    }
    let mut listed = backups::list(&world.backup_folder(), &world.database_id()).unwrap();
    listed.reverse();
    listed
        .into_iter()
        .map(|backup| {
            let bytes = fs::read(&backup.path).unwrap();
            (backup, bytes)
        })
        .collect()
}

/// Changes the backup location to `folder`, doing `choice` with the
/// backups at the old one.
fn change_location(
    world: &World,
    folder: &Path,
    choice: ExistingBackupsChoice,
) -> Result<BackupSettingsSaved, CommandError> {
    databases::update_backup_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &BackupSettingsInput {
            enabled: true,
            keep_count: 5,
            location: BackupLocationInput::Custom { path: folder.to_string_lossy().into_owned() },
            existing_backups: Some(choice),
        },
        &Reach::Unconfined,
    )
}

fn saved_backup_folder(world: &World) -> PathBuf {
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    PathBuf::from(status.settings.backups.location.path)
}

#[test]
fn a_sleep_stops_moving_the_backups_between_files_and_keeps_the_new_location() {
    let world = Arc::new(World::new());
    let made = with_three_backups(&world, true);
    let new = world.dir.path().join("elsewhere");
    fs::create_dir(&new).unwrap();
    let old = world.backup_folder();
    // Copied, as between drives, and stopped midway through the second.
    let _copying = backups::testing::fail_hard_links();
    let first = made[0].0.size_bytes * 2;
    let sleeper = world.sleep_at("backups_move:progress", move |payload| {
        payload["processed"].as_u64().unwrap() > first
    });

    let moved = change_location(&world, &new, ExistingBackupsChoice::Move);
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    let stopped = moved.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    let left = json!({ "leftBehindCount": 2, "folder": old.to_string_lossy() });
    assert_eq!(
        stopped.details.as_deref(),
        Some(&json!({ "operation": "moveBackups", "leftBehindCount": 2,
                      "folder": old.to_string_lossy() }))
    );
    assert_eq!(fs::read(new.join(&made[0].0.file_name)).unwrap(), made[0].1, "moved");
    for (backup, bytes) in &made[1..] {
        assert_eq!(&fs::read(&backup.path).unwrap(), bytes, "{} kept", backup.file_name);
        assert!(!new.join(&backup.file_name).exists());
    }
    let partials: Vec<_> = fs::read_dir(&new)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| name.to_string_lossy().ends_with(".partial"))
        .collect();
    assert!(partials.is_empty(), "the partial copy is removed");
    assert!(world.notices().contains(&stopped_notice(&world, "moveBackups", left)));
    assert_eq!(world.machine.unfinished_backup_move(), None);
    world.open();
    assert_eq!(saved_backup_folder(&world), new, "the new location is kept");
}

#[test]
fn a_sleep_stops_deleting_the_backups_at_a_location_change_and_keeps_the_old_location() {
    let world = Arc::new(World::new());
    let made = with_three_backups(&world, false);
    let new = world.dir.path().join("elsewhere");
    fs::create_dir(&new).unwrap();
    let sleeper = world.sleep_at("backups_delete:progress", |payload| payload["processed"] == 1);

    let deleted = change_location(&world, &new, ExistingBackupsChoice::Delete);
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    let stopped = deleted.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(
        stopped.details.as_deref(),
        Some(&json!({ "operation": "deleteBackups", "deletedCount": 1 }))
    );
    world.open();
    assert_eq!(saved_backup_folder(&world), world.backup_folder(), "the old location is kept");
    assert_eq!(backups::list(&world.backup_folder(), &world.database_id()).unwrap().len(), 2);
    assert_eq!(made.len(), 3);
}

#[test]
fn a_running_move_of_backups_pauses_the_idle_clock() {
    let world = Arc::new(World::new());
    with_three_backups(&world, false);
    let new = world.dir.path().join("elsewhere");
    fs::create_dir(&new).unwrap();
    let locked = Arc::new(AtomicBool::new(false));
    let (during, locked_during) = (Arc::clone(&world), Arc::clone(&locked));
    world.events.on_event(move |name, payload| {
        if name == "backups_move:progress" && payload["processed"] == 0 {
            assert_eq!(
                during.session.operations().running_kind(),
                Some(OperationKind::MoveBackups)
            );
            during.minutes(30);
            locked_during.store(during.tick(), Ordering::SeqCst);
        }
    });

    change_location(&world, &new, ExistingBackupsChoice::Move).unwrap();
    world.events.on_event(|_, _| {});

    assert!(!locked.load(Ordering::SeqCst), "no idle lock while the move runs");
    assert!(!world.tick(), "the idle time starts again once it has finished");
    world.minutes(9);
    assert!(!world.tick());
    world.minutes(1);
    assert!(world.tick());
}

// --- A sleep during a close already under way (003 FR-037, FR-038) ---------

/// A changed, multi-chunk database whose close is made to sleep midway
/// through its backup by `close`.
fn sleep_during_the_backup_of(close: impl FnOnce(&World)) {
    let world = Arc::new(World::new());
    world.create();
    world.change();
    world.grow(3 << 20);
    let ending = json!(world.session.current_id().get());
    let sleeper = world.sleep_at("backup:progress", |payload| {
        let (processed, total) =
            (payload["processed"].as_u64().unwrap(), payload["total"].as_u64().unwrap());
        processed > 0 && processed < total
    });

    close(&world);
    join(&world, &sleeper);
    world.events.on_event(|_, _| {});

    assert!(!world.session.is_open());
    let leftovers: Vec<_> = fs::read_dir(world.backup_folder())
        .map(|entries| entries.map(|e| e.unwrap().file_name()).collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "the partial backup is removed: {leftovers:?}");
    let (_, changes_waiting, marked) = world.closed_file();
    assert!(changes_waiting, "its changes stay waiting");
    assert!(!marked, "the close finishes as a lock at sleep");
    assert_eq!(world.closed_reasons(), vec![json!("sleep")], "announced once, as a sleep");
    assert_eq!(
        world.session_ids_of("session:closed"),
        vec![ending],
        "it names the session the normal close was ending"
    );
    assert!(world.notices().contains(&stopped_notice(&world, "backup", json!({}))));
}

#[test]
fn a_sleep_during_the_screen_lock_backup_finishes_the_close_at_once() {
    sleep_during_the_backup_of(|world| lifecycle::screen_locked(&world.session, &world.machine));
}

#[test]
fn a_sleep_during_a_user_closes_backup_finishes_the_close_at_once() {
    sleep_during_the_backup_of(|world| {
        let outcome = lifecycle::close_normal(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        );
        assert_eq!(outcome.unwrap().backup, BackupOutcome::Skipped);
    });
}

// --- Finishing on waking (003 FR-037, research.md §14) ---------------------

#[test]
fn a_sleep_lock_cut_short_after_its_first_step_is_finished_on_waking() {
    let world = World::new();
    world.create();
    let id = world.change();
    databases::stage_pending_changes(
        &world.session,
        world.session.current_id(),
        Some(edit_draft(id)),
    )
    .unwrap();
    let copy = world.opened_document();

    assert!(lifecycle::begin_immediate(&world.session, CloseReason::Sleep));
    // No command reaches the database from the first step on.
    assert_eq!(
        world.session.read(world.session.current_id(), |_| Ok(())).unwrap_err().code,
        "DATABASE_CLOSED"
    );
    assert_eq!(
        databases::database_status(&world.session, &world.machine).unwrap_err().code,
        "DATABASE_CLOSED"
    );
    lifecycle::finish_on_wake(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert!(!copy.exists());
    assert_eq!(world.closed_file(), (1, true, false));
}

#[test]
fn a_wake_notices_an_unseen_sleep_and_locks() {
    let world = World::new();
    world.create();

    lifecycle::finish_on_wake(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(world.closed_reasons(), vec![json!("sleep")]);
}

#[test]
fn the_wake_watchdog_reports_wall_time_running_ahead_of_monotonic_time() {
    let wall = SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000);
    let monotonic = Instant::now();
    let mut watchdog = WakeWatchdog::new(wall, monotonic);

    let second = Duration::from_secs(1);
    assert!(!watchdog.observe(wall + second, monotonic + second), "an ordinary tick");
    assert!(
        !watchdog.observe(wall + second * 7, monotonic + second * 2),
        "exactly 5 s ahead is not yet a sleep"
    );
    assert!(watchdog.observe(wall + second * 14, monotonic + second * 3), "6 s ahead is");
    assert!(!watchdog.observe(wall + second * 15, monotonic + second * 4));
    assert!(
        !watchdog.observe(wall + second * 10, monotonic + second * 5),
        "a clock set back is not a sleep"
    );
}

// --- The screen lock (003 FR-038) --------------------------------------------

#[test]
fn with_the_option_on_a_screen_lock_locks_as_a_normal_close() {
    let world = World::new();
    world.create();
    world.set_lock(10, true);
    world.change();

    lifecycle::screen_locked(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(world.closed_reasons(), vec![json!("screenLocked")]);
    let (_, changes_waiting, _) = world.closed_file();
    assert!(!changes_waiting, "a due backup was made");
}

#[test]
fn passphrase_fields_clear_at_sleep_and_screen_lock_whatever_is_open() {
    let world = World::new();

    lifecycle::will_sleep(&world.session, &world.machine);
    lifecycle::screen_locked(&world.session, &world.machine);

    assert_eq!(world.events.payloads("system:clear-passphrase-fields").len(), 2);
}

// --- A lock while a database is opened, created or restored (003 FR-033, FR-037, FR-038) -
//
// Code scanning alerts plaintext-lifetime/cwe-367/src-tauri/src/commands/backups.rs#ops.restore_open
// and plaintext-lifetime/cwe-362/src-tauri/src/session/lifecycle.rs#lifecycle.open: a lock that
// comes before the database is installed found nothing to lock, and was lost.

pub(crate) type LockEvent = Arc<dyn Fn(&Session, &MachineSettings) + Send + Sync>;

impl World {
    /// Brings `lock` from another thread at the first `event` that `when`
    /// picks, as the OS or the page brings it while the work runs here, and
    /// goes on once the lock has been noted. The lock may then wait for the
    /// session, as it does in the app.
    pub(crate) fn lock_at(
        self: &Arc<Self>,
        event: &'static str,
        when: impl Fn(&Value) -> bool + Send + Sync + 'static,
        lock: LockEvent,
    ) -> Arc<Mutex<Option<JoinHandle<()>>>> {
        let locker = Arc::new(Mutex::new(None));
        let (world, slot, fired) = (Arc::clone(self), Arc::clone(&locker), AtomicBool::new(false));
        self.events.on_event(move |name, payload| {
            if name == event && when(payload) && !fired.swap(true, Ordering::SeqCst) {
                *slot.lock().unwrap() = Some(world.bring(&lock));
            }
        });
        locker
    }

    /// [`lock_at`](Self::lock_at) at a restore's test `point`, past its last
    /// check for a stop, as the database's file is replaced.
    pub(crate) fn lock_at_point(
        self: &Arc<Self>,
        scope: testing::Scope,
        point: Point,
        lock: LockEvent,
    ) -> (testing::Scope, Arc<Mutex<Option<JoinHandle<()>>>>) {
        let locker = Arc::new(Mutex::new(None));
        let (world, slot) = (Arc::clone(self), Arc::clone(&locker));
        let scope = scope.at_point(point, move |_| {
            *slot.lock().unwrap() = Some(world.bring(&lock));
        });
        (scope, locker)
    }

    /// `lock` from a thread of its own, once it has been noted.
    fn bring(self: &Arc<Self>, lock: &LockEvent) -> JoinHandle<()> {
        let before = self.session.lock_generation();
        let (session, machine, lock) =
            (Arc::clone(&self.session), Arc::clone(&self.machine), Arc::clone(lock));
        let locker = thread::spawn(move || lock(&session, &machine));
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.session.lock_generation() == before {
            assert!(Instant::now() < deadline, "the lock never came");
            thread::sleep(Duration::from_millis(1));
        }
        locker
    }

    /// "Mine" with a change, closed with a backup made of it, then opened
    /// again with a change of its own. Returns the backup's path.
    pub(crate) fn backed_up(&self) -> String {
        self.create();
        self.change();
        lifecycle::close_normal(
            &self.session,
            self.session.current_id(),
            &self.machine,
            CloseReason::Closed,
        )
        .unwrap();
        // The backup before restoring is named for its own minute.
        self.minutes(60);
        self.open();
        self.change();
        backups::list(&self.backup_folder(), &self.database_id()).unwrap().remove(0).path
    }

    pub(crate) fn locked_notice(&self, reason: &str) -> Value {
        json!({ "kind": "closed", "reason": reason, "databasePath": self.path_text() })
    }

    /// The database a lock closed as soon as it opened: nothing open, the
    /// command refused, the lock's notice in the chooser, and the file no
    /// longer marked open here.
    pub(crate) fn assert_locked_at_once(
        &self,
        result: Result<(), CommandError>,
        reason: &str,
        label: &str,
    ) {
        let err = result.expect_err(label);
        assert_eq!(err.code, "DATABASE_CLOSED", "{label}: {err:?}");
        assert!(!self.session.is_open(), "{label}: the database is locked");
        assert!(self.notices().contains(&self.locked_notice(reason)), "{label}");
        let (_, _, marked) = self.closed_file();
        assert!(!marked, "{label}: no longer marked open here");
    }
}

pub(crate) fn screen_lock() -> LockEvent {
    Arc::new(|session: &Session, machine: &MachineSettings| {
        lifecycle::screen_locked(session, machine)
    })
}

pub(crate) fn sleep() -> LockEvent {
    Arc::new(|session: &Session, machine: &MachineSettings| lifecycle::will_sleep(session, machine))
}

pub(crate) fn replacing(payload: &Value) -> bool {
    payload["phase"] == "replacing"
}

pub(crate) fn restore_open(world: &World, backup: &str) -> Result<(), CommandError> {
    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        backup,
        &passphrase(),
        Target::Open(world.session.current_id()),
        false,
        &Reach::Unconfined,
    )
    .map(|_| ())
}

/// "Lock now" as a restore replaces the open database's file locks the
/// restored one, whatever this computer's lock settings.
#[test]
fn lock_now_during_a_restore_locks_the_restored_database() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    let id = world.session.current_id();
    let lock_now: LockEvent = Arc::new(move |session: &Session, machine: &MachineSettings| {
        databases::lock_database(session, id, machine, None).ok();
    });
    let (_scope, locker) =
        world.lock_at_point(testing::scope(world.dir.path()), Point::BeforeReplace, lock_now);

    let restored = restore_open(&world, &backup);
    join(&world, &locker);
    world.events.on_event(|_, _| {});

    world.assert_locked_at_once(restored, "lockedByUser", "lock now");
}

/// A screen lock or a sleep once a restore over a database that doesn't open
/// has replaced its file, with nothing open: the restored database is locked
/// once it opens, as this computer's lock settings say.
#[test]
fn a_screen_lock_or_a_sleep_during_a_damaged_restore_locks_the_restored_database() {
    for (lock, reason) in [(screen_lock(), "screenLocked"), (sleep(), "sleep")] {
        let world = Arc::new(World::new());
        world.create();
        world.set_lock(10, true);
        world.change();
        lifecycle::close_normal(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        )
        .unwrap();
        let id = world.machine.recent_entry(&world.path()).unwrap().database_id.unwrap();
        let backup = backups::list(&world.backup_folder(), &id).unwrap().remove(0).path;
        let (_scope, locker) =
            world.lock_at_point(testing::scope(world.dir.path()), Point::DamagedReplaced, lock);

        let restored = backups_ops::restore_backup(
            &world.session,
            &world.machine,
            &backup,
            &passphrase(),
            Target::At(&world.path_text()),
            false,
            &Reach::Unconfined,
        );
        join(&world, &locker);
        world.events.on_event(|_, _| {});

        world.assert_locked_at_once(restored.map(|_| ()), reason, reason);
    }
}

/// A sleep while a database is created, here as another closes for the
/// switch: the new database is locked once it opens.
#[test]
fn a_sleep_during_a_create_locks_the_new_database() {
    let world = Arc::new(World::new());
    let other = world.dir.path().join("Other.hoplodex");
    lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
    let locker =
        world.lock_at("session:closing", |payload| payload["reason"] == "switched", sleep());

    let created = lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase());
    join(&world, &locker);
    world.events.on_event(|_, _| {});

    world.assert_locked_at_once(created, "sleep", "create");
}

// --- Shutdown (003 FR-039) ---------------------------------------------------

#[test]
fn a_shutdown_keeps_the_draft_deletes_document_copies_and_makes_no_backup() {
    let world = World::new();
    world.create();
    let id = world.change();
    databases::stage_pending_changes(
        &world.session,
        world.session.current_id(),
        Some(edit_draft(id)),
    )
    .unwrap();
    let copy = world.opened_document();

    lifecycle::will_shut_down(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert!(!copy.exists());
    assert!(!world.backup_folder().exists());
    assert_eq!(world.closed_file(), (1, true, false));
    assert_eq!(world.closed_reasons(), vec![json!("shutdown")]);
}

// --- A preview open at every way the collection goes (007 FR-014, SC-006; 007 T036) -
//
// Assumed API (007 T048, T049, T068; see tests/support/preview_support.rs): the
// preview is part of what a close removes, and it is gone from the screen by
// the time the close is announced (`session:closing` for a normal close,
// `session:closed` for an immediate one): the PDF surface is closed then, and
// the TIFF helper is killed, without waiting for the backup or the rest of the
// close.

#[derive(Clone, Copy, Debug)]
enum Shown {
    Pdf,
    Tiff,
}

/// What a test looks at after a preview is shown.
#[derive(Clone)]
struct OpenPreview {
    kind: Shown,
    surface: Option<Arc<SurfaceLog>>,
    helper: Option<u32>,
}

impl OpenPreview {
    /// Whether the preview is off the screen and out of memory: the surface
    /// closed, or the helper killed (given a moment to die).
    fn is_over(&self) -> bool {
        match self.kind {
            Shown::Pdf => self.surface.as_ref().unwrap().is_closed(),
            Shown::Tiff => wait_until_gone(self.helper.unwrap(), Duration::from_secs(30)),
        }
    }
}

impl World {
    /// Opens a PDF or a TIFF preview on a document of a new firearm.
    fn show(&self, preview_env: &TestPreview, kind: Shown) -> OpenPreview {
        let firearm = self.change();
        let (name, bytes) = match kind {
            Shown::Pdf => ("receipt.pdf", document_fixture("three-pages.pdf")),
            Shown::Tiff => ("scan.tif", document_fixture("one-page.tif")),
        };
        let document = preview_support::add_document(&self.session, firearm, name, &bytes);
        preview::open_preview(&self.session, self.session.current_id(), &preview_env.env, document)
            .unwrap();
        let shown = OpenPreview {
            kind,
            surface: preview_env.surfaces.built().pop(),
            helper: preview_support::tiff_pid(&self.session),
        };
        match kind {
            Shown::Pdf => assert!(shown.surface.is_some() && shown.helper.is_none()),
            Shown::Tiff => assert!(shown.surface.is_none() && shown.helper.is_some()),
        }
        shown
    }
}

/// Every way the collection goes, each as a function of the world.
/// One way the collection goes, by name.
type Way = (&'static str, Box<dyn Fn(&World)>);

fn ways_the_collection_goes() -> Vec<Way> {
    vec![
        (
            "lock now",
            Box::new(|w| {
                databases::lock_database(&w.session, w.session.current_id(), &w.machine, None)
                    .unwrap();
            }),
        ),
        (
            "idle lock",
            Box::new(|w| {
                w.note_activity();
                w.minutes(10);
                w.seconds(1);
                assert!(w.tick());
            }),
        ),
        ("screen lock", Box::new(|w| lifecycle::screen_locked(&w.session, &w.machine))),
        ("sleep", Box::new(|w| lifecycle::will_sleep(&w.session, &w.machine))),
        (
            "sleep, step 1 then waking",
            Box::new(|w| {
                assert!(lifecycle::begin_immediate(&w.session, CloseReason::Sleep));
                lifecycle::finish_on_wake(&w.session, &w.machine);
            }),
        ),
        ("shutdown", Box::new(|w| lifecycle::will_shut_down(&w.session, &w.machine))),
        (
            "close",
            Box::new(|w| {
                databases::close_database(
                    &w.session,
                    w.session.current_id(),
                    &w.machine,
                    CloseReason::Closed,
                )
                .unwrap();
            }),
        ),
        (
            "switch",
            Box::new(|w| {
                let other = w.dir.path().join("Other.hoplodex");
                lifecycle::create(&w.session, &w.machine, &other, &passphrase()).unwrap();
            }),
        ),
    ]
}

/// A close announcement: its event, whether the preview was over by then, and
/// how long after the close began.
type Announced = (String, bool, Duration);

fn a_preview_ends_with_every_way_the_collection_goes(kind: Shown) {
    for (way, go) in ways_the_collection_goes() {
        // A collection of its own each try, so a slow try can be measured again.
        let what = format!("{kind:?}, {way}: the close not held up");
        support::assert_budget(&what, Duration::from_secs(2), || {
            let world = World::new();
            world.create();
            // The lock at screen lock on, so a screen lock applies.
            world.set_lock(10, true);
            let preview_env = TestPreview::new();
            let shown = world.show(&preview_env, kind);
            let database = world.database_id();
            let announced: Arc<Mutex<Vec<Announced>>> = Arc::default();
            let started = Instant::now();
            {
                let (announced, shown) = (Arc::clone(&announced), shown.clone());
                world.events.on_event(move |event, _| {
                    if event == "session:closing" || event == "session:closed" {
                        let over = shown.is_over();
                        announced.lock().unwrap().push((event.to_owned(), over, started.elapsed()));
                    }
                });
            }

            go(&world);

            let announced = announced.lock().unwrap().clone();
            assert!(!announced.is_empty(), "{kind:?}, {way}: the close was never announced");
            for (event, over, after) in &announced {
                assert!(over, "{kind:?}, {way}: the preview was still up at {event} ({after:?})");
            }
            if way == "switch" {
                assert_ne!(world.database_id(), database, "{way}: the old database is still open");
            } else {
                assert!(!world.session.is_open(), "{kind:?}, {way}: the database is still open");
            }
            match kind {
                Shown::Pdf => {
                    assert!(shown.surface.as_ref().unwrap().is_closed(), "{kind:?}, {way}")
                }
                Shown::Tiff => assert!(
                    wait_until_gone(shown.helper.unwrap(), Duration::from_secs(3)),
                    "{kind:?}, {way}: the helper is still running"
                ),
            }
            // The last announcement's time: each is under the budget if it is.
            announced.iter().map(|(_, _, after)| *after).max().unwrap_or_default()
        });
    }
}

#[test]
fn a_pdf_preview_ends_with_every_lock_close_switch_sleep_and_shutdown() {
    a_preview_ends_with_every_way_the_collection_goes(Shown::Pdf);
}

#[test]
fn a_tiff_preview_ends_with_every_lock_close_switch_sleep_and_shutdown() {
    a_preview_ends_with_every_way_the_collection_goes(Shown::Tiff);
}

/// 009 FR-010: a folder dialog open longer than the idle time closes with no
/// tick able to dismiss the question between the unpause and the new start.
#[test]
fn ending_a_folder_dialog_restarts_the_questions_time_before_it_unpauses() {
    use crate::upgrade_test::{Older, STEP_A, World};

    let world = World::new();
    world.older_database(Older::default());
    let _scope = world.steps(&[STEP_A]);
    let id = world.waiting();
    databases::set_idle_paused(&world.session, IdlePauseReason::NativeDialog, true);
    world.clock.advance(jiff::SignedDuration::from_mins(30));

    // A tick between the two clock readings that ending the pause makes.
    let (session, machine) = (world.session.clone(), world.machine.clone());
    world.clock.on_reading(1, move || {
        lifecycle::idle_tick(&session, &machine);
    });
    databases::set_idle_paused(&world.session, IdlePauseReason::NativeDialog, false);

    let waits = hoplodex_lib::session::upgrade::testing::with_waiting_connection(
        &world.session,
        id,
        |_| (),
    );
    assert!(waits.is_some(), "dismissed as the folder dialog closed");
}

// --- A saved passphrase is saved or refreshed after the lock checks (003 FR-018) ---
//
// These tests have no keyring: an open hands over to a function of the test's,
// and a restore has the `before_passphrase_refresh` test point.

/// How long a test waits, while the keyring is being asked, for something that
/// must happen meanwhile.
const WHILE_ASKING: Duration = Duration::from_secs(5);

/// Whether `done` became true within [`WHILE_ASKING`].
fn within_deadline(done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + WHILE_ASKING;
    while !done() {
        if Instant::now() > deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(1));
    }
    true
}

/// Whether a connection holds `path`, so the database is open: another's first
/// keyed read is refused by the exclusive lock.
fn is_held(path: &Path) -> bool {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.pragma_update(None, "key", TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    conn.pragma_update(None, "locking_mode", "EXCLUSIVE").unwrap();
    conn.busy_timeout(Duration::ZERO).unwrap();
    match conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get::<_, i64>(0)) {
        Ok(_) => false,
        Err(err) => {
            assert!(err.to_string().contains("database is locked"), "{err}");
            true
        }
    }
}

type Spawned = Arc<Mutex<Option<JoinHandle<()>>>>;

impl World {
    /// "Mine" created and closed again. Returns the session it was, now ended.
    fn created_and_closed(&self) -> hoplodex_lib::session::SessionId {
        self.create();
        let id = self.session.current_id();
        lifecycle::close_normal(&self.session, id, &self.machine, CloseReason::Closed).unwrap();
        id
    }

    /// Marks "Mine"'s passphrase as saved on this computer, so a restore
    /// refreshes it. The refresh itself fails, with no keyring.
    fn mark_saved(&self) {
        let id = self.machine.recent_entry(&self.path()).unwrap().database_id.unwrap();
        self.machine.set_passphrase_saved(&self.path(), &id, true);
    }

    /// Whether the page has been told that `session` closed.
    fn told_closed(&self, session: &Value) -> bool {
        self.events.payloads("session:closed").iter().any(|p| p["sessionId"] == *session)
    }

    /// How many messages the chooser has that `reason` locked "Mine".
    fn lock_messages(&self, reason: &str) -> usize {
        let path = self.path_text();
        self.notices()
            .iter()
            .filter(|n| n["kind"] == "closed" && n["reason"] == reason && n["databasePath"] == path)
            .count()
    }

    /// Runs `work` with the world on its own thread, kept in `spawned`, as the
    /// OS or the page does while the keyring is being asked.
    fn meanwhile(self: &Arc<Self>, spawned: &Spawned, work: impl FnOnce(&World) + Send + 'static) {
        let world = Arc::clone(self);
        *spawned.lock().unwrap() = Some(thread::spawn(move || work(&world)));
    }
}

/// Asserts that `result` is the refusal of an open or restore that was locked
/// as soon as it opened.
fn assert_says_locked_at_once<T>(result: Result<T, CommandError>, label: &str) {
    let err = result.err().unwrap_or_else(|| panic!("{label}: reported success"));
    assert_eq!(err.code, "DATABASE_CLOSED", "{label}: {err:?}");
    assert!(err.message.contains("locked it at once"), "{label}: {err:?}");
}

/// 003 FR-018, FR-033: a lock that comes while a database is opened is honored
/// before the open hands over what it saves the passphrase for.
#[test]
fn an_open_locks_before_the_passphrase_is_saved() {
    let world = Arc::new(World::new());
    let ended = world.created_and_closed();
    let other = world.dir.path().join("Other.hoplodex");
    lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
    // "Lock now" as the other database closes for the switch, naming an ended
    // session: it is noted, and locks nothing by itself.
    let locker = Arc::clone(&world);
    world.events.on_event(move |name, payload| {
        if name == "session:closing" && payload["reason"] == "switched" {
            assert!(
                databases::lock_database(&locker.session, ended, &locker.machine, None).is_err()
            );
        }
    });
    let mut saves = Vec::new();

    let opened = lifecycle::open_then(
        &world.session,
        &world.machine,
        &world.path(),
        &passphrase(),
        false,
        |database_id| saves.push((world.session.is_open(), database_id.to_owned())),
    );
    world.events.on_event(|_, _| {});

    let id = world.machine.recent_entry(&world.path()).unwrap().database_id.unwrap();
    assert_eq!(saves, [(false, id)], "saved once, with nothing open");
    assert_eq!(world.lock_messages("lockedByUser"), 1);
    assert_says_locked_at_once(opened, "open");
}

/// 003 FR-033, FR-037: a sleep while the keyring asks locks the opened
/// database at once, and the open says so.
#[test]
fn a_sleep_while_the_keyring_asks_after_an_open_locks_it() {
    let world = World::new();
    world.created_and_closed();

    let opened = lifecycle::open_then(
        &world.session,
        &world.machine,
        &world.path(),
        &passphrase(),
        false,
        |_| lifecycle::will_sleep(&world.session, &world.machine),
    );

    assert_says_locked_at_once(opened, "open");
    assert!(!world.session.is_open(), "the database ends locked");
    assert!(!world.closed_file().2, "no longer marked open here");
}

/// 003 FR-018, FR-033: the passphrase dialog, still up while the keyring asks,
/// no longer holds off the idle lock.
#[cfg(feature = "mock-keyring")]
#[test]
fn the_idle_lock_runs_while_the_keyring_asks_after_a_typed_open() {
    let world = Arc::new(World::new());
    world.created_and_closed();
    let idle = Arc::clone(&world);
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            idle.minutes(30);
            assert!(idle.tick(), "the idle lock is due");
        });
    let dialog = ScriptedDialog(Scripted::answering([Some((TEST_PASSPHRASE, None))]));

    let opened = databases::open_database_typed(
        &world.session,
        &world.machine,
        &dialog,
        &world.path_text(),
        true,
        false,
    );

    assert_says_locked_at_once(opened, "open");
    assert!(!world.session.is_open(), "the database ends locked");
}

/// 003 FR-033: a database opened while the keyring still asks after an open is
/// never locked by that open.
#[test]
fn a_database_opened_while_the_keyring_asks_is_not_locked_by_the_earlier_open() {
    let world = World::new();
    world.created_and_closed();
    let other = world.dir.path().join("Other.hoplodex");
    let mut other_id = None;

    let opened = lifecycle::open_then(
        &world.session,
        &world.machine,
        &world.path(),
        &passphrase(),
        false,
        |_| {
            lifecycle::will_sleep(&world.session, &world.machine);
            lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
            other_id = Some(world.database_id());
        },
    );

    assert_says_locked_at_once(opened, "open");
    assert!(world.session.is_open(), "the database opened since stays open");
    assert_eq!(Some(world.database_id()), other_id);
}

/// 003 FR-018: a restore over the open database refreshes the saved passphrase
/// with no database open.
#[test]
fn a_restore_over_the_open_database_refreshes_the_passphrase_with_nothing_open() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    world.mark_saved();
    let held = Arc::new(Mutex::new(Vec::new()));
    let (seen, path) = (Arc::clone(&held), world.path());
    let _scope = db::upgrade::testing::scope(world.dir.path())
        .before_passphrase_refresh(move || seen.lock().unwrap().push(is_held(&path)));

    restore_open(&world, &backup).unwrap();

    assert_eq!(*held.lock().unwrap(), [false], "open at the refresh");
    assert!(world.session.is_open(), "with no lock the restored database is open");
}

/// 003 FR-018: the same for a restore of a database that no longer opens.
#[test]
fn a_damaged_restore_refreshes_the_passphrase_with_nothing_open() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    world.mark_saved();
    lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    )
    .unwrap();
    let held = Arc::new(Mutex::new(Vec::new()));
    let (seen, path) = (Arc::clone(&held), world.path());
    let _scope = db::upgrade::testing::scope(world.dir.path())
        .before_passphrase_refresh(move || seen.lock().unwrap().push(is_held(&path)));

    backups_ops::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::At(&world.path_text()),
        false,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(*held.lock().unwrap(), [false], "open at the refresh");
    assert!(world.session.is_open(), "with no lock the restored database is open");
}

/// What a lock during a restore had done by the time the keyring answered, and
/// once the restore had ended.
#[derive(Debug, PartialEq)]
struct Locked {
    /// By the time the keyring answered: the page told, the chooser's one
    /// message waiting, and a database held open.
    page_told: bool,
    message_waiting: bool,
    open_while_asking: bool,
    /// Afterwards. One session closed means the restored database was not
    /// opened and locked again.
    says_locked_at_once: bool,
    messages: usize,
    sessions_closed: usize,
    open: bool,
    marked_open: bool,
}

/// 003 FR-018, FR-033, FR-037, FR-038: any lock while the keyring asks, during
/// a restore over the open database, sends the page to the chooser at once, and
/// the restored database is not opened.
#[test]
fn a_lock_while_the_keyring_asks_during_a_restore_leaves_for_the_chooser_at_once() {
    // Gathered for every lock, so a failure shows them all.
    let mut outcomes = Vec::new();
    for reason in ["lockedByUser", "screenLocked", "sleep", "idle"] {
        let world = Arc::new(World::new());
        let backup = world.backed_up();
        world.set_lock(10, true);
        world.mark_saved();
        let ended = world.session.current_id();
        let ended_json = json!(ended);
        let closes_before = world.events.payloads("session:closed").len();
        let (locker, seen) = (Spawned::default(), Arc::new(Mutex::new(None)));
        let (asking, spawned, found) = (Arc::clone(&world), Arc::clone(&locker), Arc::clone(&seen));
        let _scope =
            db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
                asking.meanwhile(&spawned, move |world| match reason {
                    "lockedByUser" => {
                        databases::lock_database(&world.session, ended, &world.machine, None).ok();
                    }
                    "screenLocked" => lifecycle::screen_locked(&world.session, &world.machine),
                    "sleep" => lifecycle::will_sleep(&world.session, &world.machine),
                    _ => {
                        world.minutes(11);
                        world.tick();
                    }
                });
                within_deadline(|| {
                    asking.told_closed(&ended_json) && asking.lock_messages(reason) == 1
                });
                *found.lock().unwrap() = Some((
                    asking.told_closed(&ended_json),
                    asking.lock_messages(reason) == 1,
                    is_held(&asking.path()),
                ));
            });

        let restored = restore_open(&world, &backup);
        join(&world, &locker);

        let (page_told, message_waiting, open_while_asking) =
            seen.lock().unwrap().take().expect("the keyring was asked");
        outcomes.push((
            reason,
            Locked {
                page_told,
                message_waiting,
                open_while_asking,
                says_locked_at_once: restored.is_err_and(|err| {
                    err.code == "DATABASE_CLOSED" && err.message.contains("locked it at once")
                }),
                messages: world.lock_messages(reason),
                sessions_closed: world.events.payloads("session:closed").len() - closes_before,
                open: world.session.is_open(),
                // The file of a database left open can't be read.
                marked_open: world.session.is_open() || world.closed_file().2,
            },
        ));
    }

    let expected = || Locked {
        page_told: true,
        message_waiting: true,
        open_while_asking: false,
        says_locked_at_once: true,
        messages: 1,
        sessions_closed: 1,
        open: false,
        marked_open: false,
    };
    assert_eq!(
        outcomes,
        ["lockedByUser", "screenLocked", "sleep", "idle"].map(|reason| (reason, expected()))
    );
}

/// 003 FR-038: a lock that came as the restore replaced the file, before the
/// keyring is asked, has sent the page to the chooser by then.
#[test]
fn a_lock_before_the_keyring_is_asked_during_a_restore_has_left_for_the_chooser() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    world.set_lock(10, true);
    world.mark_saved();
    let ended = json!(world.session.current_id());
    let seen = Arc::new(Mutex::new(None));
    let (asking, found) = (Arc::clone(&world), Arc::clone(&seen));
    let scope = testing::scope(world.dir.path()).before_passphrase_refresh(move || {
        *found.lock().unwrap() =
            Some((asking.told_closed(&ended), asking.lock_messages("screenLocked")));
    });
    let (_scope, locker) = world.lock_at_point(scope, Point::BeforeReplace, screen_lock());

    let restored = restore_open(&world, &backup);
    join(&world, &locker);
    world.events.on_event(|_, _| {});

    assert_eq!(*seen.lock().unwrap(), Some((true, 1)), "told before the keyring was asked");
    assert_says_locked_at_once(restored, "screen lock");
}

/// 003 FR-038: with "lock when the screen locks" off, a screen lock changes
/// nothing during a restore.
#[test]
fn a_screen_lock_with_the_option_off_does_not_interrupt_a_restore() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    world.set_lock(10, false);
    world.mark_saved();
    let ended = json!(world.session.current_id());
    let (locker, seen) = (Spawned::default(), Arc::new(Mutex::new(None)));
    let (asking, spawned, found) = (Arc::clone(&world), Arc::clone(&locker), Arc::clone(&seen));
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            asking.meanwhile(&spawned, |world| {
                lifecycle::screen_locked(&world.session, &world.machine)
            });
            assert!(within_deadline(|| {
                spawned.lock().unwrap().as_ref().is_some_and(JoinHandle::is_finished)
            }));
            *found.lock().unwrap() =
                Some((asking.told_closed(&ended), asking.lock_messages("screenLocked")));
        });

    let restored = restore_open(&world, &backup);
    join(&world, &locker);

    assert_eq!(*seen.lock().unwrap(), Some((false, 0)), "nothing was announced");
    restored.unwrap();
    assert!(world.session.is_open(), "the restored database is open");
}

/// 003 FR-033: a database opened from the chooser after a restore left for it,
/// while the keyring still asks, is left alone by the restore.
#[test]
fn a_database_opened_after_a_restore_left_for_the_chooser_is_left_alone() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    let mine = world.database_id();
    world.mark_saved();
    let ended = world.session.current_id();
    let ended_json = json!(ended);
    let other = world.dir.path().join("Other.hoplodex");
    let (locker, opener) = (Spawned::default(), Spawned::default());
    let opened_meanwhile = Arc::new(AtomicBool::new(false));
    let (asking, lock, open, found) = (
        Arc::clone(&world),
        Arc::clone(&locker),
        Arc::clone(&opener),
        Arc::clone(&opened_meanwhile),
    );
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            asking.meanwhile(&lock, move |world| {
                databases::lock_database(&world.session, ended, &world.machine, None).ok();
            });
            within_deadline(|| asking.told_closed(&ended_json));
            let other = other.clone();
            asking.meanwhile(&open, move |world| {
                lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
            });
            let done = within_deadline(|| {
                open.lock().unwrap().as_ref().is_some_and(JoinHandle::is_finished)
            });
            found.store(done, Ordering::SeqCst);
        });

    let restored = restore_open(&world, &backup);
    join(&world, &locker);
    join(&world, &opener);

    assert!(
        opened_meanwhile.load(Ordering::SeqCst),
        "another database opens while the keyring asks"
    );
    assert_says_locked_at_once(restored, "lock now");
    assert!(world.session.is_open(), "the database opened since stays open");
    assert_ne!(world.database_id(), mine, "and the restored one did not take its place");
}

/// 003 FR-028 (#240): after a lock left the restored database unopened, its
/// next open still says which backup's passphrase it opens with.
#[test]
fn the_next_open_after_a_lock_during_a_restore_still_names_the_backups_passphrase() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    world.mark_saved();
    let ended = world.session.current_id();
    let ended_json = json!(ended);
    let locker = Spawned::default();
    let (asking, spawned) = (Arc::clone(&world), Arc::clone(&locker));
    let _scope =
        db::upgrade::testing::scope(world.dir.path()).before_passphrase_refresh(move || {
            asking.meanwhile(&spawned, move |world| {
                databases::lock_database(&world.session, ended, &world.machine, None).ok();
            });
            within_deadline(|| asking.told_closed(&ended_json));
        });

    let restored = restore_open(&world, &backup);
    join(&world, &locker);
    assert_says_locked_at_once(restored, "lock now");
    world.open();

    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert!(status.notes.restored_with_passphrase_of.is_some(), "{:?}", status.notes);
}
