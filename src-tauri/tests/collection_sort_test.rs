//! 022's sort, through `ops::list_firearms` and `ops::list_accessories` on a
//! real temporary SQLCipher database (no mocks, per the constitution): each
//! field in both directions, missing values last, $0, ties, groups, search,
//! disposed records and the `sortValue` each summary carries (022 US1 to
//! US5, FR-001 to FR-006, FR-011, FR-013).
//!
//! Inputs and outputs are the contract's JSON (022 contracts/tauri-commands.md).

use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::{DisposeInput, ListFirearmsInput, ops};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{DispositionType, FirearmInput};
use rusqlite::named_params;
use serde_json::{Value, json};
use support::TestDb;

/// A firearm named `make model`, its other fields set by `with`.
fn add(db: &TestDb, make: &str, model: &str, with: impl FnOnce(&mut FirearmInput)) -> i64 {
    let mut input = support::firearm(make, model, &format!("{make}-{model}"));
    with(&mut input);
    ops::create_firearm(&db.conn, &input, true, None).unwrap().id
}

fn valued(db: &TestDb, make: &str, model: &str, value: Option<i64>) -> i64 {
    add(db, make, model, |f| f.estimated_value = value)
}

/// Sets when the record was added and last changed: the tests run inside one
/// second, and `datetime('now')` is what the app writes.
fn stamp(db: &TestDb, table: &str, id: i64, created: &str, updated: &str) {
    db.conn
        .execute(
            &format!(
                "UPDATE {table} SET created_at = :created, updated_at = :updated WHERE id = :id"
            ),
            named_params! { ":created": created, ":updated": updated, ":id": id },
        )
        .unwrap();
}

/// `list_firearms` for the contract's input, as the frontend receives it.
fn list(db: &TestDb, input: Value) -> Value {
    let input: ListFirearmsInput = serde_json::from_value(input).unwrap();
    serde_json::to_value(ops::list_firearms(&db.conn, &input).unwrap()).unwrap()
}

fn sorted(by: &str, direction: &str) -> Value {
    json!({ "sort": { "by": by, "direction": direction } })
}

/// Every summary, group by group, in order.
fn rows(output: &Value) -> Vec<Value> {
    output["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["firearms"].as_array().unwrap().clone())
        .collect()
}

/// "Make Model" of each firearm, in order.
fn names(output: &Value) -> Vec<String> {
    rows(output)
        .iter()
        .map(|f| format!("{} {}", f["make"].as_str().unwrap(), f["model"].as_str().unwrap()))
        .collect()
}

fn order(db: &TestDb, input: Value) -> Vec<String> {
    names(&list(db, input))
}

#[test]
fn est_value_lists_highest_first_and_the_unvalued_last_both_ways() {
    // 022 US1-1, US1-2, FR-003
    let db = TestDb::new();
    valued(&db, "A", "3200", Some(3200));
    valued(&db, "B", "450", Some(450));
    valued(&db, "C", "1300", Some(1300));
    valued(&db, "D", "none", None);
    valued(&db, "E", "350", Some(350));

    assert_eq!(
        order(&db, sorted("estimated_value", "desc")),
        ["A 3200", "C 1300", "B 450", "E 350", "D none"]
    );
    assert_eq!(
        order(&db, sorted("estimated_value", "asc")),
        ["E 350", "B 450", "C 1300", "A 3200", "D none"]
    );
}

#[test]
fn ties_go_by_make_then_model_then_the_order_added_in_both_directions() {
    // 022 US1-3, FR-004, SC-005
    let db = TestDb::new();
    valued(&db, "Ruger", "SR9", Some(500));
    valued(&db, "Colt", "Python", Some(500));
    valued(&db, "Colt", "Anaconda", Some(500));
    valued(&db, "Zastava", "M70", Some(900));
    // The same make and model and value twice: the first added comes first.
    let first = add(&db, "Glock", "19", |f| {
        f.estimated_value = Some(500);
        f.serial_number = Some("G-1".into());
    });
    let second = add(&db, "Glock", "19", |f| {
        f.estimated_value = Some(500);
        f.serial_number = Some("G-2".into());
    });

    let expected_ties = ["Colt Anaconda", "Colt Python", "Glock 19", "Glock 19", "Ruger SR9"];
    let desc = order(&db, sorted("estimated_value", "desc"));
    assert_eq!(desc[0], "Zastava M70");
    assert_eq!(desc[1..], expected_ties);
    let asc = order(&db, sorted("estimated_value", "asc"));
    assert_eq!(asc[..5], expected_ties);
    assert_eq!(asc[5], "Zastava M70");

    let ids: Vec<i64> = rows(&list(&db, sorted("estimated_value", "desc")))
        .iter()
        .filter(|f| f["make"] == "Glock")
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, [first, second]);
}

