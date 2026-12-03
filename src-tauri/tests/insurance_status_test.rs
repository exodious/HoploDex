//! Integration tests for `services::insurance_status` under implicit
//! blanket coverage (001 US3-1 to US3-4, US3-7, US3-8, US3-11, US3-13, US3-14,
//! FR-016/017/024/028/036), run against a real temporary SQLCipher
//! database. "Today" is passed in, so boundary days and expiry are exact.

use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::insurance_status::{
    BlanketInForce, InsuranceWarning, load_context_as_of, record_warning,
};
use hoplodex_lib::services::{mounts, valuation};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use support::{TestDb, date, firearm, policy};

const TODAY: &str = "2026-06-15";

fn valued(make: &str, value: i64) -> FirearmInput {
    FirearmInput { estimated_value: Some(value), ..firearm(make, "M", &format!("{make}-SN")) }
}

fn warning_for(db: &TestDb, firearm_id: i64, today: &str) -> InsuranceWarning {
    let f = firearm_ops::get_firearm(&db.conn, firearm_id).unwrap();
    let ctx = load_context_as_of(&db.conn, date(today)).unwrap();
    record_warning(
        RecordRef::Firearm(f.id),
        f.estimated_value,
        f.insurance_policy_id,
        f.scheduled_coverage_amount,
        f.storage_location_id,
        &ctx,
    )
}

#[test]
fn scenario_1_and_13_with_no_blanket_policy_in_force_an_unscheduled_firearm_is_uninsured() {
    let db = TestDb::new();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::Uninsured);

    // A policy that has ended, or hasn't started, isn't in force.
    insurance_ops::create_policy(
        &db.conn,
        &policy("Past", "2024-01-01", "2025-01-01", Some(1_000_000)),
    )
    .unwrap();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Future", "2027-01-01", "2028-01-01", Some(1_000_000)),
    )
    .unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::Uninsured);

    // Entering a policy whose dates include today clears the flag with no
    // edit to the firearm.
    insurance_ops::create_policy(
        &db.conn,
        &policy("Current", "2026-01-01", "2026-12-31", Some(1_000_000)),
    )
    .unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
}

#[test]
fn scenario_11_a_new_firearm_is_covered_by_the_blanket_policy_with_no_assignment_step() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(1_000_000)),
    )
    .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();

    assert_eq!(f.insurance_policy_id, None, "nothing is stored per firearm for blanket coverage");
    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    let blanket = ctx.blankets.first().expect("the policy is in force");
    assert_eq!(blanket.policy_name, "Blanket");
    assert_eq!(blanket.total, 50_000);
    assert_eq!(blanket.firearm_count, 1);
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
}

#[test]
fn scenario_4_unscheduled_value_exceeding_the_blanket_limit_flags_every_unscheduled_firearm() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(80_000)),
    )
    .unwrap();
    let a = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    let b = firearm_ops::create_firearm(&db.conn, &valued("Sig", 50_000), false, None).unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    let blanket = ctx.blankets.first().unwrap();
    assert_eq!((blanket.total, blanket.limit), (100_000, 80_000));
    assert_eq!(warning_for(&db, a.id, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(warning_for(&db, b.id, TODAY), InsuranceWarning::UnderInsured);
}

#[test]
fn scheduling_a_firearm_takes_it_out_of_the_blanket_total() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(80_000)),
    )
    .unwrap();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let a = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    let b = firearm_ops::create_firearm(&db.conn, &valued("Sig", 50_000), false, None).unwrap();
    insurance_ops::assign_firearm_coverage(&db.conn, b.id, Some(rider.id), Some(50_000)).unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert_eq!(ctx.blankets.first().unwrap().total, 50_000);
    assert_eq!(warning_for(&db, a.id, TODAY), InsuranceWarning::None);
    assert_eq!(warning_for(&db, b.id, TODAY), InsuranceWarning::None);
}

#[test]
fn disposed_firearms_do_not_count_toward_the_blanket_total() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(80_000)),
    )
    .unwrap();
    firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    let gone = firearm_ops::create_firearm(&db.conn, &valued("Sig", 50_000), false, None).unwrap();
    firearm_ops::dispose_firearm(
        &db.conn,
        gone.id,
        &hoplodex_lib::commands::firearms::DisposeInput {
            disposition_type: hoplodex_lib::models::firearm::DispositionType::Sold,
            recipient: "Jane".into(),
            date: "2026-02-01".into(),
            price: 1,
            with_mounted: Vec::new(),
        },
    )
    .unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert_eq!(ctx.blankets.first().unwrap().total, 50_000);
}

