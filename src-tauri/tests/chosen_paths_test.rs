//! The files and folders the page names reach Rust only as the user gave them
//! (code scanning alerts `paths/cwe-73` on `add_document_from_path` and
//! `export_collection_stoppable`): a drop onto the main window for
//! `add_document_from_path` and `add_photo_from_path`, a chooser answer
//! Rust holds for `import_collection` and `export_collection`. Real
//! databases in a real `Session`, through the commands' own session-level
//! `ops`.

use crate::support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::backups::ops as backup_ops;
use hoplodex_lib::commands::databases::ops as database_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ListFirearmsInput;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::import_export::ExportResult;
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::mounts::MountRecordInput;
use hoplodex_lib::commands::mounts::ops as mount_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::db;
use hoplodex_lib::drops;
use hoplodex_lib::models::database::{CloseReason, OperationKind};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::consent::{Consent, ConsentAnswer, ConsentRequest, DialogKindExt};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use hoplodex_lib::session::grants::{DROP_LIFETIME, PickKind};
use hoplodex_lib::session::scoped::Target;
use hoplodex_lib::session::{OpenDatabase, Session, SessionId, lifecycle};
use support::{
    ManualClock, TestDb, firearm, passphrase, rewind_record_numbers, sample_png_bytes, test_machine,
};
use tempfile::TempDir;

const PDF: &[u8] = b"%PDF-1.4 a receipt";

/// A session with a database open and one firearm in it, and a folder of
/// files beside it.
struct World {
    session: Session,
    clock: Arc<ManualClock>,
    db_path: PathBuf,
    owner: RecordRef,
    files: TempDir,
    _db_dir: TempDir,
}

impl World {
    fn new() -> Self {
        let db = TestDb::new();
        let db_path = db.path();
        let firearm =
            firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "ABC123"), false, None)
                .unwrap();
        let (conn, dir) = db.into_parts();
        let clock = ManualClock::at("2026-11-19T10:00:00+00:00");
        let session = Session::default().with_clock(clock.clone());
        session.install(OpenDatabase::new(conn, &db_path).unwrap());
        Self {
            session,
            clock,
            db_path,
            owner: RecordRef::Firearm(firearm.id),
            files: tempfile::tempdir().unwrap(),
            _db_dir: dir,
        }
    }

    fn id(&self) -> SessionId {
        self.session.current_id()
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.files.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Locks and unlocks: the open is dropped and opened again, with a new id.
    fn reopen(&self) {
        drop(self.session.take(self.id()));
        let conn = db::open_database(&self.db_path, &passphrase(), &test_machine(), false)
            .unwrap()
            .expect_ready();
        self.session.install(OpenDatabase::new(conn, &self.db_path).unwrap());
    }

    fn add_document(&self, path: &Path) -> Result<(), CommandError> {
        document_ops::add_dropped_document(
            &self.session,
            self.id(),
            self.owner,
            path,
            &Reach::Unconfined,
        )
        .map(drop)
    }

    fn add_photo(&self, path: &Path) -> Result<(), CommandError> {
        photo_ops::add_dropped_photo(&self.session, self.id(), self.owner, path, &Reach::Unconfined)
            .map(drop)
    }

    fn documents(&self) -> usize {
        self.session
            .read(self.id(), |conn| document_ops::list_documents(conn, self.owner))
            .unwrap()
            .len()
    }

    fn photos(&self) -> usize {
        self.session.read(self.id(), |conn| photo_ops::list_photos(conn, self.owner)).unwrap().len()
    }
}

