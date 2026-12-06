//! Integration test: `export_collection` produces a spreadsheet + photos
//! folder matching 001 contracts/spreadsheet-format.md (001 US5-1), run against
//! a real temporary SQLCipher database and a real temporary destination folder — no mocks.

use crate::sheets;
use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::{ListFirearmsInput, ops as firearm_ops};
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::import_export::{ExportRecords, ExportResult};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{FirearmInput, FirearmStatus};
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use serde_json::{Value, json};
use support::{TestDb, sample_png_bytes};
use tempfile::TempDir;

/// The record set of an export of these firearms alone, no accessory.
fn firearms(ids: &[i64]) -> ExportRecords {
    ExportRecords {
        firearm_ids: ids.to_vec(),
        accessory_ids: vec![],
        policy_ids: vec![],
        storage_location_ids: vec![],
    }
}

fn firearm_with_photo(make: &str) -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: make.into(),
        model: "M".into(),
        serial_number: Some(format!("{make}-SN")),
        no_serial_attested: false,
        caliber: "9mm".into(),
        firearm_type_id: 1,
        notes: Some("some notes".into()),
        accessories: None,
        barrel_length_hundredths: None,
        overall_length_hundredths: None,
        weight_tenths_oz: None,
        capacity: None,
        finish: None,
        condition: None,
        status: FirearmStatus::Active,
        estimated_value: Some(50000),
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
        nickname: None,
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

#[test]
fn scenario_1_exports_a_spreadsheet_and_photos_folder() {
    let db = TestDb::new();
    let dest = TempDir::new().unwrap();

    let f1 =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Glock"), false, None).unwrap();
    let f2 =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Sig"), false, None).unwrap();
    hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        RecordRef::Firearm(f1.id),
        &sample_png_bytes(),
        "range-day.png",
    )
    .unwrap();

    let mut progress_calls = Vec::new();
    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "test-export",
        SpreadsheetFormat::Csv,
        &firearms(&[f1.id, f2.id]),
        &mut |done, total| progress_calls.push((done, total)),
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(result.exported_firearm_count, 2);
    assert_eq!(result.exported_photo_count, 1);
    assert!(result.spreadsheet_path.exists());
    assert!(result.photos_folder_path.exists());
    assert!(!progress_calls.is_empty(), "progress must be reported for bulk export");

    let contents = std::fs::read_to_string(&result.spreadsheet_path).unwrap();
    assert!(contents.contains("Glock"));
    assert!(contents.contains("Sig"));
    assert!(contents.contains("make"), "header row must be present");

    let photo_files: Vec<_> = std::fs::read_dir(&result.photos_folder_path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(photo_files.len(), 1);
    assert!(photo_files[0].ends_with("range-day.png"));
}

#[test]
fn exports_as_xlsx_when_requested() {
    let db = TestDb::new();
    let dest = TempDir::new().unwrap();
    let f1 =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Glock"), false, None).unwrap();

    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "test-export",
        SpreadsheetFormat::Xlsx,
        &firearms(&[f1.id]),
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    assert!(result.spreadsheet_path.extension().unwrap() == "xlsx");
    assert!(result.spreadsheet_path.exists());
}

/// 001 FR-039 / contracts/spreadsheet-format.md "Physical details": plain numbers with no
/// unit text and no trailing zeros, and the condition's display name,
/// between `scheduled_coverage_amount` and `photo_filenames`.
// 001 US1-17
#[test]
fn physical_details_are_exported_as_plain_numbers_between_coverage_and_photos() {
    use hoplodex_lib::models::firearm::Condition;

    let db = TestDb::new();
    let dest = TempDir::new().unwrap();
    let created = firearm_ops::create_firearm(
        &db.conn,
        &FirearmInput {
            barrel_length_hundredths: Some(1625),
            overall_length_hundredths: Some(1800),
            weight_tenths_oz: Some(405),
            capacity: Some(15),
            finish: Some("Cerakote".into()),
            condition: Some(Condition::LikeNew),
            ..firearm_with_photo("Glock")
        },
        false,
        None,
    )
    .unwrap();

    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "physical",
        SpreadsheetFormat::Csv,
        &firearms(&[created.id]),
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let mut reader = csv::Reader::from_path(&result.spreadsheet_path).unwrap();
    let headers = reader.headers().unwrap().clone();
    let record = reader.records().next().unwrap().unwrap();
    let column = |name: &str| headers.iter().position(|h| h == name).unwrap();
    let cell = |name: &str| record.get(column(name)).unwrap();

    assert_eq!(cell("barrel_length_in"), "16.25");
    assert_eq!(cell("overall_length_in"), "18");
    assert_eq!(cell("weight_oz"), "40.5");
    assert_eq!(cell("capacity"), "15");
    assert_eq!(cell("finish"), "Cerakote");
    assert_eq!(cell("condition"), "Like new");

    let order: Vec<_> = headers.iter().collect();
    let after = column("scheduled_coverage_amount");
    assert_eq!(
        &order[after + 1..],
        [
            "barrel_length_in",
            "overall_length_in",
            "weight_oz",
            "capacity",
            "finish",
            "condition",
            "origin",
            "year_of_manufacture",
            "country_of_manufacture",
            "importer_name",
            "original_make",
            "original_model",
            "original_serial_number",
            "registered_as",
            "registration_form",
            "registration_approved",
            "registered_to",
            "mounted_on",
            "storage_location",
            "photo_filenames",
            "document_filenames"
        ]
    );
}

#[test]
fn blank_physical_details_are_exported_as_blank_cells() {
    let db = TestDb::new();
    let dest = TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Sig"), false, None).unwrap();
    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "blank",
        SpreadsheetFormat::Csv,
        &firearms(&[created.id]),
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let mut reader = csv::Reader::from_path(&result.spreadsheet_path).unwrap();
    let headers = reader.headers().unwrap().clone();
    let record = reader.records().next().unwrap().unwrap();
    for name in
        ["barrel_length_in", "overall_length_in", "weight_oz", "capacity", "finish", "condition"]
    {
        let cell = record.get(headers.iter().position(|h| h == name).unwrap()).unwrap();
        assert_eq!(cell, "", "{name}");
    }
}

#[test]
fn the_export_header_is_the_47_columns_with_cartridge_and_action_type_after_caliber() {
    let db = TestDb::new();
    let dest = TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Glock"), false, None).unwrap();
    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "header",
        SpreadsheetFormat::Csv,
        &firearms(&[created.id]),
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let mut reader = csv::Reader::from_path(&result.spreadsheet_path).unwrap();
    let headers: Vec<_> = reader.headers().unwrap().iter().map(str::to_owned).collect();
    assert_eq!(headers, hoplodex_lib::services::spreadsheet::FIREARM_COLUMNS);
    assert_eq!(headers.len(), 47);
    let caliber_at = headers.iter().position(|h| h == "caliber").unwrap();
    assert_eq!(headers[caliber_at + 1], "cartridge");
    assert_eq!(headers[caliber_at + 2], "action_type");
    assert_eq!(headers[caliber_at + 3], "firearm_type");
}

