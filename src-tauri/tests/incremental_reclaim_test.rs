//! Issue #417: a delete returns only the freed pages, and a close or lock after
//! a delete rebuilds the file, so what was deleted leaves it. Real SQLCipher
//! files, no mocks.
//!
//! Written before the code. What it assumes that is not there yet:
//! - `app_state.rebuild_due` (0 or 1);
//! - the event `rebuild:progress` `{ phase, processed, total }`, with the
//!   phases `copying`, `checking` and `replacing`;
//! - the chooser notice `{ kind: "rebuildFailed", databasePath }`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::backups::ops as backups;
use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::support::{
    self, ManualClock, TestDb, TestEvents, accessory, firearm, passphrase, peek, sample_png_bytes,
    test_session_at,
};

const START: &str = "2026-09-25T14:30:05+02:00";
const PAGE: usize = 4096;

/// A document of `len` bytes that passes the content check.
fn document(len: usize) -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut x = 0x2545_F491_4F6C_DD1Du64;
    while bytes.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        bytes.extend(x.to_le_bytes());
    }
    bytes
}

fn pragma(conn: &Connection, name: &str) -> i64 {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0)).unwrap()
}

fn rebuild_due(conn: &Connection) -> bool {
    conn.query_row("SELECT rebuild_due FROM app_state", [], |r| r.get(0)).unwrap()
}

/// The share of `after`'s pages that are, byte for byte, pages of `before`.
/// A page written again gets a new random IV, so a rebuilt file keeps none.
fn kept(before: &[u8], after: &[u8]) -> f64 {
    let old: HashSet<&[u8]> = before.chunks(PAGE).collect();
    let same = after.chunks(PAGE).filter(|page| old.contains(page)).count();
    same as f64 / after.chunks(PAGE).count() as f64
}

struct World {
    dir: TempDir,
    config: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    events: Arc<TestEvents>,
}

impl World {
    /// "Mine", open, holding two firearms, each with a photo and a document.
    fn new() -> Arc<Self> {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, events) = test_session_at(&config.path().join("opened-documents"), clock);
        let world = Arc::new(Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            config,
            events,
        });
        lifecycle::create(&world.session, &world.machine, &world.path(), &passphrase()).unwrap();
        world.write(|conn| {
            support::answer_photo_storage(conn);
            for serial in ["K1", "K2"] {
                let id = firearms::create_firearm(
                    conn,
                    &firearm("Colt", "Python", serial),
                    false,
                    None,
                )?
                .id;
                let owner = RecordRef::Firearm(id);
                photos::add_photo(conn, owner, &sample_png_bytes(), "front.png")?;
                documents::add_document(conn, owner, &document(2 << 20), "bill.pdf")?;
            }
            Ok(())
        });
        world
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Mine.hoplodex")
    }

    fn write<T>(&self, act: impl FnOnce(&Connection) -> Result<T, CommandError>) -> T {
        self.session.write(self.session.current_id(), act).unwrap()
    }

    fn read<T>(&self, look: impl FnOnce(&Connection) -> T) -> T {
        self.session.read(self.session.current_id(), |conn| Ok(look(conn))).unwrap()
    }

    fn delete_a_document(&self) {
        self.write(|conn| {
            let id = conn.query_row("SELECT min(id) FROM document_attachments", [], |r| r.get(0));
            documents::delete_document(conn, id.unwrap(), true).map(|_| ())
        });
    }

    /// The file as it is now. Reading it drops SQLite's lock on an open
    /// database, which nothing here depends on.
    fn bytes(&self) -> Vec<u8> {
        fs::read(self.path()).unwrap()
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

    fn open(&self) {
        let typed = Passphrase::from_input(support::TEST_PASSPHRASE.to_owned());
        lifecycle::open(&self.session, &self.machine, &self.path(), &typed, false).unwrap();
    }

    /// Every record and attachment, as text.
    fn collection(conn: &Connection) -> Vec<String> {
        let sql = "SELECT 'f ' || serial_number FROM firearms
                   UNION ALL SELECT 'p ' || firearm_id || ' ' || hex(original_bytes) FROM photos
                   UNION ALL SELECT 'd ' || firearm_id || ' ' || hex(file_bytes)
                   FROM document_attachments ORDER BY 1";
        let mut stmt = conn.prepare(sql).unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    /// The files a rebuild makes beside the database, if any are left.
    fn leftovers(&self) -> Vec<String> {
        fs::read_dir(self.dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".new") || name.ends_with(".old"))
            .collect()
    }

    fn progress(&self) -> Vec<Value> {
        self.events.payloads("rebuild:progress")
    }

    /// Puts the computer to sleep, from its own thread, at the first
    /// `rebuild:progress` of `phase`, and returns once the sleep has asked the
    /// rebuild to stop.
    fn sleep_at(
        self: &Arc<Self>,
        phase: &'static str,
    ) -> Arc<Mutex<Option<thread::JoinHandle<()>>>> {
        let sleeper = Arc::new(Mutex::new(None));
        let (world, slot, fired) = (Arc::clone(self), Arc::clone(&sleeper), AtomicBool::new(false));
        self.events.on_event(move |event, payload| {
            if event != "rebuild:progress"
                || payload["phase"] != phase
                || fired.swap(true, Ordering::SeqCst)
            {
                return;
            }
            let (session, machine) = (Arc::clone(&world.session), Arc::clone(&world.machine));
            *slot.lock().unwrap() =
                Some(thread::spawn(move || lifecycle::will_sleep(&session, &machine)));
            let deadline = Instant::now() + Duration::from_secs(10);
            while !world.session.closing_immediately() {
                assert!(Instant::now() < deadline, "the sleep never began");
                thread::sleep(Duration::from_millis(1));
            }
        });
        sleeper
    }
}

