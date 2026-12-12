//! Issue #417: the switch to incremental reclaim at a restore of an older
//! backup, a quit while a close is rewriting the file or backing up its new
//! copy, a shutdown while it checks the copy, a file changed under a close's
//! rewrite, a copy that fails its checks, and a disk too full for the copy and
//! the backup.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::backups::ops as backups;
#[cfg(unix)]
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::disk_space;
#[cfg(unix)]
use hoplodex_lib::services::file_swap;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::rebuild;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::Connection;
use tempfile::TempDir;

use crate::support::{
    self, ManualClock, TestDb, TestEvents, firearm, passphrase, peek, test_session_at,
};

struct World {
    dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    events: Arc<TestEvents>,
}

impl World {
    /// "Mine", open, holding one firearm.
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-09-25T14:30:05+02:00");
        let (session, events) = test_session_at(&config.path().join("opened-documents"), clock);
        let world = Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            _config: config,
            events,
        };
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        world.add_firearm("Q1");
        world
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn add_firearm(&self, serial: &str) -> i64 {
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::create_firearm(conn, &firearm("Colt", "Python", serial), false, None)
                    .map(|created| created.id)
            })
            .unwrap()
    }

    fn delete_a_firearm(&self) {
        let doomed = self.add_firearm("Q2");
        self.session
            .write(self.session.current_id(), |conn| {
                firearms::delete_firearm(conn, doomed, true).map(|_| ())
            })
            .unwrap();
    }

    fn rebuild_due(&self) -> bool {
        peek(&self.path()).query_row("SELECT rebuild_due FROM app_state", [], |r| r.get(0)).unwrap()
    }

    /// Replaced, unfinished or partial files beside the database or its backups.
    fn leftovers(&self) -> Vec<String> {
        [self.dir.path().to_path_buf(), self.dir.path().join("HoploDex backups")]
            .iter()
            // A shutdown makes no backup, so there may be no backups folder.
            .filter_map(|folder| fs::read_dir(folder).ok())
            .flatten()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| {
                name.contains(".new") || name.ends_with(".old") || name.ends_with(".partial")
            })
            .collect()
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
}

/// Makes the closed database at `path` as an earlier release left one: made by
/// the steps before the one that added incremental reclaim (and, since the step
/// after it rebuilds tables and drops its triggers, before that one too), in
/// its old reclaim mode, holding what `path` held. Only the tables the worlds
/// here fill are copied.
fn before_the_switch(path: &Path) {
    let steps: Vec<(&str, &str)> = db::MIGRATIONS
        .iter()
        .filter(|(name, _)| !["0012_incremental_reclaim", "0014_record_numbers"].contains(name))
        .copied()
        .collect();
    let open = |file: &Path| {
        let conn = Connection::open(file).unwrap();
        conn.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn
    };
    let earlier = path.with_extension("earlier");
    let (conn, source) = (open(&earlier), open(path));
    db::upgrade::upgrade(&conn, &steps, None, &mut |_, _| {}).unwrap();
    // `app_state` last: copying a firearm marks a backup due in it.
    for table in ["collection_settings", "firearms", "app_state"] {
        let columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let names = columns.join(", ");
        let marks = vec!["?"; columns.len()].join(", ");
        let mut rows = source.prepare(&format!("SELECT {names} FROM {table}")).unwrap();
        let mut rows = rows.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values: Vec<rusqlite::types::Value> =
                (0..columns.len()).map(|i| row.get(i).unwrap()).collect();
            conn.execute(
                &format!("INSERT INTO {table} ({names}) VALUES ({marks})"),
                rusqlite::params_from_iter(values),
            )
            .unwrap();
        }
    }
    drop((conn, source));
    fs::rename(&earlier, path).unwrap();
}

fn auto_vacuum(path: &Path) -> i64 {
    peek(path).query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap()
}

#[test]
fn restoring_a_backup_from_before_the_switch_switches_it() {
    let world = World::new();
    world.close();
    let folder = world.dir.path().join("HoploDex backups");
    let backup = fs::read_dir(folder).unwrap().next().unwrap().unwrap().path();
    before_the_switch(&backup);
    assert_eq!(auto_vacuum(&backup), 0);

    backups::restore_backup(
        &world.session,
        &world.machine,
        &backup.to_string_lossy(),
        &passphrase(),
        Target::At(&world.path().to_string_lossy()),
        true,
        &Reach::Unconfined,
    )
    .unwrap();

    let phases: Vec<String> = world
        .events
        .payloads("restore:progress")
        .iter()
        .map(|p| p["phase"].as_str().unwrap().to_owned())
        .collect();
    assert!(phases.iter().any(|phase| phase == "rewriting"), "{phases:?}");
    lifecycle::quit(&world.session, &world.machine);
    assert_eq!(auto_vacuum(&world.path()), 2);
}

