//! Integration tests for 001 US1's create/edit/dispose/delete
//! lifecycle (001 US1-1 to US1-5), run against a real
//! temporary SQLCipher database — no mocks, per the constitution.

use crate::support;

use hoplodex_lib::commands::firearms::{DisposeInput, ops};
use hoplodex_lib::models::firearm::{DispositionType, FirearmInput, FirearmStatus};
use support::TestDb;

fn sample_input() -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: "Glock".into(),
        model: "19".into(),
        serial_number: Some("ABC123".into()),
        no_serial_attested: false,
        caliber: "9mm".into(),
        firearm_type_id: 1,
        notes: None,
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
fn scenario_1_create_firearm_persists_all_core_fields() {
    let db = TestDb::new();

    let created =
        ops::create_firearm(&db.conn, &sample_input(), false, None).expect("create should succeed");

    assert!(created.id > 0);
    assert_eq!(created.make, "Glock");
    assert_eq!(created.model, "19");
    assert_eq!(created.serial_number.as_deref(), Some("ABC123"));
    assert_eq!(created.caliber, "9mm");
    assert_eq!(created.firearm_type_id, 1);

    // Reopening (a fresh query, not the in-memory struct) confirms it
    // actually persisted rather than merely being echoed back.
    let reopened = ops::get_firearm(&db.conn, created.id).expect("firearm should be found");
    assert_eq!(reopened.make, "Glock");
    assert_eq!(reopened.serial_number.as_deref(), Some("ABC123"));
}

#[test]
fn scenario_2_editing_a_field_persists_on_reopen() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let mut edited = sample_input();
    edited.notes = Some("scratch on left side".into());
    let updated = ops::update_firearm(&db.conn, created.id, &edited, false).unwrap();
    assert_eq!(updated.notes.as_deref(), Some("scratch on left side"));

    let reopened = ops::get_firearm(&db.conn, created.id).unwrap();
    assert_eq!(reopened.notes.as_deref(), Some("scratch on left side"));
}

#[test]
fn scenario_3_acquisition_details_are_saved_and_shown() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let mut edited = sample_input();
    edited.acquisition_source = Some("Local gun shop".into());
    edited.acquisition_date = Some("2025-03-01".into());
    edited.acquisition_price = Some(45000);
    let updated = ops::update_firearm(&db.conn, created.id, &edited, false).unwrap();

    assert_eq!(updated.acquisition_source.as_deref(), Some("Local gun shop"));
    assert_eq!(updated.acquisition_date.as_deref(), Some("2025-03-01"));
    assert_eq!(updated.acquisition_price, Some(45000));
}

#[test]
fn scenario_4_disposing_flips_status_and_retains_history() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let disposed = ops::dispose_firearm(
        &db.conn,
        created.id,
        &DisposeInput {
            disposition_type: DispositionType::Sold,
            recipient: "Jane Doe".into(),
            date: "2025-06-15".into(),
            price: 40000,
            with_mounted: Vec::new(),
        },
    )
    .expect("dispose should succeed");

    assert_eq!(disposed.status, FirearmStatus::Disposed);
    assert_eq!(disposed.disposition_type, Some(DispositionType::Sold));
    assert_eq!(disposed.disposition_recipient.as_deref(), Some("Jane Doe"));
    assert_eq!(disposed.disposition_date.as_deref(), Some("2025-06-15"));
    assert_eq!(disposed.disposition_price, Some(40000));
    // Full history retained: original identifying fields untouched.
    assert_eq!(disposed.make, "Glock");
    assert_eq!(disposed.serial_number.as_deref(), Some("ABC123"));
}

#[test]
fn scenario_5_delete_requires_confirmation_then_removes_the_record() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let unconfirmed = ops::delete_firearm(&db.conn, created.id, false);
    assert!(unconfirmed.is_err(), "delete without confirmation must be blocked");
    assert!(ops::get_firearm(&db.conn, created.id).is_ok(), "record must still exist");

    let confirmed =
        ops::delete_firearm(&db.conn, created.id, true).expect("confirmed delete should succeed");
    assert!(confirmed.deleted);
    assert!(ops::get_firearm(&db.conn, created.id).is_err(), "record must be gone");
}