/// 005 US4-1: the four registration columns hold
/// the classification's name, the form, the approved date and "Registered
/// to"; a Suppressor exports its type with blank action, barrel length and
/// capacity; a firearm with no classification has all four blank.
#[test]
fn export_writes_the_registration_columns_and_blanks_what_a_suppressor_lacks() {
    let db = TestDb::new();
    let dest = TempDir::new().unwrap();
    let suppressor = firearm_ops::create_firearm(
        &db.conn,
        &FirearmInput {
            firearm_type_id: 5,
            registration_class_id: Some(1),
            registration_form: Some("Form 4".into()),
            registration_approved: Some("2024-03-05".into()),
            registered_to: Some("Jane Doe".into()),
            ..firearm_with_photo("Omega")
        },
        false,
        None,
    )
    .unwrap();
    let plain =
        firearm_ops::create_firearm(&db.conn, &firearm_with_photo("Glock"), false, None).unwrap();

    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "registration",
        SpreadsheetFormat::Csv,
        &firearms(&[suppressor.id, plain.id]),
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();
    let mut reader = csv::Reader::from_path(&result.spreadsheet_path).unwrap();
    let headers = reader.headers().unwrap().clone();
    let at = |name: &str| headers.iter().position(|h| h == name).unwrap();
    let rows: Vec<_> = reader.records().map(Result::unwrap).collect();

    assert_eq!(&rows[0][at("firearm_type")], "Suppressor");
    assert_eq!(&rows[0][at("registered_as")], "Suppressor");
    assert_eq!(&rows[0][at("registration_form")], "Form 4");
    assert_eq!(&rows[0][at("registration_approved")], "2024-03-05");
    assert_eq!(&rows[0][at("registered_to")], "Jane Doe");
    for blank in ["action_type", "barrel_length_in", "capacity"] {
        assert_eq!(&rows[0][at(blank)], "", "{blank}");
    }
    for blank in ["registered_as", "registration_form", "registration_approved", "registered_to"] {
        assert_eq!(&rows[1][at(blank)], "", "{blank}");
    }
}

// --- 006 US5: two tables (006 tasks.md T099) ------------------------------------------------
//
// 006 contracts/spreadsheet-format.md "Two tables", "Firearm table: new columns",
// "Accessory table: columns" and "Record ID"; 006 contracts/tauri-commands.md
// `get_export_scope` and `export_collection`. The record set an export writes
// is `ops::export_records(conn, scope, filter)` (`"all"` or `"filtered"`, the
// collection page's filter), which `ops::get_export_scope` counts.

const OPTIC: i64 = 1;
const LIGHT_OR_LASER: i64 = 2;
const UPPER: i64 = 5;
const RIFLE: i64 = 2;
const SUPPRESSOR: i64 = 5;

const FIREARM_HEADER: [&str; 47] = [
    "record_id",
    "make",
    "model",
    "nickname",
    "serial_number",
    "no_serial_attested",
    "caliber",
    "cartridge",
    "action_type",
    "firearm_type",
    "notes",
    "accessories",
    "status",
    "estimated_value",
    // 023 FR-020.
    "value_updated",
    "acquisition_type",
    "acquisition_source",
    "acquisition_date",
    "acquisition_price",
    "last_verified",
    "disposition_type",
    "disposition_recipient",
    "disposition_date",
    "disposition_price",
    "insurance_policy_name",
    "scheduled_coverage_amount",
    "barrel_length_in",
    "overall_length_in",
    "weight_oz",
    "capacity",
    "finish",
    "condition",
    "origin",
    "year_of_manufacture",
    "country_of_manufacture",
    "importer_name",
    "original_make",
    "original_model",
    "original_serial_number",
    "registered_as",
    "registration_form",
    "registration_approved",
    "registered_to",
    "mounted_on",
    "storage_location",
    "photo_filenames",
    "document_filenames",
];

const ACCESSORY_HEADER: [&str; 26] = [
    "record_id",
    "kind",
    "make",
    "model",
    "serial_number",
    "caliber",
    "cartridge",
    "notes",
    "status",
    "estimated_value",
    // 023 FR-020.
    "value_updated",
    "acquisition_type",
    "acquisition_source",
    "acquisition_date",
    "acquisition_price",
    "last_verified",
    "disposition_type",
    "disposition_recipient",
    "disposition_date",
    "disposition_price",
    "insurance_policy_name",
    "scheduled_coverage_amount",
    "mounted_on",
    "storage_location",
    "photo_filenames",
    "document_filenames",
];

fn accessory(kind: i64, make: &str, model: &str) -> AccessoryInput {
    serde_json::from_value(
        json!({ "accessoryKindId": kind, "make": make, "model": model, "status": "active" }),
    )
    .unwrap()
}

fn on(input: AccessoryInput, host: RecordRef) -> AccessoryInput {
    AccessoryInput { mounted_on: Some(host), ..input }
}

fn new_firearm(db: &TestDb, input: &FirearmInput) -> RecordRef {
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, input, false, None).unwrap().id)
}

fn new_accessory(db: &TestDb, input: &AccessoryInput) -> RecordRef {
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, input, None).unwrap().id)
}

fn firearm_on(input: FirearmInput, host: RecordRef) -> FirearmInput {
    FirearmInput { mounted_on: Some(host), ..input }
}

fn uid_of(db: &TestDb, record: RecordRef) -> String {
    db.conn
        .query_row(
            &format!("SELECT uid FROM {} WHERE id = ?1", record.table()),
            [record.id()],
            |row| row.get(0),
        )
        .unwrap()
}

fn export_all(db: &TestDb, dest: &TempDir, base: &str, format: SpreadsheetFormat) -> ExportResult {
    let records = import_export_ops::export_records(&db.conn, "all", None).unwrap();
    import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        base,
        format,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap()
}

fn export_filtered(db: &TestDb, dest: &TempDir, query: &str) -> ExportResult {
    let filter = ListFirearmsInput { query: Some(query.into()), ..Default::default() };
    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "filtered",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap()
}

fn accessory_csv_path(result: &ExportResult) -> std::path::PathBuf {
    result.accessory_spreadsheet_path.clone().expect("an accessory file was written")
}

#[test]
fn the_firearm_header_has_record_id_first_and_mounted_on_after_registered_to() {
    let db = TestDb::new();
    new_firearm(&db, &firearm_with_photo("Glock"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "header", SpreadsheetFormat::Csv);

    let table = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(table[0], FIREARM_HEADER);
    assert_eq!(hoplodex_lib::services::spreadsheet::FIREARM_COLUMNS, FIREARM_HEADER);
    let at = |name: &str| sheets::column(&table, name);
    assert_eq!(at("record_id"), 0);
    assert_eq!(at("mounted_on"), at("registered_to") + 1);
    assert_eq!(at("storage_location"), at("mounted_on") + 1);
    assert_eq!(at("photo_filenames"), at("storage_location") + 1);
}

#[test]
fn the_accessory_header_is_the_26_columns_in_order() {
    let db = TestDb::new();
    new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "header", SpreadsheetFormat::Csv);

    let table = sheets::read_csv(&accessory_csv_path(&result));
    assert_eq!(table[0], ACCESSORY_HEADER);
    assert_eq!(hoplodex_lib::services::spreadsheet::ACCESSORY_COLUMNS, ACCESSORY_HEADER);
}

/// 016 contracts/spreadsheet-format.md "Policy table: columns".
const POLICY_HEADER: [&str; 17] = [
    "record_id",
    "name",
    "policy_number",
    "insurance_company",
    "unscheduled_coverage_limit",
    "limit_per_firearm_or_accessory",
    "mounted_accessories_share_limit",
    "covers_unattached_accessories",
    "covers_every_storage_location",
    "covered_storage_locations",
    "effective_start_date",
    "effective_end_date",
    "company_contact",
    "agent_name",
    "agent_contact",
    "notes",
    "document_filenames",
];

#[test]
fn the_policy_header_is_the_forms_16_columns_then_the_documents() {
    let db = TestDb::new();
    hoplodex_lib::commands::insurance::ops::create_policy(
        &db.conn,
        &support::policy("Rider", "2020-01-01", "2099-01-01", None),
    )
    .unwrap();
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "header", SpreadsheetFormat::Csv);

    let table = sheets::read_csv(result.policy_spreadsheet_path.as_ref().unwrap());
    assert_eq!(table[0], POLICY_HEADER);
    assert_eq!(hoplodex_lib::services::spreadsheet::POLICY_COLUMNS, POLICY_HEADER);
}

