//! Each stored release's database upgrades to this build without losing a value
//! (009 US4-3, 009 FR-023, 009 SC-004, 009 research.md §12). The stored databases
//! are `tests/fixtures/releases/<release>.hoplodex`, made by
//! `examples/release_fixture.rs` and keyed with the pinned KDF, so this is a
//! test program of its own (`Cargo.toml`): every test here keys with the pinned
//! KDF, in a `test-kdf` build too (`support::one_at_a_time_with_the_real_kdf`),
//! and that applies to a whole process.
//!
//! Select it with `-E 'binary(release_upgrade_test)'` or
//! `--test release_upgrade_test`.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::APP_VERSION;
use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::{ListAccessoriesInput, ops as accessories};
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::{ListFirearmsInput, ops as firearms};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::db;
use hoplodex_lib::db::cipher::CIPHER_SETTINGS;
use hoplodex_lib::db::upgrade::{self, UpgradeError, testing};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::record_id;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use sha2::{Digest, Sha256};
use support::{ManualClock, TestDb, one_at_a_time_with_the_real_kdf as one_at_a_time};
use tempfile::TempDir;

/// A stored release database: its release, file and passphrase
/// (`examples/release_fixture.rs`). A later release adds its own.
struct Release {
    version: &'static str,
    file: &'static str,
    passphrase: &'static str,
}

const RELEASES: &[Release] = &[
    Release { version: "0.1.0", file: "0.1.0.hoplodex", passphrase: "release fixture 0.1.0" },
    Release { version: "0.1.1", file: "0.1.1.hoplodex", passphrase: "release fixture 0.1.1" },
    Release { version: "0.2.0", file: "0.2.0.hoplodex", passphrase: "release fixture 0.2.0" },
    Release { version: "0.3.0", file: "0.3.0.hoplodex", passphrase: "release fixture 0.3.0" },
];

fn fixture_path(release: &Release) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases").join(release.file)
}

/// `path` read with a raw keyed connection, read-only: the key and the pinned
/// cipher settings (whatever this build's KDF, since a shipped build keyed the
/// fixture), and no upgrade step run.
fn raw_connection(path: &Path, passphrase: &str) -> Connection {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .unwrap();
    conn.pragma_update(None, "key", passphrase).unwrap();
    for (name, value) in CIPHER_SETTINGS {
        conn.pragma_update(None, name, value).unwrap();
    }
    conn
}

/// A copy of the release's database in a temp directory, read raw.
fn raw_fixture() -> (TempDir, Connection) {
    let release = &RELEASES[0];
    let dir = TempDir::new().unwrap();
    let copy = dir.path().join(release.file);
    fs::copy(fixture_path(release), &copy).expect("the stored 0.1.0 database");
    let conn = raw_connection(&copy, release.passphrase);
    (dir, conn)
}

/// Every object in `sqlite_schema` as `type name: sql`, in a fixed order.
fn schema(conn: &Connection) -> Vec<String> {
    conn.prepare(
        "SELECT type || ' ' || name || ': ' || coalesce(sql, '') FROM sqlite_schema
         ORDER BY type, name",
    )
    .unwrap()
    .query_map([], |row| row.get(0))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn migration_names(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT name FROM schema_migrations ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// #197: every day and time a released database stores, written by chrono,
/// reads and writes back byte for byte now that jiff reads it.
#[test]
fn every_stored_day_and_time_of_a_release_reads_back_unchanged() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let dir = TempDir::new().unwrap();
        let copy = dir.path().join(release.file);
        fs::copy(fixture_path(release), &copy).unwrap();
        let checked =
            support::assert_stored_times_read_back(&raw_connection(&copy, release.passphrase));
        assert!(checked.days > 0 && checked.utc_times > 0, "{}: {checked:?}", release.version);
    }
}

/// 009 FR-023, research.md §12: until 0.1.0's records are merged, before its
/// first release candidate, the layout still changes in place (CLAUDE.md), so
/// the stored 0.1.0 database has to be what a new database is. From then on it
/// is never regenerated, later steps upgrade it, and this check stops applying
/// to it.
#[test]
fn release_fixture_matches_layout() {
    if include_str!("../core/src/db/migrations/released.txt")
        .lines()
        .any(|l| l.starts_with("tests/fixtures/releases/0.1.0.hoplodex "))
    {
        return;
    }
    let _serial = one_at_a_time();
    let (_dir, fixture) = raw_fixture();
    let new = TestDb::new();

    let (stored, current) = (schema(&fixture), schema(&new.conn));
    let hint = "src-tauri/tests/fixtures/releases/0.1.0.hoplodex is out of step with the layout a \
                new database has (until 0.1.0's records are merged the layout changes in place); rerun \
                `cargo run --example release_fixture` and commit the result";
    assert!(stored.len() > 20, "the fixture's schema was not read");
    assert_eq!(stored, current, "{hint}: sqlite_schema differs");
    assert_eq!(
        migration_names(&fixture),
        migration_names(&new.conn),
        "{hint}: schema_migrations differs"
    );
}

// ---------------------------------------------------------------------------
// A picture of a database that two copies can be compared by
// ---------------------------------------------------------------------------

/// One cell: a blob by its SHA-256, so a photo's bytes are compared without
/// being held.
#[derive(Debug, Clone, PartialEq)]
enum Cell {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(String),
}

impl Cell {
    fn is_null(&self) -> bool {
        matches!(self, Cell::Null)
    }
}

