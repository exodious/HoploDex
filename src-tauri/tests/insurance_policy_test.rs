//! Integration tests for InsurancePolicy create/update — the optional
//! blanket limit and the at-most-one-blanket-policy-in-force rule (001 FR-027,
//! FR-036, US3-12) — and schedule-only coverage
//! assignment (001 FR-014), run against a real temporary SQLCipher database.
//! Deleting a policy is covered in `policy_deletion_test.rs`.

use crate::support;

use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use support::{TestDb, firearm, policy};

fn blanket(
    name: &str,
    start: &str,
    end: &str,
) -> hoplodex_lib::models::insurance_policy::InsurancePolicyInput {
    policy(name, start, end, Some(500_000))
}

#[test]
fn creates_and_updates_a_policy() {
    let db = TestDb::new();
    let created =
        insurance_ops::create_policy(&db.conn, &blanket("Homeowners", "2025-01-01", "2026-01-01"))
            .unwrap();
    assert_eq!(created.name, "Homeowners");
    assert_eq!(created.blanket_coverage_limit, Some(500_000));

    let mut edited = blanket("Homeowners (updated)", "2025-01-01", "2026-01-01");
    edited.policy_number = "POL-2".into();
    let updated = insurance_ops::update_policy(&db.conn, created.id, &edited).unwrap();
    assert_eq!(updated.name, "Homeowners (updated)");
    assert_eq!(updated.policy_number, "POL-2");
}

#[test]
fn the_blanket_limit_is_optional_so_a_policy_can_be_schedule_only() {
    let db = TestDb::new();
    let created = insurance_ops::create_policy(
        &db.conn,
        &policy("Collectibles rider", "2025-01-01", "2026-01-01", None),
    )
    .unwrap();

    assert_eq!(created.blanket_coverage_limit, None);
    let reloaded = insurance_ops::get_policy(&db.conn, created.id).unwrap();
    assert_eq!(reloaded.blanket_coverage_limit, None);
}

#[test]
fn a_negative_blanket_limit_is_rejected() {
    let db = TestDb::new();
    let err = insurance_ops::create_policy(
        &db.conn,
        &policy("Bad", "2025-01-01", "2026-01-01", Some(-1)),
    )
    .expect_err("negative limit");
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn rejects_an_end_date_not_after_the_start_date() {
    let db = TestDb::new();
    let err = insurance_ops::create_policy(&db.conn, &blanket("Bad", "2025-01-01", "2024-01-01"))
        .expect_err("should be rejected");
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn scenario_12_overlapping_blanket_policies_are_blocked_naming_the_other_policy() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Old policy", "2025-01-01", "2026-01-01"))
        .unwrap();

    let err =
        insurance_ops::create_policy(&db.conn, &blanket("New policy", "2025-12-01", "2026-12-01"))
            .expect_err("a month of overlap");

    assert_eq!(err.code, "VALIDATION_ERROR");
    let text = format!("{} {:?}", err.message, err.field_errors);
    assert!(text.contains("Old policy"), "the message names the other policy: {text}");
    // The error lands on the Coverage starts field, so the form can show it there.
    let fields = err.field_errors.as_ref().expect("a field error");
    assert!(fields["effectiveStartDate"].contains("Old policy"), "{fields:?}");
    assert_eq!(fields.len(), 1, "only the start date is blamed: {fields:?}");
    assert_eq!(insurance_ops::list_policies(&db.conn).unwrap().len(), 1, "nothing was saved");
}

#[test]
fn scenario_12_a_shared_boundary_day_is_accepted() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Old", "2025-01-01", "2026-01-01")).unwrap();

    // The day one policy ends is the day the next begins.
    let renewal =
        insurance_ops::create_policy(&db.conn, &blanket("Renewal", "2026-01-01", "2027-01-01"));
    assert!(renewal.is_ok(), "{renewal:?}");
}

#[test]
fn more_than_one_shared_day_is_an_overlap() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Old", "2025-01-01", "2026-01-02")).unwrap();

    let err =
        insurance_ops::create_policy(&db.conn, &blanket("Renewal", "2026-01-01", "2027-01-01"))
            .expect_err("two days shared");
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn a_policy_that_fully_contains_or_sits_inside_another_overlaps_it() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Middle", "2025-06-01", "2025-09-01")).unwrap();

    assert!(
        insurance_ops::create_policy(&db.conn, &blanket("Wider", "2025-01-01", "2026-01-01"))
            .is_err()
    );
    assert!(
        insurance_ops::create_policy(&db.conn, &blanket("Inside", "2025-07-01", "2025-08-01"))
            .is_err()
    );
}

