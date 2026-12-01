//! 027 through `ops`, against real temporary SQLCipher databases and real
//! files (no mocks): How acquired and Acquired from on both kinds of record,
//! their entry rules, search, grouping and the spreadsheet.

use crate::sheets;
use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::accessories::{AccessoryGroupBy, ListAccessoriesInput};
use hoplodex_lib::commands::entries::{SettleEntryInput, SuggestEntriesInput, ops as entry_ops};
use hoplodex_lib::commands::firearms::{GroupBy, ListFirearmsInput, ops as firearm_ops};
use hoplodex_lib::commands::import_export::ops as import_export_ops;
use hoplodex_lib::commands::import_export::{ImportResult, ImportSessionStore};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{AcquisitionType, FirearmInput};
use hoplodex_lib::services::entry_text::EntryField;
use hoplodex_lib::services::import_template::{self, TemplateLists};
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::{SpreadsheetFormat, TableKind};
use serde_json::json;
use support::TestDb;
use tempfile::TempDir;

fn firearm(serial: &str, how: Option<AcquisitionType>, from: Option<&str>) -> FirearmInput {
    FirearmInput {
        acquisition_type: how,
        acquisition_source: from.map(str::to_owned),
        ..support::firearm("Make", "Model", serial)
    }
}

fn accessory(model: &str, how: Option<AcquisitionType>, from: Option<&str>) -> AccessoryInput {
    let mut input: AccessoryInput = serde_json::from_value(json!({
        "accessoryKindId": 1, "make": "Make", "model": model, "status": "active"
    }))
    .unwrap();
    input.acquisition_type = how;
    input.acquisition_source = from.map(str::to_owned);
    input
}

fn add_firearm(db: &TestDb, input: &FirearmInput) -> i64 {
    firearm_ops::create_firearm(&db.conn, input, false, None).unwrap().id
}

fn add_accessory(db: &TestDb, input: &AccessoryInput) -> i64 {
    accessory_ops::create_accessory(&db.conn, input, None).unwrap().id
}

/// Each listed firearm group as (key, ids).
fn firearm_groups(db: &TestDb, query: &str, by: Option<GroupBy>) -> Vec<(String, Vec<i64>)> {
    let input = ListFirearmsInput {
        query: Some(query.to_owned()),
        group_by: by,
        include_disposed: true,
        ..Default::default()
    };
    firearm_ops::list_firearms(&db.conn, &input)
        .unwrap()
        .groups
        .into_iter()
        .map(|g| (g.key, g.firearms.into_iter().map(|f| f.id).collect()))
        .collect()
}

fn accessory_groups(
    db: &TestDb,
    query: &str,
    by: Option<AccessoryGroupBy>,
) -> Vec<(String, Vec<i64>)> {
    let input = ListAccessoriesInput {
        query: Some(query.to_owned()),
        group_by: by,
        include_disposed: true,
        ..Default::default()
    };
    accessory_ops::list_accessories(&db.conn, &input)
        .unwrap()
        .groups
        .into_iter()
        .map(|g| (g.key, g.accessories.into_iter().map(|a| a.id).collect()))
        .collect()
}

fn found_firearms(db: &TestDb, query: &str) -> Vec<i64> {
    firearm_groups(db, query, None).into_iter().flat_map(|(_, ids)| ids).collect()
}

fn found_accessories(db: &TestDb, query: &str) -> Vec<i64> {
    accessory_groups(db, query, None).into_iter().flat_map(|(_, ids)| ids).collect()
}

fn keys(groups: &[(String, Vec<i64>)]) -> Vec<&str> {
    groups.iter().map(|(key, _)| key.as_str()).collect()
}

// --- Record (027 US1) --------------------------------------------------------------------------

/// 027 US1-2, US1-4, US1-6, FR-001, FR-002: every choice, and none, saves,
/// reads back and clears on both kinds, with or without Acquired from.
#[test]
fn every_choice_saves_reloads_and_clears_on_both_kinds() {
    let db = TestDb::new();
    for (n, how) in AcquisitionType::ALL.into_iter().map(Some).chain([None]).enumerate() {
        let from = (n % 2 == 0).then_some("Family estate");

        let id = add_firearm(&db, &firearm(&format!("S{n}"), how, from));
        let stored = firearm_ops::get_firearm(&db.conn, id).unwrap();
        assert_eq!((stored.acquisition_type, stored.acquisition_source.as_deref()), (how, from));
        firearm_ops::update_firearm(&db.conn, id, &firearm(&format!("S{n}"), None, from), false)
            .unwrap();
        assert_eq!(firearm_ops::get_firearm(&db.conn, id).unwrap().acquisition_type, None);

        let id = add_accessory(&db, &accessory(&format!("A{n}"), how, from));
        let stored = accessory_ops::get_accessory(&db.conn, id).unwrap().accessory;
        assert_eq!((stored.acquisition_type, stored.acquisition_source.as_deref()), (how, from));
        accessory_ops::update_accessory(&db.conn, id, &accessory(&format!("A{n}"), None, from))
            .unwrap();
        let cleared = accessory_ops::get_accessory(&db.conn, id).unwrap().accessory;
        assert_eq!(cleared.acquisition_type, None);
    }
}

