//! When each record's value was last updated and when it was last verified
//! (023 US1, US3, FR-001 to FR-010, FR-014, FR-018), on a real database:
//! the save rule (023 data-model.md "How the value date changes"), Still
//! current, Mark verified with what is mounted, its Undo, and the lists'
//! dates and flags.

use crate::support;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::{ListAccessoriesInput, ops as accessory_ops};
use hoplodex_lib::commands::firearms::{
    DisposeInput, HistoryChoice, ListFirearmsInput, ReverseDispositionInput, ops as firearm_ops,
};
use hoplodex_lib::commands::mounts::{MountRecordInput, ops as mount_ops};
use hoplodex_lib::commands::review::{MAX_RECORDS, VerifiedChange, ops as review};
use hoplodex_lib::models::accessory::AccessoryInput;
use hoplodex_lib::models::firearm::{DispositionType, FirearmInput};
use hoplodex_lib::models::record::RecordRef;
use rusqlite::Connection;
use serde_json::json;
use support::{TestDb, firearm};

/// The local day `days` before today, `YYYY-MM-DD`.
fn days_ago(days: i64) -> String {
    (jiff::ZonedDateTime::now().date() - jiff::Span::new().days(days))
        .strftime("%Y-%m-%d")
        .to_string()
}

fn today() -> String {
    days_ago(0)
}

fn valued(serial: &str, value: Option<i64>) -> FirearmInput {
    FirearmInput { estimated_value: value, ..firearm("Colt", "Python", serial) }
}

fn accessory(value: Option<i64>) -> AccessoryInput {
    AccessoryInput {
        estimated_value: value,
        ..serde_json::from_value(
            json!({ "accessoryKindId": 1, "make": "Leupold", "model": "VX-3", "status": "active" }),
        )
        .unwrap()
    }
}