#[test]
fn schedule_only_policies_never_conflict_with_a_blanket_policy() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Blanket", "2025-01-01", "2026-01-01"))
        .unwrap();

    let rider = policy("Rider", "2025-03-01", "2025-12-01", None);
    assert!(insurance_ops::create_policy(&db.conn, &rider).is_ok());
    let another = policy("Another rider", "2025-03-01", "2025-12-01", None);
    assert!(insurance_ops::create_policy(&db.conn, &another).is_ok());
}

#[test]
fn an_edit_that_would_create_an_overlap_is_blocked() {
    let db = TestDb::new();
    let first =
        insurance_ops::create_policy(&db.conn, &blanket("First", "2025-01-01", "2026-01-01"))
            .unwrap();
    let second =
        insurance_ops::create_policy(&db.conn, &blanket("Second", "2026-01-01", "2027-01-01"))
            .unwrap();

    // Renewal: pushing the first policy's end date into the second.
    let err = insurance_ops::update_policy(
        &db.conn,
        first.id,
        &blanket("First", "2025-01-01", "2026-06-01"),
    )
    .expect_err("extends into the second policy");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(format!("{err:?}").contains("Second"));

    // Moving the second policy's start back into the first.
    assert!(
        insurance_ops::update_policy(
            &db.conn,
            second.id,
            &blanket("Second", "2025-06-01", "2027-01-01")
        )
        .is_err()
    );

    // Unchanged dates, or other edits, are fine: a policy never conflicts with itself.
    assert!(
        insurance_ops::update_policy(
            &db.conn,
            first.id,
            &blanket("First (renamed)", "2025-01-01", "2026-01-01")
        )
        .is_ok()
    );
}

#[test]
fn turning_a_schedule_only_policy_into_a_blanket_one_is_checked_too() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &blanket("Blanket", "2025-01-01", "2026-01-01"))
        .unwrap();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-03-01", "2025-12-01", None))
            .unwrap();

    let promoted = policy("Rider", "2025-03-01", "2025-12-01", Some(100_000));
    let err = insurance_ops::update_policy(&db.conn, rider.id, &promoted).expect_err("overlap");
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn assign_firearm_coverage_schedules_a_firearm_and_null_unschedules_it() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-01-01", None))
            .unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "INS-1"), false, None)
            .unwrap();

    let scheduled =
        insurance_ops::assign_firearm_coverage(&db.conn, created.id, Some(rider.id), Some(60_000))
            .unwrap();
    assert_eq!(scheduled.insurance_policy_id, Some(rider.id));
    assert_eq!(scheduled.scheduled_coverage_amount, Some(60_000));

    let unscheduled =
        insurance_ops::assign_firearm_coverage(&db.conn, created.id, None, None).unwrap();
    assert_eq!(unscheduled.insurance_policy_id, None);
    assert_eq!(unscheduled.scheduled_coverage_amount, None);
}

#[test]
fn scheduling_requires_an_amount_and_an_existing_policy() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-01-01", None))
            .unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "INS-1"), false, None)
            .unwrap();

    let no_amount =
        insurance_ops::assign_firearm_coverage(&db.conn, created.id, Some(rider.id), None)
            .expect_err("a scheduled firearm needs its own amount");
    assert_eq!(no_amount.code, "VALIDATION_ERROR");

    let no_policy =
        insurance_ops::assign_firearm_coverage(&db.conn, created.id, Some(9999), Some(1000))
            .expect_err("unknown policy");
    assert_eq!(no_policy.code, "NOT_FOUND");
}

// --- Whole-dollar amounts (001 FR-037) ---

#[test]
fn a_negative_scheduled_amount_is_rejected_with_a_field_error() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-01-01", None))
            .unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "NEG-1"), false, None)
            .unwrap();

    let err =
        insurance_ops::assign_firearm_coverage(&db.conn, created.id, Some(rider.id), Some(-60_000))
            .expect_err("negative amount");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(err.field_errors.as_ref().unwrap().contains_key("scheduledCoverageAmount"));
    assert_eq!(firearm_ops::get_firearm(&db.conn, created.id).unwrap().insurance_policy_id, None);
}

