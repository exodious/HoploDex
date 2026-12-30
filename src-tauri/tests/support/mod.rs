pub mod budget;
pub mod hostile_documents;
pub mod hostile_spreadsheets;
#[cfg(target_os = "linux")]
pub mod private_bus;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::db;
use hoplodex_lib::models::database::ChooserNotice;
use hoplodex_lib::models::firearm::{FirearmInput, FirearmStatus};
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::photo::PhotoSummary;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::machine_settings::MachineIdentity;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::FIREARM_COLUMNS;
use hoplodex_lib::session::clock::Clock;
use hoplodex_lib::session::{OpenDatabase, Session, SessionEvents};
use rusqlite::Connection;
use tempfile::TempDir;

#[allow(unused_imports)]
pub use budget::assert_budget;

/// The fixed passphrase of every test database (003 research.md §20).
#[allow(dead_code)]
pub const TEST_PASSPHRASE: &str = "correct horse battery staple";

/// [`TEST_PASSPHRASE`] as the backend holds it.
#[allow(dead_code)]
pub fn passphrase() -> Passphrase {
    Passphrase::from_input(TEST_PASSPHRASE.to_owned())
}

/// The computer the tests run "on", as the open marker records it.
#[allow(dead_code)]
pub fn test_machine() -> MachineIdentity {
    MachineIdentity { id: "1".repeat(32), display_name: "Test machine".into() }
}

/// Another computer, for open-marker and take-over cases.
#[allow(dead_code)]
pub fn other_machine() -> MachineIdentity {
    MachineIdentity { id: "2".repeat(32), display_name: "Workshop PC".into() }
}

/// Held for the whole of a test in a test program of its own that needs the
/// pinned KDF (`portability_test`, `release_upgrade_test`: a file a shipped
/// build keyed opens only with it), so those tests run one at a time. In a
/// `test-kdf` build it also makes the process key with the pinned KDF
/// (`cipher::test_kdf::use_real_kdf`, which applies to the whole process, so
/// the program must not share it with tests that key with the fast one). One
/// of `portability_test`'s tests changes the environment, which is only sound
/// while no other thread (SQLCipher's C code included) might be reading it.
#[allow(dead_code)]
pub fn one_at_a_time_with_the_real_kdf() -> MutexGuard<'static, ()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    #[cfg(feature = "test-kdf")]
    hoplodex_lib::db::cipher::test_kdf::use_real_kdf();
    ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Answers how `conn`'s database stores photos, full size with every detail,
/// so that a test which adds photos for another reason is not asked
/// (040 FR-001). It leaves nothing waiting for a backup, as before it.
#[allow(dead_code)]
pub fn answer_photo_storage(conn: &Connection) {
    let waiting: bool = conn
        .query_row("SELECT changes_waiting FROM app_state", [], |row| row.get(0))
        .expect("the change flag");
    conn.execute("UPDATE collection_settings SET photo_size = 'full', photo_details = 'keep'", [])
        .expect("answering how photos are stored");
    conn.execute("UPDATE app_state SET changes_waiting = ?1", [waiting]).expect("the change flag");
}

/// A real, migrated, encrypted SQLCipher database in a temp directory —
/// never a mock connection, per the constitution's Testing Standards
/// principle. It is made by the real `db::create_database` with
/// [`TEST_PASSPHRASE`] and the production cipher settings, so every test
/// exercises the real file format. The temp directory lives as long as the
/// handle.
pub struct TestDb {
    pub conn: Connection,
    dir: TempDir,
}

impl TestDb {
    /// The database file's name in the temp directory.
    #[allow(dead_code)]
    pub const FILE_NAME: &'static str = "test.hoplodex";

    pub fn new() -> Self {
        let dir = TempDir::new().expect("failed to create temp dir for test DB");
        let conn =
            db::create_database(&dir.path().join(Self::FILE_NAME), &passphrase(), &test_machine())
                .expect("failed to create the test database");
        answer_photo_storage(&conn);
        Self { conn, dir }
    }

