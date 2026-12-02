//! 016 (insurance policies through the spreadsheet) through `ops`, against
//! real temporary SQLCipher databases and real files, read in the import
//! helper as the app reads them (no mocks):
//!
//! - **016 US1:** the policy table in both formats and the round trip into an
//!   empty database (016 SC-001).
//! - **016 US2:** matching by record ID and by name, keep and replace, and "Add as
//!   new" refused (016 SC-002).
//! - **016 US3:** what a whole and a filtered export take.
//! - **016 US4:** bad policy rows, overlapping blanket rows, record IDs across
//!   tables, and the rows that name a failed policy row (016 SC-003).
//!
//! Written before the implementation (016 tasks.md T011, T022, T029, T034),
//! against 016 contracts/spreadsheet-format.md and contracts/tauri-commands.md.

use crate::sheets;
use crate::support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::{ListFirearmsInput, ops as firearm_ops};
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::import_export::{
    ConflictResolution, ExportResult, ImportResult, ImportSessionStore, ResolveResult,
};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{DispositionType, FirearmInput, FirearmStatus};
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::services::record_id;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::{POLICY_COLUMNS, SpreadsheetFormat};
use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;
use serde_json::{Value, json};
use sheets::{
    Table, accessory_cells, accessory_table, firearm_cells, firearm_table, policy_cells,
    policy_row, policy_table,
};
use support::TestDb;
use tempfile::TempDir;

const OPTIC: i64 = 1;

// --- Building a collection ---------------------------------------------------------------------

fn new_policy(db: &TestDb, input: &InsurancePolicyInput) -> i64 {
    insurance::create_policy(&db.conn, input).unwrap().id
}

fn new_firearm(db: &TestDb, input: &FirearmInput) -> RecordRef {
    // Warnings confirmed, as an import saves: a firearm may be scheduled under
    // an expired policy.
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, input, true, None).unwrap().id)
}

fn new_accessory(db: &TestDb, input: &AccessoryInput) -> RecordRef {
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, input, None).unwrap().id)
}

fn accessory_with(kind: i64, fields: Value) -> AccessoryInput {
    let mut value =
        json!({ "accessoryKindId": kind, "make": "Make", "model": "Model", "status": "active" });
    for (name, field) in fields.as_object().unwrap() {
        value[name] = field.clone();
    }
    serde_json::from_value(value).unwrap()
}

fn scheduled(input: FirearmInput, policy: i64, amount: i64) -> FirearmInput {
    FirearmInput {
        insurance_policy_id: Some(policy),
        scheduled_coverage_amount: Some(amount),
        ..input
    }
}

/// A policy with every field filled in.
fn full_policy(name: &str, start: &str, end: &str, limit: Option<i64>) -> InsurancePolicyInput {
    InsurancePolicyInput {
        policy_number: format!("{name}-88120"),
        insurance_company: "Cascade Mutual".into(),
        company_contact: Some("claims@example.com".into()),
        agent_name: Some("Pat Alvarez".into()),
        agent_contact: Some("+1 800 555 0142".into()),
        notes: Some("=SUM(A1) is not a formula here".into()),
        ..support::policy(name, start, end, limit)
    }
}

/// 016 SC-001's collection: blanket and schedule-only policies, current,
/// expired and future, one named by no record; firearms and accessories
/// scheduled and not, active and disposed, and a mount. Returns the policy ids
/// by name.
fn sample_collection(db: &TestDb) -> BTreeMap<&'static str, i64> {
    let mut ids = BTreeMap::new();
    ids.insert(
        "Homeowners Blanket 2025",
        new_policy(
            db,
            &full_policy("Homeowners Blanket 2025", "2025-01-01", "2026-01-01", Some(25_000)),
        ),
    );
    // Starts the day the other ends, which the rule allows.
    ids.insert(
        "Homeowners Blanket 2026",
        new_policy(
            db,
            &support::policy("Homeowners Blanket 2026", "2026-01-01", "2027-01-01", Some(30_000)),
        ),
    );
    ids.insert(
        "Collector Schedule",
        new_policy(db, &full_policy("Collector Schedule", "2020-01-01", "2099-01-01", None)),
    );
    ids.insert(
        "Expired Rider",
        new_policy(db, &support::policy("Expired Rider", "2010-01-01", "2011-01-01", None)),
    );
    ids.insert(
        "Future Rider",
        new_policy(db, &support::policy("Future Rider", "2090-01-01", "2091-01-01", None)),
    );

    let rifle = new_firearm(
        db,
        &scheduled(support::firearm("Ruger", "Precision", "R1"), ids["Collector Schedule"], 1900),
    );
    new_firearm(db, &scheduled(support::firearm("Glock", "19", "G1"), ids["Expired Rider"], 300));
    new_firearm(
        db,
        &FirearmInput {
            status: FirearmStatus::Disposed,
            disposition_type: Some(DispositionType::Sold),
            disposition_recipient: Some("Jane Doe".into()),
            disposition_date: Some("2025-06-15".into()),
            ..support::firearm("Sig", "P226", "S1")
        },
    );
    new_accessory(
        db,
        &AccessoryInput {
            mounted_on: Some(rifle),
            ..accessory_with(
                OPTIC,
                json!({ "make": "Leupold", "model": "VX-5HD", "serialNumber": "OP-1",
                        "insurancePolicyId": ids["Collector Schedule"],
                        "scheduledCoverageAmount": 900 }),
            )
        },
    );
    new_accessory(db, &accessory_with(OPTIC, json!({ "make": "Vortex", "model": "Viper" })));
    ids
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

fn text(value: SqlValue) -> String {
    match value {
        SqlValue::Null => "(none)".to_owned(),
        SqlValue::Integer(i) => i.to_string(),
        SqlValue::Real(r) => r.to_string(),
        SqlValue::Text(t) => t,
        SqlValue::Blob(_) => "(blob)".to_owned(),
    }
}

/// Every row of `sql`, keyed by `uid`, every column but `skipped`.
fn rows_by_uid(
    conn: &Connection,
    prefix: &str,
    sql: &str,
    skipped: &[&str],
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all = BTreeMap::new();
    let mut stmt = conn.prepare(sql).unwrap();
    let names: Vec<String> = stmt.column_names().map(str::to_string).collect();
    let mut rows = stmt.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let mut record = BTreeMap::new();
        for (index, name) in names.iter().enumerate() {
            if !skipped.contains(&name.as_str()) {
                record.insert(name.clone(), text(row.get::<_, SqlValue>(index).unwrap()));
            }
        }
        all.insert(format!("{prefix}:{}", record["uid"]), record);
    }
    all
}

