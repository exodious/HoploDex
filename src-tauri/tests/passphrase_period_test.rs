//! Asking for a saved passphrase again after a chosen period (044). Real
//! `machine.json` files and SQLCipher databases in temp directories. A date is
//! aged by rewriting the settings file and loading it again, as if the app had
//! been closed in between. The cases that need a keyring are in
//! [`with_keyring`]: run with `--features mock-keyring`.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::databases::ops;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use support::{ManualClock, passphrase, test_session_at};
use tempfile::TempDir;

const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";

fn days(n: i64) -> SignedDuration {
    SignedDuration::from_hours(24 * n)
}

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

/// `time` as `machine.json` writes it.
fn stamp(time: Timestamp) -> String {
    time.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn ago(by: SignedDuration) -> String {
    stamp(Timestamp::now() - by)
}

/// The computer's time now, for a session's clock: the dates the backend
/// stamps are the real time, so the session must judge them by it too.
fn now_with_offset() -> String {
    Timestamp::now().strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

#[track_caller]
fn assert_about(time: &str, expected: Timestamp) {
    let off = at(time).duration_since(expected).abs();
    assert!(off < SignedDuration::from_mins(5), "{time} is not about {expected}");
}

fn read_file(config: &Path) -> Value {
    serde_json::from_slice(&fs::read(config.join("machine.json")).unwrap()).unwrap()
}

fn write_file(config: &Path, file: &Value) {
    fs::write(config.join("machine.json"), file.to_string()).unwrap();
}

/// A recent entry with a saved passphrase, last typed at `saved_at`.
fn entry(path: &str, id: &str, saved_at: Option<&str>) -> Value {
    let mut entry = json!({
        "path": path, "name": id, "lastOpenedAt": "2026-06-01T00:00:00Z",
        "databaseId": id, "backupFolder": null, "passphraseSaved": true,
    });
    if let Some(at) = saved_at {
        entry["passphraseSavedAt"] = json!(at);
    }
    entry
}

/// A settings folder holding `entries` and, when given, the period and when it
/// was turned on.
fn settings_with(period: Option<(u32, &str)>, entries: Vec<Value>) -> TempDir {
    let config = TempDir::new().unwrap();
    let mut file = json!({ "version": 1, "machineId": MACHINE_ID, "recentDatabases": entries });
    if let Some((days, since)) = period {
        file["passphrasePeriod"] = json!({ "days": days, "since": since });
    }
    write_file(config.path(), &file);
    config
}

fn load(config: &TempDir) -> MachineSettings {
    MachineSettings::load(config.path()).unwrap()
}

fn saved_at(config: &Path, path: &Path) -> Option<String> {
    let file = read_file(config);
    let entries = file["recentDatabases"].as_array().unwrap();
    let entry = entries.iter().find(|entry| entry["path"] == json!(path)).expect("a listed entry");
    entry["passphraseSavedAt"].as_str().map(str::to_owned)
}

/// Rewrites the settings file as if the period of `period` days had been
/// chosen, and every saved passphrase typed, `by` ago. Returns that moment.
fn age(config: &Path, period: Option<u32>, by: SignedDuration) -> String {
    let then = ago(by);
    let mut file = read_file(config);
    if let Some(days) = period {
        file["passphrasePeriod"] = json!({ "days": days, "since": then });
    }
    for entry in file["recentDatabases"].as_array_mut().unwrap() {
        if entry["passphraseSaved"] == json!(true) {
            entry["passphraseSavedAt"] = json!(then);
        }
    }
    write_file(config, &file);
    then
}

/// The term of `id` at `now`: when it runs out, and whether it has.
fn term(machine: &MachineSettings, id: &str, now: Timestamp) -> (Timestamp, bool) {
    let term = machine.passphrase_term(id, now).unwrap_or_else(|| panic!("no term for {id}"));
    (at(&term.until), term.run_out)
}

/// 044 US1-8, US2-6, FR-004, FR-006: turning the option on starts every period
/// then, and turning it off drops the dates.
#[test]
fn turning_the_option_on_starts_every_period_then() {
    let old = "2026-01-01T00:00:00Z";
    let config = settings_with(
        None,
        vec![
            entry("/data/Before.hoplodex", "before", None),
            entry("/data/While.hoplodex", "while", None),
            entry("/data/Stale.hoplodex", "stale", Some(old)),
        ],
    );
    let machine = load(&config);
    let off_path = Path::new("/data/While.hoplodex");
    machine.set_passphrase_saved(off_path, "while", true);
    assert_eq!(saved_at(config.path(), off_path), None, "a date was kept with the option off");

    let turned_on = Timestamp::now();
    machine.set_passphrase_period(Some(7));

    for id in ["before", "while", "stale"] {
        let (until, run_out) = term(&machine, id, Timestamp::now());
        assert!(!run_out, "{id} is asked for at once");
        assert_about(&until.to_string(), turned_on + days(7));
    }

    // Off and on again, from dates long past.
    let config = settings_with(Some((7, old)), vec![entry("/data/A.hoplodex", "a", Some(old))]);
    let machine = load(&config);
    machine.set_passphrase_period(None);
    let file = read_file(config.path());
    assert!(file.get("passphrasePeriod").is_none(), "Never is no period: {file}");
    assert_eq!(saved_at(config.path(), Path::new("/data/A.hoplodex")), None);

    let turned_on = Timestamp::now();
    machine.set_passphrase_period(Some(7));

    let (until, run_out) = term(&load(&config), "a", Timestamp::now());
    assert!(!run_out);
    assert_about(&until.to_string(), turned_on + days(7));
}

/// 044 US1-9, FR-005, SC-001.
#[test]
fn a_period_runs_out_at_its_end_and_when_the_start_is_more_than_a_day_ahead() {
    let config = settings_with(
        Some((7, "2026-01-01T00:00:00Z")),
        vec![entry("/data/A.hoplodex", "a", Some("2026-06-01T12:00:00Z"))],
    );
    let machine = load(&config);
    let end = at("2026-06-08T12:00:00Z");

    assert_eq!(term(&machine, "a", at("2026-06-08T11:59:59Z")), (end, false));
    assert_eq!(term(&machine, "a", end), (end, true));
    // The clock set back: the start is 23 hours ahead, then 25.
    assert_eq!(term(&machine, "a", at("2026-05-31T13:00:00Z")), (end, false));
    assert_eq!(term(&machine, "a", at("2026-05-31T11:00:00Z")), (end, true));
}

/// 044 US1-7: each database by its own date, one listed twice by the later.
#[test]
fn each_database_is_judged_by_its_own_date() {
    let (older, newer) = ("2026-06-12T00:00:00Z", "2026-06-18T00:00:00Z");
    let config = settings_with(
        Some((7, "2026-05-01T00:00:00Z")),
        vec![
            entry("/data/A.hoplodex", "a", Some(older)),
            entry("/data/B.hoplodex", "b", Some(newer)),
            entry("/data/C1.hoplodex", "c", Some(older)),
            entry("/data/C2.hoplodex", "c", Some(newer)),
            entry("/data/D1.hoplodex", "d", Some(newer)),
            entry("/data/D2.hoplodex", "d", Some(older)),
        ],
    );
    let machine = load(&config);
    let now = at("2026-06-20T00:00:00Z");

    assert_eq!(term(&machine, "a", now), (at(older) + days(7), true));
    for id in ["b", "c", "d"] {
        assert_eq!(term(&machine, id, now), (at(newer) + days(7), false), "{id}");
    }
}

/// 044 US1-1: an open rebuilds the recent entry, and Locate… moves it; neither
/// loses its date.
#[test]
fn reopening_and_relocating_keep_the_date() {
    let saved = "2026-06-10T00:00:00Z";
    let config = settings_with(
        Some((7, "2026-06-01T00:00:00Z")),
        vec![entry("/data/A.hoplodex", "a", Some(saved))],
    );
    let machine = load(&config);
    let path = Path::new("/data/A.hoplodex");
    let moved = Path::new("/elsewhere/A.hoplodex");
    let now = at("2026-06-11T00:00:00Z");

    machine.touch_recent(path, "A", "a", Path::new("/data/HoploDex backups"));
    assert_eq!(saved_at(config.path(), path).as_deref(), Some(saved));
    assert_eq!(term(&machine, "a", now).0, at(saved) + days(7));

    machine.locate_recent(path, moved).unwrap();
    assert_eq!(saved_at(config.path(), moved).as_deref(), Some(saved));
    assert_eq!(term(&machine, "a", now).0, at(saved) + days(7));
}

/// 044 US2-3: another period counts from the same dates.
#[test]
fn another_period_keeps_the_start_dates() {
    let (since, saved) = ("2026-06-01T00:00:00Z", "2026-06-10T00:00:00Z");
    let config = settings_with(
        Some((7, since)),
        vec![entry("/data/A.hoplodex", "a", Some(saved)), entry("/data/B.hoplodex", "b", None)],
    );
    let machine = load(&config);
    let now = at("2026-06-12T00:00:00Z");

    machine.set_passphrase_period(Some(14));
    assert_eq!(term(&machine, "a", now), (at(saved) + days(14), false));
    assert_eq!(term(&machine, "b", now), (at(since) + days(14), false));

    machine.set_passphrase_period(Some(1));
    assert_eq!(term(&machine, "a", now), (at(saved) + days(1), true));
    assert_eq!(term(&load(&config), "b", now), (at(since) + days(1), true));
}

/// 044 US2-7: what can't be read is Never, or no date, and costs nothing else.
#[test]
fn a_period_or_date_that_cannot_be_read_costs_nothing_else() {
    let since = "2026-06-01T00:00:00Z";
    for bad in [
        json!("weekly"),
        json!(7),
        json!({ "days": 5, "since": since }),
        json!({ "days": "7", "since": since }),
        json!({ "days": 7 }),
        json!({ "days": 7, "since": "yesterday" }),
        json!({ "days": 7, "since": 5 }),
    ] {
        let config = settings_with(None, vec![entry("/data/A.hoplodex", "a", None)]);
        let mut file = read_file(config.path());
        file["lock"] = json!({ "idleMinutes": 5, "onScreenLock": false });
        file["passphrasePeriod"] = bad.clone();
        write_file(config.path(), &file);

        let machine = load(&config);

        assert_eq!(machine.passphrase_period_days(), None, "{bad}");
        assert_eq!(machine.recent().len(), 1, "{bad}");
        assert_eq!(machine.lock_settings().idle_minutes, 5, "{bad}");
        assert!(!config.path().join("machine.json.bad").exists(), "{bad}");
    }
    for bad in [json!(5), json!("yesterday"), json!({})] {
        let mut listed = entry("/data/A.hoplodex", "a", None);
        listed["passphraseSavedAt"] = bad.clone();
        let config = settings_with(Some((7, since)), vec![listed]);

        let machine = load(&config);

        assert_eq!(machine.recent().len(), 1, "{bad}");
        assert!(!config.path().join("machine.json.bad").exists(), "{bad}");
        assert_eq!(term(&machine, "a", at(since)).0, at(since) + days(7), "{bad}");
    }
}

/// Parts of it are used only by the `mock-keyring` cases.
#[cfg_attr(not(feature = "mock-keyring"), allow(dead_code))]
struct World {
    folder: TempDir,
    config: TempDir,
    scratch: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    clock: Arc<ManualClock>,
}

fn keyring() -> Keyring {
    #[cfg(feature = "mock-keyring")]
    return Keyring::mock(None);
    #[cfg(not(feature = "mock-keyring"))]
    return Keyring::off();
}

#[cfg_attr(not(feature = "mock-keyring"), allow(dead_code))]
impl World {
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(&now_with_offset());
        let (session, _) = test_session_at(&config.path().join("opened-documents"), clock.clone());
        Self {
            folder: TempDir::new().unwrap(),
            scratch: TempDir::new().unwrap(),
            machine: Arc::new(load(&config).with_keyring(keyring())),
            config,
            session: Arc::new(session),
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

    fn id(&self) -> SessionId {
        self.session.current_id()
    }

    fn database_id(&self) -> String {
        self.session.inspect(self.id(), |open| Ok(open.database_id.clone())).unwrap()
    }

    fn close(&self) {
        lifecycle::close_normal(&self.session, self.id(), &self.machine, CloseReason::Closed)
            .unwrap();
        self.clock.advance(SignedDuration::from_mins(1));
    }

    fn saved_at(&self, name: &str) -> Option<String> {
        saved_at(self.config.path(), &self.path(name))
    }

    /// [`age`], then the app starting again on what it finds.
    fn age(&mut self, period: Option<u32>, by: SignedDuration) -> String {
        let then = age(self.config.path(), period, by);
        self.machine = Arc::new(load(&self.config).with_keyring(keyring()));
        then
    }
}

/// 044 US2-2, SC-003; 044 contracts/tauri-commands.md.
#[test]
fn choosing_a_period_saves_it_for_the_computer_and_writes_nothing_to_the_database() {
    let world = World::new();
    world.create("Main");
    let id = world.id();
    world
        .session
        .write_housekeeping(id, |conn| {
            conn.execute("UPDATE app_state SET changes_waiting = 0", []).unwrap();
            Ok(())
        })
        .unwrap();
    let written = || {
        world
            .session
            .inspect(id, |open| {
                Ok(open
                    .conn
                    .query_row(
                        "SELECT total_changes(), changes_waiting FROM app_state",
                        [],
                        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, bool>(1)?)),
                    )
                    .unwrap())
            })
            .unwrap()
    };
    let before = written();
    let choose = |days| ops::update_passphrase_period(&world.session, id, &world.machine, days);

    for refused in [0, 2, 5, 31, 365] {
        let err = choose(Some(refused)).expect_err("not a choice");
        assert_eq!(err.code, "VALIDATION_ERROR", "{refused}");
        assert!(err.field_errors.is_some_and(|fields| fields.contains_key("days")), "{refused}");
    }
    assert!(read_file(world.config.path()).get("passphrasePeriod").is_none());

    for chosen in [Some(1), Some(3), Some(7), Some(14), Some(30), None] {
        let status = choose(chosen).unwrap();
        assert_eq!(status.passphrase_period_days, chosen);
        let file = read_file(world.config.path());
        assert_eq!(file["passphrasePeriod"]["days"].as_u64(), chosen.map(u64::from), "{file}");
    }
    assert_eq!(written(), before, "the database was written to");

    let stale = SessionId::from_request(id.get() + 100).unwrap();
    let err = ops::update_passphrase_period(&world.session, stale, &world.machine, Some(7))
        .expect_err("not the open session");
    assert_eq!(err.code, "DATABASE_CLOSED");
    assert!(read_file(world.config.path()).get("passphrasePeriod").is_none());
}

/// 044 US3-1 to US3-3, FR-009; 044 contracts/tauri-commands.md "Changed
/// responses".
#[test]
fn the_chooser_and_the_open_database_report_when_the_passphrase_runs_out() {
    let mut world = World::new();
    world.create("Main");
    let (path, id) = (world.path("Main"), world.database_id());
    let terms = |world: &World| {
        let status = ops::database_status(&world.session, &world.machine).unwrap();
        let chooser =
            ops::chooser_state(&world.session, &world.machine, None, None, &Reach::Unconfined);
        assert_eq!(chooser.recent[0].passphrase_term, status.passphrase_term);
        (status.passphrase_period_days, status.passphrase_term)
    };

    world.machine.set_passphrase_saved(&path, &id, true);
    assert_eq!(terms(&world), (None, None), "Never");

    let then = world.age(Some(7), days(3));
    let (period, running) = terms(&world);
    let running = running.expect("a term");
    assert_eq!(period, Some(7));
    assert_eq!((at(&running.until), running.run_out), (at(&then) + days(7), false));
    assert_eq!(running.days, 7);

    let then = world.age(Some(7), days(8));
    let run_out = terms(&world).1.expect("a term");
    assert_eq!((at(&run_out.until), run_out.run_out), (at(&then) + days(7), true));

    world.machine.clear_passphrase_saved(&id);
    assert_eq!(terms(&world), (Some(7), None), "nothing saved");
}

/// Opening with a saved passphrase, against keyring-core's in-memory store.
#[cfg(feature = "mock-keyring")]
mod with_keyring {
    use super::*;

    use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
    use crate::support::TEST_PASSPHRASE;
    use crate::upgrade_test::{self, Older, STEP_A};

    use hoplodex_lib::commands::CommandError;
    use hoplodex_lib::commands::backups::ops as backups_ops;
    use hoplodex_lib::commands::databases::ops::Unlock;
    use hoplodex_lib::commands::import_database::ops as import_db;
    use hoplodex_lib::commands::restore::ops as restore;
    use hoplodex_lib::models::database::DatabaseStatus;
    use hoplodex_lib::services::passphrase::Passphrase;
    use hoplodex_lib::session::scoped::Target;

    const WEEK_REASON: &str = "This computer asks for a saved passphrase again after 1 week.";
    const NEW_PASSPHRASE: &str = "a much longer passphrase of several words";
    const WRONG: &str = "not the passphrase at all";

    /// What the keyring holds for `database_id`.
    fn stored(database_id: &str) -> Option<String> {
        keyring().load(database_id).map(|saved| saved.as_str().to_owned())
    }

    /// Saves the open database's passphrase, as Database settings does.
    fn save(world: &World) {
        ops::save_passphrase(
            &world.session,
            world.id(),
            &world.machine,
            world.scratch.path(),
            &passphrase(),
        )
        .unwrap();
    }

    /// Creates `name` with its passphrase saved, and closes it.
    fn create_saved(world: &World, name: &str) -> String {
        world.create(name);
        let id = world.database_id();
        save(world);
        world.close();
        id
    }

    /// What the page's Open does on a card with a saved passphrase, with
    /// `script` answering any dialog.
    fn open_saved(
        world: &World,
        name: &str,
        script: &Arc<Scripted>,
    ) -> Result<DatabaseStatus, CommandError> {
        ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(script)),
            &world.path_text(name),
            true,
            false,
            false,
        )
    }

    fn answering(typed: &'static str) -> Arc<Scripted> {
        Scripted::answering([Some((typed, None))])
    }

    fn canceling() -> Arc<Scripted> {
        Scripted::answering([None])
    }

    /// Opens with no dialog, or panics.
    #[track_caller]
    fn opens_unasked(world: &World, name: &str) -> DatabaseStatus {
        let script = canceling();
        let opened = open_saved(world, name, &script);
        assert!(script.asked().is_empty(), "a dialog asked: {:?}", script.asked()[0].message);
        opened.unwrap()
    }

    /// The dialog asks, giving `reason` first, and is canceled.
    #[track_caller]
    fn asks(world: &World, name: &str, reason: &str) -> CommandError {
        let script = canceling();
        let err = match open_saved(world, name, &script) {
            Ok(_) => panic!("it opened without asking"),
            Err(err) => err,
        };
        let asked = script.asked();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].message.starts_with(reason), "{}", asked[0].message);
        err
    }

    /// 044 US1-1.
    #[test]
    fn within_the_period_the_saved_passphrase_opens_it_and_the_date_stays() {
        let mut world = World::new();
        create_saved(&world, "Main");
        let then = world.age(Some(7), days(3));

        opens_unasked(&world, "Main");

        assert_eq!(world.saved_at("Main"), Some(then));
    }

    /// 044 US1-2, US1-11, FR-003, FR-008.
    #[test]
    fn once_run_out_the_dialog_asks_saying_why_and_the_saved_passphrase_is_refused() {
        let mut world = World::new();
        create_saved(&world, "Main");
        for (period, words) in
            [(1, "1 day"), (3, "3 days"), (7, "1 week"), (14, "2 weeks"), (30, "1 month")]
        {
            world.age(Some(period), days(i64::from(period) + 1));

            let err = asks(
                &world,
                "Main",
                &format!("This computer asks for a saved passphrase again after {words}."),
            );

            assert_eq!(err.code, "PASSPHRASE_CANCELED", "{words}");
            let failed = err.details.as_deref().and_then(|d| d["savedPassphraseFailed"].as_bool());
            assert_ne!(failed, Some(true), "{words}");
            assert!(!world.session.is_open(), "{words}");
        }

        let direct = ops::open_database(
            &world.session,
            &world.machine,
            &world.path_text("Main"),
            Unlock::Saved,
            false,
            &Reach::Unconfined,
        );
        assert!(direct.is_err(), "the run-out saved passphrase opened it");
        assert!(!world.session.is_open());

        // The run-out card's "Open…" sends no `use_saved`, and still says why.
        world.age(Some(7), days(8));
        let script = canceling();
        let plain = ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            &world.path_text("Main"),
            false,
            false,
            false,
        );
        assert!(plain.is_err());
        let message = script.asked()[0].message.clone();
        assert!(message.starts_with(WEEK_REASON), "without use_saved: {message}");

        // The clock set back: every start is two days ahead.
        world.age(Some(7), -days(2));
        asks(&world, "Main", WEEK_REASON);
    }

    /// 044 US1-3, FR-011.
    #[test]
    fn typing_it_starts_a_new_period_with_nothing_else_to_do() {
        let mut world = World::new();
        let id = create_saved(&world, "Main");
        world.age(Some(7), days(8));
        let script = answering(TEST_PASSPHRASE);

        open_saved(&world, "Main", &script).unwrap();

        assert_eq!(script.asked().len(), 1, "it was asked for");
        assert_about(&world.saved_at("Main").expect("a date"), Timestamp::now());
        world.close();
        let status = opens_unasked(&world, "Main");
        assert_eq!(status.passphrase_period_days, Some(7));
        assert!(status.passphrase_saved);
        assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
    }

    /// 044 US1-4.
    #[test]
    fn a_wrong_passphrase_then_cancel_changes_nothing() {
        let mut world = World::new();
        let id = create_saved(&world, "Main");
        let then = world.age(Some(7), days(8));
        let script = Scripted::answering([Some((WRONG, None)), None]);

        assert!(open_saved(&world, "Main", &script).is_err());

        assert_eq!(script.asked().len(), 1);
        assert!(!world.session.is_open());
        assert_eq!(stored(&id).as_deref(), Some(TEST_PASSPHRASE));
        assert_eq!(world.saved_at("Main"), Some(then));
        assert!(world.machine.recent_entry(&world.path("Main")).unwrap().passphrase_saved);
    }

    /// 044 US1-5, FR-008: importing from it.
    #[test]
    fn importing_from_a_run_out_database_asks_saying_why_and_moves_no_date() {
        let mut world = World::new();
        create_saved(&world, "Other");
        world.create("Main");
        let then = world.age(Some(7), days(8));
        let script = answering(TEST_PASSPHRASE);

        import_db::open_import_source(
            &world.session,
            world.id(),
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            world.scratch.path(),
            &world.path_text("Other"),
        )
        .unwrap();

        let asked = script.asked();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].message.starts_with(WEEK_REASON), "{}", asked[0].message);
        assert_eq!(world.saved_at("Other"), Some(then));
    }

    /// 044 FR-008: a dialog asking for another reason says nothing of the period.
    #[test]
    fn a_dialog_asking_for_another_reason_does_not_mention_the_period() {
        const PERIOD_WORDS: &str = "asks for a saved passphrase again";
        let mut world = World::new();
        world.create("Other");
        world.close();
        world.create("Main");
        world.age(Some(7), days(8));
        let script = answering(TEST_PASSPHRASE);

        import_db::open_import_source(
            &world.session,
            world.id(),
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            world.scratch.path(),
            &world.path_text("Other"),
        )
        .unwrap();

        let message = script.asked()[0].message.clone();
        assert!(!message.contains(PERIOD_WORDS), "importing: {message}");
        world.close();

        // Nothing is saved for it, so its card sends no `use_saved`.
        let script = canceling();
        let opened = ops::open_database_requested(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            &world.path_text("Other"),
            false,
            false,
            false,
        );
        assert!(opened.is_err());
        let message = script.asked()[0].message.clone();
        assert!(!message.contains(PERIOD_WORDS), "opening: {message}");
    }

    /// 044 US1-5, FR-008: restoring records from a backup.
    #[test]
    fn restoring_records_of_a_run_out_database_asks_saying_why_and_moves_no_date() {
        let mut world = World::new();
        world.create("Main");
        world
            .session
            .write(world.id(), |conn| {
                hoplodex_lib::commands::firearms::ops::create_firearm(
                    conn,
                    &support::firearm("Colt", "Python", "A1"),
                    false,
                    None,
                )
                .map(|_| ())
            })
            .unwrap();
        world.close();
        lifecycle::open(&world.session, &world.machine, &world.path("Main"), &passphrase(), false)
            .unwrap();
        save(&world);
        let backups =
            backups_ops::list_backups(&world.session, &world.machine, Target::Open(world.id()))
                .unwrap()
                .backups;
        let then = world.age(Some(7), days(8));
        let script = answering(TEST_PASSPHRASE);

        restore::open_restore_source(
            &world.session,
            world.id(),
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            world.scratch.path(),
            &backups[0].path,
        )
        .unwrap();

        let asked = script.asked();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].message.starts_with(WEEK_REASON), "{}", asked[0].message);
        assert_eq!(world.saved_at("Main"), Some(then));
    }

    /// 044 US1-6, FR-007.
    #[test]
    fn running_out_while_open_changes_nothing_until_the_next_open() {
        let mut world = World::new();
        world.create("Main");
        save(&world);
        world.age(Some(7), days(8));

        ops::note_activity(&world.session);
        assert!(!lifecycle::idle_tick(&world.session, &world.machine));
        assert!(world.session.is_open());

        lifecycle::lock_with_staged(&world.session, &world.machine, CloseReason::LockedByUser)
            .unwrap();
        asks(&world, "Main", WEEK_REASON);
    }

    /// 044 US2-5, SC-002.
    #[test]
    fn with_never_a_passphrase_typed_long_ago_opens_it() {
        let mut world = World::new();
        create_saved(&world, "Main");
        world.age(None, days(800));

        opens_unasked(&world, "Main");
    }

    /// 044 US1-10, US3-5.
    #[test]
    fn changing_the_passphrase_and_remember_each_start_a_new_period() {
        let mut world = World::new();
        world.create("Main");
        save(&world);
        world.age(Some(7), days(8));
        backups_ops::change_passphrase(
            &world.session,
            world.id(),
            &world.machine,
            world.scratch.path(),
            &passphrase(),
            &Passphrase::from_input(NEW_PASSPHRASE.to_owned()),
        )
        .unwrap();
        assert_about(&world.saved_at("Main").expect("a date"), Timestamp::now());
        world.close();
        opens_unasked(&world, "Main");

        ops::forget_saved_passphrase(&world.session, &world.machine, Target::Open(world.id()))
            .unwrap();
        world.age(Some(7), days(8));
        let script = answering(NEW_PASSPHRASE);
        ops::save_passphrase_typed(
            &world.session,
            world.id(),
            &world.machine,
            world.scratch.path(),
            &ScriptedDialog(Arc::clone(&script)),
        )
        .unwrap();

        const LOCKING: &str = "For 1 week after it is typed, locking will not need the \
             passphrase on this computer, though it still clears the collection from memory, \
             deletes opened document copies, and releases the database for other computers.";
        let message = &script.asked()[0].message;
        assert!(message.contains(LOCKING), "{message}");
        assert!(!message.contains("Locking will no longer need"), "{message}");
        assert_about(&world.saved_at("Main").expect("a date"), Timestamp::now());
        world.close();
        opens_unasked(&world, "Main");

        // "Remember on this computer", ticked on the card, says the same.
        world.close();
        let script = canceling();
        let _ = ops::open_database_typed(
            &world.session,
            &world.machine,
            &ScriptedDialog(Arc::clone(&script)),
            &world.path_text("Main"),
            true,
            false,
        );
        let message = &script.asked()[0].message;
        assert!(message.contains(LOCKING), "{message}");
    }

    /// 044 US2-4, FR-013.
    #[test]
    fn a_longer_period_or_never_lets_a_run_out_passphrase_open_it_again() {
        let mut world = World::new();
        create_saved(&world, "Main");
        world.create("Second");
        world.close();

        for (ran_out, longer) in [(days(8), Some(14)), (days(40), None)] {
            world.age(Some(1), ran_out);
            lifecycle::open(
                &world.session,
                &world.machine,
                &world.path("Second"),
                &passphrase(),
                false,
            )
            .unwrap();
            asks(&world, "Main", "This computer asks for a saved passphrase again after 1 day.");

            ops::update_passphrase_period(&world.session, world.id(), &world.machine, longer)
                .unwrap();

            opens_unasked(&world, "Main");
            world.close();
        }
    }

    /// 044 US1-13.
    #[test]
    fn a_run_out_database_that_needs_an_upgrade_starts_a_new_period_only_once_upgraded() {
        let mut world =
            upgrade_test::World::with_machine(|machine| machine.with_keyring(keyring()));
        world.older_database(Older::default());
        let path = world.path();
        let id = world.machine.recent_entry(&path).unwrap().database_id.unwrap();
        keyring().save(&id, &passphrase()).unwrap();
        world.machine.set_passphrase_saved(&path, &id, true);
        let then = age(world.config.path(), Some(7), days(8));
        world.machine = Arc::new(load(&world.config).with_keyring(keyring()));
        world.clock.set(&now_with_offset());
        let _scope = world.steps(&[STEP_A]);
        let open = |world: &upgrade_test::World| {
            let script = answering(TEST_PASSPHRASE);
            let opened = ops::open_database_requested(
                &world.session,
                &world.machine,
                &ScriptedDialog(Arc::clone(&script)),
                path.to_str().unwrap(),
                true,
                false,
                false,
            );
            assert_eq!(script.asked().len(), 1, "it was not asked for");
            let refused = opened.expect_err("an older database must ask first");
            assert_eq!(refused.code, "UPGRADE_NEEDED");
            let message = script.asked()[0].message.clone();
            assert!(message.starts_with(WEEK_REASON), "{message}");
            refused.awaiting_id().unwrap().get()
        };

        let awaiting = open(&world);
        assert_eq!(saved_at(world.config.path(), &path), Some(then.clone()));
        world.cancel(awaiting);
        assert_eq!(saved_at(world.config.path(), &path), Some(then.clone()), "canceled");

        let awaiting = open(&world);
        world.upgrade(awaiting, None).unwrap();

        assert_about(&saved_at(world.config.path(), &path).expect("a date"), Timestamp::now());
    }
}
