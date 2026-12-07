//! An import saves its rows, and a resolution of its conflicts its records,
//! in transactions of `IMPORT_BATCH_ROWS` (issue #96), and still leaves whole
//! rows only (003 FR-037): a stop commits the rows before it, a failure never
//! leaves part of a row or a mount, and the error says how many are saved.
//! Real SQLCipher files; the failures are SQLite's own, from a full database
//! or a temporary trigger that raises. A sleep's and a lock's cases are in
//! `lock_test.rs`.

use crate::{sheets, support};

use std::cell::{Cell, RefCell};
use std::path::Path;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::import_export::ops::{self, IMPORT_BATCH_ROWS};
use hoplodex_lib::commands::import_export::{ConflictResolution, ImportResult, ImportSessionStore};
use hoplodex_lib::db;
use hoplodex_lib::models::record::RecordRef;
use rusqlite::Connection;
use sheets::{accessory_cells, accessory_table, firearm_cells, firearm_table};
use support::TestDb;
use tempfile::TempDir;

const BATCH: usize = IMPORT_BATCH_ROWS;
/// Two full batches and half of a third.
const ROWS: usize = 2 * BATCH + BATCH / 2;
/// Part-way through the second batch.
const MID: usize = BATCH + BATCH / 2;

fn serial(n: usize) -> String {
    format!("P{n:04}")
}

fn record_id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// Rows 1 to `count`, with `extra(n)`'s cells on row `n`.
fn firearms<'a>(
    dir: &TempDir,
    name: &str,
    count: usize,
    extra: impl Fn(usize) -> Vec<(&'a str, String)>,
) -> std::path::PathBuf {
    let rows: Vec<_> = (1..=count)
        .map(|n| {
            let extra = extra(n);
            let cells: Vec<(&str, &str)> = extra.iter().map(|(k, v)| (*k, v.as_str())).collect();
            firearm_cells("Colt", "Python", &serial(n), &cells)
        })
        .collect();
    sheets::csv_in(dir.path(), name, &firearm_table(&rows))
}

fn plain(dir: &TempDir, count: usize) -> std::path::PathBuf {
    firearms(dir, "firearms.csv", count, |_| Vec::new())
}

struct Run {
    result: Result<ImportResult, CommandError>,
    /// What `record_imported` was told, in order.
    recorded: Vec<u64>,
}

/// Imports `files`, calling `at(rows done)` after each row.
fn import(
    conn: &Connection,
    store: &ImportSessionStore,
    files: &[&Path],
    is_canceled: &dyn Fn() -> bool,
    mut at: impl FnMut(usize),
) -> Run {
    let tables =
        support::read_files(&files.iter().map(|f| sheets::import_file(f)).collect::<Vec<_>>());
    let recorded = RefCell::new(Vec::new());
    let result = ops::import_collection_stoppable(
        conn,
        tables,
        store,
        &mut |done, _| at(done),
        is_canceled,
        &|saved| recorded.borrow_mut().push(saved),
    );
    Run { result, recorded: recorded.into_inner() }
}

fn serials(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT serial_number FROM firearms ORDER BY serial_number")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn imported_count(error: &CommandError) -> u64 {
    error.details.as_deref().map_or(0, |d| d["importedCount"].as_u64().unwrap_or(0))
}

/// Exactly rows 1 to `saved` are in the file, no transaction is left open,
/// and a reopened database says the same.
fn assert_saved_exactly(db: &mut TestDb, saved: usize) {
    let expected: Vec<String> = (1..=saved).map(serial).collect();
    assert!(db.conn.is_autocommit(), "no transaction may be left open");
    assert_eq!(serials(&db.conn), expected);
    db.reopen();
    assert_eq!(serials(&db.conn), expected, "and they are on disk");
}

/// Makes SQLite raise on `event`, undoing the statement (`ABORT`) or the
/// whole transaction (`ROLLBACK`, as a full disk or an I/O error can).
fn raise_on(conn: &Connection, event: &str, when: &str, how: &str) {
    conn.execute_batch(&format!(
        "CREATE TEMP TRIGGER injected AFTER {event} WHEN {when}
         BEGIN SELECT RAISE({how}, 'injected'); END;"
    ))
    .unwrap();
}