#[test]
fn a_negative_blanket_limit_names_the_field_on_create_and_update() {
    let db = TestDb::new();
    let err = insurance_ops::create_policy(
        &db.conn,
        &policy("Bad", "2025-01-01", "2026-01-01", Some(-1)),
    )
    .expect_err("negative limit");
    assert!(err.field_errors.as_ref().unwrap().contains_key("blanketCoverageLimit"));

    let created =
        insurance_ops::create_policy(&db.conn, &blanket("Good", "2025-01-01", "2026-01-01"))
            .unwrap();
    let err = insurance_ops::update_policy(
        &db.conn,
        created.id,
        &policy("Good", "2025-01-01", "2026-01-01", Some(-1)),
    )
    .expect_err("negative limit");
    assert!(err.field_errors.as_ref().unwrap().contains_key("blanketCoverageLimit"));
}

#[test]
fn a_blanket_limit_of_zero_is_allowed_and_stored_as_dollars() {
    let db = TestDb::new();
    let created = insurance_ops::create_policy(
        &db.conn,
        &policy("Zero", "2025-01-01", "2026-01-01", Some(0)),
    )
    .unwrap();
    assert_eq!(created.blanket_coverage_limit, Some(0));

    let stored: Option<i64> = db
        .conn
        .query_row(
            "SELECT blanket_coverage_limit FROM insurance_policies WHERE id = ?1",
            [created.id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, Some(0));
}

#[test]
fn a_fractional_amount_is_refused_when_the_arguments_are_decoded_never_rounded() {
    use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;

    let mut input = serde_json::json!({
        "name": "P", "policyNumber": "1", "insuranceCompany": "Acme",
        "effectiveStartDate": "2025-01-01", "effectiveEndDate": "2026-01-01",
        "blanketCoverageLimit": 500000
    });
    assert!(serde_json::from_value::<InsurancePolicyInput>(input.clone()).is_ok());

    input["blanketCoverageLimit"] = serde_json::json!(500000.5);
    assert!(serde_json::from_value::<InsurancePolicyInput>(input).is_err());
}

#[test]
fn the_database_itself_refuses_a_negative_limit_or_scheduled_amount() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-01-01", None))
            .unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "CHK-1"), false, None)
            .unwrap();

    assert!(
        db.conn
            .execute(
                "UPDATE insurance_policies SET blanket_coverage_limit = -1 WHERE id = ?1",
                [rider.id]
            )
            .is_err()
    );
    assert!(
        db.conn
            .execute(
                "UPDATE firearms SET insurance_policy_id = ?1, scheduled_coverage_amount = -1
             WHERE id = ?2",
                [rider.id, created.id]
            )
            .is_err()
    );
}

/// 001 FR-027 / US3-16: a policy carries optional free-form
/// notes; a blank entry is stored as no notes.
#[test]
fn notes_are_stored_and_returned_from_create_update_and_list() {
    let db = TestDb::new();
    let mut input = blanket("Homeowners", "2025-01-01", "2026-01-01");
    input.notes = Some("  Renews in January.\nAsk about the rider.  ".into());

    let created = insurance_ops::create_policy(&db.conn, &input).unwrap();
    assert_eq!(created.notes.as_deref(), Some("Renews in January.\nAsk about the rider."));

    input.notes = Some("Renewal quote received.".into());
    let updated = insurance_ops::update_policy(&db.conn, created.id, &input).unwrap();
    assert_eq!(updated.notes.as_deref(), Some("Renewal quote received."));

    let listed = insurance_ops::list_policy_views(&db.conn, None).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].policy.notes.as_deref(), Some("Renewal quote received."));
}

// 001 US3-16
#[test]
fn blank_or_whitespace_only_notes_are_stored_as_null() {
    let db = TestDb::new();
    let mut input = policy("Rider", "2025-01-01", "2026-01-01", None);

    for (n, blank) in ["", "   ", "\n\t "].into_iter().enumerate() {
        // 009 FR-007: each policy needs a name of its own.
        input.name = format!("Rider {n}");
        input.notes = Some(blank.into());
        let created = insurance_ops::create_policy(&db.conn, &input).unwrap();
        assert_eq!(created.notes, None, "{blank:?} on create should be stored as null");

        input.notes = Some("Something".into());
        insurance_ops::update_policy(&db.conn, created.id, &input).unwrap();
        input.notes = Some(blank.into());
        let updated = insurance_ops::update_policy(&db.conn, created.id, &input).unwrap();
        assert_eq!(updated.notes, None, "{blank:?} on update should be stored as null");
    }
}