#[test]
fn scenario_2_and_3_a_scheduled_firearm_is_under_insured_until_its_amount_meets_its_value() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();

    insurance_ops::assign_firearm_coverage(&db.conn, f.id, Some(rider.id), Some(30_000)).unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::UnderInsured);

    insurance_ops::assign_firearm_coverage(&db.conn, f.id, Some(rider.id), Some(50_000)).unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
}

#[test]
fn scenario_8_a_firearm_scheduled_under_an_expired_policy_is_uninsured_whatever_its_amount() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-06-10", None))
            .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    insurance_ops::assign_firearm_coverage(&db.conn, f.id, Some(rider.id), Some(90_000)).unwrap();

    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::Uninsured);
    // The same firearm on the policy's last day is still covered.
    assert_eq!(warning_for(&db, f.id, "2026-06-10"), InsuranceWarning::None);
}

// 001 US3 Edge Cases (renewal): moving an expired policy's end date into the future clears the
// flag at once, because a scheduled firearm depends only on its policy's dates.
#[test]
fn renewal_moving_an_expired_policys_end_date_forward_clears_its_firearms_uninsured_flag() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-06-10", None))
            .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    insurance_ops::assign_firearm_coverage(&db.conn, f.id, Some(rider.id), Some(90_000)).unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::Uninsured);

    insurance_ops::update_policy(
        &db.conn,
        rider.id,
        &policy("Rider", "2025-01-01", "2027-06-10", None),
    )
    .unwrap();

    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
}

#[test]
fn a_blanket_policy_that_has_expired_leaves_unscheduled_firearms_uninsured() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Old", "2025-01-01", "2026-06-10", Some(1_000_000)),
    )
    .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();

    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::Uninsured);
}

#[test]
fn scenario_12_on_the_boundary_day_the_later_starting_policy_is_the_one_in_force() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Outgoing", "2025-06-15", "2026-06-15", Some(100_000)),
    )
    .unwrap();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Incoming", "2026-06-15", "2027-06-15", Some(200_000)),
    )
    .unwrap();

    let name = |today: &str| {
        load_context_as_of(&db.conn, date(today))
            .unwrap()
            .blankets
            .first()
            .map(|b| (b.policy_name.clone(), b.limit))
    };
    assert_eq!(name("2026-06-14"), Some(("Outgoing".into(), 100_000)));
    assert_eq!(name("2026-06-15"), Some(("Incoming".into(), 200_000)), "the boundary day");
    assert_eq!(name("2026-06-16"), Some(("Incoming".into(), 200_000)));
}

#[test]
fn scenario_7_a_policy_expiring_within_30_days_is_flagged_and_the_expiry_is_exclusive_of_today() {
    let db = TestDb::new();
    let soon =
        insurance_ops::create_policy(&db.conn, &policy("Soon", "2025-01-01", "2026-07-15", None))
            .unwrap();
    let later =
        insurance_ops::create_policy(&db.conn, &policy("Later", "2025-01-01", "2026-07-16", None))
            .unwrap();
    let today_end =
        insurance_ops::create_policy(&db.conn, &policy("Today", "2025-01-01", "2026-06-15", None))
            .unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(ctx.policies[&soon.id].is_expiring_soon, "30 days out is within the window");
    assert!(!ctx.policies[&later.id].is_expiring_soon, "31 days out isn't");
    let today = &ctx.policies[&today_end.id];
    assert!(today.is_in_force && !today.is_expired, "still in force on its last day");
    assert!(today.is_expiring_soon);
}

#[test]
fn scenario_7_and_8_expiring_and_expired_warnings_show_for_a_schedule_only_policy() {
    let db = TestDb::new();
    let soon =
        insurance_ops::create_policy(&db.conn, &policy("Soon", "2025-01-01", "2026-06-30", None))
            .unwrap();
    let past =
        insurance_ops::create_policy(&db.conn, &policy("Past", "2025-01-01", "2026-06-01", None))
            .unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(ctx.policies[&soon.id].expiring_warning);
    assert!(!ctx.policies[&soon.id].expired_warning);
    assert!(ctx.policies[&past.id].is_expired && ctx.policies[&past.id].expired_warning);
}

