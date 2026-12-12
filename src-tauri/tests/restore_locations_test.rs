//! Restoring from a backup puts things back in the storage location they were
//! in, matched by its permanent uid, never by the integer id a backup happens
//! to number it with (029 FR-016, 029 US2; 031 FR-016, FR-024). Real backups,
//! real locations; a location is deleted and another made in its place so the
//! integer id is reused.

use crate::support;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::{ScheduledFirearmsAction, ops as insurance};
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::insurance_policy::InsurancePolicy;
use hoplodex_lib::models::restore::{Answers, Kind};
use hoplodex_lib::models::storage_location::StorageLocationInput;

use crate::restore_compare_test::{current, gone, keys};
use crate::restore_sources_test::World;

const DATES: (&str, &str) = ("2000-01-01", "2099-12-31");

fn place(world: &World, name: &str) -> i64 {
    let input = StorageLocationInput { name: name.into(), notes: None };
    world
        .session
        .write(world.id(), |conn| locations::create_storage_location(conn, &input))
        .unwrap()
        .id
}

fn delete_place(world: &World, id: i64) {
    world
        .session
        .write(world.id(), |conn| locations::delete_storage_location(conn, id, None))
        .unwrap();
}

/// Lets the next record of `table` take the number just freed, as a database
/// from before 406 did.
fn rewind(world: &World, table: &str) {
    world
        .session
        .write(world.id(), |conn| {
            support::rewind_record_numbers(conn, table);
            Ok(())
        })
        .unwrap();
}

fn put_at(world: &World, firearm: i64, place: Option<i64>) {
    world.edit(firearm, |f| f.storage_location_id = place);
}