#[test]
fn an_xlsx_export_is_one_workbook_with_sheets_firearms_and_accessories() {
    let db = TestDb::new();
    new_firearm(&db, &firearm_with_photo("Glock"));
    new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "book", SpreadsheetFormat::Xlsx);

    assert_eq!(result.spreadsheet_path, dest.path().join("book.xlsx"));
    assert_eq!(result.accessory_spreadsheet_path, None);
    assert_eq!((result.exported_firearm_count, result.exported_accessory_count), (1, 1));
    let sheets = sheets::read_workbook(&result.spreadsheet_path);
    let names: Vec<_> = sheets.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Firearms", "Accessories"]);
    assert_eq!(sheets[0].1[0], FIREARM_HEADER);
    assert_eq!(sheets[1].1[0], ACCESSORY_HEADER);
    assert_eq!(sheets[0].1.len(), 2);
    assert_eq!(sheets[1].1.len(), 2);
}

#[test]
fn a_csv_export_writes_the_accessory_file_beside_the_firearm_file_only_when_one_is_exported() {
    let db = TestDb::new();
    new_firearm(&db, &firearm_with_photo("Glock"));
    let dest = TempDir::new().unwrap();

    let without = export_all(&db, &dest, "plain", SpreadsheetFormat::Csv);
    assert_eq!(without.spreadsheet_path, dest.path().join("plain.csv"));
    assert_eq!(without.accessory_spreadsheet_path, None);
    assert_eq!(without.exported_accessory_count, 0);
    assert!(!dest.path().join("plain-accessories.csv").exists());

    new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let with = export_all(&db, &dest, "full", SpreadsheetFormat::Csv);
    assert_eq!(with.spreadsheet_path, dest.path().join("full.csv"));
    assert_eq!(with.accessory_spreadsheet_path, Some(dest.path().join("full-accessories.csv")));
    assert_eq!(with.exported_accessory_count, 1);
    assert!(dest.path().join("full-accessories.csv").exists());
}

#[test]
fn an_export_of_accessories_alone_still_writes_both_tables() {
    // A collection of accessories with no firearm: the firearm table is
    // written with its header only, so the pair stays recognizable.
    let db = TestDb::new();
    new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "only", SpreadsheetFormat::Csv);

    assert_eq!(result.exported_firearm_count, 0);
    assert_eq!(result.exported_accessory_count, 1);
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(firearms, vec![FIREARM_HEADER.iter().map(|c| c.to_string()).collect::<Vec<_>>()]);
}

#[test]
fn record_id_is_never_blank_and_is_the_records_own_identifier() {
    let db = TestDb::new();
    let rifle =
        new_firearm(&db, &FirearmInput { firearm_type_id: RIFLE, ..firearm_with_photo("A") });
    let handgun = new_firearm(&db, &firearm_with_photo("B"));
    let optic = new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let bare = new_accessory(&db, &accessory(OPTIC, "Leupold", "Mark 5"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "ids", SpreadsheetFormat::Csv);

    let firearms = sheets::read_csv(&result.spreadsheet_path);
    let accessories = sheets::read_csv(&accessory_csv_path(&result));
    for table in [&firearms, &accessories] {
        for row in 1..table.len() {
            let id = sheets::cell(table, row - 1, "record_id");
            assert!(hoplodex_lib::services::record_id::parse(id).is_some(), "{id:?}");
        }
    }
    let find = |table: &sheets::Table, make: &str| {
        let row = table[1..].iter().position(|r| r[sheets::column(table, "make")] == make);
        sheets::cell(table, row.expect(make), "record_id").to_owned()
    };
    assert_eq!(find(&firearms, "A"), uid_of(&db, rifle));
    assert_eq!(find(&firearms, "B"), uid_of(&db, handgun));
    let optics: Vec<_> = (0..accessories.len() - 1)
        .map(|row| sheets::cell(&accessories, row, "record_id").to_owned())
        .collect();
    assert!(optics.contains(&uid_of(&db, optic)) && optics.contains(&uid_of(&db, bare)));
}

#[test]
fn mounted_on_is_the_direct_hosts_identifier_whether_a_firearm_or_an_accessory() {
    let db = TestDb::new();
    let rifle =
        new_firearm(&db, &FirearmInput { firearm_type_id: RIFLE, ..firearm_with_photo("Rifle") });
    // A firearm on a firearm, an accessory on a firearm, an accessory on an
    // accessory, and a firearm on an accessory.
    let launcher = new_firearm(&db, &firearm_on(firearm_with_photo("Launcher"), rifle));
    let light = new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "SureFire", "X300"), launcher));
    let laser = new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "Crimson", "Laser"), light));
    let upper = new_accessory(&db, &accessory(UPPER, "Daniel", "Upper"));
    let suppressor = new_firearm(
        &db,
        &firearm_on(
            FirearmInput { firearm_type_id: SUPPRESSOR, ..firearm_with_photo("Quiet") },
            upper,
        ),
    );
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "mounts", SpreadsheetFormat::Csv);

    let firearms = sheets::read_csv(&result.spreadsheet_path);
    let accessories = sheets::read_csv(&accessory_csv_path(&result));
    let mounted_on = |table: &sheets::Table, make: &str| {
        let row = table[1..].iter().position(|r| r[sheets::column(table, "make")] == make);
        sheets::cell(table, row.expect(make), "mounted_on").to_owned()
    };
    assert_eq!(mounted_on(&firearms, "Rifle"), "");
    assert_eq!(mounted_on(&firearms, "Launcher"), uid_of(&db, rifle));
    assert_eq!(mounted_on(&firearms, "Quiet"), uid_of(&db, upper));
    assert_eq!(mounted_on(&accessories, "SureFire"), uid_of(&db, launcher));
    assert_eq!(mounted_on(&accessories, "Crimson"), uid_of(&db, light));
    assert_eq!(mounted_on(&accessories, "Daniel"), "");
    let _ = (laser, suppressor);
}

#[test]
fn accessory_photos_are_named_with_an_a_prefix_and_counted() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let optic = new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let firearm_photo = hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        rifle,
        &sample_png_bytes(),
        "range.png",
    )
    .unwrap();
    let accessory_photo = hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        optic,
        &sample_png_bytes(),
        "range.png",
    )
    .unwrap();
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "photos", SpreadsheetFormat::Csv);

    assert_eq!(result.exported_photo_count, 2);
    let mut files: Vec<_> = std::fs::read_dir(&result.photos_folder_path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    files.sort();
    let mut expected =
        vec![format!("{}_range.png", rifle.id()), format!("a{}_range.png", optic.id())];
    expected.sort();
    assert_eq!(files, expected, "photo ids {} and {}", firearm_photo.id, accessory_photo.id);
    // The cells list the names the files were given.
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    let accessories = sheets::read_csv(&accessory_csv_path(&result));
    assert_eq!(sheets::cell(&firearms, 0, "photo_filenames"), format!("{}_range.png", rifle.id()));
    assert_eq!(
        sheets::cell(&accessories, 0, "photo_filenames"),
        format!("a{}_range.png", optic.id())
    );
}

