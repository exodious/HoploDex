//! 006 US5 through `ops`, against real
//! temporary SQLCipher databases and real files (no mocks): a collection of
//! firearms, accessories and mounts exported as two tables and imported
//! again (006 SC-002, SC-003, US5-3, US5-4), the mount warnings (006 FR-023, US5-5),
//! the row errors of the accessory table and of `record_id` (006 FR-022, FR-024,
//! US5-6), either table alone and a sheet from before the feature (006 US5-7,
//! US5-8), and the stops before any row is saved (006 FR-022).
//!
//! Written before the implementation (006 tasks.md T100), against
//! 006 contracts/spreadsheet-format.md and contracts/tauri-commands.md. The ops
//! this file assumes:
//!
//! - `import_export::ops::export_records(conn, scope, filter) -> ExportRecords`
//!   (`scope` is `"all"` or `"filtered"`) and
//!   `export_collection(conn, dest, base, format, &ExportRecords, progress)`;
//! - `import_export::ops::import_collection(conn, Vec<ReadTable>, store,
//!   progress)`, `ImportFile { file_path, format }`, through
//!   `sheets::import`;
//! - `ImportResult`, `RowError`, `ImportConflict`, `SnappedValue` and
//!   `DerivedCaliberReport` carrying `table` ("firearms" | "accessories"),
//!   `ImportConflict` carrying `existingRecord` and `kindName`, and
//!   `ImportResult::imported_accessory_count`;
//! - `resolve_import_conflicts` unchanged, except `withMounted` (issue #56).

use crate::sheets;
use crate::support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::import_export::{
    ConflictResolution, ImportResult, ImportSessionStore, ResolveResult,
};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::mounts::ops as mount_ops;
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{DispositionType, FirearmInput, FirearmStatus};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::mounts::{self, MountGraph};
use hoplodex_lib::services::record_id;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use rusqlite::Connection;
use rusqlite::types::Value as SqlValue;
use serde_json::{Value, json};
use sheets::{Table, accessory_cells, accessory_table, firearm_cells, firearm_table};
use support::TestDb;
use tempfile::TempDir;

const OPTIC: i64 = 1;
const LIGHT_OR_LASER: i64 = 2;
const MAGAZINE: i64 = 3;
const STOCK: i64 = 4;
const UPPER: i64 = 5;
const BARREL: i64 = 6;
const MUZZLE: i64 = 7;
const CONVERSION_KIT: i64 = 8;
const MOUNT_OR_RAIL: i64 = 9;
const SLING: i64 = 10;
const CASE: i64 = 11;
const OTHER: i64 = 12;

const RIFLE: i64 = 2;
const SHOTGUN: i64 = 3;
const SUPPRESSOR: i64 = 5;

// --- Building a collection ---------------------------------------------------------------------

fn accessory(kind: i64) -> AccessoryInput {
    accessory_with(kind, json!({}))
}

/// An accessory of `kind` with the fields named in `fields` (the contract's
/// camelCase names); make and model are "Make" and "Model" unless named.
fn accessory_with(kind: i64, fields: Value) -> AccessoryInput {
    let mut value =
        json!({ "accessoryKindId": kind, "make": "Make", "model": "Model", "status": "active" });
    for (name, field) in fields.as_object().unwrap() {
        value[name] = field.clone();
    }
    serde_json::from_value(value).unwrap()
}

fn new_firearm(db: &TestDb, input: &FirearmInput) -> RecordRef {
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, input, false, None).unwrap().id)
}

fn new_accessory(db: &TestDb, input: &AccessoryInput) -> RecordRef {
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, input, None).unwrap().id)
}

fn mounted(input: AccessoryInput, host: RecordRef) -> AccessoryInput {
    AccessoryInput { mounted_on: Some(host), ..input }
}

fn uid_of(conn: &Connection, record: RecordRef) -> String {
    conn.query_row(
        &format!("SELECT uid FROM {} WHERE id = ?1", record.table()),
        [record.id()],
        |row| row.get(0),
    )
    .unwrap()
}

fn count(conn: &Connection, table: &str) -> i64 {
    conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

/// The policies the sample collection uses, by name.
fn add_policies(db: &TestDb) -> i64 {
    let home = insurance::create_policy(
        &db.conn,
        &support::policy("Home", "2020-01-01", "2099-01-01", None),
    )
    .unwrap();
    insurance::create_policy(
        &db.conn,
        &support::policy("Umbrella", "2020-01-01", "2099-01-01", Some(100_000)),
    )
    .unwrap();
    home.id
}

/// 006 SC-002's collection: an accessory of every kind, scheduled and not,
/// active and disposed (one with no price), and mounts of firearms and
/// accessories on both kinds of host. Returns the number of firearms and
/// accessories.
fn sample_collection(db: &TestDb) -> (usize, usize) {
    let home = add_policies(db);

    let rifle = new_firearm(
        db,
        &FirearmInput {
            firearm_type_id: RIFLE,
            caliber: ".308 Winchester".into(),
            cartridge: Some(".308 Winchester".into()),
            estimated_value: Some(2000),
            value_updated_on: None,
            verified_on: None,
            acquisition_type: None,
            acquisition_source: Some("Gun show".into()),
            acquisition_date: Some("2022-03-04".into()),
            acquisition_price: Some(1800),
            insurance_policy_id: Some(home),
            scheduled_coverage_amount: Some(1900),
            notes: Some("Match rifle".into()),
            accessories: Some("Bipod, sling".into()),
            ..support::firearm("Ruger", "Precision", "R1")
        },
    );
    let handgun = new_firearm(
        db,
        &FirearmInput {
            serial_number: None,
            no_serial_attested: true,
            estimated_value: Some(600),
            value_updated_on: None,
            verified_on: None,
            ..support::firearm("Glock", "19", "")
        },
    );
    // A firearm mounted on a firearm.
    let launcher = new_firearm(
        db,
        &FirearmInput {
            firearm_type_id: SHOTGUN,
            caliber: "12 gauge".into(),
            mounted_on: Some(rifle),
            ..support::firearm("Mossberg", "590", "M1")
        },
    );
    new_firearm(
        db,
        &FirearmInput {
            status: FirearmStatus::Disposed,
            disposition_type: Some(DispositionType::Sold),
            disposition_recipient: Some("Jane Doe".into()),
            disposition_date: Some("2025-06-15".into()),
            disposition_price: Some(900),
            ..support::firearm("Sig", "P226", "S1")
        },
    );
    let upper = new_accessory(
        db,
        &accessory_with(
            UPPER,
            json!({ "make": "Daniel Defense", "model": "DDM4 Upper", "caliber": ".223 Remington",
                    "cartridge": ".223 Remington", "estimatedValue": 700 }),
        ),
    );
    // A firearm mounted on an accessory.
    new_firearm(
        db,
        &FirearmInput {
            firearm_type_id: SUPPRESSOR,
            registration_class_id: Some(1),
            mounted_on: Some(upper),
            ..support::firearm("SilencerCo", "Sparrow", "Q1")
        },
    );

    let optic = new_accessory(
        db,
        &mounted(
            accessory_with(
                OPTIC,
                json!({ "make": "Leupold", "model": "VX-5HD", "serialNumber": "OP-1",
                        "estimatedValue": 1100, "acquisitionSource": "Online",
                        "acquisitionDate": "2023-05-01", "acquisitionPrice": 1000,
                        "insurancePolicyId": home, "scheduledCoverageAmount": 900 }),
            ),
            rifle,
        ),
    );
    let light = new_accessory(
        db,
        &mounted(
            accessory_with(
                LIGHT_OR_LASER,
                json!({ "make": "SureFire", "model": "X300", "serialNumber": "L-1",
                        "estimatedValue": 250 }),
            ),
            launcher,
        ),
    );
    // An accessory mounted on an accessory.
    new_accessory(
        db,
        &mounted(
            accessory_with(LIGHT_OR_LASER, json!({ "make": "Crimson Trace", "model": "Laser" })),
            light,
        ),
    );
    new_accessory(
        db,
        &mounted(
            accessory_with(
                MAGAZINE,
                json!({ "make": "Magpul", "model": "PMAG", "caliber": "9mm",
                        "cartridge": "9x19mm Parabellum", "notes": "Holds 15" }),
            ),
            handgun,
        ),
    );
    new_accessory(db, &accessory_with(STOCK, json!({ "make": "Magpul", "model": "CTR" })));
    new_accessory(db, &accessory_with(BARREL, json!({ "make": "Criterion", "model": "Hybrid" })));
    new_accessory(
        db,
        &accessory_with(MUZZLE, json!({ "make": "Griffin Armament", "model": "Brake" })),
    );
    new_accessory(db, &accessory_with(CONVERSION_KIT, json!({ "make": "Advantage Arms" })));
    new_accessory(db, &mounted(accessory_with(MOUNT_OR_RAIL, json!({ "make": "ADM" })), optic));
    new_accessory(db, &accessory_with(SLING, json!({ "make": "Blue Force Gear" })));
    new_accessory(db, &accessory_with(CASE, json!({ "make": "Pelican", "model": "1750" })));
    new_accessory(db, &accessory(OTHER));
    // Disposed, with a price and without one.
    new_accessory(
        db,
        &accessory_with(
            OPTIC,
            json!({ "make": "Old", "model": "Scope", "status": "disposed",
                    "dispositionType": "sold", "dispositionRecipient": "Jane Doe",
                    "dispositionDate": "2025-06-15", "dispositionPrice": 300 }),
        ),
    );
    new_accessory(
        db,
        &accessory_with(
            SLING,
            json!({ "make": "Old", "model": "Sling", "status": "disposed",
                    "dispositionType": "gifted", "dispositionRecipient": "Sam",
                    "dispositionDate": "2025-07-01" }),
        ),
    );
    // A kind no longer offered still exports and imports.
    db.conn.execute("UPDATE accessory_kinds SET offered = 0 WHERE id = ?1", [OTHER]).unwrap();

    (count(&db.conn, "firearms") as usize, count(&db.conn, "accessories") as usize)
}

/// Every record of both tables, keyed by table and identifier, with every
/// column but the database's own keys and timestamps: the policy by name
/// and the mount by the host's identifier. Two databases with the same
/// dump hold the same records, fields, identifiers and mounts.
fn dump(conn: &Connection) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all = BTreeMap::new();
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
        let mut stmt = conn.prepare(&sql).unwrap();
        let names: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let mut rows = stmt.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let mut record = BTreeMap::new();
            for (index, name) in names.iter().enumerate() {
                if ["id", "created_at", "updated_at", "thumbnail_photo_id", "insurance_policy_id"]
                    .contains(&name.as_str())
                {
                    continue;
                }
                let text = match row.get::<_, SqlValue>(index).unwrap() {
                    SqlValue::Null => "(none)".to_owned(),
                    SqlValue::Integer(i) => i.to_string(),
                    SqlValue::Real(r) => r.to_string(),
                    SqlValue::Text(t) => t,
                    SqlValue::Blob(_) => "(blob)".to_owned(),
                };
                record.insert(name.clone(), text);
            }
            all.insert(format!("{table}:{}", record["uid"]), record);
        }
    }
    all
}