// --- Stops -----------------------------------------------------------------------------------------

#[test]
fn a_stop_commits_the_batch_it_is_in_and_reports_those_rows() {
    for (stop_after, commits) in [
        (MID, vec![BATCH as u64, MID as u64]),
        // On a boundary there is nothing left to commit.
        (BATCH, vec![BATCH as u64]),
        (1, vec![1]),
    ] {
        let mut db = TestDb::new();
        let dir = TempDir::new().unwrap();
        let file = plain(&dir, ROWS);
        let stop = Cell::new(false);

        let run = import(&db.conn, &ImportSessionStore::new(), &[&file], &|| stop.get(), |done| {
            stop.set(done == stop_after)
        });

        let stopped = run.result.unwrap_err();
        assert_eq!(stopped.code, "OPERATION_STOPPED");
        assert_eq!(imported_count(&stopped), stop_after as u64);
        assert_eq!(run.recorded, commits, "only committed rows are recorded as saved");
        assert_saved_exactly(&mut db, stop_after);
    }
}

#[test]
fn a_process_that_dies_in_a_batch_leaves_the_committed_batches_whole() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let file = plain(&dir, ROWS);
    let crashed = TempDir::new().unwrap();
    let copy = crashed.path().join(TestDb::FILE_NAME);

    // The database and its journal as they are part-way through a batch: what
    // a process that died there would leave.
    import(&db.conn, &ImportSessionStore::new(), &[&file], &|| false, |done| {
        if done == MID {
            std::fs::copy(db.path(), &copy).unwrap();
            let journal = format!("{}-journal", TestDb::FILE_NAME);
            std::fs::copy(db.dir().join(&journal), crashed.path().join(&journal)).unwrap();
        }
    })
    .result
    .unwrap();

    let conn = db::open_database(&copy, &support::passphrase(), &support::test_machine(), false)
        .unwrap()
        .expect_ready();
    assert_eq!(serials(&conn), (1..=BATCH).map(serial).collect::<Vec<_>>());
    let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(check, "ok");
}

// --- Failures --------------------------------------------------------------------------------------

#[test]
fn a_row_that_fails_the_run_keeps_the_rows_before_it_and_nothing_of_itself() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let file = plain(&dir, ROWS);
    raise_on(
        &db.conn,
        "INSERT ON firearms",
        &format!("NEW.serial_number = '{}'", serial(MID)),
        "ABORT",
    );

    let run = import(&db.conn, &ImportSessionStore::new(), &[&file], &|| false, |_| {});

    assert_eq!(imported_count(&run.result.unwrap_err()), MID as u64 - 1);
    assert_eq!(run.recorded, [BATCH as u64, MID as u64 - 1]);
    assert_saved_exactly(&mut db, MID - 1);
}

#[test]
fn a_failure_that_rolls_the_batch_back_reports_only_the_committed_rows() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let file = plain(&dir, ROWS);
    raise_on(
        &db.conn,
        "INSERT ON firearms",
        &format!("NEW.serial_number = '{}'", serial(MID)),
        "ROLLBACK",
    );

    let run = import(&db.conn, &ImportSessionStore::new(), &[&file], &|| false, |_| {});

    assert_eq!(imported_count(&run.result.unwrap_err()), BATCH as u64);
    assert_eq!(run.recorded, [BATCH as u64]);
    assert_saved_exactly(&mut db, BATCH);
}