// --- A delete -------------------------------------------------------------------

#[test]
fn a_delete_returns_the_freed_pages_without_rebuilding_the_file() {
    let db = TestDb::new();
    assert_eq!(pragma(&db.conn, "auto_vacuum"), 2, "a new database reclaims incrementally");
    let id =
        firearms::create_firearm(&db.conn, &firearm("Glock", "19", "R1"), false, None).unwrap().id;
    let owner = RecordRef::Firearm(id);
    // The first of two, so the pages after it have to move.
    let doomed = documents::add_document(&db.conn, owner, &document(2 << 20), "a.pdf").unwrap();
    documents::add_document(&db.conn, owner, &document(2 << 20), "b.pdf").unwrap();
    let path = PathBuf::from(db.conn.path().unwrap());
    let size = fs::metadata(&path).unwrap().len();
    // `VACUUM` changes the schema cookie; an incremental reclaim does not.
    let cookie = pragma(&db.conn, "schema_version");

    documents::delete_document(&db.conn, doomed.id, true).unwrap();

    assert_eq!(pragma(&db.conn, "schema_version"), cookie, "the whole file was rebuilt");
    assert_eq!(pragma(&db.conn, "freelist_count"), 0, "freed pages were left in the file");
    let smaller = size - fs::metadata(&path).unwrap().len();
    assert!(smaller > 3 << 19, "the file only shrank by {smaller} bytes");
    let mut journal = path.into_os_string();
    journal.push("-journal");
    assert_eq!(fs::metadata(journal).map_or(0, |m| m.len()), 0, "the journal still holds pages");
}