fn export_all(
    db: &TestDb,
    dest: &Path,
    base: &str,
    format: SpreadsheetFormat,
) -> (PathBuf, Option<PathBuf>) {
    let records = import_export_ops::export_records(&db.conn, "all", None).unwrap();
    let result = import_export_ops::export_collection(
        &db.conn,
        dest,
        base,
        format,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();
    (result.spreadsheet_path, result.accessory_spreadsheet_path)
}

fn import(db: &TestDb, store: &ImportSessionStore, paths: &[&Path]) -> ImportResult {
    sheets::import(&db.conn, store, paths).unwrap()
}

fn import_err(db: &TestDb, paths: &[&Path]) -> CommandError {
    sheets::import(&db.conn, &ImportSessionStore::new(), paths).unwrap_err()
}

fn resolve(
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

fn mount_of(conn: &Connection, record: RecordRef) -> Option<String> {
    let item_column = match record {
        RecordRef::Firearm(_) => "item_firearm_id",
        RecordRef::Accessory(_) => "item_accessory_id",
    };
    conn.query_row(
        &format!(
            "SELECT COALESCE(
                (SELECT uid FROM firearms f WHERE f.id = m.host_firearm_id),
                (SELECT uid FROM accessories a WHERE a.id = m.host_accessory_id))
             FROM mounts m WHERE m.{item_column} = ?1"
        ),
        [record.id()],
        |row| row.get(0),
    )
    .ok()
}

/// The record with this identifier in either table.
fn find(conn: &Connection, uid: &str) -> RecordRef {
    if let Ok(id) = conn.query_row("SELECT id FROM firearms WHERE uid = ?1", [uid], |r| r.get(0)) {
        return RecordRef::Firearm(id);
    }
    RecordRef::Accessory(
        conn.query_row("SELECT id FROM accessories WHERE uid = ?1", [uid], |r| r.get(0))
            .unwrap_or_else(|_| panic!("no record {uid}")),
    )
}

fn fresh_uid() -> String {
    record_id::generate()
}

// --- 006 SC-002: the round trip into an empty database (006 US5-3) --------------------------------

/// Imports `paths` into an empty database that has the sample collection's
/// policies by name, and checks that it holds exactly what `source` holds.
fn assert_round_trips(source: &TestDb, paths: &[&Path], expected: (usize, usize)) {
    round_trip(source, paths, expected, 0);
}

/// [`assert_round_trips`] for a workbook export, which carries its policies
/// in its "Policies" sheet: the empty database needs none of them
/// (016 SC-001, amending 006 SC-002).
fn assert_workbook_round_trips(source: &TestDb, paths: &[&Path], expected: (usize, usize)) {
    round_trip(source, paths, expected, count(&source.conn, "insurance_policies") as usize);
}

fn round_trip(source: &TestDb, paths: &[&Path], expected: (usize, usize), policies: usize) {
    let fresh = TestDb::new();
    if policies == 0 {
        add_policies(&fresh);
    }

    let result = import(&fresh, &ImportSessionStore::new(), paths);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert!(result.conflicts.is_empty());
    assert!(result.snapped_values.is_empty(), "{:?}", result.snapped_values);
    assert!(result.derived_calibers.is_empty());
    assert_eq!(result.imported_count, expected.0 + expected.1 + policies);
    assert_eq!(result.imported_accessory_count, expected.1);
    assert_eq!(result.imported_policy_count, policies);
    assert_eq!(dump(&fresh.conn), dump(&source.conn));
}

#[test]
fn a_workbook_with_both_sheets_reproduces_every_record_field_identifier_and_mount() {
    let db = TestDb::new();
    let expected = sample_collection(&db);
    let dest = TempDir::new().unwrap();

    let (workbook, second) = export_all(&db, dest.path(), "book", SpreadsheetFormat::Xlsx);

    assert_eq!(second, None);
    assert_workbook_round_trips(&db, &[&workbook], expected);
}

#[test]
fn two_single_sheet_workbooks_reproduce_the_collection_in_either_order() {
    let db = TestDb::new();
    let expected = sample_collection(&db);
    let dest = TempDir::new().unwrap();
    let (workbook, _) = export_all(&db, dest.path(), "book", SpreadsheetFormat::Xlsx);
    let sheets = sheets::read_workbook(&workbook);
    let firearms = dest.path().join("firearms.xlsx");
    let accessories = dest.path().join("accessories.xlsx");
    sheets::write_workbook(&firearms, &[("Firearms", &sheets[0].1)]);
    sheets::write_workbook(&accessories, &[("Accessories", &sheets[1].1)]);

    assert_round_trips(&db, &[&firearms, &accessories], expected);
    assert_round_trips(&db, &[&accessories, &firearms], expected);
}

#[test]
fn two_csv_files_reproduce_the_collection_in_either_order() {
    let db = TestDb::new();
    let expected = sample_collection(&db);
    let dest = TempDir::new().unwrap();

    let (firearms, accessories) = export_all(&db, dest.path(), "files", SpreadsheetFormat::Csv);
    let accessories = accessories.expect("the accessory file");

    assert_round_trips(&db, &[&firearms, &accessories], expected);
    assert_round_trips(&db, &[&accessories, &firearms], expected);
}

/// Notes that a spreadsheet program would read as formulas (or that merely
/// look like one), for a firearm and for an accessory (006 T127, Constitution V).
const FORMULA_NOTES: [&str; 7] = [
    "=HYPERLINK(\"http://example.invalid\",\"x\")",
    "+1+1",
    "-2+3",
    "@SUM(A1)",
    "'quoted note",
    "plain = note",
    "-",
];

fn formula_collection(db: &TestDb) -> (usize, usize) {
    for (index, note) in FORMULA_NOTES.iter().enumerate() {
        new_firearm(
            db,
            &FirearmInput {
                notes: Some((*note).into()),
                accessories: Some((*note).into()),
                ..support::firearm("Ruger", "Formula", &format!("F{index}"))
            },
        );
        new_accessory(
            db,
            &accessory_with(
                OPTIC,
                json!({ "make": "Leupold", "model": format!("M{index}"), "notes": note }),
            ),
        );
    }
    (FORMULA_NOTES.len(), FORMULA_NOTES.len())
}

fn note_of(conn: &Connection, table: &str, suffix: &str) -> String {
    let column = if table == "firearms" { "serial_number" } else { "model" };
    conn.query_row(&format!("SELECT notes FROM {table} WHERE {column} = ?1"), [suffix], |r| {
        r.get(0)
    })
    .unwrap()
}

#[test]
fn csv_export_protects_formula_text_and_import_returns_the_exact_text() {
    let db = TestDb::new();
    let expected = formula_collection(&db);
    let dest = TempDir::new().unwrap();

    let (firearms, accessories) = export_all(&db, dest.path(), "files", SpreadsheetFormat::Csv);
    let accessories = accessories.expect("the accessory file");

    // The files hold a leading apostrophe before each trigger character.
    let firearm_table = sheets::read_csv(&firearms);
    let accessory_table = sheets::read_csv(&accessories);
    let written = |table: &Table, serial: &str, key: &str| -> String {
        let row =
            (0..table.len() - 1).find(|&r| sheets::cell(table, r, key) == serial).expect("the row");
        sheets::cell(table, row, "notes").to_owned()
    };
    assert_eq!(written(&firearm_table, "F0", "serial_number"), format!("'{}", FORMULA_NOTES[0]));
    assert_eq!(written(&firearm_table, "F1", "serial_number"), "'+1+1");
    assert_eq!(written(&firearm_table, "F2", "serial_number"), "'-2+3");
    assert_eq!(written(&firearm_table, "F3", "serial_number"), "'@SUM(A1)");
    assert_eq!(written(&firearm_table, "F4", "serial_number"), "'quoted note");
    assert_eq!(written(&firearm_table, "F5", "serial_number"), "plain = note");
    assert_eq!(written(&accessory_table, "M3", "model"), "'@SUM(A1)");

    // Exporting then importing returns every record exactly.
    assert_round_trips(&db, &[&firearms, &accessories], expected);
    let fresh = TestDb::new();
    add_policies(&fresh);
    import(&fresh, &ImportSessionStore::new(), &[&firearms, &accessories]);
    for (index, note) in FORMULA_NOTES.iter().enumerate() {
        assert_eq!(note_of(&fresh.conn, "firearms", &format!("F{index}")), *note);
        assert_eq!(note_of(&fresh.conn, "accessories", &format!("M{index}")), *note);
    }
}

/// Values that put a formula trigger where a program that splits fields on `;`
/// would start a cell (after a `;` or a line break, behind a quote or not), a
/// bulleted note, and values that already hold the guard's own `'` (006 T127,
/// Constitution V).
fn separator_notes() -> Vec<String> {
    let mut notes: Vec<String> = ["=", "+", "-", "@", "\t", "\r"]
        .iter()
        .flat_map(|trigger| {
            ["x;", "x\n", "x\r", "x\r\n", "x;\"", "x\n\"", "x;'\"", "x;\"'"]
                .map(|before| format!("{before}{trigger}1+1;"))
        })
        .collect();
    notes.extend(
        [
            "=a;=b;;=c",
            ";=lead",
            "\"=quoted",
            "x;'=1;",
            "x;''=1;",
            "x\n'=1",
            "'=1",
            "''-2",
            "- cleaned\n- oiled\n- stored",
            "- cleaned\r\n- oiled",
        ]
        .map(str::to_owned),
    );
    notes
}

#[test]
fn csv_export_quotes_every_field_and_guards_formula_text_a_semicolon_reader_would_find() {
    let db = TestDb::new();
    let notes = separator_notes();
    for (index, note) in notes.iter().enumerate() {
        new_firearm(
            &db,
            &FirearmInput {
                notes: Some(note.clone()),
                accessories: Some(note.clone()),
                ..support::firearm("Ruger", "Formula", &format!("F{index}"))
            },
        );
        new_accessory(
            &db,
            &accessory_with(
                OPTIC,
                json!({ "make": "Leupold", "model": format!("M{index}"), "notes": note }),
            ),
        );
    }
    let dest = TempDir::new().unwrap();

    let (firearms, accessories) = export_all(&db, dest.path(), "split", SpreadsheetFormat::Csv);
    let accessories = accessories.expect("the accessory file");

    for path in [&firearms, &accessories] {
        // Read as a program that splits fields on `;` would.
        let mut split = csv::ReaderBuilder::new()
            .delimiter(b';')
            .has_headers(false)
            .flexible(true)
            .from_path(path)
            .unwrap();
        for record in split.records() {
            for field in record.unwrap().iter() {
                assert!(
                    !field.starts_with(['=', '+', '-', '@', '\t', '\r']),
                    "a cell a `;` reader would read as a formula: {field:?}"
                );
            }
        }
        // Every field is quoted: writing the file's own cells that way gives its bytes.
        let mut quoted =
            csv::WriterBuilder::new().quote_style(csv::QuoteStyle::Always).from_writer(Vec::new());
        for row in sheets::read_csv(path) {
            quoted.write_record(row).unwrap();
        }
        assert_eq!(std::fs::read(path).unwrap(), quoted.into_inner().unwrap());
    }

    let fresh = TestDb::new();
    add_policies(&fresh);
    import(&fresh, &ImportSessionStore::new(), &[&firearms, &accessories]);
    for (index, note) in notes.iter().enumerate() {
        assert_eq!(note_of(&fresh.conn, "firearms", &format!("F{index}")), *note);
        assert_eq!(note_of(&fresh.conn, "accessories", &format!("M{index}")), *note);
    }
}

#[test]
fn xlsx_export_keeps_formula_text_as_it_is() {
    let db = TestDb::new();
    let expected = formula_collection(&db);
    let dest = TempDir::new().unwrap();

    let (workbook, _) = export_all(&db, dest.path(), "book", SpreadsheetFormat::Xlsx);

    let sheets = sheets::read_workbook(&workbook);
    for (_, table) in &sheets {
        let notes = sheets::column(table, "notes");
        let cells: Vec<&str> = table.iter().skip(1).map(|row| row[notes].as_str()).collect();
        for note in FORMULA_NOTES {
            assert!(cells.contains(&note), "{note:?} is stored unchanged in {cells:?}");
        }
    }
    assert_round_trips(&db, &[&workbook], expected);
}

#[test]
fn a_workbook_and_a_csv_file_may_be_picked_together() {
    let db = TestDb::new();
    let expected = sample_collection(&db);
    let dest = TempDir::new().unwrap();
    let (workbook, _) = export_all(&db, dest.path(), "book", SpreadsheetFormat::Xlsx);
    let sheets = sheets::read_workbook(&workbook);
    let firearms = dest.path().join("firearms.xlsx");
    sheets::write_workbook(&firearms, &[("Firearms", &sheets[0].1)]);
    let accessories = sheets::csv_in(dest.path(), "accessories.csv", &sheets[1].1);

    assert_round_trips(&db, &[&firearms, &accessories], expected);
}

#[test]
fn a_disposed_row_may_have_a_blank_disposition_price_in_either_table() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let disposed = [
        ("status", "disposed"),
        ("disposition_type", "gifted"),
        ("disposition_recipient", "Sam"),
        ("disposition_date", "2025-07-01"),
    ];
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Sig", "P226", "S1", &disposed)]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Sling", &disposed)]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 2);
    let priced: i64 = db
        .conn
        .query_row(
            "SELECT (SELECT count(*) FROM firearms WHERE disposition_price IS NOT NULL)
                  + (SELECT count(*) FROM accessories WHERE disposition_price IS NOT NULL)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(priced, 0);
}

