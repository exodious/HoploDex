//! 029 US1 through `ops`, against real temporary SQLCipher databases (no
//! mocks): adding and naming storage locations (029 FR-001), where a record is
//! kept and what follows its host (029 FR-004), moving many records at once and
//! undoing it (029 FR-005), deleting a location (029 FR-003), and finding records
//! by location (029 FR-006). Inputs and outputs the contract describes as JSON
//! are built and read as JSON in its camelCase names.

use crate::support;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::{ListFirearmsInput, ops as firearm_ops};
use hoplodex_lib::commands::mounts::ops as mount_ops;
use hoplodex_lib::commands::storage_locations::{LocationChange, ops};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use serde_json::{Value, json};
use support::{TestDb, firearm};

const OPTIC: i64 = 1;

fn location(db: &TestDb, name: &str) -> i64 {
    let input = StorageLocationInput { name: name.into(), notes: None };
    ops::create_storage_location(&db.conn, &input).unwrap().id
}

fn field_error(err: &CommandError, field: &str) -> String {
    assert_eq!(err.code, "VALIDATION_ERROR", "{err:?}");
    err.field_errors.as_ref().and_then(|errors| errors.get(field)).cloned().unwrap_or_default()
}

fn add_firearm(db: &TestDb, serial: &str, at: Option<i64>) -> RecordRef {
    let input = FirearmInput { storage_location_id: at, ..firearm("Ruger", "Precision", serial) };
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id)
}

fn accessory_json(model: &str, at: Option<i64>, on: Option<RecordRef>) -> AccessoryInput {
    serde_json::from_value(json!({
        "accessoryKindId": OPTIC, "make": "Make", "model": model, "status": "active",
        "storageLocationId": at, "mountedOn": on,
    }))
    .unwrap()
}

fn add_accessory(db: &TestDb, model: &str, at: Option<i64>, on: Option<RecordRef>) -> RecordRef {
    let input = accessory_json(model, at, on);
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, &input, None).unwrap().id)
}

/// Where the record is kept.
fn at(db: &TestDb, record: RecordRef) -> Option<i64> {
    match record {
        RecordRef::Firearm(id) => {
            firearm_ops::get_firearm(&db.conn, id).unwrap().storage_location_id
        }
        RecordRef::Accessory(id) => {
            accessory_ops::get_accessory(&db.conn, id).unwrap().accessory.storage_location_id
        }
    }
}

fn mount(db: &TestDb, item: RecordRef, host: Option<RecordRef>) {
    let input = serde_json::from_value(json!({ "item": item, "host": host })).unwrap();
    mount_ops::mount_record(&db.conn, &input).unwrap();
}

fn dispose(db: &TestDb, record: RecordRef) {
    let input = serde_json::from_value(json!({
        "dispositionType": "sold", "recipient": "Jane Doe", "date": "2025-06-15", "price": 100,
    }))
    .unwrap();
    match record {
        RecordRef::Firearm(id) => firearm_ops::dispose_firearm(&db.conn, id, &input).map(|_| ()),
        RecordRef::Accessory(id) => {
            accessory_ops::dispose_accessory(&db.conn, id, &input).map(|_| ())
        }
    }
    .unwrap();
}

fn mv(db: &TestDb, records: &[RecordRef], to: Option<i64>) -> Result<Value, CommandError> {
    ops::move_to_storage_location(&db.conn, records, to)
        .map(|out| serde_json::to_value(out).unwrap())
}

// --- 029 US1-1, FR-001: adding and naming ---------------------------------------------------

