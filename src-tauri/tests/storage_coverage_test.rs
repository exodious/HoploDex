//! 029 US2 through `ops`, against real temporary SQLCipher databases (no
//! mocks): unscheduled coverage per storage location. Which policy covers a
//! record follows where it is (029 FR-009), each policy counts and limits only
//! its own records (029 FR-010), two policies can't both cover a place on a day
//! (029 FR-008), and a policy from before locations says its coverage can't be
//! confirmed (029 FR-014).

use crate::support;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::firearms::{ListFirearmsInput, ops as firearm_ops};
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::storage_locations::ops as location_ops;
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::insurance_status::{InsuranceWarning, load_context_as_of};
use hoplodex_lib::services::valuation::{ValueSummary, get_value_summary_as_of};
use support::{TestDb, date, firearm, policy};

const TODAY: &str = "2026-06-15";
/// The listing and the deletion impact read the real clock, so a policy they
/// must find in force ends far beyond it.
const FAR_END: &str = "2999-12-31";

fn place(db: &TestDb, name: &str) -> i64 {
    let input = StorageLocationInput { name: name.into(), notes: None };
    location_ops::create_storage_location(&db.conn, &input).unwrap().id
}

/// An unscheduled policy in force from 2026 on, limit `limit` in all and per
/// record, applying at `places` or, with none, at every location.
fn unscheduled(db: &TestDb, name: &str, limit: i64, places: &[i64]) -> i64 {
    unscheduled_during(db, name, "2026-01-01", FAR_END, limit, places)
}

fn unscheduled_during(
    db: &TestDb,
    name: &str,
    start: &str,
    end: &str,
    limit: i64,
    places: &[i64],
) -> i64 {
    try_unscheduled(db, name, start, end, limit, places).unwrap()
}

fn try_unscheduled(
    db: &TestDb,
    name: &str,
    start: &str,
    end: &str,
    limit: i64,
    places: &[i64],
) -> Result<i64, CommandError> {
    let mut input = policy(name, start, end, Some(limit));
    input.covers_every_storage_location = Some(places.is_empty());
    input.storage_location_ids = places.to_vec();
    insurance_ops::create_policy(&db.conn, &input).map(|created| created.id)
}

fn gun(db: &TestDb, make: &str, value: i64, at: Option<i64>) -> i64 {
    let input = FirearmInput {
        estimated_value: Some(value),
        storage_location_id: at,
        ..firearm(make, "M", &format!("{make}-SN"))
    };
    firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id
}

fn warning(db: &TestDb, id: i64) -> InsuranceWarning {
    let listing = firearm_ops::list_firearms(
        &db.conn,
        &ListFirearmsInput { include_disposed: true, ..Default::default() },
    )
    .unwrap();
    listing
        .groups
        .into_iter()
        .flat_map(|g| g.firearms)
        .find(|f| f.id == id)
        .expect("listed")
        .insurance_warning
}

fn summary(db: &TestDb) -> ValueSummary {
    get_value_summary_as_of(&db.conn, date(TODAY)).unwrap()
}

fn overlap_message(err: &CommandError) -> String {
    err.field_errors.as_ref().unwrap()["effectiveStartDate"].clone()
}

// --- 029 US2-1, US2-2, FR-009, FR-010 --------------------------------------------------------

#[test]
fn two_policies_in_force_each_count_and_limit_only_what_is_at_their_location() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    let home_policy = unscheduled(&db, "Home cover", 50_000, &[home]);
    let cabin_policy = unscheduled(&db, "Cabin cover", 10_000, &[cabin]);
    let a = gun(&db, "A", 30_000, Some(home));
    let b = gun(&db, "B", 8_000, Some(cabin));
    let c = gun(&db, "C", 6_000, Some(cabin));

    let summary = summary(&db);
    let by_name: Vec<_> = summary
        .unscheduled
        .iter()
        .map(|p| (p.policy_name.as_str(), p.total, p.firearm_count, p.under_insured))
        .collect();
    assert_eq!(by_name, [("Cabin cover", 14_000, 2, true), ("Home cover", 30_000, 1, false)]);
    // Only the records at the cabin are under-insured: that policy's own limit is over.
    assert_eq!(warning(&db, a), InsuranceWarning::None);
    assert_eq!(warning(&db, b), InsuranceWarning::UnderInsured);
    assert_eq!(warning(&db, c), InsuranceWarning::UnderInsured);
    let covering: Vec<_> =
        summary.covering_by_location.iter().map(|c| (c.storage_location_id, c.policy_id)).collect();
    assert_eq!(covering, [(Some(home), home_policy), (Some(cabin), cabin_policy)]);
}