/// Every policy, firearm and accessory, every column but the database's own
/// keys and timestamps: a record's policy by name and its mount by the host's
/// identifier. Two databases with the same dump hold the same policies,
/// records, fields, identifiers, schedules and mounts.
fn dump(conn: &Connection) -> BTreeMap<String, BTreeMap<String, String>> {
    let keys = ["id", "created_at", "updated_at", "thumbnail_photo_id", "insurance_policy_id"];
    let mut all = rows_by_uid(conn, "policies", "SELECT * FROM insurance_policies", &keys);
    for (table, item_column) in
        [("firearms", "item_firearm_id"), ("accessories", "item_accessory_id")]
    {
        let sql = format!(
            "SELECT t.*,
                    (SELECT name FROM insurance_policies p WHERE p.id = t.insurance_policy_id)
                        AS policy_name,
                    (SELECT COALESCE(
                        (SELECT uid FROM firearms f WHERE f.id = m.host_firearm_id),
                        (SELECT uid FROM accessories a WHERE a.id = m.host_accessory_id))
                     FROM mounts m WHERE m.{item_column} = t.id) AS mounted_on
             FROM {table} t"
        );
        all.extend(rows_by_uid(conn, table, &sql, &keys));
    }
    all
}

fn policies_dump(conn: &Connection) -> BTreeMap<String, BTreeMap<String, String>> {
    rows_by_uid(
        conn,
        "policies",
        "SELECT * FROM insurance_policies",
        &["id", "created_at", "updated_at"],
    )
}