#[test]
fn deleting_a_firearm_cascades_to_its_photos_and_documents() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    db.conn
        .execute(
            "INSERT INTO photos (uid, firearm_id, original_bytes, original_filename, mime_type, thumbnail_bytes, sort_order, created_at)
             VALUES (?2, ?1, x'00', 'a.jpg', 'image/jpeg', x'00', 0, datetime('now'))",
            rusqlite::params![created.id, support::uid()],
        )
        .unwrap();
    db.conn
        .execute(
            "INSERT INTO document_attachments (uid, firearm_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?2, ?1, x'00', 'a.pdf', 'application/pdf', datetime('now'))",
            rusqlite::params![created.id, support::uid()],
        )
        .unwrap();

    ops::delete_firearm(&db.conn, created.id, true).unwrap();

    let photo_count: i64 = db
        .conn
        .query_row("SELECT count(*) FROM photos WHERE firearm_id = ?1", [created.id], |r| r.get(0))
        .unwrap();
    let doc_count: i64 = db
        .conn
        .query_row(
            "SELECT count(*) FROM document_attachments WHERE firearm_id = ?1",
            [created.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(photo_count, 0);
    assert_eq!(doc_count, 0);
}

// --- Date rules (001 FR-003 / FR-004, US1-13, US1-14) ---

fn today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

fn iso(date: jiff::civil::Date) -> String {
    date.strftime("%Y-%m-%d").to_string()
}

fn dispose_input(date: &str) -> DisposeInput {
    DisposeInput {
        disposition_type: DispositionType::Sold,
        recipient: "Jane Doe".into(),
        date: date.into(),
        price: 40000,
        with_mounted: Vec::new(),
    }
}

#[test]
fn scenario_13_a_future_acquisition_date_is_blocked_but_today_and_earlier_are_accepted() {
    let db = TestDb::new();

    let mut future = sample_input();
    future.acquisition_date = Some(iso(today() + jiff::Span::new().days(1)));
    let err = ops::create_firearm(&db.conn, &future, false, None)
        .expect_err("future date must be blocked");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(err.field_errors.as_ref().unwrap().contains_key("acquisitionDate"));

    let mut current = sample_input();
    current.acquisition_date = Some(iso(today()));
    assert!(ops::create_firearm(&db.conn, &current, false, None).is_ok(), "today is allowed");

    let mut past = sample_input();
    past.serial_number = Some("PAST-1".into());
    past.acquisition_date = Some("1968-10-22".into());
    assert!(ops::create_firearm(&db.conn, &past, false, None).is_ok());
}

/// #197 (owner, 2026-12-03): a signed five-digit year, which chrono read as a
/// day in the future, is no date now; a day before year 1 still reads.
#[test]
fn a_year_past_9999_is_not_a_date_and_one_before_year_1_still_is() {
    let db = TestDb::new();

    let mut far = sample_input();
    far.acquisition_date = Some("+12024-01-01".into());
    let err = ops::create_firearm(&db.conn, &far, false, None).expect_err("a five-digit year");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(
        err.field_errors.as_ref().unwrap().get("acquisitionDate").map(String::as_str),
        Some("Acquisition date must be a date in YYYY-MM-DD format.")
    );

    let mut early = sample_input();
    early.acquisition_date = Some("-0001-01-01".into());
    let created = ops::create_firearm(&db.conn, &early, false, None).unwrap();
    assert_eq!(created.acquisition_date.as_deref(), Some("-0001-01-01"));
}

#[test]
fn scenario_13_a_future_acquisition_date_is_blocked_on_update_too() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let mut edited = sample_input();
    edited.acquisition_date = Some(iso(today() + jiff::Span::new().days(30)));
    let err = ops::update_firearm(&db.conn, created.id, &edited, false).expect_err("blocked");
    assert!(err.field_errors.as_ref().unwrap().contains_key("acquisitionDate"));
    assert_eq!(ops::get_firearm(&db.conn, created.id).unwrap().acquisition_date, None);
}