fn dates(conn: &Connection, record: RecordRef) -> (Option<String>, Option<String>) {
    conn.query_row(
        &format!("SELECT value_updated_on, verified_on FROM {} WHERE id = ?1", record.table()),
        [record.id()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

/// Puts a day straight into the database, as an older save would have left it.
fn set(conn: &Connection, record: RecordRef, column: &str, day: Option<&str>) {
    conn.execute(
        &format!("UPDATE {} SET {column} = ?1 WHERE id = ?2", record.table()),
        rusqlite::params![day, record.id()],
    )
    .unwrap();
}

fn changes_waiting(conn: &Connection) -> bool {
    conn.query_row("SELECT changes_waiting FROM app_state", [], |r| r.get(0)).unwrap()
}

fn no_changes_waiting(conn: &Connection) {
    conn.execute("UPDATE app_state SET changes_waiting = 0", []).unwrap();
}

fn field_error(err: &CommandError, field: &str) -> String {
    err.field_errors
        .as_ref()
        .and_then(|f| f.get(field))
        .cloned()
        .unwrap_or_else(|| panic!("{err:?}"))
}

// --- The save rule (023 FR-002, FR-004, data-model.md) ----------------------

#[test]
fn creating_records_the_value_date_023_us1_1() {
    let db = TestDb::new();
    let none = firearm_ops::create_firearm(&db.conn, &valued("A1", None), false, None).unwrap();
    assert_eq!(none.value_updated_on, None, "no value, no date (023 FR-001)");
    let valued_today =
        firearm_ops::create_firearm(&db.conn, &valued("A2", Some(900)), false, None).unwrap();
    assert_eq!(valued_today.value_updated_on, Some(today()));
    let sent =
        FirearmInput { value_updated_on: Some("2025-03-03".into()), ..valued("A3", Some(900)) };
    assert_eq!(
        firearm_ops::create_firearm(&db.conn, &sent, false, None)
            .unwrap()
            .value_updated_on
            .as_deref(),
        Some("2025-03-03")
    );
    let zero = firearm_ops::create_firearm(&db.conn, &valued("A4", Some(0)), false, None).unwrap();
    assert_eq!(zero.value_updated_on, Some(today()), "$0 is a value (023 US1-6, 020 FR-001)");
}

#[test]
fn a_value_date_needs_a_value_023_fr_004() {
    let db = TestDb::new();
    let input = FirearmInput { value_updated_on: Some("2025-03-03".into()), ..valued("B1", None) };
    let err = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap_err();
    assert_eq!(field_error(&err, "valueUpdatedOn"), "Value updated needs an estimated value.");
    let err = accessory_ops::create_accessory(
        &db.conn,
        &AccessoryInput { value_updated_on: Some("2025-03-03".into()), ..accessory(None) },
        None,
    )
    .unwrap_err();
    assert_eq!(field_error(&err, "valueUpdatedOn"), "Value updated needs an estimated value.");
}

#[test]
fn future_and_malformed_days_are_refused_023_fr_010() {
    let db = TestDb::new();
    let tomorrow = days_ago(-1);
    for (field, input, label) in [
        (
            "valueUpdatedOn",
            FirearmInput { value_updated_on: Some(tomorrow.clone()), ..valued("C1", Some(5)) },
            "Value updated",
        ),
        (
            "verifiedOn",
            FirearmInput { verified_on: Some(tomorrow.clone()), ..valued("C2", Some(5)) },
            "Last verified",
        ),
    ] {
        let err = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap_err();
        assert_eq!(field_error(&err, field), format!("{label} can't be in the future."));
    }
    let err = accessory_ops::create_accessory(
        &db.conn,
        &AccessoryInput { verified_on: Some("3/3/2025".into()), ..accessory(Some(5)) },
        None,
    )
    .unwrap_err();
    assert_eq!(
        field_error(&err, "verifiedOn"),
        "Last verified must be a date in YYYY-MM-DD format."
    );
    // Days chrono would read but the column's CHECK refuses are the field's
    // message, not an internal error.
    for loose in ["2025-1-1", "-2025-01-01", "+2025-01-01", "2025-01-1"] {
        for (field, input) in [
            (
                "valueUpdatedOn",
                FirearmInput { value_updated_on: Some(loose.into()), ..valued("C3", Some(5)) },
            ),
            ("verifiedOn", FirearmInput { verified_on: Some(loose.into()), ..valued("C4", None) }),
        ] {
            let err = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap_err();
            assert_eq!(err.code, "VALIDATION_ERROR", "{loose}");
            assert!(field_error(&err, field).contains("YYYY-MM-DD"), "{loose}");
        }
    }
    // A padded day is kept, trimmed.
    let padded = FirearmInput { verified_on: Some(" 2025-03-03 ".into()), ..valued("C5", None) };
    let made = firearm_ops::create_firearm(&db.conn, &padded, false, None).unwrap();
    assert_eq!(dates(&db.conn, RecordRef::Firearm(made.id)).1.as_deref(), Some("2025-03-03"));
}

#[test]
fn updating_follows_the_amount_023_us1_2_to_us1_5() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("D1", Some(500)), false, None).unwrap();
    let record = RecordRef::Firearm(created.id);
    set(&db.conn, record, "value_updated_on", Some("2024-05-05"));
    let stored = |db: &TestDb| dates(&db.conn, record).0;

    // Notes only, sending nothing or the stored day: kept (023 US1-2).
    let notes = FirearmInput { notes: Some("Cleaned".into()), ..valued("D1", Some(500)) };
    firearm_ops::update_firearm(&db.conn, created.id, &notes, false).unwrap();
    assert_eq!(stored(&db).as_deref(), Some("2024-05-05"));
    let same_day = FirearmInput { value_updated_on: Some("2024-05-05".into()), ..notes.clone() };
    firearm_ops::update_firearm(&db.conn, created.id, &same_day, false).unwrap();
    assert_eq!(stored(&db).as_deref(), Some("2024-05-05"));

    // A changed amount with the stored day sent: that day, as an appraisal's
    // date the collector set back (023 FR-004, FR-021).
    let changed = FirearmInput { estimated_value: Some(650), ..same_day.clone() };
    firearm_ops::update_firearm(&db.conn, created.id, &changed, false).unwrap();
    assert_eq!(stored(&db).as_deref(), Some("2024-05-05"));

    // A changed amount with no day sent: today (023 US1-3).
    let changed = FirearmInput { estimated_value: Some(700), ..notes.clone() };
    firearm_ops::update_firearm(&db.conn, created.id, &changed, false).unwrap();
    assert_eq!(stored(&db), Some(today()));

    // Another day sent: that day, with or without a change (023 US1-7).
    let appraisal = FirearmInput { value_updated_on: Some("2026-03-01".into()), ..changed.clone() };
    firearm_ops::update_firearm(&db.conn, created.id, &appraisal, false).unwrap();
    assert_eq!(stored(&db).as_deref(), Some("2026-03-01"));

    // Cleared: no date (023 US1-5).
    firearm_ops::update_firearm(&db.conn, created.id, &valued("D1", None), false).unwrap();
    assert_eq!(stored(&db), None);
}

#[test]
fn an_accessory_follows_the_same_rule_023_us5_1() {
    let db = TestDb::new();
    let created = accessory_ops::create_accessory(&db.conn, &accessory(Some(300)), None).unwrap();
    assert_eq!(created.value_updated_on, Some(today()));
    let record = RecordRef::Accessory(created.id);
    set(&db.conn, record, "value_updated_on", Some("2024-05-05"));
    accessory_ops::update_accessory(&db.conn, created.id, &accessory(Some(300))).unwrap();
    assert_eq!(dates(&db.conn, record).0.as_deref(), Some("2024-05-05"));
    accessory_ops::update_accessory(&db.conn, created.id, &accessory(Some(350))).unwrap();
    assert_eq!(dates(&db.conn, record).0, Some(today()));
    accessory_ops::update_accessory(&db.conn, created.id, &accessory(None)).unwrap();
    assert_eq!(dates(&db.conn, record).0, None);
}

#[test]
fn the_verification_date_is_stored_as_sent_023_fr_009() {
    let db = TestDb::new();
    let input = FirearmInput { verified_on: Some("2025-08-14".into()), ..valued("E1", Some(5)) };
    let created = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap();
    assert_eq!(created.verified_on.as_deref(), Some("2025-08-14"));
    // The form sends the stored day back: kept.
    firearm_ops::update_firearm(&db.conn, created.id, &input, false).unwrap();
    assert_eq!(dates(&db.conn, RecordRef::Firearm(created.id)).1.as_deref(), Some("2025-08-14"));
    // Blank: never verified (023 research.md §2).
    firearm_ops::update_firearm(&db.conn, created.id, &valued("E1", Some(5)), false).unwrap();
    assert_eq!(dates(&db.conn, RecordRef::Firearm(created.id)).1, None);
}

#[test]
fn disposing_and_restoring_leave_both_dates_023_fr_002() {
    let db = TestDb::new();
    let input = FirearmInput {
        value_updated_on: Some("2024-01-02".into()),
        verified_on: Some("2025-02-03".into()),
        ..valued("F1", Some(800))
    };
    let created = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap();
    firearm_ops::dispose_firearm(
        &db.conn,
        created.id,
        &DisposeInput {
            disposition_type: DispositionType::Sold,
            recipient: "Jane".into(),
            date: days_ago(1),
            price: 900,
            with_mounted: Vec::new(),
        },
    )
    .unwrap();
    let both = (Some("2024-01-02".to_string()), Some("2025-02-03".to_string()));
    assert_eq!(dates(&db.conn, RecordRef::Firearm(created.id)), both);
    firearm_ops::reverse_disposition(
        &db.conn,
        created.id,
        &ReverseDispositionInput {
            history: HistoryChoice::Keep,
            nickname: None,
            confirmed_warnings: false,
        },
    )
    .unwrap();
    assert_eq!(dates(&db.conn, RecordRef::Firearm(created.id)), both);
}

// --- Still current (023 FR-003) ----------------------------------------------

#[test]
fn still_current_records_today_without_changing_the_amount_023_us1_4() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("G1", Some(1200)), false, None).unwrap();
    let record = RecordRef::Firearm(created.id);
    set(&db.conn, record, "value_updated_on", Some("2023-01-01"));
    no_changes_waiting(&db.conn);
    let out = review::confirm_value(&db.conn, record).unwrap();
    assert_eq!(out.value_updated_on, today());
    assert_eq!(dates(&db.conn, record).0, Some(today()));
    let value: Option<i64> = db
        .conn
        .query_row("SELECT estimated_value FROM firearms WHERE id = ?1", [created.id], |r| r.get(0))
        .unwrap();
    assert_eq!(value, Some(1200));
    assert!(changes_waiting(&db.conn), "a change to the collection (023 FR-018)");
}