#[test]
fn no_sort_is_make_then_model_as_before() {
    // 022 FR-001 (the default), 022 US4-1
    let db = TestDb::new();
    valued(&db, "Smith & Wesson", "686", Some(950));
    valued(&db, "Colt", "Python", Some(3200));
    valued(&db, "Colt", "M1911A1", None);

    let expected = ["Colt M1911A1", "Colt Python", "Smith & Wesson 686"];
    assert_eq!(order(&db, json!({})), expected);
    assert_eq!(order(&db, sorted("make_model", "asc")), expected);
}

#[test]
fn make_and_model_z_to_a_keeps_same_named_firearms_in_the_order_added() {
    // 022 US4-2, FR-004
    let db = TestDb::new();
    valued(&db, "Colt", "Python", None);
    let first = add(&db, "Glock", "19", |f| f.serial_number = Some("G-1".into()));
    let second = add(&db, "Glock", "19", |f| f.serial_number = Some("G-2".into()));
    valued(&db, "Colt", "Anaconda", None);

    let output = list(&db, sorted("make_model", "desc"));
    assert_eq!(names(&output), ["Glock 19", "Glock 19", "Colt Python", "Colt Anaconda"]);
    let ids: Vec<i64> = rows(&output)[..2].iter().map(|f| f["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [first, second]);
}

#[test]
fn date_acquired_sorts_by_calendar_both_ways_and_carries_the_date() {
    // 022 US2-1, FR-003, FR-005, FR-011
    let db = TestDb::new();
    add(&db, "A", "2019", |f| f.acquisition_date = Some("2019-03-02".into()));
    add(&db, "B", "2024", |f| f.acquisition_date = Some("2024-11-15".into()));
    add(&db, "C", "2021", |f| f.acquisition_date = Some("2021-06-30".into()));
    add(&db, "D", "none", |_| {});

    let output = list(&db, sorted("acquisition_date", "desc"));
    assert_eq!(names(&output), ["B 2024", "C 2021", "A 2019", "D none"]);
    assert_eq!(rows(&output)[0]["sortValue"], "2024-11-15");
    assert!(rows(&output)[3].get("sortValue").is_none(), "no date, no value: {output}");
    assert_eq!(
        order(&db, sorted("acquisition_date", "asc")),
        ["A 2019", "C 2021", "B 2024", "D none"]
    );
}

#[test]
fn a_blank_stored_acquisition_date_counts_as_none() {
    // 022 research.md §2: only a hand-made call could store one.
    let db = TestDb::new();
    let blank = add(&db, "Blank", "Date", |_| {});
    db.conn
        .execute(
            "UPDATE firearms SET acquisition_date = ' ' WHERE id = :id",
            named_params! { ":id": blank },
        )
        .unwrap();
    add(&db, "Dated", "2020", |f| f.acquisition_date = Some("2020-01-01".into()));

    assert_eq!(order(&db, sorted("acquisition_date", "asc")), ["Dated 2020", "Blank Date"]);
}

#[test]
fn price_paid_counts_zero_as_a_price_and_carries_a_number() {
    // 022 US2-2, FR-003
    let db = TestDb::new();
    add(&db, "A", "1100", |f| f.acquisition_price = Some(1100));
    add(&db, "B", "0", |f| f.acquisition_price = Some(0));
    add(&db, "C", "640", |f| f.acquisition_price = Some(640));
    add(&db, "D", "none", |_| {});

    let output = list(&db, sorted("acquisition_price", "desc"));
    assert_eq!(names(&output), ["A 1100", "C 640", "B 0", "D none"]);
    assert_eq!(rows(&output)[0]["sortValue"], 1100);
    assert_eq!(rows(&output)[2]["sortValue"], 0);
    assert_eq!(
        order(&db, sorted("acquisition_price", "asc")),
        ["B 0", "C 640", "A 1100", "D none"]
    );
}

#[test]
fn date_added_and_last_changed_follow_the_moment_and_an_edit_moves_only_last_changed() {
    // 022 US2-3, US2-4, FR-005
    let db = TestDb::new();
    let first = add(&db, "First", "Added", |_| {});
    let second = add(&db, "Second", "Added", |_| {});
    let third = add(&db, "Third", "Added", |_| {});
    stamp(&db, "firearms", first, "2025-01-01 08:00:00", "2025-01-01 08:00:00");
    stamp(&db, "firearms", second, "2025-01-01 08:00:01", "2025-01-01 08:00:01");
    stamp(&db, "firearms", third, "2025-01-02 07:00:00", "2025-01-02 07:00:00");

    let added = list(&db, sorted("created_at", "desc"));
    assert_eq!(names(&added), ["Third Added", "Second Added", "First Added"]);
    assert_eq!(rows(&added)[0]["sortValue"], "2025-01-02 07:00:00");

    let mut edited = support::firearm("First", "Added", "First-Added");
    edited.notes = Some("Cleaned".into());
    ops::update_firearm(&db.conn, first, &edited, true).unwrap();

    assert_eq!(order(&db, sorted("updated_at", "desc"))[0], "First Added");
    assert_eq!(order(&db, sorted("created_at", "desc"))[2], "First Added");
    assert_eq!(order(&db, sorted("created_at", "asc"))[0], "First Added");
}

#[test]
fn firearms_added_in_the_same_second_go_by_make_and_model() {
    // 022 US2-5, FR-004
    let db = TestDb::new();
    let later = add(&db, "Zeta", "Later", |_| {});
    let ruger = add(&db, "Ruger", "Mark IV", |_| {});
    let colt = add(&db, "Colt", "Python", |_| {});
    stamp(&db, "firearms", later, "2025-03-01 10:00:05", "2025-03-01 10:00:05");
    stamp(&db, "firearms", ruger, "2025-03-01 10:00:00", "2025-03-01 10:00:00");
    stamp(&db, "firearms", colt, "2025-03-01 10:00:00", "2025-03-01 10:00:00");

    assert_eq!(
        order(&db, sorted("created_at", "desc")),
        ["Zeta Later", "Colt Python", "Ruger Mark IV"]
    );
}

#[test]
fn year_of_manufacture_sorts_both_ways_with_none_last() {
    // 022 US2-6
    let db = TestDb::new();
    add(&db, "A", "1943", |f| f.year_of_manufacture = Some(1943));
    add(&db, "B", "1978", |f| f.year_of_manufacture = Some(1978));
    add(&db, "C", "2024", |f| f.year_of_manufacture = Some(2024));
    add(&db, "D", "none", |_| {});

    let output = list(&db, sorted("year_of_manufacture", "desc"));
    assert_eq!(names(&output), ["C 2024", "B 1978", "A 1943", "D none"]);
    assert_eq!(rows(&output)[1]["sortValue"], 1978);
    assert_eq!(
        order(&db, sorted("year_of_manufacture", "asc")),
        ["A 1943", "B 1978", "C 2024", "D none"]
    );
}

#[test]
fn make_and_model_and_est_value_carry_no_sort_value() {
    // 022 FR-011: the list already shows them.
    let db = TestDb::new();
    add(&db, "Colt", "Python", |f| {
        f.estimated_value = Some(3200);
        f.acquisition_price = Some(2800);
    });

    for input in [json!({}), sorted("make_model", "desc"), sorted("estimated_value", "desc")] {
        let output = list(&db, input);
        assert!(rows(&output)[0].get("sortValue").is_none(), "{output}");
    }
}

#[test]
fn the_sort_applies_within_each_group_and_the_groups_keep_their_order() {
    // 022 US3-1, FR-006
    let db = TestDb::new();
    add(&db, "Colt", "Python", |f| f.estimated_value = Some(3200));
    add(&db, "Glock", "19", |f| f.estimated_value = Some(550));
    add(&db, "Ruger", "10/22", |f| {
        f.firearm_type_id = 2;
        f.estimated_value = Some(350);
    });
    add(&db, "Winchester", "Model 70", |f| {
        f.firearm_type_id = 2;
        f.estimated_value = Some(1300);
    });
    add(&db, "Remington", "870", |f| {
        f.firearm_type_id = 3;
        f.estimated_value = Some(450);
    });

    let mut input = sorted("estimated_value", "asc");
    input["groupBy"] = json!("type");
    let output = list(&db, input);
    let groups: Vec<(String, Vec<String>)> = output["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            let names = g["firearms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| f["make"].as_str().unwrap().to_owned())
                .collect();
            (g["key"].as_str().unwrap().to_owned(), names)
        })
        .collect();
    assert_eq!(
        groups,
        [
            ("Handgun".to_owned(), vec!["Glock".to_owned(), "Colt".to_owned()]),
            ("Rifle".to_owned(), vec!["Ruger".to_owned(), "Winchester".to_owned()]),
            ("Shotgun".to_owned(), vec!["Remington".to_owned()]),
        ]
    );
}

