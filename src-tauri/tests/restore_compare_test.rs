//! Comparing a record with its backup (031 US1-1, US3-7, FR-008, FR-010 to
//! FR-012): only what differs is listed, matching is by the hidden identifier,
//! tied columns are one choice, and nothing the page gets carries an
//! identifier. Real backups of real databases. This file also holds the
//! helpers the other `restore_*_test` files share.

use crate::support;

use std::collections::BTreeSet;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::models::firearm::{Condition, Firearm, FirearmInput};
use hoplodex_lib::models::restore::{
    Answers, Kind, RestoreComparison, RestoreResult, RestoreTarget,
};
use hoplodex_lib::services::restore::compare::{
    ACCESSORY_GROUPS, ACCESSORY_OTHER, FIREARM_GROUPS, FIREARM_OTHER, POLICY_GROUPS, POLICY_OTHER,
    uid_of,
};

use crate::restore_sources_test::World;

pub(crate) fn current(kind: Kind, id: i64) -> RestoreTarget {
    RestoreTarget { kind, record_id: Some(id), backup_id: None }
}

pub(crate) fn gone(kind: Kind, backup_id: i64) -> RestoreTarget {
    RestoreTarget { kind, record_id: None, backup_id: Some(backup_id) }
}

impl World {
    pub(crate) fn compare(&self, source: u64, target: &RestoreTarget) -> RestoreComparison {
        restore::compare_restore(&self.session, self.id(), source, target).unwrap()
    }

    pub(crate) fn apply(
        &self,
        source: u64,
        target: &RestoreTarget,
        keys: &[&str],
        answers: &Answers,
        confirmed: bool,
    ) -> Result<RestoreResult, CommandError> {
        let keys: Vec<String> = keys.iter().map(|k| (*k).to_owned()).collect();
        restore::apply_restore(&self.session, self.id(), source, target, &keys, answers, confirmed)
    }

    pub(crate) fn firearm(&self, id: i64) -> Firearm {
        self.session.read(self.id(), |conn| firearms::get_firearm(conn, id)).unwrap()
    }

    /// Edits a firearm as its form would.
    pub(crate) fn edit(&self, id: i64, change: impl FnOnce(&mut FirearmInput)) {
        self.session
            .write(self.id(), |conn| {
                let mut input = FirearmInput::from(&firearms::get_firearm(conn, id)?);
                change(&mut input);
                firearms::update_firearm(conn, id, &input, true)
            })
            .unwrap();
    }

    pub(crate) fn uid(&self, kind: Kind, id: i64) -> String {
        self.session.read(self.id(), |conn| Ok(uid_of(conn, kind, id)?.unwrap())).unwrap()
    }
}

pub(crate) fn keys(comparison: &RestoreComparison) -> Vec<&str> {
    comparison.differences.iter().map(|d| d.key.as_str()).collect()
}

// 031 US1-1, FR-010, FR-011: only what differs, each with now and backup.
#[test]
fn only_what_differs_is_listed_with_both_values() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world.edit(id, |f| f.notes = Some("original notes".into()));
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.notes = Some("overwritten".into());
        f.nickname = Some("Snake".into());
    });
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    assert_eq!(keys(&comparison), ["field:nickname", "field:notes"]);
    let notes = &comparison.differences[1];
    assert_eq!((notes.now.as_str(), notes.backup.as_str()), ("overwritten", "original notes"));
    assert!(comparison.held_in_backup);
    assert!(comparison.differences.iter().all(|d| !d.chosen_at_first));
}

// 031 FR-008: matching is by the hidden identifier, whatever was renamed.
#[test]
fn matching_is_by_identifier_not_by_name_or_serial() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.make = "Smith".into();
        f.model = "Model 10".into();
        f.serial_number = Some("ZZ9".into());
    });
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    assert_eq!(keys(&comparison), ["field:make", "field:model", "field:serial"]);
}

// 031 US3-7: a record the backup doesn't hold says so.
#[test]
fn a_record_the_backup_lacks_says_so() {
    let world = World::new();
    let backup = world.backup(1);
    let id = world.add_firearm("Colt", "Python", "A1");
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    assert!(!comparison.held_in_backup);
    assert!(comparison.differences.is_empty());
}

// 031 FR-010: columns a save rule ties together are one choice.
#[test]
fn tied_columns_are_one_choice() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.serial_number = None;
        f.no_serial_attested = true;
    });
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    assert_eq!(keys(&comparison), ["field:serial"]);
    assert_eq!(comparison.differences[0].now, "No serial number");
    assert_eq!(comparison.differences[0].backup, "Serial number: A1");
}

