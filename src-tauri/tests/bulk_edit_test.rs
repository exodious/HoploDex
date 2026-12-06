//! 035 US1 to US3 through `ops`, against real temporary SQLCipher databases (no
//! mocks): the fields a bulk edit sets (035 FR-003), the counts of what it
//! changes and leaves out (035 FR-007, FR-008), the all-or-nothing apply
//! (035 FR-009), Undo (035 FR-010), and that every result is the edit form's
//! (035 SC-001). Inputs the contract describes as JSON are built as JSON in its
//! camelCase names.

use crate::support;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::bulk_edit::{BulkChange, BulkEditInput, FieldChange, ops};
use hoplodex_lib::commands::firearms::{DisposeInput, ops as firearm_ops};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{Condition, DispositionType, FirearmInput};
use hoplodex_lib::models::record::RecordRef;
use serde_json::{Value, json};
use support::{TestDb, firearm};

const HANDGUN: i64 = 1;
const RIFLE: i64 = 2;
const SUPPRESSOR: i64 = 5;
const SEMI_AUTO: i64 = 1;
const PUMP: i64 = 5;
const OPTIC: i64 = 1;
const MAGAZINE: i64 = 3;

fn add(db: &TestDb, serial: &str, tweak: impl FnOnce(&mut FirearmInput)) -> RecordRef {
    let mut input = firearm("Ruger", "Precision", serial);
    tweak(&mut input);
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id)
}

fn add_accessory(db: &TestDb, model: &str) -> RecordRef {
    let input: AccessoryInput = serde_json::from_value(json!({
        "accessoryKindId": OPTIC, "make": "Make", "model": model, "status": "active",
        "caliber": "9mm",
    }))
    .unwrap();
    RecordRef::Accessory(accessory_ops::create_accessory(&db.conn, &input, None).unwrap().id)
}

fn dispose(db: &TestDb, record: RecordRef) {
    let input = DisposeInput {
        disposition_type: DispositionType::Sold,
        recipient: "Jane Doe".into(),
        date: "2020-01-01".into(),
        price: 1,
        with_mounted: Vec::new(),
    };
    firearm_ops::dispose_firearm(&db.conn, record.id(), &input).unwrap();
}

/// The wire form of a list of changes, as the page sends it.
fn fields(items: Value) -> Vec<FieldChange> {
    serde_json::from_value(items).unwrap()
}

fn edit(records: &[RecordRef], items: Value) -> BulkEditInput {
    BulkEditInput { records: records.to_vec(), fields: fields(items) }
}

fn row(db: &TestDb, record: RecordRef) -> Value {
    let mut stmt =
        db.conn.prepare(&format!("SELECT * FROM {} WHERE id = ?", record.table())).unwrap();
    let names: Vec<String> = stmt.column_names().map(str::to_string).collect();
    stmt.query_row([record.id()], |r| {
        let mut map = serde_json::Map::new();
        for (i, name) in names.iter().enumerate() {
            let value: rusqlite::types::Value = r.get(i)?;
            map.insert(
                name.clone(),
                match value {
                    rusqlite::types::Value::Null => Value::Null,
                    rusqlite::types::Value::Integer(n) => json!(n),
                    rusqlite::types::Value::Real(n) => json!(n),
                    rusqlite::types::Value::Text(t) => json!(t),
                    rusqlite::types::Value::Blob(_) => json!("blob"),
                },
            );
        }
        Ok(Value::Object(map))
    })
    .unwrap()
}

fn column(db: &TestDb, record: RecordRef, name: &str) -> Value {
    row(db, record)[name].clone()
}