#[test]
fn still_current_is_refused_without_a_value_on_a_disposed_record_or_an_unknown_one() {
    let db = TestDb::new();
    let none = accessory_ops::create_accessory(&db.conn, &accessory(None), None).unwrap();
    let err = review::confirm_value(&db.conn, RecordRef::Accessory(none.id)).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    let err = review::confirm_value(&db.conn, RecordRef::Firearm(9999)).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");
    let valued_one =
        firearm_ops::create_firearm(&db.conn, &valued("G2", Some(5)), false, None).unwrap();
    db.conn.execute("UPDATE firearms SET status = 'disposed', disposition_type = 'sold', disposition_recipient = 'J', disposition_date = '2025-01-01' WHERE id = ?1", [valued_one.id]).unwrap();
    let err = review::confirm_value(&db.conn, RecordRef::Firearm(valued_one.id)).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
}

// --- Still current's Undo (036 FR-013, FR-015) -------------------------------

#[test]
fn restore_value_date_puts_a_day_or_none_back_and_changes_nothing_else_036_us4_4() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("G9", Some(1200)), false, None).unwrap();
    let record = RecordRef::Firearm(created.id);
    set(&db.conn, record, "value_updated_on", Some("2023-01-01"));
    set(&db.conn, record, "verified_on", Some("2024-02-02"));
    review::confirm_value(&db.conn, record).unwrap();
    assert_eq!(dates(&db.conn, record).0, Some(today()));
    no_changes_waiting(&db.conn);

    let out = review::restore_value_date(&db.conn, record, &Some("2023-01-01".into())).unwrap();
    assert_eq!(out.value_updated_on.as_deref(), Some("2023-01-01"));
    assert_eq!(dates(&db.conn, record), (Some("2023-01-01".into()), Some("2024-02-02".into())));
    assert!(changes_waiting(&db.conn), "a change to the collection (023 FR-018)");

    // A padded day reads as a form's does, and a blank one is none.
    review::restore_value_date(&db.conn, record, &Some(" 2023-03-03 ".into())).unwrap();
    assert_eq!(dates(&db.conn, record).0.as_deref(), Some("2023-03-03"));
    let none = review::restore_value_date(&db.conn, record, &Some("  ".into())).unwrap();
    assert_eq!(none.value_updated_on, None);
    assert_eq!(dates(&db.conn, record).0, None);
    let value: Option<i64> = db
        .conn
        .query_row("SELECT estimated_value FROM firearms WHERE id = ?1", [created.id], |r| r.get(0))
        .unwrap();
    assert_eq!(value, Some(1200));
}

#[test]
fn restore_value_date_refuses_a_bad_day_or_a_day_with_no_value_and_an_unknown_record_036_us4_4() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("G10", Some(5)), false, None).unwrap();
    let record = RecordRef::Firearm(created.id);
    set(&db.conn, record, "value_updated_on", Some("2023-01-01"));
    for bad in [days_ago(-1), "2025-1-1".to_string(), "soon".to_string()] {
        let err = review::restore_value_date(&db.conn, record, &Some(bad)).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
        assert!(!field_error(&err, "valueUpdatedOn").is_empty());
    }
    assert_eq!(dates(&db.conn, record).0.as_deref(), Some("2023-01-01"), "nothing changed");

    let no_value = accessory_ops::create_accessory(&db.conn, &accessory(None), None).unwrap();
    let err = review::restore_value_date(
        &db.conn,
        RecordRef::Accessory(no_value.id),
        &Some("2023-01-01".into()),
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    review::restore_value_date(&db.conn, RecordRef::Accessory(no_value.id), &None).unwrap();

    let err = review::restore_value_date(&db.conn, RecordRef::Firearm(9999), &None).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");
}

#[test]
fn restore_value_date_works_on_a_record_disposed_since_036_us4_4() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("G11", Some(5)), false, None).unwrap();
    db.conn.execute("UPDATE firearms SET status = 'disposed', disposition_type = 'sold', disposition_recipient = 'J', disposition_date = '2025-01-01' WHERE id = ?1", [created.id]).unwrap();
    let record = RecordRef::Firearm(created.id);
    review::restore_value_date(&db.conn, record, &Some("2024-04-04".into())).unwrap();
    assert_eq!(dates(&db.conn, record).0.as_deref(), Some("2024-04-04"));
}

// --- Mark verified and Undo (023 FR-006 to FR-008) ---------------------------

#[test]
fn mark_verified_covers_what_is_mounted_and_undo_puts_every_day_back_023_us3_3_us3_4() {
    let db = TestDb::new();
    let rifle =
        firearm_ops::create_firearm(&db.conn, &valued("H1", Some(2000)), false, None).unwrap();
    let optic = accessory_ops::create_accessory(&db.conn, &accessory(Some(900)), None).unwrap();
    let mount = accessory_ops::create_accessory(&db.conn, &accessory(Some(100)), None).unwrap();
    let (rifle, optic, mount) = (
        RecordRef::Firearm(rifle.id),
        RecordRef::Accessory(optic.id),
        RecordRef::Accessory(mount.id),
    );
    mount_ops::mount_record(&db.conn, &MountRecordInput { item: mount, host: Some(rifle) })
        .unwrap();
    mount_ops::mount_record(&db.conn, &MountRecordInput { item: optic, host: Some(mount) })
        .unwrap();
    set(&db.conn, rifle, "verified_on", Some("2024-04-04"));
    set(&db.conn, optic, "verified_on", Some("2023-03-03"));
    no_changes_waiting(&db.conn);

    // The rifle, and the optic both chosen and mounted at depth 2: once each.
    let out = review::mark_verified(&db.conn, &[rifle, optic, rifle]).unwrap();
    assert_eq!(out.verified_on, today());
    assert_eq!((out.marked_count, out.mounted_count, out.disposed_left_out), (2, 1, 0));
    for record in [rifle, optic, mount] {
        assert_eq!(dates(&db.conn, record).1, Some(today()), "{record:?}");
    }
    assert!(changes_waiting(&db.conn), "a change to the collection (023 FR-018)");
    let previous: Vec<(RecordRef, Option<String>)> =
        out.changes.iter().map(|c| (c.record, c.previous.clone())).collect();
    assert_eq!(
        previous,
        vec![(rifle, Some("2024-04-04".into())), (optic, Some("2023-03-03".into())), (mount, None),]
    );

    let restored = review::restore_verified(&db.conn, &out.changes).unwrap();
    assert_eq!(restored.restored_count, 3);
    assert_eq!(dates(&db.conn, rifle).1.as_deref(), Some("2024-04-04"));
    assert_eq!(dates(&db.conn, optic).1.as_deref(), Some("2023-03-03"));
    assert_eq!(dates(&db.conn, mount).1, None, "never verified again");
}