#[test]
fn an_accessory_row_holds_its_kind_policy_and_scheduled_amount() {
    use hoplodex_lib::commands::insurance::ops as insurance;
    let db = TestDb::new();
    let policy = insurance::create_policy(
        &db.conn,
        &support::policy("Home", "2020-01-01", "2099-01-01", None),
    )
    .unwrap();
    let mut input = accessory(OPTIC, "Leupold", "VX-5HD");
    input.serial_number = Some("OP-1".into());
    input.estimated_value = Some(1100);
    input.insurance_policy_id = Some(policy.id);
    input.scheduled_coverage_amount = Some(900);
    new_accessory(&db, &input);
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "row", SpreadsheetFormat::Csv);

    let table = sheets::read_csv(&accessory_csv_path(&result));
    assert_eq!(sheets::cell(&table, 0, "kind"), "Optic");
    assert_eq!(sheets::cell(&table, 0, "serial_number"), "OP-1");
    assert_eq!(sheets::cell(&table, 0, "status"), "active");
    assert_eq!(sheets::cell(&table, 0, "estimated_value"), "1100");
    assert_eq!(sheets::cell(&table, 0, "insurance_policy_name"), "Home");
    assert_eq!(sheets::cell(&table, 0, "scheduled_coverage_amount"), "900");
}

/// 006 FR-007: the free-text `accessories` column of a firearm is exported as it
/// always was, whatever accessory records exist.
#[test]
fn the_free_text_accessories_column_is_unchanged() {
    let db = TestDb::new();
    let rifle = new_firearm(
        &db,
        &FirearmInput { accessories: Some("Bipod, sling".into()), ..firearm_with_photo("Rifle") },
    );
    new_accessory(&db, &on(accessory(OPTIC, "Leupold", "VX-5HD"), rifle));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "free", SpreadsheetFormat::Csv);

    let firearms = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(sheets::cell(&firearms, 0, "accessories"), "Bipod, sling");
}

#[test]
fn the_whole_collection_export_holds_every_record_active_and_disposed() {
    let db = TestDb::new();
    new_firearm(&db, &firearm_with_photo("Active"));
    new_accessory(&db, &accessory(OPTIC, "Unmounted", "Optic"));
    let sold = new_accessory(&db, &accessory(OPTIC, "Sold", "Optic"));
    accessory_ops::dispose_accessory(
        &db.conn,
        sold.id(),
        &serde_json::from_value(json!({
            "dispositionType": "sold", "recipient": "Jane", "date": "2025-06-15", "price": 400
        }))
        .unwrap(),
    )
    .unwrap();
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "all", SpreadsheetFormat::Csv);

    assert_eq!((result.exported_firearm_count, result.exported_accessory_count), (1, 2));
}

// --- 006 US5-9: the filtered export includes everything mounted on the matches ----------

/// The `make` of every data row of a table.
fn makes(table: &sheets::Table) -> Vec<String> {
    let mut makes: Vec<_> =
        (0..table.len() - 1).map(|row| sheets::cell(table, row, "make").to_owned()).collect();
    makes.sort();
    makes
}

fn filtered_makes(result: &ExportResult) -> (Vec<String>, Vec<String>) {
    let firearms = makes(&sheets::read_csv(&result.spreadsheet_path));
    let accessories = result
        .accessory_spreadsheet_path
        .as_ref()
        .map(|path| makes(&sheets::read_csv(path)))
        .unwrap_or_default();
    (firearms, accessories)
}

fn rifle(make: &str) -> FirearmInput {
    FirearmInput { firearm_type_id: RIFLE, ..firearm_with_photo(make) }
}

// 001 US5 Edge Case: filtered export (only the matches, and what is mounted on them)
#[test]
fn a_filtered_export_holds_what_is_mounted_on_the_matches_firearm_or_accessory_but_not_the_rest() {
    let db = TestDb::new();
    let ruger = new_firearm(&db, &rifle("Ruger"));
    new_accessory(&db, &on(accessory(OPTIC, "Leupold", "VX-5HD"), ruger));
    // A firearm on the matched firearm comes along, though it doesn't match.
    new_firearm(
        &db,
        &firearm_on(
            FirearmInput { firearm_type_id: SUPPRESSOR, ..firearm_with_photo("SilencerCo") },
            ruger,
        ),
    );
    new_accessory(&db, &accessory(LIGHT_OR_LASER, "Streamlight", "Unmounted"));
    new_firearm(&db, &firearm_with_photo("Glock"));
    let dest = TempDir::new().unwrap();

    let result = export_filtered(&db, &dest, "Ruger");

    let (firearms, accessories) = filtered_makes(&result);
    assert_eq!(firearms, ["Ruger", "SilencerCo"]);
    assert_eq!(accessories, ["Leupold"], "the unmounted Light is not exported");
    assert_eq!((result.exported_firearm_count, result.exported_accessory_count), (2, 1));
}

#[test]
fn a_filtered_export_lists_the_firearms_in_the_pages_sort() {
    // 022 US3-5, FR-012: the matched firearms in the sort's order, then what
    // is mounted on them that the filter didn't match.
    let db = TestDb::new();
    let cheap = new_firearm(
        &db,
        &FirearmInput {
            model: "Cheap".into(),
            estimated_value: Some(300),
            ..firearm_with_photo("Sortco")
        },
    );
    new_firearm(
        &db,
        &FirearmInput {
            model: "Dear".into(),
            serial_number: Some("Sortco-Dear".into()),
            estimated_value: Some(2400),
            ..firearm_with_photo("Sortco")
        },
    );
    new_firearm(
        &db,
        &firearm_on(
            FirearmInput { firearm_type_id: SUPPRESSOR, ..firearm_with_photo("Quiet") },
            cheap,
        ),
    );
    let filter: ListFirearmsInput = serde_json::from_value(json!({
        "query": "Sortco",
        "sort": { "by": "estimated_value", "direction": "desc" },
    }))
    .unwrap();
    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    let dest = TempDir::new().unwrap();

    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "sorted",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let table = sheets::read_csv(&result.spreadsheet_path);
    let models: Vec<&str> =
        table[1..].iter().map(|row| row[sheets::column(&table, "model")].as_str()).collect();
    assert_eq!(models, ["Dear", "Cheap", "M"]);
}

#[test]
fn a_grouped_filtered_export_lists_the_firearms_group_by_group() {
    // 022 FR-012: grouped by type and sorted by value, the page shows
    // Handgun (Mid, Cheap) then Rifle (Dear, Unvalued); the spreadsheet too.
    let db = TestDb::new();
    for (model, firearm_type_id, estimated_value) in [
        ("Dear", RIFLE, Some(2400)),
        ("Unvalued", RIFLE, None),
        ("Cheap", 1, Some(300)),
        ("Mid", 1, Some(950)),
    ] {
        new_firearm(
            &db,
            &FirearmInput {
                model: model.into(),
                serial_number: Some(format!("Sortco-{model}")),
                firearm_type_id,
                estimated_value,
                ..firearm_with_photo("Sortco")
            },
        );
    }
    let filter: ListFirearmsInput = serde_json::from_value(json!({
        "query": "Sortco",
        "groupBy": "type",
        "sort": { "by": "estimated_value", "direction": "desc" },
    }))
    .unwrap();
    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    let dest = TempDir::new().unwrap();

    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "grouped",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let table = sheets::read_csv(&result.spreadsheet_path);
    let models: Vec<&str> =
        table[1..].iter().map(|row| row[sheets::column(&table, "model")].as_str()).collect();
    assert_eq!(models, ["Mid", "Cheap", "Dear", "Unvalued"]);
    assert_eq!((result.exported_firearm_count, result.exported_accessory_count), (4, 0));
    let scope: Value = serde_json::to_value(
        import_export_ops::get_export_scope(&db.conn, "filtered", Some(&filter)).unwrap(),
    )
    .unwrap();
    assert_eq!(scope["firearmCount"], 4);
}