// 001 US3-16
#[test]
fn notes_are_cleared_when_updated_with_null() {
    let db = TestDb::new();
    let mut input = blanket("Homeowners", "2025-01-01", "2026-01-01");
    input.notes = Some("Keep the original appraisal with this policy.".into());
    let created = insurance_ops::create_policy(&db.conn, &input).unwrap();
    assert!(created.notes.is_some());

    input.notes = None;
    let updated = insurance_ops::update_policy(&db.conn, created.id, &input).unwrap();
    assert_eq!(updated.notes, None);
    assert_eq!(insurance_ops::get_policy(&db.conn, created.id).unwrap().notes, None);
}

// ---- 009 US2: a policy name means one policy (009 FR-007, FR-008) ----

/// A schedule-only policy (no blanket limit), so the blanket-overlap rule
/// never decides these tests' outcomes.
fn rider(
    name: &str,
    start: &str,
    end: &str,
) -> hoplodex_lib::models::insurance_policy::InsurancePolicyInput {
    policy(name, start, end, None)
}

fn policy_count(db: &TestDb) -> usize {
    insurance_ops::list_policies(&db.conn).unwrap().len()
}

/// The text 009 contracts/tauri-commands.md gives for `fieldErrors.name`.
fn duplicate_name_message(other: &str) -> String {
    use chrono::Datelike;
    format!(
        "\u{201c}{other}\u{201d} is already the name of another policy. Give this one a \
         different name, such as \u{201c}{other} {}\u{201d}.",
        chrono::Local::now().year()
    )
}

fn assert_name_refused(err: &hoplodex_lib::commands::CommandError, stored_name: &str) {
    assert_eq!(err.code, "VALIDATION_ERROR", "{err:?}");
    let fields = err.field_errors.as_ref().expect("a field error");
    assert_eq!(fields.len(), 1, "only the name is blamed: {fields:?}");
    assert_eq!(fields["name"], duplicate_name_message(stored_name));
}

/// 009 US2-1, 009 FR-007, 009 FR-008, 009 SC-003: another case, or
/// surrounding spaces, is the same name.
#[test]
fn a_second_policy_with_the_same_name_is_refused_ignoring_case_and_surrounding_spaces() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &rider("Homeowners rider", "2025-01-01", "2026-01-01"))
        .unwrap();

    for attempt in
        ["Homeowners rider", "homeowners rider ", " HOMEOWNERS RIDER", "Homeowners Rider"]
    {
        let err =
            insurance_ops::create_policy(&db.conn, &rider(attempt, "2026-01-01", "2027-01-01"))
                .expect_err(attempt);
        assert_name_refused(&err, "Homeowners rider");
        assert_eq!(policy_count(&db), 1, "nothing was saved for {attempt:?}");
    }
}

/// 009 US2-1, 009 FR-007: expired and future policies count too.
#[test]
fn an_expired_and_a_future_policy_keep_their_names_too() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &rider("Old rider", "2000-01-01", "2001-01-01"))
        .unwrap();
    insurance_ops::create_policy(&db.conn, &rider("Coming rider", "2998-01-01", "2999-01-01"))
        .unwrap();

    let err =
        insurance_ops::create_policy(&db.conn, &rider("old RIDER", "2025-01-01", "2026-01-01"))
            .expect_err("expired policy's name");
    assert_name_refused(&err, "Old rider");

    let err = insurance_ops::create_policy(
        &db.conn,
        &rider(" Coming Rider ", "2025-01-01", "2026-01-01"),
    )
    .expect_err("future policy's name");
    assert_name_refused(&err, "Coming rider");
    assert_eq!(policy_count(&db), 2);
}

