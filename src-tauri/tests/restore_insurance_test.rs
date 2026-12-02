//! The insurance question and restoring a policy on its own (031 US4-1 to
//! US4-5, US5-1 to US5-3, FR-021 to FR-025). Dates are far from today, so a
//! policy is plainly in force or plainly ended.

use crate::support;

use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::insurance::{ScheduledFirearmsAction, ops as insurance};
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::models::record::DocumentOwner;
use hoplodex_lib::models::restore::{Answers, InsuranceAnswer, Kind};
use rusqlite::Connection;

use crate::restore_compare_test::{current, gone, keys};
use crate::restore_sources_test::World;

const ACTIVE: (&str, &str) = ("2000-01-01", "2099-12-31");
const ENDED: (&str, &str) = ("2000-01-01", "2001-01-01");

fn policy(world: &World, name: &str, dates: (&str, &str)) -> i64 {
    world
        .session
        .write(world.id(), |conn| {
            insurance::create_policy(conn, &support::policy(name, dates.0, dates.1, None))
        })
        .unwrap()
        .id
}

fn schedule(world: &World, firearm: i64, policy: i64, amount: i64) {
    world
        .session
        .write(world.id(), |conn| {
            insurance::assign_firearm_coverage(conn, firearm, Some(policy), Some(amount))
        })
        .unwrap();
}

fn delete_policy(world: &World, id: i64) {
    world
        .session
        .write(world.id(), |conn| {
            insurance::delete_policy(
                conn,
                id,
                true,
                Some(&ScheduledFirearmsAction::Unschedule { confirm_unschedule: Some(true) }),
            )
        })
        .unwrap();
}

fn count(world: &World, sql: &'static str) -> i64 {
    world
        .session
        .read(world.id(), |conn: &Connection| {
            Ok(conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap())
        })
        .unwrap()
}

fn answer(a: InsuranceAnswer) -> Answers {
    Answers { insurance: Some(a), ..Answers::default() }
}

/// A firearm scheduled on a policy, a backup, then the policy deleted.
fn scheduled_then_policy_deleted(dates: (&str, &str)) -> (World, i64, i64, std::path::PathBuf) {
    let world = World::new();
    let firearm = world.add_firearm("Colt", "Python", "A1");
    let policy = policy(&world, "Home", dates);
    schedule(&world, firearm, policy, 750);
    world
        .session
        .write(world.id(), |conn| {
            documents::add_document(
                conn,
                DocumentOwner::Policy(policy),
                b"the declarations",
                "dec.txt",
            )
        })
        .unwrap();
    let backup = world.backup(1);
    delete_policy(&world, policy);
    (world, firearm, policy, backup)
}

// 031 US4-1, FR-021: a changed record's coverage whose policy is gone and
// still in force asks, with neither answer chosen for the user.
#[test]
fn restoring_a_coverage_asks_what_to_do_about_the_policy() {
    let (world, firearm, _, backup) = scheduled_then_policy_deleted(ACTIVE);
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, firearm);

    let comparison = world.compare(source, &target);
    let question = comparison.insurance_question.clone().unwrap();
    assert_eq!(question.policy_name, "Home");
    assert!(question.can_restore_policy);
    assert!(keys(&comparison).contains(&"coverage"));

    let err = world.apply(source, &target, &["coverage"], &Answers::default(), true).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR", "neither answer is chosen for them");

    // Restore the firearm and ignore the policy: it stays unscheduled.
    world
        .apply(source, &target, &["coverage"], &answer(InsuranceAnswer::WithoutPolicy), true)
        .unwrap();
    assert_eq!(world.firearm(firearm).insurance_policy_id, None);
    assert_eq!(count(&world, "SELECT count(*) FROM insurance_policies"), 0);
}