#[test]
fn a_location_is_added_renamed_and_listed_by_name() {
    let db = TestDb::new();
    let home = location(&db, "Home");
    let cabin = location(&db, "cabin");
    let listed = serde_json::to_value(ops::list_storage_locations(&db.conn).unwrap()).unwrap();
    let names: Vec<&str> = listed["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["cabin", "Home"]);
    assert_eq!(listed["locations"][0]["firearmCount"], 0);
    assert_eq!(listed["unassigned"]["firearmCount"], 0);

    let renamed =
        StorageLocationInput { name: "  Hunting cabin ".into(), notes: Some("  Up north ".into()) };
    let updated = ops::update_storage_location(&db.conn, cabin, &renamed).unwrap();
    assert_eq!(
        (updated.name.as_str(), updated.notes.as_deref()),
        ("Hunting cabin", Some("Up north"))
    );
    assert_eq!(ops::get_deletion_impact(&db.conn, home).unwrap().counts.total(), 0);
}

#[test]
fn a_name_is_refused_when_blank_taken_on_two_lines_or_the_lists_heading() {
    let db = TestDb::new();
    let home = location(&db, "Home");
    let try_name = |name: &str| {
        ops::create_storage_location(
            &db.conn,
            &StorageLocationInput { name: name.into(), notes: None },
        )
        .unwrap_err()
    };
    assert_eq!(field_error(&try_name("   "), "name"), "Name is required.");
    assert_eq!(
        field_error(&try_name(" HOME "), "name"),
        "A storage location with this name already exists."
    );
    assert!(field_error(&try_name("Garage\nsafe"), "name").contains("one line"));
    assert!(field_error(&try_name("no storage LOCATION"), "name").contains("No storage location"));
    assert!(field_error(&try_name(&"x".repeat(201)), "name").contains("200"));
    let too_long = StorageLocationInput { name: "Safe".into(), notes: Some("x".repeat(4_001)) };
    let err = ops::create_storage_location(&db.conn, &too_long).unwrap_err();
    assert!(field_error(&err, "notes").contains("4,000"));
    // Renaming a location to its own name in another case is fine, to another's is not.
    let same = StorageLocationInput { name: "home".into(), notes: None };
    ops::update_storage_location(&db.conn, home, &same).unwrap();
    let other = location(&db, "Safe");
    let clash = ops::update_storage_location(&db.conn, other, &same).unwrap_err();
    assert_eq!(field_error(&clash, "name"), "A storage location with this name already exists.");
}

// --- 029 US1-2, FR-004: where a record is kept ----------------------------------------------

#[test]
fn a_record_is_saved_with_its_location_and_an_unknown_one_is_a_field_error() {
    let db = TestDb::new();
    let cabin = location(&db, "Cabin");
    let gun = add_firearm(&db, "A1", Some(cabin));
    let optic = add_accessory(&db, "Scope", Some(cabin), None);
    assert_eq!((at(&db, gun), at(&db, optic)), (Some(cabin), Some(cabin)));

    let input =
        FirearmInput { storage_location_id: Some(cabin + 100), ..firearm("Ruger", "Other", "A2") };
    let err = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap_err();
    assert_eq!(field_error(&err, "storageLocationId"), "That storage location no longer exists.");
    let RecordRef::Firearm(id) = gun else { unreachable!() };
    let none = FirearmInput { storage_location_id: None, ..firearm("Ruger", "Precision", "A1") };
    assert_eq!(
        firearm_ops::update_firearm(&db.conn, id, &none, false).unwrap().storage_location_id,
        None
    );
}

#[test]
fn a_mounted_record_is_where_its_host_is_and_keeps_it_when_unmounted() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    let gun = add_firearm(&db, "A1", Some(home));
    // The input's location is ignored while the record is mounted (029 FR-004).
    let optic = add_accessory(&db, "Scope", Some(cabin), Some(gun));
    assert_eq!(at(&db, optic), Some(home));
    let light = add_accessory(&db, "Light", Some(home), Some(optic));
    // Moving the host moves everything below it, at any depth.
    assert_eq!(mv(&db, &[gun], Some(cabin)).unwrap()["mountedCount"], 2);
    assert_eq!(
        (at(&db, gun), at(&db, optic), at(&db, light)),
        (Some(cabin), Some(cabin), Some(cabin))
    );
    // Saving the host with another location does too.
    let RecordRef::Firearm(id) = gun else { unreachable!() };
    let to_home =
        FirearmInput { storage_location_id: Some(home), ..firearm("Ruger", "Precision", "A1") };
    firearm_ops::update_firearm(&db.conn, id, &to_home, false).unwrap();
    assert_eq!((at(&db, optic), at(&db, light)), (Some(home), Some(home)));
    // Unmounting writes nothing: the optic stays where it was.
    mount(&db, optic, None);
    mv(&db, &[gun], Some(cabin)).unwrap();
    assert_eq!(
        (at(&db, gun), at(&db, optic), at(&db, light)),
        (Some(cabin), Some(home), Some(home))
    );
    // Mounting it somewhere else takes the new host's place.
    mount(&db, optic, Some(gun));
    assert_eq!((at(&db, optic), at(&db, light)), (Some(cabin), Some(cabin)));
    let other = add_firearm(&db, "B1", None);
    mount(&db, optic, Some(other));
    assert_eq!((at(&db, optic), at(&db, light)), (None, None));
}