/// #304: a failed lookup while a row is read puts HoploDex's words in the
/// row error, never SQLite's text.
#[test]
fn a_row_whose_lookup_fails_carries_no_database_text() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let file = firearms(&dir, "firearms.csv", 1, |_| vec![("registered_as", "Class".to_owned())]);
    // A temp table shadows the real one, so the lookup's `name` column fails
    // with "no such column" in SQLite's own words.
    db.conn.execute_batch("CREATE TEMP TABLE registration_classes (other TEXT);").unwrap();

    let run = import(&db.conn, &ImportSessionStore::new(), &[&file], &|| false, |_| {});

    let result = run.result.unwrap();
    assert_eq!(result.row_errors.len(), 1);
    let message = &result.row_errors[0].message;
    assert!(message.starts_with("Couldn't look up the classification"), "{message}");
    for leaked in ["no such column", "registration_classes", "SQLite", "Database error"] {
        assert!(!message.contains(leaked), "{leaked} in {message}");
    }
}

#[test]
fn a_full_database_part_way_through_reports_exactly_what_is_saved() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    // About a page a row, so the database fills up part-way.
    let notes = "n".repeat(3_000);
    let file = firearms(&dir, "firearms.csv", ROWS, |_| vec![("notes", notes.clone())]);
    let pages = count(&db.conn, "PRAGMA page_count");
    count(&db.conn, &format!("PRAGMA max_page_count = {}", pages + 300));

    let run = import(&db.conn, &ImportSessionStore::new(), &[&file], &|| false, |_| {});

    let failed = run.result.unwrap_err();
    assert_eq!(failed.code, "DISK_FULL");
    let saved = imported_count(&failed) as usize;
    assert!((BATCH..ROWS).contains(&saved), "filled part-way: {saved}");
    assert_eq!(run.recorded.last(), Some(&(saved as u64)));
    assert_saved_exactly(&mut db, saved);
}

// --- Replacing existing records --------------------------------------------------------------------

/// `count` firearms, imported, then a second file whose rows match them, with
/// `extra(n)`'s cells: its conflicts wait in the returned store.
fn matching<'a>(
    db: &TestDb,
    dir: &TempDir,
    count: usize,
    extra: impl Fn(usize) -> Vec<(&'a str, String)>,
) -> (ImportSessionStore, ImportResult) {
    let store = ImportSessionStore::new();
    let first = plain(dir, count);
    import(&db.conn, &store, &[&first], &|| false, |_| {}).result.unwrap();
    let second = firearms(dir, "again.csv", count, extra);
    let again = import(&db.conn, &store, &[&second], &|| false, |_| {}).result.unwrap();
    assert_eq!(again.conflicts.len(), count);
    (store, again)
}

fn replaced(_: usize) -> Vec<(&'static str, String)> {
    vec![("estimated_value", "900".to_owned())]
}

/// The serial numbers of the firearms the second file has replaced.
fn replaced_serials(conn: &Connection) -> i64 {
    count(conn, "SELECT count(*) FROM firearms WHERE estimated_value = 900")
}

/// Exactly the first `saved` matches are replaced.
fn assert_replaced_exactly(db: &mut TestDb, saved: usize, total: usize) {
    assert!(db.conn.is_autocommit(), "no transaction may be left open");
    db.reopen();
    assert_eq!(count(&db.conn, "SELECT count(*) FROM firearms"), total as i64);
    assert_eq!(replaced_serials(&db.conn), saved as i64);
    let last: Option<String> = db
        .conn
        .query_row("SELECT max(serial_number) FROM firearms WHERE estimated_value = 900", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(last, Some(serial(saved)), "in the file's order, none skipped");
}

#[test]
fn a_stopped_replace_commits_its_batch_and_reports_those_records() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (store, again) = matching(&db, &dir, ROWS, replaced);
    let asked = Cell::new(0);
    let recorded = RefCell::new(Vec::new());

    let stopped = ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &again.session_id,
        &[],
        Some("overwrite"),
        // Asked before each match.
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > MID
        },
        &|saved| recorded.borrow_mut().push(saved),
    )
    .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(imported_count(&stopped), MID as u64);
    assert_eq!(stopped.details.as_deref().unwrap()["undecidedCount"], ROWS - MID);
    assert_eq!(*recorded.borrow(), [BATCH as u64, MID as u64]);
    assert_replaced_exactly(&mut db, MID, ROWS);
}