#[test]
fn disposed_records_are_left_out_and_counted_023_us3_5() {
    let db = TestDb::new();
    let active =
        firearm_ops::create_firearm(&db.conn, &valued("J1", Some(5)), false, None).unwrap();
    let gone = firearm_ops::create_firearm(&db.conn, &valued("J2", Some(5)), false, None).unwrap();
    db.conn.execute("UPDATE firearms SET status = 'disposed', disposition_type = 'sold', disposition_recipient = 'J', disposition_date = '2025-01-01' WHERE id = ?1", [gone.id]).unwrap();
    let (active, gone) = (RecordRef::Firearm(active.id), RecordRef::Firearm(gone.id));
    let out = review::mark_verified(&db.conn, &[active, gone]).unwrap();
    assert_eq!((out.marked_count, out.disposed_left_out), (1, 1));
    assert_eq!(dates(&db.conn, gone).1, None);
    let err = review::mark_verified(&db.conn, &[gone]).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn mark_verified_and_undo_are_bounded_and_check_every_id() {
    let db = TestDb::new();
    let one = firearm_ops::create_firearm(&db.conn, &valued("K1", Some(5)), false, None).unwrap();
    let one = RecordRef::Firearm(one.id);
    assert_eq!(review::mark_verified(&db.conn, &[]).unwrap_err().code, "VALIDATION_ERROR");
    let too_many = vec![one; MAX_RECORDS + 1];
    assert_eq!(review::mark_verified(&db.conn, &too_many).unwrap_err().code, "VALIDATION_ERROR");
    let err = review::mark_verified(&db.conn, &[one, RecordRef::Accessory(4242)]).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");
    assert_eq!(dates(&db.conn, one).1, None, "nothing changed");

    let future = VerifiedChange { record: one, previous: Some(days_ago(-3)) };
    assert_eq!(review::restore_verified(&db.conn, &[future]).unwrap_err().code, "VALIDATION_ERROR");
    for loose in ["2025-1-1", "-2025-01-01"] {
        let change = VerifiedChange { record: one, previous: Some(loose.into()) };
        assert_eq!(
            review::restore_verified(&db.conn, &[change]).unwrap_err().code,
            "VALIDATION_ERROR",
            "{loose}"
        );
    }
    // The day as checked: trimmed, and a blank one is never verified.
    let padded = VerifiedChange { record: one, previous: Some(" 2024-02-02 ".into()) };
    review::restore_verified(&db.conn, &[padded]).unwrap();
    assert_eq!(dates(&db.conn, one).1.as_deref(), Some("2024-02-02"));
    let blank = VerifiedChange { record: one, previous: Some(String::new()) };
    review::restore_verified(&db.conn, &[blank]).unwrap();
    assert_eq!(dates(&db.conn, one).1, None);

    let unknown = VerifiedChange { record: RecordRef::Firearm(4242), previous: None };
    assert_eq!(review::restore_verified(&db.conn, &[unknown]).unwrap_err().code, "NOT_FOUND");
    assert_eq!(review::restore_verified(&db.conn, &[]).unwrap_err().code, "VALIDATION_ERROR");
}

// --- The lists' dates and flags (023 FR-014, FR-017; 023 research.md §5) ---------

#[test]
fn the_lists_carry_each_records_dates_and_whether_they_are_out_of_date() {
    let db = TestDb::new();
    let fresh = firearm_ops::create_firearm(&db.conn, &valued("L1", Some(5)), false, None).unwrap();
    let old = firearm_ops::create_firearm(&db.conn, &valued("L2", Some(5)), false, None).unwrap();
    let undated =
        firearm_ops::create_firearm(&db.conn, &valued("L3", Some(5)), false, None).unwrap();
    let no_value = firearm_ops::create_firearm(&db.conn, &valued("L4", None), false, None).unwrap();
    set(&db.conn, RecordRef::Firearm(old.id), "value_updated_on", Some(&days_ago(400)));
    set(&db.conn, RecordRef::Firearm(undated.id), "value_updated_on", None);
    set(&db.conn, RecordRef::Firearm(fresh.id), "verified_on", Some(&today()));

    let listed = firearm_ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    assert_eq!(
        (listed.review_periods.value_months, listed.review_periods.verification_months),
        (12, 12)
    );
    let by_id = |id: i64| {
        listed.groups.iter().flat_map(|g| &g.firearms).find(|f| f.id == id).unwrap().clone()
    };
    assert_eq!(by_id(fresh.id).value_updated_on, Some(today()));
    assert_eq!(by_id(fresh.id).verified_on, Some(today()));
    assert!(!by_id(fresh.id).value_overdue);
    assert!(by_id(old.id).value_overdue, "value 400 days old");
    assert!(by_id(undated.id).value_overdue, "not recorded counts as out of date");
    assert!(!by_id(no_value.id).value_overdue, "no value is never out of date");
    // 039 FR-006: due is about the verification date alone, valued or not.
    assert!(!by_id(fresh.id).verification_due, "verified today");
    assert!(by_id(old.id).verification_due, "never verified");
    assert!(by_id(no_value.id).verification_due, "never verified, with no value");
    set(&db.conn, RecordRef::Firearm(old.id), "verified_on", Some(&days_ago(400)));
    let listed = firearm_ops::list_firearms(&db.conn, &ListFirearmsInput::default()).unwrap();
    let old_now = listed.groups.iter().flat_map(|g| &g.firearms).find(|f| f.id == old.id).unwrap();
    assert!(old_now.verification_due, "verified 400 days ago");

    let optic = accessory_ops::create_accessory(&db.conn, &accessory(Some(5)), None).unwrap();
    let listed =
        accessory_ops::list_accessories(&db.conn, &ListAccessoriesInput::default()).unwrap();
    let summary =
        listed.groups.iter().flat_map(|g| &g.accessories).find(|a| a.id == optic.id).unwrap();
    assert_eq!((summary.value_updated_on.clone(), summary.value_overdue), (Some(today()), false));
    assert!(summary.verification_due, "a new accessory is never verified");
}

// --- Import and export (023 US6, FR-020, FR-021) ------------------------------

mod spreadsheet {
    use super::*;
    use crate::sheets;
    use hoplodex_lib::commands::import_export::{
        ConflictResolution, ImportResult, ImportSessionStore, ops as import_export,
    };
    use hoplodex_lib::services::sandbox::Reach;
    use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
    use support::{csv_file, csv_firearm, firearm_records};
    use tempfile::TempDir;

    fn import(db: &TestDb, store: &ImportSessionStore, contents: &str) -> ImportResult {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("import.csv");
        std::fs::write(&path, contents).unwrap();
        import_export::import_collection(
            &db.conn,
            sheets::read_import(&path),
            store,
            &mut |_, _| {},
        )
        .unwrap()
    }

    fn replace_all(db: &TestDb, store: &ImportSessionStore, result: &ImportResult) {
        let resolutions: Vec<ConflictResolution> = result
            .conflicts
            .iter()
            .map(|c| ConflictResolution {
                conflict_id: c.conflict_id.clone(),
                action: "overwrite".into(),
                with_mounted: Vec::new(),
            })
            .collect();
        import_export::resolve_import_conflicts(
            &db.conn,
            store,
            &result.session_id,
            &resolutions,
            None,
        )
        .unwrap();
    }

    fn by_serial(db: &TestDb, serial: &str) -> (Option<String>, Option<String>) {
        db.conn
            .query_row(
                "SELECT value_updated_on, verified_on FROM firearms WHERE serial_number = ?1",
                [serial],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    #[test]
    fn new_rows_take_the_days_given_or_the_imports_day_023_us6_2_us6_4() {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let result = import(
            &db,
            &store,
            &csv_file(&[
                csv_firearm("Colt", "Python", "N1", &[]),
                csv_firearm(
                    "Colt",
                    "Python",
                    "N2",
                    &[("value_updated", "2025-03-03"), ("last_verified", "2025-08-14")],
                ),
                csv_firearm(
                    "Colt",
                    "Python",
                    "N3",
                    &[("estimated_value", ""), ("last_verified", "")],
                ),
            ]),
        );
        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert_eq!(by_serial(&db, "N1"), (Some(today()), None));
        assert_eq!(by_serial(&db, "N2"), (Some("2025-03-03".into()), Some("2025-08-14".into())));
        assert_eq!(by_serial(&db, "N3"), (None, None));
    }

    #[test]
    fn a_future_day_a_non_date_or_a_day_without_a_value_reports_the_row_023_us6_5() {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let result = import(
            &db,
            &store,
            &csv_file(&[
                csv_firearm("Colt", "Python", "R1", &[("last_verified", &days_ago(-2))]),
                csv_firearm("Colt", "Python", "R2", &[("value_updated", "someday")]),
                csv_firearm(
                    "Colt",
                    "Python",
                    "R3",
                    &[("estimated_value", ""), ("value_updated", "2025-01-01")],
                ),
            ]),
        );
        assert_eq!(result.imported_count, 0);
        let messages: Vec<&str> = result.row_errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(messages.len(), 3, "{messages:?}");
        assert!(
            messages[0].starts_with("last_verified: Last verified can't be in the future"),
            "{messages:?}"
        );
        assert!(messages[1].starts_with("value_updated: "), "{messages:?}");
        assert!(
            messages[2].starts_with("value_updated: Value updated needs an estimated value"),
            "{messages:?}"
        );
    }

    #[test]
    fn a_loosely_written_day_reports_its_row_and_the_rest_import_023_fr_021() {
        // A written day is read as 018 reads one; a signed year, which chrono
        // reads but the column's CHECK refuses, must be its row's error, not a
        // refused write that stops every row after it.
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let result = import(
            &db,
            &store,
            &csv_file(&[
                csv_firearm("Colt", "Python", "L1", &[("value_updated", "2025-1-1")]),
                csv_firearm("Colt", "Python", "L2", &[("last_verified", "-2025-01-01")]),
                csv_firearm("Colt", "Python", "L3", &[("last_verified", "2025-02-02")]),
            ]),
        );
        assert_eq!(result.row_errors.len(), 1, "{:?}", result.row_errors);
        let message = &result.row_errors[0].message;
        assert!(message.starts_with("last_verified: "), "{message}");
        assert!(message.contains("YYYY-MM-DD"), "{message}");
        assert_eq!(result.imported_count, 2);
        assert_eq!(by_serial(&db, "L1").0.as_deref(), Some("2025-01-01"));
        assert_eq!(by_serial(&db, "L3").1.as_deref(), Some("2025-02-02"));
    }

    #[test]
    fn replacing_keeps_the_day_for_the_same_amount_and_clears_a_blank_verification_023_us6_3_us6_4()
    {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        for (serial, value) in [("S1", 500), ("S2", 500)] {
            let input = FirearmInput {
                caliber: "9mm".into(),
                value_updated_on: Some("2024-02-02".into()),
                verified_on: Some("2025-05-05".into()),
                ..valued(serial, Some(value))
            };
            firearm_ops::create_firearm(
                &db.conn,
                &FirearmInput {
                    make: "Glock".into(),
                    model: "19".into(),
                    firearm_type_id: 1,
                    ..input
                },
                false,
                None,
            )
            .unwrap();
        }
        let result = import(
            &db,
            &store,
            &csv_file(&[
                csv_firearm("Glock", "19", "S1", &[("estimated_value", "500")]),
                csv_firearm("Glock", "19", "S2", &[("estimated_value", "750")]),
            ]),
        );
        assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);
        replace_all(&db, &store, &result);
        assert_eq!(by_serial(&db, "S1"), (Some("2024-02-02".into()), None));
        assert_eq!(by_serial(&db, "S2"), (Some(today()), None));
    }

    #[test]
    fn a_sheet_without_either_column_imports_as_before_023_us6_6() {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let result = import(
            &db,
            &store,
            "make,model,serial_number,no_serial_attested,caliber,firearm_type,estimated_value\n\
             Colt,Python,O1,FALSE,.357 Magnum,Handgun,900\n",
        );
        assert!(result.row_errors.is_empty(), "{:?}", result.row_errors);
        assert_eq!(by_serial(&db, "O1"), (Some(today()), None));
    }

    #[test]
    fn an_export_imported_back_keeps_every_date_023_us6_1_sc_006() {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let mut ids = Vec::new();
        for (serial, value_day, verified) in
            [("X1", Some("2024-02-02"), Some("2025-05-05")), ("X2", None, None)]
        {
            let input = FirearmInput {
                value_updated_on: value_day.map(str::to_owned),
                verified_on: verified.map(str::to_owned),
                ..valued(serial, Some(400))
            };
            ids.push(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id);
        }
        // An undated value, as after the upgrade.
        set(&db.conn, RecordRef::Firearm(ids[1]), "value_updated_on", None);
        let dest = TempDir::new().unwrap();
        let exported = import_export::export_collection(
            &db.conn,
            dest.path(),
            "dates",
            SpreadsheetFormat::Csv,
            &firearm_records(&ids),
            &mut |_, _| {},
            &Reach::Unconfined,
        )
        .unwrap();
        let mut reader = csv::Reader::from_path(&exported.spreadsheet_path).unwrap();
        let headers = reader.headers().unwrap().clone();
        let at = |name: &str| headers.iter().position(|h| h == name).unwrap();
        assert_eq!(at("value_updated"), at("estimated_value") + 1);
        assert_eq!(at("last_verified"), at("acquisition_price") + 1);
        let rows: Vec<_> = reader.records().map(Result::unwrap).collect();
        assert_eq!(
            (&rows[0][at("value_updated")], &rows[0][at("last_verified")]),
            ("2024-02-02", "2025-05-05")
        );
        assert_eq!((&rows[1][at("value_updated")], &rows[1][at("last_verified")]), ("", ""));

        let result = import_export::import_collection(
            &db.conn,
            sheets::read_import(&exported.spreadsheet_path),
            &store,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(result.conflicts.len(), 2, "{:?}", result.row_errors);
        replace_all(&db, &store, &result);
        assert_eq!(by_serial(&db, "X1"), (Some("2024-02-02".into()), Some("2025-05-05".into())));
        assert_eq!(by_serial(&db, "X2"), (None, None), "an undated value stays undated");
    }

    #[test]
    fn a_changed_amount_keeps_the_sheets_day_on_replace_023_fr_021() {
        let db = TestDb::new();
        let store = ImportSessionStore::new();
        let input =
            FirearmInput { value_updated_on: Some("2025-03-03".into()), ..valued("V1", Some(500)) };
        let id = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id;
        let dest = TempDir::new().unwrap();
        let exported = import_export::export_collection(
            &db.conn,
            dest.path(),
            "dates",
            SpreadsheetFormat::Csv,
            &firearm_records(&[id]),
            &mut |_, _| {},
            &Reach::Unconfined,
        )
        .unwrap();
        let mut reader = csv::Reader::from_path(&exported.spreadsheet_path).unwrap();
        let headers = reader.headers().unwrap().clone();
        let value = headers.iter().position(|h| h == "estimated_value").unwrap();
        let mut row: Vec<String> =
            reader.records().next().unwrap().unwrap().iter().map(str::to_owned).collect();
        row[value] = "550".into();
        let mut writer = csv::Writer::from_path(&exported.spreadsheet_path).unwrap();
        writer.write_record(&headers).unwrap();
        writer.write_record(&row).unwrap();
        writer.flush().unwrap();

        let result = import_export::import_collection(
            &db.conn,
            sheets::read_import(&exported.spreadsheet_path),
            &store,
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(result.conflicts.len(), 1, "{:?}", result.row_errors);
        replace_all(&db, &store, &result);
        let value: i64 = db
            .conn
            .query_row("SELECT estimated_value FROM firearms WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(value, 550);
        assert_eq!(by_serial(&db, "V1").0.as_deref(), Some("2025-03-03"));
    }
}

// --- The search index after the step's narrowed triggers (023 research.md §4) ---

/// One column of a record set alone: (the table's column, the index column
/// it feeds, its value before and after as SQL, a word only the old value
/// indexes, a word only the new one does).
type IndexedColumn =
    (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

const FIREARM_INDEXED: &[IndexedColumn] = &[
    ("make", "make", "'oldmake'", "'newmake'", "oldmake", "newmake"),
    ("model", "model", "'oldmodel'", "'newmodel'", "oldmodel", "newmodel"),
    ("nickname", "nickname", "'oldnick'", "'newnick'", "oldnick", "newnick"),
    ("serial_number", "serial_number", "'oldserial'", "'newserial'", "oldserial", "newserial"),
    ("caliber", "caliber", "'oldcaliber'", "'newcaliber'", "oldcaliber", "newcaliber"),
    ("notes", "notes", "'oldnotes'", "'newnotes'", "oldnotes", "newnotes"),
    ("accessories", "accessories", "'oldaccs'", "'newaccs'", "oldaccs", "newaccs"),
    ("finish", "finish", "'oldfinish'", "'newfinish'", "oldfinish", "newfinish"),
    ("firearm_type_id", "firearm_type_name", "1", "3", "Handgun", "Shotgun"),
    ("origin", "origin", "'imported'", "'domestic'", "Imported", "Domestic"),
    ("year_of_manufacture", "year_of_manufacture", "1911", "1942", "1911", "1942"),
    (
        "country_of_manufacture",
        "country_of_manufacture",
        "'oldcountry'",
        "'newcountry'",
        "oldcountry",
        "newcountry",
    ),
    (
        "importer_name",
        "importer_name",
        "'oldimporter'",
        "'newimporter'",
        "oldimporter",
        "newimporter",
    ),
    (
        "original_make",
        "original_make",
        "'oldorigmake'",
        "'neworigmake'",
        "oldorigmake",
        "neworigmake",
    ),
    (
        "original_model",
        "original_model",
        "'oldorigmodel'",
        "'neworigmodel'",
        "oldorigmodel",
        "neworigmodel",
    ),
    (
        "original_serial_number",
        "original_serial_number",
        "'oldorigserial'",
        "'neworigserial'",
        "oldorigserial",
        "neworigserial",
    ),
    ("cartridge", "cartridge", "'oldcartridge'", "'newcartridge'", "oldcartridge", "newcartridge"),
    ("action_type_id", "action_type_name", "2", "4", "Revolver", "Lever action"),
    ("registration_class_id", "registered_as", "4", "5", "Any other weapon", "Machine gun"),
    ("registration_form", "registration_form", "'oldform'", "'newform'", "oldform", "newform"),
    ("registered_to", "registered_to", "'oldowner'", "'newowner'", "oldowner", "newowner"),
    // 027 FR-012.
    (
        "acquisition_source",
        "acquisition_source",
        "'oldsource'",
        "'newsource'",
        "oldsource",
        "newsource",
    ),
    ("acquisition_type", "acquisition_type_name", "'inherited'", "'traded'", "Inherited", "Traded"),
];

const ACCESSORY_INDEXED: &[IndexedColumn] = &[
    // 027 FR-012.
    ("acquisition_type", "acquisition_type_name", "'inherited'", "'traded'", "Inherited", "Traded"),
    ("accessory_kind_id", "kind_name", "1", "3", "Optic", "Magazine"),
    ("make", "make", "'oldmake'", "'newmake'", "oldmake", "newmake"),
    ("model", "model", "'oldmodel'", "'newmodel'", "oldmodel", "newmodel"),
    ("serial_number", "serial_number", "'oldserial'", "'newserial'", "oldserial", "newserial"),
    ("caliber", "caliber", "'oldcaliber'", "'newcaliber'", "oldcaliber", "newcaliber"),
    ("cartridge", "cartridge", "'oldcartridge'", "'newcartridge'", "oldcartridge", "newcartridge"),
    (
        "acquisition_source",
        "acquisition_source",
        "'oldsource'",
        "'newsource'",
        "oldsource",
        "newsource",
    ),
    ("notes", "notes", "'oldnotes'", "'newnotes'", "oldnotes", "newnotes"),
];

/// docs/attack-surface.md plaintext-lifetime: setting any one column a search
/// index reads re-indexes the record, so its earlier text can't be found
/// (023 research.md §4's narrowed triggers).
#[test]
fn the_search_triggers_still_fire_for_every_column_they_index() {
    let db = TestDb::new();
    let stamp = "'2025-01-01T00:00:00Z'";
    // The rest of each record: imported and classified, so every column above
    // may hold a value; a make, model and serial of its own.
    let firearm_base = |n: usize| {
        vec![
            ("make", format!("'basemake{n}'")),
            ("model", "'basemodel'".to_string()),
            ("serial_number", format!("'baseserial{n}'")),
            ("caliber", "'basecaliber'".to_string()),
            ("firearm_type_id", "2".to_string()),
            ("origin", "'imported'".to_string()),
            ("registration_class_id", "1".to_string()),
        ]
    };
    let accessory_base = |_: usize| {
        vec![
            ("make", "'basemake'".to_string()),
            ("model", "'basemodel'".to_string()),
            ("accessory_kind_id", "12".to_string()),
        ]
    };
    for (table, index, cases, base, uid_from) in [
        (
            "firearms",
            "firearms_fts",
            FIREARM_INDEXED,
            &firearm_base as &dyn Fn(usize) -> Vec<(&'static str, String)>,
            1,
        ),
        ("accessories", "accessories_fts", ACCESSORY_INDEXED, &accessory_base, 1001),
    ] {
        let columns: std::collections::BTreeSet<String> = db
            .conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{index}')"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let covered: std::collections::BTreeSet<String> =
            cases.iter().map(|case| case.1.to_string()).collect();
        assert_eq!(covered, columns, "a case for every column {index} indexes");

        for (n, &(column, indexed, before, after, old_word, new_word)) in cases.iter().enumerate() {
            let mut values = base(n);
            values.retain(|(name, _)| *name != column);
            values.push((column, before.to_string()));
            values.push(("uid", format!("'00000000-0000-4000-8000-{:012x}'", uid_from + n)));
            values.push(("created_at", stamp.to_string()));
            values.push(("updated_at", stamp.to_string()));
            let (names, literals): (Vec<&str>, Vec<String>) = values.into_iter().unzip();
            db.conn
                .execute(
                    &format!(
                        "INSERT INTO {table} ({}) VALUES ({})",
                        names.join(", "),
                        literals.join(", ")
                    ),
                    [],
                )
                .unwrap_or_else(|err| panic!("{table}.{column}: {err}"));
            let id = db.conn.last_insert_rowid();
            let finds = |word: &str| -> bool {
                db.conn
                    .query_row(
                        &format!(
                            "SELECT count(*) FROM {index} WHERE {index} MATCH ?1 AND rowid = ?2"
                        ),
                        rusqlite::params![format!("{indexed} : \"{word}\""), id],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap()
                    > 0
            };
            assert!(finds(old_word), "{table}.{column} is indexed before the edit");

            db.conn
                .execute(&format!("UPDATE {table} SET {column} = {after} WHERE id = ?1"), [id])
                .unwrap_or_else(|err| panic!("{table}.{column}: {err}"));
            assert!(finds(new_word), "{table}.{column}: the new text is found");
            assert!(!finds(old_word), "{table}.{column}: the old text is gone from {index}");
            db.conn
                .execute(&format!("INSERT INTO {index} ({index}) VALUES ('integrity-check')"), [])
                .unwrap_or_else(|err| panic!("{table}.{column}: {index}: {err}"));
        }
    }
}

#[test]
fn an_edit_still_reindexes_and_marking_verified_leaves_the_index_whole() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &valued("IX1", Some(5)), false, None).unwrap();
    let edited = FirearmInput { notes: Some("zebrawood stock".into()), ..valued("IX1", Some(5)) };
    firearm_ops::update_firearm(&db.conn, created.id, &edited, false).unwrap();
    let found = |query: &str| {
        firearm_ops::list_firearms(
            &db.conn,
            &ListFirearmsInput { query: Some(query.into()), ..Default::default() },
        )
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| &g.firearms)
        .any(|f| f.id == created.id)
    };
    assert!(found("zebrawood"), "an edit re-indexes the record");
    review::mark_verified(&db.conn, &[RecordRef::Firearm(created.id)]).unwrap();
    assert!(found("zebrawood"));
    for index in ["firearms_fts", "accessories_fts"] {
        db.conn
            .execute(&format!("INSERT INTO {index} ({index}) VALUES ('integrity-check')"), [])
            .unwrap_or_else(|err| panic!("{index}: {err}"));
    }
}

// --- The lists' filters by date (023 FR-014; 023 US2-1, US4-2) ---------------

mod filters {
    use super::*;
    use hoplodex_lib::services::review_dates::ReviewFilter;

    fn listed(db: &TestDb, input: ListFirearmsInput) -> Vec<String> {
        let mut serials: Vec<String> = firearm_ops::list_firearms(&db.conn, &input)
            .unwrap()
            .groups
            .iter()
            .flat_map(|g| &g.firearms)
            .filter_map(|f| f.serial_number.clone())
            .collect();
        serials.sort();
        serials
    }

    /// Firearms dated today, 8 months, 2 years and not recorded, one with no
    /// value, and one disposed and never verified.
    fn seeded() -> TestDb {
        let db = TestDb::new();
        for (serial, value, value_day, verified_day) in [
            ("T-TODAY", Some(5), Some(0), Some(0)),
            ("T-8MO", Some(5), Some(240), Some(240)),
            ("T-2Y", Some(5), Some(730), Some(730)),
            ("T-UNDATED", Some(5), None, None),
            ("T-NOVALUE", None, None, Some(10)),
        ] {
            let created =
                firearm_ops::create_firearm(&db.conn, &valued(serial, value), false, None).unwrap();
            let record = RecordRef::Firearm(created.id);
            if value.is_some() {
                set(&db.conn, record, "value_updated_on", value_day.map(days_ago).as_deref());
            }
            set(&db.conn, record, "verified_on", verified_day.map(days_ago).as_deref());
        }
        let gone =
            firearm_ops::create_firearm(&db.conn, &valued("T-GONE", Some(5)), false, None).unwrap();
        set(&db.conn, RecordRef::Firearm(gone.id), "value_updated_on", Some(&days_ago(900)));
        db.conn.execute("UPDATE firearms SET status = 'disposed', disposition_type = 'sold', disposition_recipient = 'J', disposition_date = '2025-01-01' WHERE id = ?1", [gone.id]).unwrap();
        db
    }

    #[test]
    fn value_updated_over_the_period_lists_old_and_undated_values_only() {
        let db = seeded();
        let over = |include_disposed| ListFirearmsInput {
            value_updated: ReviewFilter::Over,
            include_disposed,
            ..Default::default()
        };
        assert_eq!(listed(&db, over(false)), ["T-2Y", "T-UNDATED"]);
        // 021 FR-003: a disposed record only while Disposed is on Show.
        assert_eq!(listed(&db, over(true)), ["T-2Y", "T-GONE", "T-UNDATED"]);
        // A shorter period takes in the 8-month value (023 US4-2).
        db.conn.execute("UPDATE collection_settings SET value_review_months = 6", []).unwrap();
        assert_eq!(listed(&db, over(false)), ["T-2Y", "T-8MO", "T-UNDATED"]);
    }

    #[test]
    fn last_verified_over_the_period_lists_old_and_never_verified_items() {
        let db = seeded();
        let input = ListFirearmsInput { last_verified: ReviewFilter::Over, ..Default::default() };
        assert_eq!(listed(&db, input), ["T-2Y", "T-UNDATED"]);
        db.conn
            .execute("UPDATE collection_settings SET verification_review_months = 6", [])
            .unwrap();
        let input = ListFirearmsInput { last_verified: ReviewFilter::Over, ..Default::default() };
        assert_eq!(listed(&db, input), ["T-2Y", "T-8MO", "T-UNDATED"]);
    }

    #[test]
    fn the_date_filters_combine_with_each_other_and_a_search() {
        let db = seeded();
        let both = ListFirearmsInput {
            value_updated: ReviewFilter::Over,
            last_verified: ReviewFilter::Over,
            ..Default::default()
        };
        assert_eq!(listed(&db, both.clone()), ["T-2Y", "T-UNDATED"]);
        let searched = ListFirearmsInput { query: Some("T-2Y".into()), ..both };
        assert_eq!(listed(&db, searched), ["T-2Y"]);
        assert_eq!(
            listed(&db, ListFirearmsInput::default()).len(),
            5,
            "Any lists every active one"
        );
    }

    #[test]
    fn the_accessories_list_filters_the_same_way() {
        let db = TestDb::new();
        let old = accessory_ops::create_accessory(&db.conn, &accessory(Some(5)), None).unwrap();
        let fresh = accessory_ops::create_accessory(&db.conn, &accessory(Some(5)), None).unwrap();
        set(&db.conn, RecordRef::Accessory(old.id), "value_updated_on", Some(&days_ago(500)));
        set(&db.conn, RecordRef::Accessory(fresh.id), "verified_on", Some(&days_ago(1)));
        let ids = |input: ListAccessoriesInput| -> Vec<i64> {
            accessory_ops::list_accessories(&db.conn, &input)
                .unwrap()
                .groups
                .iter()
                .flat_map(|g| &g.accessories)
                .map(|a| a.id)
                .collect()
        };
        let value =
            ListAccessoriesInput { value_updated: ReviewFilter::Over, ..Default::default() };
        assert_eq!(ids(value), [old.id]);
        let verified =
            ListAccessoriesInput { last_verified: ReviewFilter::Over, ..Default::default() };
        assert_eq!(ids(verified), [old.id]);
    }
}
