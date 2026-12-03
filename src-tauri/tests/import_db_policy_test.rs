//! Insurance policies and mounts in an import (032 US3-1 to US3-4, FR-011,
//! FR-012; 032 research.md §6). Real databases, real documents.

use crate::import_db_apply_test::{answers, apply, backup_id, check, choice, count, here_id};
use crate::import_db_sources_test::{Other, open_typed, other_passphrase, seed};
use crate::restore_sources_test::World;
use crate::support;

use hoplodex_lib::models::import_database::{How, ImportAnswers};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::restore::Kind;

fn scheduled_on(conn: &rusqlite::Connection, firearm: i64, policy: i64, amount: i64) {
    conn.execute(
        "UPDATE firearms SET insurance_policy_id = ?1, scheduled_coverage_amount = ?2 WHERE id = ?3",
        [policy, amount, firearm],
    )
    .unwrap();
}

/// A firearm "Colt" scheduled at 500 on a policy named `policy` (dates given).
fn with_policy(world: &World, name: &str, policy: &str, start: &str, end: &str) -> (Other, u64) {
    let other = Other::make(world, name, &other_passphrase(), |conn| {
        let id = seed::firearm(conn, "Colt", "Python", "A100");
        let policy = seed::policy(conn, policy, start, end);
        seed::document(conn, RecordRef::Firearm(id), "x.txt");
        scheduled_on(conn, id, policy, 500);
        let policy_doc = hoplodex_lib::models::record::DocumentOwner::Policy(policy);
        hoplodex_lib::commands::documents::ops::add_document(
            conn,
            policy_doc,
            b"policy terms",
            "terms.txt",
        )
        .unwrap();
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

fn firearm_policy(world: &World) -> Option<(String, i64)> {
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT p.name, f.scheduled_coverage_amount FROM firearms f
                     JOIN insurance_policies p ON p.id = f.insurance_policy_id",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok())
        })
        .unwrap()
}

// 032 US3-1, FR-011: a chosen record scheduled on a policy that matches none
// here and has not ended is one question, with its records, and no answer is refused.
#[test]
fn a_policy_that_is_not_here_is_asked_about_once_and_unanswered_saves_nothing() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let policy = backup_id(&world, source, Kind::Policy, "Homeowners");

    let checked = check(&world, source, &[choice(Kind::Firearm, colt, How::New)]);
    let err = apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap_err();

    assert_eq!(checked.policy_questions.len(), 1);
    let question = &checked.policy_questions[0];
    assert_eq!(question.policy_backup_id, policy);
    assert_eq!(question.policy_name, "Homeowners");
    assert_eq!(question.records, ["Colt Python"]);
    assert!(question.can_copy_policy);
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(count(&world, "firearms"), 0);
}

// 032 US3-1: "without the policy" brings the record in unscheduled.
#[test]
fn without_the_policy_the_record_arrives_unscheduled() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let policy = backup_id(&world, source, Kind::Policy, "Homeowners");

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &answers(policy, "withoutPolicy"),
        false,
    )
    .unwrap();

    assert_eq!(count(&world, "firearms"), 1);
    assert_eq!(count(&world, "insurance_policies"), 0);
    assert_eq!(firearm_policy(&world), None);
}

// 032 US3-2: "also copy" brings the policy with its documents and schedules the
// record on it with the other database's amount; two records share the one policy.
#[test]
fn also_copy_brings_the_policy_and_its_documents_and_schedules_the_record() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let policy = backup_id(&world, source, Kind::Policy, "Homeowners");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &answers(policy, "alsoCopyPolicy"),
        false,
    )
    .unwrap();

    assert_eq!(result.created.policies, 1);
    assert_eq!(firearm_policy(&world), Some(("Homeowners".to_owned(), 500)));
    assert_eq!(count(&world, "document_attachments"), 2, "the record's and the policy's");
}

// 032 US3-3: an ended policy asks nothing, the record arrives unscheduled and a note says so.
#[test]
fn an_ended_policy_asks_nothing_and_is_noted() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Old policy", "2000-01-01", "2000-12-31");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");

    let checked = check(&world, source, &[choice(Kind::Firearm, colt, How::New)]);
    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert!(checked.policy_questions.is_empty());
    assert!(
        result.notes.iter().any(|n| n.contains("Old policy") && n.contains("ended")),
        "{:?}",
        result.notes
    );
    assert_eq!(firearm_policy(&world), None);
}

