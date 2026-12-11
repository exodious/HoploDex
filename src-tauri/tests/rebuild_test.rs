//! Issue #417: the rebuilt copy holds nothing that was deleted, and a database
//! an earlier release made is switched to incremental reclaim as it upgrades.
//! A program of its own: the stored release database is keyed with the pinned
//! KDF, which a `test-kdf` build can choose only for a whole process.
//!
//! Written before the code. What it assumes that is not there yet:
//! - `services::rebuild::write_copy(&Connection, &Path) -> rusqlite::Result<()>`:
//!   writes the database open on the connection to a new file, keyed as it is,
//!   with incremental reclaim on;
//! - `upgrade:progress` has a phase `rewriting`, between `backingUp` and
//!   `upgrading`.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db::cipher;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::rebuild;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::Connection;
use support::{
    ManualClock, TestDb, TestEvents, firearm, one_at_a_time_with_the_real_kdf, test_session_at,
};
use tempfile::TempDir;

// --- What a rebuild leaves behind ------------------------------------------------

fn pragma<T: rusqlite::types::FromSql>(conn: &Connection, name: &str) -> T {
    conn.query_row(&format!("PRAGMA {name}"), [], |r| r.get(0)).unwrap()
}

/// A plaintext copy of `db`, open with the pragmas the app's own connection
/// has: its raw bytes are the decrypted pages, free and unused space included.
fn plaintext_twin(db: &TestDb, path: &Path) -> Connection {
    let auto_vacuum: i64 = pragma(&db.conn, "auto_vacuum");
    db.conn.execute("ATTACH DATABASE ?1 AS twin KEY ''", [path.to_str().unwrap()]).unwrap();
    db.conn.execute_batch(&format!("PRAGMA twin.auto_vacuum = {auto_vacuum}")).unwrap();
    db.conn.query_row("SELECT sqlcipher_export('twin')", [], |_| Ok(())).unwrap();
    db.conn.execute("DETACH DATABASE twin", []).unwrap();
    let conn = Connection::open(path).unwrap();
    for name in ["foreign_keys", "secure_delete", "journal_size_limit"] {
        let value: i64 = pragma(&db.conn, name);
        conn.query_row(&format!("PRAGMA {name} = {value}"), [], |_| Ok(()))
            .or_else(|err| match err {
                rusqlite::Error::QueryReturnedNoRows => Ok(()),
                other => Err(other),
            })
            .unwrap();
    }
    let locking: String = pragma(&db.conn, "locking_mode");
    conn.query_row(&format!("PRAGMA locking_mode = {locking}"), [], |_| Ok(())).unwrap();
    conn
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
}

#[test]
fn a_rebuilt_copy_holds_nothing_that_was_deleted() {
    let _serial = one_at_a_time_with_the_real_kdf();
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("twin.hoplodex");
    let conn = plaintext_twin(&db, &path);
    assert_eq!(pragma::<i64>(&conn, "auto_vacuum"), 2, "deletes must not rebuild the file");

    // A record deleted through the app.
    let record =
        firearms::create_firearm(&conn, &firearm("Glock", "19", "WIPE-ME-414"), false, None)
            .unwrap();
    firearms::delete_firearm(&conn, record.id, true).unwrap();
    // Enough indexed, variable-size rows, edited and deleted, that SQLite
    // rearranges pages and leaves old copies of rows in their unused space.
    conn.execute_batch(
        "CREATE TABLE churn (id INTEGER PRIMARY KEY, v TEXT); CREATE INDEX churn_v ON churn (v)",
    )
    .unwrap();
    let mut x = 12_345u64;
    let mut next = move |below: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % below
    };
    let value = |i: u64, len: u64| format!("V{i:06}x{}", ".".repeat(len as usize));
    const ROWS: u64 = 20_000;
    conn.execute_batch("BEGIN").unwrap();
    for i in 0..ROWS {
        conn.execute("INSERT INTO churn VALUES (?1, ?2)", (i as i64, value(i, next(300)))).unwrap();
    }
    for _ in 0..ROWS {
        let i = next(ROWS);
        conn.execute("UPDATE churn SET v = ?2 WHERE id = ?1", (i as i64, value(i, next(900))))
            .unwrap();
    }
    conn.execute_batch("COMMIT").unwrap();
    let doomed: Vec<u64> = (0..ROWS).filter(|_| next(2) == 0).collect();
    for chunk in doomed.chunks(100) {
        conn.execute_batch("BEGIN").unwrap();
        for &i in chunk {
            conn.execute("DELETE FROM churn WHERE id = ?1", [i as i64]).unwrap();
        }
        conn.execute_batch("COMMIT").unwrap();
        // The reclaim a delete does, stepped until it is done.
        let mut reclaim = conn.prepare("PRAGMA incremental_vacuum").unwrap();
        let mut rows = reclaim.query([]).unwrap();
        while rows.next().unwrap().is_some() {}
    }
    let left = |bytes: &[u8]| {
        let found: std::collections::HashSet<&[u8]> =
            bytes.windows(8).filter(|w| w[0] == b'V' && w[7] == b'x').collect();
        doomed.iter().filter(|&&i| found.contains(format!("V{i:06}x").as_bytes())).count()
    };
    // Guard: the search can see what incremental reclaim leaves.
    assert!(
        left(&fs::read(&path).unwrap()) > 0,
        "nothing was left to clear: the test proves nothing"
    );

    let copy = dir.path().join("copy.hoplodex");
    rebuild::write_copy(&conn, &copy).unwrap();

    let bytes = fs::read(&copy).unwrap();
    assert_eq!(left(&bytes), 0, "deleted values are in the rebuilt copy");
    assert!(!contains(&bytes, "WIPE-ME-414"), "a deleted record is in the rebuilt copy");
    let rebuilt = Connection::open(&copy).unwrap();
    assert_eq!(pragma::<i64>(&rebuilt, "auto_vacuum"), 2);
    let count = |conn: &Connection| -> i64 {
        conn.query_row("SELECT count(*) FROM churn", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(count(&rebuilt), (ROWS - doomed.len() as u64) as i64);
}

// --- The switch as an earlier release's database upgrades -------------------------

const PASSPHRASE: &str = "release fixture 0.3.0";

struct Older {
    dir: TempDir,
    _config: TempDir,
    machine: MachineSettings,
    session: Session,
    events: std::sync::Arc<TestEvents>,
}

impl Older {
    /// The stored 0.3.0 database, copied to a folder of its own.
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-09-25T14:30:05+02:00");
        let (session, events) = test_session_at(&config.path().join("opened-documents"), clock);
        let older = Self {
            dir: TempDir::new().unwrap(),
            machine: MachineSettings::load(config.path()).unwrap(),
            _config: config,
            session,
            events,
        };
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases/0.3.0.hoplodex");
        fs::copy(fixture, older.path()).unwrap();
        older
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("Older.hoplodex")
    }

    fn open(&self) -> Result<(), CommandError> {
        let typed = Passphrase::from_input(PASSPHRASE.to_owned());
        lifecycle::open(&self.session, &self.machine, &self.path(), &typed, false)
    }

    /// Opens, is asked, and upgrades.
    fn upgrade(&self) -> Result<(), CommandError> {
        let asked = self.open().expect_err("a database from 0.3.0 asks to upgrade");
        assert_eq!(asked.code, "UPGRADE_NEEDED", "{asked:?}");
        let id = asked.details.as_deref().unwrap()["awaitingId"].as_u64().unwrap();
        databases::upgrade_database(&self.session, &self.machine, id, None).map(|_| ())
    }
}