/// 009 US2-1, 009 FR-007: an edit follows the same rule, but a policy keeps
/// its own name in any form.
#[test]
fn renaming_a_policy_to_another_ones_name_is_refused_but_its_own_name_is_free() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &rider("Homeowners rider", "2025-01-01", "2026-01-01"))
        .unwrap();
    let second = insurance_ops::create_policy(
        &db.conn,
        &rider("Collector schedule", "2025-01-01", "2026-01-01"),
    )
    .unwrap();

    let err = insurance_ops::update_policy(
        &db.conn,
        second.id,
        &rider(" HOMEOWNERS rider ", "2025-01-01", "2026-01-01"),
    )
    .expect_err("another policy's name in another case");
    assert_name_refused(&err, "Homeowners rider");
    assert_eq!(
        insurance_ops::get_policy(&db.conn, second.id).unwrap().name,
        "Collector schedule",
        "nothing was saved"
    );

    for own in ["Collector schedule", "COLLECTOR schedule", "  Collector schedule  "] {
        let saved = insurance_ops::update_policy(
            &db.conn,
            second.id,
            &rider(own, "2025-01-01", "2026-01-01"),
        )
        .unwrap_or_else(|e| panic!("{own:?} is the policy's own name: {e:?}"));
        assert_eq!(saved.name, own);
    }
}

/// 009 research.md §2: only the letters A-Z are matched in either case, and
/// only U+0020 is trimmed.
#[test]
fn only_a_to_z_and_the_space_are_folded_so_other_names_can_sit_side_by_side() {
    let db = TestDb::new();
    for name in ["\u{c9}glise", "\u{e9}glise", "Rider", "Rider\t"] {
        insurance_ops::create_policy(&db.conn, &rider(name, "2025-01-01", "2026-01-01"))
            .unwrap_or_else(|e| panic!("{name:?} is a different name: {e:?}"));
    }
    assert_eq!(policy_count(&db), 4);
}

/// 009 FR-007: the name is stored as typed; the comparison never rewrites it.
#[test]
fn a_name_is_stored_as_typed_with_its_spaces() {
    let db = TestDb::new();
    let created =
        insurance_ops::create_policy(&db.conn, &rider(" Rider ", "2025-01-01", "2026-01-01"))
            .unwrap();
    assert_eq!(created.name, " Rider ");
    assert_eq!(insurance_ops::get_policy(&db.conn, created.id).unwrap().name, " Rider ");
}

/// 009 FR-007, 009 plan.md "First tasks" 1: the database refuses a clashing
/// name by itself, `idx_insurance_policies_name`, under SQLCipher.
#[test]
fn the_database_itself_refuses_a_clashing_policy_name() {
    let db = TestDb::new();
    insurance_ops::create_policy(&db.conn, &rider("Homeowners rider", "2025-01-01", "2026-01-01"))
        .unwrap();

    // Not through the ops, so the ops' check can't be what refuses. The error
    // must name the index: another reason (a column the insert leaves out)
    // would not prove the backstop.
    let err = db
        .conn
        .execute(
            "INSERT INTO insurance_policies (
                uid, name, policy_number, insurance_company, effective_start_date,
                effective_end_date, created_at, updated_at
            ) VALUES (?1, ' homeowners RIDER', 'P-2', 'Acme', '2026-01-01', '2027-01-01',
                datetime('now'), datetime('now'))",
            [support::uid()],
        )
        .expect_err("the index refuses the second name");
    assert!(err.to_string().contains("idx_insurance_policies_name"), "{err}");

    let one = insurance_ops::list_policies(&db.conn).unwrap();
    assert_eq!(one.len(), 1);
}

/// 016 FR-009, research.md §7: an imported row's identifier is kept, and the
/// form's rules still apply to a policy created with one.
#[test]
fn a_policy_created_with_an_identifier_keeps_it_under_the_forms_rules() {
    let db = TestDb::new();
    let uid = hoplodex_lib::services::record_id::generate();
    let created = insurance_ops::create_policy_with_uid(
        &db.conn,
        &blanket("Homeowners", "2025-01-01", "2026-01-01"),
        Some(&uid),
    )
    .unwrap();
    let stored: String = db
        .conn
        .query_row("SELECT uid FROM insurance_policies WHERE id = ?1", [created.id], |r| r.get(0))
        .unwrap();
    assert_eq!(stored, uid);

    let other = hoplodex_lib::services::record_id::generate();
    let same_name = insurance_ops::create_policy_with_uid(
        &db.conn,
        &policy(" homeowners ", "2030-01-01", "2031-01-01", None),
        Some(&other),
    )
    .unwrap_err();
    assert_eq!(same_name.code, "VALIDATION_ERROR");
    let overlapping = insurance_ops::create_policy_with_uid(
        &db.conn,
        &blanket("Umbrella", "2025-06-01", "2026-06-01"),
        Some(&other),
    )
    .unwrap_err();
    assert!(overlapping.field_errors.unwrap().contains_key("effectiveStartDate"));
}

