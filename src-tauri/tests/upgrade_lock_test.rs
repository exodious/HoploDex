//! A screen lock while a database is upgraded is decided by this computer's
//! settings alone (043 FR-007, US4-5), on the world `upgrade_test` builds.

use crate::support::{TEST_PASSPHRASE, passphrase};
use crate::upgrade_test::{Older, STEP_A, World, as_json, marker_of};

use hoplodex_lib::commands::databases::ops::{self as databases, Unlock};
use hoplodex_lib::db::upgrade::testing::Point;
#[cfg(feature = "mock-keyring")]
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{lifecycle, upgrade};
use serde_json::json;

/// 043 FR-007, US4-5: a screen lock that comes while the database is upgraded is
/// decided by this computer's choice alone: nothing is read from the database
/// being upgraded, whatever layout it had.
#[test]
fn a_screen_lock_during_the_upgrade_follows_this_computers_choice() {
    for on in [true, false] {
        let label = format!("this computer's choice {}", if on { "on" } else { "off" });
        let world = World::new();
        world.older_database(Older::default());
        world.machine.set_lock_settings(hoplodex_lib::models::database::LockSettings {
            idle_minutes: 10,
            on_screen_lock: on,
        });
        let (session, machine) = (world.session.clone(), world.machine.clone());
        let _scope = world
            .steps(&[STEP_A])
            .at_point(Point::BeforeInstall, move |_| lifecycle::screen_locked(&session, &machine));
        let id = world.waiting();

        let result = world.upgrade(id, None);

        if on {
            let stopped = result.expect_err(&label);
            assert_eq!(stopped.code, "OPERATION_STOPPED", "{label}: {stopped:?}");
            assert!(!world.session.is_open(), "{label}: the database ends locked");
            assert_eq!(marker_of(&world.closed()), None, "{label}: no computer has it open");
        } else {
            let status = result.unwrap_or_else(|err| panic!("{label}: {err:?}"));
            assert!(as_json(&status)["notes"]["upgraded"].is_object(), "{label}");
            assert!(world.session.is_open(), "{label}");
        }
    }
}

/// Opens the older database asking to have the passphrase remembered, and
/// returns what waits for the upgrade question.
fn waiting_to_remember(world: &World) -> u64 {
    databases::open_database(
        &world.session,
        &world.machine,
        world.path().to_str().unwrap(),
        Unlock::Typed { passphrase: &passphrase(), remember: true },
        false,
        &Reach::Unconfined,
    )
    .expect_err("an older database must ask first")
    .awaiting_id()
    .expect("the refusal names what waits")
    .get()
}

/// 003 FR-017, FR-018: the passphrase to remember is handed over to be saved
/// though a sleep locks the upgraded database as soon as it is installed. No
/// keyring is needed, so this runs in every test run.
#[test]
fn a_sleep_that_locks_the_upgraded_database_still_saves_the_passphrase() {
    let world = World::new();
    world.older_database(Older::default());
    let (session, machine) = (world.session.clone(), world.machine.clone());
    let _scope = world
        .steps(&[STEP_A])
        .at_point(Point::BeforeInstall, move |_| lifecycle::will_sleep(&session, &machine));
    let id = waiting_to_remember(&world);
    let mut saved = Vec::new();

    let stopped =
        upgrade::upgrade_database(&world.session, &world.machine, id, None, |path, _, typed| {
            saved.push((path.to_owned(), typed.as_str().to_owned()))
        })
        .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    assert!(!world.session.is_open(), "the database ends locked");
    assert_eq!(saved, [(world.path(), TEST_PASSPHRASE.to_owned())]);
}

/// 003 FR-017, FR-018: the same, down to the keyring entry.
#[cfg(feature = "mock-keyring")]
#[test]
fn a_remembered_passphrase_is_saved_when_a_sleep_locks_the_upgraded_database() {
    let world = World::with_machine(|machine| machine.with_keyring(Keyring::mock(None)));
    world.older_database(Older::default());
    let (session, machine) = (world.session.clone(), world.machine.clone());
    let _scope = world
        .steps(&[STEP_A])
        .at_point(Point::BeforeInstall, move |_| lifecycle::will_sleep(&session, &machine));
    let id = waiting_to_remember(&world);

    let stopped = world.upgrade(id, None).unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    assert!(!world.session.is_open(), "the database ends locked");
    let entry = world.machine.recent_entry(&world.path()).expect("the database is listed");
    assert!(entry.passphrase_saved);
    let saved = world.machine.keyring().load(&entry.database_id.unwrap()).expect("saved");
    assert_eq!(saved.as_str(), TEST_PASSPHRASE);
}

/// 003 FR-018, FR-033: a sleep that comes before the upgraded database is
/// installed locks it before the passphrase is handed over to be saved.
#[test]
fn an_upgrade_locks_before_the_passphrase_is_saved() {
    let world = World::new();
    world.older_database(Older::default());
    let (session, machine) = (world.session.clone(), world.machine.clone());
    let _scope = world
        .steps(&[STEP_A])
        .at_point(Point::BeforeInstall, move |_| lifecycle::will_sleep(&session, &machine));
    let id = waiting_to_remember(&world);
    let mut saves = Vec::new();

    let stopped =
        upgrade::upgrade_database(&world.session, &world.machine, id, None, |path, _, typed| {
            saves.push((world.session.is_open(), path.to_owned(), typed.as_str().to_owned()))
        })
        .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    assert_eq!(
        saves,
        [(false, world.path(), TEST_PASSPHRASE.to_owned())],
        "saved once, with nothing open"
    );
}

/// 003 FR-033, FR-037: a sleep while the keyring asks locks the upgraded
/// database at once, and the upgrade still ends as a stopped one.
#[test]
fn a_sleep_while_the_keyring_asks_after_an_upgrade_locks_it() {
    let world = World::new();
    world.older_database(Older::default());
    let _scope = world.steps(&[STEP_A]);
    let id = waiting_to_remember(&world);

    let result = upgrade::upgrade_database(&world.session, &world.machine, id, None, |_, _, _| {
        lifecycle::will_sleep(&world.session, &world.machine)
    });

    let stopped = result.expect_err("a sleep while the keyring asks must stop the upgrade");
    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    assert!(!world.session.is_open(), "the database ends locked");
    assert_eq!(marker_of(&world.closed()), None, "no computer has it open");
}