impl From<Value> for Cell {
    fn from(value: Value) -> Self {
        match value {
            Value::Null => Cell::Null,
            Value::Integer(n) => Cell::Integer(n),
            Value::Real(x) => Cell::Real(x),
            Value::Text(text) => Cell::Text(text),
            Value::Blob(bytes) => Cell::Blob(format!("{:x}", Sha256::digest(bytes))),
        }
    }
}

/// A row by column name.
type Row = BTreeMap<String, Cell>;
/// Every row of every table, by table name.
type Tables = BTreeMap<String, Vec<Row>>;

/// Every ordinary table's rows, and the shadow tables a full-text index keeps
/// its words in (the virtual tables are external-content and cannot be read as
/// a table), each ordered by what is in it.
fn read_tables(conn: &Connection) -> Tables {
    let names: Vec<String> = conn
        .prepare(
            "SELECT name FROM pragma_table_list
             WHERE schema = 'main' AND type IN ('table', 'shadow') AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut tables = Tables::new();
    for name in names {
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{name}\"")).unwrap();
        let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
        let mut rows: Vec<Row> = stmt
            .query_map([], |row| {
                columns
                    .iter()
                    .enumerate()
                    .map(|(i, column)| Ok((column.clone(), Cell::from(row.get::<_, Value>(i)?))))
                    .collect()
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // Ordered by what is in them, so two copies compare whatever order
        // SQLite returned the rows in.
        rows.sort_by_key(|row| format!("{row:?}"));
        tables.insert(name, rows);
    }
    tables
}

/// What `app_state` holds that the open itself writes (009 research.md §4):
/// the open marker, which an upgrade sets for the computer that upgrades.
const MARKER_COLUMNS: &[&str] = &["open_machine_id", "open_machine_name", "open_since"];

/// A database as the upgrade must leave it: the collection and its settings
/// apart from `app_state`, which is split into its marker fields and the rest,
/// the pending changes, and the applied steps.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    /// Every table but the three below.
    tables: Tables,
    /// `app_state` without the open marker.
    app_state: Row,
    marker: Row,
    pending: Vec<Row>,
    /// `schema_migrations` as (name, applied_at), by name.
    steps: Vec<(String, Cell)>,
}

fn picture(conn: &Connection) -> Picture {
    let mut tables = read_tables(conn);
    let mut take = |name: &str| tables.remove(name).unwrap_or_else(|| panic!("no table {name}"));
    let app_state = take("app_state");
    assert_eq!(app_state.len(), 1, "app_state has one row");
    let (marker, app_state): (Row, Row) = app_state
        .into_iter()
        .next()
        .unwrap()
        .into_iter()
        .partition(|(column, _)| MARKER_COLUMNS.contains(&column.as_str()));
    let pending = take("pending_changes");
    let mut steps: Vec<(String, Cell)> = take("schema_migrations")
        .into_iter()
        .map(|mut row| {
            let Some(Cell::Text(name)) = row.remove("name") else { panic!("a step has a name") };
            (name, row.remove("applied_at").unwrap())
        })
        .collect();
    steps.sort_by(|a, b| a.0.cmp(&b.0));
    Picture { tables, app_state, marker, pending, steps }
}

fn step_names(picture: &Picture) -> Vec<&str> {
    picture.steps.iter().map(|(name, _)| name.as_str()).collect()
}

/// The columns a closed database that is not a backup always has NULL, which
/// the "holds every kind" check lets be (009 FR-023): `app_state`'s open
/// marker (no computer holds a closed file) and its backup stamp (only a backup
/// has one, and the stamp is checked on the backup instead), and
/// `pending_changes.target_id` (the fixture keeps the draft of an added policy,
/// which has no record yet; an edit draft would fill it, when the fixture is
/// next regenerated).
const ALWAYS_NULL: &[(&str, &str)] = &[
    ("app_state", "open_machine_id"),
    ("app_state", "open_machine_name"),
    ("app_state", "open_since"),
    ("app_state", "backup_made_at"),
    ("app_state", "backup_of_name"),
    ("app_state", "backup_before_upgrade_to"),
    ("pending_changes", "target_id"),
];

/// 009 FR-023, 009 research.md §12: every table of a stored release database
/// has a row, and every column a value that is not NULL somewhere, so "it
/// holds every kind of record" cannot erode as the layout grows.
#[test]
fn every_stored_release_database_holds_every_kind() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let dir = TempDir::new().unwrap();
        let copy = dir.path().join(release.file);
        fs::copy(fixture_path(release), &copy).unwrap();
        let conn = raw_connection(&copy, release.passphrase);
        let tables = read_tables(&conn);
        assert!(tables.len() > 10, "{}: the tables were not read", release.version);
        let mut missing = Vec::new();
        for (table, rows) in tables {
            if rows.is_empty() {
                missing.push(format!("{table} has no row"));
                continue;
            }
            for column in rows[0].keys() {
                let exempt = ALWAYS_NULL.contains(&(table.as_str(), column.as_str()));
                let has_value = rows.iter().any(|row| !row[column].is_null());
                if !has_value && !exempt {
                    missing.push(format!("{table}.{column} is NULL in every row"));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "the {} database must hold a row in every table and a value in every column; \
             regenerate it with `cargo run --example release_fixture` (before 0.1.0's records) or \
             make the next release's fixture richer: {missing:#?}",
            release.version
        );
    }
}

// ---------------------------------------------------------------------------
// The upgrade
// ---------------------------------------------------------------------------

const START: &str = "2026-10-01T10:00:00+00:00";

/// A session, a clock and the computer's settings in temp directories, and a
/// folder for the database being upgraded.
struct World {
    dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Session,
}