fn unscheduled(world: &World, name: &str, places: Option<&[i64]>) -> i64 {
    let mut input = support::policy(name, DATES.0, DATES.1, Some(1_000));
    if let Some(places) = places {
        input.covers_every_storage_location = Some(false);
        input.storage_location_ids = places.to_vec();
    }
    world.session.write(world.id(), |conn| insurance::create_policy(conn, &input)).unwrap().id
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

fn policy(world: &World, id: i64) -> InsurancePolicy {
    world.session.read(world.id(), |conn| insurance::get_policy(conn, id)).unwrap()
}

fn the_only_policy(world: &World) -> InsurancePolicy {
    let id: i64 = world
        .session
        .read(world.id(), |conn| {
            Ok(conn.query_row("SELECT id FROM insurance_policies", [], |r| r.get(0)).unwrap())
        })
        .unwrap();
    policy(world, id)
}

/// A deleted firearm brought back, with everything the comparison offers.
fn bring_back_firearm(
    world: &World,
    backup: &std::path::Path,
) -> (i64, hoplodex_lib::models::restore::RestoreComparison) {
    let source = world.open_typed(backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);
    let comparison = world.compare(source, &target);
    let chosen: Vec<&str> = keys(&comparison);
    let result = world.apply(source, &target, &chosen, &Answers::default(), false).unwrap();
    (result.record_id, comparison)
}

/// A deleted policy brought back on its own.
fn bring_back_policy(world: &World, backup: &std::path::Path) -> Vec<String> {
    let source = world.open_typed(backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Policy, list.policies[0].backup_id);
    let comparison = world.compare(source, &target);
    let chosen: Vec<&str> = keys(&comparison);
    world.apply(source, &target, &chosen, &Answers::default(), false).unwrap();
    comparison.notes
}

// 029 FR-016: a deleted record comes back in the location it was in, while
// that location is still there, and the comparison names it.
#[test]
fn a_deleted_record_comes_back_where_it_was_when_that_location_is_still_there() {
    let world = World::new();
    place(&world, "Home");
    let cabin = place(&world, "Cabin");
    let id = world.add_firearm("Colt", "Python", "A1");
    put_at(&world, id, Some(cabin));
    let backup = world.backup(1);
    world.session.write(world.id(), |conn| firearms::delete_firearm(conn, id, true)).unwrap();

    let (back, comparison) = bring_back_firearm(&world, &backup);
    assert!(
        comparison.fields.iter().any(|l| l.label == "Storage location" && l.value == "Cabin"),
        "the comparison names the location by uid lookup: {:?}",
        comparison.fields
    );
    assert!(comparison.notes.is_empty(), "nothing is left out: {:?}", comparison.notes);
    assert_eq!(world.firearm(back).storage_location_id, Some(cabin));
}

// 029 FR-016: with its location deleted since, a record comes back with none,
// and the comparison says so before anything is restored.
#[test]
fn a_deleted_record_whose_location_is_gone_comes_back_with_none_and_says_so() {
    let world = World::new();
    let home = place(&world, "Home");
    let id = world.add_firearm("Colt", "Python", "A1");
    put_at(&world, id, Some(home));
    let backup = world.backup(1);
    world.session.write(world.id(), |conn| firearms::delete_firearm(conn, id, true)).unwrap();
    delete_place(&world, home);

    let (back, comparison) = bring_back_firearm(&world, &backup);
    let notes = comparison.notes;
    assert_eq!(world.firearm(back).storage_location_id, None);
    assert_eq!(
        notes,
        [
            "It was kept at Home, which is no longer in the collection, so it comes back with no storage location."
        ]
    );
}

// 029 FR-016: an integer id the backup used for one location may belong to
// another now; the record never lands there.
#[test]
fn a_reused_integer_id_never_puts_a_record_in_another_location() {
    let world = World::new();
    let home = place(&world, "Home");
    let id = world.add_firearm("Colt", "Python", "A1");
    put_at(&world, id, Some(home));
    let backup = world.backup(1);
    world.session.write(world.id(), |conn| firearms::delete_firearm(conn, id, true)).unwrap();
    delete_place(&world, home);
    rewind(&world, "storage_locations");
    let cabin = place(&world, "Cabin");
    assert_eq!(cabin, home, "the freed integer id is handed out again");

    let (back, comparison) = bring_back_firearm(&world, &backup);
    let notes = comparison.notes;
    assert_eq!(world.firearm(back).storage_location_id, None, "not Cabin");
    assert_eq!(notes.len(), 1);
}

// 029 FR-016: a changed record keeps its current location and the comparison
// offers no row for it.
#[test]
fn a_changed_record_keeps_its_current_location() {
    let world = World::new();
    let home = place(&world, "Home");
    let cabin = place(&world, "Cabin");
    let id = world.add_firearm("Colt", "Python", "A1");
    put_at(&world, id, Some(home));
    let backup = world.backup(1);
    put_at(&world, id, Some(cabin));
    world.edit(id, |f| f.notes = Some("changed".into()));

    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Firearm, id);
    let comparison = world.compare(source, &target);
    assert_eq!(keys(&comparison), ["field:notes"], "no row for the location");
    world.apply(source, &target, &["field:notes"], &Answers::default(), true).unwrap();
    let back = world.firearm(id);
    assert_eq!(back.notes, None);
    assert_eq!(back.storage_location_id, Some(cabin));
}

// 029 FR-016: an every-location policy comes back every-location.
#[test]
fn a_deleted_policy_that_applied_everywhere_still_does() {
    let world = World::new();
    place(&world, "Home");
    let id = unscheduled(&world, "Blanket", None);
    let backup = world.backup(1);
    delete_policy(&world, id);

    assert!(bring_back_policy(&world, &backup).is_empty());
    let back = the_only_policy(&world);
    assert_eq!(back.covers_every_storage_location, Some(true));
    assert!(back.storage_location_ids.is_empty());
}

// 029 FR-016: a limited policy keeps the locations still here, drops the
// ones that are gone and says so.
#[test]
fn a_deleted_limited_policy_keeps_the_locations_still_there_and_drops_the_rest() {
    let world = World::new();
    let home = place(&world, "Home");
    let cabin = place(&world, "Cabin");
    let id = unscheduled(&world, "Limited", Some(&[home, cabin]));
    let backup = world.backup(1);
    delete_policy(&world, id);
    delete_place(&world, home);

    let notes = bring_back_policy(&world, &backup);
    assert_eq!(
        notes,
        ["It also applied at Home, which is no longer in the collection, so it is left out."]
    );
    let back = the_only_policy(&world);
    assert_eq!(back.covers_every_storage_location, Some(false));
    assert_eq!(back.storage_location_ids, [cabin]);
}