fn policy_uid(conn: &Connection, id: i64) -> String {
    conn.query_row("SELECT uid FROM insurance_policies WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}

fn policy_id(conn: &Connection, name: &str) -> Option<i64> {
    conn.query_row("SELECT id FROM insurance_policies WHERE name = ?1", [name], |r| r.get(0)).ok()
}

/// The policy a firearm or accessory with this make is scheduled under.
fn policy_of(conn: &Connection, table: &str, make: &str) -> Option<i64> {
    conn.query_row(
        &format!("SELECT insurance_policy_id FROM {table} WHERE make = ?1"),
        [make],
        |r| r.get(0),
    )
    .unwrap()
}

// --- Exporting and importing ---------------------------------------------------------------------

fn export(
    db: &TestDb,
    dest: &Path,
    format: SpreadsheetFormat,
    scope: &str,
    filter: Option<&ListFirearmsInput>,
) -> ExportResult {
    let records = import_export_ops::export_records(&db.conn, scope, filter).unwrap();
    import_export_ops::export_collection(
        &db.conn,
        dest,
        "out",
        format,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap()
}

/// The files an import of `exported` takes: the workbook, or every CSV file.
fn files_of(exported: &ExportResult) -> Vec<PathBuf> {
    let mut files = vec![exported.spreadsheet_path.clone()];
    files.extend(exported.accessory_spreadsheet_path.clone());
    files.extend(exported.policy_spreadsheet_path.clone());
    files
}

fn import(db: &TestDb, store: &ImportSessionStore, paths: &[&Path]) -> ImportResult {
    sheets::import(&db.conn, store, paths).unwrap()
}

fn import_err(db: &TestDb, paths: &[&Path]) -> CommandError {
    sheets::import(&db.conn, &ImportSessionStore::new(), paths).unwrap_err()
}

fn resolve_all(
    db: &TestDb,
    store: &ImportSessionStore,
    result: &ImportResult,
    action: &str,
) -> ResolveResult {
    import_export_ops::resolve_import_conflicts(
        &db.conn,
        store,
        &result.session_id,
        &[],
        Some(action),
    )
    .unwrap()
}

fn resolve_one(
    db: &TestDb,
    store: &ImportSessionStore,
    result: &ImportResult,
    conflict_id: &str,
    action: &str,
) -> ResolveResult {
    let resolutions = [ConflictResolution {
        conflict_id: conflict_id.into(),
        action: action.into(),
        with_mounted: Vec::new(),
    }];
    import_export_ops::resolve_import_conflicts(
        &db.conn,
        store,
        &result.session_id,
        &resolutions,
        None,
    )
    .unwrap()
}

fn conflicts_json(result: &ImportResult) -> Vec<Value> {
    result.conflicts.iter().map(|c| serde_json::to_value(c).unwrap()).collect()
}

fn policy_csv(dir: &Path, rows: &[Vec<String>]) -> PathBuf {
    sheets::csv_in(dir, "policies.csv", &policy_table(rows))
}

fn firearm_csv(dir: &Path, rows: &[Vec<String>]) -> PathBuf {
    sheets::csv_in(dir, "firearms.csv", &firearm_table(rows))
}

fn errors_for(result: &ImportResult, table: &str, row: u64) -> Vec<String> {
    sheets::messages_for(&result.row_errors, table, row)
}

/// The policy table as the export wrote it, by format.
fn exported_policy_table(exported: &ExportResult) -> Option<Table> {
    match &exported.policy_spreadsheet_path {
        Some(path) => Some(sheets::read_csv(path)),
        None => sheets::read_workbook(&exported.spreadsheet_path)
            .into_iter()
            .find(|(name, _)| name == "Policies")
            .map(|(_, table)| table),
    }
}

fn table_row<'a>(table: &'a Table, name: &str) -> &'a [String] {
    let column = sheets::column(table, "name");
    table.iter().skip(1).find(|row| row[column] == name).unwrap_or_else(|| panic!("no {name} row"))
}

// --- 016 US1: Move a collection with its policies -------------------------------------------------

/// 016 US1-1: a "Policies" sheet after the others, one row per policy, every
/// field, blank limit for a schedule-only policy.
#[test]
fn us1_1_a_workbook_export_has_a_policies_sheet_with_every_field() {
    let db = TestDb::new();
    let ids = sample_collection(&db);
    let dir = TempDir::new().unwrap();

    let exported = export(&db, dir.path(), SpreadsheetFormat::Xlsx, "all", None);

    let sheets = sheets::read_workbook(&exported.spreadsheet_path);
    let names: Vec<&str> = sheets.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Firearms", "Accessories", "Policies"]);
    assert_eq!(exported.policy_spreadsheet_path, None, "a workbook's policies are in its sheet");
    assert_eq!(exported.exported_policy_count, 5);
    let table = &sheets[2].1;
    assert_eq!(table[0], POLICY_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
    assert_eq!(table.len(), 6, "a header and one row per policy");

    let home = table_row(table, "Homeowners Blanket 2025");
    let uid = policy_uid(&db.conn, ids["Homeowners Blanket 2025"]);
    assert_eq!(
        home,
        [
            uid.as_str(),
            "Homeowners Blanket 2025",
            "Homeowners Blanket 2025-88120",
            "Cascade Mutual",
            "25000",
            "25000",
            "FALSE",
            "TRUE",
            // 029 FR-012: it applies at every location, with none to name.
            "TRUE",
            "",
            "2025-01-01",
            "2026-01-01",
            "claims@example.com",
            "Pat Alvarez",
            "+1 800 555 0142",
            "=SUM(A1) is not a formula here",
            "",
        ]
    );
    let schedule = table_row(table, "Collector Schedule");
    assert_eq!(schedule[sheets::column(table, "unscheduled_coverage_limit")], "");
}

/// 016 US1-2, FR-014: a CSV export writes `{base}-policies.csv` beside the
/// other two, protected against formula injection.
#[test]
fn us1_2_a_csv_export_writes_the_policy_file_beside_the_others() {
    let db = TestDb::new();
    sample_collection(&db);
    let dir = TempDir::new().unwrap();

    let exported = export(&db, dir.path(), SpreadsheetFormat::Csv, "all", None);

    assert_eq!(exported.policy_spreadsheet_path, Some(dir.path().join("out-policies.csv")));
    assert_eq!(exported.exported_policy_count, 5);
    let raw = std::fs::read_to_string(dir.path().join("out-policies.csv")).unwrap();
    assert!(raw.contains("'=SUM(A1) is not a formula here"), "{raw}");
    assert!(raw.contains("'+1 800 555 0142"), "{raw}");
    let table = sheets::read_csv(&dir.path().join("out-policies.csv"));
    assert_eq!(table[0], POLICY_COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>());
}

/// 016 US1-3, SC-001, FR-014: an export imported into an empty database, in
/// either format, reproduces every policy, record, field, identifier,
/// schedule and mount.
#[test]
fn us1_3_the_round_trip_into_an_empty_database_reproduces_everything() {
    for format in [SpreadsheetFormat::Xlsx, SpreadsheetFormat::Csv] {
        let source = TestDb::new();
        sample_collection(&source);
        let dir = TempDir::new().unwrap();
        let exported = export(&source, dir.path(), format, "all", None);
        let files = files_of(&exported);
        assert_eq!(files.len(), if format == SpreadsheetFormat::Csv { 3 } else { 1 });

        let target = TestDb::new();
        let store = ImportSessionStore::new();
        let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
        let result = import(&target, &store, &paths);

        assert!(result.row_errors.is_empty(), "{format:?}: {:?}", result.row_errors);
        assert!(result.conflicts.is_empty(), "{format:?}");
        assert_eq!(result.imported_policy_count, 5, "{format:?}");
        assert_eq!(result.imported_count, 5 + 3 + 2, "{format:?}");
        assert_eq!(dump(&target.conn), dump(&source.conn), "{format:?}");
    }
}

/// 016 US1-4: no policy, no policy table, and no file left reserved.
#[test]
fn us1_4_an_export_with_no_policy_writes_no_policy_table() {
    let db = TestDb::new();
    new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    new_accessory(&db, &accessory_with(OPTIC, json!({})));
    let dir = TempDir::new().unwrap();

    let csv = export(&db, dir.path(), SpreadsheetFormat::Csv, "all", None);
    assert_eq!(csv.policy_spreadsheet_path, None);
    assert_eq!(csv.exported_policy_count, 0);
    let mut names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["out-accessories.csv", "out.csv", "out_documents", "out_photos"]);

    let xlsx = export(&db, dir.path(), SpreadsheetFormat::Xlsx, "all", None);
    let sheets: Vec<String> =
        sheets::read_workbook(&xlsx.spreadsheet_path).into_iter().map(|(name, _)| name).collect();
    assert_eq!(sheets, ["Firearms", "Accessories"]);
}

/// 016 US1-5: a policy table alone adds policies and nothing else, as a CSV
/// file and as a workbook of one sheet.
#[test]
fn us1_5_a_policy_table_alone_adds_only_policies() {
    let dir = TempDir::new().unwrap();
    let table = policy_table(&[
        policy_cells(
            "Home",
            &[
                ("unscheduled_coverage_limit", "$10,000"),
                ("limit_per_firearm_or_accessory", "$2,500"),
                ("mounted_accessories_share_limit", "FALSE"),
                ("covers_unattached_accessories", "TRUE"),
            ],
        ),
        policy_cells("Rider", &[]),
    ]);
    let csv = sheets::csv_in(dir.path(), "policies.csv", &table);
    let book = dir.path().join("policies.xlsx");
    sheets::write_workbook(&book, &[("Policies", &table)]);

    for path in [&csv, &book] {
        let db = TestDb::new();
        let result = import(&db, &ImportSessionStore::new(), &[path]);
        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert_eq!((result.imported_count, result.imported_policy_count), (2, 2));
        assert_eq!(count(&db.conn, "insurance_policies"), 2);
        assert_eq!(count(&db.conn, "firearms") + count(&db.conn, "accessories"), 0);
        let home = insurance::get_policy(&db.conn, policy_id(&db.conn, "Home").unwrap()).unwrap();
        assert_eq!(home.blanket_coverage_limit, Some(10_000));
        let rider = insurance::get_policy(&db.conn, policy_id(&db.conn, "Rider").unwrap()).unwrap();
        assert_eq!(rider.blanket_coverage_limit, None, "a blank limit is no blanket coverage");
    }
}

/// 016 US1-6: a spreadsheet with no policy table imports as before.
#[test]
fn us1_6_a_spreadsheet_without_a_policy_table_imports_as_before() {
    let db = TestDb::new();
    let home = new_policy(&db, &support::policy("Home", "2020-01-01", "2099-01-01", None));
    let dir = TempDir::new().unwrap();
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", " HOME "), ("scheduled_coverage_amount", "500")],
        )],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_policy_count, 0);
    assert_eq!(policy_of(&db.conn, "firearms", "Glock"), Some(home));
    assert_eq!(count(&db.conn, "insurance_policies"), 1);
}

/// 016 FR-007: rows in this import's policy table schedule the other tables'
/// rows, whatever the order of the files.
#[test]
fn rows_naming_a_policy_created_by_the_same_import_are_scheduled_under_it() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", "rider"), ("scheduled_coverage_amount", "500")],
        )],
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("insurance_policy_name", "Rider"), ("scheduled_coverage_amount", "200")],
        )]),
    );
    let policies = policy_csv(dir.path(), &[policy_cells("Rider", &[])]);

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories, &policies]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    let rider = policy_id(&db.conn, "Rider").unwrap();
    assert_eq!(policy_of(&db.conn, "firearms", "Glock"), Some(rider));
    assert_eq!(policy_of(&db.conn, "accessories", "Make"), Some(rider));
}

