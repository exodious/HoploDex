//! A screen lock while a database is upgraded is decided by this computer's
//! settings alone (043 FR-007, US4-5), on the world `upgrade_test` builds.

#[cfg(feature = "mock-keyring")]
use crate::support::{TEST_PASSPHRASE, passphrase};
use crate::upgrade_test::{Older, STEP_A, World, as_json, marker_of};

#[cfg(feature = "mock-keyring")]
use hoplodex_lib::commands::databases::ops::{self as databases, Unlock};
use hoplodex_lib::db::upgrade::testing::Point;
#[cfg(feature = "mock-keyring")]
use hoplodex_lib::services::keyring::Keyring;
#[cfg(feature = "mock-keyring")]
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::lifecycle;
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

/// 003 FR-017, FR-018: a passphrase the user asked to have remembered is saved
/// though a sleep locks the upgraded database as soon as it is installed.
#[cfg(feature = "mock-keyring")]
#[test]
fn a_remembered_passphrase_is_saved_when_a_sleep_locks_the_upgraded_database() {
    let world = World::with_machine(|machine| machine.with_keyring(Keyring::mock(None)));
    world.older_database(Older::default());
    let (session, machine) = (world.session.clone(), world.machine.clone());
    let _scope = world
        .steps(&[STEP_A])
        .at_point(Point::BeforeInstall, move |_| lifecycle::will_sleep(&session, &machine));
    let id = databases::open_database(
        &world.session,
        &world.machine,
        world.path().to_str().unwrap(),
        Unlock::Typed { passphrase: &passphrase(), remember: true },
        false,
        &Reach::Unconfined,
    )
    .expect_err("an older database must ask first")
    .awaiting_id()
    .expect("the refusal names what waits");

    let stopped = world.upgrade(id.get(), None).unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED", "{stopped:?}");
    assert!(!world.session.is_open(), "the database ends locked");
    let entry = world.machine.recent_entry(&world.path()).expect("the database is listed");
    assert!(entry.passphrase_saved);
    let saved = world.machine.keyring().load(&entry.database_id.unwrap()).expect("saved");
    assert_eq!(saved.as_str(), TEST_PASSPHRASE);
}
