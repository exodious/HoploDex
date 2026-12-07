//! Exporting records to a new HoploDex database (037 US1 to US4, FR-002 to
//! FR-018, SC-001 to SC-003). Real SQLCipher files in temp folders, a scripted
//! native dialog, and the new database opened afterwards as an other source.

use crate::import_db_sources_test::{open_import, seed};
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::restore_sources_test::World;
use crate::support::TestDb;

use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::export_database::{
    ExportDatabaseInput, ExportDatabaseResult, ops as export_db,
};
use hoplodex_lib::commands::firearms::ListFirearmsInput;
use hoplodex_lib::commands::import_export::ops as import_export;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::export_db::copy;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::{Session, lifecycle};

const NEW_PASSPHRASE: &str = "a brand new passphrase";

/// A world whose database holds: a "Safe" location; a Colt in it, scheduled
/// on a policy and carrying a photo and a document; a Leupold scope mounted
/// on the Colt; and an unrelated Ruger.
fn collection(world: &World) {
    world
        .session
        .write(world.id(), |conn| {
            let safe = locations::create_storage_location(
                conn,
                &StorageLocationInput { name: "Safe".into(), notes: Some("Top shelf".into()) },
            )
            .unwrap()
            .id;
            let colt = seed::firearm(conn, "Colt", "Python", "A100");
            let policy = seed::policy(conn, "Collector", "2099-01-01", "2099-12-31");
            conn.execute(
                "UPDATE firearms SET insurance_policy_id = ?1, scheduled_coverage_amount = 500,
                     storage_location_id = ?2, created_at = '2020-01-02 03:04:05'
                 WHERE id = ?3",
                [policy, safe, colt],
            )
            .unwrap();
            seed::photo(conn, RecordRef::Firearm(colt), "front.png");
            seed::document(conn, RecordRef::Firearm(colt), "receipt.txt");
            let scope = seed::accessory(conn, "Leupold", "VX-3");
            seed::photo(conn, RecordRef::Accessory(scope), "scope.png");
            seed::mount(conn, RecordRef::Accessory(scope), RecordRef::Firearm(colt));
            seed::firearm(conn, "Ruger", "Mk IV", "B200");
            Ok(())
        })
        .unwrap();
}

fn input(world: &World, folder: &std::path::Path, name: &str, scope: &str) -> ExportDatabaseInput {
    fs::create_dir_all(folder).unwrap();
    let token =
        world.session.hold_pick(world.id(), PickKind::DatabaseFolder, folder.to_owned()).unwrap();
    ExportDatabaseInput {
        name: name.into(),
        folder_token: token,
        scope: scope.into(),
        filter: None,
    }
}

fn export(
    world: &World,
    input: &ExportDatabaseInput,
    script: &Arc<Scripted>,
    progress: &dyn Fn(usize, usize),
) -> Result<ExportDatabaseResult, CommandError> {
    export_db::export_to_new_database(
        &world.session,
        world.id(),
        &world.machine,
        &ScriptedDialog(Arc::clone(script)),
        &Reach::Unconfined,
        input,
        progress,
    )
}

fn export_ok(world: &World, name: &str, scope: &str) -> (ExportDatabaseResult, PathBuf) {
    let folder = world.dir.path().join("Exports");
    let input = input(world, &folder, name, scope);
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
    let result = export(world, &input, &script, &|_, _| {}).unwrap();
    let path = folder.join(format!("{name}.hoplodex"));
    (result, path)
}

/// Opens the exported file as an other source and runs `look` on it.
fn in_new<T>(
    world: &World,
    path: &std::path::Path,
    look: impl FnOnce(&rusqlite::Connection) -> T,
) -> T {
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
    let info = open_import(world, path, &script).unwrap();
    world.with_source(info.source_id, look)
}

fn scalar(conn: &rusqlite::Connection, sql: &str) -> String {
    conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap()
}