/// code scanning alert untrusted-images/cwe-835/src-tauri/src/models/photo.rs#generate_thumbnail:
/// a photo is decoded without the session held, so a lock (as sleep,
/// shutdown and quit, which take the same mutex) completes mid-decode, and
/// the photo is not added.
#[test]
fn a_lock_completes_while_a_photo_is_being_decoded() {
    // `DECODING` is the process's, and under `cargo test` another test's
    // decode would end the wait below early: run alone in a child process.
    const CHILD: &str = "HOPLODEX_TEST_DECODING_ALONE";
    if std::env::var_os(CHILD).is_none() {
        let name = "chosen_paths_test::a_lock_completes_while_a_photo_is_being_decoded";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{said}");
        return;
    }
    let world = World::new();
    // Flat, so it is small on disk; 64 million pixels take far longer to
    // decode and shrink than the lock below takes to get the session.
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(8_000, 8_000).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let path = world.file("big.png", &png.into_inner());
    let config = tempfile::tempdir().unwrap();
    let machine = MachineSettings::load(config.path()).unwrap();
    let id = world.id();
    world.session.record_drop(vec![path.clone()]);

    std::thread::scope(|scope| {
        let adding = scope.spawn(|| world.add_photo(&path));
        // Not a fixed pause: a fast machine finishes the decode within one.
        while photo_ops::DECODING.try_lock().is_ok() {
            assert!(!adding.is_finished(), "the decode was never seen running");
            std::thread::yield_now();
        }
        lifecycle::lock(&world.session, id, &machine, CloseReason::LockedByUser, None).unwrap();
        // A lock that waited for the decode would find the photo already added.
        assert_eq!(adding.join().unwrap().unwrap_err().code, "DATABASE_CLOSED");
    });
}

#[test]
fn photos_are_decoded_one_at_a_time() {
    let world = World::new();
    let path = world.file("side.png", &sample_png_bytes());
    world.session.record_drop(vec![path.clone()]);
    let another = photo_ops::DECODING.lock().unwrap();

    std::thread::scope(|scope| {
        let adding = scope.spawn(|| world.add_photo(&path));
        // Alone, this photo is added in a few milliseconds.
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(!adding.is_finished(), "the photo was decoded beside another");
        drop(another);
        adding.join().unwrap().unwrap();
    });
}

/// A record deleted while a photo for it is on its way leaves its id to the
/// next one made, which the photo is not for.
#[test]
fn a_photo_does_not_land_on_a_record_that_took_its_records_id() {
    let world = World::new();
    let path = world.file("side.png", &sample_png_bytes());
    world.session.record_drop(vec![path.clone()]);
    let another = photo_ops::DECODING.lock().unwrap();

    std::thread::scope(|scope| {
        let dropped = scope.spawn(|| world.add_photo(&path));
        let picked = scope.spawn(|| {
            photo_ops::add_photo_in_session(
                &world.session,
                world.id(),
                world.owner,
                &sample_png_bytes(),
                "side.png",
            )
        });
        // Both have looked their record up, and wait to decode.
        std::thread::sleep(std::time::Duration::from_millis(500));
        world
            .session
            .write(world.id(), |conn| {
                let RecordRef::Firearm(id) = world.owner else { unreachable!() };
                firearm_ops::delete_firearm(conn, id, true)?;
                rewind_record_numbers(conn, "firearms");
                let new = firearm("Ruger", "10/22", "XYZ789");
                let new = firearm_ops::create_firearm(conn, &new, false, None)?;
                assert_eq!(new.id, id, "the id was taken again");
                Ok(())
            })
            .unwrap();
        drop(another);
        assert_eq!(dropped.join().unwrap().unwrap_err().code, "NOT_FOUND");
        assert_eq!(picked.join().unwrap().unwrap_err().code, "NOT_FOUND");
    });
    assert_eq!(world.photos(), 0);
}

/// The fixed refusal, which says nothing about the file.
fn refused(result: Result<impl std::fmt::Debug, CommandError>) -> String {
    let err = result.unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR", "{err:?}");
    err.message
}

#[test]
fn a_path_never_dropped_is_refused_whether_or_not_the_file_is_there() {
    let world = World::new();
    let there = world.file("statement.txt", b"account 12345");
    let missing = world.files.path().join("missing.txt");
    let photo = world.file("private.png", &sample_png_bytes());

    let message = refused(world.add_document(&there));
    // The same answer for a file that isn't there: no existence probe.
    assert_eq!(refused(world.add_document(&missing)), message);
    refused(world.add_photo(&photo));
    assert_eq!(world.documents(), 0);
    assert_eq!(world.photos(), 0);
}