/// 016 FR-007: at most three files, and one table of each kind.
#[test]
fn four_files_or_two_policy_tables_stop_the_import_before_any_row_is_saved() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let first = sheets::csv_in(dir.path(), "first.csv", &policy_table(&[policy_cells("A", &[])]));
    let second = sheets::csv_in(dir.path(), "second.csv", &policy_table(&[policy_cells("B", &[])]));

    let err = import_err(&db, &[&first, &second]);
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(
        err.message,
        "first.csv and second.csv both hold insurance policies. Pick at most one firearm table, \
         one accessory table, one policy table and one storage locations table."
    );

    let files: Vec<hoplodex_lib::commands::import_export::ImportFile> =
        [&first, &second, &first, &second, &first].iter().map(|p| sheets::import_file(p)).collect();
    let err = import_export_ops::check_files(&files).unwrap_err();
    assert_eq!(
        err.message,
        "Pick at most one firearm table, one accessory table, one policy table and one \
         storage locations table: at most four files."
    );
    assert_eq!(count(&db.conn, "insurance_policies"), 0);
}

// --- 016 US2: Bring edited policies back ---------------------------------------------------------------

/// An export's policy table with `edit` applied to the row named `name`.
fn edited_policy_csv(
    db: &TestDb,
    dir: &Path,
    name: &str,
    edit: &[(&str, &str)],
) -> (PathBuf, Table) {
    let exported = export(db, dir, SpreadsheetFormat::Csv, "all", None);
    let mut table = sheets::read_csv(exported.policy_spreadsheet_path.as_ref().unwrap());
    let column = sheets::column(&table, "name");
    let row = table.iter().position(|row| row[column] == name).unwrap();
    for (field, value) in edit {
        let c = sheets::column(&table, field);
        table[row][c] = value.to_string();
    }
    (sheets::csv_in(dir, "edited-policies.csv", &table), table)
}

/// 016 US2-1, FR-009, FR-013: a policy row whose record ID is a policy's is a
/// conflict naming the row's policy, with two choices.
#[test]
fn us2_1_a_policy_row_with_a_policys_record_id_is_a_conflict_with_two_choices() {
    let db = TestDb::new();
    let ids = sample_collection(&db);
    let dir = TempDir::new().unwrap();
    let (path, _) = edited_policy_csv(&db, dir.path(), "Collector Schedule", &[]);

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 0);
    assert_eq!(result.conflicts.len(), 5);
    let conflicts = conflicts_json(&result);
    let schedule = conflicts
        .iter()
        .find(|c| c["policy"]["name"] == "Collector Schedule")
        .expect("the Collector Schedule row is a conflict");
    assert_eq!(schedule["table"], "policies");
    assert_eq!(schedule["existingRecord"], Value::Null);
    assert_eq!(schedule["duplicateAllowed"], false);
    assert_eq!(
        schedule["policy"],
        json!({ "name": "Collector Schedule", "insuranceCompany": "Cascade Mutual",
                "policyNumber": "Collector Schedule-88120" })
    );
    assert!(schedule["conflictId"].as_str().unwrap().contains("-policies-row-"));
    assert_eq!(count(&db.conn, "insurance_policies"), ids.len() as i64);
}

/// 016 US2-2: without a record ID, or with one no policy has, a row matches by
/// name, ignoring A-Z case and surrounding spaces.
#[test]
fn us2_2_a_row_without_a_known_record_id_matches_by_name() {
    let db = TestDb::new();
    let home = new_policy(&db, &support::policy("Home", "2020-01-01", "2099-01-01", None));
    let dir = TempDir::new().unwrap();
    let unknown = record_id::generate();
    let path = policy_csv(
        dir.path(),
        &[policy_cells(" HOME ", &[]), policy_cells("home", &[("record_id", unknown.as_str())])],
    );

    let uid = policy_uid(&db.conn, home);
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.conflicts.len(), 2, "both rows match the one policy");
    assert_eq!(count(&db.conn, "insurance_policies"), 1);
    let replaced = resolve_all(&db, &store, &result, "overwrite");
    assert!(replaced.unresolved.is_empty(), "{:?}", replaced.unresolved);
    assert_eq!(policy_uid(&db.conn, home), uid, "replace keeps the policy's identifier");
    assert_eq!(count(&db.conn, "insurance_policies"), 1);
}

/// 016 US2-3: keep leaves the policy as it was; replace takes every field of
/// the row, keeps the identifier and keeps what is scheduled under it.
#[test]
fn us2_3_keep_leaves_the_policy_and_replace_takes_the_row_keeping_its_identifier() {
    let db = TestDb::new();
    let ids = sample_collection(&db);
    let schedule = ids["Collector Schedule"];
    let uid = policy_uid(&db.conn, schedule);
    let dir = TempDir::new().unwrap();
    let (path, _) = edited_policy_csv(
        &db,
        dir.path(),
        "Collector Schedule",
        &[("agent_contact", "agent@example.com"), ("effective_end_date", "2098-06-30")],
    );
    let before = policies_dump(&db.conn);

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    let kept = resolve_all(&db, &store, &result, "skip");
    assert_eq!(kept.resolved_count, 5);
    assert_eq!(policies_dump(&db.conn), before);

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    let replaced = resolve_all(&db, &store, &result, "overwrite");
    assert!(replaced.unresolved.is_empty(), "{:?}", replaced.unresolved);
    let policy = insurance::get_policy(&db.conn, schedule).unwrap();
    assert_eq!(policy.agent_contact.as_deref(), Some("agent@example.com"));
    assert_eq!(policy.effective_end_date, "2098-06-30");
    assert_eq!(policy_uid(&db.conn, schedule), uid);
    assert_eq!(policy_of(&db.conn, "firearms", "Ruger"), Some(schedule));
    assert_eq!(policy_of(&db.conn, "accessories", "Leupold"), Some(schedule));
    assert_eq!(count(&db.conn, "insurance_policies"), 5);
}

/// 019 FR-010: replacing a policy's details through an import keeps its
/// documents, since the policy is changed, never deleted and added again.
#[test]
fn replacing_a_policy_through_an_import_keeps_its_documents() {
    let db = TestDb::new();
    let ids = sample_collection(&db);
    let schedule = ids["Collector Schedule"];
    let content: &[u8] = b"%PDF-1.4 declarations page";
    let attached = document_ops::add_document(
        &db.conn,
        DocumentOwner::Policy(schedule),
        content,
        "declarations.pdf",
    )
    .unwrap();
    let dir = TempDir::new().unwrap();
    let (path, _) = edited_policy_csv(
        &db,
        dir.path(),
        "Collector Schedule",
        &[("agent_contact", "agent@example.com")],
    );

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    let replaced = resolve_all(&db, &store, &result, "overwrite");

    assert!(replaced.unresolved.is_empty(), "{:?}", replaced.unresolved);
    let policy = insurance::get_policy(&db.conn, schedule).unwrap();
    assert_eq!(policy.agent_contact.as_deref(), Some("agent@example.com"));
    let listed = document_ops::list_documents(&db.conn, DocumentOwner::Policy(schedule)).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, attached.id);
    let kept = document_ops::get_document(&db.conn, attached.id).unwrap();
    assert_eq!(kept.file_bytes, content);
    assert_eq!(kept.original_filename, "declarations.pdf");
}