#[test]
fn sets_the_ticked_fields_on_every_record_and_nothing_else() {
    let db = TestDb::new();
    let (a, b) = (add(&db, "A1", |_| {}), add(&db, "B1", |_| {}));
    let before = row(&db, a);

    let out = ops::apply_bulk_edit(
        &db.conn,
        &edit(
            &[a, b],
            json!([
                { "field": "condition", "value": "good" },
                { "field": "acquisitionSource", "value": "Estate sale" },
                { "field": "acquisitionType", "value": "bought" },
            ]),
        ),
    )
    .unwrap();

    assert_eq!((out.counts.changing, out.counts.unchanged), (2, 0));
    for record in [a, b] {
        assert_eq!(column(&db, record, "condition"), "good");
        assert_eq!(column(&db, record, "acquisition_source"), "Estate sale");
        assert_eq!(column(&db, record, "acquisition_type"), "bought");
    }
    let after = row(&db, a);
    for (name, value) in before.as_object().unwrap() {
        if !["condition", "acquisition_source", "acquisition_type", "updated_at"]
            .contains(&name.as_str())
        {
            assert_eq!(&after[name], value, "{name} changed");
        }
    }
}

#[test]
fn undo_puts_back_set_and_cleared_values() {
    let db = TestDb::new();
    let a = add(&db, "A1", |f| {
        f.finish = Some("Blued".into());
        f.condition = Some(Condition::Fair);
    });
    let b = add(&db, "B1", |_| {});

    let out = ops::apply_bulk_edit(
        &db.conn,
        &edit(
            &[a, b],
            json!([{ "field": "finish", "value": null }, { "field": "condition", "value": "excellent" }]),
        ),
    )
    .unwrap();
    assert_eq!(column(&db, a, "finish"), Value::Null);
    assert_eq!(out.counts.clearing.len(), 1, "{:?}", out.counts.clearing);
    assert_eq!((out.counts.clearing[0].field, out.counts.clearing[0].count), ("finish", 1));

    let restored = ops::restore_bulk_edit(&db.conn, &out.changes).unwrap();
    assert_eq!(restored.restored_count, 2);
    assert_eq!(column(&db, a, "finish"), "Blued");
    assert_eq!(column(&db, a, "condition"), "fair");
    assert_eq!(column(&db, b, "finish"), Value::Null);
    assert_eq!(column(&db, b, "condition"), Value::Null);
}

#[test]
fn a_clear_of_a_required_field_is_refused_by_the_form_s_rule() {
    let db = TestDb::new();
    let a = add(&db, "A1", |_| {});
    let err =
        ops::apply_bulk_edit(&db.conn, &edit(&[a], json!([{ "field": "caliber", "value": null }])))
            .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(column(&db, a, "caliber"), "9mm");
    // Make and Model take a string only.
    assert!(
        serde_json::from_value::<Vec<FieldChange>>(json!([{ "field": "make", "value": null }]))
            .is_err()
    );
}

#[test]
fn disposed_unchanged_and_lacking_records_are_counted_not_changed() {
    let db = TestDb::new();
    let (live, same, gone) = (
        add(&db, "A1", |_| {}),
        add(&db, "B1", |f| f.condition = Some(Condition::Good)),
        add(&db, "C1", |_| {}),
    );
    dispose(&db, gone);
    let acc = add_accessory(&db, "Red dot");

    let input = edit(&[live, same, gone, acc], json!([{ "field": "condition", "value": "good" }]));
    let counts = ops::preview_bulk_edit(&db.conn, &input).unwrap();

    assert_eq!((counts.changing, counts.unchanged), (1, 1));
    let kinds: Vec<_> =
        counts.left_out.iter().map(|l| (format!("{:?}", l.kind), l.count)).collect();
    assert_eq!(kinds, [("Disposed".to_string(), 1), ("LacksFields".to_string(), 1)]);
    assert_eq!(counts.not_applicable.len(), 1);
    assert_eq!((counts.not_applicable[0].field, counts.not_applicable[0].count), ("condition", 1));
    // The preview wrote nothing.
    assert_eq!(column(&db, live, "condition"), Value::Null);

    let out = ops::apply_bulk_edit(&db.conn, &input).unwrap();
    assert_eq!(out.counts, counts);
    assert_eq!(out.changes.len(), 1);
    assert_eq!(column(&db, gone, "condition"), Value::Null);
}