#[test]
fn a_dropped_file_is_attached_once() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    let photo = world.file("side.png", &sample_png_bytes());
    world.session.record_drop(vec![receipt.clone(), photo.clone()]);

    world.add_document(&receipt).unwrap();
    world.add_photo(&photo).unwrap();
    assert_eq!((world.documents(), world.photos()), (1, 1));

    refused(world.add_document(&receipt));
    refused(world.add_photo(&photo));
    assert_eq!((world.documents(), world.photos()), (1, 1));
}

#[test]
fn a_drop_is_for_its_kind_of_file_only_once_either_way() {
    // The drop is the user's permission to read the file once, whichever
    // panel takes it.
    let world = World::new();
    let photo = world.file("side.png", &sample_png_bytes());
    world.session.record_drop(vec![photo.clone()]);
    world.add_photo(&photo).unwrap();
    refused(world.add_document(&photo));
}

#[test]
fn a_drop_goes_stale() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    world.session.record_drop(vec![receipt.clone()]);
    world.clock.advance(DROP_LIFETIME + jiff::SignedDuration::from_secs(1));
    refused(world.add_document(&receipt));
    assert_eq!(world.documents(), 0);
}

/// 040 US1-2: the question can stay open longer than a drop lives.
#[test]
fn a_photo_question_answered_late_adds_each_dropped_photo_once() {
    let world = World::new();
    let first = world.file("left.png", &sample_png_bytes());
    let second = world.file("right.png", &sample_png_bytes());
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "UPDATE collection_settings SET photo_size = NULL, photo_details = NULL",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
    world.session.record_drop(vec![first.clone(), second.clone()]);
    assert_eq!(world.add_photo(&first).unwrap_err().code, "PHOTO_STORAGE_UNDECIDED");

    world.clock.advance(DROP_LIFETIME + DROP_LIFETIME);
    let config = tempfile::tempdir().unwrap();
    let machine = MachineSettings::load(config.path()).unwrap();
    let input = serde_json::from_value(serde_json::json!({ "size": "full", "details": "keep" }));
    database_ops::update_photo_settings(&world.session, world.id(), &machine, &input.unwrap())
        .unwrap();

    world.add_photo(&first).unwrap();
    world.add_photo(&second).unwrap();
    refused(world.add_photo(&first));
    assert_eq!(world.photos(), 2);
}

#[test]
fn a_drop_ends_with_its_session() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    world.session.record_drop(vec![receipt.clone()]);
    world.reopen();
    refused(world.add_document(&receipt));
    assert_eq!(world.documents(), 0);
}

#[test]
fn a_drop_with_nothing_open_is_not_kept() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    let id = world.id();
    drop(world.session.take(id));
    world.session.record_drop(vec![receipt.clone()]);
    world.reopen();
    refused(world.add_document(&receipt));
}

#[test]
fn an_earlier_session_cannot_use_a_drop() {
    let world = World::new();
    let earlier = world.id();
    world.reopen();
    let receipt = world.file("receipt.pdf", PDF);
    world.session.record_drop(vec![receipt.clone()]);
    refused(document_ops::add_dropped_document(
        &world.session,
        earlier,
        world.owner,
        &receipt,
        &Reach::Unconfined,
    ));
    // It is still there for the session it was dropped in.
    world.add_document(&receipt).unwrap();
}

/// The drag events Tauri delivers, as `drops::record` takes them from the
/// main web view's `WebviewEvent::DragDrop` (and the E2E build from the specs'
/// `tauri://drag-drop` events).
fn drop_event(paths: Vec<PathBuf>) -> tauri::DragDropEvent {
    tauri::DragDropEvent::Drop { paths, position: tauri::PhysicalPosition::new(10.0, 20.0) }
}

#[test]
fn a_drop_onto_the_main_web_view_is_recorded_once() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    let photo = world.file("side.png", &sample_png_bytes());
    drops::record(
        &world.session,
        drops::MAIN_WINDOW,
        &drop_event(vec![receipt.clone(), photo.clone()]),
    );

    world.add_document(&receipt).unwrap();
    world.add_photo(&photo).unwrap();
    refused(world.add_document(&receipt));
}

