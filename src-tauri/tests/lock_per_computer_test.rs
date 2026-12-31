//! Locking is a setting of this computer (043): the lock settings live in this
//! computer's `machine.json`, once, for every database opened on it (043 FR-001).
//! A computer that has chosen nothing locks at the defaults: 10 minutes without
//! use, at sleep, and when the screen locks. Real SQLCipher files in temp
//! directories, on the world `lock_test` builds.

use crate::lock_test::{World, join, replacing, restore_open, screen_lock};
use crate::support::{self, TEST_PASSPHRASE, TestDb, passphrase};

use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::{
    CloseReason, LockSettings, LockSettingsInput, validate_lock_settings_input,
};
use hoplodex_lib::services::backups;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::lifecycle;
use serde_json::json;

fn this_computer(world: &World, idle_minutes: i64, on_screen_lock: bool) {
    world.machine.set_lock_settings(LockSettings { idle_minutes, on_screen_lock });
}

/// 043 US1-1, SC-001.
#[test]
fn a_computer_that_chose_nothing_locks_after_ten_minutes_without_use() {
    let world = World::new();
    world.create();
    world.note_activity();

    world.minutes(9);
    world.seconds(59);
    assert!(!world.tick());
    world.seconds(1);

    assert!(world.tick());
    assert_eq!(world.closed_reasons(), vec![json!("idle")]);
    assert!(world.notices().contains(&json!({
        "kind": "closed",
        "reason": "idle",
        "databasePath": world.path_text(),
        "idleMinutes": 10,
    })));
}

/// 043 US1-2, FR-005: no setting stops the lock at sleep, and a sleep the app
/// wasn't told of is found on waking.
#[test]
fn a_sleep_always_locks_an_open_database() {
    let world = World::new();
    world.create();
    lifecycle::will_sleep(&world.session, &world.machine);
    assert!(!world.session.is_open());
    assert_eq!(world.closed_reasons(), vec![json!("sleep")]);

    let woken = World::new();
    woken.create();
    lifecycle::finish_on_wake(&woken.session, &woken.machine);
    assert!(!woken.session.is_open());
    assert_eq!(woken.closed_reasons(), vec![json!("sleep")]);
}

/// 043 US1-3, FR-006: on by default, a normal close with a backup if one is due.
#[test]
fn a_screen_lock_locks_by_default_as_a_normal_close() {
    let world = World::new();
    world.create();
    world.change();

    lifecycle::screen_locked(&world.session, &world.machine);

    assert!(!world.session.is_open());
    assert_eq!(world.closed_reasons(), vec![json!("screenLocked")]);
    let (_, changes_waiting, _) = world.closed_file();
    assert!(!changes_waiting, "a due backup was made");
}

/// 043 FR-006: still switchable.
#[test]
fn with_the_screen_lock_choice_off_a_screen_lock_changes_nothing() {
    let world = World::new();
    world.create();
    this_computer(&world, 10, false);

    lifecycle::screen_locked(&world.session, &world.machine);

    assert!(world.session.is_open());
    assert!(world.closed_reasons().is_empty());
}

/// 043 FR-011, US2-2: the six times, and no other number, with the field's message.
#[test]
fn the_idle_time_is_one_of_six_and_any_other_number_is_refused() {
    let input = |idle_minutes| LockSettingsInput { idle_minutes, on_screen_lock: true };
    for minutes in [1, 2, 5, 10, 15, 30] {
        validate_lock_settings_input(&input(minutes)).unwrap();
    }
    let world = World::new();
    world.create();
    for minutes in [-1, 0, 3, 7, 31, 45, 60, 120, 240, 241] {
        let refused = validate_lock_settings_input(&input(minutes)).unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR", "{minutes}");
        let fields = refused.field_errors.unwrap();
        assert_eq!(fields["idleMinutes"], "Choose one of the listed times.", "{minutes}");

        let refused = databases::update_lock_settings(
            &world.session,
            world.session.current_id(),
            &world.machine,
            &input(minutes),
        )
        .unwrap_err();
        assert_eq!(refused.code, "VALIDATION_ERROR", "{minutes}");
        assert_eq!(world.machine.lock_settings().idle_minutes, 10, "{minutes}: nothing was stored");
    }
}