// --- 006 SC-003: importing the collection into itself (006 US5-4) -----------------------------------

#[test]
fn re_importing_an_export_with_skip_for_every_conflict_creates_and_changes_nothing() {
    let db = TestDb::new();
    let (firearms, accessories) = sample_collection(&db);
    let dest = TempDir::new().unwrap();
    let (first, second) = export_all(&db, dest.path(), "again", SpreadsheetFormat::Csv);
    let before = dump(&db.conn);
    let store = ImportSessionStore::new();

    let result = import(&db, &store, &[&first, second.as_deref().unwrap()]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 0);
    // Every record is its own match, by identifier: the firearm with no
    // serial number, the disposed ones and every accessory too.
    assert_eq!(result.conflicts.len(), firearms + accessories);
    let tables: Vec<_> = conflicts_json(&result).iter().map(|c| c["table"].clone()).collect();
    assert_eq!(tables.iter().filter(|t| *t == "firearms").count(), firearms);
    assert_eq!(tables.iter().filter(|t| *t == "accessories").count(), accessories);

    let resolved = resolve(&db, &store, &result, "skip");

    assert_eq!(resolved.resolved_count, firearms + accessories);
    assert!(resolved.unresolved.is_empty());
    assert_eq!(count(&db.conn, "firearms"), firearms as i64);
    assert_eq!(count(&db.conn, "accessories"), accessories as i64);
    assert_eq!(dump(&db.conn), before);
}

#[test]
fn a_duplicate_is_a_new_record_with_a_new_identifier() {
    let db = TestDb::new();
    add_policies(&db);
    // A firearm with no serial number may be added again; so may any accessory.
    let handgun = new_firearm(
        &db,
        &FirearmInput {
            serial_number: None,
            no_serial_attested: true,
            ..support::firearm("Glock", "19", "")
        },
    );
    let optic = new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Leupold" })));
    let dest = TempDir::new().unwrap();
    let (first, second) = export_all(&db, dest.path(), "dup", SpreadsheetFormat::Csv);
    let old = [uid_of(&db.conn, handgun), uid_of(&db.conn, optic)];
    let store = ImportSessionStore::new();

    let result = import(&db, &store, &[&first, second.as_deref().unwrap()]);
    assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);
    assert!(conflicts_json(&result).iter().all(|c| c["duplicateAllowed"] == true));
    let resolved = resolve(&db, &store, &result, "duplicate");

    assert_eq!(resolved.resolved_count, 2, "{:?}", resolved.unresolved);
    assert_eq!(count(&db.conn, "firearms"), 2);
    assert_eq!(count(&db.conn, "accessories"), 2);
    let uids: Vec<String> = db
        .conn
        .prepare("SELECT uid FROM firearms UNION ALL SELECT uid FROM accessories")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(uids.len(), 4);
    assert_eq!(uids.iter().collect::<std::collections::HashSet<_>>().len(), 4);
    for uid in &old {
        assert!(uids.contains(uid), "the original keeps its identifier");
    }
}

#[test]
fn overwrite_keeps_the_identifier_takes_the_rows_mount_and_a_blank_one_unmounts() {
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { firearm_type_id: RIFLE, ..support::firearm("Ruger", "Precision", "R1") },
    );
    let other = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let optic =
        new_accessory(&db, &mounted(accessory_with(OPTIC, json!({ "make": "Leupold" })), rifle));
    let light = new_accessory(&db, &accessory_with(LIGHT_OR_LASER, json!({ "make": "SureFire" })));
    let (rifle_uid, optic_uid, light_uid) =
        (uid_of(&db.conn, rifle), uid_of(&db.conn, optic), uid_of(&db.conn, light));
    let dest = TempDir::new().unwrap();
    let (first, second) = export_all(&db, dest.path(), "overwrite", SpreadsheetFormat::Csv);

    // The collection moves on: the Optic leaves the Rifle, the Light goes on it.
    for (item, host) in [(optic, None), (light, Some(rifle))] {
        mount_ops::mount_record(
            &db.conn,
            &serde_json::from_value(json!({ "item": item, "host": host })).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(mount_of(&db.conn, optic), None);
    assert_eq!(mount_of(&db.conn, light), Some(rifle_uid.clone()));

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&first, second.as_deref().unwrap()]);
    assert_eq!(result.conflicts.len(), 4, "{:?}", result.row_errors);
    let resolved = resolve(&db, &store, &result, "overwrite");

    assert_eq!(resolved.resolved_count, 4, "{:?}", resolved.unresolved);
    assert_eq!(count(&db.conn, "firearms"), 2);
    assert_eq!(count(&db.conn, "accessories"), 2);
    assert_eq!(uid_of(&db.conn, optic), optic_uid);
    assert_eq!(uid_of(&db.conn, light), light_uid);
    assert_eq!(mount_of(&db.conn, optic), Some(rifle_uid), "the row's mount is applied");
    assert_eq!(mount_of(&db.conn, light), None, "a blank cell unmounts");
    let _ = other;
}

#[test]
fn a_single_conflict_is_resolved_on_its_own_and_the_rest_are_left() {
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { firearm_type_id: RIFLE, ..support::firearm("Ruger", "Precision", "R1") },
    );
    let optic =
        new_accessory(&db, &mounted(accessory_with(OPTIC, json!({ "make": "Leupold" })), rifle));
    let dest = TempDir::new().unwrap();
    let (first, second) = export_all(&db, dest.path(), "one", SpreadsheetFormat::Csv);
    mount_ops::mount_record(
        &db.conn,
        &serde_json::from_value(json!({ "item": optic, "host": null })).unwrap(),
    )
    .unwrap();
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&first, second.as_deref().unwrap()]);
    let accessory_conflict = conflicts_json(&result)
        .into_iter()
        .find(|c| c["table"] == "accessories")
        .expect("the Optic conflicts");
    assert_eq!(accessory_conflict["kindName"], "Optic");
    assert_eq!(
        accessory_conflict["existingRecord"],
        json!({ "kind": "accessory", "id": optic.id() })
    );

    resolve_one(
        &db,
        &store,
        &result,
        accessory_conflict["conflictId"].as_str().unwrap(),
        "overwrite",
    );

    assert_eq!(mount_of(&db.conn, optic), Some(uid_of(&db.conn, rifle)));
}

// --- Replacing a record with a disposed row (006 FR-014, issue #56) --------------------------------------

/// A Rifle carrying an Optic (which carries a Light) and a Sling, and a
/// firearm table whose one row, matching the Rifle, marks it sold.
struct DisposedRowFixture {
    rifle: RecordRef,
    optic: RecordRef,
    light: RecordRef,
    sling: RecordRef,
    _dir: TempDir,
    path: PathBuf,
}

fn disposed_row_fixture(db: &TestDb, optic_acquired: Option<&str>) -> DisposedRowFixture {
    let rifle = new_firearm(db, &support::firearm("Ruger", "Precision", "R1"));
    let mut optic_fields = json!({ "make": "Leupold", "model": "VX-5HD" });
    if let Some(date) = optic_acquired {
        optic_fields["acquisitionDate"] = json!(date);
    }
    let optic = new_accessory(db, &mounted(accessory_with(OPTIC, optic_fields), rifle));
    let light = new_accessory(
        db,
        &mounted(accessory_with(LIGHT_OR_LASER, json!({ "make": "SureFire" })), optic),
    );
    let sling = new_accessory(db, &mounted(accessory(SLING), rifle));
    let dir = TempDir::new().unwrap();
    let rifle_uid = uid_of(&db.conn, rifle);
    let path = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells(
            "Ruger",
            "Precision",
            "R1",
            &[
                ("record_id", &rifle_uid),
                ("status", "disposed"),
                ("disposition_type", "sold"),
                ("disposition_recipient", "Jane Doe"),
                ("disposition_date", "2025-06-15"),
                ("disposition_price", "1200"),
            ],
        )]),
    );
    DisposedRowFixture { rifle, optic, light, sling, _dir: dir, path }
}

fn replace_with(
    db: &TestDb,
    store: &ImportSessionStore,
    result: &ImportResult,
    with_mounted: Vec<RecordRef>,
) -> ResolveResult {
    let resolutions = [ConflictResolution {
        conflict_id: result.conflicts[0].conflict_id.clone(),
        action: "overwrite".into(),
        with_mounted,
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

/// `(status, disposition type, recipient, date, price)` of a record.
fn disposition_of(
    conn: &Connection,
    record: RecordRef,
) -> (String, Option<String>, Option<String>, Option<String>, Option<i64>) {
    conn.query_row(
        &format!(
            "SELECT status, disposition_type, disposition_recipient, disposition_date,
                    disposition_price FROM {} WHERE id = ?1",
            record.table()
        ),
        [record.id()],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )
    .unwrap()
}

#[test]
fn a_disposed_row_matching_an_active_host_lists_everything_mounted_on_it() {
    let db = TestDb::new();
    let fixture = disposed_row_fixture(&db, None);

    let result = import(&db, &ImportSessionStore::new(), &[&fixture.path]);

    assert_eq!(result.conflicts.len(), 1, "{:?}", result.row_errors);
    let conflict = &conflicts_json(&result)[0];
    let listed: Vec<(Value, Value, Value)> = conflict["mounted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (entry["label"]["record"].clone(), entry["host"].clone(), entry["depth"].clone())
        })
        .collect();
    let json_of = |record: RecordRef| serde_json::to_value(record).unwrap();
    assert_eq!(
        listed,
        vec![
            (json_of(fixture.optic), json_of(fixture.rifle), json!(1)),
            (json_of(fixture.light), json_of(fixture.optic), json!(2)),
            (json_of(fixture.sling), json_of(fixture.rifle), json!(1)),
        ],
        "depth-first, as the dispose dialog lists it"
    );
}

#[test]
fn a_row_that_keeps_the_record_active_or_a_host_with_nothing_on_it_lists_nothing() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &support::firearm("Ruger", "Precision", "R1"));
    new_accessory(&db, &mounted(accessory(SLING), rifle));
    let bare = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[
            firearm_cells("Ruger", "Precision", "R1", &[("notes", "Still mine")]),
            firearm_cells(
                "Glock",
                "19",
                "G1",
                &[
                    ("status", "disposed"),
                    ("disposition_type", "sold"),
                    ("disposition_recipient", "Jane Doe"),
                    ("disposition_date", "2025-06-15"),
                ],
            ),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);
    assert!(result.conflicts.iter().all(|c| c.mounted.is_empty()));
    let _ = bare;
}

#[test]
fn replacing_disposes_of_the_records_chosen_with_it_and_unmounts_the_kept_ones() {
    let db = TestDb::new();
    let fixture = disposed_row_fixture(&db, None);
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&fixture.path]);

    let resolved = replace_with(&db, &store, &result, vec![fixture.optic]);

    assert_eq!(resolved.resolved_count, 1, "{:?}", resolved.unresolved);
    assert!(resolved.unresolved.is_empty());
    let sold = |price: Option<i64>| {
        (
            "disposed".to_owned(),
            Some("sold".to_owned()),
            Some("Jane Doe".to_owned()),
            Some("2025-06-15".to_owned()),
            price,
        )
    };
    assert_eq!(disposition_of(&db.conn, fixture.rifle), sold(Some(1200)), "the row's own values");
    assert_eq!(
        disposition_of(&db.conn, fixture.optic),
        sold(None),
        "the row's type, recipient and date, and no price"
    );
    assert_eq!(disposition_of(&db.conn, fixture.light).0, "active");
    assert_eq!(disposition_of(&db.conn, fixture.sling).0, "active");
    assert_eq!(count(&db.conn, "mounts"), 0, "every mount involving a disposed record ends");
}

#[test]
fn replacing_without_a_choice_keeps_every_mounted_record_and_unmounts_it() {
    let db = TestDb::new();
    let fixture = disposed_row_fixture(&db, None);
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&fixture.path]);

    let resolved = resolve(&db, &store, &result, "overwrite");

    assert_eq!(resolved.resolved_count, 1, "{:?}", resolved.unresolved);
    assert_eq!(disposition_of(&db.conn, fixture.rifle).0, "disposed");
    for kept in [fixture.optic, fixture.light, fixture.sling] {
        assert_eq!(disposition_of(&db.conn, kept).0, "active");
    }
    assert_eq!(mount_of(&db.conn, fixture.optic), None);
    assert_eq!(mount_of(&db.conn, fixture.sling), None);
    assert_eq!(
        mount_of(&db.conn, fixture.light),
        Some(uid_of(&db.conn, fixture.optic)),
        "a kept record on a kept record stays mounted"
    );
}