#[test]
fn search_results_follow_the_sort() {
    // 022 US3-2, FR-006
    let db = TestDb::new();
    add(&db, "Colt", "Python", |f| f.acquisition_date = Some("2023-05-20".into()));
    add(&db, "Colt", "M1911A1", |f| f.acquisition_date = Some("2019-03-02".into()));
    add(&db, "Glock", "19", |f| f.acquisition_date = Some("2024-11-15".into()));

    let mut input = sorted("acquisition_date", "desc");
    input["query"] = json!("Colt");
    assert_eq!(order(&db, input.clone()), ["Colt Python", "Colt M1911A1"]);
    // A one- or two-character search is matched another way (001 FR-013 as amended).
    input["query"] = json!("Co");
    assert_eq!(order(&db, input), ["Colt Python", "Colt M1911A1"]);
}

#[test]
fn a_disposed_firearm_shown_sits_among_the_active_ones_by_its_value() {
    // 022 US3-3, FR-006
    let db = TestDb::new();
    valued(&db, "Ruger", "10/22", Some(3200));
    valued(&db, "Colt", "Python", Some(350));
    let sold = valued(&db, "Mossberg", "500", Some(1000));
    ops::dispose_firearm(
        &db.conn,
        sold,
        &DisposeInput {
            disposition_type: DispositionType::Sold,
            recipient: "Jane".into(),
            date: "2025-01-01".into(),
            price: 300,
            with_mounted: Vec::new(),
        },
    )
    .unwrap();

    let mut input = sorted("estimated_value", "desc");
    input["includeDisposed"] = json!(true);
    assert_eq!(order(&db, input), ["Ruger 10/22", "Mossberg 500", "Colt Python"]);
}