/// 027 contracts/tauri-commands.md: the IPC form is the stored value, and
/// another is refused as the input is read.
#[test]
fn how_acquired_is_the_stored_value_over_ipc() {
    for how in AcquisitionType::ALL {
        assert_eq!(serde_json::to_value(how).unwrap(), json!(how.as_str()));
    }
    assert!(serde_json::from_value::<AcquisitionType>(json!("borrowed")).is_err());
}

// --- Suggestions, snapping and rules (027 US3) -------------------------------------------------

fn suggestions(db: &TestDb, text: &str) -> Vec<(String, i64, bool)> {
    let input =
        SuggestEntriesInput { field: EntryField::AcquisitionSource, text: text.into(), make: None };
    entry_ops::suggest_entries(&db.conn, &input)
        .unwrap()
        .suggestions
        .into_iter()
        .map(|s| (s.value, s.use_count, s.in_catalog))
        .collect()
}

fn settled(db: &TestDb, text: &str) -> String {
    let input = SettleEntryInput { field: EntryField::AcquisitionSource, text: text.into() };
    entry_ops::settle_entry(&db.conn, &input).unwrap().value
}

/// 027 US3-1 to US3-3, FR-008: both tables' values, disposed or not, counted
/// together; variants snap; a deleted record's value is gone.
#[test]
fn acquired_from_suggests_and_snaps_across_both_kinds() {
    let db = TestDb::new();
    add_firearm(&db, &firearm("1", None, Some("Ridgeline Arms")));
    add_accessory(&db, &accessory("A", None, Some("Ridgeline Arms")));
    let only = add_accessory(&db, &accessory("B", None, Some("Gun show")));

    assert_eq!(
        suggestions(&db, ""),
        [("Ridgeline Arms".to_owned(), 2, false), ("Gun show".to_owned(), 1, false)]
    );
    assert_eq!(suggestions(&db, "ra"), [("Ridgeline Arms".to_owned(), 2, false)]);
    assert_eq!(settled(&db, "  ridgeline  arms "), "Ridgeline Arms");
    assert_eq!(settled(&db, "Ridgeline Armory"), "Ridgeline Armory");

    accessory_ops::delete_accessory(&db.conn, only, true).unwrap();
    assert!(suggestions(&db, "gun").is_empty());
}

fn source_error(result: Result<(), hoplodex_lib::commands::CommandError>) -> String {
    let error = result.expect_err("the save is refused");
    assert_eq!(error.code, "VALIDATION_ERROR");
    error.field_errors.unwrap().remove("acquisitionSource").unwrap()
}

/// 027 US3-4, FR-011: 200 characters at most and no control characters, on
/// both kinds; and a value over the other entry fields' 100 still suggests and
/// snaps.
#[test]
fn acquired_from_takes_200_characters_and_no_control_characters() {
    let db = TestDb::new();
    let long = "R".repeat(200);
    add_firearm(&db, &firearm("1", None, Some(&long)));
    assert_eq!(suggestions(&db, &long), [(long.clone(), 1, false)]);
    assert_eq!(settled(&db, &long.to_lowercase()), long);

    for (value, message) in [
        ("R".repeat(201), "Acquired from can be at most 200 characters."),
        ("Gun\tshow".to_owned(), "Acquired from can't contain control characters."),
        ("Gun\nshow".to_owned(), "Acquired from can't contain control characters."),
    ] {
        let created =
            firearm_ops::create_firearm(&db.conn, &firearm("2", None, Some(&value)), false, None);
        assert_eq!(source_error(created.map(drop)), message);
        let created =
            accessory_ops::create_accessory(&db.conn, &accessory("A", None, Some(&value)), None);
        assert_eq!(source_error(created.map(drop)), message);
    }
}