// 031 US4-2, FR-024: also restoring the policy brings it back with its fields
// and documents and schedules only this record, in one step.
#[test]
fn also_restoring_the_policy_schedules_the_record_on_it() {
    let (world, firearm, old_policy, backup) = scheduled_then_policy_deleted(ACTIVE);
    let other = world.add_firearm("Ruger", "Mk IV", "B2");
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, firearm);

    world
        .apply(source, &target, &["coverage"], &answer(InsuranceAnswer::AlsoRestorePolicy), true)
        .unwrap();

    let back = world.firearm(firearm);
    assert!(back.insurance_policy_id.is_some());
    assert_eq!(back.scheduled_coverage_amount, Some(750));
    assert_eq!(
        world.firearm(other).insurance_policy_id,
        None,
        "no other record is scheduled by it"
    );
    assert_eq!(count(&world, "SELECT count(*) FROM insurance_policies"), 1);
    assert_eq!(
        count(&world, "SELECT count(*) FROM document_attachments WHERE policy_id IS NOT NULL"),
        1
    );
    let _ = old_policy;
}

// 031 US4-1, FR-021: a deleted record scheduled on a gone policy asks too,
// and each answer does what it says.
#[test]
fn a_deleted_record_asks_about_its_policy() {
    for also in [false, true] {
        let (world, firearm, _, backup) = scheduled_then_policy_deleted(ACTIVE);
        world
            .session
            .write(world.id(), |c| {
                hoplodex_lib::commands::firearms::ops::delete_firearm(c, firearm, true)
            })
            .unwrap();
        let source = world.open_typed(&backup).source_id;
        let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
        let target = gone(Kind::Firearm, list.firearms[0].backup_id);
        let comparison = world.compare(source, &target);
        assert!(comparison.insurance_question.is_some());
        let chosen = keys(&comparison);
        assert_eq!(
            world.apply(source, &target, &chosen, &Answers::default(), false).unwrap_err().code,
            "VALIDATION_ERROR"
        );

        let answer = answer(if also {
            InsuranceAnswer::AlsoRestorePolicy
        } else {
            InsuranceAnswer::WithoutPolicy
        });
        let result = world.apply(source, &target, &chosen, &answer, false).unwrap();

        let back = world.firearm(result.record_id);
        assert_eq!(back.insurance_policy_id.is_some(), also);
        assert_eq!(back.scheduled_coverage_amount, also.then_some(750));
        assert_eq!(count(&world, "SELECT count(*) FROM insurance_policies"), i64::from(also));
    }
}

// 031 US4-3, FR-022: an ended policy asks nothing: the record comes back
// unscheduled and the comparison says so.
#[test]
fn an_ended_policy_asks_nothing() {
    let (world, firearm, _, backup) = scheduled_then_policy_deleted(ENDED);
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, firearm);

    let comparison = world.compare(source, &target);

    assert!(comparison.insurance_question.is_none());
    assert!(comparison.notes.iter().any(|n| n.contains("has ended")));
}

// 031 US4-4: a policy still there is scheduled with the backup's amount, no question.
#[test]
fn a_policy_that_is_still_there_is_scheduled_without_asking() {
    let world = World::new();
    let firearm = world.add_firearm("Colt", "Python", "A1");
    let policy = policy(&world, "Home", ACTIVE);
    schedule(&world, firearm, policy, 750);
    let backup = world.backup(1);
    schedule(&world, firearm, policy, 100);
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, firearm);
    let comparison = world.compare(source, &target);
    assert!(comparison.insurance_question.is_none());

    world.apply(source, &target, &["coverage"], &Answers::default(), true).unwrap();

    assert_eq!(world.firearm(firearm).scheduled_coverage_amount, Some(750));
}

// 031 US4-5, FR-023: a name now in use makes restoring the policy unavailable, with the reason.
#[test]
fn a_policy_name_now_in_use_makes_the_second_answer_unavailable() {
    let (world, firearm, _, backup) = scheduled_then_policy_deleted(ACTIVE);
    policy(&world, "Home", ("2010-01-01", "2090-01-01"));
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, firearm);

    let comparison = world.compare(source, &target);
    let question = comparison.insurance_question.clone().unwrap();
    let err = world
        .apply(source, &target, &["coverage"], &answer(InsuranceAnswer::AlsoRestorePolicy), true)
        .unwrap_err();

    assert!(!question.can_restore_policy);
    assert!(question.reason.is_some());
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(world.firearm(firearm).insurance_policy_id, None);
}