#[test]
fn a_disposed_record_keeps_its_location() {
    let db = TestDb::new();
    let cabin = location(&db, "Cabin");
    let gun = add_firearm(&db, "A1", Some(cabin));
    dispose(&db, gun);
    assert_eq!(at(&db, gun), Some(cabin));
    let RecordRef::Firearm(id) = gun else { unreachable!() };
    let reversed = serde_json::from_value(json!({ "history": "keep" })).unwrap();
    firearm_ops::reverse_disposition(&db.conn, id, &reversed).unwrap();
    assert_eq!(at(&db, gun), Some(cabin));
}

// --- 029 US1-4, US1-5, FR-005: moving many ---------------------------------------------------

#[test]
fn many_records_are_moved_to_a_location_and_the_move_is_undone() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    let a = add_firearm(&db, "A1", None);
    let b = add_firearm(&db, "B1", Some(home));
    let c = add_accessory(&db, "Sling", Some(home), None);
    let out = mv(&db, &[a, b, c, a], Some(cabin)).unwrap();
    assert_eq!(out["movedCount"], 3);
    assert_eq!(out["changes"].as_array().unwrap().len(), 3);
    assert_eq!([at(&db, a), at(&db, b), at(&db, c)], [Some(cabin); 3]);

    let changes: Vec<LocationChange> = serde_json::from_value(out["changes"].clone()).unwrap();
    let restored = ops::restore_storage_locations(&db.conn, &changes).unwrap();
    assert_eq!(restored.restored_count, 3);
    assert_eq!([at(&db, a), at(&db, b), at(&db, c)], [None, Some(home), Some(home)]);
    // To no location.
    mv(&db, &[b], None).unwrap();
    assert_eq!(at(&db, b), None);
}

#[test]
fn a_move_leaves_out_disposed_records_and_mounted_ones_whose_host_stays() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    let gun = add_firearm(&db, "A1", Some(home));
    let sold = add_firearm(&db, "S1", Some(home));
    dispose(&db, sold);
    let optic = add_accessory(&db, "Scope", None, Some(gun));
    let moving = add_firearm(&db, "M1", Some(home));
    let sling = add_accessory(&db, "Sling", None, Some(moving));
    let out = mv(&db, &[optic, sold, moving, sling], Some(cabin)).unwrap();
    assert_eq!(out["movedCount"], 2, "{out}");
    assert_eq!(out["mountedCount"], 0);
    assert_eq!(out["mountedLeftOut"], 1);
    assert_eq!(out["disposedLeftOut"], 1);
    assert_eq!((at(&db, optic), at(&db, sold), at(&db, gun)), (Some(home), Some(home), Some(home)));
    assert_eq!((at(&db, moving), at(&db, sling)), (Some(cabin), Some(cabin)));
    // Only what can't move: refused.
    let err = mv(&db, &[optic, sold], Some(cabin)).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(err.message.contains("None of the chosen records can be moved"), "{}", err.message);
    // A move names 1 to 50,000 records, and a location that exists.
    assert_eq!(mv(&db, &[], Some(cabin)).unwrap_err().code, "VALIDATION_ERROR");
    let err = mv(&db, &[gun], Some(cabin + 100)).unwrap_err();
    assert_eq!(field_error(&err, "storageLocationId"), "That storage location no longer exists.");
    assert_eq!(mv(&db, &[RecordRef::Firearm(9_999)], Some(cabin)).unwrap_err().code, "NOT_FOUND");
}

#[test]
fn an_undo_skips_a_record_that_is_mounted_now_and_follows_a_restored_host() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    let gun = add_firearm(&db, "A1", Some(home));
    let optic = add_accessory(&db, "Scope", None, Some(gun));
    let out = mv(&db, &[gun], Some(cabin)).unwrap();
    let changes: Vec<LocationChange> = serde_json::from_value(out["changes"].clone()).unwrap();
    assert_eq!(changes.len(), 2);
    mount(&db, optic, None);
    let other = add_firearm(&db, "B1", Some(cabin));
    mount(&db, optic, Some(other));
    // The optic is mounted on another firearm now: only the host is restored.
    let restored = ops::restore_storage_locations(&db.conn, &changes).unwrap();
    assert_eq!(restored.restored_count, 1);
    assert_eq!((at(&db, gun), at(&db, optic)), (Some(home), Some(cabin)));
    // A location that is gone, or a record that is, is not found.
    let gone: Vec<LocationChange> =
        vec![LocationChange { record: gun, previous: Some(cabin + 100) }];
    assert_eq!(ops::restore_storage_locations(&db.conn, &gone).unwrap_err().code, "NOT_FOUND");
}