#[test]
fn a_sort_outside_the_contract_is_refused() {
    // 022 contracts/tauri-commands.md: serde refuses it, as any malformed input.
    for input in [
        json!({ "sort": { "by": "nickname", "direction": "desc" } }),
        json!({ "sort": { "by": "estimated_value", "direction": "down" } }),
        json!({ "sort": { "by": "estimated_value" } }),
    ] {
        assert!(serde_json::from_value::<ListFirearmsInput>(input.clone()).is_err(), "{input}");
    }
}

// ---------------------------------------------------------------- accessories

const OPTIC: i64 = 1;
const MAGAZINE: i64 = 3;

fn accessory(db: &TestDb, kind: i64, make: &str, model: &str, more: Value) -> i64 {
    let mut input =
        json!({ "accessoryKindId": kind, "make": make, "model": model, "status": "active" });
    input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let input: AccessoryInput = serde_json::from_value(input).unwrap();
    accessory_ops::create_accessory(&db.conn, &input, None).unwrap().id
}

fn list_accessories(db: &TestDb, input: Value) -> Result<Value, String> {
    accessory_ops::list_accessories(&db.conn, &serde_json::from_value(input).unwrap())
        .map(|output| serde_json::to_value(output).unwrap())
        .map_err(|error| format!("{}: {}", error.code, error.message))
}