// 032 US3-2: a policy here that matches (by name) is used with the other's amount and asks nothing.
#[test]
fn a_matching_policy_here_is_used_with_the_others_amount() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::insurance::ops::create_policy(
                conn,
                &support::policy("HOMEOWNERS", "2099-02-01", "2099-11-30", None),
            )
        })
        .unwrap();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");

    let checked = check(&world, source, &[choice(Kind::Firearm, colt, How::New)]);
    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert!(checked.policy_questions.is_empty());
    assert_eq!(count(&world, "insurance_policies"), 1);
    assert_eq!(firearm_policy(&world), Some(("HOMEOWNERS".to_owned(), 500)));
}

// 032 FR-011: "also copy" is unavailable, with the reason, where the policy's
// name is in use by a policy that is not the same one.
#[test]
fn also_copy_is_unavailable_where_the_policy_cannot_be_made() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    // Here, a blanket policy running over the same dates: the copy would overlap it.
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::insurance::ops::create_policy(
                conn,
                &support::policy("Umbrella", "2099-01-01", "2099-12-31", Some(1000)),
            )
        })
        .unwrap();
    let other_blanket = Other::make(&world, "B", &other_passphrase(), |conn| {
        let id = seed::firearm(conn, "Ruger", "Mk IV", "R1");
        let policy = hoplodex_lib::commands::insurance::ops::create_policy(
            conn,
            &support::policy("Blanket two", "2099-06-01", "2099-12-31", Some(500)),
        )
        .unwrap()
        .id;
        scheduled_on(conn, id, policy, 100);
    });
    let blanket_source = open_typed(&world, &other_blanket).source_id;
    let ruger = backup_id(&world, blanket_source, Kind::Firearm, "Ruger");
    let policy = backup_id(&world, blanket_source, Kind::Policy, "Blanket two");

    let checked = check(&world, blanket_source, &[choice(Kind::Firearm, ruger, How::New)]);
    let err = apply(
        &world,
        blanket_source,
        &[choice(Kind::Firearm, ruger, How::New)],
        &answers(policy, "alsoCopyPolicy"),
        false,
    )
    .unwrap_err();

    assert!(!checked.policy_questions[0].can_copy_policy);
    assert!(checked.policy_questions[0].reason.is_some());
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(here_id(&world, Kind::Firearm, "Ruger"), None);
    let _ = source;
}

// 032 US3-2: a policy chosen on its own is matched and brought in as a record is, with its documents.
#[test]
fn a_policy_chosen_on_its_own_comes_with_its_documents() {
    let world = World::new();
    let (_other, source) = with_policy(&world, "P", "Homeowners", "2099-01-01", "2099-12-31");
    let policy = backup_id(&world, source, Kind::Policy, "Homeowners");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Policy, policy, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(result.created.policies, 1);
    assert_eq!(count(&world, "insurance_policies"), 1);
    assert_eq!(count(&world, "document_attachments"), 1);
}

fn mounted_on(world: &World, item_make: &str) -> Option<String> {
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT h.make FROM mounts m
                     JOIN accessories a ON a.id = m.item_accessory_id
                     JOIN firearms h ON h.id = m.host_firearm_id WHERE a.make = ?1",
                    [item_make],
                    |r| r.get(0),
                )
                .ok())
        })
        .unwrap()
}