/// 016 US2-4, Edge Cases: a replacement the policy form refuses (another
/// policy's name, an overlapping blanket policy) is not applied and stays
/// open.
#[test]
fn us2_4_a_replacement_the_form_refuses_is_not_applied_and_stays_open() {
    let db = TestDb::new();
    let a = new_policy(&db, &support::policy("A", "2020-01-01", "2099-01-01", None));
    new_policy(&db, &support::policy("B", "2020-01-01", "2099-01-01", None));
    new_policy(&db, &support::policy("X", "2025-01-01", "2026-01-01", Some(1000)));
    let y = new_policy(&db, &support::policy("Y", "2027-01-01", "2028-01-01", Some(1000)));
    let dir = TempDir::new().unwrap();
    let a_uid = policy_uid(&db.conn, a);
    let y_uid = policy_uid(&db.conn, y);
    let path = policy_csv(
        dir.path(),
        &[
            // A's identifier under B's name.
            policy_cells("B", &[("record_id", a_uid.as_str())]),
            // Y's identifier with dates overlapping X.
            policy_cells(
                "Y",
                &[
                    ("record_id", y_uid.as_str()),
                    ("unscheduled_coverage_limit", "1000"),
                    ("limit_per_firearm_or_accessory", "1000"),
                    ("mounted_accessories_share_limit", "FALSE"),
                    ("covers_unattached_accessories", "TRUE"),
                    ("effective_start_date", "2025-06-01"),
                    ("effective_end_date", "2026-06-01"),
                ],
            ),
        ],
    );
    let before = policies_dump(&db.conn);

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    assert_eq!(result.conflicts.len(), 2, "the identifier wins over the name");
    let resolved = resolve_all(&db, &store, &result, "overwrite");

    assert_eq!(policies_dump(&db.conn), before);
    let unresolved = sheets::entries(&resolved.unresolved);
    assert_eq!(unresolved.len(), 2);
    assert_eq!(unresolved[0].0, "policies");
    assert!(
        unresolved[0]
            .2
            .starts_with("name: \u{201c}B\u{201d} is already the name of another policy."),
        "{}",
        unresolved[0].2
    );
    assert!(
        unresolved[1].2.starts_with(
            "effective_start_date: These dates overlap the unscheduled coverage of X \
             (2025-01-01 to 2026-01-01) at every location."
        ),
        "{}",
        unresolved[1].2
    );
    // Still open: they can be decided again.
    let kept = resolve_all(&db, &store, &result, "skip");
    assert_eq!(kept.resolved_count, 2);
}

/// 016 US2-5, Edge Cases (a renamed policy): rows naming a matched policy row's
/// name are scheduled under the policy it matched, whatever is decided.
#[test]
fn us2_5_rows_naming_a_matched_policy_row_are_scheduled_under_the_matched_policy() {
    let db = TestDb::new();
    let rider = new_policy(&db, &support::policy("Rider", "2020-01-01", "2099-01-01", None));
    let uid = policy_uid(&db.conn, rider);
    let dir = TempDir::new().unwrap();
    let policies =
        policy_csv(dir.path(), &[policy_cells("Rider 2027", &[("record_id", uid.as_str())])]);
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", "Rider 2027"), ("scheduled_coverage_amount", "500")],
        )],
    );

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&policies, &firearms]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.conflicts.len(), 1);
    assert_eq!(policy_of(&db.conn, "firearms", "Glock"), Some(rider));
    resolve_all(&db, &store, &result, "skip");
    assert_eq!(policy_of(&db.conn, "firearms", "Glock"), Some(rider));
    assert_eq!(insurance::get_policy(&db.conn, rider).unwrap().name, "Rider");
}

/// 016 US2-6, FR-010: "Add as new" is never applied to a policy row, chosen
/// for it or for every remaining row; it stays open.
#[test]
fn us2_6_add_as_new_is_never_applied_to_a_policy_row() {
    let db = TestDb::new();
    let rider = new_policy(&db, &support::policy("Rider", "2020-01-01", "2099-01-01", None));
    let uid = policy_uid(&db.conn, rider);
    let dir = TempDir::new().unwrap();
    // Matched by its identifier under a name no policy has, so a duplicate
    // would otherwise be possible.
    let path =
        policy_csv(dir.path(), &[policy_cells("Rider 2027", &[("record_id", uid.as_str())])]);

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    let conflict_id = result.conflicts[0].conflict_id.clone();

    let refused = resolve_one(&db, &store, &result, &conflict_id, "duplicate");
    let expected = vec![(
        "policies".to_string(),
        1,
        "A policy is kept or replaced, never added as new.".to_string(),
    )];
    assert_eq!(sheets::entries(&refused.unresolved), expected);
    let refused = resolve_all(&db, &store, &result, "duplicate");
    assert_eq!(sheets::entries(&refused.unresolved), expected);
    assert_eq!(count(&db.conn, "insurance_policies"), 1);

    let replaced = resolve_one(&db, &store, &result, &conflict_id, "overwrite");
    assert!(replaced.unresolved.is_empty(), "{:?}", replaced.unresolved);
    assert_eq!(insurance::get_policy(&db.conn, rider).unwrap().name, "Rider 2027");
}

/// 016 SC-002: an export imported back with keep chosen everywhere changes
/// nothing.
#[test]
fn sc_002_an_export_imported_back_with_keep_changes_nothing() {
    let db = TestDb::new();
    sample_collection(&db);
    let dir = TempDir::new().unwrap();
    let exported = export(&db, dir.path(), SpreadsheetFormat::Csv, "all", None);
    let before = dump(&db.conn);

    let files = files_of(&exported);
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &paths);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 0);
    resolve_all(&db, &store, &result, "skip");

    assert_eq!(dump(&db.conn), before);
}

/// As for firearms (issue #64): a policy gone since the file was read is not
/// replaced.
#[test]
fn a_policy_gone_since_the_file_was_read_is_not_replaced() {
    let db = TestDb::new();
    let rider = new_policy(&db, &support::policy("Rider", "2020-01-01", "2099-01-01", None));
    let dir = TempDir::new().unwrap();
    let path = policy_csv(dir.path(), &[policy_cells("Rider", &[("notes", "edited")])]);
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    db.conn.execute("DELETE FROM insurance_policies WHERE id = ?1", [rider]).unwrap();

    let resolved = resolve_all(&db, &store, &result, "overwrite");

    assert_eq!(
        sheets::entries(&resolved.unresolved),
        [(
            "policies".to_string(),
            1,
            "The record this row matched has changed since the file was read. Import the file \
             again."
                .to_string()
        )]
    );
    assert_eq!(count(&db.conn, "insurance_policies"), 0);
}