#[test]
fn scenario_14_no_expiring_warning_while_a_successor_blanket_policy_starts_by_the_next_day() {
    let db = TestDb::new();
    let ending = insurance_ops::create_policy(
        &db.conn,
        &policy("Ending", "2025-07-01", "2026-06-30", Some(100_000)),
    )
    .unwrap();

    let before = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(before.policies[&ending.id].expiring_warning, "no successor yet");

    // Starts the day after this one ends: no gap, so no warning.
    insurance_ops::create_policy(
        &db.conn,
        &policy("Next", "2026-07-01", "2027-06-30", Some(100_000)),
    )
    .unwrap();
    let after = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(!after.policies[&ending.id].expiring_warning);
    assert!(
        after.policies[&ending.id].is_expiring_soon,
        "the fact is unchanged; only the warning is suppressed"
    );
}

#[test]
fn scenario_14_a_successor_starting_after_a_gap_does_not_suppress_the_expiring_warning() {
    let db = TestDb::new();
    let ending = insurance_ops::create_policy(
        &db.conn,
        &policy("Ending", "2025-07-01", "2026-06-30", Some(100_000)),
    )
    .unwrap();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Late", "2026-07-15", "2027-07-14", Some(100_000)),
    )
    .unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(ctx.policies[&ending.id].expiring_warning, "two uncovered weeks");
}

#[test]
fn scenario_14_no_expired_warning_once_a_later_starting_blanket_policy_exists() {
    let db = TestDb::new();
    let old = insurance_ops::create_policy(
        &db.conn,
        &policy("Old", "2024-01-01", "2025-01-01", Some(100_000)),
    )
    .unwrap();
    let lonely = ctx_expired_warning(&db, old.id);
    assert!(lonely, "with nothing after it, the lapse is worth a warning");

    insurance_ops::create_policy(
        &db.conn,
        &policy("Current", "2026-01-01", "2026-12-31", Some(100_000)),
    )
    .unwrap();
    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(ctx.policies[&old.id].is_expired, "still expired");
    assert!(!ctx.policies[&old.id].expired_warning, "but it is history now");
}

fn ctx_expired_warning(db: &TestDb, id: i64) -> bool {
    load_context_as_of(&db.conn, date(TODAY)).unwrap().policies[&id].expired_warning
}

#[test]
fn a_schedule_only_policy_is_never_suppressed_by_a_blanket_policy() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2024-01-01", "2025-01-01", None))
            .unwrap();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Current", "2026-01-01", "2026-12-31", Some(100_000)),
    )
    .unwrap();

    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    assert!(ctx.policies[&rider.id].expired_warning);
}

#[test]
fn no_estimated_value_is_never_flagged() {
    let db = TestDb::new();
    let f =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "A1"), false, None).unwrap();
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
}

// --- Accessories (006 US1-7, US1-8, FR-008, FR-009) -----------------------------
//
// `record_warning` is `firearm_warning` renamed, its logic unchanged. Accessory
// inputs are built from the IPC shape (`AccessoryInput`'s camelCase JSON), so
// these tests do not depend on how the struct is spelled.

fn parse<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("the JSON must fit the type")
}

fn create_accessory(db: &TestDb, model: &str, value: Option<i64>) -> i64 {
    let input = json!({
        "accessoryKindId": 1,
        "make": "Leupold",
        "model": model,
        "estimatedValue": value,
        "status": "active",
    });
    accessory_ops::create_accessory(&db.conn, &parse(input), None).unwrap().id
}

fn accessory_warning(db: &TestDb, id: i64, today: &str) -> InsuranceWarning {
    let detail = serde_json::to_value(accessory_ops::get_accessory(&db.conn, id).unwrap()).unwrap();
    let ctx = load_context_as_of(&db.conn, date(today)).unwrap();
    record_warning(
        RecordRef::Accessory(id),
        detail["estimatedValue"].as_i64(),
        detail["insurancePolicyId"].as_i64(),
        detail["scheduledCoverageAmount"].as_i64(),
        detail["storageLocationId"].as_i64(),
        &ctx,
    )
}

#[test]
fn an_accessory_with_no_policy_in_force_is_uninsured_and_a_blanket_policy_covers_it() {
    let db = TestDb::new();
    let id = create_accessory(&db, "VX-5HD", Some(1000));
    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::Uninsured);

    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(1_000_000)),
    )
    .unwrap();

    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::None);
}

#[test]
fn an_accessory_scheduled_below_its_value_is_under_insured_until_the_amount_meets_it() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let id = create_accessory(&db, "VX-5HD", Some(1000));

    insurance_ops::assign_accessory_coverage(&db.conn, id, Some(rider.id), Some(600)).unwrap();
    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::UnderInsured);

    insurance_ops::assign_accessory_coverage(&db.conn, id, Some(rider.id), Some(1000)).unwrap();
    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::None);

    insurance_ops::assign_accessory_coverage(&db.conn, id, None, None).unwrap();
    assert_eq!(
        accessory_warning(&db, id, TODAY),
        InsuranceWarning::Uninsured,
        "unscheduling clears the policy and the amount; nothing else covers it"
    );
}