fn with_mount(world: &World) -> (Other, u64) {
    let other = Other::make(world, "M", &other_passphrase(), |conn| {
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        let scope = seed::accessory(conn, "Leupold", "VX-3");
        seed::mount(conn, RecordRef::Accessory(scope), RecordRef::Firearm(colt));
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

// 032 US3-4, FR-012: a firearm chosen with its mounted item arrives with it mounted.
#[test]
fn a_firearm_and_its_item_arrive_mounted() {
    let world = World::new();
    let (_other, source) = with_mount(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Accessory, scope, How::New), choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(result.mounts, 1);
    assert_eq!(mounted_on(&world, "Leupold").as_deref(), Some("Colt"));
}

// 032 US3-4: an item left unticked is not brought in, and the firearm arrives without it.
#[test]
fn an_unticked_item_is_not_brought_in() {
    let world = World::new();
    let (_other, source) = with_mount(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(count(&world, "accessories"), 0);
    assert_eq!(count(&world, "mounts"), 0);
}

// 032 FR-012: an item whose host is neither chosen nor here arrives unmounted,
// and the check says why.
#[test]
fn an_item_whose_host_is_not_here_arrives_unmounted_and_says_so() {
    let world = World::new();
    let (_other, source) = with_mount(&world);
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");

    let checked = check(&world, source, &[choice(Kind::Accessory, scope, How::New)]);
    apply(
        &world,
        source,
        &[choice(Kind::Accessory, scope, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(checked.unmounted.len(), 1);
    assert!(checked.unmounted[0].contains("Leupold VX-3"));
    assert_eq!(count(&world, "accessories"), 1);
    assert_eq!(mounted_on(&world, "Leupold"), None);
}

// 032 FR-012: a host here, found by its serial number, takes the item.
#[test]
fn a_host_already_here_by_serial_takes_the_item() {
    let world = World::new();
    world.add_firearm("colt", "python", "a100");
    let (_other, source) = with_mount(&world);
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");

    let checked = check(&world, source, &[choice(Kind::Accessory, scope, How::New)]);
    apply(
        &world,
        source,
        &[choice(Kind::Accessory, scope, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert!(checked.unmounted.is_empty());
    assert_eq!(mounted_on(&world, "Leupold").as_deref(), Some("colt"));
}

// 032 FR-012: an item whose host is an accessory already here (the same
// identifier) is mounted on it, and the check says nothing is left unmounted.
#[test]
fn an_item_is_mounted_on_an_accessory_host_already_here() {
    let world = World::new();
    let other = Other::make(&world, "Chain", &other_passphrase(), |conn| {
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        let rail = seed::accessory(conn, "Midwest", "Rail");
        let optic = seed::accessory(conn, "Trijicon", "ACOG");
        seed::mount(conn, RecordRef::Accessory(rail), RecordRef::Firearm(colt));
        seed::mount(conn, RecordRef::Accessory(optic), RecordRef::Accessory(rail));
    });
    let source = open_typed(&world, &other).source_id;
    let rail = backup_id(&world, source, Kind::Accessory, "Midwest");
    let optic = backup_id(&world, source, Kind::Accessory, "Trijicon");
    apply(
        &world,
        source,
        &[choice(Kind::Accessory, rail, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    let choices = [choice(Kind::Accessory, optic, How::New)];
    let checked = check(&world, source, &choices);
    let result = apply(&world, source, &choices, &ImportAnswers::default(), false).unwrap();

    assert!(checked.unmounted.is_empty());
    assert_eq!(result.mounts, 1);
    let host: String = world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT h.make FROM mounts m
                     JOIN accessories a ON a.id = m.item_accessory_id
                     JOIN accessories h ON h.id = m.host_accessory_id WHERE a.make = 'Trijicon'",
                    [],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(host, "Midwest");
}

// 032 FR-012: an item whose host was added as new (an identifier of its own) is mounted on it.
#[test]
fn an_item_is_mounted_on_a_host_added_as_new() {
    let world = World::new();
    // Colt is here under the other database's identifier, so adding it again is a copy.
    let (_other, source) = with_mount(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let scope = backup_id(&world, source, Kind::Accessory, "Leupold");
    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();
    // A second firearm of the same make (a different serial number is not needed: it is disposed).
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "UPDATE firearms SET status = 'disposed', disposition_type = 'sold',
                 disposition_recipient = 'x', disposition_date = '2020-01-01'",
                [],
            )
            .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::AddAsNew), choice(Kind::Accessory, scope, How::New)],
        &ImportAnswers::default(),
        false,
    )
    .unwrap();

    assert_eq!(count(&world, "firearms"), 2);
    // 032 FR-012: on the copy just added, not on the disposed Colt that shares the source's identifier.
    let (hosts, on_new, on_old) = world
        .session
        .read(world.id(), |conn| {
            let ids: Vec<i64> = conn
                .prepare("SELECT id FROM firearms ORDER BY id")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            let on = |id: i64| {
                conn.query_row(
                    "SELECT COUNT(*) FROM mounts WHERE host_firearm_id = ?1",
                    [id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap()
            };
            Ok((ids.len(), on(ids[1]), on(ids[0])))
        })
        .unwrap();
    assert_eq!((hosts, on_new, on_old), (2, 1, 0));
    assert_eq!(mounted_on(&world, "Leupold").as_deref(), Some("Colt"));
}