// 031 FR-010: a value is shown as stored (an underscore in a serial number or
// in notes is not a space), and a group reads in the record page's words, with
// the page's labels for enum values and no column name. Oracle: what the
// record page shows (`FirearmRecordPage.tsx`, `types.ts`'s `*_OPTIONS`).
#[test]
fn values_and_labels_read_as_the_record_page_does() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "AB_123");
    world.edit(id, |f| {
        f.notes = Some("see file_2024.pdf".into());
        f.condition = Some(Condition::LikeNew);
        f.capacity = Some(6);
        f.barrel_length_hundredths = Some(425);
        f.registration_class_id = Some(1);
        f.registration_form = Some("Form 4".into());
        f.registered_to = Some("The Trust".into());
    });
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.serial_number = Some("AB-123".into());
        f.notes = Some("see file 2024.pdf".into());
        f.condition = Some(Condition::Excellent);
        f.capacity = Some(7);
        f.registration_form = Some("Form 1".into());
    });
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    let shown = |key: &str| {
        let d = comparison.differences.iter().find(|d| d.key == key).unwrap_or_else(|| {
            panic!("no {key} in {:?}", keys(&comparison));
        });
        (d.now.clone(), d.backup.clone())
    };
    assert_eq!(
        shown("field:serial"),
        ("Serial number: AB-123".into(), "Serial number: AB_123".into())
    );
    assert_eq!(shown("field:notes"), ("see file 2024.pdf".into(), "see file_2024.pdf".into()));
    assert_eq!(shown("field:condition"), ("Excellent".into(), "Like new".into()));
    let (_, type_backup) = shown("field:type");
    assert!(type_backup.contains("Barrel length: 4.25 in"), "{type_backup}");
    assert!(type_backup.contains("Capacity: 6"), "{type_backup}");
    assert!(type_backup.starts_with("Type: "), "{type_backup}");
    let (registration_now, registration_backup) = shown("field:registration");
    assert!(registration_backup.starts_with("Registered as: "), "{registration_backup}");
    assert!(registration_backup.contains("Form: Form 4"), "{registration_backup}");
    assert!(registration_now.contains("Form: Form 1"), "{registration_now}");
    for text in [&type_backup, &registration_backup] {
        let lower = text.to_lowercase();
        assert!(!lower.contains(" id") && !lower.contains("hundredths"), "{text}");
    }
}

// 031 FR-010: every column of a record is in exactly one group (or is one the
// database keeps or a choice of its own), so a column added later fails here
// until it is placed.
#[test]
fn every_column_is_in_exactly_one_group() {
    let world = World::new();
    let firearm = world.add_firearm("Colt", "Python", "A1");
    let accessory = world
        .session
        .write(world.id(), |conn| {
            accessories::create_accessory(
                conn,
                &serde_json::from_value(serde_json::json!({
                    "accessoryKindId": 1, "make": "Leupold", "model": "VX", "status": "active",
                    "acquisitionSource": null
                }))
                .unwrap(),
                None,
            )
        })
        .unwrap()
        .id;
    let policy = world
        .session
        .write(world.id(), |conn| {
            insurance::create_policy(
                conn,
                &support::policy("Home", "2000-01-01", "2099-01-01", None),
            )
        })
        .unwrap()
        .id;
    for (kind, id, groups, other) in [
        (Kind::Firearm, firearm, FIREARM_GROUPS, FIREARM_OTHER),
        (Kind::Accessory, accessory, ACCESSORY_GROUPS, ACCESSORY_OTHER),
        (Kind::Policy, policy, POLICY_GROUPS, POLICY_OTHER),
    ] {
        let map = world
            .session
            .read(world.id(), |conn| {
                hoplodex_lib::services::restore::compare::record_map(conn, kind, id)
            })
            .unwrap();
        let mut named: Vec<&str> = groups.iter().flat_map(|g| g.cols.iter().copied()).collect();
        named.extend(other.iter().copied());
        let unique: BTreeSet<&str> = named.iter().copied().collect();
        assert_eq!(unique.len(), named.len(), "{kind:?}: a column is in two groups");
        let record: BTreeSet<&str> = map.keys().map(String::as_str).collect();
        assert_eq!(unique, record, "{kind:?}: the groups and the record's columns differ");
    }
}

// 009 FR-001, 031 FR-008: nothing sent to the page carries an identifier.
#[test]
fn the_page_never_gets_an_identifier() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let uid = world.uid(Kind::Firearm, id);
    let backup = world.backup(1);
    world.edit(id, |f| f.notes = Some("changed".into()));
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));
    let text = serde_json::to_string(&comparison).unwrap();

    assert!(!text.contains(&uid));
    let deleted = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    assert!(!serde_json::to_string(&deleted).unwrap().contains(&uid));
}