// 029 FR-014, FR-016: with none of its locations left it is "Locations not
// recorded", the state of a policy from before locations.
#[test]
fn a_deleted_limited_policy_with_no_location_left_is_not_recorded() {
    let world = World::new();
    let home = place(&world, "Home");
    let id = unscheduled(&world, "Limited", Some(&[home]));
    let backup = world.backup(1);
    delete_policy(&world, id);
    delete_place(&world, home);

    let notes = bring_back_policy(&world, &backup);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("locations not recorded"), "{notes:?}");
    let back = the_only_policy(&world);
    assert_eq!(back.covers_every_storage_location, None);
    assert!(back.storage_location_ids.is_empty());
}

// 029 FR-016: a reused integer id must not limit the policy to another place.
#[test]
fn a_reused_integer_id_never_limits_a_policy_to_another_location() {
    let world = World::new();
    let home = place(&world, "Home");
    let id = unscheduled(&world, "Limited", Some(&[home]));
    let backup = world.backup(1);
    delete_policy(&world, id);
    delete_place(&world, home);
    rewind(&world, "storage_locations");
    let cabin = place(&world, "Cabin");
    assert_eq!(cabin, home, "the freed integer id is handed out again");

    bring_back_policy(&world, &backup);
    let back = the_only_policy(&world);
    assert_eq!(back.covers_every_storage_location, None, "not recorded, not limited to Cabin");
    assert!(back.storage_location_ids.is_empty());
}

// 029 FR-016: restoring a changed policy's unscheduled settings takes where it
// applies with them, matched by uid; restoring anything else leaves it.
#[test]
fn a_changed_policys_unscheduled_group_takes_where_it_applies_by_uid() {
    let world = World::new();
    let home = place(&world, "Home");
    let cabin = place(&world, "Cabin");
    let id = unscheduled(&world, "Limited", Some(&[home]));
    let backup = world.backup(1);
    // Now it applies at the cabin, with another limit.
    world
        .session
        .write(world.id(), |conn| {
            let mut input = support::policy("Limited", DATES.0, DATES.1, Some(2_000));
            input.covers_every_storage_location = Some(false);
            input.storage_location_ids = vec![cabin];
            insurance::update_policy(conn, id, &input)
        })
        .unwrap();

    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Policy, id);
    let comparison = world.compare(source, &target);
    let blanket = comparison.differences.iter().find(|d| d.key == "field:blanket").unwrap();
    assert!(blanket.now.contains("Locations: Cabin"), "{}", blanket.now);
    assert!(blanket.backup.contains("Locations: Home"), "{}", blanket.backup);
    world.apply(source, &target, &["field:blanket"], &Answers::default(), true).unwrap();
    let back = policy(&world, id);
    assert_eq!(back.blanket_coverage_limit, Some(1_000));
    assert_eq!(back.storage_location_ids, [home]);
}

// 029 FR-014: a policy with no choice recorded can still have one of its
// other fields restored, and stays "not recorded".
#[test]
fn a_policy_with_no_choice_recorded_can_still_have_a_field_restored() {
    let world = World::new();
    let id = unscheduled(&world, "Old", None);
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "UPDATE insurance_policies SET covers_every_storage_location = NULL WHERE id = ?1",
                [id],
            )
            .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            conn.execute("UPDATE insurance_policies SET notes = 'changed' WHERE id = ?1", [id])
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();

    let source = world.open_typed(&backup).source_id;
    let target = current(Kind::Policy, id);
    world.apply(source, &target, &["field:notes"], &Answers::default(), true).unwrap();
    let back = policy(&world, id);
    assert_eq!(back.notes, None);
    assert_eq!(back.covers_every_storage_location, None);
}