/// 043 FR-001, FR-010, SC-004: the command writes this computer's file and
/// nothing in the database, so it makes no backup due.
#[test]
fn saving_the_lock_settings_writes_this_computers_file_and_not_the_database() {
    let world = World::new();
    world.create();
    let settings_row = |world: &World| -> Vec<String> {
        world
            .session
            .read(world.session.current_id(), |conn| {
                conn.query_row(
                    "SELECT backups_enabled, backup_keep_count, backup_location,
                            value_review_months, verification_review_months,
                            coalesce(photo_size, ''), coalesce(photo_details, '')
                     FROM collection_settings",
                    [],
                    |row| {
                        (0..7)
                            .map(|i| {
                                row.get::<_, rusqlite::types::Value>(i)
                                    .map(|value| format!("{value:?}"))
                            })
                            .collect()
                    },
                )
                .map_err(CommandError::from_db)
            })
            .unwrap()
    };
    let clear_due = |world: &World| {
        world
            .session
            .write(world.session.current_id(), |conn| {
                conn.execute("UPDATE app_state SET changes_waiting = 0", []).unwrap();
                Ok(())
            })
            .unwrap()
    };
    let due = |world: &World| -> bool {
        world
            .session
            .read(world.session.current_id(), |conn| {
                conn.query_row("SELECT changes_waiting FROM app_state", [], |row| row.get(0))
                    .map_err(CommandError::from_db)
            })
            .unwrap()
    };
    clear_due(&world);
    let before = settings_row(&world);

    let saved = databases::update_lock_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 2, on_screen_lock: false },
    )
    .unwrap();

    assert_eq!((saved.lock.idle_minutes, saved.lock.on_screen_lock), (2, false));
    assert_eq!(
        world.machine.lock_settings(),
        LockSettings { idle_minutes: 2, on_screen_lock: false }
    );
    let reloaded = MachineSettings::load(world.config.path()).unwrap();
    assert_eq!(reloaded.lock_settings(), LockSettings { idle_minutes: 2, on_screen_lock: false });
    assert_eq!(settings_row(&world), before, "the collection's settings are as they were");
    assert!(!due(&world), "changing a lock setting makes no backup due");
}

/// 043 US2-3: the new time applies at once, the idle time starting again.
#[test]
fn saving_the_lock_settings_starts_the_idle_time_again_on_this_computer() {
    let world = World::new();
    world.create();

    world.minutes(9);
    this_computer(&world, 10, true);
    databases::update_lock_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 10, on_screen_lock: true },
    )
    .unwrap();
    world.minutes(9);
    assert!(!world.tick());
    databases::update_lock_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 1, on_screen_lock: true },
    )
    .unwrap();
    world.minutes(1);
    assert!(world.tick(), "the new time applies at once");
}

/// 043 US2-5, FR-001: one setting for every database opened here.
#[test]
fn the_same_lock_settings_apply_to_every_database_opened_on_this_computer() {
    let world = World::new();
    world.create();
    databases::update_lock_settings(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &LockSettingsInput { idle_minutes: 2, on_screen_lock: false },
    )
    .unwrap();
    let other = world.dir.path().join("Other.hoplodex");

    lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
    world.minutes(1);
    assert!(!world.tick());
    world.minutes(1);
    assert!(world.tick(), "the second database locks at the same 2 minutes");

    world.open();
    world.minutes(2);
    assert!(world.tick(), "and so does the first, opened again");
    let idle = world.closed_reasons().into_iter().filter(|reason| *reason == json!("idle"));
    assert_eq!(idle.count(), 2);
    let status = {
        world.open();
        databases::database_status(&world.session, &world.machine).unwrap()
    };
    assert_eq!(
        (status.settings.lock.idle_minutes, status.settings.lock.on_screen_lock),
        (2, false)
    );
}

/// "Mine" with a change, closed with a backup made of it, then opened again
/// with a change of its own. Returns the backup's path.
fn backed_up(world: &World) -> String {
    world.create();
    world.change();
    lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    )
    .unwrap();
    // The backup before restoring is named for its own minute.
    world.minutes(60);
    world.open();
    world.change();
    backups::list(&world.backup_folder(), &world.database_id()).unwrap().remove(0).path
}