#[test]
fn a_record_chosen_with_it_that_fails_its_own_checks_leaves_the_conflict_open_and_changes_nothing()
{
    let db = TestDb::new();
    // Acquired after the row's disposition date.
    let fixture = disposed_row_fixture(&db, Some("2025-07-01"));
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&fixture.path]);

    let resolved = replace_with(&db, &store, &result, vec![fixture.optic]);

    assert_eq!(resolved.resolved_count, 0);
    assert_eq!(
        sheets::entries(&resolved.unresolved),
        vec![(
            "firearms".to_owned(),
            2,
            "Leupold VX-5HD · Optic: Disposition date can't be earlier than the acquisition date."
                .to_owned()
        )]
    );
    assert_eq!(disposition_of(&db.conn, fixture.rifle).0, "active");
    assert_eq!(disposition_of(&db.conn, fixture.optic).0, "active");
    assert_eq!(count(&db.conn, "mounts"), 3, "the mounts are untouched");

    // The conflict is still open, so keeping the Optic instead goes through.
    let resolved = replace_with(&db, &store, &result, vec![]);
    assert_eq!(resolved.resolved_count, 1, "{:?}", resolved.unresolved);
    assert_eq!(disposition_of(&db.conn, fixture.rifle).0, "disposed");
}

#[test]
fn a_record_chosen_that_is_no_longer_below_the_host_leaves_the_conflict_open() {
    let db = TestDb::new();
    let fixture = disposed_row_fixture(&db, None);
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&fixture.path]);
    mount_ops::mount_record(
        &db.conn,
        &serde_json::from_value(json!({ "item": fixture.sling, "host": null })).unwrap(),
    )
    .unwrap();

    let resolved = replace_with(&db, &store, &result, vec![fixture.sling]);

    assert_eq!(resolved.resolved_count, 0);
    assert_eq!(
        sheets::entries(&resolved.unresolved),
        vec![(
            "firearms".to_owned(),
            2,
            "What is mounted has changed. Close the dialog and try again.".to_owned()
        )]
    );
    assert_eq!(disposition_of(&db.conn, fixture.rifle).0, "active");
    assert_eq!(disposition_of(&db.conn, fixture.sling).0, "active");
}

// --- Mount warnings (006 FR-023, US5-5) -----------------------------------------------------------------

fn disposed_firearm(db: &TestDb) -> RecordRef {
    new_firearm(
        db,
        &FirearmInput {
            status: FirearmStatus::Disposed,
            disposition_type: Some(DispositionType::Sold),
            disposition_recipient: Some("Jane Doe".into()),
            disposition_date: Some("2025-06-15".into()),
            disposition_price: Some(900),
            ..support::firearm("Sig", "P226", "S1")
        },
    )
}

#[test]
fn a_mount_that_cannot_be_made_warns_with_the_row_and_the_reason_and_the_record_imports_unmounted()
{
    let db = TestDb::new();
    let active = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let disposed = disposed_firearm(&db);
    let (active_uid, disposed_uid) = (uid_of(&db.conn, active), uid_of(&db.conn, disposed));
    let unknown = fresh_uid();
    let ids: Vec<String> = (0..4).map(|_| fresh_uid()).collect();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("Optic", &[("record_id", &ids[0]), ("mounted_on", &unknown)]),
            accessory_cells("Optic", &[("record_id", &ids[1]), ("mounted_on", &disposed_uid)]),
            accessory_cells("Optic", &[("record_id", &ids[2]), ("mounted_on", "not-a-uid")]),
            accessory_cells("Optic", &[("record_id", &ids[3]), ("mounted_on", &active_uid)]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 4);
    assert_eq!(
        sheets::entries(&result.warnings),
        [
            (
                "accessories".to_owned(),
                2,
                format!(
                    "Mounted on {unknown}: no firearm or accessory has this record ID. Imported unmounted."
                )
            ),
            (
                "accessories".to_owned(),
                3,
                format!("Mounted on {disposed_uid}: that firearm is disposed. Imported unmounted.")
            ),
            (
                "accessories".to_owned(),
                4,
                "Mounted on not-a-uid: it isn't a record ID, and no row of this import has this label. \
                 Imported unmounted."
                    .to_owned()
            ),
        ]
    );
    for id in &ids[..3] {
        assert_eq!(mount_of(&db.conn, find(&db.conn, id)), None, "{id}");
    }
    assert_eq!(mount_of(&db.conn, find(&db.conn, &ids[3])), Some(active_uid), "the control");
}

#[test]
fn a_disposed_row_with_a_mount_imports_unmounted_with_a_warning() {
    let db = TestDb::new();
    let host = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let host_uid = uid_of(&db.conn, host);
    let id = fresh_uid();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[
                ("record_id", &id),
                ("mounted_on", &host_uid),
                ("status", "disposed"),
                ("disposition_type", "sold"),
                ("disposition_recipient", "Jane"),
                ("disposition_date", "2025-06-15"),
                ("disposition_price", "300"),
            ],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    let warnings = sheets::messages_for(&result.warnings, "accessories", 2);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].starts_with(&format!("Mounted on {host_uid}: ")), "{warnings:?}");
    assert!(warnings[0].ends_with("Imported unmounted."), "{warnings:?}");
    assert_eq!(mount_of(&db.conn, find(&db.conn, &id)), None);
}

/// Two rows mounted on each other: the later row in file order, the firearm
/// table first whichever file was picked first, is the one left unmounted.
#[test]
fn of_two_rows_mounted_on_each_other_the_later_in_file_order_is_left_unmounted() {
    let (firearm_id, accessory_id) = (fresh_uid(), fresh_uid());
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells(
            "Ruger",
            "Precision",
            "R1",
            &[("record_id", &firearm_id), ("mounted_on", &accessory_id)],
        )]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("record_id", &accessory_id), ("mounted_on", &firearm_id)],
        )]),
    );

    for order in [[&firearms, &accessories], [&accessories, &firearms]] {
        let db = TestDb::new();
        let result =
            import(&db, &ImportSessionStore::new(), &[order[0].as_path(), order[1].as_path()]);

        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert_eq!(result.imported_count, 2);
        let firearm = find(&db.conn, &firearm_id);
        let accessory = find(&db.conn, &accessory_id);
        assert_eq!(
            mount_of(&db.conn, firearm),
            Some(accessory_id.clone()),
            "the earlier row keeps it"
        );
        assert_eq!(mount_of(&db.conn, accessory), None, "the later row is unmounted");
        let warnings = sheets::entries(&result.warnings);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!((warnings[0].0.as_str(), warnings[0].1), ("accessories", 2));
        assert!(
            warnings[0].2.starts_with(&format!(
                "Mounted on {firearm_id}: it would be mounted on itself through "
            )),
            "{warnings:?}"
        );
        assert!(warnings[0].2.ends_with(". Imported unmounted."), "{warnings:?}");
    }
}

#[test]
fn a_row_mounted_on_a_row_of_the_same_import_resolves_even_if_that_row_comes_later() {
    let (host_id, item_id) = (fresh_uid(), fresh_uid());
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    // The accessory table names a firearm of the firearm table, and the
    // firearm table an accessory of the accessory table.
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Ruger", "Precision", "R1", &[("record_id", &host_id)])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("record_id", &item_id), ("mounted_on", &host_id)],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&accessories, &firearms]);

    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(mount_of(&db.conn, find(&db.conn, &item_id)), Some(host_id));
}

#[test]
fn a_host_row_that_matched_an_existing_record_by_make_model_and_serial_counts_as_the_host() {
    // The sheet's host row has no identifier the database knows, but its
    // make, model and serial number match a record, so it is a conflict: a
    // row mounted on its identifier is still mounted on that record once the
    // conflict is settled by the sheet's own row.
    let db = TestDb::new();
    let existing = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let host_id = fresh_uid();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[("record_id", &host_id)])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("record_id", &fresh_uid()), ("mounted_on", &host_id)],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(result.conflicts.len(), 1, "{:?}", result.row_errors);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let optic = RecordRef::Accessory(
        db.conn.query_row("SELECT id FROM accessories", [], |r| r.get(0)).unwrap(),
    );
    assert_eq!(mount_of(&db.conn, optic), Some(uid_of(&db.conn, existing)));
}

#[test]
fn resolving_a_conflict_as_overwrite_or_duplicate_reports_a_mount_that_cannot_be_made() {
    let db = TestDb::new();
    let optic = new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Leupold" })));
    let optic_uid = uid_of(&db.conn, optic);
    let unknown = fresh_uid();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("record_id", &optic_uid), ("make", "Leupold"), ("mounted_on", &unknown)],
        )]),
    );

    for action in ["overwrite", "duplicate"] {
        let store = ImportSessionStore::new();
        let result = import(&db, &store, &[&path]);
        assert_eq!(result.conflicts.len(), 1);
        assert!(result.warnings.is_empty(), "the warning waits for the decision");

        let resolved = resolve(&db, &store, &result, action);

        assert_eq!(resolved.resolved_count, 1, "{:?}", resolved.unresolved);
        assert_eq!(
            sheets::entries(&resolved.warnings),
            [(
                "accessories".to_owned(),
                2,
                format!(
                    "Mounted on {unknown}: no firearm or accessory has this record ID. Imported unmounted."
                )
            )],
            "{action}"
        );
    }
}

#[test]
fn skip_leaves_the_record_and_its_mount_and_warns_of_nothing() {
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { firearm_type_id: RIFLE, ..support::firearm("Ruger", "Precision", "R1") },
    );
    let optic =
        new_accessory(&db, &mounted(accessory_with(OPTIC, json!({ "make": "Leupold" })), rifle));
    let optic_uid = uid_of(&db.conn, optic);
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("record_id", &optic_uid), ("mounted_on", &fresh_uid())],
        )]),
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);

    let resolved = resolve(&db, &store, &result, "skip");

    assert!(resolved.warnings.is_empty());
    assert_eq!(mount_of(&db.conn, optic), Some(uid_of(&db.conn, rifle)));
}

// --- What an import's mounts may cost (code scanning alerts 81 and 83) ----------------------------------------

#[test]
fn an_imported_chain_mounts_16_levels_deep_and_the_row_past_that_imports_unmounted() {
    let db = TestDb::new();
    let ids: Vec<String> = (0..20).map(|_| fresh_uid()).collect();
    // Each row on the one before it: row 2 (under the header) is the top,
    // row 18 is 16 levels below it, and row 19 would be 17.
    let rows: Vec<Vec<String>> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let host = if i == 0 { "" } else { ids[i - 1].as_str() };
            accessory_cells("Optic", &[("record_id", id), ("mounted_on", host)])
        })
        .collect();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(dir.path(), "accessories.csv", &accessory_table(&rows));

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 20, "{:?}", result.row_errors);
    assert_eq!(
        sheets::entries(&result.warnings),
        [(
            "accessories".to_owned(),
            19,
            format!(
                "Mounted on {}: Mounts can't stack more than 16 levels deep. Imported unmounted.",
                ids[16]
            )
        )]
    );
    assert_eq!(mount_of(&db.conn, find(&db.conn, &ids[16])), Some(ids[15].clone()));
    assert_eq!(mount_of(&db.conn, find(&db.conn, &ids[17])), None);
    // Row 18 is a top of its own, so the rows on it mount.
    assert_eq!(mount_of(&db.conn, find(&db.conn, &ids[19])), Some(ids[18].clone()));
}

/// A Rifle carrying `mounted` accessories, and a firearm table of `rows`
/// rows, each matching the Rifle by make, model and serial number and
/// marking it sold, so that each conflict lists everything on it.
fn many_disposed_rows(db: &TestDb, mounted_count: usize, rows: usize) -> (TempDir, PathBuf) {
    let rifle = new_firearm(db, &support::firearm("Ruger", "Precision", "R1"));
    for _ in 0..mounted_count {
        new_accessory(db, &mounted(accessory(SLING), rifle));
    }
    let row = firearm_cells(
        "Ruger",
        "Precision",
        "R1",
        &[
            ("status", "disposed"),
            ("disposition_type", "sold"),
            ("disposition_recipient", "Jane Doe"),
            ("disposition_date", "2025-06-15"),
        ],
    );
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(dir.path(), "firearms.csv", &firearm_table(&vec![row; rows]));
    (dir, path)
}

