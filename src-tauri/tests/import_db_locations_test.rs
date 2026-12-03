//! How an import meets storage locations (032 FR-011 with 029 FR-016; the owner's
//! "2 B+D"): a location is matched by its permanent `uid`, never by the other
//! database's integer id, then by its name (trimmed, ignoring case); one with no
//! match is not made, the record or policy arrives without it, and a note says
//! which place and why. Real databases.

use crate::import_db_apply_test::{answers, apply, backup_id, check, choice, count};
use crate::import_db_sources_test::{Other, open_import, open_typed, other_passphrase, seed};
use crate::passphrase_dialog_test::Scripted;
use crate::restore_sources_test::World;
use crate::support::TEST_PASSPHRASE;

use std::fs;

use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::import_database::How;
use hoplodex_lib::models::record::RecordRef;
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

/// The other database: a Colt kept in `place`, and a blanket policy that applies
/// at `place` and "Cabin".
fn other_with_places(world: &World, place: &str) -> (Other, u64) {
    let other = Other::make(world, "L", &other_passphrase(), |conn| {
        let safe = location(conn, place);
        let cabin = location(conn, "Cabin");
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        keep_in(conn, colt, safe);
        let mut input = crate::support::policy("Blanket", "2099-01-01", "2099-12-31", Some(1000));
        input.covers_every_storage_location = Some(false);
        input.storage_location_ids = vec![safe, cabin];
        hoplodex_lib::commands::insurance::ops::create_policy(conn, &input).unwrap();
    });
    let source = open_typed(world, &other).source_id;
    (other, source)
}

fn colt_place(world: &World) -> Option<String> {
    world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT l.name FROM firearms f
                     LEFT JOIN storage_locations l ON l.id = f.storage_location_id
                     WHERE f.make = 'Colt'",
                    [],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap()
}

