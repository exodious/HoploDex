//! What a lock does to another database open as a source (032 FR-005, FR-016;
//! 032 research.md §7): whatever ends the session, or a screen lock or sleep
//! that leaves the database open, closes every source and its temporary copy,
//! and a lock that comes while one is being opened keeps it from being
//! installed. The shape of 031's `restore_lock_test`, through
//! `open_import_source`; `import_db_apply_test` adds the lock during an apply.

use crate::support;

use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput};
use hoplodex_lib::models::import_database::{How, ImportAnswers, ImportCheck};
use hoplodex_lib::models::restore::Kind;
use hoplodex_lib::session::lifecycle;

use crate::import_db_apply_test::{backup_id, choice};
use crate::import_db_sources_test::{OTHER_PASSPHRASE, Other, open_typed, other_passphrase, seed};
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::restore_sources_test::World;

fn set_locks(world: &World, idle: bool, screen: bool) {
    databases::update_lock_settings(
        &world.session,
        world.id(),
        &world.machine,
        &LockSettingsInput { idle_enabled: idle, idle_minutes: 5, on_screen_lock: screen },
    )
    .unwrap();
}

/// Two other databases open as sources. Their files are made once per world:
/// a second call opens the same two again.
fn with_two_open(world: &World) {
    for name in ["First", "Second"] {
        let path = world.dir.path().join(format!("{name}.hoplodex"));
        let other = if path.exists() {
            Other { path, database_id: String::new() }
        } else {
            Other::empty(world, name)
        };
        open_typed(world, &other);
    }
    assert_eq!(world.source_count(), 2);
}

fn closed_events(world: &World) -> Vec<String> {
    world
        .events
        .payloads("restore_sources:closed")
        .into_iter()
        .map(|payload| payload["reason"].as_str().unwrap().to_owned())
        .collect()
}

// 032 FR-016: a manual lock closes the database, and every source with it.
#[test]
fn a_manual_lock_leaves_no_source_open() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::lock(&world.session, world.id(), &world.machine, CloseReason::LockedByUser, None)
        .unwrap();

    assert!(!world.session.is_open());
    lifecycle::open(&world.session, &world.machine, &world.path(), &support::passphrase(), false)
        .unwrap();
    assert_eq!(world.source_count(), 0, "nothing of the import is left for the next session");
}

// 032 FR-016: an idle lock and a close the same.
#[test]
fn an_idle_lock_and_a_close_leave_no_source_open() {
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

// 032 FR-016: an immediate close, as at a sleep or a shutdown.
#[test]
fn an_immediate_close_leaves_no_source_open() {
    let world = World::new();
    with_two_open(&world);

    lifecycle::close_immediate(&world.session, &world.machine, CloseReason::Sleep);

    assert!(!world.session.is_open());
}

// 032 FR-016: a screen lock and a sleep close the sources even where the
// database's setting keeps it open, and say so.
#[test]
fn a_screen_lock_and_a_sleep_close_the_sources_even_when_the_database_stays_open() {
    let world = World::new();
    set_locks(&world, false, false);
    with_two_open(&world);

    lifecycle::screen_locked(&world.session, &world.machine);
    assert!(world.session.is_open(), "the setting keeps the database open");
    assert_eq!(world.source_count(), 0);

    with_two_open(&world);
    lifecycle::will_sleep(&world.session, &world.machine);
    assert!(world.session.is_open());
    assert_eq!(world.source_count(), 0);
    assert_eq!(closed_events(&world), ["screen-lock", "sleep"]);
    assert!(world.session.wait_restore_drops(std::time::Duration::from_secs(10)));
}

// 032 FR-016: a screen lock while the passphrase is being asked takes the
// dialog down and installs nothing; opening again asks as the first time did.
#[test]
fn a_screen_lock_while_asking_installs_nothing() {
    let world = World::new();
    set_locks(&world, false, false);
    let other = Other::empty(&world, "Asking");
    let script = Scripted::silent();
    let asking = {
        let (session, machine, id) =
            (world.session.clone(), Arc::clone(&world.machine), world.id());
        let (scratch, path) = (world.scratch.path().to_owned(), other.path.clone());
        let dialog = ScriptedDialog(Arc::clone(&script));
        std::thread::spawn(move || {
            import_db::open_import_source(
                &session,
                id,
                &machine,
                &dialog,
                &scratch,
                &path.to_string_lossy(),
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
    let again = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);
    crate::import_db_sources_test::open_import(&world, &other.path, &again).unwrap();
    assert_eq!(again.asked().len(), 1, "it asks again, as the first time did");
}

// 032 FR-016: a lock that lands after the open began but before it registered
// its operation stops the open before it derives a key or reports progress.
#[test]
fn a_lock_before_the_open_registers_stops_it() {
    let world = World::new();
    set_locks(&world, false, false);
    let other = Other::empty(&world, "Racing");
    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);
    let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
    script.then(move || lifecycle::screen_locked(&session, &machine));

    let err = crate::import_db_sources_test::open_import(&world, &other.path, &script).unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELED");
    assert!(world.events.payloads("restore_source:progress").is_empty(), "the open went on");
    assert_eq!(world.source_count(), 0);
}

/// Waits for `done`, failing with `what` after ten seconds.
fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "{what}");
        std::thread::yield_now();
    }
}