#[test]
fn scenario_13_a_future_disposition_date_is_blocked_on_dispose_and_update() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();
    let tomorrow = iso(today() + jiff::Span::new().days(1));

    let err = ops::dispose_firearm(&db.conn, created.id, &dispose_input(&tomorrow))
        .expect_err("future disposition date must be blocked");
    assert!(err.field_errors.as_ref().unwrap().contains_key("dispositionDate"));
    assert_eq!(ops::get_firearm(&db.conn, created.id).unwrap().status, FirearmStatus::Active);

    let mut edited = sample_input();
    edited.status = FirearmStatus::Disposed;
    edited.disposition_type = Some(DispositionType::Sold);
    edited.disposition_recipient = Some("Jane Doe".into());
    edited.disposition_date = Some(tomorrow);
    edited.disposition_price = Some(1);
    let err = ops::update_firearm(&db.conn, created.id, &edited, false).expect_err("blocked");
    assert!(err.field_errors.as_ref().unwrap().contains_key("dispositionDate"));

    assert!(ops::dispose_firearm(&db.conn, created.id, &dispose_input(&iso(today()))).is_ok());
}

#[test]
fn scenario_14_a_disposition_before_the_acquisition_date_is_blocked() {
    let db = TestDb::new();
    let mut input = sample_input();
    input.acquisition_date = Some("2025-03-01".into());
    let created = ops::create_firearm(&db.conn, &input, false, None).unwrap();

    let err = ops::dispose_firearm(&db.conn, created.id, &dispose_input("2025-02-28"))
        .expect_err("disposition before acquisition must be blocked");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(err.field_errors.as_ref().unwrap().contains_key("dispositionDate"));
    assert_eq!(ops::get_firearm(&db.conn, created.id).unwrap().status, FirearmStatus::Active);

    // The same day is fine.
    let disposed = ops::dispose_firearm(&db.conn, created.id, &dispose_input("2025-03-01"));
    assert!(disposed.is_ok());
}

#[test]
fn a_disposition_date_is_not_compared_when_there_is_no_acquisition_date() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();
    assert!(ops::dispose_firearm(&db.conn, created.id, &dispose_input("1990-01-01")).is_ok());
}

#[test]
fn a_date_that_is_not_a_real_calendar_date_is_rejected() {
    let db = TestDb::new();
    let mut input = sample_input();
    input.acquisition_date = Some("03/01/2025".into());
    let err = ops::create_firearm(&db.conn, &input, false, None).expect_err("not YYYY-MM-DD");
    assert!(err.field_errors.as_ref().unwrap().contains_key("acquisitionDate"));
}

// --- Whole-dollar amounts (001 FR-037, US1-16) ---

fn assert_field_error(err: &hoplodex_lib::commands::CommandError, field: &str) {
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(
        err.field_errors.as_ref().is_some_and(|fields| fields.contains_key(field)),
        "expected a field error for {field}, got {err:?}"
    );
}