#[test]
fn each_delete_marks_a_rebuild_due() {
    let db = TestDb::new();
    let conn = &db.conn;
    let gun = || {
        firearms::create_firearm(conn, &firearm("Glock", "19", &support::uid()), false, None)
            .unwrap()
            .id
    };
    let host = gun();
    let owner = RecordRef::Firearm(host);
    let photo = photos::add_photo(conn, owner, &sample_png_bytes(), "front.png").unwrap().id;
    let paper = documents::add_document(conn, owner, b"%PDF-1.4 x", "x.pdf").unwrap().id;
    let doomed = gun();
    let part = accessories::create_accessory(conn, &accessory("Vortex", "Venom"), None).unwrap().id;
    let policy =
        insurance::create_policy(conn, &support::policy("Rider", "2001-01-01", "2098-01-01", None))
            .unwrap()
            .id;
    let place = locations::create_storage_location(
        conn,
        &StorageLocationInput { name: "Closet".into(), notes: None },
    )
    .unwrap()
    .id;

    type Delete<'a> = (&'a str, Box<dyn Fn() + 'a>);
    let deletes: [Delete; 6] = [
        (
            "photo",
            Box::new(|| {
                photos::delete_photo(conn, photo, true).unwrap();
            }),
        ),
        (
            "document",
            Box::new(|| {
                documents::delete_document(conn, paper, true).unwrap();
            }),
        ),
        (
            "firearm",
            Box::new(|| {
                firearms::delete_firearm(conn, doomed, true).unwrap();
            }),
        ),
        (
            "accessory",
            Box::new(|| {
                accessories::delete_accessory(conn, part, true).unwrap();
            }),
        ),
        (
            "policy",
            Box::new(|| {
                insurance::delete_policy(conn, policy, true, None).unwrap();
            }),
        ),
        (
            "storage location",
            Box::new(|| {
                locations::delete_storage_location(conn, place, None).unwrap();
            }),
        ),
    ];
    for (what, delete) in &deletes {
        conn.execute("UPDATE app_state SET rebuild_due = 0", []).unwrap();
        delete();
        assert!(rebuild_due(conn), "deleting a {what} didn't mark a rebuild due");
    }
}

#[test]
fn an_edit_marks_no_rebuild_due() {
    let db = TestDb::new();
    let id =
        firearms::create_firearm(&db.conn, &firearm("Glock", "19", "E1"), false, None).unwrap().id;
    firearms::update_firearm(&db.conn, id, &firearm("Glock", "17", "E1"), false).unwrap();
    assert!(!rebuild_due(&db.conn));
}

// --- The rebuild at close and lock -------------------------------------------

#[test]
fn a_close_after_a_delete_rebuilds_the_file() {
    let world = World::new();
    world.delete_a_document();
    let left = world.read(World::collection);
    let before = world.bytes();

    world.close();

    assert_eq!(kept(&before, &world.bytes()), 0.0, "pages of the old file are still there");
    assert!(world.leftovers().is_empty(), "{:?}", world.leftovers());
    world.open();
    assert_eq!(world.read(World::collection), left);
    assert!(!world.read(rebuild_due));
    assert_eq!(world.read(|conn| pragma(conn, "auto_vacuum")), 2);
}

#[test]
fn a_lock_after_a_delete_rebuilds_the_file() {
    let world = World::new();
    world.delete_a_document();
    let before = world.bytes();

    lifecycle::lock(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::LockedByUser,
        None,
    )
    .unwrap();

    assert_eq!(kept(&before, &world.bytes()), 0.0, "pages of the old file are still there");
    assert!(!rebuild_due(&peek(&world.path())));
}

#[test]
fn a_close_with_nothing_deleted_leaves_the_file_in_place() {
    let world = World::new();
    let before = world.bytes();

    world.close();

    assert!(kept(&before, &world.bytes()) > 0.9, "the file was rebuilt");
    assert!(world.progress().is_empty());
}

#[test]
fn the_backup_made_at_a_close_comes_from_the_rebuilt_file() {
    let world = World::new();
    world.delete_a_document();
    let before = world.bytes();

    world.close();

    let folder = world.dir.path().join("HoploDex backups");
    let backups: Vec<PathBuf> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    let shared = kept(&before, &fs::read(&backups[0]).unwrap());
    assert!(shared == 0.0, "the backup holds {shared} of its pages from before the rebuild");
    assert!(!rebuild_due(&peek(&backups[0])));
}