// 031 US5-1: a changed policy's fields and documents are chosen like a record's.
#[test]
fn a_changed_policy_is_compared_and_restored_like_a_record() {
    let world = World::new();
    let policy = policy(&world, "Home", ACTIVE);
    world
        .session
        .write(world.id(), |conn| {
            documents::add_document(conn, DocumentOwner::Policy(policy), b"dec", "dec.txt")
        })
        .unwrap();
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            let mut input = support::policy("Home", "2000-01-01", "2098-01-01", Some(5000));
            input.agent_name = Some("Mistake".into());
            insurance::update_policy(conn, policy, &input)
        })
        .unwrap();
    world
        .session
        .write(world.id(), |c| {
            c.execute("DELETE FROM document_attachments", [])
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Policy, policy);

    let comparison = world.compare(source, &target);
    assert_eq!(keys(&comparison)[..3], ["field:agent", "field:blanket", "field:dates"]);
    let chosen: Vec<&str> = keys(&comparison);
    world.apply(source, &target, &chosen, &Answers::default(), true).unwrap();

    assert_eq!(count(&world, "SELECT count(*) FROM document_attachments"), 1);
    let policy = world.session.read(world.id(), |c| insurance::get_policy(c, policy)).unwrap();
    assert_eq!(policy.effective_end_date, "2099-12-31");
    assert_eq!(policy.agent_name, None);
}

// 031 US5-2, US5-3, FR-025: a deleted policy returns as the same policy, and
// offers the records it covered, unscheduled ones chosen.
#[test]
fn a_deleted_policy_returns_and_offers_the_records_it_covered() {
    let (world, firearm, _, backup) = scheduled_then_policy_deleted(ACTIVE);
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    assert_eq!(list.policies.len(), 1);
    let target = gone(Kind::Policy, list.policies[0].backup_id);
    let comparison = world.compare(source, &target);
    let record = comparison.differences.iter().find(|d| d.section == "policyRecord").unwrap();
    assert!(record.chosen_at_first, "it is unscheduled now");
    let chosen = keys(&comparison);

    let result = world.apply(source, &target, &chosen, &Answers::default(), false).unwrap();

    assert_eq!(world.firearm(firearm).insurance_policy_id, Some(result.record_id));
    assert_eq!(world.firearm(firearm).scheduled_coverage_amount, Some(750));
    assert_eq!(
        count(&world, "SELECT count(*) FROM document_attachments WHERE policy_id IS NOT NULL"),
        1
    );
}

// 031 FR-008, FR-023: the blanket limit and the settings 026 ties to it are
// one choice, so restoring it brings back the limit per record too.
#[test]
fn restoring_the_blanket_coverage_restores_the_limit_per_record_with_it() {
    let world = World::new();
    let id = world
        .session
        .write(world.id(), |conn| {
            insurance::create_policy(
                conn,
                &support::policy("Home", ACTIVE.0, ACTIVE.1, Some(100_000)),
            )
        })
        .unwrap()
        .id;
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            let mut input = support::policy("Home", ACTIVE.0, ACTIVE.1, Some(200_000));
            input.limit_per_record = Some(150_000);
            insurance::update_policy(conn, id, &input)
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Policy, id));
    assert_eq!(keys(&comparison), ["field:blanket"]);
    let row = &comparison.differences[0];
    assert_eq!(row.label, "Unscheduled coverage");
    assert!(row.now.contains("Limit per firearm or accessory: $150,000"), "{}", row.now);
    assert!(row.backup.contains("Limit per firearm or accessory: $100,000"), "{}", row.backup);

    world
        .apply(source, &current(Kind::Policy, id), &["field:blanket"], &Answers::default(), true)
        .unwrap();

    let policy = world.session.read(world.id(), |c| insurance::get_policy(c, id)).unwrap();
    assert_eq!(policy.blanket_coverage_limit, Some(100_000));
    assert_eq!(policy.limit_per_record, Some(100_000));
}
