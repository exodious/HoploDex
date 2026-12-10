//! Issue #417: the switch to incremental reclaim at a restore of an older
//! backup, and a quit while a close is rewriting the file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::backups::ops as backups;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::Connection;
use tempfile::TempDir;

use crate::support::{self, ManualClock, TestEvents, firearm, passphrase, peek, test_session_at};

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

/// Makes the closed database at `path` as an earlier release left one: without
/// the step that added incremental reclaim, and in its old reclaim mode.
fn before_the_switch(path: &Path) {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    for table in [
        "firearms",
        "accessories",
        "photos",
        "document_attachments",
        "insurance_policies",
        "storage_locations",
    ] {
        conn.execute_batch(&format!("DROP TRIGGER {table}_marks_rebuild_due")).unwrap();
    }
    conn.execute_batch(
        "ALTER TABLE app_state DROP COLUMN rebuild_due;
         DELETE FROM schema_migrations WHERE name = '0012_incremental_reclaim';
         PRAGMA auto_vacuum = 0;
         VACUUM;",
    )
    .unwrap();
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
fn a_quit_during_a_rewrite_stops_it_and_waits_for_the_close() {
    let world = World::new();
    let doomed = world.add_firearm("Q2");
    world
        .session
        .write(world.session.current_id(), |conn| {
            firearms::delete_firearm(conn, doomed, true).map(|_| ())
        })
        .unwrap();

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

    let leftovers: Vec<String> = fs::read_dir(world.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".new") || name.ends_with(".old"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    let due: bool = peek(&world.path())
        .query_row("SELECT rebuild_due FROM app_state", [], |r| r.get(0))
        .unwrap();
    assert!(due, "a stopped rewrite stays due");
    let phases: Vec<serde_json::Value> = world.events.payloads("rebuild:progress");
    assert!(phases.iter().all(|p| p["phase"] == "copying"), "{phases:?}");
}