fn count(conn: &rusqlite::Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

fn here(world: &World, sql: &'static str) -> String {
    world.session.read(world.id(), |conn| Ok(scalar(conn, sql))).unwrap()
}

// 037 US1-2, US1-3, FR-006, FR-007, SC-001: the entire collection arrives whole,
// with its policy, location, mount, photos and document, byte for byte, with
// the identifiers and dates it had.
#[test]
fn the_entire_collection_arrives_whole_and_byte_for_byte() {
    let world = World::new();
    collection(&world);

    let (result, path) = export_ok(&world, "Copy", "all");

    assert_eq!((result.firearms, result.accessories, result.policies), (2, 1, 1));
    assert_eq!((result.storage_locations, result.photos, result.documents), (1, 2, 1));
    assert!(result.unmounted.is_empty());
    let (colt_uid, colt_created, doc_bytes) = world
        .session
        .read(world.id(), |c| {
            Ok((
                scalar(c, "SELECT uid FROM firearms WHERE make = 'Colt'"),
                scalar(c, "SELECT created_at FROM firearms WHERE make = 'Colt'"),
                c.query_row("SELECT file_bytes FROM document_attachments", [], |r| {
                    r.get::<_, Vec<u8>>(0)
                })
                .unwrap(),
            ))
        })
        .unwrap();
    in_new(&world, &path, |c| {
        assert_eq!(scalar(c, "SELECT uid FROM firearms WHERE make = 'Colt'"), colt_uid);
        assert_eq!(scalar(c, "SELECT created_at FROM firearms WHERE make = 'Colt'"), colt_created);
        assert_eq!(count(c, "firearms"), 2);
        assert_eq!(count(c, "accessories"), 1);
        assert_eq!(count(c, "photos"), 2);
        assert_eq!(count(c, "mounts"), 1);
        assert_eq!(
            c.query_row("SELECT file_bytes FROM document_attachments", [], |r| {
                r.get::<_, Vec<u8>>(0)
            })
            .unwrap(),
            doc_bytes
        );
        assert_eq!(
            scalar(
                c,
                "SELECT p.name || ' ' || f.scheduled_coverage_amount FROM firearms f
                 JOIN insurance_policies p ON p.id = f.insurance_policy_id"
            ),
            "Collector 500"
        );
        assert_eq!(
            scalar(
                c,
                "SELECT l.name || '/' || l.notes FROM firearms f
                 JOIN storage_locations l ON l.id = f.storage_location_id WHERE f.make = 'Colt'"
            ),
            "Safe/Top shelf"
        );
    });
}

// 037 US1-4, US1-5, FR-010, FR-011, FR-012, SC-002: the open database is as it
// was and still open; the new one is closed, has its own identity, default
// settings, no open marker, and is listed with no passphrase saved.
#[test]
fn the_open_database_is_untouched_and_the_new_one_is_listed_and_closed() {
    let world = World::new();
    collection(&world);
    let id = world.id();
    let firearms = here(&world, "SELECT CAST(count(*) AS TEXT) FROM firearms");
    let changes = here(&world, "SELECT CAST(changes_waiting AS TEXT) FROM app_state");

    let (_, path) = export_ok(&world, "Copy", "all");

    assert_eq!(world.id(), id, "nothing was switched");
    assert_eq!(here(&world, "SELECT CAST(count(*) AS TEXT) FROM firearms"), firearms);
    assert_eq!(here(&world, "SELECT CAST(changes_waiting AS TEXT) FROM app_state"), changes);
    let listed = world.machine.recent_entry(&path).expect("listed among recent databases");
    assert!(!listed.passphrase_saved);
    assert_eq!(listed.last_opened_at, None, "nobody has opened it");
    let order: Vec<PathBuf> = world.machine.recent().into_iter().map(|e| e.path).collect();
    assert_eq!(order, [world.path(), path.clone()], "below the open one");
    let own_id = world.database_id();
    in_new(&world, &path, |c| {
        assert_ne!(scalar(c, "SELECT database_id FROM app_state"), own_id);
        assert_eq!(scalar(c, "SELECT backup_location FROM collection_settings"), "default");
        assert_eq!(scalar(c, "SELECT CAST(open_machine_id IS NULL AS TEXT) FROM app_state"), "1");
    });
    assert!(!path.with_extension("hoplodex-wal").exists());
}

// 037 US2-2, FR-006: Current results hold the matching firearms, what is mounted
// on them, the policies and locations those use, and nothing else.
#[test]
fn current_results_export_only_what_the_scope_holds() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let mut wanted = input(&world, &folder, "Part", "filtered");
    wanted.filter =
        Some(ListFirearmsInput { query: Some("Colt".into()), ..ListFirearmsInput::default() });

    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
    let result = export(&world, &wanted, &script, &|_, _| {}).unwrap();

    assert_eq!((result.firearms, result.accessories, result.policies), (1, 1, 1));
    in_new(&world, &folder.join("Part.hoplodex"), |c| {
        assert_eq!(scalar(c, "SELECT make FROM firearms"), "Colt");
        assert_eq!(count(c, "storage_locations"), 1);
        assert_eq!(count(c, "mounts"), 1);
    });
}