/// The blanket policy's "applies at" as (choice, place names).
fn blanket_places(world: &World) -> (Option<i64>, Vec<String>) {
    world
        .session
        .read(world.id(), |conn| {
            let every = conn
                .query_row(
                    "SELECT covers_every_storage_location FROM insurance_policies WHERE name = 'Blanket'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            let mut stmt = conn
                .prepare(
                    "SELECT l.name FROM insurance_policy_storage_locations pl
                     JOIN storage_locations l ON l.id = pl.storage_location_id ORDER BY l.name",
                )
                .unwrap();
            let names = stmt.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
            Ok((every, names))
        })
        .unwrap()
}

const NOT_HERE: &str = "Colt Python: Home safe is not here, so it has no location.";

// 032 FR-011, 029 FR-016: no location here has the other database's uid or
// name, so a copied record arrives with no location, none is made, and the check
// and the result say which place it was.
#[test]
fn a_record_whose_place_is_not_here_arrives_without_it_and_says_so() {
    let world = World::new();
    let (_other, source) = other_with_places(&world, "Home safe");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let choices = [choice(Kind::Firearm, colt, How::New)];
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");

    let checked = check(&world, source, &choices);
    let result =
        apply(&world, source, &choices, &answers(blanket, "withoutPolicy"), false).unwrap();

    assert!(checked.notes.iter().any(|note| note == NOT_HERE), "{:?}", checked.notes);
    assert!(result.notes.iter().any(|note| note == NOT_HERE), "{:?}", result.notes);
    assert_eq!(colt_place(&world), None);
    assert_eq!(count(&world, "storage_locations"), 0);
}

// 029 FR-001: a place here with the same name, ignoring case, is the same place
// (a different uid does not matter), and nothing is noted.
#[test]
fn a_place_here_with_the_same_name_is_matched() {
    let world = World::new();
    world.session.write(world.id(), |conn| Ok(location(conn, "HOME SAFE"))).unwrap();
    let (_other, source) = other_with_places(&world, "Home safe");
    let colt = backup_id(&world, source, Kind::Firearm, "Colt");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");
    let choices = [choice(Kind::Firearm, colt, How::New)];

    let result =
        apply(&world, source, &choices, &answers(blanket, "withoutPolicy"), false).unwrap();

    assert_eq!(colt_place(&world).as_deref(), Some("HOME SAFE"));
    assert_eq!(count(&world, "storage_locations"), 1);
    assert!(result.notes.iter().all(|note| !note.contains("no location")), "{:?}", result.notes);
}

// 029 FR-016: the uid is tried first, so a copy of this database keeps the place
// even when this place was renamed and another place here has the copy's name.
#[test]
fn a_copy_of_this_database_keeps_the_place_by_its_uid() {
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
    // The serial here moves on, so the copy is not a duplicate of it, and the
    // place is renamed while another place takes its old name: only the uid
    // still leads the copy to the original place.
    let decoy = world
        .session
        .write(world.id(), |conn| {
            conn.execute("UPDATE firearms SET serial_number = 'Z9' WHERE id = ?1", [colt]).unwrap();
            conn.execute("UPDATE storage_locations SET name = 'Safe room' WHERE id = ?1", [safe])
                .unwrap();
            Ok(location(conn, "Home safe"))
        })
        .unwrap();
    world.session.hold_pick(world.id(), PickKind::ImportDatabase, copy.clone()).unwrap();
    let info =
        open_import(&world, &copy, &Scripted::answering([Some((TEST_PASSPHRASE, None))])).unwrap();
    let backup_colt = backup_id(&world, info.source_id, Kind::Firearm, "Colt");

    let result = apply(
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
    assert_eq!(in_safe, 2, "the original and the copy are both in the place the uid names");
    let in_decoy: i64 = world
        .session
        .read(world.id(), |conn| {
            Ok(conn
                .query_row(
                    "SELECT count(*) FROM firearms WHERE storage_location_id = ?1",
                    [decoy],
                    |r| r.get(0),
                )
                .unwrap())
        })
        .unwrap();
    assert_eq!(in_decoy, 0, "the place with the copy's old name is not used");
    assert!(result.notes.iter().all(|note| !note.contains("no location")), "{:?}", result.notes);
}

// 032 FR-011, 029 FR-014: a policy that applied at two places, one of them here
// by name, keeps that one, leaves the other out and says so.
#[test]
fn a_policy_keeps_the_places_that_are_here_and_names_the_others() {
    let world = World::new();
    world.session.write(world.id(), |conn| Ok(location(conn, "cabin"))).unwrap();
    let (_other, source) = other_with_places(&world, "Home safe");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");
    let choices = [choice(Kind::Policy, blanket, How::New)];

    let checked = check(&world, source, &choices);
    apply(&world, source, &choices, &Default::default(), false).unwrap();

    assert!(
        checked.notes.iter().any(|note| note
            == "Blanket: it also applies at Home safe, which is not here, so it is left out."),
        "{:?}",
        checked.notes
    );
    assert_eq!(blanket_places(&world), (Some(0), vec!["cabin".to_owned()]));
}

// 029 FR-014: a policy none of whose places is here arrives as "Locations not
// recorded" (no choice, no links), and the note says so.
#[test]
fn a_policy_with_none_of_its_places_here_arrives_unrecorded() {
    let world = World::new();
    let (_other, source) = other_with_places(&world, "Home safe");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");
    let choices = [choice(Kind::Policy, blanket, How::New)];

    let checked = check(&world, source, &choices);
    apply(&world, source, &choices, &Default::default(), false).unwrap();

    assert!(
        checked.notes.iter().any(|note| note
            == "Blanket: it applies at Cabin, Home safe, which are not here, so its locations are not recorded."),
        "{:?}",
        checked.notes
    );
    assert_eq!(blanket_places(&world), (None, Vec::new()));
}

// 032 FR-011: a Replace keeps the record's own place, whatever the other
// database says.
#[test]
fn a_replace_keeps_the_records_own_place() {
    let world = World::new();
    let mine = world.session.write(world.id(), |conn| Ok(location(conn, "Mine"))).unwrap();
    let colt = world.add_firearm("Colt", "Python", "A100");
    world
        .session
        .write(world.id(), |conn| {
            keep_in(conn, colt, mine);
            conn.execute("UPDATE firearms SET notes = 'old notes' WHERE id = ?1", [colt]).unwrap();
            Ok(())
        })
        .unwrap();
    let (_other, source) = other_with_places(&world, "Home safe");
    let backup_colt = backup_id(&world, source, Kind::Firearm, "Colt");

    let result = apply(
        &world,
        source,
        &[choice(Kind::Firearm, backup_colt, How::Replace)],
        &Default::default(),
        true,
    )
    .unwrap();

    assert_eq!(colt_place(&world).as_deref(), Some("Mine"));
    assert!(result.notes.iter().all(|note| !note.contains("no location")), "{:?}", result.notes);
}

// 032 FR-011: a Replace compares places the way a copy matches them, by uid then
// by name, so the same policy at the same-named places in an unrelated database
// is no change: nothing is offered to replace and no confirmation is asked.
#[test]
fn a_policy_at_the_same_named_places_is_not_a_change() {
    let world = World::new();
    world
        .session
        .write(world.id(), |conn| {
            let safe = location(conn, "Home safe");
            let cabin = location(conn, "Cabin");
            let mut input =
                crate::support::policy("Blanket", "2099-01-01", "2099-12-31", Some(1000));
            input.covers_every_storage_location = Some(false);
            input.storage_location_ids = vec![safe, cabin];
            hoplodex_lib::commands::insurance::ops::create_policy(conn, &input).unwrap();
            Ok(())
        })
        .unwrap();
    let (_other, source) = other_with_places(&world, "Home safe");
    let blanket = backup_id(&world, source, Kind::Policy, "Blanket");
    let choices = [choice(Kind::Policy, blanket, How::Replace)];

    let checked = check(&world, source, &choices);
    let result = apply(&world, source, &choices, &Default::default(), false);

    assert!(checked.replaces.is_empty(), "{:?}", checked.replaces);
    assert!(result.is_ok(), "{:?}", result.err());
    assert_eq!(blanket_places(&world), (Some(0), vec!["Cabin".to_owned(), "Home safe".to_owned()]));
}

// 032 FR-011, FR-012: an item that follows its host is not told it lost its place
// because another item whose label it begins is left unmounted.
#[test]
fn an_item_on_a_chosen_host_is_not_noted_for_anothers_unmounted_label() {
    let world = World::new();
    let other = Other::make(&world, "L", &other_passphrase(), |conn| {
        let safe = location(conn, "Home safe");
        let colt = seed::firearm(conn, "Colt", "Python", "A100");
        let beretta = seed::firearm(conn, "Beretta", "92", "B200");
        let stranded = seed::accessory(conn, "Leupold", "VX-3i");
        let carried = seed::accessory(conn, "Leupold", "VX-3");
        seed::mount(conn, RecordRef::Accessory(carried), RecordRef::Firearm(colt));
        seed::mount(conn, RecordRef::Accessory(stranded), RecordRef::Firearm(beretta));
        for item in [carried, stranded] {
            conn.execute(
                "UPDATE accessories SET storage_location_id = ?1 WHERE id = ?2",
                [safe, item],
            )
            .unwrap();
        }
    });
    let source = open_typed(&world, &other).source_id;
    let accessory_id = |model: &str| -> i64 {
        world.with_source(source, |conn| {
            conn.query_row("SELECT id FROM accessories WHERE model = ?1", [model], |r| r.get(0))
                .unwrap()
        })
    };
    let choices = [
        choice(Kind::Firearm, backup_id(&world, source, Kind::Firearm, "Colt"), How::New),
        choice(Kind::Accessory, accessory_id("VX-3i"), How::New),
        choice(Kind::Accessory, accessory_id("VX-3"), How::New),
    ];

    let checked = check(&world, source, &choices);
    let result = apply(&world, source, &choices, &Default::default(), false).unwrap();

    for notes in [&checked.notes, &result.notes] {
        let lines = |label: &str| {
            notes.iter().filter(|note| note.starts_with(&format!("{label}: Home safe"))).count()
        };
        assert_eq!(lines("Leupold VX-3i"), 1, "{notes:?}");
        assert_eq!(lines("Leupold VX-3"), 0, "{notes:?}");
    }
}