#[test]
fn an_accessory_scheduled_under_an_expired_policy_is_uninsured_whatever_its_amount() {
    let db = TestDb::new();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2025-01-01", "2026-06-10", None))
            .unwrap();
    let id = create_accessory(&db, "VX-5HD", Some(1000));
    insurance_ops::assign_accessory_coverage(&db.conn, id, Some(rider.id), Some(9000)).unwrap();

    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::Uninsured);
    assert_eq!(accessory_warning(&db, id, "2026-06-10"), InsuranceWarning::None);
}

#[test]
fn an_accessory_with_no_estimated_value_is_never_flagged() {
    let db = TestDb::new();
    let id = create_accessory(&db, "VX-5HD", None);
    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::None);
}

#[test]
fn assigning_coverage_to_a_missing_policy_or_accessory_is_not_found_and_changes_nothing() {
    let db = TestDb::new();
    let id = create_accessory(&db, "VX-5HD", Some(1000));

    let no_policy = insurance_ops::assign_accessory_coverage(&db.conn, id, Some(9999), Some(10))
        .expect_err("no such policy");
    assert_eq!(no_policy.code, "NOT_FOUND");
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let no_accessory =
        insurance_ops::assign_accessory_coverage(&db.conn, 9999, Some(rider.id), Some(10))
            .expect_err("no such accessory");
    assert_eq!(no_accessory.code, "NOT_FOUND");
    assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::Uninsured);
}

#[test]
fn the_blanket_total_counts_unscheduled_active_accessories_and_leaves_out_the_rest() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(80_000)),
    )
    .unwrap();
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    create_accessory(&db, "VX-5HD", Some(1000));
    create_accessory(&db, "Aimpoint", Some(180));
    let scheduled = create_accessory(&db, "Eotech", Some(500));
    insurance_ops::assign_accessory_coverage(&db.conn, scheduled, Some(rider.id), Some(500))
        .unwrap();
    let disposed = create_accessory(&db, "Sold", Some(7000));
    accessory_ops::dispose_accessory(
        &db.conn,
        disposed,
        &parse(json!({
            "dispositionType": "sold",
            "recipient": "Jane",
            "date": "2026-02-01",
            "price": 1,
        })),
    )
    .unwrap();

    let blanket =
        load_context_as_of(&db.conn, date(TODAY)).unwrap().blankets.first().cloned().unwrap();

    assert_eq!(blanket.total, 51_180);
    assert_eq!((blanket.firearm_count, blanket.accessory_count), (1, 2));
}