    /// A copy of the closed database file `template` (made by a `TestDb`,
    /// so with [`TEST_PASSPHRASE`] and the test machine), opened as the app
    /// would. For a test that needs a large fixture, made once and copied,
    /// instead of seeded again. The file must be closed: an open database
    /// holds an exclusive lock on its file.
    #[allow(dead_code)]
    pub fn copy_of(template: &Path) -> Self {
        let dir = TempDir::new().expect("failed to create temp dir for test DB");
        let path = dir.path().join(Self::FILE_NAME);
        std::fs::copy(template, &path).expect("failed to copy the template database");
        let conn = db::open_database(&path, &passphrase(), &test_machine(), false)
            .expect("failed to open the copy of the template database")
            .expect_ready();
        Self { conn, dir }
    }

    /// The database file.
    #[allow(dead_code)]
    pub fn path(&self) -> PathBuf {
        self.dir.path().join(Self::FILE_NAME)
    }

    /// The temp directory holding the database, for files a test makes
    /// beside it.
    #[allow(dead_code)]
    pub fn dir(&self) -> &Path {
        self.dir.path()
    }

    /// Closes the connection and opens the file again, as the app would.
    #[allow(dead_code)]
    pub fn reopen(&mut self) {
        drop(std::mem::replace(&mut self.conn, Connection::open_in_memory().unwrap()));
        self.conn = db::open_database(&self.path(), &passphrase(), &test_machine(), false)
            .expect("failed to reopen the test database")
            .expect_ready();
    }

    /// The connection and the directory that must outlive it, for tests
    /// that hand the connection on (to a session, a thread) or close it.
    #[allow(dead_code)]
    pub fn into_parts(self) -> (Connection, TempDir) {
        (self.conn, self.dir)
    }
}

impl Default for TestDb {
    fn default() -> Self {
        Self::new()
    }
}

/// Called with each event as it is recorded, to act at a given point of an
/// operation (stop a backup midway, look at the files). It is called
/// without holding the recorder, so it may wait for another thread that
/// records events too.
type EventHook = Arc<dyn Fn(&str, &serde_json::Value) + Send + Sync>;

/// Records the session's events in order, in place of the Tauri app, with
/// each notice kept for the chooser recorded as a `"notice"` event.
#[derive(Default)]
pub struct TestEvents {
    recorded: Mutex<Vec<(String, serde_json::Value)>>,
    hook: Mutex<Option<EventHook>>,
    waiting: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl TestEvents {
    /// Calls `hook` with every later event, before it is recorded.
    #[allow(dead_code)]
    pub fn on_event(&self, hook: impl Fn(&str, &serde_json::Value) + Send + Sync + 'static) {
        *self.hook.lock().unwrap() = Some(Arc::new(hook));
    }

    /// Calls `hook` whenever a command is about to wait for the open database.
    #[allow(dead_code)]
    pub fn on_waiting(&self, hook: impl Fn() + Send + Sync + 'static) {
        *self.waiting.lock().unwrap() = Some(Arc::new(hook));
    }

    fn record(&self, event: &str, payload: serde_json::Value) {
        let hook = self.hook.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(event, &payload);
        }
        self.recorded.lock().unwrap().push((event.to_owned(), payload));
    }

    /// The payloads of the recorded `event`s, in order.
    #[allow(dead_code)]
    pub fn payloads(&self, event: &str) -> Vec<serde_json::Value> {
        self.recorded().into_iter().filter(|(name, _)| name == event).map(|(_, p)| p).collect()
    }

    #[allow(dead_code)]
    pub fn recorded(&self) -> Vec<(String, serde_json::Value)> {
        self.recorded.lock().unwrap().clone()
    }

    /// The events recorded so far, which are then forgotten.
    #[allow(dead_code)]
    pub fn take(&self) -> Vec<(String, serde_json::Value)> {
        std::mem::take(&mut *self.recorded.lock().unwrap())
    }
}

impl SessionEvents for TestEvents {
    fn waiting(&self, wait: &mut dyn FnMut()) {
        let hook = self.waiting.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook();
        }
        wait()
    }

    fn emit(&self, event: &str, payload: serde_json::Value) {
        self.record(event, payload);
    }

    fn notice(&self, notice: ChooserNotice) {
        self.record("notice", serde_json::to_value(notice).unwrap());
    }
}

/// A clock the test sets and moves, with its own time zone, in place of the
/// computer's.
pub struct ManualClock(Mutex<jiff::ZonedDateTime>, Mutex<Option<OnReading>>);

/// How many readings to let pass, and what to run at the one after.
type OnReading = (usize, Box<dyn FnOnce() + Send>);