/// 027 US3-5, FR-011: a stored value with a control character stays valid
/// until that field is changed.
#[test]
fn a_stored_control_character_is_kept_until_the_field_changes() {
    let db = TestDb::new();
    let firearm_id = add_firearm(&db, &firearm("1", None, None));
    let accessory_id = add_accessory(&db, &accessory("A", None, None));
    for (table, id) in [("firearms", firearm_id), ("accessories", accessory_id)] {
        db.conn
            .execute(
                &format!("UPDATE {table} SET acquisition_source = 'Old\tshop' WHERE id = ?1"),
                [id],
            )
            .unwrap();
    }

    let how = Some(AcquisitionType::Bought);
    firearm_ops::update_firearm(&db.conn, firearm_id, &firearm("1", how, Some("Old\tshop")), false)
        .unwrap();
    accessory_ops::update_accessory(
        &db.conn,
        accessory_id,
        &accessory("A", how, Some("Old\tshop")),
    )
    .unwrap();

    let changed = firearm_ops::update_firearm(
        &db.conn,
        firearm_id,
        &firearm("1", how, Some("New\tshop")),
        false,
    );
    assert!(source_error(changed.map(drop)).contains("control characters"));
}

// --- Search and grouping (027 US4) -------------------------------------------------------------

/// 027 US4-1, US4-2, FR-012, research.md §2: both pages find a record by
/// Acquired from and by every How acquired label, long and short, and the
/// index follows an edit.
#[test]
fn both_pages_search_acquired_from_and_the_how_acquired_name() {
    let db = TestDb::new();
    let gun = add_firearm(&db, &firearm("1", None, Some("Ridgeline Arms")));
    let part = add_accessory(&db, &accessory("A", None, Some("Ridgeline Arms")));
    // Long searches use the index, one or two characters a LIKE.
    for query in ["ridgeline", "dge", "Ri"] {
        assert_eq!(found_firearms(&db, query), [gun], "{query}");
        assert_eq!(found_accessories(&db, query), [part], "{query}");
    }

    for how in AcquisitionType::ALL {
        firearm_ops::update_firearm(&db.conn, gun, &firearm("1", Some(how), None), false).unwrap();
        accessory_ops::update_accessory(&db.conn, part, &accessory("A", Some(how), None)).unwrap();
        let label = how.label();
        assert_eq!(found_firearms(&db, label), [gun], "{label}");
        assert_eq!(found_accessories(&db, label), [part], "{label}");
    }
    // The edits took the earlier values out of the indexes.
    for query in ["ridgeline", "Inherit", "Built"] {
        assert!(found_firearms(&db, query).is_empty(), "{query}");
        assert!(found_accessories(&db, query).is_empty(), "{query}");
    }
    // A short search reads the label too ("Gift" is stored as `gifted`).
    firearm_ops::update_firearm(
        &db.conn,
        gun,
        &firearm("1", Some(AcquisitionType::Gifted), None),
        false,
    )
    .unwrap();
    accessory_ops::update_accessory(
        &db.conn,
        part,
        &accessory("A", Some(AcquisitionType::Gifted), None),
    )
    .unwrap();
    assert_eq!(found_firearms(&db, "ft"), [gun]);
    assert_eq!(found_accessories(&db, "ft"), [part]);
}

/// 027 US4-4, US4-5, FR-013: How acquired groups in the list's order and
/// Acquired from by recorded text, each with "Unspecified" last, on both
/// pages.
#[test]
fn both_pages_group_by_how_acquired_and_by_acquired_from() {
    let db = TestDb::new();
    let rows = [
        (Some(AcquisitionType::Other), Some("Zed Surplus")),
        (None, None),
        (Some(AcquisitionType::Gifted), Some("Dana")),
        (Some(AcquisitionType::Bought), Some("Ridgeline Arms")),
        (Some(AcquisitionType::Inherited), Some("Dana")),
        (Some(AcquisitionType::Built), None),
        (Some(AcquisitionType::Traded), Some("Ridgeline Arms")),
    ];
    for (n, (how, from)) in rows.into_iter().enumerate() {
        add_firearm(&db, &firearm(&n.to_string(), how, from));
        add_accessory(&db, &accessory(&n.to_string(), how, from));
    }

    let how = ["Bought", "Traded", "Gift", "Inherited", "Built", "Other", "Unspecified"];
    assert_eq!(keys(&firearm_groups(&db, "", Some(GroupBy::AcquisitionType))), how);
    assert_eq!(keys(&accessory_groups(&db, "", Some(AccessoryGroupBy::AcquisitionType))), how);

    let from = ["Dana", "Ridgeline Arms", "Zed Surplus", "Unspecified"];
    let firearms = firearm_groups(&db, "", Some(GroupBy::AcquisitionSource));
    assert_eq!(keys(&firearms), from);
    assert_eq!(firearms.iter().map(|g| g.1.len()).collect::<Vec<_>>(), [2, 2, 1, 2]);
    let accessories = accessory_groups(&db, "", Some(AccessoryGroupBy::AcquisitionSource));
    assert_eq!(keys(&accessories), from);
    assert_eq!(accessories.iter().map(|g| g.1.len()).collect::<Vec<_>>(), [2, 2, 1, 2]);
}