// 037 FR-009: an item whose host is outside the scope arrives unmounted, and
// the result says so.
#[test]
fn an_item_whose_host_is_not_exported_arrives_unmounted() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let mut wanted = input(&world, &folder, "Part", "filtered");
    // The scope is the accessory's host only through its own listing: a Ruger-only
    // result leaves the mounted scope out, so mount the Ruger on the scope's host instead.
    world
        .session
        .write(world.id(), |conn| {
            let ruger: i64 = conn
                .query_row("SELECT id FROM firearms WHERE make = 'Ruger'", [], |r| r.get(0))
                .unwrap();
            let colt: i64 = conn
                .query_row("SELECT id FROM firearms WHERE make = 'Colt'", [], |r| r.get(0))
                .unwrap();
            seed::mount(conn, RecordRef::Firearm(ruger), RecordRef::Firearm(colt));
            Ok(())
        })
        .unwrap();
    wanted.filter =
        Some(ListFirearmsInput { query: Some("Ruger".into()), ..ListFirearmsInput::default() });

    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
    let result = export(&world, &wanted, &script, &|_, _| {}).unwrap();

    assert_eq!(result.firearms, 1);
    assert_eq!(result.unmounted.len(), 1, "{:?}", result.unmounted);
    assert!(
        result.unmounted[0]
            .ends_with("was not among the records exported. It is unmounted in the new database."),
        "{:?}",
        result.unmounted
    );
    in_new(&world, &folder.join("Part.hoplodex"), |c| assert_eq!(count(c, "mounts"), 0));
}

// 037 US4-1, FR-005: Cancel in the passphrase dialog makes nothing and is not an
// error to show; the folder pick is still usable.
#[test]
fn canceling_the_passphrase_makes_nothing_and_keeps_the_pick() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let wanted = input(&world, &folder, "Copy", "all");

    let err = export(&world, &wanted, &Scripted::answering([None]), &|_, _| {}).unwrap_err();

    assert_eq!(err.code, "PASSPHRASE_CANCELED");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
    assert!(export(&world, &wanted, &script, &|_, _| {}).is_ok(), "the same pick tries again");
}

// 037 US4-4, FR-003: a name that has a file is refused before the passphrase is
// asked, and the file is not touched.
#[test]
fn an_existing_file_is_refused_untouched_and_before_the_passphrase() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let wanted = input(&world, &folder, "Taken", "all");
    fs::write(folder.join("Taken.hoplodex"), b"someone's file").unwrap();
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);

    let err = export(&world, &wanted, &script, &|_, _| {}).unwrap_err();

    assert_eq!(err.code, "DATABASE_EXISTS");
    assert!(script.asked().is_empty());
    assert_eq!(fs::read(folder.join("Taken.hoplodex")).unwrap(), b"someone's file");
}

// 037 FR-018: a scope with no record makes nothing and doesn't ask for a passphrase.
#[test]
fn a_scope_with_nothing_in_it_is_refused() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let mut wanted = input(&world, &folder, "None", "filtered");
    wanted.filter =
        Some(ListFirearmsInput { query: Some("nothing like this".into()), ..Default::default() });
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);

    let err = export(&world, &wanted, &script, &|_, _| {}).unwrap_err();

    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(err.message, "There is nothing to export.");
    assert!(script.asked().is_empty());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

// 037 US4-3, FR-013: a stop between records leaves no file.
#[test]
fn a_stop_leaves_no_file() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let wanted = input(&world, &folder, "Stopped", "all");
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);

    // The page's progress is told as each record is saved; a lock stops the
    // operation while the first is.
    let err = export(&world, &wanted, &script, &|done, _| {
        if done >= 1 {
            world.session.operations().stop_running();
        }
    })
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "no file, no sidecar");
    assert_eq!(here(&world, "SELECT CAST(count(*) AS TEXT) FROM firearms"), "2");
}

// 037 FR-004: a passphrase the rules refuse is asked for again, and the file is
// made only with one they accept.
#[test]
fn a_short_passphrase_is_asked_again() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let wanted = input(&world, &folder, "Copy", "all");
    let script = Scripted::answering([Some(("short", None)), Some((NEW_PASSPHRASE, None))]);

    export(&world, &wanted, &script, &|_, _| {}).unwrap();

    assert!(folder.join("Copy.hoplodex").exists());
    assert_eq!(script.asked().len(), 1);
}

