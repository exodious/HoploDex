//! What a lock does to the backups open for restoring (031 FR-006, FR-029,
//! US3-5; 031 research.md §7): whatever ends the session, or a screen lock or
//! sleep that leaves the database open, closes every source, and a lock that
//! comes while a backup is being opened keeps it from being installed.
//! `restore_apply_test` adds the lock during an apply.

use crate::support;

use std::sync::Arc;

use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput, OperationKind};
use hoplodex_lib::session::lifecycle;
use support::TEST_PASSPHRASE;

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::restore_sources_test::World;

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