#[test]
fn only_a_drop_onto_the_main_web_view_is_recorded() {
    let world = World::new();
    let receipt = world.file("receipt.pdf", PDF);
    let position = tauri::PhysicalPosition::new(10.0, 20.0);
    // Another web view's drop (the PDF surface's), and the main web view's
    // events that aren't a drop: a drag passing over it is not the user's
    // permission to read the file.
    drops::record(&world.session, "preview-surface", &drop_event(vec![receipt.clone()]));
    for event in [
        tauri::DragDropEvent::Enter { paths: vec![receipt.clone()], position },
        tauri::DragDropEvent::Over { position },
        tauri::DragDropEvent::Leave,
    ] {
        drops::record(&world.session, drops::MAIN_WINDOW, &event);
    }
    refused(world.add_document(&receipt));
    assert_eq!(world.documents(), 0);
}

/// Exports through the held answer `token`, as `export_collection` does, with
/// an export that succeeds or fails as told; what it was handed, if it ran.
fn export(world: &World, token: &str, succeed: bool) -> Result<PathBuf, CommandError> {
    import_export_ops::export_to_chosen_folder(
        &world.session,
        world.id(),
        token,
        &Reach::Unconfined,
        |folder| {
            if succeed {
                Ok(folder.to_owned())
            } else {
                Err(CommandError::new("OPERATION_STOPPED", "stopped"))
            }
        },
    )
}

#[test]
fn the_export_folder_is_only_a_held_answer() {
    let world = World::new();
    let folder = world.files.path().join("Exports");
    std::fs::create_dir(&folder).unwrap();
    let id = world.id();

    // A path in place of a token, and a token never handed out.
    refused(export(&world, &folder.to_string_lossy(), true));
    refused(export(&world, "0123abcd", true));
    // An answer to the import's question doesn't answer the export's.
    let import = world.session.hold_pick(id, PickKind::ImportFile, folder.clone()).unwrap();
    refused(export(&world, &import, true));

    let token = world.session.hold_pick(id, PickKind::ExportFolder, folder.clone()).unwrap();
    assert_eq!(export(&world, &token, true).unwrap(), folder);
    refused(export(&world, &token, true));
}

#[test]
fn a_failed_export_leaves_its_folder_chosen_and_a_finished_one_uses_it_up() {
    let world = World::new();
    let folder = world.files.path().to_owned();
    let token =
        world.session.hold_pick(world.id(), PickKind::ExportFolder, folder.clone()).unwrap();
    assert_eq!(export(&world, &token, false).unwrap_err().code, "OPERATION_STOPPED");
    assert_eq!(export(&world, &token, true).unwrap(), folder);
    refused(export(&world, &token, true));
}

#[test]
fn the_export_folder_must_still_be_an_absolute_existing_folder() {
    let world = World::new();
    let id = world.id();
    let gone = world.files.path().join("Unplugged");
    let file = world.file("not-a-folder.txt", b"x");
    for path in [gone.clone(), file, PathBuf::from("relative/Exports")] {
        let token = world.session.hold_pick(id, PickKind::ExportFolder, path).unwrap();
        refused(export(&world, &token, true));
    }
    // Nothing was made for the missing one.
    assert!(!gone.exists());
}

#[test]
fn an_export_answer_ends_with_its_session() {
    let world = World::new();
    let folder = world.files.path().to_owned();
    let token = world.session.hold_pick(world.id(), PickKind::ExportFolder, folder).unwrap();
    world.reopen();
    refused(export(&world, &token, true));
}

/// Imports through the held answers `tokens`, as `import_collection` does,
/// with an import that succeeds or fails as told; the files it was handed.
fn import(
    world: &World,
    tokens: &[String],
    succeed: bool,
) -> Result<Vec<(PathBuf, SpreadsheetFormat)>, CommandError> {
    import_export_ops::import_chosen_files(&world.session, world.id(), tokens, |files| {
        if succeed {
            Ok(files.into_iter().map(|f| (f.file_path, f.format)).collect())
        } else {
            Err(CommandError::new("IMPORT_LIMIT_EXCEEDED", "too big"))
        }
    })
}

