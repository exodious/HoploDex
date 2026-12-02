//! How an import meets storage locations (032 FR-011 with 029 FR-016). These pin
//! what the shared restore path does today: a location is matched by its
//! permanent `uid`, never by the other database's integer id, and one that has no
//! match here leaves the record without a location. Real databases.

use crate::import_db_apply_test::{answers, apply, backup_id, choice, count};
use crate::import_db_sources_test::{Other, open_import, open_typed, other_passphrase, seed};
use crate::passphrase_dialog_test::Scripted;
use crate::restore_sources_test::World;
use crate::support::TEST_PASSPHRASE;

use std::fs;

use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::import_database::How;
use hoplodex_lib::models::restore::Kind;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::session::grants::PickKind;

fn location(conn: &rusqlite::Connection, name: &str) -> i64 {
    locations::create_storage_location(
        conn,
        &StorageLocationInput { name: name.into(), notes: None },
    )
    .unwrap()
    .id
}

fn keep_in(conn: &rusqlite::Connection, firearm: i64, location: i64) {
    conn.execute("UPDATE firearms SET storage_location_id = ?1 WHERE id = ?2", [location, firearm])
        .unwrap();
}

/// The other database: a Colt kept in "Home safe", and a blanket policy that
/// applies at "Home safe" only.
fn other_with_a_location(world: &World) -> (Other, u64) {
    let other = Other::make(world, "L", &other_passphrase(), |conn| {
        let safe = location(conn, "Home safe");
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        keep_in(conn, colt, safe);
        let mut input = crate::support::policy("Blanket", "2099-01-01", "2099-12-31", Some(1000));
        input.covers_every_storage_location = Some(false);
        input.storage_location_ids = vec![safe];
        hoplodex_lib::commands::insurance::ops::create_policy(conn, &input).unwrap();
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

fn here_location_of_colt(world: &World) -> Option<i64> {
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT storage_location_id FROM firearms WHERE make = 'Colt'",
                    [],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap()
}

// 032 FR-011, 029 FR-016: another database's location has its own uid, so a
// record copied from it arrives with no location, and no location is made.
#[test]
fn a_record_from_another_database_arrives_without_its_location() {
    let world = World::new();
    let (_other, source) = other_with_a_location(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");
    assert_eq!(count(&world, "storage_locations"), 0);

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &answers(blanket, "withoutPolicy"),
        false,
    )
    .unwrap();

    assert_eq!(here_location_of_colt(&world), None);
    assert_eq!(count(&world, "storage_locations"), 0);
}

// 029 FR-016: a location here with the same name but another uid is not the same
// place (a name is not matched).
#[test]
fn a_location_here_with_the_same_name_is_not_matched() {
    let world = World::new();
    world.session.write(world.id(), |conn| Ok(location(conn, "Home safe"))).unwrap();
    let (_other, source) = other_with_a_location(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");

    apply(
        &world,
        source,
        &[choice(Kind::Firearm, colt, How::New)],
        &answers(blanket, "withoutPolicy"),
        false,
    )
    .unwrap();

    assert_eq!(here_location_of_colt(&world), None);
}

// 029 FR-014, 029 FR-016: a copied policy limited to a location that is not here
// arrives as "Locations not recorded" (no choice, no links).
#[test]
fn a_copied_policy_whose_locations_are_not_here_arrives_unrecorded() {
    let world = World::new();
    let (_other, source) = other_with_a_location(&world);
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");

    // A record on the policy is what asks the question; the Colt is not on it,
    // so the policy is chosen on its own.
    apply(&world, source, &[choice(Kind::Policy, blanket, How::New)], &Default::default(), false)
        .unwrap();
    let _ = colt;

    let (every, links): (Option<i64>, i64) = world
        .session
        .read(world.id(), |conn| {
            Ok((
                conn.query_row(
                    "SELECT covers_every_storage_location FROM insurance_policies WHERE name = 'Blanket'",
                    [],
                    |r| r.get(0),
                )
                .unwrap(),
                conn.query_row("SELECT count(*) FROM insurance_policy_storage_locations", [], |r| r.get(0))
                    .unwrap(),
            ))
        })
        .unwrap();
    assert_eq!((every, links), (None, 0));
}

// 029 FR-016, 032 Q7: a copy of this database has the same location uids, so a
// record added as new from it keeps its place.
#[test]
fn a_copy_of_this_database_keeps_the_location() {
    let world = World::new();
    let safe = world.session.write(world.id(), |conn| Ok(location(conn, "Home safe"))).unwrap();
    let colt = world.add_firearm("Colt", "Python", "A1");
    world
        .session
        .write(world.id(), |conn| {
            keep_in(conn, colt, safe);
            Ok(())
        })
        .unwrap();
    let copy = world.dir.path().join("Copy of mine.hoplodex");
    fs::copy(world.path(), &copy).unwrap();
    // The serial here moves on, so the copy is not a duplicate of it.
    world
        .session
        .write(world.id(), |conn| {
            Ok(conn
                .execute("UPDATE firearms SET serial_number = 'Z9' WHERE id = ?1", [colt])
                .unwrap())
        })
        .unwrap();
    world.session.hold_pick(world.id(), PickKind::ImportDatabase, copy.clone()).unwrap();
    let info =
        open_import(&world, &copy, &Scripted::answering([Some((TEST_PASSPHRASE, None))])).unwrap();
    let backup_colt = backup_id(&world, info.source_id, Kind::Firearm, "Colt");

    apply(
        &world,
        info.source_id,
        &[choice(Kind::Firearm, backup_colt, How::AddAsNew)],
        &Default::default(),
        false,
    )
    .unwrap();

    let in_safe: i64 = world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT count(*) FROM firearms WHERE storage_location_id = ?1",
                    [safe],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(in_safe, 2, "the original and the copy are both in Home safe");
}