#[test]
fn accessories_that_push_the_blanket_total_over_its_limit_flag_every_unscheduled_record() {
    let db = TestDb::new();
    insurance_ops::create_policy(
        &db.conn,
        &policy("Blanket", "2026-01-01", "2026-12-31", Some(50_500)),
    )
    .unwrap();
    let f = firearm_ops::create_firearm(&db.conn, &valued("Glock", 50_000), false, None).unwrap();
    let a = create_accessory(&db, "VX-5HD", Some(400));
    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::None);
    assert_eq!(accessory_warning(&db, a, TODAY), InsuranceWarning::None);

    create_accessory(&db, "Aimpoint", Some(200));

    assert_eq!(warning_for(&db, f.id, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(accessory_warning(&db, a, TODAY), InsuranceWarning::UnderInsured);
}

// --- The limit per firearm or accessory, and unattached accessories (spec 026) --

/// The unscheduled coverage in force on `TODAY`: its limit, its limit per
/// record, whether mounted accessories share it, whether unattached ones are
/// covered.
fn unscheduled(db: &TestDb, limit: i64, per_record: i64, together: bool, unattached: bool) -> i64 {
    let input = InsurancePolicyInput {
        limit_per_record: Some(per_record),
        mounted_accessories_share_limit: Some(together),
        covers_unattached_accessories: Some(unattached),
        ..policy("Homeowners", "2026-01-01", "2026-12-31", Some(limit))
    };
    insurance_ops::create_policy(&db.conn, &input).unwrap().id
}

/// What a policy made before the upgrade holds (026 FR-017): no limit per
/// record and no Separate or Together choice. No command can write that.
fn forget_the_limit_per_record(db: &TestDb, policy_id: i64) {
    db.conn
        .execute(
            "UPDATE insurance_policies SET limit_per_record = NULL,
             mounted_accessories_share_limit = NULL WHERE id = ?1",
            [policy_id],
        )
        .unwrap();
}

fn gun(db: &TestDb, make: &str, value: i64) -> i64 {
    firearm_ops::create_firearm(&db.conn, &valued(make, value), false, None).unwrap().id
}

fn mount(db: &TestDb, item: RecordRef, host: Option<RecordRef>) {
    let graph = mounts::MountGraph::load(&db.conn).unwrap();
    mounts::set_mount(&db.conn, &graph, item, host, "mountedOn").unwrap();
}

fn blanket_of(db: &TestDb) -> BlanketInForce {
    load_context_as_of(&db.conn, date(TODAY)).unwrap().blankets.first().cloned().expect("in force")
}

/// 026 US1-1, 026 US1-2: only a value over the limit per record is flagged;
/// one equal to it, or under it, is not.
#[test]
fn only_a_value_over_the_limit_per_record_is_under_insured() {
    let db = TestDb::new();
    unscheduled(&db, 15_000, 2_500, false, true);
    let over = gun(&db, "Over", 4_000);
    let at = gun(&db, "At", 2_500);
    let by_a_dollar = gun(&db, "ByADollar", 2_501);
    let under = gun(&db, "Under", 2_499);

    assert_eq!(warning_for(&db, over, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(warning_for(&db, at, TODAY), InsuranceWarning::None);
    assert_eq!(warning_for(&db, by_a_dollar, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(warning_for(&db, under, TODAY), InsuranceWarning::None);
    let blanket = blanket_of(&db);
    assert_eq!(
        blanket.over.iter().map(|o| (o.record, o.value, o.short)).collect::<Vec<_>>(),
        [(RecordRef::Firearm(over), 4_000, 1_500), (RecordRef::Firearm(by_a_dollar), 2_501, 1)],
        "largest shortfall first"
    );
    assert_eq!(blanket.shortfall(), 1_501);
}

/// 026 US1-3: scheduling a record takes it out from under both limits.
#[test]
fn a_scheduled_record_is_under_neither_unscheduled_limit() {
    let db = TestDb::new();
    unscheduled(&db, 15_000, 2_500, false, true);
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let id = gun(&db, "Over", 4_000);

    insurance_ops::assign_firearm_coverage(&db.conn, id, Some(rider.id), Some(4_000)).unwrap();

    assert_eq!(warning_for(&db, id, TODAY), InsuranceWarning::None);
    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.counted, blanket.shortfall()), (0, 0, 0));
    assert!(blanket.over.is_empty());
}

/// 026 US1-4, 026 SC-002: a limit per record nothing is over changes nothing.
#[test]
fn a_limit_per_record_nothing_is_over_changes_nothing() {
    let db = TestDb::new();
    unscheduled(&db, 8_000, 8_000, false, true);
    let a = gun(&db, "A", 5_000);
    let b = gun(&db, "B", 5_000);

    assert_eq!(warning_for(&db, a, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(warning_for(&db, b, TODAY), InsuranceWarning::UnderInsured);
    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.counted, blanket.shortfall()), (10_000, 10_000, 2_000));
}

/// 026 US1-5: a policy not in force has no effect.
#[test]
fn the_limits_of_a_policy_not_in_force_have_no_effect() {
    let db = TestDb::new();
    let ended = InsurancePolicyInput {
        limit_per_record: Some(1),
        ..policy("Ended", "2024-01-01", "2025-01-01", Some(100))
    };
    insurance_ops::create_policy(&db.conn, &ended).unwrap();
    let id = gun(&db, "A", 5_000);

    assert_eq!(warning_for(&db, id, TODAY), InsuranceWarning::Uninsured);
    assert!(load_context_as_of(&db.conn, date(TODAY)).unwrap().blankets.is_empty());
}

/// 026 US1-6, 026 FR-004: Separate gives each its own limit; Together shares
/// one, flags both, and counts the shortfall once.
#[test]
fn a_firearm_and_its_mounted_accessory_count_separately_or_together() {
    for together in [false, true] {
        let db = TestDb::new();
        unscheduled(&db, 15_000, 2_500, together, true);
        let rifle = gun(&db, "Winchester", 2_200);
        let optic = create_accessory(&db, "VX-5HD", Some(1_000));
        mount(&db, RecordRef::Accessory(optic), Some(RecordRef::Firearm(rifle)));

        let expected =
            if together { InsuranceWarning::UnderInsured } else { InsuranceWarning::None };
        assert_eq!(warning_for(&db, rifle, TODAY), expected, "together {together}");
        assert_eq!(accessory_warning(&db, optic, TODAY), expected, "together {together}");
        let blanket = blanket_of(&db);
        assert_eq!(blanket.shortfall(), if together { 700 } else { 0 });
        if together {
            assert_eq!(blanket.over.len(), 1);
            assert_eq!(blanket.over[0].record, RecordRef::Firearm(rifle));
            assert_eq!(
                blanket.over[0].members,
                [RecordRef::Firearm(rifle), RecordRef::Accessory(optic)]
            );
            assert_eq!((blanket.over[0].value, blanket.over[0].short), (3_200, 700));
        }
    }
}

/// 026 US1-7, 026 FR-005: a record over the limit per record uses only that
/// much of the unscheduled limit, so nothing is counted twice.
#[test]
fn a_record_counts_toward_the_unscheduled_limit_only_up_to_the_limit_per_record() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 2_500, false, true);
    let big = gun(&db, "Big", 8_000);
    let rest = [gun(&db, "B", 2_100), gun(&db, "C", 1_900), gun(&db, "D", 1_000)];

    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.counted, blanket.shortfall()), (13_000, 7_500, 5_500));
    assert_eq!(warning_for(&db, big, TODAY), InsuranceWarning::UnderInsured);
    for id in rest {
        assert_eq!(warning_for(&db, id, TODAY), InsuranceWarning::None);
    }

    // Counted over the limit: everything is under-insured, and the amount
    // missing is still the total less what the policy can pay.
    let more = gun(&db, "E", 2_600);
    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.counted, blanket.shortfall()), (15_600, 10_000, 5_600));
    assert!(!blanket.is_over_limit(), "10,000 of 10,000 isn't over");
    assert_eq!(warning_for(&db, more, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(warning_for(&db, rest[0], TODAY), InsuranceWarning::None);
    gun(&db, "F", 1);
    assert_eq!(warning_for(&db, rest[0], TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(blanket_of(&db).shortfall(), 5_601);
}

/// 026 FR-001: $0 is accepted and means what it says.
#[test]
fn a_limit_per_record_of_zero_pays_nothing_for_any_record() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 0, false, true);
    let id = gun(&db, "A", 400);

    assert_eq!(warning_for(&db, id, TODAY), InsuranceWarning::UnderInsured);
    assert_eq!(blanket_of(&db).shortfall(), 400);
}

/// 026 US2-1, 026 US2-2: an unattached accessory is uninsured and out of the
/// totals; mounted on a firearm, directly or through others, it is covered.
#[test]
fn an_unattached_accessory_is_uninsured_until_it_is_on_a_firearm() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 10_000, false, false);
    let rifle = gun(&db, "Rifle", 1_000);
    let upper = create_accessory(&db, "Upper", Some(500));
    let dot = create_accessory(&db, "Red dot", Some(300));
    let both = [dot, upper];

    for id in both {
        assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::Uninsured);
    }
    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.accessory_count), (1_000, 0));
    assert_eq!(blanket.excluded.len(), 2);

    // 026 US2-3: a spare upper with a red dot on it is on no firearm.
    mount(&db, RecordRef::Accessory(dot), Some(RecordRef::Accessory(upper)));
    for id in both {
        assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::Uninsured);
    }

    mount(&db, RecordRef::Accessory(upper), Some(RecordRef::Firearm(rifle)));
    for id in both {
        assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::None);
    }
    let blanket = blanket_of(&db);
    assert_eq!((blanket.total, blanket.accessory_count), (1_800, 2));

    mount(&db, RecordRef::Accessory(upper), None);
    assert_eq!(accessory_warning(&db, dot, TODAY), InsuranceWarning::Uninsured);
}