#[test]
fn the_import_files_are_only_held_answers() {
    let world = World::new();
    let id = world.id();
    let firearms = world.file("firearms.CSV", b"make,model\n");
    let accessories = world.file("accessories.xlsx", b"PK");

    refused(import(&world, &[firearms.to_string_lossy().into_owned()], true));
    let export = world.session.hold_pick(id, PickKind::ExportFolder, firearms.clone()).unwrap();
    refused(import(&world, &[export], true));

    let tokens = vec![
        world.session.hold_pick(id, PickKind::ImportFile, firearms.clone()).unwrap(),
        world.session.hold_pick(id, PickKind::ImportFile, accessories.clone()).unwrap(),
    ];
    assert_eq!(
        import(&world, &tokens, true).unwrap(),
        vec![(firearms, SpreadsheetFormat::Csv), (accessories, SpreadsheetFormat::Xlsx)]
    );
    refused(import(&world, &tokens[..1], true));
}

#[test]
fn a_failed_import_leaves_its_files_chosen_and_a_finished_one_uses_them_up() {
    let world = World::new();
    let id = world.id();
    let path = world.file("firearms.csv", b"make\n");
    let held = world.session.hold_pick(id, PickKind::ImportFile, path.clone()).unwrap();
    assert_eq!(
        import(&world, std::slice::from_ref(&held), false).unwrap_err().code,
        "IMPORT_LIMIT_EXCEEDED"
    );
    // A good token beside a bad one is put back too.
    refused(import(&world, &[held.clone(), "nope".into()], true));
    assert_eq!(import(&world, std::slice::from_ref(&held), true).unwrap().len(), 1);
    refused(import(&world, &[held], true));
}

#[test]
fn an_import_that_fails_or_stops_after_saving_rows_uses_its_files_up() {
    // Importing them again would add the rows without a `record_id` twice.
    let world = World::new();
    let id = world.id();
    let path = world.file("firearms.csv", b"make\n");
    let fail_with = |error: CommandError| {
        let held = world.session.hold_pick(id, PickKind::ImportFile, path.clone()).unwrap();
        let tokens = std::slice::from_ref(&held);
        let failed = import_export_ops::import_chosen_files(&world.session, id, tokens, |_| {
            Err::<(), _>(error)
        });
        assert!(failed.is_err());
        import(&world, tokens, true)
    };
    let stopped = |saved| CommandError::operation_stopped(OperationKind::Import, Some(saved), None);

    refused(fail_with(stopped(3)));
    refused(fail_with(
        CommandError::new("IMPORT_LIMIT_EXCEEDED", "too big").with_imported_count(2),
    ));
    // A stop before any row was saved puts them back.
    assert_eq!(fail_with(stopped(0)).unwrap().len(), 1);
}

/// Makes SQLite fail the statement that calls `lose_drive()` with an I/O
/// error, as it does when the drive under the file is gone (a real unplugged
/// drive can't be had on every OS, and an open file keeps working after a
/// rename).
fn lose_the_drive_after(conn: &rusqlite::Connection, firearms: usize) {
    use rusqlite::ffi;
    unsafe extern "C" fn lose_drive(
        ctx: *mut ffi::sqlite3_context,
        _: std::ffi::c_int,
        _: *mut *mut ffi::sqlite3_value,
    ) {
        unsafe { ffi::sqlite3_result_error_code(ctx, ffi::SQLITE_IOERR) };
    }
    let rc = unsafe {
        ffi::sqlite3_create_function_v2(
            conn.handle(),
            c"lose_drive".as_ptr(),
            0,
            ffi::SQLITE_UTF8 | ffi::SQLITE_INNOCUOUS,
            std::ptr::null_mut(),
            Some(lose_drive),
            None,
            None,
            None,
        )
    };
    assert_eq!(rc, ffi::SQLITE_OK);
    conn.execute_batch(&format!(
        "CREATE TEMP TRIGGER lost AFTER INSERT ON firearms
         WHEN (SELECT count(*) FROM firearms) > {firearms}
         BEGIN SELECT lose_drive(); END;"
    ))
    .unwrap();
}