/// An accessory mounted on firearm `n`, and a resolution that replaces that
/// firearm with its disposed row, disposing of the accessory with it.
fn dispose_with_accessory(
    db: &TestDb,
    again: &ImportResult,
    n: usize,
    acquired: Option<&str>,
) -> (i64, ConflictResolution) {
    let kind = count(&db.conn, "SELECT min(id) FROM accessory_kinds");
    let host =
        count(&db.conn, &format!("SELECT id FROM firearms WHERE serial_number = '{}'", serial(n)));
    let accessory = accessory_ops::create_accessory(
        &db.conn,
        &serde_json::from_value(serde_json::json!({
            "accessoryKindId": kind,
            "make": "Make",
            "model": "Model",
            "status": "active",
            "acquisitionDate": acquired,
            "mountedOn": { "kind": "firearm", "id": host },
        }))
        .unwrap(),
        None,
    )
    .unwrap();
    let resolution = ConflictResolution {
        conflict_id: again.conflicts[n - 1].conflict_id.clone(),
        action: "overwrite".into(),
        with_mounted: vec![RecordRef::Accessory(accessory.id)],
    };
    (accessory.id, resolution)
}

/// Row `n`'s cells dispose of its firearm.
fn disposing(row: usize) -> impl Fn(usize) -> Vec<(&'static str, String)> {
    move |n| {
        let mut cells = replaced(n);
        if n == row {
            cells.extend([
                ("status", "disposed".to_owned()),
                ("disposition_type", "Sold".to_owned()),
                ("disposition_date", "2021-04-05".to_owned()),
                ("disposition_recipient", "A buyer".to_owned()),
            ]);
        }
        cells
    }
}

/// Firearm `n` and the accessory are as they were: active, and mounted.
fn assert_untouched(conn: &Connection, n: usize, accessory: i64) {
    let active = format!(
        "SELECT count(*) FROM firearms f JOIN mounts m ON m.host_firearm_id = f.id
         JOIN accessories a ON a.id = m.item_accessory_id
         WHERE f.serial_number = '{}' AND a.id = {accessory}
           AND f.status = 'active' AND a.status = 'active' AND f.estimated_value = 500",
        serial(n)
    );
    assert_eq!(count(conn, &active), 1, "no part of the row's replace may stand");
}

#[test]
fn a_replace_that_fails_in_a_batch_leaves_no_part_of_its_row_or_mount() {
    for (how, saved) in [("ABORT", MID - 1), ("ROLLBACK", BATCH)] {
        let mut db = TestDb::new();
        let dir = TempDir::new().unwrap();
        let (store, again) = matching(&db, &dir, ROWS, disposing(MID));
        let (accessory, resolution) = dispose_with_accessory(&db, &again, MID, None);
        // After the firearm is saved and its mount removed, as the accessory
        // mounted on it is disposed of too.
        raise_on(&db.conn, "UPDATE OF status ON accessories", "NEW.status = 'disposed'", how);

        let failed = ops::resolve_import_conflicts(
            &db.conn,
            &store,
            &again.session_id,
            &[resolution],
            Some("overwrite"),
        )
        .unwrap_err();

        assert_eq!(imported_count(&failed), saved as u64, "{how}");
        assert_replaced_exactly(&mut db, saved, ROWS);
        assert_untouched(&db.conn, MID, accessory);
    }
}

#[test]
fn a_replace_refused_in_a_batch_is_left_undecided_and_the_others_are_saved() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (store, again) = matching(&db, &dir, ROWS, disposing(MID));
    // Acquired after the row disposes of it, so disposing of it is refused.
    let (accessory, resolution) = dispose_with_accessory(&db, &again, MID, Some("2022-01-01"));

    let result = ops::resolve_import_conflicts(
        &db.conn,
        &store,
        &again.session_id,
        &[resolution],
        Some("overwrite"),
    )
    .unwrap();

    assert_eq!(result.resolved_count, ROWS - 1);
    assert_eq!(result.unresolved.len(), 1, "{:?}", result.unresolved);
    assert!(db.conn.is_autocommit());
    db.reopen();
    assert_eq!(replaced_serials(&db.conn), ROWS as i64 - 1);
    assert_untouched(&db.conn, MID, accessory);
}