impl World {
    fn new() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, _events) =
            support::test_session_at(&config.path().join("opened-documents"), clock);
        Self {
            dir: TempDir::new().unwrap(),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            _config: config,
            session,
        }
    }

    /// A copy of the release's database, as `Older.hoplodex`.
    fn copy_of(&self, release: &Release) -> PathBuf {
        let path = self.dir.path().join("Older.hoplodex");
        fs::copy(fixture_path(release), &path).unwrap();
        path
    }

    fn backups_folder(&self) -> PathBuf {
        self.dir.path().join("HoploDex backups")
    }

    fn open(&self, path: &Path, release: &Release) -> Result<(), CommandError> {
        let passphrase = Passphrase::from_input(release.passphrase.to_owned());
        lifecycle::open(&self.session, &self.machine, path, &passphrase, false)
    }

    /// The open database's picture.
    fn open_picture(&self) -> Picture {
        self.session.inspect(self.session.current_id(), |open| Ok(picture(&open.conn))).unwrap()
    }
}

fn awaiting_id(err: &CommandError) -> u64 {
    assert_eq!(err.code, "UPGRADE_NEEDED", "{err:?}");
    err.details
        .as_deref()
        .and_then(|details| details["awaitingId"].as_u64())
        .expect("UPGRADE_NEEDED carries an awaitingId")
}

/// The test-only steps every test program shares (009 research.md §14), which
/// stand in for the kinds a later release will have.
fn test_steps() -> [(&'static str, &'static str); 2] {
    [testing::PHOTOS_REBUILD, testing::HISTORY_UID_FILL]
}