// --- 016 US3: Know what leaves the database ----------------------------------------------------------

/// 016 US3-2: the whole collection's scope counts every policy.
#[test]
fn us3_2_the_whole_collection_counts_every_policy() {
    let db = TestDb::new();
    sample_collection(&db);

    let scope = import_export_ops::get_export_scope(&db.conn, "all", None).unwrap();

    assert_eq!((scope.firearm_count, scope.accessory_count, scope.policy_count), (3, 2, 5));
}

/// 016 US3-3, FR-003: a filtered export takes the policies its rows name,
/// mounted records' included, and every blanket policy, and no other.
#[test]
fn us3_3_a_filtered_export_takes_the_named_and_the_blanket_policies() {
    let db = TestDb::new();
    new_policy(&db, &support::policy("Old Blanket", "2010-01-01", "2011-01-01", Some(1000)));
    new_policy(&db, &support::policy("Future Blanket", "2090-01-01", "2091-01-01", Some(1000)));
    let rifle_policy =
        new_policy(&db, &support::policy("Rifle Rider", "2020-01-01", "2099-01-01", None));
    let optic_policy =
        new_policy(&db, &support::policy("Optic Rider", "2020-01-01", "2099-01-01", None));
    let other = new_policy(&db, &support::policy("Other Rider", "2020-01-01", "2099-01-01", None));
    new_policy(&db, &support::policy("Unused Rider", "2020-01-01", "2099-01-01", None));
    let rifle = new_firearm(
        &db,
        &scheduled(support::firearm("Ruger", "Precision", "R1"), rifle_policy, 900),
    );
    new_accessory(
        &db,
        &AccessoryInput {
            mounted_on: Some(rifle),
            ..accessory_with(
                OPTIC,
                json!({ "insurancePolicyId": optic_policy, "scheduledCoverageAmount": 300 }),
            )
        },
    );
    new_firearm(&db, &scheduled(support::firearm("Glock", "19", "G1"), other, 400));
    let filter = ListFirearmsInput { query: Some("Ruger".into()), ..Default::default() };

    let scope = import_export_ops::get_export_scope(&db.conn, "filtered", Some(&filter)).unwrap();
    assert_eq!((scope.firearm_count, scope.accessory_count, scope.policy_count), (1, 1, 4));

    let dir = TempDir::new().unwrap();
    let exported = export(&db, dir.path(), SpreadsheetFormat::Csv, "filtered", Some(&filter));
    let table = exported_policy_table(&exported).unwrap();
    let column = sheets::column(&table, "name");
    let mut names: Vec<&str> = table.iter().skip(1).map(|row| row[column].as_str()).collect();
    names.sort();
    assert_eq!(names, ["Future Blanket", "Old Blanket", "Optic Rider", "Rifle Rider"]);
}

// --- 016 US4: Bad policy rows fail cleanly -------------------------------------------------------------

/// 016 US4-1, FR-008: each of the policy form's rules, broken by one row, is
/// that row's error naming its column, and no policy is made from it.
#[test]
fn us4_1_each_rule_broken_is_a_row_error_naming_its_column() {
    let long_name = "N".repeat(201);
    let long_notes = "x".repeat(4001);
    let cases: Vec<(Vec<(&str, &str)>, &str)> = vec![
        (vec![("name", "")], "name: Name is required."),
        (vec![("policy_number", "")], "policy_number: Policy number is required."),
        (vec![("insurance_company", "")], "insurance_company: Insurance company is required."),
        (
            vec![("effective_start_date", "2025-01-01"), ("effective_end_date", "2025-01-01")],
            "effective_end_date: End date must be after the start date.",
        ),
        (
            vec![("effective_start_date", "soon")],
            "effective_start_date: Dates must be in YYYY-MM-DD format.",
        ),
        (
            vec![("effective_end_date", "01/02/2030")],
            "effective_end_date: 01/02/2030 could be 1 February 2030 or January 2, 2030. \
             Write it as 2030-02-01 or 2030-01-02.",
        ),
        (
            vec![("unscheduled_coverage_limit", "-5")],
            "unscheduled_coverage_limit: \"-5\" is not a whole-dollar amount",
        ),
        (
            vec![("unscheduled_coverage_limit", "100.50")],
            "unscheduled_coverage_limit: whole dollars only, but \"100.50\" has cents",
        ),
        (
            vec![("unscheduled_coverage_limit", "lots")],
            "unscheduled_coverage_limit: \"lots\" is not a whole-dollar amount",
        ),
        (
            vec![("unscheduled_coverage_limit", "100000000")],
            "unscheduled_coverage_limit: Unscheduled coverage limit can't be more than \
             $99,999,999.",
        ),
        (vec![("name", long_name.as_str())], "name: "),
        (vec![("notes", long_notes.as_str())], "notes: "),
    ];
    for (cells, expected) in cases {
        let db = TestDb::new();
        let dir = TempDir::new().unwrap();
        let path = policy_csv(dir.path(), &[policy_cells("Rider", &cells)]);

        let result = import(&db, &ImportSessionStore::new(), &[&path]);

        let errors = errors_for(&result, "policies", 1);
        assert_eq!(errors.len(), 1, "{cells:?}: {:?}", result.row_errors);
        assert!(errors[0].starts_with(expected), "{cells:?}: {}", errors[0]);
        assert_eq!(count(&db.conn, "insurance_policies"), 0, "{cells:?}");
    }
}