#[test]
fn moving_a_firearm_changes_its_coverage_and_both_totals_at_once() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    unscheduled(&db, "Home cover", 50_000, &[home]);
    unscheduled(&db, "Cabin cover", 5_000, &[cabin]);
    let a = gun(&db, "A", 9_000, Some(home));
    assert_eq!(warning(&db, a), InsuranceWarning::None);

    location_ops::move_to_storage_location(
        &db.conn,
        &[hoplodex_lib::models::record::RecordRef::Firearm(a)],
        Some(cabin),
    )
    .unwrap();

    assert_eq!(warning(&db, a), InsuranceWarning::UnderInsured);
    let totals: Vec<_> =
        summary(&db).unscheduled.iter().map(|p| (p.total, p.firearm_count)).collect();
    assert_eq!(totals, [(9_000, 1), (0, 0)]);
}

// --- 029 US2-5, US2-6, US2-7, FR-009 ------------------------------------------------------

#[test]
fn a_record_with_no_location_is_covered_only_by_a_policy_applying_at_every_location() {
    let db = TestDb::new();
    let home = place(&db, "Home");
    let limited = unscheduled(&db, "Home cover", 50_000, &[home]);
    let nowhere = gun(&db, "N", 1_000, None);
    assert_eq!(warning(&db, nowhere), InsuranceWarning::Uninsured);
    assert!(summary(&db).uninsured.iter().any(|u| u.estimated_value == 1_000));

    // The limited policy ends; one applying everywhere takes its place.
    insurance_ops::delete_policy(&db.conn, limited, true, None).unwrap();
    unscheduled(&db, "Everywhere", 50_000, &[]);
    assert_eq!(warning(&db, nowhere), InsuranceWarning::None);
    assert!(summary(&db).uninsured.is_empty());
}

#[test]
fn a_record_at_a_location_no_policy_applies_at_is_uninsured_whatever_covers_elsewhere() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    unscheduled(&db, "Home cover", 50_000, &[home]);
    let at_cabin = gun(&db, "C", 1_000, Some(cabin));
    assert_eq!(warning(&db, at_cabin), InsuranceWarning::Uninsured);
}

#[test]
fn location_makes_no_difference_to_scheduled_coverage() {
    let db = TestDb::new();
    let home = place(&db, "Home");
    unscheduled(&db, "Home cover", 50_000, &[home]);
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", FAR_END, None))
            .unwrap()
            .id;
    for at in [None, Some(home)] {
        let id = gun(&db, if at.is_some() { "Here" } else { "Nowhere" }, 4_000, at);
        insurance_ops::assign_firearm_coverage(&db.conn, id, Some(rider), Some(4_000)).unwrap();
        assert_eq!(warning(&db, id), InsuranceWarning::None);
    }
}

// --- 029 US2-8, FR-014: a policy from before locations --------------------------------------

#[test]
fn a_policy_with_no_choice_recorded_says_so_and_is_worked_out_as_every_location() {
    let db = TestDb::new();
    let home = place(&db, "Home");
    let id = unscheduled(&db, "Old blanket", 50_000, &[]);
    // As an upgrade leaves it.
    db.conn
        .execute("UPDATE insurance_policies SET covers_every_storage_location = NULL", [])
        .unwrap();
    let here = gun(&db, "Here", 1_000, Some(home));
    let nowhere = gun(&db, "Nowhere", 1_000, None);
    let big = gun(&db, "Big", 60_000, Some(home));

    assert_eq!(warning(&db, here), InsuranceWarning::UnderInsured, "over its limit first");
    let first = summary(&db);
    assert_eq!(first.unscheduled[0].covers_every_storage_location, None);
    assert_eq!((first.unscheduled[0].total, first.unscheduled[0].firearm_count), (62_000, 3));

    firearm_ops::delete_firearm(&db.conn, big, true).unwrap();
    assert_eq!(warning(&db, here), InsuranceWarning::LocationsNotRecorded);
    assert_eq!(warning(&db, nowhere), InsuranceWarning::LocationsNotRecorded);

    // Limit not recorded comes before Locations not recorded.
    db.conn.execute("UPDATE insurance_policies SET limit_per_record = NULL", []).unwrap();
    assert_eq!(warning(&db, here), InsuranceWarning::LimitNotRecorded);
    db.conn.execute("UPDATE insurance_policies SET limit_per_record = 50000", []).unwrap();

    // Choosing "every location" puts every record back to what it showed before.
    let mut input = policy("Old blanket", "2026-01-01", FAR_END, Some(50_000));
    input.covers_every_storage_location = Some(true);
    insurance_ops::update_policy(&db.conn, id, &input).unwrap();
    assert_eq!(warning(&db, here), InsuranceWarning::None);
    assert_eq!(warning(&db, nowhere), InsuranceWarning::None);
}