/// What each step is declared to do to the rows (009 FR-023, research.md §12),
/// applied to the `expected` picture (the copy's, before the upgrade) to make
/// what the upgraded database must hold. `actual` is read only where a step
/// writes values the test cannot know (a random identifier). A step without an
/// entry fails the test: add one, an empty one if the step changes no row.
fn declared_change(step: &str, expected: &mut Picture, actual: &Picture) {
    match step {
        // Released steps go here, each with the change it makes to the rows
        // (0001 to 0003 are what the fixtures were made with).
        //
        // 043 FR-014: the settings row loses the three lock settings and keeps
        // every other value.
        "0016_remove_lock_settings" => {
            for row in expected.tables.get_mut("collection_settings").unwrap() {
                for column in ["idle_lock_enabled", "idle_lock_minutes", "lock_on_screen_lock"] {
                    assert!(row.remove(column).is_some(), "{column} was there to remove");
                }
            }
        }
        // #491: the kept changes may also be a storage location's; no row changes.
        step if step.ends_with("_pending_changes_location") => {}
        // #496: the kept changes may also be a bulk edit's; no row changes.
        step if step.ends_with("_pending_changes_bulk_edit") => {}
        // 040 FR-008: the settings gain both photo answers, unanswered.
        step if step.ends_with("_photo_storage") => {
            for row in expected.tables.get_mut("collection_settings").unwrap() {
                row.insert("photo_size".into(), Cell::Null);
                row.insert("photo_details".into(), Cell::Null);
            }
        }
        // 019 FR-008, 019 research.md §2: the rebuild of `document_attachments`
        // gives every document a `policy_id`, NULL, and changes nothing else.
        "0004_policy_documents" => {
            let rows = expected.tables.get_mut("document_attachments").unwrap();
            assert!(!rows.is_empty(), "the fixture has documents");
            for row in rows.iter_mut() {
                assert!(row.insert("policy_id".into(), Cell::Null).is_none());
            }
            rows.sort_by_key(|row| format!("{row:?}"));
        }
        // 023 FR-019, 023 research.md §1: every record gains a value date and a
        // verification date, both NULL, and the settings both periods at 12.
        "0006_review_dates" => {
            for table in ["firearms", "accessories"] {
                let rows = expected.tables.get_mut(table).unwrap();
                assert!(!rows.is_empty(), "the fixture has {table}");
                for row in rows.iter_mut() {
                    row.insert("value_updated_on".into(), Cell::Null);
                    row.insert("verified_on".into(), Cell::Null);
                }
                // Rows are ordered by their content, as 019's are.
                rows.sort_by_key(|row| format!("{row:?}"));
            }
            for row in expected.tables.get_mut("collection_settings").unwrap() {
                row.insert("value_review_months".into(), Cell::Integer(12));
                row.insert("verification_review_months".into(), Cell::Integer(12));
            }
        }
        //
        // 024 FR-011: the policy search index is new, with its own shadow
        // tables, whose bytes the test can't know; no other row changes.
        // `policy_search_index_finds_every_policy` checks what it holds.
        "0005_policy_search" => {
            let index = |name: &&String| name.starts_with("insurance_policies_fts_");
            let added: Vec<&String> = actual.tables.keys().filter(index).collect();
            assert!(!added.is_empty(), "the policy search index is missing");
            for name in added {
                assert!(
                    expected.tables.insert(name.clone(), actual.tables[name].clone()).is_none()
                );
            }
        }
        //
        // 027 FR-007, 027 data-model.md: every firearm and accessory gets a
        // NULL `acquisition_type`; no other value changes. The two rebuilt
        // search indexes' shadow tables hold two more values each, so their
        // bytes the test can't know; `acquisition_index_finds_every_source`
        // checks what they hold.
        "0007_acquisition_type" => {
            for table in ["firearms", "accessories"] {
                let rows = expected.tables.get_mut(table).unwrap();
                assert!(!rows.is_empty(), "the fixture has {table}");
                for row in rows.iter_mut() {
                    assert!(row.insert("acquisition_type".into(), Cell::Null).is_none());
                }
                rows.sort_by_key(|row| format!("{row:?}"));
            }
            let index = |name: &&String| {
                name.starts_with("firearms_fts_") || name.starts_with("accessories_fts_")
            };
            expected.tables.retain(|name, _| !index(&name));
            let rebuilt: Vec<&String> = actual.tables.keys().filter(index).collect();
            assert!(!rebuilt.is_empty(), "the search indexes are missing");
            for name in rebuilt {
                expected.tables.insert(name.clone(), actual.tables[name].clone());
            }
        }
        // 406: the four record tables are rebuilt with numbers that are never
        // reused; no row changes, and the search indexes' shadow tables
        // (firearms_fts_*, accessories_fts_*, insurance_policies_fts_*) must be
        // byte-identical.
        "0014_record_numbers" => {}
        // 041 FR-001: the seven link tables, empty.
        "0015_linked_copies" => {
            for table in [
                "link_applied",
                "link_change",
                "link_copy",
                "link_file",
                "link_fingerprint",
                "link_notice",
                "link_self",
            ] {
                assert!(expected.tables.insert(table.into(), Vec::new()).is_none(), "{table}");
            }
        }
        // 042 SC-007: the saved content hashes, none yet. The step's number
        // may move, so it is matched by its name.
        step if step.ends_with("_content_digests") => {
            assert!(actual.tables["content_digest"].is_empty(), "no hash is made by SQL");
            assert!(expected.tables.insert("content_digest".into(), Vec::new()).is_none());
        }
        // Three indexes are replaced; no row changes.
        "0009_document_indexes" => {}
        // 026 FR-017: every policy gains the three unscheduled settings,
        // all NULL but "unattached accessories not covered" on one with
        // unscheduled coverage.
        "0008_unscheduled_limits" => {
            let rows = expected.tables.get_mut("insurance_policies").unwrap();
            let blanket = |row: &Row| !row["blanket_coverage_limit"].is_null();
            assert!(rows.iter().any(blanket), "the fixture has a blanket policy");
            assert!(rows.iter().any(|row| !blanket(row)), "and a schedule-only one");
            for row in rows.iter_mut() {
                let covers = if blanket(row) { Cell::Integer(0) } else { Cell::Null };
                for (column, value) in [
                    ("limit_per_record", Cell::Null),
                    ("mounted_accessories_share_limit", Cell::Null),
                    ("covers_unattached_accessories", covers),
                ] {
                    assert!(row.insert(column.into(), value).is_none());
                }
            }
            rows.sort_by_key(|row| format!("{row:?}"));
        }
        // 029 FR-014, 029 data-model.md: no location is created, no record
        // gets one, and every policy's choice of locations is NULL. The two
        // new tables and the column are the only difference, so only the new
        // columns are added to the rows.
        "0010_storage_locations" => {
            for table in ["firearms", "accessories"] {
                let rows = expected.tables.get_mut(table).unwrap();
                assert!(!rows.is_empty(), "the fixture has {table}");
                for row in rows.iter_mut() {
                    assert!(row.insert("storage_location_id".into(), Cell::Null).is_none());
                }
                rows.sort_by_key(|row| format!("{row:?}"));
            }
            let rows = expected.tables.get_mut("insurance_policies").unwrap();
            for row in rows.iter_mut() {
                assert!(row.insert("covers_every_storage_location".into(), Cell::Null).is_none());
            }
            rows.sort_by_key(|row| format!("{row:?}"));
            for table in ["storage_locations", "insurance_policy_storage_locations"] {
                assert!(actual.tables[table].is_empty(), "{table} starts empty");
                assert!(expected.tables.insert(table.into(), Vec::new()).is_none());
            }
        }
        //
        // Only indexes change.
        "0011_photo_list_indexes" => {}
        // #417: no rebuild is due on an upgraded database.
        "0012_incremental_reclaim" => {
            let added = expected.app_state.insert("rebuild_due".into(), Cell::Integer(0));
            assert!(added.is_none());
        }
        //
        // A rebuild of `photos` that changes a CHECK and recreates the
        // indexes and triggers changes no row.
        name if name == testing::PHOTOS_REBUILD.0 => {}
        // A new required unique value on `disposition_history`: every row gets
        // a distinct valid identifier, which the test cannot know.
        name if name == testing::HISTORY_UID_FILL.0 => {
            let rows = expected.tables.get_mut("disposition_history").unwrap();
            let uids: Vec<Cell> =
                actual.tables["disposition_history"].iter().map(|row| row["uid"].clone()).collect();
            assert_eq!(uids.len(), rows.len(), "a history row was added or lost");
            let mut seen = Vec::new();
            for uid in &uids {
                let Cell::Text(text) = uid else { panic!("a history row has no uid: {uid:?}") };
                assert_eq!(record_id::parse(text).as_deref(), Some(text.as_str()), "{text}");
                assert!(!seen.contains(&text), "{text} is used twice");
                seen.push(text);
            }
            // Rows are ordered by their content, which the new column changes:
            // pair them up by id.
            let mut by_id: BTreeMap<i64, Cell> = BTreeMap::new();
            for row in &actual.tables["disposition_history"] {
                let Cell::Integer(id) = row["id"] else { panic!("a history row has no id") };
                by_id.insert(id, row["uid"].clone());
            }
            for row in rows.iter_mut() {
                let Cell::Integer(id) = row["id"] else { panic!("a history row has no id") };
                row.insert("uid".into(), by_id[&id].clone());
            }
        }
        other => panic!(
            "step {other} has no declared change in tests/release_upgrade_test.rs \
             (declared_change): say what it does to the rows, or that it changes none (009 FR-023)"
        ),
    }
}