/// 016 FR-008, 018 FR-001: a policy row's dates are read as the firearm
/// table's are, so a written date that can only be one day imports as it.
#[test]
fn us4_1_a_written_date_imports_as_the_day_it_names() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = policy_csv(
        dir.path(),
        &[policy_cells(
            "Rider",
            &[("effective_start_date", "March 1, 2025"), ("effective_end_date", "2026/03/01")],
        )],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    let dates: (String, String) = db
        .conn
        .query_row(
            "SELECT effective_start_date, effective_end_date FROM insurance_policies",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(dates, ("2025-03-01".into(), "2026-03-01".into()));
}

/// 016 US4-2: at most one blanket policy in force on any day, rows checked in
/// file order against the database as it stands.
#[test]
fn us4_2_of_two_overlapping_blanket_rows_the_first_lands() {
    let db = TestDb::new();
    new_policy(&db, &support::policy("Old", "2010-01-01", "2012-01-01", Some(1000)));
    let dir = TempDir::new().unwrap();
    let blanket = |name: &str, start: &str, end: &str| {
        policy_cells(
            name,
            &[
                ("unscheduled_coverage_limit", "1000"),
                ("limit_per_firearm_or_accessory", "1000"),
                ("mounted_accessories_share_limit", "FALSE"),
                ("covers_unattached_accessories", "FALSE"),
                ("effective_start_date", start),
                ("effective_end_date", end),
            ],
        )
    };
    let path = policy_csv(
        dir.path(),
        &[
            blanket("First", "2025-01-01", "2026-01-01"),
            blanket("Second", "2025-06-01", "2026-06-01"),
            blanket("Third", "2011-06-01", "2013-01-01"),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_policy_count, 1);
    assert!(policy_id(&db.conn, "First").is_some());
    assert_eq!(
        errors_for(&result, "policies", 2),
        ["effective_start_date: These dates overlap the unscheduled coverage of First \
          (2025-01-01 to 2026-01-01) at every location. Only one policy with unscheduled \
          coverage can be in force at a storage location on any day, though one may start on \
          the day another ends."]
    );
    assert!(errors_for(&result, "policies", 3)[0].contains("the unscheduled coverage of Old"));
}

/// 016 US4-3, contracts/spreadsheet-format.md "Record ID": a policy row's
/// record ID is checked as a firearm's or accessory's, across all three
/// tables.
#[test]
fn us4_3_record_ids_are_checked_across_the_three_tables() {
    let db = TestDb::new();
    let firearm =
        firearm_ops::create_firearm(&db.conn, &support::firearm("Sig", "P226", "S1"), false, None)
            .unwrap();
    let firearm_uid: String = db
        .conn
        .query_row("SELECT uid FROM firearms WHERE id = ?1", [firearm.id], |r| r.get(0))
        .unwrap();
    let accessory = new_accessory(&db, &accessory_with(OPTIC, json!({})));
    let accessory_uid: String = db
        .conn
        .query_row("SELECT uid FROM accessories WHERE id = ?1", [accessory.id()], |r| r.get(0))
        .unwrap();
    let held = new_policy(&db, &support::policy("Held", "2020-01-01", "2099-01-01", None));
    let policy_uid = policy_uid(&db.conn, held);
    let shared = record_id::generate();
    let dir = TempDir::new().unwrap();
    let policies = policy_csv(
        dir.path(),
        &[
            policy_cells("Bad", &[("record_id", "not-an-id")]),
            policy_cells("Shared", &[("record_id", shared.as_str())]),
            policy_cells("Again", &[("record_id", shared.as_str())]),
            policy_cells("Firearm's", &[("record_id", firearm_uid.as_str())]),
            policy_cells("Accessory's", &[("record_id", accessory_uid.as_str())]),
        ],
    );
    let firearms = firearm_csv(
        dir.path(),
        &[
            firearm_cells("Glock", "19", "G1", &[("record_id", shared.as_str())]),
            firearm_cells("Glock", "17", "G2", &[("record_id", policy_uid.as_str())]),
        ],
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[("record_id", policy_uid.as_str())])]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories, &policies]);

    assert_eq!(errors_for(&result, "policies", 1), ["record_id: \"not-an-id\" is not a record ID"]);
    assert_eq!(
        errors_for(&result, "policies", 3),
        [format!("record_id: {shared} is also used by Policies, row 2")]
    );
    assert_eq!(
        errors_for(&result, "policies", 4),
        [format!("record_id: {firearm_uid} belongs to a firearm")]
    );
    assert_eq!(
        errors_for(&result, "policies", 5),
        [format!("record_id: {accessory_uid} belongs to an accessory")]
    );
    assert_eq!(
        errors_for(&result, "firearms", 1),
        [format!("record_id: {shared} is also used by Policies, row 2")]
    );
    assert_eq!(
        errors_for(&result, "firearms", 2),
        [format!("record_id: {policy_uid} belongs to an insurance policy")]
    );
    assert_eq!(
        errors_for(&result, "accessories", 1),
        [format!("record_id: {policy_uid} belongs to an insurance policy")]
    );
    assert_eq!(result.imported_count, 1, "only the Shared policy lands");
}

/// 016 US4-4, FR-012: a firearm or accessory row naming a failed policy row
/// fails too, naming it, even when an older policy in the database has that
/// name; it is never scheduled by a guess (009 FR-006).
#[test]
fn us4_4_a_row_naming_a_failed_policy_row_fails_too() {
    let db = TestDb::new();
    let older =
        new_policy(&db, &support::policy("Gun Show Rider", "2020-01-01", "2099-01-01", None));
    let dir = TempDir::new().unwrap();
    let policies = policy_csv(
        dir.path(),
        &[policy_cells("Gun Show Rider", &[("unscheduled_coverage_limit", "12.50")])],
    );
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", "gun show rider"), ("scheduled_coverage_amount", "500")],
        )],
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("insurance_policy_name", "Gun Show Rider"), ("scheduled_coverage_amount", "200")],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&policies, &firearms, &accessories]);

    assert_eq!(
        errors_for(&result, "firearms", 1),
        [
            "insurance_policy_name: gun show rider wasn't imported (Policies, row 1), so this firearm \
          wasn't either."
        ]
    );
    assert_eq!(
        errors_for(&result, "accessories", 1),
        ["insurance_policy_name: Gun Show Rider wasn't imported (Policies, row 1), so this \
          accessory wasn't either."]
    );
    assert_eq!(count(&db.conn, "firearms") + count(&db.conn, "accessories"), 0);
    assert_eq!(insurance::get_policy(&db.conn, older).unwrap().blanket_coverage_limit, None);
}

/// 016 research.md §5: a failed row followed by one of the same name that
/// lands is no failure for the rows naming it.
#[test]
fn a_failed_policy_row_followed_by_one_that_lands_schedules_the_rows_naming_it() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let policies = policy_csv(
        dir.path(),
        &[policy_cells("Rider", &[("policy_number", "")]), policy_cells("Rider", &[])],
    );
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", "Rider"), ("scheduled_coverage_amount", "500")],
        )],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&policies, &firearms]);

    assert_eq!(errors_for(&result, "policies", 1), ["policy_number: Policy number is required."]);
    assert!(errors_for(&result, "firearms", 1).is_empty(), "{:?}", result.row_errors);
    assert_eq!(policy_of(&db.conn, "firearms", "Glock"), policy_id(&db.conn, "Rider"));
}