// --- The settings of unscheduled coverage (spec 026) ----------------------------

/// The field errors creating `input` gives.
fn refused(
    db: &TestDb,
    input: &hoplodex_lib::models::insurance_policy::InsurancePolicyInput,
) -> std::collections::HashMap<String, String> {
    let err = insurance_ops::create_policy(&db.conn, input).expect_err("refused");
    assert_eq!(err.code, "VALIDATION_ERROR", "{err:?}");
    err.field_errors.expect("field errors").into_iter().collect()
}

/// 026 FR-001, 026 FR-002: with unscheduled coverage all three are required.
#[test]
fn unscheduled_coverage_requires_its_three_settings() {
    let db = TestDb::new();
    let mut input = blanket("Homeowners", "2025-01-01", "2026-01-01");
    input.limit_per_record = None;
    input.mounted_accessories_share_limit = None;
    input.covers_unattached_accessories = None;

    let fields = refused(&db, &input);

    assert_eq!(fields["limitPerRecord"], "Enter the limit per firearm or accessory.");
    assert_eq!(
        fields["mountedAccessoriesShareLimit"],
        "Choose how a firearm and its mounted accessories count."
    );
    assert_eq!(
        fields["coversUnattachedAccessories"],
        "Choose whether accessories not mounted on a firearm are covered."
    );
    assert_eq!(policy_count(&db), 0);
}

/// 026 FR-001: 0 and the coverage limit itself are accepted; more than it, or
/// a negative amount, is not.
#[test]
fn the_limit_per_record_is_from_zero_to_the_unscheduled_coverage_limit() {
    let db = TestDb::new();
    let mut input = blanket("Homeowners", "2025-01-01", "2026-01-01");
    input.limit_per_record = Some(500_001);
    assert_eq!(
        refused(&db, &input)["limitPerRecord"],
        "This can't be more than the unscheduled coverage limit ($500,000)."
    );
    input.limit_per_record = Some(-1);
    assert_eq!(
        refused(&db, &input)["limitPerRecord"],
        "Limit per firearm or accessory can't be negative."
    );

    for (i, limit) in [0, 500_000].into_iter().enumerate() {
        input.name = format!("Policy {i}");
        input.limit_per_record = Some(limit);
        input.effective_start_date = format!("203{i}-01-01");
        input.effective_end_date = format!("203{i}-12-31");
        let created = insurance_ops::create_policy(&db.conn, &input).unwrap();
        assert_eq!(created.limit_per_record, Some(limit));
    }
}

/// 026 FR-002: a schedule-only policy has none of the three, and removing the
/// coverage from a policy removes them.
#[test]
fn a_schedule_only_policy_has_no_unscheduled_settings() {
    let db = TestDb::new();
    let mut input = rider("Rider", "2025-01-01", "2026-01-01");
    input.limit_per_record = Some(5);
    input.mounted_accessories_share_limit = Some(true);
    input.covers_unattached_accessories = Some(false);
    let fields = refused(&db, &input);
    for field in ["limitPerRecord", "mountedAccessoriesShareLimit", "coversUnattachedAccessories"] {
        assert_eq!(fields[field], "Leave this out of a policy with no unscheduled coverage.");
    }

    let mut covered = blanket("Homeowners", "2025-01-01", "2026-01-01");
    covered.limit_per_record = Some(2_500);
    covered.mounted_accessories_share_limit = Some(true);
    covered.covers_unattached_accessories = Some(false);
    let created = insurance_ops::create_policy(&db.conn, &covered).unwrap();
    assert_eq!(created.mounted_accessories_share_limit, Some(true));
    assert_eq!(created.covers_unattached_accessories, Some(false));

    let updated = insurance_ops::update_policy(
        &db.conn,
        created.id,
        &rider("Homeowners", "2025-01-01", "2026-01-01"),
    )
    .unwrap();
    assert_eq!(updated.limit_per_record, None);
    assert_eq!(updated.mounted_accessories_share_limit, None);
    assert_eq!(updated.covers_unattached_accessories, None);
}