// --- 029 US1-6, FR-003: deleting ---------------------------------------------------------------

#[test]
fn deleting_a_location_moves_its_records_to_the_chosen_place_and_loses_none() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    let gun = add_firearm(&db, "A1", Some(cabin));
    let optic = add_accessory(&db, "Scope", None, Some(gun));
    let sold = add_firearm(&db, "S1", Some(cabin));
    dispose(&db, sold);
    let impact = serde_json::to_value(ops::get_deletion_impact(&db.conn, cabin).unwrap()).unwrap();
    assert_eq!(impact["counts"], json!({ "firearms": 1, "accessories": 1 }));
    assert_eq!(impact["disposedCounts"], json!({ "firearms": 1, "accessories": 0 }));

    assert_eq!(
        ops::delete_storage_location(&db.conn, cabin, Some(cabin)).unwrap_err().code,
        "VALIDATION_ERROR"
    );
    assert_eq!(
        ops::delete_storage_location(&db.conn, cabin, Some(home + 100)).unwrap_err().code,
        "VALIDATION_ERROR"
    );
    assert_eq!(ops::delete_storage_location(&db.conn, cabin, Some(home)).unwrap().moved_count, 3);
    assert_eq!([at(&db, gun), at(&db, optic), at(&db, sold)], [Some(home); 3]);
    assert_eq!(ops::delete_storage_location(&db.conn, cabin, None).unwrap_err().code, "NOT_FOUND");

    // To no location.
    ops::delete_storage_location(&db.conn, home, None).unwrap();
    assert_eq!([at(&db, gun), at(&db, optic), at(&db, sold)], [None; 3]);
    assert!(ops::list_storage_locations(&db.conn).unwrap().locations.is_empty());
}

// --- 029 FR-006: group, filter and search -------------------------------------------------------

fn listed(db: &TestDb, extra: Value) -> Vec<(String, Vec<String>)> {
    let mut input = json!({ "includeDisposed": true });
    input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let input: ListFirearmsInput = serde_json::from_value(input).unwrap();
    firearm_ops::list_firearms(&db.conn, &input)
        .unwrap()
        .groups
        .into_iter()
        .map(|g| {
            (g.key, g.firearms.into_iter().map(|f| f.serial_number.unwrap_or_default()).collect())
        })
        .collect()
}

#[test]
fn firearms_are_grouped_filtered_and_found_by_location() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    add_firearm(&db, "H1", Some(home));
    add_firearm(&db, "C1", Some(cabin));
    add_firearm(&db, "C2", Some(cabin));
    add_firearm(&db, "N1", None);

    let groups = listed(&db, json!({ "groupBy": "storage_location" }));
    assert_eq!(
        groups,
        [
            ("Cabin".into(), vec!["C1".into(), "C2".into()]),
            ("Home".into(), vec!["H1".into()]),
            ("No storage location".into(), vec!["N1".into()]),
        ]
    );
    let serials = |extra: Value| -> Vec<String> {
        let mut all: Vec<String> = listed(&db, extra).into_iter().flat_map(|(_, s)| s).collect();
        all.sort();
        all
    };
    assert_eq!(serials(json!({ "storageLocation": { "at": cabin } })), ["C1", "C2"]);
    assert_eq!(serials(json!({ "storageLocation": "none" })), ["N1"]);
    assert_eq!(serials(json!({ "storageLocation": "any" })), ["C1", "C2", "H1", "N1"]);
    // A location's name finds its records, from one character, in any case; a
    // rename needs no re-indexing.
    assert_eq!(serials(json!({ "query": "cab" })), ["C1", "C2"]);
    assert!(serials(json!({ "query": "H" })).contains(&"H1".to_string()));
    assert_eq!(serials(json!({ "query": "HOME" })), ["H1"]);
    let renamed = StorageLocationInput { name: "Lodge".into(), notes: None };
    ops::update_storage_location(&db.conn, cabin, &renamed).unwrap();
    assert_eq!(serials(json!({ "query": "lodge" })), ["C1", "C2"]);
    assert!(serials(json!({ "query": "cabin" })).is_empty());
}