#[test]
fn the_conflicts_list_at_most_100000_mounted_records_and_past_that_the_import_fails() {
    // 250 conflicts listing 400 records each is the most.
    let db = TestDb::new();
    let (_dir, path) = many_disposed_rows(&db, 400, 250);
    let result = import(&db, &ImportSessionStore::new(), &[&path]);
    assert_eq!(result.conflicts.len(), 250, "{:?}", result.row_errors);
    assert!(result.conflicts.iter().all(|c| c.mounted.len() == 400));

    // One row more, before the memory of 251 lists is spent.
    let db = TestDb::new();
    let (_dir, path) = many_disposed_rows(&db, 400, 251);
    let err = import_err(&db, &[&path]);
    assert_eq!(err.code, "IMPORT_LIMIT_EXCEEDED", "{err:?}");
    assert_eq!(
        err.message,
        "firearms.csv: its rows would list more than 100,000 mounted firearms and \
         accessories in all, counting a firearm's or accessory's again for each row that \
         matches it. HoploDex lists at most 100,000 for one import, and kept the rows \
         already imported."
    );
    assert_eq!(err.details.as_ref().unwrap()["limit"], "mountedEntries");
}

#[test]
fn past_the_mounted_records_limit_a_workbook_names_its_file_and_sheet_apart_and_the_rows_saved() {
    // PR 229's follow-ups: `details.file` and `details.sheet` stay apart
    // (008 contracts/tauri-commands.md), and the rows saved before the
    // limit are counted, so the files aren't offered again as if nothing
    // was imported.
    let db = TestDb::new();
    let (dir, csv) = many_disposed_rows(&db, 400, 251);
    let mut firearms = sheets::read_csv(&csv);
    firearms.push(firearm_cells("Glock", "19", "NEW1", &[]));
    let accessories = accessory_table(&[accessory_cells("Optic", &[])]);
    let path = dir.path().join("inventory.xlsx");
    sheets::write_workbook(&path, &[("Firearms", &firearms), ("Accessories", &accessories)]);

    let err = import_err(&db, &[&path]);

    assert_eq!(err.code, "IMPORT_LIMIT_EXCEEDED", "{err:?}");
    assert!(
        err.message.starts_with("inventory.xlsx, sheet \"Firearms\": its rows would list"),
        "{}",
        err.message
    );
    let details = err.details.as_ref().unwrap();
    assert_eq!(details["file"], "inventory.xlsx");
    assert_eq!(details["sheet"], "Firearms");
    assert_eq!(details["limit"], "mountedEntries");
    assert_eq!(details["importedCount"], 2);
    assert_eq!(err.imported_count(), Some(2));
    assert_eq!(count(&db.conn, "firearms"), 2, "the Rifle and the new row");
}

#[test]
fn a_stop_while_conflicts_are_resolved_keeps_and_counts_the_ones_saved() {
    let db = TestDb::new();
    let changed = firearm_ops::create_firearm(
        &db.conn,
        &support::firearm("Ruger", "Precision", "R0"),
        false,
        None,
    )
    .unwrap()
    .id;
    new_firearm(&db, &support::firearm("Ruger", "Precision", "R1"));
    new_firearm(&db, &support::firearm("Ruger", "Precision", "R2"));
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[
            firearm_cells("Ruger", "Precision", "R0", &[("notes", "From the sheet")]),
            firearm_cells("Ruger", "Precision", "R1", &[("notes", "From the sheet")]),
            firearm_cells("Ruger", "Precision", "R2", &[("notes", "From the sheet")]),
        ]),
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    assert_eq!(result.conflicts.len(), 3, "{:?}", result.row_errors);
    // R0's record changes after the file is read, so its decision can't be applied.
    firearm_ops::delete_firearm(&db.conn, changed, true).unwrap();

    // Asked before each conflict: the third is stopped.
    let asked = std::cell::Cell::new(0);
    let saved = std::cell::Cell::new(0);
    let err = import_export_ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("overwrite"),
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > 2
        },
        &|n| saved.set(n),
    )
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    assert_eq!(err.details.as_ref().unwrap()["operation"], "import");
    assert_eq!(err.details.as_ref().unwrap()["importedCount"], 1);
    assert_eq!(err.details.as_ref().unwrap()["undecidedCount"], 2, "R0 and R2, issue #249");
    assert_eq!(saved.get(), 1);
    let notes: Vec<Option<String>> = db
        .conn
        .prepare("SELECT notes FROM firearms ORDER BY serial_number")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(notes, [Some("From the sheet".to_owned()), None]);
    // The import is closed: its files are imported again for the rest.
    let again = import_export_ops::resolve_import_conflicts(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("overwrite"),
    );
    assert_eq!(again.unwrap_err().code, "NOT_FOUND");
}

#[test]
fn a_stop_while_conflicts_are_resolved_still_makes_the_saved_rows_mounts() {
    // Issue #249: a record overwritten before the stop takes its row's mount,
    // not the one it had before.
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { firearm_type_id: RIFLE, ..support::firearm("Ruger", "Precision", "R1") },
    );
    let optic =
        new_accessory(&db, &mounted(accessory_with(OPTIC, json!({ "make": "Leupold" })), rifle));
    new_accessory(&db, &accessory_with(LIGHT_OR_LASER, json!({ "make": "SureFire" })));
    let rifle_uid = uid_of(&db.conn, rifle);
    let dest = TempDir::new().unwrap();
    let (first, second) = export_all(&db, dest.path(), "stopped", SpreadsheetFormat::Csv);
    mount_ops::mount_record(
        &db.conn,
        &serde_json::from_value(json!({ "item": optic, "host": null })).unwrap(),
    )
    .unwrap();

    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&first, second.as_deref().unwrap()]);
    assert_eq!(result.conflicts.len(), 3, "{:?}", result.row_errors);
    // The Rifle and the Optic are saved; the Light is stopped.
    let asked = std::cell::Cell::new(0);
    let err = import_export_ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("overwrite"),
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > 2
        },
        &|_| {},
    )
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    assert_eq!(err.details.as_ref().unwrap()["importedCount"], 2);
    assert_eq!(err.details.as_ref().unwrap()["undecidedCount"], 1, "the Light");
    assert_eq!(mount_of(&db.conn, optic), Some(rifle_uid), "the saved row's mount is made");
}

#[test]
fn a_stop_while_conflicts_are_resolved_counts_the_saved_rows_mounts_that_cannot_be_made() {
    // Issue #249: the stop's error points at a saved row imported unmounted,
    // since the warning that would name it is never shown.
    let db = TestDb::new();
    let first = new_accessory(&db, &accessory_with(OPTIC, json!({})));
    let second = new_accessory(&db, &accessory_with(OPTIC, json!({})));
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells(
                "Optic",
                &[
                    ("record_id", &uid_of(&db.conn, first)),
                    ("mounted_on", &fresh_uid()),
                    ("notes", "From the sheet"),
                ],
            ),
            accessory_cells(
                "Optic",
                &[("record_id", &uid_of(&db.conn, second)), ("notes", "From the sheet")],
            ),
        ]),
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&path]);
    assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);

    // The first is saved; the second is stopped.
    let asked = std::cell::Cell::new(0);
    let err = import_export_ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("overwrite"),
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        },
        &|_| {},
    )
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    let details = err.details.as_ref().unwrap();
    assert_eq!(details["importedCount"], 1);
    assert_eq!(details["undecidedCount"], 1);
    assert_eq!(details["unmountedCount"], 1, "its Mounted on names no record");
    assert_eq!(mount_of(&db.conn, first), None);
}

#[test]
fn a_stop_while_the_mounts_are_made_or_the_conflicts_listed_keeps_the_rows() {
    // `is_canceled` answers yes from its `n`th question on: one is asked
    // before each row, so the next is the first mount's or conflict's.
    let stop_after = |n: usize| {
        let asked = std::cell::Cell::new(0);
        move || {
            asked.set(asked.get() + 1);
            asked.get() > n
        }
    };
    let stopped = |db: &TestDb, path: &Path, rows: usize| {
        let tables = crate::support::read_files(&[sheets::import_file(path)]);
        import_export_ops::import_collection_stoppable(
            &db.conn,
            tables,
            &ImportSessionStore::new(),
            &mut |_, _| {},
            &stop_after(rows),
            &|_| {},
        )
        .unwrap_err()
    };

    let db = TestDb::new();
    let (top, item) = (fresh_uid(), fresh_uid());
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("Optic", &[("record_id", &top)]),
            accessory_cells("Optic", &[("record_id", &item), ("mounted_on", &top)]),
        ]),
    );
    let err = stopped(&db, &path, 2);
    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    assert_eq!(err.details.as_ref().unwrap()["importedCount"], 2);
    assert_eq!(count(&db.conn, "accessories"), 2);
    assert_eq!(mount_of(&db.conn, find(&db.conn, &item)), None, "stopped before the mount");

    let db = TestDb::new();
    let fixture = disposed_row_fixture(&db, None);
    let err = stopped(&db, &fixture.path, 1);
    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    assert_eq!(err.details.as_ref().unwrap()["importedCount"], 0);
}

// --- Row errors (006 US5-6, FR-022, FR-024) -----------------------------------------------------------------

#[test]
fn accessory_rows_with_a_blank_or_unknown_kind_make_or_model_a_bad_amount_or_a_bad_date_fail_alone()
{
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("", &[("make", "Blank")]),
            accessory_cells("Frobnicator", &[("make", "Unknown")]),
            accessory_cells("Optic", &[("make", "Amount"), ("estimated_value", "12.5")]),
            accessory_cells("Optic", &[("make", "Date"), ("acquisition_date", "2026-13-45")]),
            accessory_cells("Optic", &[("make", "")]),
            accessory_cells("Optic", &[("make", "No model"), ("model", "  ")]),
            accessory_cells("Optic", &[("make", "Good")]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "the valid row still imports");
    let errors = sheets::entries(&result.row_errors);
    let rows: Vec<_> = errors.iter().map(|(table, row, _)| (table.as_str(), *row)).collect();
    assert_eq!(
        rows,
        [
            ("accessories", 2),
            ("accessories", 3),
            ("accessories", 4),
            ("accessories", 5),
            ("accessories", 6),
            ("accessories", 7)
        ]
    );
    assert!(errors[0].2.contains("kind"), "{errors:?}");
    assert!(errors[1].2.contains("kind"), "{errors:?}");
    assert!(errors[2].2.contains("estimated_value"), "{errors:?}");
    assert!(errors[3].2.contains("acquisition_date"), "{errors:?}");
    assert!(errors[4].2.contains("make"), "{errors:?}");
    assert!(errors[5].2.contains("model"), "{errors:?}");
    assert_eq!(count(&db.conn, "accessories"), 1);
}

#[test]
fn a_kind_matches_ignoring_case_and_surrounding_spaces_and_includes_a_kind_no_longer_offered() {
    let db = TestDb::new();
    db.conn.execute("UPDATE accessory_kinds SET offered = 0 WHERE id = ?1", [SLING]).unwrap();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("  optic ", &[]),
            accessory_cells("SLING", &[]),
            accessory_cells("light or LASER", &[]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 3, "{:?}", result.row_errors);
    let kinds: Vec<i64> = db
        .conn
        .prepare("SELECT accessory_kind_id FROM accessories ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(kinds, [OPTIC, SLING, LIGHT_OR_LASER]);
}

#[test]
fn record_id_errors_are_row_errors_and_the_other_rows_import() {
    let db = TestDb::new();
    let repeated = fresh_uid();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("Optic", &[("record_id", "xyz")]),
            accessory_cells("Optic", &[("record_id", &repeated)]),
            accessory_cells("Optic", &[("record_id", &repeated)]),
            accessory_cells("Optic", &[]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 2, "{:?}", result.row_errors);
    assert_eq!(
        sheets::entries(&result.row_errors),
        [
            ("accessories".to_owned(), 2, "record_id: \"xyz\" is not a record ID".to_owned()),
            (
                "accessories".to_owned(),
                4,
                format!("record_id: {repeated} is also used by Accessories, row 3")
            ),
        ]
    );
}

#[test]
fn a_record_id_repeated_across_the_two_tables_is_a_row_error_on_the_later_row() {
    let db = TestDb::new();
    let shared = fresh_uid();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[("record_id", &shared)])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[("record_id", &shared)])]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(result.imported_count, 1);
    let errors = sheets::entries(&result.row_errors);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!((errors[0].0.as_str(), errors[0].1), ("accessories", 2));
    assert_eq!(errors[0].2, format!("record_id: {shared} is also used by Firearms, row 2"));
}