// --- 029 US2-3, FR-008: one policy at a place on a day ----------------------------------------

#[test]
fn two_policies_cannot_cover_a_location_over_the_same_days_and_the_refusal_names_both() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    unscheduled_during(&db, "Home cover", "2026-01-01", "2026-12-31", 50_000, &[home]);

    let same =
        try_unscheduled(&db, "Again", "2026-06-01", "2026-09-01", 1_000, &[home]).unwrap_err();
    assert_eq!(
        overlap_message(&same),
        "These dates overlap the unscheduled coverage of Home cover (2026-01-01 to 2026-12-31) at \
         Home. Only one policy with unscheduled coverage can be in force at a storage location on \
         any day, though one may start on the day another ends."
    );
    let everywhere =
        try_unscheduled(&db, "Everywhere", "2026-06-01", "2026-09-01", 1_000, &[]).unwrap_err();
    assert!(overlap_message(&everywhere).contains("coverage of Home cover"));
    assert!(
        overlap_message(&everywhere).contains(" at Home. "),
        "{}",
        overlap_message(&everywhere)
    );

    // Another place is free, and so is the day after the policy ends.
    unscheduled_during(&db, "Cabin cover", "2026-06-01", "2026-09-01", 1_000, &[cabin]);
    unscheduled_during(&db, "Next year", "2026-12-31", "2027-12-31", 1_000, &[home]);
    // Two policies applying everywhere say so.
    let db2 = TestDb::new();
    unscheduled(&db2, "One", 1_000, &[]);
    let both = try_unscheduled(&db2, "Two", "2026-06-01", "2026-09-01", 1_000, &[]).unwrap_err();
    assert!(overlap_message(&both).contains("at every location."), "{}", overlap_message(&both));
}

#[test]
fn a_form_needs_the_choice_and_real_locations() {
    let db = TestDb::new();
    let home = place(&db, "Home");
    let mut input = policy("P", "2026-01-01", "2026-12-31", Some(1_000));
    input.covers_every_storage_location = None;
    let err = insurance_ops::create_policy(&db.conn, &input).unwrap_err();
    assert_eq!(
        err.field_errors.unwrap()["coversEveryStorageLocation"],
        "Choose where the unscheduled coverage applies."
    );
    input.covers_every_storage_location = Some(false);
    let err = insurance_ops::create_policy(&db.conn, &input).unwrap_err();
    assert_eq!(err.field_errors.unwrap()["storageLocationIds"], "Choose at least one location.");
    input.storage_location_ids = vec![home + 100];
    let err = insurance_ops::create_policy(&db.conn, &input).unwrap_err();
    assert_eq!(
        err.field_errors.unwrap()["storageLocationIds"],
        "A chosen storage location no longer exists."
    );
    input.covers_every_storage_location = Some(true);
    input.storage_location_ids = vec![home];
    let err = insurance_ops::create_policy(&db.conn, &input).unwrap_err();
    assert!(err.field_errors.unwrap().contains_key("storageLocationIds"));
    // At most 100 locations on one policy (029 FR-007): 101 are refused, 100 are saved.
    let many: Vec<i64> = (0..101).map(|n| place(&db, &format!("Place {n}"))).collect();
    input.covers_every_storage_location = Some(false);
    input.storage_location_ids = many.clone();
    let err = insurance_ops::create_policy(&db.conn, &input).unwrap_err();
    assert_eq!(err.field_errors.unwrap()["storageLocationIds"], "Choose at most 100 locations.");
    input.storage_location_ids = many[..100].to_vec();
    assert!(insurance_ops::create_policy(&db.conn, &input).is_ok());
    // Without unscheduled coverage, neither is given.
    let mut rider = policy("R", "2026-01-01", "2026-12-31", None);
    rider.covers_every_storage_location = Some(true);
    assert!(insurance_ops::create_policy(&db.conn, &rider).is_err());
    rider.covers_every_storage_location = None;
    assert!(insurance_ops::create_policy(&db.conn, &rider).is_ok());
}

// --- 029 FR-008: the day one policy ends and another starts --------------------------------------