#[test]
fn a_filtered_export_follows_mounts_at_every_depth() {
    let db = TestDb::new();
    let ruger = new_firearm(&db, &rifle("Ruger"));
    let launcher = new_firearm(&db, &firearm_on(firearm_with_photo("Mossberg"), ruger));
    let light = new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "SureFire", "X300"), launcher));
    new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "Crimson", "Laser"), light));
    let dest = TempDir::new().unwrap();

    let result = export_filtered(&db, &dest, "Ruger");

    let (firearms, accessories) = filtered_makes(&result);
    assert_eq!(firearms, ["Mossberg", "Ruger"]);
    assert_eq!(accessories, ["Crimson", "SureFire"]);
}

#[test]
fn a_filter_matching_a_mounted_firearm_leaves_its_host_out_but_the_row_still_names_it() {
    let db = TestDb::new();
    let ruger = new_firearm(&db, &rifle("Ruger"));
    let launcher = new_firearm(&db, &firearm_on(firearm_with_photo("Mossberg"), ruger));
    let light = new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "SureFire", "X300"), launcher));
    new_accessory(&db, &on(accessory(LIGHT_OR_LASER, "Crimson", "Laser"), light));
    let dest = TempDir::new().unwrap();

    let result = export_filtered(&db, &dest, "Mossberg");

    let (firearms, accessories) = filtered_makes(&result);
    assert_eq!(firearms, ["Mossberg"], "not the Rifle");
    assert_eq!(accessories, ["Crimson", "SureFire"]);
    let table = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(sheets::cell(&table, 0, "mounted_on"), uid_of(&db, ruger));
}

#[test]
fn get_export_scope_counts_what_an_export_writes_and_says_what_it_discloses() {
    let db = TestDb::new();
    let ruger = new_firearm(&db, &rifle("Ruger"));
    new_accessory(&db, &on(accessory(OPTIC, "Leupold", "VX-5HD"), ruger));
    new_accessory(&db, &accessory(LIGHT_OR_LASER, "Streamlight", "Unmounted"));
    new_firearm(&db, &firearm_with_photo("Glock"));

    let all = import_export_ops::get_export_scope(&db.conn, "all", None).unwrap();
    let all = serde_json::to_value(all).unwrap();
    assert_eq!(all["firearmCount"], 2);
    assert_eq!(all["accessoryCount"], 2);
    assert_eq!(all["includesAccessories"], true);
    assert_eq!(all["includesRegistration"], false);

    let filter = ListFirearmsInput { query: Some("Ruger".into()), ..Default::default() };
    let filtered =
        import_export_ops::get_export_scope(&db.conn, "filtered", Some(&filter)).unwrap();
    let filtered = serde_json::to_value(filtered).unwrap();
    assert_eq!(filtered["firearmCount"], 1);
    assert_eq!(filtered["accessoryCount"], 1);
    assert_eq!(filtered["includesAccessories"], true);
}

#[test]
fn get_export_scope_reports_no_accessories_and_the_registration_of_the_scope() {
    let db = TestDb::new();
    new_firearm(
        &db,
        &FirearmInput {
            firearm_type_id: SUPPRESSOR,
            registration_class_id: Some(1),
            ..firearm_with_photo("Omega")
        },
    );
    new_firearm(&db, &firearm_with_photo("Glock"));
    // An accessory outside the filtered scope: only the whole collection holds one.
    new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));

    let all: Value =
        serde_json::to_value(import_export_ops::get_export_scope(&db.conn, "all", None).unwrap())
            .unwrap();
    assert_eq!(all["includesRegistration"], true);
    assert_eq!(all["includesAccessories"], true);

    let filter = ListFirearmsInput { query: Some("Glock".into()), ..Default::default() };
    let filtered: Value = serde_json::to_value(
        import_export_ops::get_export_scope(&db.conn, "filtered", Some(&filter)).unwrap(),
    )
    .unwrap();
    assert_eq!(filtered["firearmCount"], 1);
    assert_eq!(filtered["accessoryCount"], 0);
    assert_eq!(filtered["includesRegistration"], false);
    assert_eq!(filtered["includesAccessories"], false);
}

// ------------------------------------------------- photo names (issue #68)

/// A photo row as an older database could hold it: any stored name, as
/// `add_photo` no longer lets in.
fn insert_photo_row(db: &TestDb, owner: RecordRef, stored_name: &str) {
    let (firearm_id, accessory_id) = owner.owner_columns();
    db.conn
        .execute(
            "INSERT INTO photos (uid, firearm_id, accessory_id, original_bytes, original_filename,
                mime_type, thumbnail_bytes, sort_order, created_at)
             VALUES (?5, ?1, ?2, ?3, ?4, 'image/png', ?3, 0, datetime('now'))",
            rusqlite::params![
                firearm_id,
                accessory_id,
                sample_png_bytes(),
                stored_name,
                support::uid()
            ],
        )
        .unwrap();
}

fn names_in(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn a_photo_added_with_a_path_in_its_name_is_stored_and_exported_as_a_basename() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let photo = hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        rifle,
        &sample_png_bytes(),
        "../../outside/../escape.png",
    )
    .unwrap();
    assert_eq!(photo.original_filename, "escape.png");
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "photos", SpreadsheetFormat::Csv);

    assert_eq!(names_in(&result.photos_folder_path), vec![format!("{}_escape.png", rifle.id())]);
    assert_eq!(names_in(dest.path()), vec!["photos.csv", "photos_documents", "photos_photos"]);
}

#[test]
fn a_photo_row_with_an_unsafe_stored_name_still_exports_inside_the_photos_folder() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let optic = new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    // Rows from before the name was checked, made through SQL.
    for name in [
        "../../outside.png",
        "sub/dir/inner.png",
        r"..\..\win.png",
        r"C:\Windows\drive.png",
        r"\\server\share\unc.png",
        "..",
        "",
        "nul\0byte.png",
    ] {
        insert_photo_row(&db, rifle, name);
    }
    insert_photo_row(&db, optic, "../accessory.png");
    let dest = TempDir::new().unwrap();
    let canary = dest.path().join("outside.png");

    let result = export_all(&db, &dest, "photos", SpreadsheetFormat::Csv);

    assert!(!canary.exists(), "nothing was written next to the photos folder");
    assert_eq!(
        names_in(dest.path()),
        vec!["photos-accessories.csv", "photos.csv", "photos_documents", "photos_photos"]
    );
    assert_eq!(result.exported_photo_count, 9);
    let id = rifle.id();
    let mut expected = vec![
        format!("{id}_outside.png"),
        format!("{id}_inner.png"),
        format!("{id}_win.png"),
        format!("{id}_drive.png"),
        format!("{id}_unc.png"),
        format!("{id}_photo.png"),
        format!("{id}_photo-2.png"),
        format!("{id}_nul_byte.png"),
        format!("a{}_accessory.png", optic.id()),
    ];
    expected.sort();
    assert_eq!(names_in(&result.photos_folder_path), expected);
    // The cell names what was written, and each name is one plain file.
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    for name in sheets::cell(&firearms, 0, "photo_filenames").split(';') {
        assert!(result.photos_folder_path.join(name).is_file(), "{name}");
    }
}

#[test]
fn two_photos_of_one_record_with_the_same_name_are_both_exported_with_a_number() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    insert_photo_row(&db, rifle, "front.png");
    insert_photo_row(&db, rifle, "other/front.png");
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "photos", SpreadsheetFormat::Csv);

    let id = rifle.id();
    assert_eq!(
        names_in(&result.photos_folder_path),
        vec![format!("{id}_front-2.png"), format!("{id}_front.png")]
    );
    assert_eq!(result.exported_photo_count, 2);
}