#[test]
fn accessories_are_grouped_filtered_and_found_by_location() {
    let db = TestDb::new();
    let (home, cabin) = (location(&db, "Home"), location(&db, "Cabin"));
    add_accessory(&db, "H1", Some(home), None);
    add_accessory(&db, "C1", Some(cabin), None);
    add_accessory(&db, "N1", None, None);
    let list = |extra: Value| -> Vec<(String, Vec<String>)> {
        let mut input = json!({ "includeDisposed": true });
        input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let input = serde_json::from_value(input).unwrap();
        accessory_ops::list_accessories(&db.conn, &input)
            .unwrap()
            .groups
            .into_iter()
            .map(|g| (g.key, g.accessories.into_iter().map(|a| a.model).collect()))
            .collect()
    };
    assert_eq!(
        list(json!({ "groupBy": "storage_location" })),
        [
            ("Cabin".into(), vec!["C1".into()]),
            ("Home".into(), vec!["H1".into()]),
            ("No storage location".into(), vec!["N1".into()]),
        ]
    );
    let flat = |extra: Value| -> Vec<String> {
        list(extra).into_iter().flat_map(|(_, models)| models).collect()
    };
    assert_eq!(flat(json!({ "storageLocation": { "at": home } })), ["H1"]);
    assert_eq!(flat(json!({ "storageLocation": "none" })), ["N1"]);
    assert_eq!(flat(json!({ "query": "cabin" })), ["C1"]);
}

// --- 029 US3, FR-012, FR-013: through the spreadsheet ---------------------------------------------

use crate::sheets::{self, firearm_cells, firearm_table, policy_cells, policy_table};
use hoplodex_lib::commands::import_export::{ImportResult, ImportSessionStore};

fn location_names(db: &TestDb) -> Vec<String> {
    let listed = ops::list_storage_locations(&db.conn).unwrap();
    listed.locations.into_iter().map(|l| l.location.name).collect()
}

fn import(db: &TestDb, paths: &[&std::path::Path]) -> ImportResult {
    sheets::import(&db.conn, &ImportSessionStore::new(), paths).unwrap()
}

fn locations_of_policy(db: &TestDb, name: &str) -> (Option<bool>, Vec<String>) {
    let every: Option<bool> = db
        .conn
        .query_row(
            "SELECT covers_every_storage_location FROM insurance_policies WHERE name = ?1",
            [name],
            |row| row.get(0),
        )
        .unwrap();
    let mut stmt = db
        .conn
        .prepare(
            "SELECT s.name FROM insurance_policy_storage_locations l
             JOIN insurance_policies p ON p.id = l.policy_id
             JOIN storage_locations s ON s.id = l.storage_location_id
             WHERE p.name = ?1 ORDER BY s.name",
        )
        .unwrap();
    let names = stmt.query_map([name], |row| row.get(0)).unwrap().map(|n| n.unwrap()).collect();
    (every, names)
}

#[test]
fn a_policy_row_names_its_locations_one_to_a_line_in_both_formats_and_makes_the_unknown_ones() {
    let rows = [policy_cells(
        "Cabin cover",
        &[
            ("unscheduled_coverage_limit", "5000"),
            ("limit_per_firearm_or_accessory", "1000"),
            ("mounted_accessories_share_limit", "FALSE"),
            ("covers_unattached_accessories", "TRUE"),
            ("covers_every_storage_location", "FALSE"),
            ("covered_storage_locations", "Cabin\n\n  boat SHED \ncabin"),
        ],
    )];
    let dir = tempfile::TempDir::new().unwrap();
    let csv = sheets::csv_in(dir.path(), "policies.csv", &policy_table(&rows));
    let book = dir.path().join("policies.xlsx");
    sheets::write_workbook(&book, &[("Policies", &policy_table(&rows))]);
    for path in [&csv, &book] {
        let db = TestDb::new();
        location(&db, "Boat shed");
        let result = import(&db, &[path.as_path()]);
        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert_eq!(result.imported_policy_count, 1);
        // "Boat shed" was there, in another case; "Cabin" is new and made once.
        assert_eq!(location_names(&db), ["Boat shed", "Cabin"]);
        assert_eq!(
            locations_of_policy(&db, "Cabin cover"),
            (Some(false), vec!["Boat shed".into(), "Cabin".into()])
        );
    }
}