#[test]
fn accessories_take_their_own_fields_and_a_mixed_selection_changes_what_applies() {
    let db = TestDb::new();
    let (acc, other) = (add_accessory(&db, "Red dot"), add_accessory(&db, "Scope"));
    let gun = add(&db, "A1", |_| {});

    ops::apply_bulk_edit(
        &db.conn,
        &edit(
            &[acc, other, gun],
            json!([
                { "field": "accessoryKindId", "value": MAGAZINE },
                { "field": "make", "value": "Magpul" },
                { "field": "cartridge", "value": null },
            ]),
        ),
    )
    .unwrap();

    for record in [acc, other] {
        assert_eq!(column(&db, record, "accessory_kind_id"), MAGAZINE);
        assert_eq!(column(&db, record, "make"), "Magpul");
    }
    assert_eq!(column(&db, gun, "make"), "Magpul");
}

#[test]
fn a_type_change_clears_what_the_new_type_does_not_use_and_undo_brings_it_back() {
    let db = TestDb::new();
    let gun = add(&db, "A1", |f| {
        f.firearm_type_id = HANDGUN;
        f.action_type_id = Some(SEMI_AUTO);
        f.barrel_length_hundredths = Some(450);
        f.capacity = Some(15);
    });
    let rifle = add(&db, "B1", |f| {
        f.firearm_type_id = RIFLE;
        f.action_type_id = Some(PUMP);
    });

    let input = edit(&[gun, rifle], json!([{ "field": "firearmTypeId", "value": SUPPRESSOR }]));
    let out = ops::apply_bulk_edit(&db.conn, &input).unwrap();

    assert_eq!(out.counts.changing, 2);
    for record in [gun, rifle] {
        assert_eq!(column(&db, record, "firearm_type_id"), SUPPRESSOR);
        assert_eq!(column(&db, record, "action_type_id"), Value::Null);
        assert_eq!(column(&db, record, "barrel_length_hundredths"), Value::Null);
        assert_eq!(column(&db, record, "capacity"), Value::Null);
    }
    let clears: Vec<_> = out.counts.clearing.iter().map(|c| (c.field, c.count)).collect();
    assert_eq!(clears, [("actionTypeId", 2), ("barrelLengthHundredths", 1), ("capacity", 1)]);

    ops::restore_bulk_edit(&db.conn, &out.changes).unwrap();
    assert_eq!(column(&db, gun, "firearm_type_id"), HANDGUN);
    assert_eq!(column(&db, gun, "action_type_id"), SEMI_AUTO);
    assert_eq!(column(&db, gun, "barrel_length_hundredths"), 450);
    assert_eq!(column(&db, gun, "capacity"), 15);
    assert_eq!(column(&db, rifle, "action_type_id"), PUMP);
}

#[test]
fn a_type_change_to_one_that_allows_the_action_keeps_it() {
    let db = TestDb::new();
    let gun = add(&db, "A1", |f| {
        f.firearm_type_id = HANDGUN;
        f.action_type_id = Some(SEMI_AUTO);
    });
    ops::apply_bulk_edit(
        &db.conn,
        &edit(&[gun], json!([{ "field": "firearmTypeId", "value": RIFLE }])),
    )
    .unwrap();
    assert_eq!(column(&db, gun, "action_type_id"), SEMI_AUTO);
}