// --- The spreadsheet (027 US5) -----------------------------------------------------------------

fn import(db: &TestDb, paths: &[&std::path::Path]) -> ImportResult {
    sheets::import(&db.conn, &ImportSessionStore::default(), paths).unwrap()
}

/// Every record's (How acquired, Acquired from), by table, in a fixed order.
fn acquisitions(db: &TestDb, table: &str) -> Vec<(Option<String>, Option<String>)> {
    db.conn
        .prepare(&format!("SELECT acquisition_type, acquisition_source FROM {table} ORDER BY uid"))
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

/// 027 US5-1, SC-003: an export imported into an empty database keeps every
/// choice and every source.
#[test]
fn an_export_round_trips_how_acquired_and_acquired_from() {
    let db = TestDb::new();
    for (n, how) in AcquisitionType::ALL.into_iter().map(Some).chain([None]).enumerate() {
        let from = (n % 3 != 0).then(|| format!("Source {n}"));
        add_firearm(&db, &firearm(&n.to_string(), how, from.as_deref()));
        add_accessory(&db, &accessory(&n.to_string(), how, from.as_deref()));
    }
    let dest = TempDir::new().unwrap();
    let records = import_export_ops::export_records(&db.conn, "all", None).unwrap();
    let exported = import_export_ops::export_collection(
        &db.conn,
        dest.path(),
        "roundtrip",
        SpreadsheetFormat::Xlsx,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap();

    let copy = TestDb::new();
    let result = import(&copy, &[std::path::Path::new(&exported.spreadsheet_path)]);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert!(result.snapped_values.is_empty(), "{:?}", result.snapped_values);
    for table in ["firearms", "accessories"] {
        assert_eq!(acquisitions(&copy, table), acquisitions(&db, table), "{table}");
    }
}

/// 027 US5-2, US5-3, FR-016, FR-017: a sheet without the column imports with
/// How acquired blank; a stored value or the shown name is read in any letter
/// case; another value fails its row.
#[test]
fn import_reads_how_acquired_in_any_case_and_refuses_another_value() {
    let db = TestDb::new();
    let dir = TempDir::new().unwrap();
    let old = sheets::without_columns(
        &sheets::firearm_table(&[sheets::firearm_cells(
            "Old",
            "Export",
            "O1",
            &[("acquisition_source", "Gun show")],
        )]),
        &["acquisition_type"],
    );
    let result = import(&db, &[&sheets::csv_in(dir.path(), "old.csv", &old)]);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(acquisitions(&db, "firearms"), [(None, Some("Gun show".to_owned()))]);

    let firearms = sheets::firearm_table(&[
        sheets::firearm_cells("A", "B", "C1", &[("acquisition_type", "INHERITED")]),
        sheets::firearm_cells("A", "B", "C2", &[("acquisition_type", "borrowed")]),
    ]);
    let accessories = sheets::accessory_table(&[
        sheets::accessory_cells("Optic", &[("acquisition_type", "Gifted")]),
        sheets::accessory_cells("Optic", &[("acquisition_type", "Gift")]),
        sheets::accessory_cells("Optic", &[("acquisition_type", "gift")]),
    ]);
    let result = import(
        &db,
        &[
            &sheets::csv_in(dir.path(), "firearms.csv", &firearms),
            &sheets::csv_in(dir.path(), "accessories.csv", &accessories),
        ],
    );
    assert_eq!(result.imported_count, 4);
    assert_eq!(result.row_errors.len(), 1, "{:?}", result.row_errors);
    assert_eq!(
        sheets::messages_for(&result.row_errors, "firearms", 2),
        ["acquisition_type must be bought, traded, gifted, inherited, built or other, not \
          \"borrowed\"."]
    );
    assert_eq!(acquisitions(&db, "accessories"), vec![(Some("gifted".to_owned()), None); 3]);
}

/// 027 US5-4, FR-009, FR-011: variants snap to a value on record, else to the
/// sheets' majority spelling across both tables, and each change is reported;
/// a control character fails its row.
#[test]
fn import_snaps_acquired_from_and_reports_each_change() {
    let db = TestDb::new();
    add_firearm(&db, &firearm("0", None, Some("Ridgeline Arms")));
    let dir = TempDir::new().unwrap();
    let row = |serial: &str, from: &str| {
        sheets::firearm_cells("A", "B", serial, &[("acquisition_source", from)])
    };
    let part = |from: &str| sheets::accessory_cells("Optic", &[("acquisition_source", from)]);
    let firearms = sheets::firearm_table(&[
        row("1", "ridgeline  arms"),
        row("2", "gun show"),
        row("3", "Gun\tshow"),
    ]);
    let accessories = sheets::accessory_table(&[part("Gun Show"), part("Gun Show")]);
    let result = import(
        &db,
        &[
            &sheets::csv_in(dir.path(), "firearms.csv", &firearms),
            &sheets::csv_in(dir.path(), "accessories.csv", &accessories),
        ],
    );

    assert_eq!(
        sheets::messages_for(&result.row_errors, "firearms", 3),
        ["acquisition_source: Acquired from can't contain control characters."]
    );
    let changes: Vec<serde_json::Value> =
        result.snapped_values.iter().map(|v| serde_json::to_value(v).unwrap()).collect();
    assert_eq!(
        changes,
        [
            json!({ "table": "firearms", "row": 1, "field": "acquisitionSource",
                    "sheetValue": "ridgeline  arms", "recordedValue": "Ridgeline Arms" }),
            json!({ "table": "firearms", "row": 2, "field": "acquisitionSource",
                    "sheetValue": "gun show", "recordedValue": "Gun Show" }),
        ]
    );
}

/// 027 US5-5, FR-017: both record sheets of the blank spreadsheet have the
/// column just before `acquisition_source`, with a hint listing its values.
#[test]
fn the_blank_spreadsheet_has_how_acquired_with_its_values() {
    let db = TestDb::new();
    let lists = TemplateLists::read(&db.conn).unwrap();
    for table in [TableKind::Firearms, TableKind::Accessories] {
        let columns = import_template::columns(table);
        let at = columns.iter().position(|c| *c == "acquisition_type").unwrap();
        assert_eq!(columns[at + 1], "acquisition_source");
        assert_eq!(
            import_template::note(table, "acquisition_type", &lists).unwrap(),
            "Optional. How it was acquired. One of: bought, traded, gifted, inherited, built, \
             other."
        );
    }
}

/// 027 FR-011: the backend itself trims Acquired from and stores a blank one
/// as none, on both kinds.
#[test]
fn the_backend_trims_acquired_from_and_stores_blank_as_none() {
    let db = TestDb::new();
    for (n, (typed, stored)) in
        [("  Gun show  ", Some("Gun show")), ("   ", None)].into_iter().enumerate()
    {
        let id = add_firearm(&db, &firearm(&format!("S{n}"), None, Some(typed)));
        let saved = firearm_ops::get_firearm(&db.conn, id).unwrap();
        assert_eq!(saved.acquisition_source.as_deref(), stored);
        let id = add_accessory(&db, &accessory(&format!("A{n}"), None, Some(typed)));
        let saved = accessory_ops::get_accessory(&db.conn, id).unwrap().accessory;
        assert_eq!(saved.acquisition_source.as_deref(), stored);
    }
}

/// 027 FR-008, FR-011: a saved value with a control character (possible in a
/// database from before 027) is neither suggested nor snapped to, so a clean
/// spelling of it still saves and imports.
#[test]
fn a_saved_control_character_is_never_offered_or_snapped_to() {
    let db = TestDb::new();
    let id = add_firearm(&db, &firearm("1", None, None));
    db.conn
        .execute("UPDATE firearms SET acquisition_source = 'Gun\tshow' WHERE id = ?1", [id])
        .unwrap();

    assert!(suggestions(&db, "").is_empty());
    assert_eq!(settled(&db, "Gun show"), "Gun show");

    let dir = TempDir::new().unwrap();
    let table = sheets::firearm_table(&[sheets::firearm_cells(
        "A",
        "B",
        "C1",
        &[("acquisition_source", "Gun show")],
    )]);
    let result = import(&db, &[&sheets::csv_in(dir.path(), "clean.csv", &table)]);
    assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
    assert_eq!(result.imported_count, 1);
}