/// Runs `check_import` and lands `lock` while it is under way: the check is
/// held at the session's mutex until it has been asked to stop.
fn lock_during_a_check(world: &World, lock: fn(&World)) -> Result<ImportCheck, CommandError> {
    let other = Other::make(world, "Checked", &other_passphrase(), |conn| {
        seed::firearm(conn, "Aaa", "One", "1");
    });
    let source = open_typed(world, &other).source_id;
    let choices = [choice(Kind::Firearm, backup_id(world, source, Kind::Firearm, "Aaa"), How::New)];
    let (held, is_held) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (session, id) = (&world.session, world.id());
    std::thread::scope(|scope| {
        scope.spawn(move || {
            session.inspect(id, |_| {
                held.send(()).unwrap();
                // Bounded, so a failed wait below fails the test rather than hanging it.
                released.recv_timeout(std::time::Duration::from_secs(20)).ok();
                Ok(())
            })
        });
        is_held.recv().unwrap();
        let checking = scope.spawn(|| {
            let answers = ImportAnswers::default();
            import_db::check_import(session, id, source, &choices, &answers)
        });
        wait_for("the check registers no operation", || session.operations().is_running());
        let locking = scope.spawn(|| lock(world));
        wait_for("nothing asks the check to stop", || session.operations().is_canceled());
        // Let the check go on: every lock is waiting for the session by now or soon.
        release.send(()).unwrap();
        locking.join().unwrap();
        checking.join().unwrap()
    })
}

// 003 FR-037, 031 FR-029, 032 FR-016 (code scanning alert 126): every lock,
// sleep and shutdown stops a running check rather than waiting for it.
#[test]
fn a_lock_stops_a_running_check() {
    type Case = (&'static str, bool, bool, fn(&World), bool);
    let manual: fn(&World) = |world| {
        lifecycle::lock(
            &world.session,
            world.id(),
            &world.machine,
            CloseReason::LockedByUser,
            None,
        )
        .unwrap();
    };
    let idle: fn(&World) = |world| {
        lifecycle::lock_with_staged(&world.session, &world.machine, CloseReason::Idle).unwrap();
    };
    let screen: fn(&World) = |world| lifecycle::screen_locked(&world.session, &world.machine);
    let sleep: fn(&World) = |world| lifecycle::will_sleep(&world.session, &world.machine);
    let shutdown: fn(&World) = |world| lifecycle::will_shut_down(&world.session, &world.machine);
    // Name, idle lock on, lock on screen lock, the event, whether it closes the database.
    let cases: [Case; 7] = [
        ("lock now", true, true, manual, true),
        ("idle lock", true, true, idle, true),
        ("screen lock", true, true, screen, true),
        ("screen lock, staying open", true, false, screen, false),
        ("sleep", true, true, sleep, true),
        ("sleep, staying open", false, false, sleep, false),
        ("shutdown", true, true, shutdown, true),
    ];
    for (name, idle_on, screen_on, lock, closes) in cases {
        let world = World::new();
        set_locks(&world, idle_on, screen_on);

        let err = lock_during_a_check(&world, lock).expect_err(name);

        // An immediate close refuses the session before the check reaches it.
        assert!(["OPERATION_STOPPED", "DATABASE_CLOSED"].contains(&err.code.as_str()), "{name}");
        assert_eq!(world.session.is_open(), !closes, "{name}");
        // The chooser says so wherever the lock took the database away.
        let told = world.events.payloads("notice").iter().any(|n| n["operation"] == "checkImport");
        assert_eq!(told, closes, "{name}");
        if closes {
            lifecycle::open(
                &world.session,
                &world.machine,
                &world.path(),
                &support::passphrase(),
                false,
            )
            .unwrap();
        }
        assert_eq!(crate::import_db_apply_test::count(&world, "firearms"), 0, "{name}");
    }
}

// 003 FR-037 (code scanning alert 126): a sleep that lands while a long check
// is at work on its records stops it, with nothing holding either up.
#[test]
fn a_sleep_stops_a_check_part_way() {
    let world = World::new();
    set_locks(&world, true, true);
    // Enough that the check takes well over a second, many times the wait below.
    let other = Other::make(&world, "Big", &other_passphrase(), |conn| {
        for n in 0..1500 {
            seed::firearm(conn, "Aaa", "One", &format!("S{n}"));
        }
    });
    let source = open_typed(&world, &other).source_id;
    let choices: Vec<_> = world.with_source(source, |conn| {
        let mut rows = conn.prepare("SELECT id FROM firearms").unwrap();
        let ids = rows.query_map([], |row| row.get(0)).unwrap();
        ids.map(|id| choice(Kind::Firearm, id.unwrap(), How::New)).collect()
    });
    let (session, id) = (&world.session, world.id());

    let err = std::thread::scope(|scope| {
        let checking = scope.spawn(|| {
            import_db::check_import(session, id, source, &choices, &ImportAnswers::default())
        });
        wait_for("the check registers no operation", || session.operations().is_running());
        std::thread::sleep(std::time::Duration::from_millis(100));
        lifecycle::will_sleep(session, &world.machine);
        checking.join().unwrap()
    })
    .expect_err("the check ran to its end");

    assert_eq!(err.code, "OPERATION_STOPPED");
    assert!(!session.is_open());
}