impl ManualClock {
    /// Starts at `rfc3339`, whose offset is the clock's time zone.
    #[allow(dead_code)]
    pub fn at(rfc3339: &str) -> Arc<Self> {
        Arc::new(Self(Mutex::new(at_offset(rfc3339)), Mutex::new(None)))
    }

    /// Runs `hook` once, at the reading after `skip` more, on the reader's
    /// thread: to have something happen part-way through a command.
    #[allow(dead_code)]
    pub fn on_reading(&self, skip: usize, hook: impl FnOnce() + Send + 'static) {
        *self.1.lock().unwrap() = Some((skip, Box::new(hook)));
    }

    #[allow(dead_code)]
    pub fn set(&self, rfc3339: &str) {
        *self.0.lock().unwrap() = at_offset(rfc3339);
    }

    #[allow(dead_code)]
    pub fn advance(&self, by: jiff::SignedDuration) {
        let mut now = self.0.lock().unwrap();
        *now = &*now + by;
    }
}

/// `rfc3339` at the offset it is written with, as the session's clock gives a
/// time: a time zone fixed at that offset.
#[allow(dead_code)]
pub fn at_offset(rfc3339: &str) -> jiff::ZonedDateTime {
    let offset = jiff::fmt::temporal::Pieces::parse(rfc3339).unwrap().to_numeric_offset();
    let at = rfc3339.parse::<jiff::Timestamp>().unwrap();
    at.to_zoned_datetime(jiff::tz::TimeZone::fixed(offset.expect("an offset")))
}

impl Clock for ManualClock {
    fn now(&self) -> jiff::ZonedDateTime {
        let due = {
            let mut pending = self.1.lock().unwrap();
            match pending.as_mut() {
                Some((0, _)) => pending.take(),
                Some((skip, _)) => {
                    *skip -= 1;
                    None
                }
                None => None,
            }
        };
        // Taken first: the hook reads the clock itself.
        if let Some((_, hook)) = due {
            hook();
        }
        self.0.lock().unwrap().clone()
    }
}

/// An empty session reporting to a [`TestEvents`], with decrypted document
/// copies in `opened_documents`.
#[allow(dead_code)]
pub fn test_session(opened_documents: &Path) -> (Session, Arc<TestEvents>) {
    let events = Arc::new(TestEvents::default());
    let session = Session::new(
        events.clone(),
        Some(opened_documents.to_owned()),
        Arc::new(Reach::Unconfined),
    );
    (session, events)
}

/// [`test_session`] on `clock`.
#[allow(dead_code)]
pub fn test_session_at(
    opened_documents: &Path,
    clock: Arc<ManualClock>,
) -> (Session, Arc<TestEvents>) {
    let events = Arc::new(TestEvents::default());
    let session = Session::new(
        events.clone(),
        Some(opened_documents.to_owned()),
        Arc::new(Reach::Unconfined),
    )
    .with_clock(clock);
    (session, events)
}

/// [`test_session_at`] under `reach`, for a test that runs a command as a
/// Flatpak would (011 data-model.md "Reach"): the session hands `reach` to the
/// closes, backups and upgrades it starts itself.
#[allow(dead_code)]
pub fn test_session_reaching(
    opened_documents: &Path,
    clock: Arc<ManualClock>,
    reach: Arc<Reach>,
) -> (Session, Arc<TestEvents>) {
    let events = Arc::new(TestEvents::default());
    let session =
        Session::new(events.clone(), Some(opened_documents.to_owned()), reach).with_clock(clock);
    (session, events)
}