// --- Mounts across batches -------------------------------------------------------------------------

/// How many accessories each mount on one of the first firearms.
const MOUNTED: usize = 10;

/// `ROWS` firearms with identifiers, and `mounted` accessories, whose rows
/// come in a later batch than their hosts'. The last firearm is mounted on
/// the first.
fn mounted_files(dir: &TempDir, mounted: usize) -> (std::path::PathBuf, std::path::PathBuf) {
    let firearms = firearms(dir, "firearms.csv", ROWS, |n| {
        let mut cells = vec![("record_id", record_id(n))];
        if n == ROWS {
            cells.push(("mounted_on", record_id(1)));
        }
        cells
    });
    let rows: Vec<_> =
        (1..=mounted).map(|n| accessory_cells("Optic", &[("mounted_on", &record_id(n))])).collect();
    (firearms, sheets::csv_in(dir.path(), "accessories.csv", &accessory_table(&rows)))
}

/// Mounts whose accessory and host both exist and are active.
fn whole_mounts(conn: &Connection) -> (i64, i64) {
    (
        count(conn, "SELECT count(*) FROM mounts"),
        count(
            conn,
            "SELECT count(*) FROM mounts m
             JOIN firearms host ON host.id = m.host_firearm_id AND host.status = 'active'",
        ),
    )
}

#[test]
fn mounts_between_rows_of_different_batches_are_made() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = mounted_files(&dir, MOUNTED);

    let run =
        import(&db.conn, &ImportSessionStore::new(), &[&firearms, &accessories], &|| false, |_| {});

    let result = run.result.unwrap();
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.imported_count, ROWS + MOUNTED);
    assert!(db.conn.is_autocommit());
    db.reopen();
    let all = MOUNTED as i64 + 1;
    assert_eq!(whole_mounts(&db.conn), (all, all));
}

#[test]
fn a_stop_between_a_host_s_batch_and_its_item_s_leaves_no_mount() {
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = mounted_files(&dir, MOUNTED);
    let stop = Cell::new(false);

    let run = import(
        &db.conn,
        &ImportSessionStore::new(),
        &[&firearms, &accessories],
        &|| stop.get(),
        |done| stop.set(done == MID),
    );

    assert_eq!(imported_count(&run.result.unwrap_err()), MID as u64);
    assert_eq!(count(&db.conn, "SELECT count(*) FROM mounts"), 0);
    assert_saved_exactly(&mut db, MID);
}

#[test]
fn a_stop_while_mounting_keeps_every_row_and_the_mounts_made_before_it() {
    const MADE: i64 = 3;
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = mounted_files(&dir, MOUNTED);
    // Asked before each row and then before each mount.
    let asked = Cell::new(0);

    let run = import(
        &db.conn,
        &ImportSessionStore::new(),
        &[&firearms, &accessories],
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > ROWS + MOUNTED + MADE as usize
        },
        |_| {},
    );

    let stopped = run.result.unwrap_err();
    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(imported_count(&stopped), (ROWS + MOUNTED) as u64);
    assert!(db.conn.is_autocommit());
    db.reopen();
    assert_eq!(count(&db.conn, "SELECT count(*) FROM firearms"), ROWS as i64);
    assert_eq!(count(&db.conn, "SELECT count(*) FROM accessories"), MOUNTED as i64);
    assert_eq!(whole_mounts(&db.conn), (MADE, MADE));
}