// 037 FR-007: spellings are copied as they were, even ones that differ only in case.
#[test]
fn spellings_are_not_snapped() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            seed::firearm(conn, "Colt", "Python", "1");
            seed::firearm(conn, "COLT", "Anaconda", "2");
            Ok(())
        })
        .unwrap();

    let (_, path) = export_ok(&world, "Copy", "all");

    in_new(&world, &path, |c| {
        assert_eq!(scalar(c, "SELECT make FROM firearms WHERE model = 'Anaconda'"), "COLT");
    });
}

// 037 US4-3, FR-013, FR-015: each way of ending the session stops the copy,
// which holds the session, instead of waiting for it, and no file is left.
#[test]
fn a_lock_close_quit_or_sleep_stops_the_copy_and_leaves_no_file() {
    type End = fn(&Session, &MachineSettings);
    let ends: [(&str, End); 5] = [
        ("lock now", |s, m| {
            lifecycle::lock(s, s.current_id(), m, CloseReason::LockedByUser, None).unwrap();
        }),
        ("screen lock", |s, m| lifecycle::screen_locked(s, m)),
        ("close", |s, m| {
            lifecycle::close_normal(s, s.current_id(), m, CloseReason::Closed).unwrap();
        }),
        ("quit", |s, m| lifecycle::quit(s, m)),
        ("sleep", |s, m| lifecycle::will_sleep(s, m)),
    ];
    for (what, end) in ends {
        let world = World::new();
        collection(&world);
        let mut settings = world.session.idle().settings().unwrap();
        settings.on_screen_lock = true;
        settings.idle_enabled = false;
        world.session.idle().start(settings, world.session.clock().now().timestamp());
        let folder = world.dir.path().join("Exports");
        let wanted = input(&world, &folder, "Stopped", "all");
        let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
        let ending = RefCell::new(None);

        let err = export(&world, &wanted, &script, &|_, _| {
            if ending.borrow().is_some() {
                return;
            }
            let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
            *ending.borrow_mut() = Some(thread::spawn(move || end(&session, &machine)));
            let deadline = Instant::now() + Duration::from_secs(5);
            while !world.session.operations().is_canceled() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        })
        .unwrap_err();
        ending.take().expect("the copy ran").join().unwrap();

        assert!(
            matches!(err.code.as_str(), "OPERATION_STOPPED" | "DATABASE_CLOSED"),
            "{what}: {}",
            err.code
        );
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "{what}");
    }
}

// 037 FR-013: a stop that comes once every record is copied still leaves no
// file, and lists none.
#[test]
fn a_stop_after_the_last_record_leaves_no_file() {
    let world = World::new();
    collection(&world);
    let folder = world.dir.path().join("Exports");
    let wanted = input(&world, &folder, "Late", "all");
    let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);

    let err = export(&world, &wanted, &script, &|done, total| {
        if done == total {
            world.session.operations().stop_running();
        }
    })
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    assert!(world.machine.recent_entry(&folder.join("Late.hoplodex")).is_none());
}

// 037 FR-007, SC-001: a value never dated stays undated, and a disposed
// firearm keeps a nickname an active one now has.
#[test]
fn an_undated_value_and_a_disposed_firearms_nickname_arrive_as_they_were() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            let kept = seed::firearm(conn, "Colt", "Python", "1");
            let sold = seed::firearm(conn, "Ruger", "Mk IV", "2");
            let scope = seed::accessory(conn, "Leupold", "VX-3");
            conn.execute(
                "UPDATE firearms SET nickname = 'Betsy', estimated_value = 900,
                     value_updated_on = NULL WHERE id = ?1",
                [kept],
            )
            .unwrap();
            conn.execute(
                "UPDATE firearms SET nickname = 'Betsy', status = 'disposed',
                     disposition_type = 'sold', disposition_recipient = 'A friend',
                     disposition_date = '2024-01-01' WHERE id = ?1",
                [sold],
            )
            .unwrap();
            conn.execute(
                "UPDATE accessories SET estimated_value = 300, value_updated_on = NULL
                 WHERE id = ?1",
                [scope],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    let (_, path) = export_ok(&world, "Copy", "all");

    in_new(&world, &path, |c| {
        assert_eq!(
            scalar(
                c,
                "SELECT group_concat(nickname, ',') FROM firearms WHERE nickname IS NOT NULL"
            ),
            "Betsy,Betsy"
        );
        assert_eq!(
            scalar(
                c,
                "SELECT CAST((SELECT count(*) FROM firearms WHERE value_updated_on IS NOT NULL
                          AND estimated_value = 900)
                     + (SELECT count(*) FROM accessories WHERE value_updated_on IS NOT NULL)
                     AS TEXT)"
            ),
            "0"
        );
    });
}