/// Opens the database at `path` with [`TEST_PASSPHRASE`] only to look at
/// it: keyed and configured like the app's connections, but nothing is
/// written, not even the open marker.
#[allow(dead_code)]
pub fn peek(path: &Path) -> Connection {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .expect("could not open the file");
    conn.pragma_update(None, "key", TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    conn
}

/// A tiny (20x20, solid red) but genuinely valid PNG, so
/// `services::photos`'s real image-decoding thumbnail generator has real
/// bytes to decode — no mocks, per the constitution.
// Shared by every integration-test crate, but only some of them use each helper.
#[allow(dead_code)]
pub fn sample_png_bytes() -> Vec<u8> {
    vec![
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 20, 0, 0, 0, 20, 8,
        2, 0, 0, 0, 2, 235, 138, 90, 0, 0, 0, 26, 73, 68, 65, 84, 120, 218, 99, 248, 207, 192, 64,
        54, 98, 24, 213, 60, 170, 121, 84, 243, 168, 230, 129, 213, 12, 0, 49, 205, 142, 128, 132,
        11, 139, 140, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]
}

/// One spreadsheet data row built from named cells, in the real export
/// column order (so adding or dropping a column never means hand-editing
/// positional literals). Columns not named are blank; a later entry for the
/// same column wins.
#[allow(dead_code)]
pub fn csv_row(cells: &[(&str, &str)]) -> String {
    for (name, _) in cells {
        assert!(FIREARM_COLUMNS.contains(name), "unknown spreadsheet column {name}");
    }
    FIREARM_COLUMNS
        .iter()
        .map(|column| {
            cells.iter().rev().find(|(name, _)| name == column).map_or("", |(_, value)| value)
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A complete, valid Handgun row for `make`/`model`/`serial` (a blank
/// serial means "no serial number", attested), with `extra` cells layered
/// on top.
#[allow(dead_code)]
pub fn csv_firearm(make: &str, model: &str, serial: &str, extra: &[(&str, &str)]) -> String {
    let mut cells = vec![
        ("make", make),
        ("model", model),
        ("serial_number", serial),
        ("no_serial_attested", if serial.is_empty() { "TRUE" } else { "FALSE" }),
        ("caliber", "9mm"),
        ("firearm_type", "Handgun"),
        ("estimated_value", "500.00"),
    ];
    cells.extend_from_slice(extra);
    csv_row(&cells)
}

/// The export header plus `rows`, newline-terminated — a whole import file.
#[allow(dead_code)]
pub fn csv_file(rows: &[String]) -> String {
    let mut lines = vec![FIREARM_COLUMNS.join(",")];
    lines.extend_from_slice(rows);
    lines.join("\n") + "\n"
}

/// A new valid record identifier (006 FR-019, 009 FR-001), for tests that
/// insert a record (a firearm, an accessory, a policy, a photo or a document)
/// with raw SQL.
#[allow(dead_code)]
pub fn uid() -> String {
    hoplodex_lib::services::record_id::generate()
}

/// A valid, active Handgun record for `make`/`model`/`serial`, every other
/// optional field empty — tests set only what they exercise.
#[allow(dead_code)]
pub fn firearm(make: &str, model: &str, serial: &str) -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: make.into(),
        model: model.into(),
        serial_number: Some(serial.into()),
        no_serial_attested: false,
        caliber: "9mm".into(),
        firearm_type_id: 1,
        nickname: None,
        notes: None,
        accessories: None,
        barrel_length_hundredths: None,
        overall_length_hundredths: None,
        weight_tenths_oz: None,
        capacity: None,
        finish: None,
        condition: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        scheduled_coverage_amount: None,
        origin: None,
        year_of_manufacture: None,
        country_of_manufacture: None,
        importer_name: None,
        original_make: None,
        original_model: None,
        original_serial_number: None,
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        cartridge: None,
        action_type_id: None,
        mounted_on: None,
    }
}

/// A valid accessory (kind 1, a seeded one) named `make` `model`.
#[allow(dead_code)]
pub fn accessory(make: &str, model: &str) -> hoplodex_lib::models::accessory::AccessoryInput {
    hoplodex_lib::models::accessory::AccessoryInput {
        accessory_kind_id: 1,
        make: make.into(),
        model: model.into(),
        serial_number: None,
        caliber: None,
        cartridge: None,
        notes: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        storage_location_id: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        scheduled_coverage_amount: None,
        mounted_on: None,
    }
}

/// Lets the next record of `table` take the number of the newest one that was
/// deleted, as a database from before 406 did: rewinds the table's sequence to
/// its highest remaining number. Only a test makes the repeat; the app's
/// tables never do (406). For the tests of the guard on a record's `uid`.
#[allow(dead_code)]
pub fn rewind_record_numbers(conn: &Connection, table: &str) {
    conn.execute(
        &format!(
            "UPDATE sqlite_sequence SET seq = (SELECT COALESCE(MAX(id), 0) FROM {table}) \
             WHERE name = ?1"
        ),
        [table],
    )
    .unwrap();
}

/// A valid policy running `start` to `end` (ISO dates); a `limit` makes it
/// a blanket policy, `None` a schedule-only one.
#[allow(dead_code)]
pub fn policy(name: &str, start: &str, end: &str, limit: Option<i64>) -> InsurancePolicyInput {
    InsurancePolicyInput {
        name: name.into(),
        policy_number: format!("{name}-1"),
        insurance_company: "Acme Insurance".into(),
        company_contact: None,
        agent_name: None,
        agent_contact: None,
        notes: None,
        blanket_coverage_limit: limit,
        // 026: with unscheduled coverage, a limit per record no record can be
        // over without the coverage being over too, and every accessory covered.
        limit_per_record: limit,
        mounted_accessories_share_limit: limit.map(|_| false),
        covers_unattached_accessories: limit.map(|_| true),
        // 029: unscheduled coverage applies at every location, as it did before
        // there were locations.
        covers_every_storage_location: limit.map(|_| true),
        storage_location_ids: Vec::new(),
        effective_start_date: start.into(),
        effective_end_date: end.into(),
    }
}

#[allow(dead_code)]
pub fn date(iso: &str) -> jiff::civil::Date {
    jiff::civil::Date::strptime("%Y-%m-%d", iso).unwrap()
}

/// The tables of the files an import takes, read as the app reads them: in
/// the import helper (`CARGO_BIN_EXE_hoplodex --import-helper`), under the
/// import limits, without being stopped (008 FR-006).
#[allow(dead_code)]
pub fn try_read_files(
    files: &[hoplodex_lib::commands::import_export::ImportFile],
) -> Result<Vec<hoplodex_lib::services::spreadsheet::ReadTable>, hoplodex_lib::commands::CommandError>
{
    hoplodex_lib::services::import_reader::read_files(
        Path::new(env!("CARGO_BIN_EXE_hoplodex")),
        files,
        &|| false,
        &|| true,
        &mut |_, _, _| {},
    )
}

/// [`try_read_files`] for files that read.
#[allow(dead_code)]
pub fn read_files(
    files: &[hoplodex_lib::commands::import_export::ImportFile],
) -> Vec<hoplodex_lib::services::spreadsheet::ReadTable> {
    try_read_files(files).unwrap_or_else(|e| panic!("reading the import files: {e:?}"))
}

/// One file for `import_collection`, read (specs/006-accessory-links: an
/// import takes one or two files).
#[allow(dead_code)]
pub fn read_import(
    path: impl AsRef<std::path::Path>,
    format: hoplodex_lib::services::spreadsheet::SpreadsheetFormat,
) -> Vec<hoplodex_lib::services::spreadsheet::ReadTable> {
    read_files(&[hoplodex_lib::commands::import_export::ImportFile {
        file_path: path.as_ref().to_path_buf(),
        format,
    }])
}

/// The record set of an export of these firearms alone.
#[allow(dead_code)]
pub fn firearm_records(ids: &[i64]) -> hoplodex_lib::commands::import_export::ExportRecords {
    hoplodex_lib::commands::import_export::ExportRecords {
        firearm_ids: ids.to_vec(),
        accessory_ids: Vec::new(),
        policy_ids: Vec::new(),
        storage_location_ids: Vec::new(),
    }
}

/// The bytes of a checked-in document fixture from
/// `tests/fixtures/documents/` (its `SOURCE.md` says how each was made).
#[allow(dead_code)]
pub fn document_fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/documents").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("reading fixture {}: {e}", path.display()))
}

/// How many stored values [`assert_stored_times_read_back`] checked, by shape.
#[allow(dead_code)]
#[derive(Debug, Default)]
pub struct TimesChecked {
    /// `YYYY-MM-DD`.
    pub days: usize,
    /// `YYYY-MM-DDTHH:MM:SSZ`, UTC.
    pub utc_times: usize,
    /// `YYYY-MM-DDTHH:MM:SS`, local.
    pub local_times: usize,
}

/// Every text value in every table of `conn` shaped like a stored day or time
/// reads with the app's parser and writes back byte for byte with its
/// formatter: what chrono stored, jiff reads and writes unchanged (#197).
#[allow(dead_code)]
pub fn assert_stored_times_read_back(conn: &Connection) -> TimesChecked {
    use hoplodex_lib::services::review_dates::{day, parse_day};

    // `9` is a digit; anything else must be itself.
    let shaped = |text: &str, shape: &str| {
        text.len() == shape.len()
            && text
                .bytes()
                .zip(shape.bytes())
                .all(|(t, s)| if s == b'9' { t.is_ascii_digit() } else { t == s })
    };
    let tables: Vec<String> = conn
        // A virtual table (the search index) reads through its content table,
        // which is checked as itself.
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND sql NOT LIKE 'CREATE VIRTUAL%'",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut checked = TimesChecked::default();
    for table in tables {
        let columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for column in columns {
            let values: Vec<String> = conn
                .prepare(&format!(
                    "SELECT DISTINCT \"{column}\" FROM \"{table}\" WHERE typeof(\"{column}\") = 'text'"
                ))
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for text in values {
                let what = format!("{table}.{column} = {text:?}");
                if shaped(&text, "9999-99-99") {
                    let read = parse_day(&text, "%Y-%m-%d").unwrap_or_else(|| panic!("{what}"));
                    assert_eq!(day(read), text, "{what}");
                    checked.days += 1;
                } else if shaped(&text, "9999-99-99T99:99:99Z") {
                    let read: jiff::Timestamp = text.parse().unwrap_or_else(|_| panic!("{what}"));
                    assert_eq!(read.strftime("%Y-%m-%dT%H:%M:%SZ").to_string(), text, "{what}");
                    checked.utc_times += 1;
                } else if shaped(&text, "9999-99-99T99:99:99") {
                    let read = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%S", &text)
                        .unwrap_or_else(|_| panic!("{what}"));
                    assert_eq!(read.strftime("%Y-%m-%dT%H:%M:%S").to_string(), text, "{what}");
                    checked.local_times += 1;
                }
            }
        }
    }
    checked
}

/// `jpeg` with Extended XMP segments before its own, up to `size` bytes in
/// all: each a GUID, a total size never reached, an offset and one byte of
/// data. zune-jpeg 0.5 goes back over all it has kept after each marker.
#[allow(dead_code)]
pub fn full_of_extended_xmp(jpeg: &[u8], size: usize) -> Vec<u8> {
    let name = b"http://ns.adobe.com/xmp/extension/\0";
    let length = u16::try_from(2 + name.len() + 41).unwrap();
    let mut full = jpeg[..2].to_vec();
    for offset in 0u32.. {
        if full.len() >= size {
            break;
        }
        full.extend([0xFF, 0xE1]);
        full.extend(length.to_be_bytes());
        full.extend(name);
        full.extend([b'a'; 32]);
        full.extend(u32::MAX.to_be_bytes());
        full.extend(offset.to_be_bytes());
        full.push(0);
    }
    full.extend(&jpeg[2..]);
    full
}

/// A baseline 8 × 8 JPEG of `components` components (1 or 3), in `scans`
/// scans of one component each, every block flat. zune-jpeg decodes each of
/// three components' scans, whatever their number.
#[allow(dead_code)]
pub fn jpeg_of_scans(components: u8, scans: usize) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00];
    jpeg.extend([1; 64]);
    jpeg.extend([0xFF, 0xC0, 0x00, 8 + 3 * components, 8, 0, 8, 0, 8, components]);
    for id in 1..=components {
        jpeg.extend([id, 0x11, 0]);
    }
    // A DC and an AC table, each one code (`0`): no difference, end of block.
    for class in [0x00, 0x10] {
        jpeg.extend([0xFF, 0xC4, 0x00, 0x14, class, 1]);
        jpeg.extend([0; 16]);
    }
    for scan in 0..scans {
        let component = (scan % usize::from(components)) as u8 + 1;
        jpeg.extend([0xFF, 0xDA, 0x00, 0x08, 1, component, 0x00, 0, 0x3F, 0, 0x3F]);
    }
    jpeg.extend([0xFF, 0xD9]);
    jpeg
}