#[test]
fn an_identifier_that_belongs_to_the_other_kind_of_record_is_a_row_error() {
    let db = TestDb::new();
    let firearm = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let optic = new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Leupold" })));
    let (firearm_uid, optic_uid) = (uid_of(&db.conn, firearm), uid_of(&db.conn, optic));
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Sig", "P226", "S1", &[("record_id", &optic_uid)])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[("record_id", &firearm_uid)])]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(result.imported_count, 0);
    assert!(result.conflicts.is_empty());
    assert_eq!(
        sheets::entries(&result.row_errors),
        [
            ("firearms".to_owned(), 2, format!("record_id: {optic_uid} belongs to an accessory")),
            ("accessories".to_owned(), 2, format!("record_id: {firearm_uid} belongs to a firearm")),
        ]
    );
}

#[test]
fn accessory_text_is_snapped_to_spellings_on_record_in_both_tables_and_listed() {
    let db = TestDb::new();
    // A make on a firearm and one on an accessory, neither in the catalog.
    new_firearm(&db, &support::firearm("Frobnitz Arms", "Model 1", "F1"));
    new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Zeta Optics" })));
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("zeta optics", "Model 2", "F2", &[])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[("make", "FROBNITZ ARMS")])]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(result.imported_count, 2, "{:?}", result.row_errors);
    let makes: Vec<String> = db
        .conn
        .prepare("SELECT make FROM firearms UNION SELECT make FROM accessories")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(makes.contains(&"Zeta Optics".to_owned()), "{makes:?}");
    assert!(makes.contains(&"Frobnitz Arms".to_owned()), "{makes:?}");
    assert!(
        !makes.contains(&"zeta optics".to_owned()) && !makes.contains(&"FROBNITZ ARMS".to_owned())
    );

    let snapped: Vec<Value> =
        result.snapped_values.iter().map(|s| serde_json::to_value(s).unwrap()).collect();
    assert_eq!(snapped.len(), 2, "{snapped:?}");
    let in_table = |table: &str| snapped.iter().find(|s| s["table"] == table).expect(table).clone();
    let firearm_row = in_table("firearms");
    assert_eq!(
        (
            firearm_row["row"].clone(),
            firearm_row["field"].clone(),
            firearm_row["sheetValue"].clone(),
            firearm_row["recordedValue"].clone()
        ),
        (json!(2), json!("make"), json!("zeta optics"), json!("Zeta Optics"))
    );
    let accessory_row = in_table("accessories");
    assert_eq!(
        (
            accessory_row["row"].clone(),
            accessory_row["field"].clone(),
            accessory_row["sheetValue"].clone(),
            accessory_row["recordedValue"].clone()
        ),
        (json!(2), json!("make"), json!("FROBNITZ ARMS"), json!("Frobnitz Arms"))
    );
}

#[test]
fn an_accessory_spelling_matches_one_used_earlier_in_the_same_import() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("Optic", &[("make", "Zeta Optics")]),
            accessory_cells("Optic", &[("make", "zeta optics")]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 2);
    let distinct: i64 = db
        .conn
        .query_row("SELECT count(DISTINCT make) FROM accessories", [], |r| r.get(0))
        .unwrap();
    assert_eq!(distinct, 1);
    assert_eq!(result.snapped_values.len(), 1);
}

#[test]
fn a_blank_caliber_of_an_accessory_is_derived_from_its_cartridge_and_the_table_is_named() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Magazine",
            &[("caliber", ""), ("cartridge", "9x19mm Parabellum")],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    let caliber: String =
        db.conn.query_row("SELECT caliber FROM accessories", [], |r| r.get(0)).unwrap();
    assert_eq!(caliber, "9mm");
    let derived = serde_json::to_value(&result.derived_calibers).unwrap();
    assert_eq!(derived[0]["table"], "accessories");
    assert_eq!(derived[0]["row"], 2);
    assert_eq!(derived[0]["caliber"], "9mm");
}

#[test]
fn every_report_entry_names_the_table_it_came_from() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[
            firearm_cells("", "19", "G1", &[]),
            firearm_cells("Glock", "19", "G2", &[("mounted_on", &fresh_uid())]),
        ]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[
            accessory_cells("", &[]),
            accessory_cells("Optic", &[("mounted_on", "no")]),
        ]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    let errors = sheets::entries(&result.row_errors);
    assert_eq!(
        errors.iter().map(|(t, r, _)| (t.as_str(), *r)).collect::<Vec<_>>(),
        [("firearms", 2), ("accessories", 2)]
    );
    let warnings = sheets::entries(&result.warnings);
    assert_eq!(
        warnings.iter().map(|(t, r, _)| (t.as_str(), *r)).collect::<Vec<_>>(),
        [("firearms", 3), ("accessories", 3)]
    );
    assert_eq!(result.imported_count, 2);
    assert_eq!(result.imported_accessory_count, 1);
}

// --- Either table alone, and a sheet from before the feature (006 US5-7, US5-8) ---------------------

#[test]
fn a_firearm_sheet_from_before_the_feature_imports_as_it_did() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let table = sheets::without_columns(
        &firearm_table(&[
            firearm_cells("Glock", "19", "G1", &[]),
            firearm_cells("Sig", "P226", "S1", &[]),
        ]),
        &["record_id", "mounted_on"],
    );
    assert!(!table[0].contains(&"record_id".to_owned()));
    let path = sheets::csv_in(dir.path(), "old.csv", &table);

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 2, "{:?}", result.row_errors);
    assert!(result.row_errors.is_empty() && result.warnings.is_empty());
    assert_eq!(count(&db.conn, "firearms"), 2);
    assert_eq!(count(&db.conn, "accessories"), 0);
    assert_eq!(count(&db.conn, "mounts"), 0);
    // Each record got an identifier of its own.
    let ids: i64 =
        db.conn.query_row("SELECT count(DISTINCT uid) FROM firearms", [], |r| r.get(0)).unwrap();
    assert_eq!(ids, 2);
}

#[test]
fn the_firearm_table_alone_mounts_on_an_accessory_already_in_the_database_and_changes_no_accessory()
{
    let db = TestDb::new();
    let upper = new_accessory(&db, &accessory_with(UPPER, json!({ "make": "Daniel Defense" })));
    let upper_uid = uid_of(&db.conn, upper);
    let before = dump(&db.conn);
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells(
            "SilencerCo",
            "Sparrow",
            "Q1",
            &[("mounted_on", &upper_uid)],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    assert_eq!(result.imported_accessory_count, 0);
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let firearm =
        RecordRef::Firearm(db.conn.query_row("SELECT id FROM firearms", [], |r| r.get(0)).unwrap());
    assert_eq!(mount_of(&db.conn, firearm), Some(upper_uid.clone()));
    assert_eq!(count(&db.conn, "accessories"), 1);
    let accessories_after: Vec<_> =
        dump(&db.conn).into_iter().filter(|(key, _)| key.starts_with("accessories:")).collect();
    let accessories_before: Vec<_> =
        before.into_iter().filter(|(key, _)| key.starts_with("accessories:")).collect();
    assert_eq!(accessories_after, accessories_before);
}

#[test]
fn the_accessory_table_alone_resolves_its_mounts_against_the_database() {
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { firearm_type_id: RIFLE, ..support::firearm("Ruger", "Precision", "R1") },
    );
    let rifle_uid = uid_of(&db.conn, rifle);
    let before = dump(&db.conn);
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells(
            "Optic",
            &[("make", "Leupold"), ("mounted_on", &rifle_uid)],
        )]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    assert_eq!(result.imported_accessory_count, 1);
    let optic = RecordRef::Accessory(
        db.conn.query_row("SELECT id FROM accessories", [], |r| r.get(0)).unwrap(),
    );
    assert_eq!(mount_of(&db.conn, optic), Some(rifle_uid));
    let firearms_after: Vec<_> =
        dump(&db.conn).into_iter().filter(|(key, _)| key.starts_with("firearms:")).collect();
    let firearms_before: Vec<_> =
        before.into_iter().filter(|(key, _)| key.starts_with("firearms:")).collect();
    assert_eq!(firearms_after, firearms_before, "no firearm is imported or changed");
}

// --- Stops before any row is saved (006 FR-022) ----------------------------------------------------------

fn assert_stopped_with(err: &CommandError, db: &TestDb) {
    assert_eq!(err.code, "VALIDATION_ERROR", "{err:?}");
    assert_eq!(count(&db.conn, "firearms"), 0, "no row is saved");
    assert_eq!(count(&db.conn, "accessories"), 0, "no row is saved");
}

#[test]
fn a_header_with_both_firearm_type_and_kind_stops_the_import_naming_the_file() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let good = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])]),
    );
    let both = sheets::csv_in(
        dir.path(),
        "both.csv",
        &sheets::table_with(&["firearm_type", "kind", "make"], &[&["Handgun", "Optic", "x"]]),
    );

    let err = import_err(&db, &[&good, &both]);

    assert_stopped_with(&err, &db);
    assert_eq!(
        err.message,
        "both.csv has both firearm_type and kind; a table has only one of them."
    );
}

#[test]
fn a_header_with_neither_stops_the_import_naming_the_file() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let neither = sheets::csv_in(
        dir.path(),
        "neither.csv",
        &sheets::table_with(&["make", "model"], &[&["Glock", "19"]]),
    );

    let err = import_err(&db, &[&neither]);

    assert_stopped_with(&err, &db);
    assert_eq!(
        err.message,
        "neither.csv: this isn't a HoploDex firearm, accessory, policy or storage location table. Its header needs a firearm_type, a kind, a policy_number or a storage_location_name column."
    );
}

/// Issue #56: one import can take two files, so the error says which one
/// has the duplicate column.
#[test]
fn a_duplicate_column_in_the_second_file_stops_the_import_naming_that_file() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &sheets::table_with(&["kind", "make", "Make"], &[&["Optic", "Leupold", "Leupold"]]),
    );

    let err = import_err(&db, &[&firearms, &accessories]);

    assert_stopped_with(&err, &db);
    assert_eq!(err.message, "accessories.csv: the header has two \"make\" columns.");
}

#[test]
fn a_duplicate_column_in_a_workbook_sheet_names_the_file_and_the_sheet() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("book.xlsx");
    sheets::write_workbook(
        &path,
        &[
            ("Firearms", &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])])),
            (
                "Accessories",
                &sheets::table_with(&["kind", "notes", "notes"], &[&["Optic", "a", "b"]]),
            ),
        ],
    );

    let err = import_err(&db, &[&path]);

    assert_stopped_with(&err, &db);
    assert_eq!(
        err.message,
        "book.xlsx, sheet \"Accessories\": the header has two \"notes\" columns."
    );
}

#[test]
fn two_firearm_tables_stop_the_import_naming_both_files() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let first = sheets::csv_in(
        dir.path(),
        "first.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])]),
    );
    let second = sheets::csv_in(
        dir.path(),
        "second.csv",
        &firearm_table(&[firearm_cells("Sig", "P226", "S1", &[])]),
    );

    let err = import_err(&db, &[&first, &second]);

    assert_stopped_with(&err, &db);
    assert_eq!(
        err.message,
        "first.csv and second.csv both hold firearms. Pick at most one firearm table, one accessory table, one policy table and one storage locations table."
    );
}

#[test]
fn two_accessory_tables_stop_the_import_naming_both_files() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let first =
        sheets::csv_in(dir.path(), "first.csv", &accessory_table(&[accessory_cells("Optic", &[])]));
    let second = sheets::csv_in(
        dir.path(),
        "second.csv",
        &accessory_table(&[accessory_cells("Sling", &[])]),
    );

    let err = import_err(&db, &[&first, &second]);

    assert_stopped_with(&err, &db);
    assert!(
        err.message.contains("first.csv") && err.message.contains("second.csv"),
        "{}",
        err.message
    );
}

#[test]
fn a_workbook_holding_two_firearm_sheets_stops_the_import_naming_the_file() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let table = firearm_table(&[firearm_cells("Glock", "19", "G1", &[])]);
    let path = dir.path().join("book.xlsx");
    sheets::write_workbook(&path, &[("Firearms", &table), ("More firearms", &table)]);

    let err = import_err(&db, &[&path]);

    assert_stopped_with(&err, &db);
    assert!(err.message.contains("book.xlsx"), "{}", err.message);
}