#[test]
fn a_rebuild_reports_copying_then_checking_then_replacing() {
    let world = World::new();
    world.delete_a_document();

    world.close();

    let heard = world.progress();
    let mut phases: Vec<&str> = heard.iter().map(|p| p["phase"].as_str().unwrap()).collect();
    phases.dedup();
    assert_eq!(phases, ["copying", "checking", "replacing"]);
    let copied: Vec<(u64, u64)> = heard
        .iter()
        .filter(|p| p["phase"] == "copying")
        .map(|p| (p["processed"].as_u64().unwrap(), p["total"].as_u64().unwrap()))
        .collect();
    let total = copied[0].1;
    assert!(total > 0);
    assert!(copied.iter().all(|&(done, of)| of == total && done <= total), "{copied:?}");
    assert!(copied.windows(2).all(|pair| pair[0].0 <= pair[1].0), "{copied:?}");
    assert_eq!(copied.last().unwrap().0, total, "the bar never filled");
}

// --- Stopped and failed rebuilds ------------------------------------------------

/// The rebuild did not happen: the old file is still there, nothing is left
/// beside it, it is still due, and the next close does it.
fn still_due_and_done_at_the_next_close(world: &World, before: &[u8], left: &[String]) {
    assert!(!world.session.is_open(), "the close didn't finish");
    assert!(kept(before, &world.bytes()) > 0.9, "the file was replaced");
    assert!(world.leftovers().is_empty(), "{:?}", world.leftovers());
    assert!(rebuild_due(&peek(&world.path())));

    world.events.on_event(|_, _| {});
    world.open();
    assert_eq!(world.read(World::collection), left);
    let before = world.bytes();
    world.close();
    assert_eq!(kept(&before, &world.bytes()), 0.0, "the next close didn't rebuild");
    assert!(!rebuild_due(&peek(&world.path())));
}

fn stopped_by_a_sleep_during(phase: &'static str) {
    let world = World::new();
    world.delete_a_document();
    let left = world.read(World::collection);
    let before = world.bytes();
    let sleeper = world.sleep_at(phase);

    // The sleep may take over the close, so its result is not the point.
    let _ = lifecycle::close_normal(
        &world.session,
        world.session.current_id(),
        &world.machine,
        CloseReason::Closed,
    );
    sleeper.lock().unwrap().take().expect("the sleep came").join().unwrap();

    still_due_and_done_at_the_next_close(&world, &before, &left);
}

#[test]
fn a_sleep_during_the_copy_leaves_the_file_and_stays_due() {
    stopped_by_a_sleep_during("copying");
}

#[test]
fn a_sleep_during_the_check_leaves_the_file_and_stays_due() {
    stopped_by_a_sleep_during("checking");
}

#[test]
fn a_rebuild_with_no_room_closes_anyway_says_so_and_stays_due() {
    let world = World::new();
    world.delete_a_document();
    let left = world.read(World::collection);
    let before = world.bytes();
    let space = disk_space::testing::fake_available_space(|_| Some(4096));

    world.close();
    drop(space);

    let notices = world.events.payloads("notice");
    let path = json!(world.path().to_string_lossy());
    assert!(
        notices.iter().any(|n| n["kind"] == "rebuildFailed" && n["databasePath"] == path),
        "{notices:?}"
    );
    still_due_and_done_at_the_next_close(&world, &before, &left);
}

// --- New databases and a passphrase change ----------------------------------------

#[test]
fn a_passphrase_change_keeps_incremental_reclaim_and_clears_the_mark() {
    let world = World::new();
    world.delete_a_document();
    assert!(world.read(rebuild_due));

    backups::change_passphrase(
        &world.session,
        world.session.current_id(),
        &world.machine,
        &world.config.path().join("scratch"),
        &passphrase(),
        &Passphrase::from_input("another long passphrase".to_owned()),
    )
    .unwrap();

    assert_eq!(world.read(|conn| pragma(conn, "auto_vacuum")), 2);
    assert!(!world.read(rebuild_due), "the rewritten copy has nothing left to clear");
    let journal: PathBuf = Path::new(&format!("{}-journal", world.path().display())).into();
    assert_eq!(fs::metadata(journal).map_or(0, |m| m.len()), 0);
}