#[test]
fn an_unscheduled_policy_row_without_where_it_applies_is_a_row_error() {
    let db = TestDb::new();
    let dir = tempfile::TempDir::new().unwrap();
    let rows = [policy_cells(
        "Blanket",
        &[
            ("unscheduled_coverage_limit", "5000"),
            ("limit_per_firearm_or_accessory", "1000"),
            ("mounted_accessories_share_limit", "FALSE"),
            ("covers_unattached_accessories", "TRUE"),
            // The helper adds "every location" unless the column is named.
            ("covers_every_storage_location", ""),
        ],
    )];
    let path = sheets::csv_in(dir.path(), "policies.csv", &policy_table(&rows));
    let result = import(&db, &[path.as_path()]);
    assert_eq!(result.imported_policy_count, 0);
    assert_eq!(
        result.row_errors[0].message,
        "covers_every_storage_location: Choose where the unscheduled coverage applies."
    );
}

#[test]
fn a_record_row_names_its_location_and_a_mounted_row_gets_its_hosts() {
    let db = TestDb::new();
    let dir = tempfile::TempDir::new().unwrap();
    let host = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c01";
    let rows = [
        firearm_cells(
            "Daniel Defense",
            "DDM4",
            "D-1",
            &[("record_id", host), ("storage_location", "  Cabin  ")],
        ),
        firearm_cells("Tikka", "T3x", "T-1", &[("storage_location", "Home")]),
        firearm_cells("Ruger", "Mini-14", "R-1", &[]),
    ];
    let path = sheets::csv_in(dir.path(), "firearms.csv", &firearm_table(&rows));
    let acc_rows =
        [sheets::accessory_cells("Optic", &[("mounted_on", host), ("storage_location", "Safe B")])];
    let acc = sheets::csv_in(dir.path(), "accessories.csv", &sheets::accessory_table(&acc_rows));
    let result = import(&db, &[path.as_path(), acc.as_path()]);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(location_names(&db), ["Cabin", "Home"]);
    let at =
        |sql: &str| -> Option<String> { db.conn.query_row(sql, [], |row| row.get(0)).unwrap() };
    let name = "(SELECT name FROM storage_locations WHERE id = storage_location_id)";
    assert_eq!(
        at(&format!("SELECT {name} FROM firearms WHERE make = 'Daniel Defense'")).as_deref(),
        Some("Cabin")
    );
    assert_eq!(
        at(&format!("SELECT {name} FROM firearms WHERE make = 'Tikka'")).as_deref(),
        Some("Home")
    );
    assert_eq!(at(&format!("SELECT {name} FROM firearms WHERE make = 'Ruger'")), None);
    // The optic is where its host is, and the row says its own cell wasn't used.
    assert_eq!(at(&format!("SELECT {name} FROM accessories")).as_deref(), Some("Cabin"));
    assert_eq!(
        result.warnings.iter().map(|w| w.message.as_str()).collect::<Vec<_>>(),
        ["storage_location: this record is mounted, so it is where its host is."]
    );
}

#[test]
fn a_mounted_row_whose_mount_fails_makes_its_own_location() {
    let db = TestDb::new();
    let dir = tempfile::TempDir::new().unwrap();
    let missing_host = "7f3c9a10-2b4d-4e6a-8c1f-5d0b3a9e7c99";
    let rows = [sheets::accessory_cells(
        "Optic",
        &[("mounted_on", missing_host), ("storage_location", "Safe B")],
    )];
    let path = sheets::csv_in(dir.path(), "accessories.csv", &sheets::accessory_table(&rows));
    let result = import(&db, &[path.as_path()]);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.warnings.len(), 1, "{:?}", result.warnings);
    assert!(result.warnings[0].message.ends_with("Imported unmounted."));
    assert_eq!(location_names(&db), ["Safe B"]);
    let place: Option<String> = db
        .conn
        .query_row(
            "SELECT (SELECT name FROM storage_locations WHERE id = storage_location_id)
             FROM accessories",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(place.as_deref(), Some("Safe B"));
}