#[test]
fn a_photo_is_exported_with_the_extension_of_its_real_type() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    // Every row holds a PNG, whatever its stored name says.
    for name in ["front.jpg.hta", "side.JPG", "back", "top.PNG", "grip.exe"] {
        insert_photo_row(&db, rifle, name);
    }
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "photos", SpreadsheetFormat::Csv);

    let id = rifle.id();
    let mut expected = vec![
        format!("{id}_front.jpg.png"),
        format!("{id}_side.png"),
        format!("{id}_back.png"),
        format!("{id}_top.PNG"),
        format!("{id}_grip.png"),
    ];
    expected.sort();
    assert_eq!(names_in(&result.photos_folder_path), expected);
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    for name in sheets::cell(&firearms, 0, "photo_filenames").split(';') {
        assert!(result.photos_folder_path.join(name).is_file(), "{name}");
    }
}

// ---------------------------------------- one export, one set of outputs (#74)

fn export_to(
    db: &TestDb,
    dest: &TempDir,
    base: &str,
    format: SpreadsheetFormat,
    records: &ExportRecords,
) -> ExportResult {
    import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        base,
        format,
        records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap()
}

#[test]
fn exports_with_the_same_name_in_one_folder_each_get_their_own_spreadsheet_and_photos() {
    let db = TestDb::new();
    let first = new_firearm(&db, &firearm_with_photo("Glock"));
    let second = new_firearm(&db, &firearm_with_photo("Sig"));
    for (record, name) in [(first, "glock.png"), (second, "sig.png")] {
        hoplodex_lib::commands::photos::ops::add_photo(&db.conn, record, &sample_png_bytes(), name)
            .unwrap();
    }
    let dest = TempDir::new().unwrap();
    let everything = firearms(&[first.id(), second.id()]);

    let all = export_to(&db, &dest, "same-second", SpreadsheetFormat::Csv, &everything);
    let all_spreadsheet = std::fs::read(&all.spreadsheet_path).unwrap();
    let filtered =
        export_to(&db, &dest, "same-second", SpreadsheetFormat::Csv, &firearms(&[first.id()]));
    let third =
        export_to(&db, &dest, "same-second", SpreadsheetFormat::Csv, &firearms(&[second.id()]));

    assert_eq!(all.spreadsheet_path.file_name().unwrap(), "same-second.csv");
    assert_eq!(filtered.spreadsheet_path.file_name().unwrap(), "same-second-2.csv");
    assert_eq!(filtered.photos_folder_path.file_name().unwrap(), "same-second-2_photos");
    assert_eq!(third.spreadsheet_path.file_name().unwrap(), "same-second-3.csv");
    // The earlier export is exactly as it was written.
    assert_eq!(std::fs::read(&all.spreadsheet_path).unwrap(), all_spreadsheet);
    assert_eq!(
        names_in(&all.photos_folder_path),
        vec![format!("{}_glock.png", first.id()), format!("{}_sig.png", second.id())]
    );
    // Each later export holds only its own record's photo.
    assert_eq!(names_in(&filtered.photos_folder_path), vec![format!("{}_glock.png", first.id())]);
    assert_eq!(names_in(&third.photos_folder_path), vec![format!("{}_sig.png", second.id())]);
    let contents = std::fs::read_to_string(&filtered.spreadsheet_path).unwrap();
    assert!(contents.contains("Glock") && !contents.contains("Sig"));
}

#[test]
fn an_export_never_uses_a_folder_or_file_that_is_already_there() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let optic = new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
    let dest = TempDir::new().unwrap();
    // Unrelated files that happen to be where the export would write.
    let stray_folder = dest.path().join("base_photos");
    std::fs::create_dir(&stray_folder).unwrap();
    std::fs::write(stray_folder.join("keep.txt"), "mine").unwrap();
    std::fs::write(dest.path().join("base-2.csv"), "mine").unwrap();
    std::fs::write(dest.path().join("base-3-accessories.csv"), "mine").unwrap();
    let records = ExportRecords {
        firearm_ids: vec![rifle.id()],
        accessory_ids: vec![optic.id()],
        policy_ids: vec![],
        storage_location_ids: vec![],
    };

    let result = export_to(&db, &dest, "base", SpreadsheetFormat::Csv, &records);

    assert_eq!(result.spreadsheet_path.file_name().unwrap(), "base-4.csv");
    assert_eq!(accessory_csv_path(&result).file_name().unwrap(), "base-4-accessories.csv");
    assert_eq!(names_in(&stray_folder), vec!["keep.txt"]);
    assert_eq!(std::fs::read_to_string(dest.path().join("base-2.csv")).unwrap(), "mine");
    assert_eq!(
        std::fs::read_to_string(dest.path().join("base-3-accessories.csv")).unwrap(),
        "mine"
    );
    // The names it skipped left nothing behind.
    assert!(!dest.path().join("base-2_photos").exists());
    assert!(!dest.path().join("base-3_photos").exists());
    assert!(!dest.path().join("base-3.csv").exists());
}

#[test]
fn a_workbook_export_reserves_its_name_the_same_way() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let dest = TempDir::new().unwrap();

    let first = export_to(&db, &dest, "book", SpreadsheetFormat::Xlsx, &firearms(&[rifle.id()]));
    let second = export_to(&db, &dest, "book", SpreadsheetFormat::Xlsx, &firearms(&[rifle.id()]));

    assert_eq!(first.spreadsheet_path.file_name().unwrap(), "book.xlsx");
    assert_eq!(second.spreadsheet_path.file_name().unwrap(), "book-2.xlsx");
    assert!(second.photos_folder_path.is_dir());
}

#[test]
fn an_export_that_is_stopped_removes_only_what_it_made() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let dest = TempDir::new().unwrap();
    let earlier = export_to(&db, &dest, "base", SpreadsheetFormat::Csv, &firearms(&[rifle.id()]));

    let stopped = import_export_ops::export_collection_stoppable(
        &db.conn,
        dest.path(),
        "base",
        SpreadsheetFormat::Csv,
        &firearms(&[rifle.id()]),
        &mut |_, _| {},
        &|| true,
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(names_in(dest.path()), vec!["base.csv", "base_documents", "base_photos"]);
    assert!(earlier.spreadsheet_path.is_file() && earlier.photos_folder_path.is_dir());
}

/// Issue #95: a workbook cell holds at most 32,767 characters, and a record
/// with hundreds of photos once wrote `photo_filenames` past it, failing the
/// whole export. With at most 50 photos a record (001 FR-007, amended
/// 2026-10-11), even 50 names at the longest kept (120 characters) fit.
#[test]
fn a_workbook_export_holds_50_photos_with_the_longest_names() {
    let db = TestDb::new();
    let owner = new_firearm(&db, &firearm_with_photo("Glock"));
    for n in 0..50 {
        let name = format!("{n:02}{}.png", "x".repeat(114));
        assert_eq!(name.chars().count(), 120);
        hoplodex_lib::commands::photos::ops::add_photo(&db.conn, owner, &sample_png_bytes(), &name)
            .unwrap();
    }
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "book", SpreadsheetFormat::Xlsx);

    let sheets = sheets::read_workbook(&result.spreadsheet_path);
    let firearms = &sheets[0].1;
    let column = firearms[0].iter().position(|h| h == "photo_filenames").unwrap();
    let cell = &firearms[1][column];
    assert_eq!(cell.split(';').count(), 50);
    assert!(cell.chars().count() <= 32_767);
}

// ------------------------------------------------- documents (025, #291)

fn new_policy(db: &TestDb, name: &str) -> i64 {
    let input = support::policy(name, "2001-01-01", "2098-01-01", None);
    hoplodex_lib::commands::insurance::ops::create_policy(&db.conn, &input).unwrap().id
}

/// A text document, which any content is, so each can differ.
fn add_text(db: &TestDb, owner: impl Into<DocumentOwner>, content: &str, name: &str) {
    document_ops::add_document(&db.conn, owner, content.as_bytes(), name).unwrap();
}