/// The names in `folder` that are backups made before an upgrade.
fn before_upgrade_backups(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
        .unwrap_or_default();
    found.retain(|path| {
        let name = path.file_name().unwrap().to_string_lossy();
        name.contains(" before ") && name.ends_with(".hoplodex")
    });
    found.sort();
    found
}

/// 009 US4-3, 009 FR-023, 009 SC-004, 009 research.md §12: a copy of each
/// stored release database is read as it is; another copy is opened and
/// upgraded as the app does (`lifecycle::open`, then `upgrade_database`), under
/// the shared test-only steps. The backup before the upgrade is at the backup
/// location with its ` before ` name and stamp, and its collection rows equal
/// the first copy's; the upgraded rows equal the first copy's after each step's
/// declared change; and every record keeps its identifier (009 US1-3).
#[test]
fn a_stored_release_upgrades_with_every_value_and_a_backup_first() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let (before, raw_stamp) = {
            let dir = TempDir::new().unwrap();
            let copy = dir.path().join(release.file);
            fs::copy(fixture_path(release), &copy).unwrap();
            let conn = raw_connection(&copy, release.passphrase);
            (picture(&conn), conn_stamp(&conn))
        };
        assert!(!before.pending.is_empty(), "the fixture keeps pending changes apart");

        let path = world.copy_of(release);
        let _scope = testing::scope(world.dir.path()).extra_steps(&test_steps());
        let refused = world.open(&path, release).expect_err("steps are due, so it must ask");
        let id = awaiting_id(&refused);
        assert!(!world.backups_folder().exists(), "the question made a backup");

        databases::upgrade_database(&world.session, &world.machine, id, None)
            .unwrap_or_else(|err| panic!("{}: the upgrade failed: {err:?}", release.version));
        assert!(world.session.is_open());

        // The backup first, at the backup location.
        let backups = before_upgrade_backups(&world.backups_folder());
        assert_eq!(backups.len(), 1, "{}: {backups:?}", release.version);
        let name = backups[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with("Older ")
                && name.ends_with(&format!(" before {APP_VERSION}.hoplodex")),
            "{name}"
        );
        let backup = picture(&raw_connection(&backups[0], release.passphrase));
        assert_eq!(backup.tables, before.tables, "{}: the backup's rows differ", release.version);
        assert_eq!(step_names(&backup), step_names(&before), "the backup was made after a step");
        assert!(backup.pending.is_empty(), "the stamp empties the pending changes");
        assert_eq!(backup.marker.values().cloned().collect::<Vec<_>>(), vec![Cell::Null; 3]);
        let stamp = |column: &str| backup.app_state[column].clone();
        assert_eq!(stamp("backup_before_upgrade_to"), Cell::Text(APP_VERSION.to_owned()));
        assert!(!stamp("backup_made_at").is_null() && !stamp("backup_of_name").is_null());
        assert_eq!(stamp("database_id"), before.app_state["database_id"]);
        assert_eq!(stamp("changes_waiting"), Cell::Integer(0));
        assert_eq!(raw_stamp, vec![Cell::Null; 3], "the stored database carries no backup stamp");

        // The upgraded database: every row, after each step's declared change.
        let upgraded = world.open_picture();
        let new_steps: Vec<&str> = step_names(&upgraded)
            .into_iter()
            .filter(|name| !step_names(&before).contains(name))
            .collect();
        // This build's own steps the stored database doesn't have, then the
        // test-only ones.
        let due: Vec<&str> = db::MIGRATIONS
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !step_names(&before).contains(name))
            .chain(test_steps().iter().map(|(name, _)| *name))
            .collect();
        assert_eq!(
            new_steps, due,
            "{}: the steps this build applied to the stored database",
            release.version
        );
        let mut expected = before.clone();
        for step in &new_steps {
            declared_change(step, &mut expected, &upgraded);
        }
        assert_eq!(upgraded.tables, expected.tables, "{}: a row changed", release.version);
        // Everything but the steps' own rows and the open marker is kept:
        // the identity, the settings, `changes_waiting`, the saved version.
        assert_eq!(upgraded.app_state, expected.app_state, "app_state changed");
        assert_eq!(upgraded.pending, expected.pending, "the pending changes changed");
        assert_eq!(
            upgraded.steps[..before.steps.len().min(upgraded.steps.len())]
                .iter()
                .filter(|(name, _)| step_names(&before).contains(&name.as_str()))
                .cloned()
                .collect::<Vec<_>>(),
            before.steps,
            "an applied step's row changed"
        );
        // The computer that upgraded holds the file now.
        assert_eq!(
            upgraded.marker["open_machine_id"],
            Cell::Text(world.machine.identity().id),
            "the open marker"
        );

        // Identifiers survive (009 US1-3).
        for table in
            ["firearms", "accessories", "insurance_policies", "photos", "document_attachments"]
        {
            let uids = |picture: &Picture| -> Vec<(Cell, Cell)> {
                picture.tables[table]
                    .iter()
                    .map(|row| (row["id"].clone(), row["uid"].clone()))
                    .collect()
            };
            assert!(!uids(&before).is_empty(), "{table} has no row in the fixture");
            assert_eq!(uids(&upgraded), uids(&before), "{table}: a uid changed");
        }

        // 019 US3-2: the document-names index reads the rebuilt table, and a
        // firearm is still found by its document's name.
        names_index_still_finds(&world, &before, release);
        // 024 FR-011: the policies recorded before the index are found.
        policy_search_index_finds_every_policy(&world, &before, release);
        // 027 US2-2: every recorded Acquired from value is found by search.
        acquisition_index_finds_every_source(&world, &before, release);
    }
}