/// 026 US2-4: a scheduled unattached accessory's coverage is its schedule's.
#[test]
fn a_scheduled_unattached_accessory_is_covered_by_its_schedule() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 10_000, false, false);
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    let optic = create_accessory(&db, "Spare", Some(900));

    insurance_ops::assign_accessory_coverage(&db.conn, optic, Some(rider.id), Some(900)).unwrap();

    assert_eq!(accessory_warning(&db, optic, TODAY), InsuranceWarning::None);
    assert!(blanket_of(&db).excluded.is_empty());
}

/// 026 US2-5, 026 US2-6: the choice is about accessories only, and "covered"
/// covers spares.
#[test]
fn the_unattached_choice_never_applies_to_firearms() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 10_000, false, false);
    let host = gun(&db, "Host", 100);
    let suppressor = gun(&db, "Suppressor", 900);
    mount(&db, RecordRef::Firearm(suppressor), Some(RecordRef::Firearm(host)));
    let loose = gun(&db, "Loose", 100);
    for id in [host, suppressor, loose] {
        assert_eq!(warning_for(&db, id, TODAY), InsuranceWarning::None);
    }

    let db = TestDb::new();
    unscheduled(&db, 10_000, 10_000, false, true);
    let spare = create_accessory(&db, "Spare", Some(900));
    assert_eq!(accessory_warning(&db, spare, TODAY), InsuranceWarning::None);
}