/// A closed file as it is: what reclaim it has and what it holds.
fn contents(path: &Path) -> (i64, Vec<String>) {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "key", PASSPHRASE).unwrap();
    cipher::apply_cipher_settings(&conn, "main").unwrap();
    let sql = "SELECT 'f ' || uid FROM firearms
               UNION ALL SELECT 'p ' || hex(original_bytes) FROM photos
               UNION ALL SELECT 'd ' || hex(file_bytes) FROM document_attachments
               UNION ALL SELECT 'i ' || name FROM insurance_policies ORDER BY 1";
    let mut stmt = conn.prepare(sql).unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    (pragma(&conn, "auto_vacuum"), rows)
}

#[test]
fn a_database_from_an_earlier_release_is_switched_as_it_upgrades() {
    let _serial = one_at_a_time_with_the_real_kdf();
    let older = Older::new();
    let (auto_vacuum, before) = contents(&older.path());
    assert_eq!(auto_vacuum, 0);

    older.upgrade().unwrap();

    let heard = older.events.payloads("upgrade:progress");
    let mut phases: Vec<&str> = heard.iter().map(|p| p["phase"].as_str().unwrap()).collect();
    phases.dedup();
    assert_eq!(phases, ["backingUp", "rewriting", "upgrading"]);
    let rewritten: Vec<(u64, u64)> = heard
        .iter()
        .filter(|p| p["phase"] == "rewriting")
        .map(|p| (p["processed"].as_u64().unwrap(), p["total"].as_u64().unwrap()))
        .collect();
    assert!(rewritten.windows(2).all(|pair| pair[0].0 <= pair[1].0), "{rewritten:?}");
    assert!(rewritten.iter().all(|&(done, total)| total > 0 && done <= total), "{rewritten:?}");
    let last = rewritten.last().unwrap();
    assert_eq!(last.0, last.1, "the bar never filled");

    lifecycle::quit(&older.session, &older.machine);
    assert_eq!(contents(&older.path()), (2, before));
}

#[test]
fn a_rewrite_that_fails_leaves_the_database_as_it_was_and_asks_again() {
    let _serial = one_at_a_time_with_the_real_kdf();
    let older = Older::new();
    let before = contents(&older.path());
    // No room beside the database for the rewrite; the backup folder, one
    // level down, has room.
    let folder = older.dir.path().to_owned();
    let space =
        disk_space::testing::fake_available_space(move |dir| (dir == folder).then_some(4096));

    older.upgrade().expect_err("there is no room to rewrite the file");
    drop(space);

    assert!(!older.session.is_open());
    assert_eq!(contents(&older.path()), before);
    let again = older.open().expect_err("it asks again");
    assert_eq!(again.code, "UPGRADE_NEEDED", "{again:?}");
}