/// The four tables whose numbers are never reused (406).
const NUMBERED: [&str; 4] = ["firearms", "accessories", "insurance_policies", "storage_locations"];

/// The name and table of every index and trigger on the four numbered tables,
/// which a rebuild has to make again.
fn objects_of_numbered_tables(conn: &Connection) -> Vec<String> {
    let tables = NUMBERED.map(|table| format!("'{table}'")).join(", ");
    conn.prepare(&format!(
        "SELECT type || ' ' || name || ' on ' || tbl_name FROM sqlite_schema
         WHERE type IN ('index', 'trigger') AND tbl_name IN ({tables})
           AND name NOT LIKE 'sqlite_autoindex_%'
         ORDER BY type, name"
    ))
    .unwrap()
    .query_map([], |row| row.get(0))
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// `path` open for writing with the release's key, as an upgrade needs it.
fn writable_connection(path: &Path, passphrase: &str) -> Connection {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "key", passphrase).unwrap();
    for (name, value) in CIPHER_SETTINGS {
        conn.pragma_update(None, name, value).unwrap();
    }
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn
}

/// How many steps are due before `0014_record_numbers` on a database that has
/// applied `applied`; it is one of them.
fn steps_due_before_record_numbers(release: &Release, applied: &[String]) -> usize {
    let due: Vec<&str> = db::MIGRATIONS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !applied.iter().any(|a| a == name))
        .collect();
    due.iter()
        .position(|name| *name == "0014_record_numbers")
        .unwrap_or_else(|| panic!("{}: 0014_record_numbers isn't a step due", release.version))
}

/// What [`objects_of_numbered_tables`] reads in a copy of the release's database
/// just before `0014_record_numbers` runs, with every step due before it applied:
/// what that step must make again.
fn objects_before_record_numbers(release: &Release) -> Vec<String> {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("Older.hoplodex");
    fs::copy(fixture_path(release), &path).unwrap();
    let conn = writable_connection(&path, release.passphrase);
    let before = steps_due_before_record_numbers(release, &migration_names(&conn));
    if before == 0 {
        return objects_of_numbered_tables(&conn);
    }
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = seen.clone();
    let point = testing::Point::AfterStep(before);
    let _scope = testing::scope(dir.path())
        .at_point(point, move |conn| *kept.lock().unwrap() = objects_of_numbered_tables(conn))
        .fail_at(point);
    let _ = upgrade::upgrade(&conn, &upgrade::build_steps(&path), None, &mut |_, _| {});
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "{}: nothing was read before the step", release.version);
    seen
}

/// 406, 406 testing.md tests 3 and 4: after the upgrade of each stored release
/// database the four tables are `AUTOINCREMENT` and keep the highest number
/// each held, they have every index and trigger they had, and a new record
/// gets a number no earlier record had, also after the newest is deleted.
/// (That every row, photo, document and link is as it was, and that search
/// finds each record, is the main test's, through the `0014_record_numbers`
/// entry of `declared_change`.)
#[test]
fn record_numbers_are_never_reused_after_the_upgrade() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let before_objects = objects_before_record_numbers(release);
        assert!(!before_objects.is_empty(), "the database has indexes and triggers to keep");

        let path = world.copy_of(release);
        let refused = world.open(&path, release).expect_err("steps are due, so it must ask");
        databases::upgrade_database(&world.session, &world.machine, awaiting_id(&refused), None)
            .unwrap_or_else(|err| panic!("{}: the upgrade failed: {err:?}", release.version));
        let id = world.session.current_id();

        world
            .session
            .inspect(id, |open| {
                let conn = &open.conn;
                assert_eq!(
                    objects_of_numbered_tables(conn),
                    before_objects,
                    "{}: an index or trigger was lost or added",
                    release.version
                );
                for table in NUMBERED {
                    let sql: String = conn
                        .query_row("SELECT sql FROM sqlite_schema WHERE name = ?1", [table], |r| {
                            r.get(0)
                        })
                        .unwrap();
                    assert!(
                        sql.to_uppercase().contains("AUTOINCREMENT"),
                        "{}: {table} can still reuse a number",
                        release.version
                    );
                    // An empty table has no row, so its sequence holds 0.
                    let highest: Option<i64> = conn
                        .query_row(&format!("SELECT max(id) FROM {table}"), [], |r| r.get(0))
                        .unwrap();
                    let kept: Option<i64> = conn
                        .query_row(
                            "SELECT seq FROM sqlite_sequence WHERE name = ?1",
                            [table],
                            |r| r.get(0),
                        )
                        .optional()
                        .unwrap();
                    assert_eq!(
                        kept,
                        Some(highest.unwrap_or(0)),
                        "{}: {table}'s highest number",
                        release.version
                    );
                }
                // A record made now, and another after the newest is deleted.
                let serial = format!("AFTER-{}", release.version);
                let first = firearms::create_firearm(
                    conn,
                    &support::firearm("Ruger", "10/22", &serial),
                    false,
                    None,
                )?
                .id;
                firearms::delete_firearm(conn, first, true)?;
                let second = firearms::create_firearm(
                    conn,
                    &support::firearm("Ruger", "10/22", &format!("{serial}-2")),
                    false,
                    None,
                )?
                .id;
                assert!(second > first, "{}: {first} was given out again", release.version);
                Ok(())
            })
            .unwrap();
    }
}