/// Issue #302: the drive going away part-way through an import.
#[test]
fn an_import_cut_off_by_a_lost_drive_says_what_it_saved_and_uses_its_files_up() {
    use crate::sheets;
    use hoplodex_lib::commands::import_export::ops::IMPORT_BATCH_ROWS;

    const ROWS: usize = IMPORT_BATCH_ROWS + IMPORT_BATCH_ROWS / 2;
    let world = World::new();
    let id = world.id();
    let rows: Vec<_> = (0..ROWS)
        .map(|n| sheets::firearm_cells("Colt", "Python", &format!("P{n:04}"), &[]))
        .collect();
    let path = sheets::csv_in(world.files.path(), "firearms.csv", &sheets::firearm_table(&rows));
    let held = world.session.hold_pick(id, PickKind::ImportFile, path.clone()).unwrap();
    let tokens = std::slice::from_ref(&held);
    // The firearm the world began with, and the first batch, are saved before
    // the second batch's first row meets the lost drive.
    world
        .session
        .write(id, |conn| {
            lose_the_drive_after(conn, IMPORT_BATCH_ROWS + 1);
            Ok(())
        })
        .unwrap();

    let failed = import_export_ops::import_chosen_files(&world.session, id, tokens, |files| {
        let tables = support::read_files(&files);
        import_export_ops::import_in_session(
            &world.session,
            id,
            tables,
            &mut |_, _| {},
            &|| false,
            &|_| {},
        )
    })
    .unwrap_err();

    assert_eq!(failed.code, "DATABASE_UNAVAILABLE", "{failed:?}");
    assert_eq!(failed.imported_count(), Some(IMPORT_BATCH_ROWS as u64));
    // The files are used up: choosing them again can't add those rows twice.
    refused(import(&world, tokens, true));
    let saved = world
        .session
        .read(id, |conn| {
            conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0))
                .map_err(CommandError::from_db)
        })
        .unwrap();
    assert_eq!(saved, IMPORT_BATCH_ROWS as i64 + 1, "the batch and the world's own firearm");
}

/// 016 FR-007: one file to three (a firearm, an accessory and a policy table).
#[test]
fn an_import_takes_one_to_four_files() {
    let world = World::new();
    let id = world.id();
    refused(import(&world, &[], true));
    let tokens: Vec<_> = (0..5)
        .map(|n| {
            let path = world.file(&format!("{n}.csv"), b"make\n");
            world.session.hold_pick(id, PickKind::ImportFile, path).unwrap()
        })
        .collect();
    refused(import(&world, &tokens, true));
    // Refused before anything was read, and still chosen.
    assert_eq!(import(&world, &tokens[..4], true).unwrap().len(), 4);
}

#[test]
fn an_import_answer_ends_with_its_session() {
    let world = World::new();
    let path = world.file("firearms.csv", b"make\n");
    let token = world.session.hold_pick(world.id(), PickKind::ImportFile, path).unwrap();
    world.reopen();
    refused(import(&world, &[token], true));
}

/// Answers the network export's confirmation as told, and records what it
/// was asked.
struct Answering(ConsentAnswer, std::sync::Mutex<Vec<ConsentRequest>>);

impl Consent for Answering {
    fn ask(&self, request: ConsentRequest) -> ConsentAnswer {
        self.1.lock().unwrap().push(request);
        self.0
    }
}

/// Exports through the held answer `token` as `export_collection` does, with
/// the folder taken to be on a network share or not, and the confirmation
/// answered as told; whether the export ran.
fn export_confirmed(
    world: &World,
    token: &str,
    on_network: bool,
    consent: &Answering,
) -> Result<bool, CommandError> {
    import_export_ops::export_to_chosen_folder(
        &world.session,
        world.id(),
        token,
        &Reach::Unconfined,
        |folder| {
            import_export_ops::confirm_export_folder(
                &world.session,
                world.id(),
                consent,
                folder,
                on_network,
                "all",
                None,
            )?;
            Ok(true)
        },
    )
}