// 037 US4-3, FR-013: a stop is honored between one record's photos and
// documents, not only once the whole record is written, and nothing is saved.
#[test]
fn a_stop_is_honored_between_a_records_attachments() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            let colt = RecordRef::Firearm(seed::firearm(conn, "Colt", "Python", "1"));
            seed::photo(conn, colt, "front.png");
            seed::document(conn, colt, "receipt.txt");
            seed::document(conn, colt, "manual.txt");
            Ok(())
        })
        .unwrap();
    let target = TestDb::new();
    // As the record is planned, before it, before its save, then before each of
    // its three attachments: the fifth ask has one of them written.
    let asks = Cell::new(0);

    let err = world
        .session
        .read(world.id(), |source| {
            let records = import_export::export_records(source, "all", None)?;
            copy(source, &target.conn, &records, "2026-12-06", &|_, _| {}, &|| {
                asks.set(asks.get() + 1);
                asks.get() >= 5
            })
        })
        .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED");
    assert_eq!(asks.get(), 5, "nothing more is copied");
    for table in ["firearms", "photos", "document_attachments"] {
        assert_eq!(count(&target.conn, table), 0, "{table}");
    }
}

// 037 US4-3, FR-013: a stop is honored while the records are still being
// planned, before the first is started.
#[test]
fn a_stop_is_honored_while_the_records_are_planned() {
    let world = World::new();
    collection(&world);
    let target = TestDb::new();
    let told = Cell::new(0);

    let err = world
        .session
        .read(world.id(), |source| {
            let records = import_export::export_records(source, "all", None)?;
            copy(source, &target.conn, &records, "2026-12-06", &|_, _| told.set(1), &|| true)
        })
        .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED");
    assert_eq!(told.get(), 0, "no record was started");
    assert_eq!(count(&target.conn, "firearms"), 0);
}

// 037 FR-013: a quit or the OS ending the app overwrites only the first chunk of
// an unfinished file and returns once it is removed; a lock overwrites all of it.
#[test]
fn an_exit_cuts_the_overwrite_short_and_waits_for_the_removal() {
    type End = fn(&Session, &MachineSettings);
    const CHUNK: usize = 1024 * 1024;
    let ends: [(&str, bool, End); 3] = [
        ("quit", true, |s, m| lifecycle::quit(s, m)),
        ("OS shutdown", true, |s, m| lifecycle::will_shut_down(s, m)),
        ("lock", false, |s, m| {
            lifecycle::lock(s, s.current_id(), m, CloseReason::LockedByUser, None).unwrap();
        }),
    ];
    for (what, exits, end) in ends {
        let world = World::new();
        world
            .session
            .write(world.id(), |conn| {
                let colt = seed::firearm(conn, "Colt", "Python", "1");
                hoplodex_lib::commands::documents::ops::add_document(
                    conn,
                    hoplodex_lib::models::record::DocumentOwner::from(RecordRef::Firearm(colt)),
                    &vec![b'a'; 3 * CHUNK],
                    "manual.txt",
                )
                .unwrap();
                Ok(())
            })
            .unwrap();
        let folder = world.dir.path().join("Exports");
        let path = folder.join("Part.hoplodex");
        let wanted = input(&world, &folder, "Part", "all");
        let script = Scripted::answering([Some((NEW_PASSPHRASE, None))]);
        let part = RefCell::new(None);
        let ending = RefCell::new(None);

        // Once the records are committed, so the file holds them.
        export(&world, &wanted, &script, &|done, total| {
            if done < total {
                return;
            }
            *part.borrow_mut() = Some(fs::File::open(&path).unwrap());
            let (session, machine) = (world.session.clone(), Arc::clone(&world.machine));
            let path = path.clone();
            *ending.borrow_mut() = Some(thread::spawn(move || {
                end(&session, &machine);
                !path.exists()
            }));
            let deadline = Instant::now() + Duration::from_secs(5);
            while !world.session.operations().is_canceled() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
        })
        .unwrap_err();
        let gone = ending.take().expect("the copy ran").join().unwrap();

        let mut left = Vec::new();
        part.take().unwrap().read_to_end(&mut left).unwrap();
        assert!(gone, "{what}: returned with the file still there");
        assert!(left.len() > 2 * CHUNK, "{what}: {}", left.len());
        assert!(left[..CHUNK].iter().all(|&b| b == 0), "{what}");
        assert_eq!(left[CHUNK..].iter().any(|&b| b != 0), exits, "{what}");
    }
}