fn accessory_rows(output: &Value) -> Vec<Value> {
    output["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["accessories"].as_array().unwrap().clone())
        .collect()
}

fn accessory_names(db: &TestDb, input: Value) -> Vec<String> {
    accessory_rows(&list_accessories(db, input).unwrap())
        .iter()
        .map(|a| format!("{} {}", a["make"].as_str().unwrap(), a["model"].as_str().unwrap()))
        .collect()
}

#[test]
fn accessories_sort_by_value_with_the_unvalued_last() {
    // 022 US5-1, FR-013
    let db = TestDb::new();
    accessory(&db, OPTIC, "Leupold", "VX-3HD", json!({ "estimatedValue": 800 }));
    accessory(&db, OPTIC, "Trijicon", "ACOG", json!({ "estimatedValue": 1450 }));
    accessory(&db, MAGAZINE, "Magpul", "PMAG", json!({}));

    assert_eq!(
        accessory_names(&db, sorted("estimated_value", "desc")),
        ["Trijicon ACOG", "Leupold VX-3HD", "Magpul PMAG"]
    );
    assert_eq!(
        accessory_names(&db, sorted("estimated_value", "asc")),
        ["Leupold VX-3HD", "Trijicon ACOG", "Magpul PMAG"]
    );
}

#[test]
fn accessories_sort_by_each_other_field_and_carry_its_value() {
    // 022 FR-013, FR-011
    let db = TestDb::new();
    let old = accessory(
        &db,
        OPTIC,
        "Aimpoint",
        "Micro",
        json!({ "acquisitionPrice": 829, "acquisitionDate": "2024-11-15" }),
    );
    let new = accessory(
        &db,
        OPTIC,
        "SureFire",
        "X300",
        json!({ "acquisitionPrice": 0, "acquisitionDate": "2022-09-17" }),
    );
    accessory(&db, MAGAZINE, "Magpul", "PMAG", json!({}));
    stamp(&db, "accessories", old, "2025-01-01 08:00:00", "2025-06-01 08:00:00");
    stamp(&db, "accessories", new, "2025-02-01 08:00:00", "2025-02-01 08:00:00");

    let by_price = list_accessories(&db, sorted("acquisition_price", "asc")).unwrap();
    let rows = accessory_rows(&by_price);
    assert_eq!(rows[0]["make"], "SureFire");
    assert_eq!(rows[0]["sortValue"], 0);
    assert_eq!(rows[2]["make"], "Magpul");
    assert!(rows[2].get("sortValue").is_none());

    assert_eq!(
        accessory_names(&db, sorted("acquisition_date", "desc")),
        ["Aimpoint Micro", "SureFire X300", "Magpul PMAG"]
    );
    // The magazine was added now, after both stamped ones.
    assert_eq!(
        accessory_names(&db, sorted("created_at", "asc")),
        ["Aimpoint Micro", "SureFire X300", "Magpul PMAG"]
    );
    let changed = list_accessories(&db, sorted("updated_at", "asc")).unwrap();
    assert_eq!(accessory_rows(&changed)[0]["make"], "SureFire");
    assert_eq!(accessory_rows(&changed)[0]["sortValue"], "2025-02-01 08:00:00");
}

#[test]
fn accessory_ties_go_by_make_model_then_kind_then_the_order_added() {
    // 022 FR-013, FR-004: as the page orders accessories today, plus the id.
    let db = TestDb::new();
    let magazine = accessory(&db, MAGAZINE, "Acme", "One", json!({ "estimatedValue": 100 }));
    let optic = accessory(&db, OPTIC, "Acme", "One", json!({ "estimatedValue": 100 }));
    let second_optic = accessory(&db, OPTIC, "Acme", "One", json!({ "estimatedValue": 100 }));
    accessory(&db, OPTIC, "Acme", "Two", json!({ "estimatedValue": 100 }));

    for direction in ["asc", "desc"] {
        let output = list_accessories(&db, sorted("estimated_value", direction)).unwrap();
        let ids: Vec<i64> =
            accessory_rows(&output)[..3].iter().map(|a| a["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, [optic, second_optic, magazine], "{direction}");
    }
    // No sort is today's order.
    let output = list_accessories(&db, json!({})).unwrap();
    let ids: Vec<i64> =
        accessory_rows(&output)[..3].iter().map(|a| a["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, [optic, second_optic, magazine]);
}

#[test]
fn accessories_have_no_year_of_manufacture_to_sort_by() {
    // 022 FR-013, contracts/tauri-commands.md
    let db = TestDb::new();
    accessory(&db, OPTIC, "Leupold", "VX-3HD", json!({}));

    let refused = list_accessories(&db, sorted("year_of_manufacture", "desc")).unwrap_err();
    assert!(refused.starts_with("VALIDATION_ERROR"), "{refused}");
}

// ------------------------------------------------- 023's value and verification dates

/// Sets a record's two dates as stored, bypassing the save rules.
fn dated(db: &TestDb, table: &str, id: i64, value_on: Option<&str>, verified_on: Option<&str>) {
    db.conn
        .execute(
            &format!(
                "UPDATE {table} SET value_updated_on = :value, verified_on = :verified WHERE id = :id"
            ),
            named_params! { ":value": value_on, ":verified": verified_on, ":id": id },
        )
        .unwrap();
}

#[test]
fn value_updated_sorts_undated_first_going_up_and_the_unvalued_last_both_ways() {
    // 023 FR-016
    let db = TestDb::new();
    let old = valued(&db, "A", "old", Some(100));
    let new = valued(&db, "B", "new", Some(100));
    let undated = valued(&db, "C", "undated", Some(100));
    let unvalued = valued(&db, "D", "unvalued", None);
    dated(&db, "firearms", old, Some("2021-04-01"), None);
    dated(&db, "firearms", new, Some("2025-09-30"), None);
    dated(&db, "firearms", undated, None, None);
    dated(&db, "firearms", unvalued, None, None);

    assert_eq!(
        order(&db, sorted("value_updated_on", "asc")),
        ["C undated", "A old", "B new", "D unvalued"]
    );
    assert_eq!(
        order(&db, sorted("value_updated_on", "desc")),
        ["B new", "A old", "C undated", "D unvalued"]
    );
}

#[test]
fn last_verified_sorts_never_verified_first_going_up_and_last_going_down() {
    // 023 FR-016: an item with no value still has a verification date.
    let db = TestDb::new();
    let old = valued(&db, "A", "old", None);
    let new = valued(&db, "B", "new", Some(100));
    let never = valued(&db, "C", "never", Some(100));
    dated(&db, "firearms", old, None, Some("2022-01-15"));
    dated(&db, "firearms", new, None, Some("2025-06-01"));
    dated(&db, "firearms", never, None, None);

    assert_eq!(order(&db, sorted("verified_on", "asc")), ["C never", "A old", "B new"]);
    assert_eq!(order(&db, sorted("verified_on", "desc")), ["B new", "A old", "C never"]);
}

#[test]
fn the_dates_tie_by_make_then_model_and_carry_no_sort_value() {
    // 023 FR-016 (022 FR-004); 023 research.md §6: each summary carries its dates.
    let db = TestDb::new();
    for (make, model) in [("Ruger", "Mk IV"), ("Colt", "Python"), ("Colt", "Anaconda")] {
        let id = valued(&db, make, model, Some(500));
        dated(&db, "firearms", id, Some("2024-05-05"), Some("2024-05-05"));
    }
    for by in ["value_updated_on", "verified_on"] {
        for direction in ["asc", "desc"] {
            let output = list(&db, sorted(by, direction));
            assert_eq!(
                names(&output),
                ["Colt Anaconda", "Colt Python", "Ruger Mk IV"],
                "{by} {direction}"
            );
            let first = &rows(&output)[0];
            assert!(first.get("sortValue").is_none(), "{output}");
            assert_eq!(first["valueUpdatedOn"], "2024-05-05");
        }
    }
}

#[test]
fn accessories_sort_by_the_two_dates_the_same_way() {
    // 023 FR-016 (022 FR-013)
    let db = TestDb::new();
    let old = accessory(&db, OPTIC, "A", "old", json!({ "estimatedValue": 50 }));
    let undated = accessory(&db, OPTIC, "B", "undated", json!({ "estimatedValue": 50 }));
    let unvalued = accessory(&db, OPTIC, "C", "unvalued", json!({}));
    dated(&db, "accessories", old, Some("2020-02-02"), Some("2020-02-02"));
    dated(&db, "accessories", undated, None, None);
    dated(&db, "accessories", unvalued, None, Some("2025-01-01"));

    assert_eq!(
        accessory_names(&db, sorted("value_updated_on", "asc")),
        ["B undated", "A old", "C unvalued"]
    );
    assert_eq!(
        accessory_names(&db, sorted("verified_on", "desc")),
        ["C unvalued", "A old", "B undated"]
    );
}