/// 026 FR-004, 026 FR-007, spec 026 "Edge Cases": who is in a group under
/// Together.
#[test]
fn a_group_is_a_firearm_with_the_covered_accessories_nearest_it() {
    let db = TestDb::new();
    unscheduled(&db, 100_000, 1_000, true, true);
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", "2026-12-31", None))
            .unwrap();
    // A suppressor on a rifle heads its own group with what is on it.
    let rifle = gun(&db, "Rifle", 900);
    let suppressor = gun(&db, "Suppressor", 900);
    mount(&db, RecordRef::Firearm(suppressor), Some(RecordRef::Firearm(rifle)));
    let wrap = create_accessory(&db, "Wrap", Some(200));
    mount(&db, RecordRef::Accessory(wrap), Some(RecordRef::Firearm(suppressor)));
    // A scheduled accessory on an unscheduled firearm is in no group.
    let scheduled = create_accessory(&db, "Scheduled", Some(5_000));
    insurance_ops::assign_accessory_coverage(&db.conn, scheduled, Some(rider.id), Some(5_000))
        .unwrap();
    mount(&db, RecordRef::Accessory(scheduled), Some(RecordRef::Firearm(rifle)));
    // Accessories on a scheduled firearm, and spares, each count alone.
    let carried = gun(&db, "Scheduled host", 900);
    insurance_ops::assign_firearm_coverage(&db.conn, carried, Some(rider.id), Some(900)).unwrap();
    let first = create_accessory(&db, "First", Some(800));
    let second = create_accessory(&db, "Second", Some(800));
    for id in [first, second] {
        mount(&db, RecordRef::Accessory(id), Some(RecordRef::Firearm(carried)));
    }
    let spare_upper = create_accessory(&db, "Spare upper", Some(800));
    let spare_dot = create_accessory(&db, "Spare dot", Some(800));
    mount(&db, RecordRef::Accessory(spare_dot), Some(RecordRef::Accessory(spare_upper)));

    let blanket = blanket_of(&db);
    assert_eq!(blanket.over.len(), 1, "{:?}", blanket.over);
    assert_eq!(blanket.over[0].record, RecordRef::Firearm(suppressor));
    assert_eq!((blanket.over[0].value, blanket.over[0].short), (1_100, 100));
    assert_eq!(warning_for(&db, rifle, TODAY), InsuranceWarning::None);
    for id in [first, second, spare_upper, spare_dot] {
        assert_eq!(accessory_warning(&db, id, TODAY), InsuranceWarning::None);
    }
}

/// An unvalued firearm heads a group its accessories put over the limit: it is
/// named, not flagged (020 FR-004).
#[test]
fn an_unvalued_record_in_a_group_over_the_limit_is_not_flagged() {
    let db = TestDb::new();
    unscheduled(&db, 100_000, 1_000, true, true);
    let host = firearm_ops::create_firearm(&db.conn, &firearm("Bare", "M", "B-1"), false, None)
        .unwrap()
        .id;
    let optic = create_accessory(&db, "Optic", Some(1_200));
    mount(&db, RecordRef::Accessory(optic), Some(RecordRef::Firearm(host)));

    assert_eq!(warning_for(&db, host, TODAY), InsuranceWarning::None);
    assert_eq!(accessory_warning(&db, optic, TODAY), InsuranceWarning::UnderInsured);
    let over = &blanket_of(&db).over[0];
    assert_eq!(over.record, RecordRef::Firearm(host));
    assert_eq!(over.members, [RecordRef::Accessory(optic)]);
}