#[test]
fn a_shutdown_before_a_restores_rewrite_stops_it_from_starting() {
    let world = World::new();
    world.close();
    let folder = world.dir.path().join("HoploDex backups");
    let backup = fs::read_dir(folder).unwrap().next().unwrap().unwrap().path();
    before_the_switch(&backup);
    lifecycle::open(&world.session, &world.machine, &world.path(), &passphrase(), false).unwrap();

    let shutter = Arc::new(Mutex::new(None));
    let (session, machine, slot, fired) = (
        Arc::clone(&world.session),
        Arc::clone(&world.machine),
        Arc::clone(&shutter),
        AtomicBool::new(false),
    );
    world.events.on_event(move |event, payload| {
        if event != "restore:progress"
            || payload["phase"] != "checking"
            || fired.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let (closing, machine) = (Arc::clone(&session), Arc::clone(&machine));
        *slot.lock().unwrap() =
            Some(thread::spawn(move || lifecycle::will_shut_down(&closing, &machine)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !session.operations().is_canceled() {
            assert!(Instant::now() < deadline, "the shutdown never stopped the restore");
            thread::sleep(Duration::from_millis(1));
        }
    });

    let stopped = backups::restore_backup(
        &world.session,
        &world.machine,
        &backup.to_string_lossy(),
        &passphrase(),
        Target::Open(world.session.current_id()),
        true,
        &Reach::Unconfined,
    )
    .unwrap_err();
    shutter.lock().unwrap().take().expect("the shutdown came").join().unwrap();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    let phases = world.events.payloads("restore:progress");
    assert!(phases.iter().all(|p| p["phase"] != "rewriting"), "{phases:?}");
    assert_eq!(world.leftovers(), Vec::<String>::new());
}

#[test]
fn a_quit_during_a_rewrite_stops_it_and_waits_for_the_close() {
    let world = World::new();
    world.delete_a_firearm();

    // At the copy's first progress, quits from another thread, as the app does
    // while the closing screen is up.
    let quitter = Arc::new(Mutex::new(None));
    let (session, machine, slot, fired) = (
        Arc::clone(&world.session),
        Arc::clone(&world.machine),
        Arc::clone(&quitter),
        AtomicBool::new(false),
    );
    world.events.on_event(move |event, _| {
        if event != "rebuild:progress" || fired.swap(true, Ordering::SeqCst) {
            return;
        }
        let (quitting, machine) = (Arc::clone(&session), Arc::clone(&machine));
        *slot.lock().unwrap() = Some(thread::spawn(move || lifecycle::quit(&quitting, &machine)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !session.operations().is_canceled() {
            assert!(Instant::now() < deadline, "the quit never stopped the rewrite");
            thread::sleep(Duration::from_millis(1));
        }
    });

    world.close();
    quitter.lock().unwrap().take().expect("the quit came").join().unwrap();

    assert_eq!(world.leftovers(), Vec::<String>::new());
    assert!(world.rebuild_due(), "a stopped rewrite stays due");
    let phases: Vec<serde_json::Value> = world.events.payloads("rebuild:progress");
    assert!(phases.iter().all(|p| p["phase"] == "copying"), "{phases:?}");
}

#[test]
fn a_quit_during_the_backup_of_the_new_copy_removes_the_copy() {
    let world = World::new();
    world.delete_a_firearm();

    let quitter = Arc::new(Mutex::new(None));
    let (session, machine, slot, fired) = (
        Arc::clone(&world.session),
        Arc::clone(&world.machine),
        Arc::clone(&quitter),
        AtomicBool::new(false),
    );
    world.events.on_event(move |event, _| {
        if event != "backup:progress" || fired.swap(true, Ordering::SeqCst) {
            return;
        }
        let (quitting, machine) = (Arc::clone(&session), Arc::clone(&machine));
        *slot.lock().unwrap() = Some(thread::spawn(move || lifecycle::quit(&quitting, &machine)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !session.abandons_rebuild() {
            assert!(Instant::now() < deadline, "the quit never came");
            thread::sleep(Duration::from_millis(1));
        }
    });

    world.close();
    quitter.lock().unwrap().take().expect("the quit came").join().unwrap();

    assert_eq!(world.leftovers(), Vec::<String>::new());
    assert!(world.rebuild_due(), "a stopped rewrite stays due");
}

#[test]
fn a_file_changed_under_the_rewrite_is_kept_and_the_chooser_says_so() {
    let world = World::new();
    world.delete_a_firearm();

    let (path, fired) = (world.path(), AtomicBool::new(false));
    world.events.on_event(move |event, _| {
        if event == "backup:progress" && !fired.swap(true, Ordering::SeqCst) {
            let file = fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
        }
    });
    world.close();

    assert_eq!(world.leftovers(), Vec::<String>::new());
    assert!(world.rebuild_due());
    let notices = world.events.payloads("notice");
    assert!(notices.iter().any(|n| n["kind"] == "rebuildFailed"), "{notices:?}");
}

#[test]
fn a_shutdown_while_the_copy_is_checked_removes_it_and_leaves_the_rewrite_due() {
    let world = World::new();
    world.delete_a_firearm();

    let shutter = Arc::new(Mutex::new(None));
    let (session, machine, slot, fired) = (
        Arc::clone(&world.session),
        Arc::clone(&world.machine),
        Arc::clone(&shutter),
        AtomicBool::new(false),
    );
    world.events.on_event(move |event, payload| {
        if event != "rebuild:progress"
            || payload["phase"] != "checking"
            || fired.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let (closing, machine) = (Arc::clone(&session), Arc::clone(&machine));
        *slot.lock().unwrap() =
            Some(thread::spawn(move || lifecycle::will_shut_down(&closing, &machine)));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !session.closing_immediately() {
            assert!(Instant::now() < deadline, "the shutdown never came");
            thread::sleep(Duration::from_millis(1));
        }
    });

    world.close();
    shutter.lock().unwrap().take().expect("the shutdown came").join().unwrap();

    assert_eq!(world.leftovers(), Vec::<String>::new());
    assert!(world.rebuild_due(), "a stopped rewrite stays due");
    assert!(
        world.events.payloads("rebuild:progress").iter().all(|p| p["phase"] != "replacing"),
        "the file must be left as it was"
    );
}

#[test]
fn a_copy_check_gives_up_between_any_two_of_its_steps() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let copy = dir.path().join("copy.hoplodex");
    rebuild::write_copy(&db.conn, &copy).unwrap();

    let asked = Cell::new(0);
    let check = |stop_at: u32| {
        asked.set(0);
        rebuild::is_sound_copy(&db.conn, &copy, &|| {
            asked.set(asked.get() + 1);
            asked.get() == stop_at
        })
        .unwrap()
    };
    assert!(check(0), "a sound copy that nothing stops passes");
    let steps = asked.get();
    assert!(steps >= 3, "page, structure and row-count checks are separate steps");
    for stop_at in 1..=steps {
        assert!(!check(stop_at));
        assert_eq!(asked.get(), stop_at, "no step runs after the stop");
    }
}

#[test]
fn a_copy_that_fails_its_checks_is_removed_before_the_backup() {
    let world = World::new();
    world.delete_a_firearm();

    let new = world.dir.path().join(".Mine.hoplodex.new");
    let copy_at_backup = Arc::new(AtomicBool::new(false));
    let (copy, seen) = (new.clone(), Arc::clone(&copy_at_backup));
    world.events.on_event(move |event, payload| {
        if event == "rebuild:progress" && payload["phase"] == "checking" {
            let mut bytes = fs::read(&copy).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle..middle + 64].iter_mut().for_each(|b| *b ^= 0xff);
            fs::write(&copy, bytes).unwrap();
        }
        if event == "backup:progress" && copy.exists() {
            seen.store(true, Ordering::SeqCst);
        }
    });
    world.close();

    assert!(!world.events.payloads("backup:progress").is_empty(), "a backup was made");
    assert!(!copy_at_backup.load(Ordering::SeqCst), "the failed copy held its space");
    assert_eq!(world.leftovers(), Vec::<String>::new());
    assert!(world.rebuild_due());
    let notices = world.events.payloads("notice");
    assert!(
        notices.iter().any(|n| n["kind"] == "rebuildFailed" && n["diskNearlyFull"] == false),
        "{notices:?}"
    );
}

#[test]
fn with_room_for_the_copy_but_not_the_backup_too_only_the_backup_is_made() {
    let world = World::new();
    world.delete_a_firearm();
    let len = fs::metadata(world.path()).unwrap().len();

    let space = disk_space::testing::fake_available_space(move |_| Some(len * 3 / 2));
    world.close();
    drop(space);

    assert!(world.events.payloads("rebuild:progress").is_empty(), "no rewrite");
    assert!(world.rebuild_due());
    let backups: Vec<PathBuf> = fs::read_dir(world.dir.path().join("HoploDex backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    let from_the_old_file: bool =
        peek(&backups[0]).query_row("SELECT rebuild_due FROM app_state", [], |r| r.get(0)).unwrap();
    assert!(from_the_old_file, "the backup is of the file as it was");
    let notices = world.events.payloads("notice");
    assert!(notices.iter().all(|n| n["kind"] != "backupFailed"), "{notices:?}");
    assert!(
        notices.iter().any(|n| n["kind"] == "rebuildFailed" && n["diskNearlyFull"] == true),
        "{notices:?}"
    );
}

/// The copy that replaces the file is written with the pinned cipher settings,
/// not SQLCipher's defaults, as every attached database is.
#[test]
fn the_attached_copy_has_the_pinned_cipher_settings() {
    let world = World::new();
    let copy = world.dir.path().join("copy.hoplodex");
    world
        .session
        .write(world.session.current_id(), |conn| {
            rebuild::attach(conn, &copy).unwrap();
            for (name, _) in db::cipher::CIPHER_SETTINGS {
                let read = |schema: &str| -> String {
                    conn.query_row(&format!("PRAGMA {schema}.{name}"), [], |r| r.get(0)).unwrap()
                };
                assert_eq!(read("fresh"), read("main"), "{name}");
            }
            rebuild::detach(conn).unwrap();
            Ok(())
        })
        .unwrap();
}

/// "Mine" as a link to a file in another folder, closed. Returns that file.
#[cfg(unix)]
fn behind_a_link(world: &World) -> PathBuf {
    world.close();
    crate::support::move_behind_a_link(&world.path())
}

#[cfg(unix)]
fn open_mine(world: &World) {
    lifecycle::open(&world.session, &world.machine, &world.path(), &passphrase(), false).unwrap();
}

#[cfg(unix)]
fn is_a_link(path: &Path) -> bool {
    fs::symlink_metadata(path).unwrap().file_type().is_symlink()
}

#[cfg(unix)]
fn files_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
#[test]
fn a_rewrite_of_a_linked_database_keeps_the_link_and_rewrites_its_target() {
    let world = World::new();
    let real = behind_a_link(&world);
    crate::support::set_mode(&real, 0o600);
    open_mine(&world);
    let doomed = world.add_firearm("Q2");
    world
        .session
        .write(world.session.current_id(), |conn| {
            firearms::delete_firearm(conn, doomed, true).map(|_| ())
        })
        .unwrap();

    world.close();

    assert!(is_a_link(&world.path()), "the link became a file of its own");
    assert_eq!(crate::support::mode(&real), 0o600);
    let due: bool =
        peek(&real).query_row("SELECT rebuild_due FROM app_state", [], |r| r.get(0)).unwrap();
    assert!(!due, "the link's target was not rewritten");
    let firearms: i64 =
        peek(&real).query_row("SELECT count(*) FROM firearms", [], |r| r.get(0)).unwrap();
    assert_eq!(firearms, 1);
    assert_eq!(files_in(real.parent().unwrap()), ["Real.hoplodex"]);
}

/// A replacement without hard links that stopped between its two renames
/// leaves the link leading nowhere: the open that follows finishes it.
#[cfg(unix)]
#[test]
fn a_half_done_replacement_behind_a_link_is_finished_at_the_next_open() {
    let world = World::new();
    let real = behind_a_link(&world);
    fs::copy(&real, file_swap::new_path(&real)).unwrap();
    fs::rename(&real, file_swap::old_path(&real)).unwrap();

    open_mine(&world);
    world.close();

    assert!(is_a_link(&world.path()));
    assert_eq!(files_in(real.parent().unwrap()), ["Real.hoplodex"]);
}

/// The rewrite at an upgrade writes beside the link's target, so it is the
/// target's folder that needs the room, and its journal that shows progress.
#[cfg(unix)]
#[test]
fn an_upgrade_behind_a_link_needs_room_only_beside_its_target() {
    let world = World::new();
    let real = behind_a_link(&world);
    before_the_switch(&real);
    let refused =
        lifecycle::open(&world.session, &world.machine, &world.path(), &passphrase(), false)
            .unwrap_err();
    assert_eq!(refused.code, "UPGRADE_NEEDED");
    let awaiting = refused.details.as_deref().unwrap()["awaitingId"].as_u64().unwrap();

    let links_folder = world.dir.path().to_path_buf();
    let space =
        disk_space::testing::fake_available_space(move |dir| (dir == links_folder).then_some(0));
    databases::upgrade_database(&world.session, &world.machine, awaiting, None).unwrap();
    drop(space);
    world.close();

    assert!(is_a_link(&world.path()));
    assert_eq!(auto_vacuum(&real), 2);
}