#[test]
fn a_failure_while_mounting_loses_only_the_batch_of_mounts_it_is_in() {
    // Accessories on as many firearms: more mounts than one batch.
    const MANY: usize = MID;
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = mounted_files(&dir, MANY);
    raise_on(
        &db.conn,
        "INSERT ON mounts",
        &format!("(SELECT count(*) FROM mounts) = {MANY}"),
        "ROLLBACK",
    );

    let run =
        import(&db.conn, &ImportSessionStore::new(), &[&firearms, &accessories], &|| false, |_| {});

    assert_eq!(imported_count(&run.result.unwrap_err()), (ROWS + MANY) as u64);
    assert!(db.conn.is_autocommit());
    db.reopen();
    assert_eq!(count(&db.conn, "SELECT count(*) FROM accessories"), MANY as i64);
    let kept = BATCH as i64 - 1;
    assert_eq!(whole_mounts(&db.conn), (kept, kept), "the committed batch of mounts stays");
}

// --- Mounts after a failure (issue #303) -----------------------------------------------------------

#[test]
fn a_failure_while_saving_rows_still_mounts_the_rows_saved_before_it() {
    const SAVED: i64 = 4;
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = mounted_files(&dir, MOUNTED);
    // The fifth accessory's row fails the run: four are saved before it.
    raise_on(
        &db.conn,
        "INSERT ON accessories",
        &format!("(SELECT count(*) FROM accessories) = {}", SAVED + 1),
        "ABORT",
    );

    let run =
        import(&db.conn, &ImportSessionStore::new(), &[&firearms, &accessories], &|| false, |_| {});

    assert_eq!(imported_count(&run.result.unwrap_err()), ROWS as u64 + SAVED as u64);
    assert!(db.conn.is_autocommit());
    db.reopen();
    assert_eq!(count(&db.conn, "SELECT count(*) FROM accessories"), SAVED);
    // The four accessories' mounts, and the last firearm's on the first.
    assert_eq!(whole_mounts(&db.conn), (SAVED + 1, SAVED + 1));
}

#[test]
fn a_failure_while_replacing_leaves_the_records_saved_before_it_mounted_as_their_rows_say() {
    const ITEMS: usize = 3;
    let mut db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let item = |n: usize| format!("{:08x}-0000-4000-8000-000000000000", 0x100 + n);
    // Firearm `n` carries accessory `n`; the second file has the same rows,
    // changed, so each matches the record it made.
    let files = |name: &str, model: &str| {
        let firearms = firearms(&dir, &format!("{name}-firearms.csv"), ITEMS, |n| {
            vec![("record_id", record_id(n)), ("model", model.to_owned())]
        });
        let rows: Vec<_> = (1..=ITEMS)
            .map(|n| {
                accessory_cells(
                    "Optic",
                    &[("record_id", &item(n)), ("model", model), ("mounted_on", &record_id(n))],
                )
            })
            .collect();
        let accessories =
            sheets::csv_in(dir.path(), &format!("{name}-accessories.csv"), &accessory_table(&rows));
        (firearms, accessories)
    };
    let store = ImportSessionStore::new();
    let (firearms, accessories) = files("first", "Python");
    import(&db.conn, &store, &[&firearms, &accessories], &|| false, |_| {}).result.unwrap();
    assert_eq!(whole_mounts(&db.conn), (ITEMS as i64, ITEMS as i64));
    let (firearms, accessories) = files("second", "Anaconda");
    let again =
        import(&db.conn, &store, &[&firearms, &accessories], &|| false, |_| {}).result.unwrap();
    assert_eq!(again.conflicts.len(), 2 * ITEMS);
    // The last accessory's save fails the run, after the others are saved.
    raise_on(&db.conn, "UPDATE ON accessories", &format!("NEW.uid = '{}'", item(ITEMS)), "ABORT");

    let failed = ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &again.session_id,
        &[],
        Some("overwrite"),
        &|| false,
        &|_| {},
    )
    .unwrap_err();

    // The firearms and all but the last accessory are saved, and every
    // accessory is still on its firearm: the saved ones re-mounted by their
    // rows, the last never touched.
    assert_eq!(imported_count(&failed), 2 * ITEMS as u64 - 1);
    assert!(db.conn.is_autocommit());
    db.reopen();
    assert_eq!(count(&db.conn, "SELECT count(*) FROM accessories WHERE model = 'Anaconda'"), 2);
    assert_eq!(whole_mounts(&db.conn), (ITEMS as i64, ITEMS as i64));
}