/// A photo dropped onto the window and added as the app adds it
/// (`add_dropped_photo`), in a session over `db`'s open database.
#[allow(dead_code)]
pub fn add_dropped_photo(
    db: &mut TestDb,
    owner: RecordRef,
    path: &Path,
    reach: &Reach,
) -> Result<PhotoSummary, CommandError> {
    let conn = std::mem::replace(&mut db.conn, Connection::open_in_memory().unwrap());
    let session = Session::default();
    session.install(OpenDatabase::new(conn, &db.path()).unwrap());
    let id = session.current_id();
    session.record_drop(vec![path.to_owned()]);
    let added = photo_ops::add_dropped_photo(&session, id, owner, path, reach);
    db.conn = session.take(id).expect("still open").conn;
    added
}

/// Moves the database at `path` into a folder beside it and leaves a relative
/// link in its place. Returns the file the link leads to.
#[cfg(unix)]
#[allow(dead_code)]
pub fn move_behind_a_link(path: &std::path::Path) -> std::path::PathBuf {
    let folder = path.parent().unwrap().join("elsewhere");
    std::fs::create_dir(&folder).unwrap();
    std::fs::rename(path, folder.join("Real.hoplodex")).unwrap();
    std::os::unix::fs::symlink("elsewhere/Real.hoplodex", path).unwrap();
    folder.join("Real.hoplodex")
}