/// 029 FR-012: sheets whose three rows each match something already kept (a
/// firearm by make, model and serial number, an accessory by its record ID, a
/// policy by name) and name locations that don't exist yet. Returns the
/// database and the import's result and store.
fn matched_rows_naming_new_locations() -> (TestDb, ImportResult, ImportSessionStore) {
    let db = TestDb::new();
    add_firearm(&db, "R-1", None);
    add_accessory(&db, "Scope", None, None);
    let accessory_uid: String =
        db.conn.query_row("SELECT uid FROM accessories", [], |row| row.get(0)).unwrap();
    let dir = tempfile::TempDir::new().unwrap();
    let first = [policy_cells("Cover", &[])];
    let first = sheets::csv_in(dir.path(), "first.csv", &policy_table(&first));
    assert_eq!(import(&db, &[first.as_path()]).imported_policy_count, 1);
    assert!(location_names(&db).is_empty());

    let firearms = [firearm_cells("Ruger", "Precision", "R-1", &[("storage_location", "Vault")])];
    let accessories = [sheets::accessory_cells(
        "Optic",
        &[("record_id", &accessory_uid), ("storage_location", "Vault")],
    )];
    let policies = [policy_cells(
        "Cover",
        &[
            ("unscheduled_coverage_limit", "5000"),
            ("limit_per_firearm_or_accessory", "1000"),
            ("mounted_accessories_share_limit", "FALSE"),
            ("covers_unattached_accessories", "TRUE"),
            ("covers_every_storage_location", "FALSE"),
            ("covered_storage_locations", "Annex\nVault"),
        ],
    )];
    let paths = [
        sheets::csv_in(dir.path(), "firearms.csv", &firearm_table(&firearms)),
        sheets::csv_in(dir.path(), "accessories.csv", &sheets::accessory_table(&accessories)),
        sheets::csv_in(dir.path(), "policies.csv", &policy_table(&policies)),
    ];
    let store = ImportSessionStore::new();
    let result = sheets::import(&db.conn, &store, &paths.each_ref().map(|p| p.as_path())).unwrap();
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.conflicts.len(), 3, "{:?}", result.conflicts);
    (db, result, store)
}

#[test]
fn a_matched_row_that_is_kept_or_skipped_leaves_the_locations_it_names_unmade() {
    use hoplodex_lib::commands::import_export::ops as import_ops;
    let (db, result, store) = matched_rows_naming_new_locations();
    // Nothing is made while the rows wait to be decided.
    assert!(location_names(&db).is_empty());
    let resolved = import_ops::resolve_import_conflicts(
        &db.conn,
        &store,
        &result.session_id,
        &[],
        Some("skip"),
    )
    .unwrap();
    assert_eq!(resolved.resolved_count, 3);
    assert!(location_names(&db).is_empty());
}

#[test]
fn a_matched_row_that_overwrites_or_is_added_makes_its_locations_once() {
    use hoplodex_lib::commands::import_export::{ConflictResolution, ops as import_ops};
    let (db, result, store) = matched_rows_naming_new_locations();
    let pick = |table: &str, action: &str| ConflictResolution {
        conflict_id: result
            .conflicts
            .iter()
            .map(|c| c.conflict_id.clone())
            .find(|id| id.contains(table))
            .unwrap(),
        action: action.into(),
        with_mounted: Vec::new(),
    };
    // The firearm and the policy overwrite theirs; the accessory is added as a new one.
    let resolutions = [
        pick("firearms", "overwrite"),
        pick("accessories", "duplicate"),
        pick("policies", "overwrite"),
    ];
    let resolved = import_ops::resolve_import_conflicts(
        &db.conn,
        &store,
        &result.session_id,
        &resolutions,
        None,
    )
    .unwrap();
    assert!(resolved.unresolved.is_empty(), "{:?}", resolved.unresolved);
    assert_eq!(location_names(&db), ["Annex", "Vault"]);
    assert_eq!(
        locations_of_policy(&db, "Cover"),
        (Some(false), vec!["Annex".into(), "Vault".into()])
    );
    let kept: Vec<Option<String>> = db
        .conn
        .prepare(
            "SELECT (SELECT name FROM storage_locations WHERE id = storage_location_id)
             FROM accessories ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|name| name.unwrap())
        .collect();
    // The original accessory is untouched; the one added is kept in the new location.
    assert_eq!(kept, [None, Some("Vault".to_string())]);
    let firearm_at: Option<String> = db
        .conn
        .query_row(
            "SELECT (SELECT name FROM storage_locations WHERE id = storage_location_id) FROM firearms",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(firearm_at.as_deref(), Some("Vault"));
}