/// 016 research.md §3: the confirmation counts the policies the export
/// writes among its records.
#[test]
fn the_network_export_confirmation_counts_the_policies_too() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::insurance::ops::create_policy(
                conn,
                &support::policy("Rider", "2020-01-01", "2099-01-01", None),
            )
        })
        .unwrap();
    let folder = world.files.path().to_owned();
    let token =
        world.session.hold_pick(world.id(), PickKind::ExportFolder, folder.clone()).unwrap();
    let declined = Answering(ConsentAnswer::Cancel, Default::default());

    export_confirmed(&world, &token, true, &declined).unwrap_err();

    assert_eq!(
        declined.1.lock().unwrap().clone(),
        [ConsentRequest::NetworkExport {
            folder: folder.to_string_lossy().into_owned(),
            records: 2
        }]
    );
}

#[test]
fn an_export_to_a_network_folder_asks_first_naming_the_folder_and_the_records() {
    let world = World::new();
    let folder = world.files.path().to_owned();
    let token =
        world.session.hold_pick(world.id(), PickKind::ExportFolder, folder.clone()).unwrap();
    let declined = Answering(ConsentAnswer::Cancel, Default::default());

    let stopped = export_confirmed(&world, &token, true, &declined).unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    let asked = declined.1.lock().unwrap().clone();
    assert_eq!(
        asked,
        [ConsentRequest::NetworkExport {
            folder: folder.to_string_lossy().into_owned(),
            records: 1
        }]
    );
    let body = asked[0].body();
    assert!(body.contains(&*folder.to_string_lossy()), "{body}");
    assert!(body.contains("1 record "), "{body}");
    assert_eq!(asked[0].confirm_label(), "Export");
    // Unchanged by 017, which calmed only the confirmations to open in another
    // app (017 FR-010): the same text, and still a warning.
    assert!(
        body.ends_with(
            "\u{201D} may be on another computer. HoploDex will write 1 record there, \
             unprotected: anyone who can read that folder can open the export, including \
             whoever runs the computer that shares it."
        ),
        "{body}"
    );
    assert!(matches!(asked[0].dialog_kind(), tauri_plugin_dialog::MessageDialogKind::Warning));

    // Declined, the folder is still chosen; confirmed, it is used up.
    let confirmed = Answering(ConsentAnswer::Open, Default::default());
    assert!(export_confirmed(&world, &token, true, &confirmed).unwrap());
    assert_eq!(confirmed.1.lock().unwrap().len(), 1);
    refused(export_confirmed(&world, &token, true, &confirmed));
}

/// Runs `change` while the confirmation is up, then confirms.
struct ChangingWhileAsked<F>(F);

impl<F: Fn(ConsentRequest) + Send + Sync> Consent for ChangingWhileAsked<F> {
    fn ask(&self, request: ConsentRequest) -> ConsentAnswer {
        (self.0)(request);
        ConsentAnswer::Open
    }
}

/// Confirms an export to a network folder and writes it, as
/// `export_collection` does.
fn export_changing_while_asked(
    world: &World,
    consent: &dyn Consent,
    scope: &str,
    filter: Option<&ListFirearmsInput>,
) -> ExportResult {
    let confirmed = import_export_ops::confirm_export_folder(
        &world.session,
        world.id(),
        consent,
        world.files.path(),
        true,
        scope,
        filter,
    )
    .unwrap();
    world
        .session
        .read(world.id(), |conn| {
            let records = import_export_ops::records_to_write(conn, confirmed, scope, filter)?;
            import_export_ops::export_collection(
                conn,
                world.files.path(),
                "export",
                SpreadsheetFormat::Csv,
                &records,
                &mut |_, _| {},
                &Reach::Unconfined,
            )
        })
        .unwrap()
}