/// Sets the permission bits of the file `path` leads to, or reads them.
#[cfg(unix)]
#[allow(dead_code)]
pub fn set_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[allow(dead_code)]
pub fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// One PNG chunk, with its length and CRC.
#[allow(dead_code)]
pub fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let body = [kind.as_slice(), data].concat();
    let crc = !body.iter().fold(u32::MAX, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
        crc
    });
    [&(data.len() as u32).to_be_bytes(), body.as_slice(), &crc.to_be_bytes()].concat()
}

/// `raw` as a zlib stream of one stored block (under 64 KiB).
#[allow(dead_code)]
pub fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let len = u16::try_from(raw.len()).expect("a small fixture");
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend(len.to_le_bytes());
    out.extend((!len).to_le_bytes());
    out.extend(raw);
    out.extend(((b << 16) | a).to_be_bytes());
    out
}

/// A PNG written by hand, so a test says exactly what is in it: `rows` are the
/// pixel rows without their filter bytes, and `before` the chunks that come
/// between the header and the picture data.
#[allow(dead_code)]
pub fn png_file(
    (width, height): (u32, u32),
    (depth, color): (u8, u8),
    before: &[Vec<u8>],
    rows: &[Vec<u8>],
) -> Vec<u8> {
    let header =
        [&width.to_be_bytes()[..], &height.to_be_bytes(), &[depth, color, 0, 0, 0]].concat();
    let raw: Vec<u8> = rows.iter().flat_map(|row| [&[0], row.as_slice()].concat()).collect();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend(png_chunk(b"IHDR", &header));
    png.extend(before.concat());
    png.extend(png_chunk(b"IDAT", &zlib_stored(&raw)));
    png.extend(png_chunk(b"IEND", &[]));
    png
}