/// 026 US1-9, 026 FR-018, 026 SC-005: with the limit per record unrecorded,
/// nothing is called covered; what is known to be wrong still says so.
#[test]
fn with_no_recorded_limit_per_record_nothing_is_called_covered() {
    let db = TestDb::new();
    let id = unscheduled(&db, 10_000, 10_000, false, false);
    forget_the_limit_per_record(&db, id);
    let rifle = gun(&db, "Rifle", 4_000);
    let spare = create_accessory(&db, "Spare", Some(900));
    let unvalued = create_accessory(&db, "Unvalued", None);

    assert_eq!(warning_for(&db, rifle, TODAY), InsuranceWarning::LimitNotRecorded);
    assert_eq!(accessory_warning(&db, spare, TODAY), InsuranceWarning::Uninsured);
    assert_eq!(accessory_warning(&db, unvalued, TODAY), InsuranceWarning::None);
    let blanket = blanket_of(&db);
    assert_eq!(blanket.limit_per_record, None);
    assert_eq!((blanket.counted, blanket.shortfall()), (4_000, 0));
    assert!(blanket.over.is_empty());

    let big = gun(&db, "Big", 7_000);
    for firearm in [rifle, big] {
        assert_eq!(warning_for(&db, firearm, TODAY), InsuranceWarning::UnderInsured);
    }
}

/// 026 FR-008: the value summary reports what the warnings are made from, and
/// lists an unattached accessory the policy doesn't cover as uninsured.
#[test]
fn the_value_summary_carries_the_unscheduled_coverage() {
    let db = TestDb::new();
    unscheduled(&db, 10_000, 2_500, false, false);
    let big = gun(&db, "Big", 4_000);
    let spare = create_accessory(&db, "Spare", Some(900));

    let summary = valuation::get_value_summary_as_of(&db.conn, date(TODAY)).unwrap();
    let blanket = summary.unscheduled.first().cloned().unwrap();
    assert_eq!((blanket.total, blanket.counted_total, blanket.shortfall), (4_000, 2_500, 1_500));
    assert!(!blanket.under_insured);
    assert_eq!(blanket.limit_per_record, Some(2_500));
    assert!(!blanket.covers_unattached_accessories);
    assert_eq!(blanket.over_limit_per_record[0].record, RecordRef::Firearm(big));
    assert_eq!(
        summary.uninsured.iter().map(|u| u.record).collect::<Vec<_>>(),
        [RecordRef::Accessory(spare)]
    );
    assert_eq!(summary.collection_total, 4_900);
}

/// #197: a policy may end on 9999-12-31, the date library's last day, which
/// has no day after it to look for a successor by.
#[test]
fn a_policy_ending_on_the_last_day_there_is_has_a_status() {
    let db = TestDb::new();
    let forever = insurance_ops::create_policy(
        &db.conn,
        &policy("Forever", "2026-01-01", "9999-12-31", Some(1_000_000)),
    )
    .unwrap();
    let ctx = load_context_as_of(&db.conn, date(TODAY)).unwrap();
    let status = &ctx.policies[&forever.id];
    assert!(
        status.is_in_force && !status.is_expiring_soon && !status.expiring_warning,
        "{status:?}"
    );
}

/// #197 (owner, 2026-12-03): a signed five-digit year, which chrono read, is
/// no date now, so a form or import refuses it; a policy a database already
/// holds with one is still listed with its text unchanged, and has a status.
#[test]
fn a_year_past_9999_is_refused_but_a_stored_one_is_still_listed() {
    let db = TestDb::new();
    let err = insurance_ops::create_policy(
        &db.conn,
        &policy("Far", "2026-01-01", "+12024-01-01", Some(1_000_000)),
    )
    .expect_err("a five-digit year");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(
        err.field_errors
            .as_ref()
            .and_then(|errors| errors.get("effectiveStartDate"))
            .map(String::as_str),
        Some("Dates must be in YYYY-MM-DD format.")
    );

    let far = insurance_ops::create_policy(
        &db.conn,
        &policy("Far", "2026-01-01", "2026-12-31", Some(1_000_000)),
    )
    .unwrap();
    db.conn
        .execute(
            "UPDATE insurance_policies SET effective_start_date = '+12023-01-01',
                    effective_end_date = '+12024-01-01' WHERE id = ?1",
            [far.id],
        )
        .unwrap();
    let views = insurance_ops::list_policy_views(&db.conn, None).unwrap();
    let view = views.iter().find(|view| view.policy.id == far.id).expect("still listed");
    assert_eq!(view.policy.effective_start_date, "+12023-01-01");
    assert_eq!(view.policy.effective_end_date, "+12024-01-01");
    let status = &load_context_as_of(&db.conn, date(TODAY)).unwrap().policies[&far.id];
    assert!(!status.is_in_force && !status.is_expired, "{status:?}");
}