#[test]
fn a_value_the_type_cannot_take_leaves_the_record_out_with_the_form_s_message() {
    let db = TestDb::new();
    let handgun = add(&db, "A1", |f| f.firearm_type_id = HANDGUN);
    let rifle = add(&db, "B1", |f| f.firearm_type_id = RIFLE);
    let suppressor = add(&db, "C1", |f| f.firearm_type_id = SUPPRESSOR);

    let pump = edit(&[handgun, rifle], json!([{ "field": "actionTypeId", "value": PUMP }]));
    let counts = ops::preview_bulk_edit(&db.conn, &pump).unwrap();
    assert_eq!(counts.changing, 1);
    assert_eq!(counts.left_out.len(), 1);
    assert_eq!(
        counts.left_out[0].reason.as_deref(),
        Some("Pump action doesn't apply to a Handgun.")
    );

    let barrel =
        edit(&[rifle, suppressor], json!([{ "field": "barrelLengthHundredths", "value": 1600 }]));
    let counts = ops::preview_bulk_edit(&db.conn, &barrel).unwrap();
    assert_eq!(counts.changing, 1);
    assert_eq!(
        counts.left_out[0].reason.as_deref(),
        Some("Barrel length doesn't apply to a Suppressor.")
    );
    ops::apply_bulk_edit(&db.conn, &barrel).unwrap();
    assert_eq!(column(&db, rifle, "barrel_length_hundredths"), 1600);
    assert_eq!(column(&db, suppressor, "barrel_length_hundredths"), Value::Null);
}

#[test]
fn two_firearms_cannot_both_become_the_same_make_model_and_serial() {
    let db = TestDb::new();
    let a = add(&db, "SAME", |f| f.model = "X".into());
    let b = add(&db, "SAME", |f| f.model = "Y".into());

    let input = edit(
        &[a, b],
        json!([{ "field": "make", "value": "Glock" }, { "field": "model", "value": "19" }]),
    );
    let counts = ops::preview_bulk_edit(&db.conn, &input).unwrap();
    assert_eq!((counts.changing, counts.unchanged), (1, 0));
    assert_eq!(counts.left_out.len(), 1);
    assert!(counts.left_out[0].reason.as_deref().unwrap().contains("already"), "{counts:?}");

    ops::apply_bulk_edit(&db.conn, &input).unwrap();
    assert_eq!(column(&db, a, "make"), "Glock");
    assert_eq!(column(&db, b, "make"), "Ruger");
}

#[test]
fn a_failed_write_changes_no_record() {
    let db = TestDb::new();
    let (a, b) = (add(&db, "A1", |_| {}), add(&db, "B1", |_| {}));
    db.conn
        .execute_batch(&format!(
            "CREATE TRIGGER refuse_second BEFORE UPDATE ON firearms WHEN NEW.id = {}
             BEGIN SELECT RAISE(ABORT, 'refused'); END",
            b.id()
        ))
        .unwrap();

    let err = ops::apply_bulk_edit(
        &db.conn,
        &edit(&[a, b], json!([{ "field": "finish", "value": "Blued" }])),
    )
    .unwrap_err();
    assert_ne!(err.code, "VALIDATION_ERROR");
    assert_eq!(column(&db, a, "finish"), Value::Null);
}

#[test]
fn the_request_is_checked_before_anything_changes() {
    let db = TestDb::new();
    let a = add(&db, "A1", |_| {});
    let gone = RecordRef::Firearm(9999);
    let one = json!([{ "field": "finish", "value": "Blued" }]);

    let code = |err: CommandError| err.code;
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&[], one.clone())).unwrap_err()),
        "VALIDATION_ERROR"
    );
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&[a], json!([]))).unwrap_err()),
        "VALIDATION_ERROR"
    );
    let twice = json!([{ "field": "finish", "value": "A" }, { "field": "finish", "value": "B" }]);
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&[a], twice)).unwrap_err()),
        "VALIDATION_ERROR"
    );
    let unknown_type = json!([{ "field": "firearmTypeId", "value": 99 }]);
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&[a], unknown_type)).unwrap_err()),
        "VALIDATION_ERROR"
    );
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&[a, gone], one.clone())).unwrap_err()),
        "NOT_FOUND"
    );
    let many = vec![a; 50_001];
    assert_eq!(
        code(ops::apply_bulk_edit(&db.conn, &edit(&many, one)).unwrap_err()),
        "VALIDATION_ERROR"
    );
    assert_eq!(column(&db, a, "finish"), Value::Null);
    assert!(
        serde_json::from_value::<Vec<FieldChange>>(json!([{ "field": "notes", "value": "x" }]))
            .is_err()
    );
}