/// Camera data holding only an orientation tag of `value`.
#[allow(dead_code)]
pub fn exif_orientation(value: u16) -> Vec<u8> {
    let mut tiff = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
    tiff.extend(value.to_le_bytes());
    tiff.extend([0; 6]);
    tiff
}

/// An RGB PNG from a picture drawn in letters, one row a string, each letter
/// its own color, with `exif` as its camera data when given.
#[allow(dead_code)]
pub fn letters_png(grid: &[&str], exif: Option<&[u8]>) -> Vec<u8> {
    let rows: Vec<Vec<u8>> =
        grid.iter().map(|row| row.bytes().flat_map(letter_color).collect()).collect();
    let before: Vec<Vec<u8>> = exif.map(|data| png_chunk(b"eXIf", data)).into_iter().collect();
    png_file((grid[0].len() as u32, grid.len() as u32), (8, 2), &before, &rows)
}

#[allow(dead_code)]
pub fn letter_color(letter: u8) -> [u8; 3] {
    let n = letter - b'A' + 1;
    [n * 40, n * 20 + 1, 200 - n * 20]
}

/// The type and data of each chunk of `png`, in order.
#[allow(dead_code)]
pub fn png_chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut at = 8;
    let mut chunks = Vec::new();
    while at + 12 <= png.len() {
        let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
        let kind = png[at + 4..at + 8].try_into().unwrap();
        chunks.push((kind, png[at + 8..at + 8 + length].to_vec()));
        at += 12 + length;
    }
    chunks
}