#[test]
fn a_failure_does_not_mount_by_a_label_an_unreached_row_shares() {
    // 038 FR-007
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let hosts = [
        firearm_cells("Colt", "Python", &serial(1), &[]),
        firearm_cells("Colt", "Python", &serial(2), &[]),
    ];
    let hosts = sheets::with_label(&firearm_table(&hosts), &["twin", "alone"]);
    let items = [
        accessory_cells("Optic", &[("model", "Shared"), ("mounted_on", "twin")]),
        accessory_cells("Optic", &[("model", "Single"), ("mounted_on", "alone")]),
        accessory_cells("Optic", &[("model", "Fails")]),
        accessory_cells("Optic", &[("model", "Unreached")]),
    ];
    let items = sheets::with_label(&accessory_table(&items), &["", "", "", "twin"]);
    let hosts = sheets::csv_in(dir.path(), "firearms.csv", &hosts);
    let items = sheets::csv_in(dir.path(), "accessories.csv", &items);
    raise_on(&db.conn, "INSERT ON accessories", "NEW.model = 'Fails'", "ABORT");

    let run = import(&db.conn, &ImportSessionStore::new(), &[&hosts, &items], &|| false, |_| {});

    assert_eq!(imported_count(&run.result.unwrap_err()), 4);
    let mounted: String = db
        .conn
        .query_row(
            "SELECT group_concat(a.model) FROM mounts m
             JOIN accessories a ON a.id = m.item_accessory_id",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(mounted, "Single");
}

#[test]
fn a_rolled_back_overwrite_does_not_stop_a_record_following_its_label() {
    // 038 FR-006: the duplicate is in the first batch; the overwrite of the
    // mounted record is in the second, which is rolled back.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let store = ImportSessionStore::new();
    let first = plain(&dir, BATCH + 1);
    import(&db.conn, &store, &[&first], &|| false, |_| {}).result.unwrap();
    let host: String = db
        .conn
        .query_row("SELECT uid FROM firearms WHERE serial_number = ?1", [serial(1)], |r| r.get(0))
        .unwrap();
    // Matched by its ID, with no serial number, so it can be added as a duplicate.
    let mut rows = vec![firearm_cells("Colt", "Python", "", &[("record_id", &host)])];
    rows.extend((2..=BATCH).map(|n| firearm_cells("Colt", "Python", &serial(n), &[])));
    let rider = firearm_cells("Colt", "Python", "RIDER", &[("mounted_on", "host")]);
    rows.extend([rider.clone(), rider]);
    rows.push(firearm_cells("Colt", "Python", &serial(BATCH + 1), &[]));
    let mut labels = vec![""; rows.len()];
    labels[0] = "host";
    let table = sheets::with_label(&firearm_table(&rows), &labels);
    let second = sheets::csv_in(dir.path(), "again.csv", &table);
    let again = import(&db.conn, &store, &[&second], &|| false, |_| {}).result.unwrap();
    assert_eq!(again.conflicts.len(), BATCH + 2);
    raise_on(
        &db.conn,
        "UPDATE ON firearms",
        &format!("NEW.serial_number = '{}'", serial(BATCH + 1)),
        "ROLLBACK",
    );

    let duplicate = ConflictResolution {
        conflict_id: again.conflicts[0].conflict_id.clone(),
        action: "duplicate".into(),
        with_mounted: Vec::new(),
    };
    let failed = ops::resolve_import_conflicts(
        &db.conn,
        &store,
        &again.session_id,
        &[duplicate],
        Some("overwrite"),
    )
    .unwrap_err();

    assert_eq!(imported_count(&failed), BATCH as u64);
    let on_the_duplicate = "SELECT count(*) FROM mounts m
         JOIN firearms item ON item.id = m.item_firearm_id AND item.serial_number = 'RIDER'
         WHERE m.host_firearm_id = (SELECT max(id) FROM firearms)";
    assert_eq!(count(&db.conn, on_the_duplicate), 1);
}