#[test]
fn an_edit_that_changes_nothing_is_refused() {
    let db = TestDb::new();
    let a = add(&db, "A1", |f| f.finish = Some("Blued".into()));
    let err = ops::apply_bulk_edit(
        &db.conn,
        &edit(&[a], json!([{ "field": "finish", "value": "Blued" }])),
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn undo_refuses_a_missing_record_and_changes_none() {
    let db = TestDb::new();
    let a = add(&db, "A1", |f| f.finish = Some("Blued".into()));
    let changes = vec![
        BulkChange {
            record: a,
            previous: fields(json!([{ "field": "finish", "value": "Matte" }])),
        },
        BulkChange { record: RecordRef::Firearm(9999), previous: fields(json!([])) },
    ];
    assert_eq!(ops::restore_bulk_edit(&db.conn, &changes).unwrap_err().code, "NOT_FOUND");
    assert_eq!(column(&db, a, "finish"), "Blued");
}

/// 035 SC-001: for each field and a spread of records, the bulk edit and the
/// edit form's update leave the same stored values, and a record the form
/// refuses is left out.
#[test]
fn every_result_is_the_edit_form_s() {
    let cases: Vec<(i64, Value)> = vec![
        (HANDGUN, json!({ "field": "make", "value": "Glock" })),
        (HANDGUN, json!({ "field": "model", "value": "  19 " })),
        (HANDGUN, json!({ "field": "firearmTypeId", "value": SUPPRESSOR })),
        (HANDGUN, json!({ "field": "actionTypeId", "value": PUMP })),
        (RIFLE, json!({ "field": "actionTypeId", "value": PUMP })),
        (SUPPRESSOR, json!({ "field": "actionTypeId", "value": SEMI_AUTO })),
        (HANDGUN, json!({ "field": "caliber", "value": ".45 ACP" })),
        (HANDGUN, json!({ "field": "caliber", "value": "" })),
        (HANDGUN, json!({ "field": "cartridge", "value": "9x19mm Parabellum" })),
        (HANDGUN, json!({ "field": "barrelLengthHundredths", "value": 450 })),
        (SUPPRESSOR, json!({ "field": "barrelLengthHundredths", "value": 450 })),
        (HANDGUN, json!({ "field": "capacity", "value": 0 })),
        (SUPPRESSOR, json!({ "field": "capacity", "value": 10 })),
        (HANDGUN, json!({ "field": "finish", "value": "Cerakote" })),
        (HANDGUN, json!({ "field": "condition", "value": "like_new" })),
        (HANDGUN, json!({ "field": "acquisitionType", "value": "inherited" })),
        (HANDGUN, json!({ "field": "acquisitionSource", "value": "A".repeat(300) })),
        (HANDGUN, json!({ "field": "acquisitionDate", "value": "2099-01-01" })),
        (HANDGUN, json!({ "field": "acquisitionDate", "value": "2019-05-06" })),
    ];
    for (kind, change) in cases {
        let db = TestDb::new();
        let (by_bulk, by_form) = (
            add(&db, "BULK", |f| f.firearm_type_id = kind),
            add(&db, "FORM", |f| f.firearm_type_id = kind),
        );
        let change_value = fields(json!([change.clone()]));

        // The form's path: the same input with the field set, as the form sends it.
        let mut input =
            FirearmInput::from(&firearm_ops::get_firearm(&db.conn, by_form.id()).unwrap());
        let key = change["field"].as_str().unwrap();
        let value = change["value"].clone();
        match key {
            "make" => input.make = value.as_str().unwrap().into(),
            "model" => input.model = value.as_str().unwrap().into(),
            "firearmTypeId" => {
                input.firearm_type_id = value.as_i64().unwrap();
                // The form clears what the new type omits before it sends.
                if input.firearm_type_id == SUPPRESSOR {
                    input.action_type_id = None;
                    input.barrel_length_hundredths = None;
                    input.capacity = None;
                }
            }
            "actionTypeId" => input.action_type_id = value.as_i64(),
            "caliber" => input.caliber = value.as_str().unwrap().into(),
            "cartridge" => input.cartridge = value.as_str().map(str::to_owned),
            "barrelLengthHundredths" => input.barrel_length_hundredths = value.as_i64(),
            "capacity" => input.capacity = value.as_i64(),
            "finish" => input.finish = value.as_str().map(str::to_owned),
            "condition" => input.condition = serde_json::from_value(value).unwrap(),
            "acquisitionType" => input.acquisition_type = serde_json::from_value(value).unwrap(),
            "acquisitionSource" => input.acquisition_source = value.as_str().map(str::to_owned),
            "acquisitionDate" => input.acquisition_date = value.as_str().map(str::to_owned),
            other => panic!("{other}"),
        }
        let form = firearm_ops::update_firearm(&db.conn, by_form.id(), &input, true);

        let bulk = ops::apply_bulk_edit(
            &db.conn,
            &BulkEditInput { records: vec![by_bulk], fields: change_value },
        );

        assert_eq!(bulk.is_ok(), form.is_ok(), "{change}: form {form:?}, bulk {bulk:?}");
        if let Err(refused) = form {
            let counts = ops::preview_bulk_edit(
                &db.conn,
                &BulkEditInput { records: vec![by_bulk], fields: fields(json!([change.clone()])) },
            )
            .unwrap();
            assert_eq!(counts.changing, 0, "{change}");
            let reason = counts.left_out.iter().find_map(|l| l.reason.clone());
            assert_eq!(reason.as_deref(), Some(refused.message.as_str()), "{change}");
        } else {
            let (a, b) = (row(&db, by_bulk), row(&db, by_form));
            for name in a.as_object().unwrap().keys() {
                if !["id", "uid", "serial_number", "updated_at", "created_at"]
                    .contains(&name.as_str())
                {
                    assert_eq!(a[name], b[name], "{change}: {name}");
                }
            }
        }
    }
}

/// What a page sends to Undo is checked as the form would check it (035 FR-010).
#[test]
fn undo_refuses_values_the_form_would_refuse_and_changes_nothing() {
    let db = TestDb::new();
    let (a, b) = (add(&db, "A1", |_| {}), add(&db, "B1", |_| {}));
    let ok = BulkChange {
        record: a,
        previous: fields(json!([{ "field": "finish", "value": "Matte" }])),
    };
    let refused = [
        json!([{ "field": "make", "value": "M".repeat(101) }]),
        json!([{ "field": "acquisitionDate", "value": "not-a-date" }]),
        json!([{ "field": "finish", "value": "x".repeat(201) }]),
        json!([{ "field": "caliber", "value": null }]),
        json!([{ "field": "finish", "value": "A" }, { "field": "finish", "value": "B" }]),
    ];
    for previous in refused {
        let bad = BulkChange { record: b, previous: fields(previous.clone()) };
        let err = ops::restore_bulk_edit(&db.conn, &[ok.clone(), bad]).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{previous}");
        // The valid change before it was rolled back with it.
        assert_eq!(column(&db, a, "finish"), Value::Null, "{previous}");
    }
    let twice = [ok.clone(), ok];
    assert_eq!(ops::restore_bulk_edit(&db.conn, &twice).unwrap_err().code, "VALIDATION_ERROR");
}