/// 016 US4-5: a name in neither the import nor the database is an error, as
/// before (009 FR-006).
#[test]
fn us4_5_a_policy_in_neither_the_import_nor_the_database_is_unknown() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let policies = policy_csv(dir.path(), &[policy_cells("Rider", &[])]);
    let firearms = firearm_csv(
        dir.path(),
        &[firearm_cells(
            "Glock",
            "19",
            "G1",
            &[("insurance_policy_name", "Nowhere"), ("scheduled_coverage_amount", "500")],
        )],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&policies, &firearms]);

    assert_eq!(errors_for(&result, "firearms", 1), ["Unknown insurance policy: Nowhere"]);
}

/// 016 US4-6: a header with `policy_number` and another table's telling
/// column is no table, and stops the import before any row is saved.
#[test]
fn us4_6_a_header_with_policy_number_and_firearm_type_stops_the_import() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let policies = policy_csv(dir.path(), &[policy_cells("Rider", &[])]);
    let mixed = sheets::csv_in(
        dir.path(),
        "mixed.csv",
        &sheets::table_with(&["name", "policy_number", "firearm_type"], &[&["A", "1", "Rifle"]]),
    );

    let err = import_err(&db, &[&policies, &mixed]);

    assert_eq!(
        err.message,
        "mixed.csv has both firearm_type and policy_number; a table has only one of them."
    );
    assert_eq!(count(&db.conn, "insurance_policies"), 0);
}

/// 016 SC-003: failing policy rows leave every policy as it was.
#[test]
fn sc_003_failed_policy_rows_leave_every_policy_unchanged() {
    let db = TestDb::new();
    new_policy(&db, &support::policy("Home", "2020-01-01", "2099-01-01", Some(1000)));
    new_policy(&db, &support::policy("Rider", "2020-01-01", "2099-01-01", None));
    let before = policies_dump(&db.conn);
    let dir = TempDir::new().unwrap();
    let path = policy_csv(
        dir.path(),
        &[
            policy_cells("New", &[("insurance_company", "")]),
            policy_cells("Overlap", &[("unscheduled_coverage_limit", "5")]),
            policy_row(&[("name", "Bare")]),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.row_errors.len(), 3, "{:?}", result.row_errors);
    assert_eq!(policies_dump(&db.conn), before);
}

// --- The settings of unscheduled coverage (spec 026) ----------------------------

/// A policy row with unscheduled coverage of $10,000, and these cells for its
/// three settings.
fn unscheduled_cells(name: &str, per_record: &str, share: &str, covers: &str) -> Vec<String> {
    policy_cells(
        name,
        &[
            ("unscheduled_coverage_limit", "10000"),
            ("limit_per_firearm_or_accessory", per_record),
            ("mounted_accessories_share_limit", share),
            ("covers_unattached_accessories", covers),
        ],
    )
}

fn settings(conn: &Connection, name: &str) -> (Option<i64>, Option<bool>, Option<bool>) {
    conn.query_row(
        "SELECT limit_per_record, mounted_accessories_share_limit, covers_unattached_accessories
         FROM insurance_policies WHERE name = ?1",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .unwrap()
}

/// 026 US3-1, 026 SC-004: every combination survives an export and an import
/// into an empty database, in both formats.
#[test]
fn the_unscheduled_settings_round_trip_in_both_formats() {
    let source = TestDb::new();
    let expected = [
        ("Together", "2020-01-01", Some(2_500), Some(true), Some(false)),
        ("Separate", "2021-01-01", Some(0), Some(false), Some(true)),
    ];
    for (name, start, per_record, share, covers) in expected {
        let end = format!("{}-12-31", &start[..4]);
        let input = InsurancePolicyInput {
            limit_per_record: per_record,
            mounted_accessories_share_limit: share,
            covers_unattached_accessories: covers,
            ..support::policy(name, start, &end, Some(10_000))
        };
        new_policy(&source, &input);
    }
    new_policy(&source, &support::policy("Schedule only", "2020-01-01", "2099-01-01", None));

    for format in [SpreadsheetFormat::Xlsx, SpreadsheetFormat::Csv] {
        let dir = TempDir::new().unwrap();
        let exported = export(&source, dir.path(), format, "all", None);
        let target = TestDb::new();
        let files = files_of(&exported);
        let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();

        let result = import(&target, &ImportSessionStore::new(), &paths);

        assert!(result.row_errors.is_empty(), "{format:?}: {:?}", result.row_errors);
        for (name, _, per_record, share, covers) in expected {
            assert_eq!(settings(&target.conn, name), (per_record, share, covers), "{name}");
        }
        assert_eq!(settings(&target.conn, "Schedule only"), (None, None, None));
    }
}

/// 026 US3-2, 026 US3-4, 026 FR-016: a blank setting on a row with
/// unscheduled coverage, a value that is neither TRUE nor FALSE, a bad
/// amount, or a setting without the coverage, is a row error naming its
/// column.
#[test]
fn a_missing_or_bad_unscheduled_setting_is_a_row_error() {
    let cases = [
        (
            unscheduled_cells("A", "", "TRUE", "TRUE"),
            "limit_per_firearm_or_accessory: Enter the limit per firearm or accessory.",
        ),
        (
            unscheduled_cells("A", "500", "", "TRUE"),
            "mounted_accessories_share_limit: Enter TRUE or FALSE.",
        ),
        (
            unscheduled_cells("A", "500", "TRUE", ""),
            "covers_unattached_accessories: Enter TRUE or FALSE.",
        ),
        (
            unscheduled_cells("A", "500", "yes", "TRUE"),
            "mounted_accessories_share_limit: \"yes\" is neither TRUE nor FALSE",
        ),
        (
            unscheduled_cells("A", "2.50", "TRUE", "TRUE"),
            "limit_per_firearm_or_accessory: whole dollars only, but \"2.50\" has cents",
        ),
        (
            unscheduled_cells("A", "10001", "TRUE", "TRUE"),
            "limit_per_firearm_or_accessory: This can't be more than the unscheduled coverage \
             limit ($10,000).",
        ),
        (
            policy_cells("A", &[("covers_unattached_accessories", "FALSE")]),
            "covers_unattached_accessories: Leave this out of a policy with no unscheduled \
             coverage.",
        ),
    ];
    for (cells, expected) in cases {
        let db = TestDb::new();
        let dir = TempDir::new().unwrap();
        let path = policy_csv(dir.path(), &[cells]);

        let result = import(&db, &ImportSessionStore::new(), &[&path]);

        assert_eq!(errors_for(&result, "policies", 1), [expected], "{:?}", result.row_errors);
        assert_eq!(count(&db.conn, "insurance_policies"), 0, "{expected}");
    }
}

/// 026 US3-3: $0 and lower-case choices are read.
#[test]
fn a_zero_limit_per_record_and_lower_case_choices_are_read() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = policy_csv(dir.path(), &[unscheduled_cells("A", "0", "true", "false")]);

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(settings(&db.conn, "A"), (Some(0), Some(true), Some(false)));
}