#[test]
fn on_the_boundary_day_the_later_policy_covers_each_location_it_applies_at() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    unscheduled_during(&db, "First", "2026-01-01", "2026-06-15", 100_000, &[home, cabin]);
    unscheduled_during(&db, "Second", "2026-06-15", "2026-12-31", 100_000, &[home]);
    gun(&db, "H", 1_000, Some(home));
    gun(&db, "C", 1_000, Some(cabin));

    let ctx = load_context_as_of(&db.conn, date("2026-06-15")).unwrap();
    assert_eq!(ctx.blanket_at(Some(home)).unwrap().policy_name, "Second");
    assert_eq!(ctx.blanket_at(Some(cabin)).unwrap().policy_name, "First");
    assert!(ctx.blanket_at(None).is_none(), "neither applies at every location");
    let later = load_context_as_of(&db.conn, date("2026-06-16")).unwrap();
    assert!(later.blanket_at(Some(cabin)).is_none());
}

// --- 029 research.md §3: a lapsing policy's warning follows each of its locations ----------------

#[test]
fn a_lapse_is_warned_about_until_later_policies_take_over_each_place_it_applied_at() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    // Expiring within 30 days of "today", 2026-06-15.
    let both = unscheduled_during(&db, "Both", "2026-01-01", "2026-07-01", 1_000, &[home, cabin]);
    let status = |db: &TestDb, id: i64| {
        load_context_as_of(&db.conn, date(TODAY)).unwrap().policies[&id].clone()
    };
    assert!(status(&db, both).expiring_warning, "nothing takes over");

    unscheduled_during(&db, "Home next", "2026-07-02", "2027-07-01", 1_000, &[home]);
    assert!(status(&db, both).expiring_warning, "the cabin still isn't taken over");

    unscheduled_during(&db, "Cabin next", "2026-07-02", "2027-07-01", 1_000, &[cabin]);
    assert!(
        !status(&db, both).expiring_warning,
        "each place has a successor starting the next day"
    );

    // One that applies at every location is taken over only by another that does.
    let db = TestDb::new();
    let home = place(&db, "Home");
    let every = unscheduled_during(&db, "Every", "2026-01-01", "2026-07-01", 1_000, &[]);
    unscheduled_during(&db, "Home next", "2026-07-02", "2027-07-01", 1_000, &[home]);
    assert!(status(&db, every).expiring_warning);
    let db = TestDb::new();
    let every = unscheduled_during(&db, "Every", "2026-01-01", "2026-07-01", 1_000, &[]);
    unscheduled_during(&db, "Every next", "2026-07-02", "2027-07-01", 1_000, &[]);
    assert!(!status(&db, every).expiring_warning);
}

// --- 029 FR-010: deleting a policy, and a location a policy lists --------------------------------

#[test]
fn deleting_a_policy_says_which_scheduled_records_fall_to_other_coverage() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    let rider =
        insurance_ops::create_policy(&db.conn, &policy("Rider", "2026-01-01", FAR_END, None))
            .unwrap()
            .id;
    unscheduled(&db, "Home cover", 50_000, &[home]);
    let one = gun(&db, "One", 2_000, Some(home));
    let two = gun(&db, "Two", 2_000, Some(cabin));
    for id in [one, two] {
        insurance_ops::assign_firearm_coverage(&db.conn, id, Some(rider), Some(2_000)).unwrap();
    }
    let impact = insurance_ops::get_policy_deletion_impact(&db.conn, rider).unwrap();
    assert_eq!(impact.unschedule_outcome, "mixed");

    unscheduled(&db, "Cabin cover", 50_000, &[cabin]);
    let impact = insurance_ops::get_policy_deletion_impact(&db.conn, rider).unwrap();
    assert_eq!(impact.unschedule_outcome, "blanket");
}

#[test]
fn a_location_is_not_deleted_while_it_is_the_only_one_a_policy_applies_at() {
    let db = TestDb::new();
    let (home, cabin) = (place(&db, "Home"), place(&db, "Cabin"));
    let only = unscheduled(&db, "Home only", 50_000, &[home]);
    let err = location_ops::delete_storage_location(&db.conn, home, None).unwrap_err();
    assert_eq!(err.code, "STORAGE_LOCATION_ONLY_FOR_POLICY");
    assert!(
        err.message.starts_with("Home only applies only at this storage location"),
        "{}",
        err.message
    );
    let impact =
        serde_json::to_value(location_ops::get_deletion_impact(&db.conn, home).unwrap()).unwrap();
    assert_eq!(impact["onlyLocationOf"][0]["name"], "Home only");

    // Once the policy applies at another, deleting takes this one off it.
    let mut input = policy("Home only", "2026-01-01", "2026-12-31", Some(50_000));
    input.covers_every_storage_location = Some(false);
    input.storage_location_ids = vec![home, cabin];
    insurance_ops::update_policy(&db.conn, only, &input).unwrap();
    location_ops::delete_storage_location(&db.conn, home, None).unwrap();
    assert_eq!(insurance_ops::get_policy(&db.conn, only).unwrap().storage_location_ids, [cabin]);
}