/// 043 FR-008, US4-4, Edge Cases: a screen lock as a restore replaces the open
/// database's file is decided by this computer's choice alone, which the restore can't
/// change; before, the settings of the backup and of the database it replaced
/// were both asked.
#[test]
fn a_screen_lock_during_a_restore_follows_this_computers_choice() {
    for on in [true, false] {
        let label = format!("this computer's choice {}", if on { "on" } else { "off" });
        let world = Arc::new(World::new());
        let backup = backed_up(&world);
        this_computer(&world, 10, on);
        let (_scope, locker) = world.lock_at_point(
            testing::scope(world.dir.path()),
            Point::BeforeReplace,
            screen_lock(),
        );

        let restored = restore_open(&world, &backup);
        join(&world, &locker);
        world.events.on_event(|_, _| {});

        if on {
            world.assert_locked_at_once(restored, "screenLocked", &label);
            world.open();
            assert_eq!(world.firearm_count(), 1, "{label}: the restore stands");
        } else {
            restored.unwrap_or_else(|err| panic!("{label}: {err:?}"));
            assert!(world.session.is_open(), "{label}");
            assert_eq!(world.firearm_count(), 1, "{label}");
        }
        assert_eq!(
            world.machine.lock_settings().on_screen_lock,
            on,
            "{label}: the restore changed nothing"
        );
    }
}

/// 043 FR-005: a sleep during a restore locks, whatever this computer chose:
/// nothing can turn the lock at sleep off. It stops the restore, as it always
/// did with the idle lock on, and leaves the file as it was.
#[test]
fn a_sleep_during_a_restore_always_locks_the_restored_database() {
    let world = Arc::new(World::new());
    let backup = backed_up(&world);
    this_computer(&world, 30, false);
    let locker = world.sleep_at("restore:progress", replacing);

    let restored = restore_open(&world, &backup);
    join(&world, &locker);
    world.events.on_event(|_, _| {});

    assert_eq!(restored.unwrap_err().code, "OPERATION_STOPPED");
    assert!(!world.session.is_open());
    assert!(world.notices().contains(&world.locked_notice("sleep")));
    world.open();
    assert_eq!(world.firearm_count(), 2, "the restore wasn't applied");
}

/// 043 FR-008: a restore doesn't change how this computer locks.
#[test]
fn a_restored_backup_leaves_this_computers_lock_settings_as_they_were() {
    let world = World::new();
    let backup = backed_up(&world);
    this_computer(&world, 5, false);

    restore_open(&world, &backup).unwrap();

    assert_eq!(
        world.machine.lock_settings(),
        LockSettings { idle_minutes: 5, on_screen_lock: false }
    );
    let status = databases::database_status(&world.session, &world.machine).unwrap();
    assert_eq!(
        (status.settings.lock.idle_minutes, status.settings.lock.on_screen_lock),
        (5, false)
    );
    world.minutes(5);
    assert!(world.tick(), "the restored database locks at this computer's time");
}

/// 043 FR-008: a screen lock while a database is opened, here as another closes
/// for the switch, is decided by this computer's choice.
#[test]
fn a_screen_lock_during_an_open_follows_this_computers_choice() {
    for on in [true, false] {
        let label = format!("this computer's choice {}", if on { "on" } else { "off" });
        let world = Arc::new(World::new());
        world.create();
        lifecycle::close_normal(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        )
        .unwrap();
        let other = world.dir.path().join("Other.hoplodex");
        lifecycle::create(&world.session, &world.machine, &other, &passphrase()).unwrap();
        this_computer(&world, 10, on);
        let locker = world.lock_at(
            "session:closing",
            |payload| payload["reason"] == "switched",
            screen_lock(),
        );

        let opened = world.open_with(TEST_PASSPHRASE);
        join(&world, &locker);
        world.events.on_event(|_, _| {});

        if on {
            world.assert_locked_at_once(opened, "screenLocked", &label);
        } else {
            opened.unwrap_or_else(|err| panic!("{label}: {err:?}"));
            assert!(world.session.is_open(), "{label}");
        }
    }
}

/// 043 FR-015, US4-2: a database made by this version has no lock settings of
/// its own: this computer decides how it locks.
#[test]
fn a_new_database_has_no_lock_columns_in_its_settings() {
    let db = TestDb::new();

    let columns: Vec<String> = db
        .conn
        .prepare("SELECT name FROM pragma_table_info('collection_settings')")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();

    assert!(columns.iter().all(|column| !column.contains("lock")), "{columns:?}");
    assert!(columns.contains(&"backup_location".to_owned()), "{columns:?}");
    let rows: i64 =
        db.conn.query_row("SELECT count(*) FROM collection_settings", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
}