#[test]
fn a_negative_amount_is_rejected_on_create_and_update_with_a_field_error() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    type Set = fn(&mut FirearmInput);
    let cases: [(&str, Set); 2] = [
        ("estimatedValue", |i| i.estimated_value = Some(-1)),
        ("acquisitionPrice", |i| i.acquisition_price = Some(-5)),
    ];
    for (field, set) in cases {
        let mut bad = sample_input();
        bad.serial_number = Some(format!("NEG-{field}"));
        set(&mut bad);
        assert_field_error(
            &ops::create_firearm(&db.conn, &bad, false, None).expect_err("create"),
            field,
        );
        assert_field_error(
            &ops::update_firearm(&db.conn, created.id, &bad, false).expect_err("update"),
            field,
        );
    }

    let mut bad_price = sample_input();
    bad_price.status = FirearmStatus::Disposed;
    bad_price.disposition_type = Some(DispositionType::Sold);
    bad_price.disposition_recipient = Some("Jane Doe".into());
    bad_price.disposition_date = Some("2025-01-01".into());
    bad_price.disposition_price = Some(-1);
    let err = ops::update_firearm(&db.conn, created.id, &bad_price, false).expect_err("update");
    assert_field_error(&err, "dispositionPrice");

    assert_eq!(ops::get_firearm(&db.conn, created.id).unwrap().estimated_value, Some(50000));
}

#[test]
fn a_negative_disposition_price_is_rejected_by_dispose_firearm() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    let mut input = dispose_input("2025-01-01");
    input.price = -40000;
    let err = ops::dispose_firearm(&db.conn, created.id, &input).expect_err("negative price");
    assert_field_error(&err, "dispositionPrice");
    assert_eq!(ops::get_firearm(&db.conn, created.id).unwrap().status, FirearmStatus::Active);
}

#[test]
fn a_zero_amount_is_a_valid_whole_dollar_amount() {
    let db = TestDb::new();
    let mut input = sample_input();
    input.estimated_value = Some(0);
    let created = ops::create_firearm(&db.conn, &input, false, None).unwrap();
    assert_eq!(created.estimated_value, Some(0));
}

#[test]
fn an_amount_is_stored_as_the_whole_dollars_entered() {
    let db = TestDb::new();
    let mut input = sample_input();
    input.estimated_value = Some(1250);
    let created = ops::create_firearm(&db.conn, &input, false, None).unwrap();

    let stored: i64 = db
        .conn
        .query_row("SELECT estimated_value FROM firearms WHERE id = ?1", [created.id], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, 1250, "the column holds dollars, not cents");
}

#[test]
fn a_fractional_amount_is_refused_when_the_arguments_are_decoded_never_rounded() {
    let mut input = serde_json::json!({
        "make": "Glock", "model": "19", "serialNumber": "ABC123", "noSerialAttested": false,
        "caliber": "9mm", "firearmTypeId": 1, "status": "active", "estimatedValue": 1250
    });
    assert!(serde_json::from_value::<FirearmInput>(input.clone()).is_ok());

    for field in
        ["estimatedValue", "acquisitionPrice", "dispositionPrice", "scheduledCoverageAmount"]
    {
        input[field] = serde_json::json!(1250.5);
        assert!(
            serde_json::from_value::<FirearmInput>(input.clone()).is_err(),
            "{field}=1250.5 must not decode"
        );
        input.as_object_mut().unwrap().remove(field);
    }

    let dispose = serde_json::json!({
        "dispositionType": "sold", "recipient": "Jane", "date": "2025-01-01", "price": 400.5
    });
    assert!(serde_json::from_value::<DisposeInput>(dispose).is_err());
}

#[test]
fn the_database_itself_refuses_a_negative_amount() {
    let db = TestDb::new();
    let created = ops::create_firearm(&db.conn, &sample_input(), false, None).unwrap();

    for column in ["estimated_value", "acquisition_price", "disposition_price"] {
        let result = db
            .conn
            .execute(&format!("UPDATE firearms SET {column} = -1 WHERE id = ?1"), [created.id]);
        assert!(result.is_err(), "{column} must have a >= 0 CHECK");
    }
    let result = db.conn.execute(
        "INSERT INTO disposition_history (firearm_id, disposition_type, disposition_recipient,
            disposition_date, disposition_price, reversed_at)
         VALUES (?1, 'sold', 'Jane', '2025-01-01', -1, '2025-01-02')",
        [created.id],
    );
    assert!(result.is_err(), "disposition_history.disposition_price must have a >= 0 CHECK");
}