/// A document row as an older database could hold it: any stored name.
fn insert_document_row(db: &TestDb, firearm_id: i64, stored_name: &str) {
    db.conn
        .execute(
            "INSERT INTO document_attachments
                (uid, firearm_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?1, ?2, ?3, ?4, 'text/plain', datetime('now'))",
            rusqlite::params![support::uid(), firearm_id, stored_name.as_bytes(), stored_name],
        )
        .unwrap();
}

/// The names in the `document_filenames` cell of `table`'s row whose `column`
/// is `value`.
fn listed(table: &sheets::Table, column: &str, value: &str) -> Vec<String> {
    let at = sheets::column(table, column);
    let row = table[1..].iter().position(|r| r[at] == value).expect(value);
    sheets::cell(table, row, "document_filenames")
        .split(';')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn content_of(result: &ExportResult, name: &str) -> Vec<u8> {
    std::fs::read(result.documents_folder_path.join(name)).unwrap()
}

// 025 US1-1 to US1-3, US1-9, SC-001.
#[test]
fn every_records_documents_are_written_whole_and_named_by_its_own_row() {
    for format in [SpreadsheetFormat::Csv, SpreadsheetFormat::Xlsx] {
        let db = TestDb::new();
        let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
        new_firearm(&db, &firearm_with_photo("Bare"));
        let optic = new_accessory(&db, &accessory(OPTIC, "Leupold", "VX-5HD"));
        let policy = new_policy(&db, "Rider");
        new_policy_without_documents(&db);
        add_text(&db, rifle, "bill of sale", "bill of sale.txt");
        add_text(&db, rifle, "receipt", "receipt.txt");
        add_text(&db, optic, "warranty", "warranty.txt");
        add_text(&db, DocumentOwner::Policy(policy), "declarations", "declarations.txt");
        let dest = TempDir::new().unwrap();

        let result = export_all(&db, &dest, "docs", format);

        assert_eq!(result.documents_folder_path, dest.path().join("docs_documents"));
        assert_eq!(result.exported_document_count, 4);
        let (firearms, accessories, policies) = match format {
            SpreadsheetFormat::Csv => (
                sheets::read_csv(&result.spreadsheet_path),
                sheets::read_csv(&accessory_csv_path(&result)),
                sheets::read_csv(result.policy_spreadsheet_path.as_ref().unwrap()),
            ),
            SpreadsheetFormat::Xlsx => {
                let mut tables =
                    sheets::read_workbook(&result.spreadsheet_path).into_iter().map(|(_, t)| t);
                (tables.next().unwrap(), tables.next().unwrap(), tables.next().unwrap())
            }
        };
        let of_rifle =
            [format!("{}_bill of sale.txt", rifle.id()), format!("{}_receipt.txt", rifle.id())];
        let of_optic = format!("a{}_warranty.txt", optic.id());
        let of_policy = format!("p{policy}_declarations.txt");
        assert_eq!(listed(&firearms, "make", "Rifle"), of_rifle);
        assert!(listed(&firearms, "make", "Bare").is_empty());
        assert_eq!(listed(&accessories, "make", "Leupold"), std::slice::from_ref(&of_optic));
        assert_eq!(listed(&policies, "name", "Rider"), std::slice::from_ref(&of_policy));
        assert!(listed(&policies, "name", "Empty").is_empty());
        // Last in each table (025 contracts/spreadsheet-format.md).
        for table in [&firearms, &accessories, &policies] {
            assert_eq!(table[0].last().unwrap(), "document_filenames");
        }
        assert_eq!(content_of(&result, &of_rifle[0]), b"bill of sale");
        assert_eq!(content_of(&result, &of_rifle[1]), b"receipt");
        assert_eq!(content_of(&result, &of_optic), b"warranty");
        assert_eq!(content_of(&result, &of_policy), b"declarations");
        assert_eq!(names_in(&result.documents_folder_path).len(), 4, "nothing else is written");
    }
}

fn new_policy_without_documents(db: &TestDb) {
    let input = support::policy("Empty", "1990-01-01", "1999-01-01", None);
    hoplodex_lib::commands::insurance::ops::create_policy(&db.conn, &input).unwrap();
}

// 025 US1-4: the largest document that may be attached, byte for byte.
#[test]
fn a_document_of_the_largest_allowed_size_is_exported_byte_for_byte() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    // 30 MiB (001 FR-010).
    let size = 30 * 1024 * 1024;
    let mut bytes = b"%PDF-1.4\n".to_vec();
    bytes.extend((bytes.len()..size).map(|i| (i % 251) as u8));
    document_ops::add_document(&db.conn, rifle, &bytes, "scan.pdf").unwrap();
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "largest", SpreadsheetFormat::Csv);

    let written = content_of(&result, &format!("{}_scan.pdf", rifle.id()));
    assert_eq!(written.len(), size);
    assert!(written == bytes, "the written document differs");
}

// 025 US1-5, FR-003, and the edge cases of stored names: a path, nothing, `;`.
#[test]
fn a_documents_written_name_stays_inside_the_folder_distinct_and_listable() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    for name in ["form.txt", "other/form.txt", "../../outside.txt", "", "a;b.txt"] {
        insert_document_row(&db, rifle.id(), name);
    }
    insert_photo_row(&db, rifle, "c;d.png");
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "names", SpreadsheetFormat::Csv);

    let id = rifle.id();
    let names = [
        format!("{id}_form.txt"),
        format!("{id}_form-2.txt"),
        format!("{id}_outside.txt"),
        format!("{id}_document"),
        format!("{id}_a_b.txt"),
    ];
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(listed(&firearms, "make", "Rifle"), names);
    let mut expected = names.to_vec();
    expected.sort();
    assert_eq!(names_in(&result.documents_folder_path), expected);
    assert_eq!(sheets::cell(&firearms, 0, "photo_filenames"), format!("{id}_c_d.png"));
    assert_eq!(names_in(dest.path()), vec!["names.csv", "names_documents", "names_photos"]);
}

// 025 FR-001, FR-003: a stored name is capped in characters, so a long one in
// another script can pass the 255 bytes a file name may take. It is shortened
// as it is written, keeping its extension, so the document still leaves.
#[test]
fn a_long_non_ascii_name_is_shortened_to_fit_a_file_name() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let long = format!("{}.txt", "\u{8aac}".repeat(110));
    add_text(&db, rifle, "first", &long);
    add_text(&db, rifle, "second", &long);
    insert_photo_row(&db, rifle, &format!("{}.png", "\u{5199}".repeat(110)));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "long", SpreadsheetFormat::Csv);

    let firearms = sheets::read_csv(&result.spreadsheet_path);
    let names = listed(&firearms, "make", "Rifle");
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1]);
    for name in &names {
        assert!(name.len() <= 255, "{} bytes", name.len());
        assert!(name.starts_with(&format!("{}_\u{8aac}", rifle.id())), "{name}");
        assert!(name.ends_with(".txt"), "{name}");
    }
    assert_eq!(content_of(&result, &names[0]), b"first");
    assert_eq!(content_of(&result, &names[1]), b"second");
    let photo = sheets::cell(&firearms, 0, "photo_filenames");
    assert!(photo.ends_with(".png") && result.photos_folder_path.join(photo).is_file());
}