#[test]
fn a_non_blank_sheet_that_is_neither_table_is_skipped_naming_the_file_and_the_sheet() {
    // Amended by 018 FR-009, FR-011: a workbook's sheet that is no table no
    // longer stops the import; it is skipped and named in the report.
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("book.xlsx");
    sheets::write_workbook(
        &path,
        &[
            ("Firearms", &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])])),
            ("Notes", &sheets::table_with(&["Remember"], &[&["to buy ammo"]])),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(result.imported_count, 1, "{:?}", result.row_errors);
    let skipped: Vec<_> =
        result.skipped_sheets.iter().map(|s| (s.file.as_str(), s.sheet.as_str())).collect();
    assert_eq!(skipped, [("book.xlsx", "Notes")]);
}

#[test]
fn three_files_stop_the_import() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[])]),
    );
    let more =
        sheets::csv_in(dir.path(), "more.csv", &accessory_table(&[accessory_cells("Sling", &[])]));

    let err = import_err(&db, &[&firearms, &accessories, &more]);

    assert_stopped_with(&err, &db);
}

#[test]
fn a_blank_sheet_is_ignored() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("book.xlsx");
    let blank: Table = Vec::new();
    sheets::write_workbook(
        &path,
        &[
            ("Firearms", &firearm_table(&[firearm_cells("Glock", "19", "G1", &[])])),
            ("Spare", &blank),
            ("Accessories", &accessory_table(&[accessory_cells("Optic", &[])])),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 2);
}

#[test]
fn a_duplicate_known_header_in_the_accessory_table_still_stops_the_import() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let path = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &sheets::table_with(&["kind", "make", "make"], &[&["Optic", "a", "b"]]),
    );

    let err = import_err(&db, &[&path]);

    assert_stopped_with(&err, &db);
}

// --- 038: linking rows of one import by a label --------------------------------------------------

/// The record of `table` (`firearms` or `accessories`) with this model.
fn by_model(conn: &Connection, table: &str, model: &str) -> RecordRef {
    let id = conn
        .query_row(&format!("SELECT id FROM {table} WHERE model = ?1"), [model], |r| r.get(0))
        .unwrap_or_else(|_| panic!("no {table} row with model {model}"));
    if table == "firearms" { RecordRef::Firearm(id) } else { RecordRef::Accessory(id) }
}

/// A firearm table and an accessory table with labels, written as CSV files.
fn labelled_files(
    dir: &Path,
    firearms: &[(Vec<String>, &str)],
    accessories: &[(Vec<String>, &str)],
) -> (PathBuf, PathBuf) {
    let table = |rows: &[(Vec<String>, &str)], make: fn(&[Vec<String>]) -> sheets::Table| {
        let cells: Vec<Vec<String>> = rows.iter().map(|(row, _)| row.clone()).collect();
        let labels: Vec<&str> = rows.iter().map(|(_, label)| *label).collect();
        sheets::with_label(&make(&cells), &labels)
    };
    (
        sheets::csv_in(dir, "firearms.csv", &table(firearms, firearm_table)),
        sheets::csv_in(dir, "accessories.csv", &table(accessories, accessory_table)),
    )
}

#[test]
fn a_label_mounts_new_accessories_on_a_new_firearm_with_no_record_id() {
    // 038 US1-1, US1-2, US1-3, US1-5, US1-7, SC-001
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[
            (firearm_cells("Ruger", "10/22", "R1", &[]), "rifle1"),
            (firearm_cells("Glock", "19", "G1", &[]), ""),
        ],
        &[
            (accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "rifle1")]), ""),
            (accessory_cells("Optic", &[("model", "Rail"), ("mounted_on", "RIFLE1")]), ""),
            (accessory_cells("Optic", &[("model", "Loose")]), ""),
        ],
    );

    // The files in either order make the same links.
    for paths in [[&firearms, &accessories], [&accessories, &firearms]] {
        let db = TestDb::new();
        let result = import(&db, &ImportSessionStore::new(), &[paths[0], paths[1]]);

        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        assert_eq!(result.imported_count, 5);
        let host = uid_of(&db.conn, by_model(&db.conn, "firearms", "10/22"));
        for model in ["Scope", "Rail"] {
            let item = by_model(&db.conn, "accessories", model);
            assert_eq!(mount_of(&db.conn, item), Some(host.clone()), "{model}");
        }
        let loose = by_model(&db.conn, "accessories", "Loose");
        assert_eq!(mount_of(&db.conn, loose), None);
        let other = by_model(&db.conn, "firearms", "19");
        assert_eq!(mount_of(&db.conn, other), None);

        // The label is never saved: no record holds it, and an export has no column for it.
        for record in dump(&db.conn).values() {
            assert!(record.values().all(|v| !v.eq_ignore_ascii_case("rifle1")), "{record:?}");
        }
        let out = TempDir::new().unwrap();
        let (exported, accessories_out) =
            export_all(&db, out.path(), "labels", SpreadsheetFormat::Csv);
        for path in [exported, accessories_out.unwrap()] {
            let header = sheets::read_csv(&path).remove(0);
            assert!(!header.contains(&"label".to_owned()), "{header:?}");
        }
    }
}

#[test]
fn a_firearm_or_an_accessory_can_be_mounted_on_an_accessorys_label() {
    // 038 US1-4
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Ruger", "10/22", "R1", &[("mounted_on", "case")]), "")],
        &[
            (accessory_cells("Case", &[("model", "Hard case")]), "case"),
            (accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "case")]), ""),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let case = uid_of(&db.conn, by_model(&db.conn, "accessories", "Hard case"));
    for record in
        [by_model(&db.conn, "firearms", "10/22"), by_model(&db.conn, "accessories", "Scope")]
    {
        assert_eq!(mount_of(&db.conn, record), Some(case.clone()));
    }
}

#[test]
fn a_label_links_a_workbook_and_a_csv_file_picked_together() {
    // 038 US1-6
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms_csv, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Ruger", "10/22", "R1", &[]), "rifle1")],
        &[(accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "rifle1")]), "")],
    );
    let workbook = dir.path().join("firearms.xlsx");
    sheets::write_workbook(&workbook, &[("Firearms", &sheets::read_csv(&firearms_csv))]);

    let result = import(&db, &ImportSessionStore::new(), &[&accessories, &workbook]);

    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    let host = uid_of(&db.conn, by_model(&db.conn, "firearms", "10/22"));
    assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", "Scope")), Some(host));
}

#[test]
fn a_label_no_row_has_a_failed_row_or_two_rows_leaves_the_record_unmounted_with_a_warning() {
    // 038 US2-1, US2-2, US2-3, SC-002
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[
            (firearm_cells("Ruger", "10/22", "R1", &[]), "good"),
            // Row 3 has no model, so it fails.
            (firearm_cells("Glock", "", "G1", &[]), "bad"),
            (firearm_cells("Sig", "P226", "S1", &[]), "twin"),
            (firearm_cells("Colt", "1911", "C1", &[]), "triplet"),
        ],
        &[
            (accessory_cells("Optic", &[("model", "A"), ("mounted_on", "rifel")]), ""),
            (accessory_cells("Optic", &[("model", "B"), ("mounted_on", "bad")]), ""),
            (accessory_cells("Optic", &[("model", "C"), ("mounted_on", "twin")]), "twin"),
            (accessory_cells("Optic", &[("model", "D"), ("mounted_on", "good")]), ""),
            (accessory_cells("Optic", &[("model", "E"), ("mounted_on", "triplet")]), "triplet"),
            (accessory_cells("Optic", &[("model", "F")]), "triplet"),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(sheets::entries(&result.row_errors).len(), 1, "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 9);
    let warning = |row: u64, text: &str| {
        ("accessories".to_owned(), row, format!("Mounted on {text} Imported unmounted."))
    };
    assert_eq!(
        sheets::entries(&result.warnings),
        [
            warning(2, "rifel: it isn't a record ID, and no row of this import has this label."),
            warning(3, "bad: the row with this label wasn't imported (Firearms, row 3)."),
            warning(
                4,
                "twin: more than one row has this label (Firearms, row 4, Accessories, row 4)."
            ),
            warning(
                6,
                "triplet: more than one row has this label \
                 (Firearms, row 5, Accessories, row 6 and 1 more)."
            ),
        ]
    );
    for model in ["A", "B", "C", "E"] {
        assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", model)), None, "{model}");
    }
    let good = uid_of(&db.conn, by_model(&db.conn, "firearms", "10/22"));
    assert_eq!(
        mount_of(&db.conn, by_model(&db.conn, "accessories", "D")),
        Some(good),
        "the control"
    );
}

#[test]
fn a_label_mount_that_fails_the_other_checks_warns_as_an_identifier_does() {
    // 038 US2-4
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let disposed = [
        ("status", "disposed"),
        ("disposition_type", "sold"),
        ("disposition_recipient", "Jane"),
        ("disposition_date", "2025-06-15"),
    ];
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Ruger", "10/22", "R1", &disposed), "gone")],
        &[
            (accessory_cells("Optic", &[("model", "A"), ("mounted_on", "gone")]), ""),
            // It names its own label, so it would be mounted on itself.
            (accessory_cells("Optic", &[("model", "B"), ("mounted_on", "me")]), "me"),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(
        sheets::entries(&result.warnings),
        [
            (
                "accessories".to_owned(),
                2,
                "Mounted on gone: that firearm is disposed. Imported unmounted.".to_owned()
            ),
            (
                "accessories".to_owned(),
                3,
                "Mounted on me: it would be mounted on itself through Make B. Imported unmounted."
                    .to_owned()
            ),
        ]
    );
}

#[test]
fn a_chain_of_labels_stops_at_16_levels_like_a_chain_of_identifiers() {
    // 038 US2-4
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let rows: Vec<Vec<String>> = (0..19)
        .map(|i| {
            let host = if i == 0 { String::new() } else { format!("l{}", i - 1) };
            accessory_cells("Optic", &[("model", &format!("M{i}")), ("mounted_on", &host)])
        })
        .collect();
    let labels: Vec<String> = (0..19).map(|i| format!("l{i}")).collect();
    let table = sheets::with_label(
        &accessory_table(&rows),
        &labels.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let path = sheets::csv_in(dir.path(), "accessories.csv", &table);

    let result = import(&db, &ImportSessionStore::new(), &[&path]);

    assert_eq!(
        sheets::entries(&result.warnings),
        [(
            "accessories".to_owned(),
            19,
            "Mounted on l16: Mounts can't stack more than 16 levels deep. Imported unmounted."
                .to_owned()
        )]
    );
    assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", "M17")), None);
}

/// The name of the storage location the record is in.
fn location_of(conn: &Connection, record: RecordRef) -> Option<String> {
    let table = match record {
        RecordRef::Firearm(_) => "firearms",
        RecordRef::Accessory(_) => "accessories",
    };
    conn.query_row(
        &format!(
            "SELECT l.name FROM {table} r
             JOIN storage_locations l ON l.id = r.storage_location_id WHERE r.id = ?1"
        ),
        [record.id()],
        |row| row.get(0),
    )
    .ok()
}

/// The newest firearm: the one a duplicate added.
fn newest_firearm(conn: &Connection) -> RecordRef {
    RecordRef::Firearm(
        conn.query_row("SELECT max(id) FROM firearms", [], |row| row.get(0)).unwrap(),
    )
}

#[test]
fn a_labelled_row_that_matched_names_the_existing_record_unless_added_as_a_duplicate() {
    // 038 US2-5, FR-006
    for action in ["skip", "overwrite", "duplicate"] {
        let db = TestDb::new();
        let existing = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
        let existing_uid = uid_of(&db.conn, existing);
        let optic = new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Leupold" })));
        let optic_uid = uid_of(&db.conn, optic);
        let dir = TempDir::new().unwrap();
        let (firearms, accessories) = labelled_files(
            dir.path(),
            &[(
                firearm_cells(
                    "Glock",
                    "19",
                    "",
                    &[("record_id", &existing_uid), ("storage_location", "Safe B")],
                ),
                "pistol",
            )],
            &[
                (accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "pistol")]), ""),
                (accessory_cells("Optic", &[("model", "ById"), ("mounted_on", &existing_uid)]), ""),
                // A conflict row, resolved with the labelled one.
                (
                    accessory_cells(
                        "Optic",
                        &[("record_id", &optic_uid), ("model", "VX"), ("mounted_on", "pistol")],
                    ),
                    "",
                ),
            ],
        );
        let store = ImportSessionStore::new();

        let result = import(&db, &store, &[&firearms, &accessories]);

        assert_eq!(result.conflicts.len(), 2, "{action}: {:?}", result.row_errors);
        assert!(result.warnings.is_empty(), "{action}: {:?}", result.warnings);
        let scope = by_model(&db.conn, "accessories", "Scope");
        let by_id = by_model(&db.conn, "accessories", "ById");
        assert_eq!(mount_of(&db.conn, scope), Some(existing_uid.clone()), "{action}");

        let resolved = resolve(&db, &store, &result, action);

        assert!(resolved.unresolved.is_empty(), "{action}: {:?}", resolved.unresolved);
        assert!(resolved.warnings.is_empty(), "{action}: {:?}", resolved.warnings);
        let host = if action == "duplicate" { newest_firearm(&db.conn) } else { existing };
        assert_eq!(host == existing, action != "duplicate");
        let host_uid = Some(uid_of(&db.conn, host));
        assert_eq!(mount_of(&db.conn, scope), host_uid, "{action}");
        assert_eq!(mount_of(&db.conn, by_id), Some(existing_uid), "{action}");
        if action != "skip" {
            let conflicted = by_model(&db.conn, "accessories", "VX");
            assert_eq!(mount_of(&db.conn, conflicted), host_uid, "{action}");
        }
        assert_eq!(location_of(&db.conn, scope), location_of(&db.conn, host), "{action}");
    }
}

#[test]
fn a_duplicate_takes_a_record_the_existing_one_could_not_host() {
    // 038 US2-7
    let db = TestDb::new();
    disposed_firearm(&db);
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Sig", "P226", "S1", &[]), "pistol")],
        &[(accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "pistol")]), "")],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);

    let resolved = resolve(&db, &store, &result, "duplicate");

    assert!(resolved.warnings.is_empty(), "{:?}", resolved.warnings);
    assert_eq!(sheets::entries(&resolved.replaced_warnings), sheets::entries(&result.warnings));
    let scope = by_model(&db.conn, "accessories", "Scope");
    let added = uid_of(&db.conn, newest_firearm(&db.conn));
    assert_eq!(mount_of(&db.conn, scope), Some(added));
}