/// 406 testing.md test 5: the step that fails after it has copied the rows
/// leaves the database as it was: no table rebuilt, no number lost.
#[test]
fn a_failure_after_the_record_numbers_step_leaves_the_database_as_it_was() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let path = world.copy_of(release);
        let conn = writable_connection(&path, release.passphrase);
        let before = (schema(&conn), read_tables(&conn));
        let applied = migration_names(&conn);
        let position = steps_due_before_record_numbers(release, &applied);

        let _scope =
            testing::scope(world.dir.path()).fail_at(testing::Point::AfterStep(position + 1));
        let result = upgrade::upgrade(&conn, &upgrade::build_steps(&path), None, &mut |_, _| {});
        assert!(matches!(result, Err(UpgradeError::Injected(_))), "{result:?}");

        assert_eq!((schema(&conn), read_tables(&conn)), before, "{}", release.version);
        assert_eq!(migration_names(&conn), applied, "{}: a step row was kept", release.version);
    }
}

/// 042 SC-007: a database from an earlier release gains the table of saved
/// content hashes, empty, to be filled in by a later exchange.
#[test]
fn a_stored_release_gains_an_empty_content_hash_table() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let path = world.copy_of(release);
        let id = awaiting_id(&world.open(&path, release).unwrap_err());
        databases::upgrade_database(&world.session, &world.machine, id, None).unwrap();

        let upgraded = world.open_picture();
        let hashes = upgraded.tables.get("content_digest");
        assert_eq!(hashes.map(Vec::len), Some(0), "{}", release.version);
    }
}

/// 040 FR-008: a database from an earlier release asks both photo questions at the
/// next photo, and its photos are as they were.
#[test]
fn a_stored_release_gains_unanswered_photo_settings() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let path = world.copy_of(release);
        let before = picture(&raw_connection(&path, release.passphrase));
        let id = awaiting_id(&world.open(&path, release).unwrap_err());
        databases::upgrade_database(&world.session, &world.machine, id, None).unwrap();

        let answers: (Option<String>, Option<String>) = world
            .session
            .inspect(world.session.current_id(), |open| {
                open.conn
                    .query_row(
                        "SELECT photo_size, photo_details FROM collection_settings",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .map_err(CommandError::from_db)
            })
            .unwrap();
        assert_eq!(answers, (None, None), "{}", release.version);
        assert!(!before.tables["photos"].is_empty(), "the fixture has photos");
        assert_eq!(world.open_picture().tables["photos"], before.tables["photos"]);
    }
}

/// 043 FR-014, US4-1, SC-003: every stored release database loses the three
/// lock settings, and every other setting in the row, and every record, stays.
#[test]
fn a_stored_release_loses_the_lock_settings_and_keeps_the_rest() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let path = world.copy_of(release);
        let before = picture(&raw_connection(&path, release.passphrase));
        let kept: Vec<_> = before.tables["collection_settings"]
            .iter()
            .map(|row| {
                row.iter()
                    .filter(|(column, _)| !column.contains("lock"))
                    .map(|(column, cell)| (column.clone(), cell.clone()))
                    .collect::<BTreeMap<_, _>>()
            })
            .collect();
        let id = awaiting_id(&world.open(&path, release).unwrap_err());
        databases::upgrade_database(&world.session, &world.machine, id, None).unwrap();

        let columns: Vec<String> = world
            .session
            .inspect(world.session.current_id(), |open| {
                let mut statement = open
                    .conn
                    .prepare("SELECT name FROM pragma_table_info('collection_settings')")
                    .map_err(CommandError::from_db)?;
                let names = statement
                    .query_map([], |row| row.get(0))
                    .map_err(CommandError::from_db)?
                    .collect::<Result<_, _>>()
                    .map_err(CommandError::from_db)?;
                Ok(names)
            })
            .unwrap();
        assert!(
            columns.iter().all(|column| !column.contains("lock")),
            "{}: {columns:?}",
            release.version
        );
        let after = world.open_picture();
        let settings: Vec<_> = after.tables["collection_settings"]
            .iter()
            .map(|row| row.iter().map(|(c, v)| (c.clone(), v.clone())).collect::<BTreeMap<_, _>>())
            .collect();
        for (kept, now) in kept.iter().zip(&settings) {
            for (column, cell) in kept {
                // The photo answers are the one step's own addition.
                if column.starts_with("photo_") {
                    continue;
                }
                assert_eq!(&now[column], cell, "{}: {column}", release.version);
            }
        }
    }
}

/// 027 FR-007, FR-012, SC-001: the rebuilt firearm and accessory indexes pass
/// their integrity checks, and searching each page for each Acquired from value
/// the release stored finds the record that holds it. A make is searched too,
/// so the rebuild kept what the old index held.
fn acquisition_index_finds_every_source(world: &World, before: &Picture, release: &Release) {
    let id = world.session.current_id();
    for index in ["firearms_fts", "accessories_fts"] {
        world
            .session
            .inspect(id, |open| {
                open.conn
                    .execute(
                        &format!("INSERT INTO {index} ({index}) VALUES ('integrity-check')"),
                        [],
                    )
                    .map_err(CommandError::from_db)
            })
            .unwrap_or_else(|err| panic!("{}: {index}: {err:?}", release.version));
    }
    for table in ["firearms", "accessories"] {
        let mut sources = 0;
        for row in &before.tables[table] {
            let Cell::Integer(record) = row["id"] else { panic!("a record has an id") };
            for column in ["make", "acquisition_source"] {
                let Cell::Text(text) = &row[column] else { continue };
                let query = Some(text.clone());
                let found: Vec<i64> = world
                    .session
                    .inspect(id, |open| {
                        if table == "firearms" {
                            let input = ListFirearmsInput {
                                query,
                                include_disposed: true,
                                ..Default::default()
                            };
                            let listed = firearms::list_firearms(&open.conn, &input)?;
                            Ok(listed
                                .groups
                                .iter()
                                .flat_map(|g| &g.firearms)
                                .map(|f| f.id)
                                .collect())
                        } else {
                            let input = ListAccessoriesInput {
                                query,
                                include_disposed: true,
                                ..Default::default()
                            };
                            let listed = accessories::list_accessories(&open.conn, &input)?;
                            Ok(listed
                                .groups
                                .iter()
                                .flat_map(|g| &g.accessories)
                                .map(|a| a.id)
                                .collect())
                        }
                    })
                    .unwrap();
                assert!(
                    found.contains(&record),
                    "{}: searching {table} for {text} doesn't find record {record}",
                    release.version
                );
                sources += usize::from(column == "acquisition_source");
            }
        }
        assert!(sources > 0, "{}: no {table} row has an Acquired from value", release.version);
    }
}