#[test]
fn an_export_writes_the_records_its_confirmation_counted() {
    let world = World::new();
    let id = world.id();
    let other = world
        .session
        .write(id, |conn| {
            firearm_ops::create_firearm(conn, &firearm("Ruger", "10/22", "XYZ789"), false, None)
        })
        .unwrap();
    let filter = ListFirearmsInput { query: Some("Glock".to_owned()), ..Default::default() };
    // Mounted on the matched firearm, the other one would join a new listing.
    let consent = ChangingWhileAsked(|request| {
        assert!(matches!(request, ConsentRequest::NetworkExport { records: 1, .. }));
        world
            .session
            .write(id, |conn| {
                mount_ops::mount_record(
                    conn,
                    &MountRecordInput {
                        item: RecordRef::Firearm(other.id),
                        host: Some(world.owner),
                    },
                )
            })
            .unwrap();
    });

    let written = export_changing_while_asked(&world, &consent, "filtered", Some(&filter));

    assert_eq!(
        (
            written.exported_firearm_count,
            written.exported_accessory_count,
            written.exported_policy_count
        ),
        (1, 0, 0)
    );
    let sheet = std::fs::read_to_string(written.spreadsheet_path).unwrap();
    assert!(sheet.contains("ABC123") && !sheet.contains("XYZ789"), "{sheet}");
}

#[test]
fn an_export_leaves_out_a_record_that_took_a_counted_records_id() {
    let world = World::new();
    let id = world.id();
    let create = |serial: &str, policy: &str| {
        world
            .session
            .write(id, |conn| {
                let firearm = firearm_ops::create_firearm(
                    conn,
                    &firearm("Ruger", "10/22", serial),
                    false,
                    None,
                )?;
                let optic = serde_json::from_value(serde_json::json!({
                    "accessoryKindId": 1, "make": "Vortex", "model": serial, "status": "active"
                }))
                .unwrap();
                let accessory = accessory_ops::create_accessory(conn, &optic, None)?;
                let policy = insurance_ops::create_policy(
                    conn,
                    &support::policy(policy, "2020-01-01", "2099-01-01", None),
                )?;
                Ok([firearm.id, accessory.id, policy.id])
            })
            .unwrap()
    };
    let counted = create("XYZ789", "Counted rider");
    let consent = ChangingWhileAsked(|request| {
        assert!(matches!(request, ConsentRequest::NetworkExport { records: 4, .. }));
        world
            .session
            .write(id, |conn| {
                firearm_ops::delete_firearm(conn, counted[0], true)?;
                accessory_ops::delete_accessory(conn, counted[1], true)?;
                insurance_ops::delete_policy(conn, counted[2], true, None)?;
                for table in ["firearms", "accessories", "insurance_policies"] {
                    rewind_record_numbers(conn, table);
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(create("NEW456", "Later rider"), counted);
    });

    let written = export_changing_while_asked(&world, &consent, "all", None);

    assert_eq!(
        (
            written.exported_firearm_count,
            written.exported_accessory_count,
            written.exported_policy_count
        ),
        (1, 0, 0)
    );
    assert!(written.accessory_spreadsheet_path.is_none());
    assert!(written.policy_spreadsheet_path.is_none());
    let sheet = std::fs::read_to_string(written.spreadsheet_path).unwrap();
    assert!(sheet.contains("ABC123") && !sheet.contains("NEW456"), "{sheet}");
}

#[test]
fn an_export_to_this_computers_own_drives_asks_nothing() {
    let world = World::new();
    let token = world
        .session
        .hold_pick(world.id(), PickKind::ExportFolder, world.files.path().to_owned())
        .unwrap();
    let consent = Answering(ConsentAnswer::Cancel, Default::default());

    assert!(export_confirmed(&world, &token, false, &consent).unwrap());
    assert!(consent.1.lock().unwrap().is_empty());
}

#[test]
fn a_backup_on_a_server_is_checked_only_from_the_databases_own_backup_folder() {
    let world = World::new();
    let config = tempfile::tempdir().unwrap();
    let machine = MachineSettings::load(config.path()).unwrap();

    for backup in
        [r"\\server\share\Mine.hoplodex-backup", r"\\?\C:\Mine.hoplodex-backup", r"\\.\pipe\x"]
    {
        let err = backup_ops::check_backup(
            &world.session,
            &machine,
            backup,
            &support::passphrase(),
            Target::Open(world.id()),
        )
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{backup}: {err:?}");
        assert!(err.message.contains("this database's backups"), "{backup}: {err:?}");
    }
}