#[test]
fn a_duplicate_that_cannot_host_leaves_the_record_unmounted_with_a_warning() {
    // 038 US2-7
    let db = TestDb::new();
    new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(
            firearm_cells(
                "Glock",
                "19",
                "G1",
                &[
                    ("status", "disposed"),
                    ("disposition_type", "sold"),
                    ("disposition_recipient", "Jane"),
                    ("disposition_date", "2025-06-15"),
                    ("disposition_price", "300"),
                ],
            ),
            "pistol",
        )],
        &[(accessory_cells("Optic", &[("model", "Scope"), ("mounted_on", "pistol")]), "")],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);

    let resolved = resolve(&db, &store, &result, "duplicate");

    assert_eq!(
        sheets::entries(&resolved.warnings),
        [(
            "accessories".to_owned(),
            2,
            "Mounted on pistol: that firearm is disposed. Imported unmounted.".to_owned()
        )]
    );
    assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", "Scope")), None);
}

#[test]
fn a_duplicate_does_not_repeat_a_warning_the_import_gave() {
    // 038 US2-7
    let db = TestDb::new();
    let existing = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let existing_uid = uid_of(&db.conn, existing);
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Glock", "19", "", &[("record_id", &existing_uid)]), "pistol")],
        &[
            (
                accessory_cells(
                    "Optic",
                    &[("mounted_on", "pistol"), ("storage_location", "Safe A")],
                ),
                "",
            ),
            (
                accessory_cells(
                    "Optic",
                    &[
                        ("mounted_on", "pistol"),
                        ("status", "disposed"),
                        ("disposition_type", "sold"),
                        ("disposition_recipient", "Jane"),
                        ("disposition_date", "2025-06-15"),
                        ("disposition_price", "300"),
                    ],
                ),
                "",
            ),
        ],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);
    assert_eq!(result.warnings.len(), 2, "{:?}", result.warnings);

    let resolved = resolve(&db, &store, &result, "duplicate");

    assert!(resolved.unresolved.is_empty(), "{:?}", resolved.unresolved);
    assert!(resolved.warnings.is_empty(), "{:?}", resolved.warnings);
    assert!(resolved.replaced_warnings.is_empty(), "{:?}", resolved.replaced_warnings);
}

#[test]
fn a_duplicates_own_mount_is_made_before_records_move_onto_it() {
    // 038 US2-7
    let db = TestDb::new();
    let existing = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let existing_uid = uid_of(&db.conn, existing);
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(
            firearm_cells(
                "Glock",
                "19",
                "",
                &[("record_id", &existing_uid), ("mounted_on", "case")],
            ),
            "pistol",
        )],
        &[
            (
                accessory_cells("Optic", &[("model", "Case"), ("storage_location", "Safe A")]),
                "case",
            ),
            (
                accessory_cells(
                    "Optic",
                    &[("model", "Scope"), ("mounted_on", "pistol"), ("storage_location", "Safe A")],
                ),
                "",
            ),
        ],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);
    // The existing pistol is nowhere, so the scope's cell doesn't apply yet.
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);

    let resolved = resolve(&db, &store, &result, "duplicate");

    assert!(resolved.warnings.is_empty(), "{:?}", resolved.warnings);
    assert_eq!(sheets::entries(&resolved.replaced_warnings), sheets::entries(&result.warnings));
    let scope = by_model(&db.conn, "accessories", "Scope");
    assert_eq!(location_of(&db.conn, scope).as_deref(), Some("Safe A"));
}

#[test]
fn a_stop_after_a_duplicate_counts_no_record_it_mounted_as_unmounted() {
    // Issue #249: a storage location warning is not a record left unmounted.
    let db = TestDb::new();
    disposed_firearm(&db);
    let optic = new_accessory(&db, &accessory_with(OPTIC, json!({})));
    let optic_uid = uid_of(&db.conn, optic);
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Sig", "P226", "S1", &[]), "pistol")],
        &[
            (
                accessory_cells(
                    "Optic",
                    &[("model", "Scope"), ("mounted_on", "pistol"), ("storage_location", "Safe A")],
                ),
                "",
            ),
            (accessory_cells("Optic", &[("record_id", &optic_uid)]), ""),
        ],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);
    assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);

    // The firearm is added; the optic's conflict is stopped.
    let asked = std::cell::Cell::new(0);
    let err = import_export_ops::resolve_import_conflicts_stoppable(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("duplicate"),
        &|| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        },
        &|_| {},
    )
    .unwrap_err();

    assert_eq!(err.code, "OPERATION_STOPPED", "{err:?}");
    assert_eq!(err.details.as_ref().unwrap()["unmountedCount"], 0);
    let added = uid_of(&db.conn, newest_firearm(&db.conn));
    assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", "Scope")), Some(added));
}

#[test]
fn a_duplicate_leaves_a_record_moved_since_the_import_where_it_is() {
    // 038 US2-8
    let db = TestDb::new();
    let existing = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let existing_uid = uid_of(&db.conn, existing);
    let other = new_firearm(&db, &support::firearm("Ruger", "10/22", "R1"));
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Glock", "19", "", &[("record_id", &existing_uid)]), "pistol")],
        &[
            (accessory_cells("Optic", &[("model", "Moved"), ("mounted_on", "pistol")]), ""),
            (accessory_cells("Optic", &[("model", "Off"), ("mounted_on", "pistol")]), ""),
        ],
    );
    let store = ImportSessionStore::new();
    let result = import(&db, &store, &[&firearms, &accessories]);
    let moved = by_model(&db.conn, "accessories", "Moved");
    let off = by_model(&db.conn, "accessories", "Off");
    for (item, host) in [(moved, Some(other)), (off, None)] {
        let graph = MountGraph::load(&db.conn).unwrap();
        mounts::set_mount(&db.conn, &graph, item, host, "host").unwrap();
    }

    let resolved = resolve(&db, &store, &result, "duplicate");

    assert!(resolved.unresolved.is_empty(), "{:?}", resolved.unresolved);
    assert!(resolved.warnings.is_empty(), "{:?}", resolved.warnings);
    assert_eq!(mount_of(&db.conn, moved), Some(uid_of(&db.conn, other)));
    assert_eq!(mount_of(&db.conn, off), None);
}

#[test]
fn a_conflict_rows_own_label_mounted_on_is_read_against_the_import_when_it_is_resolved() {
    // 038 US2-6, FR-009
    for action in ["overwrite", "duplicate"] {
        let db = TestDb::new();
        let optic = new_accessory(&db, &accessory_with(OPTIC, json!({ "make": "Leupold" })));
        let optic_uid = uid_of(&db.conn, optic);
        let dir = TempDir::new().unwrap();
        let (firearms, accessories) = labelled_files(
            dir.path(),
            &[(firearm_cells("Ruger", "10/22", "R1", &[]), "rifle1")],
            &[
                (
                    accessory_cells(
                        "Optic",
                        &[
                            ("record_id", &optic_uid),
                            ("make", "Leupold"),
                            ("model", "VX"),
                            ("mounted_on", "rifle1"),
                        ],
                    ),
                    "",
                ),
                (accessory_cells("Optic", &[("model", "Lost"), ("mounted_on", "nope")]), ""),
            ],
        );
        let store = ImportSessionStore::new();
        let result = import(&db, &store, &[&firearms, &accessories]);
        assert_eq!(result.conflicts.len(), 1, "{action}: {:?}", result.row_errors);

        let resolved = resolve(&db, &store, &result, action);

        assert_eq!(resolved.resolved_count, 1, "{action}: {:?}", resolved.unresolved);
        assert!(resolved.warnings.is_empty(), "{action}: {:?}", resolved.warnings);
        let host = uid_of(&db.conn, by_model(&db.conn, "firearms", "10/22"));
        // An overwrite changes the Optic's model to VX and a duplicate adds a record with it.
        let target = by_model(&db.conn, "accessories", "VX");
        assert_eq!(mount_of(&db.conn, target), Some(host), "{action}");
    }
}

#[test]
fn an_identifier_still_means_the_identifier_even_when_a_row_is_labelled_with_it() {
    // 038 US3-1, US3-2
    let db = TestDb::new();
    let host = new_firearm(&db, &support::firearm("Glock", "19", "G1"));
    let host_uid = uid_of(&db.conn, host);
    let made_up = fresh_uid();
    let dir = TempDir::new().unwrap();
    let (firearms, accessories) = labelled_files(
        dir.path(),
        &[(firearm_cells("Ruger", "10/22", "R1", &[]), made_up.as_str())],
        &[
            // An ID of the collection mounts, as before.
            (accessory_cells("Optic", &[("model", "A"), ("mounted_on", &host_uid)]), ""),
            // A label that looks like an ID is only ever read as the ID.
            (accessory_cells("Optic", &[("model", "B"), ("mounted_on", &made_up)]), ""),
        ],
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(
        sheets::entries(&result.warnings),
        [(
            "accessories".to_owned(),
            3,
            format!(
                "Mounted on {made_up}: no firearm or accessory has this record ID. Imported unmounted."
            )
        )]
    );
    assert_eq!(mount_of(&db.conn, by_model(&db.conn, "accessories", "A")), Some(host_uid));
}

#[test]
fn a_sheet_with_no_label_column_has_no_labels_so_a_word_in_mounted_on_names_no_row() {
    // 038 US3-3, FR-012
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let firearms = sheets::csv_in(
        dir.path(),
        "firearms.csv",
        &firearm_table(&[firearm_cells("Ruger", "10/22", "R1", &[])]),
    );
    let accessories = sheets::csv_in(
        dir.path(),
        "accessories.csv",
        &accessory_table(&[accessory_cells("Optic", &[("mounted_on", "rifle1")])]),
    );

    let result = import(&db, &ImportSessionStore::new(), &[&firearms, &accessories]);

    assert_eq!(result.imported_count, 2);
    assert_eq!(sheets::entries(&result.warnings).len(), 1, "{:?}", result.warnings);
}