// 025 US1-6, FR-005.
#[test]
fn a_filtered_export_holds_only_the_documents_of_the_records_it_exports() {
    let db = TestDb::new();
    let matched = new_firearm(&db, &rifle("Matched"));
    let other = new_firearm(&db, &rifle("Other"));
    let mounted = new_accessory(&db, &on(accessory(OPTIC, "Leupold", "VX-5HD"), matched));
    let loose = new_accessory(&db, &accessory(OPTIC, "Vortex", "Razor"));
    for (record, name) in
        [(matched, "m.txt"), (other, "o.txt"), (mounted, "s.txt"), (loose, "l.txt")]
    {
        add_text(&db, record, name, name);
    }
    let dest = TempDir::new().unwrap();

    let result = export_filtered(&db, &dest, "Matched");

    let mut expected = vec![format!("{}_m.txt", matched.id()), format!("a{}_s.txt", mounted.id())];
    expected.sort();
    assert_eq!(names_in(&result.documents_folder_path), expected);
    assert_eq!(result.exported_document_count, 2);
}

// 025 US1-7: the folder is made with or without documents, as the photos' is.
#[test]
fn an_export_without_documents_has_an_empty_documents_folder_and_empty_cells() {
    let db = TestDb::new();
    new_firearm(&db, &firearm_with_photo("Glock"));
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "none", SpreadsheetFormat::Csv);

    assert_eq!(result.exported_document_count, 0);
    assert!(names_in(&result.documents_folder_path).is_empty());
    let firearms = sheets::read_csv(&result.spreadsheet_path);
    assert_eq!(sheets::cell(&firearms, 0, "document_filenames"), "");
}

// 025 US1-8, FR-007: a stop is heard between two documents of one record, and
// what this export wrote goes, an earlier export's staying.
#[test]
fn a_stop_between_two_documents_removes_only_what_this_export_wrote() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    add_text(&db, rifle, "one", "one.txt");
    add_text(&db, rifle, "two", "two.txt");
    let dest = TempDir::new().unwrap();
    let earlier = export_to(&db, &dest, "base", SpreadsheetFormat::Csv, &firearms(&[rifle.id()]));
    let checks = std::cell::Cell::new(0);

    let stopped = import_export_ops::export_collection_stoppable(
        &db.conn,
        dest.path(),
        "base",
        SpreadsheetFormat::Csv,
        &firearms(&[rifle.id()]),
        &mut |_, _| {},
        // False for the record and its first document.
        &|| {
            checks.set(checks.get() + 1);
            checks.get() > 2
        },
        &Reach::Unconfined,
    )
    .unwrap_err();

    assert_eq!(stopped.code, "OPERATION_STOPPED");
    assert_eq!(checks.get(), 3, "stopped before the second document");
    assert_eq!(names_in(dest.path()), vec!["base.csv", "base_documents", "base_photos"]);
    assert_eq!(names_in(&earlier.documents_folder_path).len(), 2);
}

// 025 FR-001: a documents folder already there takes the name, untouched.
#[test]
fn an_export_never_uses_a_documents_folder_that_is_already_there() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    let dest = TempDir::new().unwrap();
    let stray = dest.path().join("base_documents");
    std::fs::create_dir(&stray).unwrap();
    std::fs::write(stray.join("keep.txt"), "mine").unwrap();

    let result = export_to(&db, &dest, "base", SpreadsheetFormat::Csv, &firearms(&[rifle.id()]));

    assert_eq!(result.documents_folder_path.file_name().unwrap(), "base-2_documents");
    assert_eq!(names_in(&stray), vec!["keep.txt"]);
    assert!(!dest.path().join("base_photos").exists(), "the skipped name left nothing");
    assert!(!dest.path().join("base.csv").exists());
}

// 025 FR-010: progress moves with each policy, which can hold documents.
#[test]
fn progress_steps_through_each_policy() {
    let db = TestDb::new();
    new_policy(&db, "Rider");
    new_policy_without_documents(&db);
    let dest = TempDir::new().unwrap();
    let records = import_export_ops::export_records(&db.conn, "all", None).unwrap();
    let mut calls = Vec::new();

    import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "progress",
        SpreadsheetFormat::Csv,
        &records,
        &mut |done, total| calls.push((done, total)),
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(calls, [(1, 2), (2, 2)]);
}

/// 025 FR-011: an exported document carries the mark the copy opened in
/// another app carries, and a photo doesn't. Linux has none.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn an_exported_document_is_marked_as_from_elsewhere() {
    let db = TestDb::new();
    let rifle = new_firearm(&db, &firearm_with_photo("Rifle"));
    add_text(&db, rifle, "plain", "note.txt");
    insert_photo_row(&db, rifle, "front.png");
    let dest = TempDir::new().unwrap();

    let result = export_all(&db, &dest, "marks", SpreadsheetFormat::Csv);

    let id = rifle.id();
    let document = result.documents_folder_path.join(format!("{id}_note.txt"));
    let photo = result.photos_folder_path.join(format!("{id}_front.png"));
    assert!(mark_of(&document).is_some(), "the document has no mark");
    assert!(mark_of(&photo).is_none(), "the photo is marked");
    assert!(mark_of(&result.spreadsheet_path).is_none(), "the spreadsheet is marked");
    assert_eq!(std::fs::read(&document).unwrap(), b"plain", "the mark is not in its bytes");
}

#[cfg(windows)]
fn mark_of(path: &std::path::Path) -> Option<String> {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    std::fs::read_to_string(stream).ok().filter(|mark| mark.contains("ZoneId=3"))
}

#[cfg(target_os = "macos")]
fn mark_of(path: &std::path::Path) -> Option<String> {
    // `xattr -p` answers with a failure when the attribute isn't there.
    let output = std::process::Command::new("/usr/bin/xattr")
        .args(["-p", "com.apple.quarantine"])
        .arg(path)
        .output()
        .unwrap();
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

// 021 US3-9, FR-012: "Current results" follows the photo filter.
#[test]
fn the_filtered_export_follows_the_photo_filter_with_what_is_mounted() {
    let db = TestDb::new();
    let photographed = new_firearm(&db, &rifle("Photographed"));
    hoplodex_lib::commands::photos::ops::add_photo(
        &db.conn,
        photographed,
        &sample_png_bytes(),
        "photo.png",
    )
    .unwrap();
    let bare = new_firearm(&db, &rifle("Bare"));
    new_accessory(&db, &on(accessory(OPTIC, "Leupold", "VX-5HD"), bare));

    let filter: ListFirearmsInput = serde_json::from_value(json!({ "photos": "without" })).unwrap();
    let counted: Value = serde_json::to_value(
        import_export_ops::get_export_scope(&db.conn, "filtered", Some(&filter)).unwrap(),
    )
    .unwrap();
    assert_eq!(counted["firearmCount"], 1);
    assert_eq!(counted["accessoryCount"], 1);
    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    assert_eq!(records.firearm_ids, [bare.id()]);

    let filter: ListFirearmsInput = serde_json::from_value(json!({ "photos": "with" })).unwrap();
    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    assert_eq!(records.firearm_ids, [photographed.id()]);
    assert!(records.accessory_ids.is_empty());
}

// 034 US3-8, FR-010: the documents choice narrows the filtered export too.
#[test]
fn a_filtered_export_follows_the_documents_choice() {
    let db = TestDb::new();
    let documented = new_firearm(&db, &firearm_with_photo("Ruger"));
    document_ops::add_document(&db.conn, documented, b"%PDF-1.4\n%%EOF\n", "receipt.pdf").unwrap();
    new_accessory(&db, &accessory(LIGHT_OR_LASER, "Streamlight", "Mounted"));
    new_firearm(&db, &firearm_with_photo("Glock"));
    let filter: ListFirearmsInput = serde_json::from_value(json!({ "documents": "with" })).unwrap();

    let records = import_export_ops::export_records(&db.conn, "filtered", Some(&filter)).unwrap();
    let dest = TempDir::new().unwrap();
    let result = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "filtered",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let (firearms, _) = filtered_makes(&result);
    assert_eq!(firearms, ["Ruger"], "only the firearm with a document");
}