/// 024 FR-011: the policy search index passes its integrity check against the
/// table, and each policy the release stored is found by its name.
fn policy_search_index_finds_every_policy(world: &World, before: &Picture, release: &Release) {
    let id = world.session.current_id();
    world
        .session
        .inspect(id, |open| {
            open.conn
                .execute(
                    "INSERT INTO insurance_policies_fts (insurance_policies_fts, rank)
                     VALUES ('integrity-check', 1)",
                    [],
                )
                .map_err(CommandError::from_db)
        })
        .unwrap_or_else(|err| panic!("{}: the policy index: {err:?}", release.version));
    let policies = &before.tables["insurance_policies"];
    assert!(!policies.is_empty(), "{}: the fixture has no policy", release.version);
    for row in policies {
        let Cell::Text(name) = &row["name"] else { panic!("a policy has a name") };
        let found = world
            .session
            .inspect(id, |open| insurance::list_policy_views(&open.conn, Some(name)))
            .unwrap();
        assert!(
            found.iter().any(|view| view.policy.name == *name),
            "{}: searching for {name} doesn't find its policy",
            release.version
        );
    }
}

/// 019 US3-2, 019 research.md §2: the external-content index over document
/// names passes its integrity check against the rebuilt table, and searching
/// for each firearm document's name finds its firearm.
fn names_index_still_finds(world: &World, before: &Picture, release: &Release) {
    let id = world.session.current_id();
    // `inspect`: the stored databases keep pending changes, which hold back
    // collection commands until they are resumed or discarded.
    world
        .session
        .inspect(id, |open| {
            open.conn
                .execute(
                    "INSERT INTO document_names_fts (document_names_fts) VALUES ('integrity-check')",
                    [],
                )
                .map_err(CommandError::from_db)
        })
        .unwrap_or_else(|err| panic!("{}: the names index: {err:?}", release.version));
    let mut checked = 0;
    for row in &before.tables["document_attachments"] {
        let (Cell::Integer(firearm), Cell::Text(name)) =
            (&row["firearm_id"], &row["original_filename"])
        else {
            continue;
        };
        let found = world
            .session
            .inspect(id, |open| {
                firearms::list_firearms(
                    &open.conn,
                    &ListFirearmsInput { query: Some(name.clone()), ..Default::default() },
                )
            })
            .unwrap();
        assert!(
            found.groups.iter().flat_map(|g| &g.firearms).any(|f| f.id == *firearm),
            "{}: searching for {name} no longer finds its firearm",
            release.version
        );
        checked += 1;
    }
    assert!(checked > 0, "{}: the fixture has no firearm document", release.version);
}

/// The backup stamp fields of the stored database.
fn conn_stamp(conn: &Connection) -> Vec<Cell> {
    ["backup_made_at", "backup_of_name", "backup_before_upgrade_to"]
        .iter()
        .map(|column| {
            conn.query_row(&format!("SELECT {column} FROM app_state"), [], |row| {
                row.get::<_, Value>(0)
            })
            .map(Cell::from)
            .unwrap()
        })
        .collect()
}

/// 009 US4-3, 009 research.md §12: with no step due, a database opens at once,
/// with no question and no backup before an upgrade, and keeps every row. A copy
/// of a release older than this build's layout is upgraded first; each is closed
/// before the open under test.
#[test]
fn a_database_with_nothing_to_upgrade_opens_unchanged() {
    let _serial = one_at_a_time();
    for release in RELEASES {
        let world = World::new();
        let path = world.copy_of(release);
        if let Err(refused) = world.open(&path, release) {
            databases::upgrade_database(
                &world.session,
                &world.machine,
                awaiting_id(&refused),
                None,
            )
            .unwrap_or_else(|err| panic!("{}: the upgrade failed: {err:?}", release.version));
        }
        databases::close_database(
            &world.session,
            world.session.current_id(),
            &world.machine,
            CloseReason::Closed,
        )
        .unwrap();
        let before = {
            let dir = TempDir::new().unwrap();
            let copy = dir.path().join(release.file);
            fs::copy(&path, &copy).unwrap();
            picture(&raw_connection(&copy, release.passphrase))
        };
        let upgrade_backups = before_upgrade_backups(&world.backups_folder());

        world.open(&path, release).expect("nothing is due, so it opens");
        assert!(world.session.is_open());
        assert_eq!(
            before_upgrade_backups(&world.backups_folder()),
            upgrade_backups,
            "an open with nothing due made a backup before an upgrade"
        );
        let opened = world.open_picture();
        assert_eq!(opened.tables, before.tables);
        assert_eq!(opened.app_state, before.app_state);
        assert_eq!(opened.pending, before.pending);
        assert_eq!(opened.steps, before.steps);
    }
}
