//! Bringing back what was deleted (031 US2-1 to US2-4, FR-009, FR-013,
//! FR-016, FR-017, FR-026). Real backups; the records are deleted with the
//! app's own delete.

use crate::support;

use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::mounts::{MountRecordInput, ops as mounts};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::restore::ops as restore;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::restore::{Answers, Kind};

use crate::restore_compare_test::{gone, keys};
use crate::restore_sources_test::World;

fn delete_firearm(world: &World, id: i64) {
    world.session.write(world.id(), |conn| firearms::delete_firearm(conn, id, true)).unwrap();
}

fn accessory(world: &World, make: &str) -> i64 {
    world
        .session
        .write(world.id(), |conn| {
            accessories::create_accessory(
                conn,
                &serde_json::from_value(serde_json::json!({
                    "accessoryKindId": 1, "make": make, "model": "VX", "status": "active"
                }))
                .unwrap(),
                None,
            )
        })
        .unwrap()
        .id
}

// 031 US2-1, FR-009: the list holds what the backup has and the database
// lacks, and not what only differs.
#[test]
fn the_list_holds_exactly_what_was_deleted() {
    let world = World::new();
    let gone_firearm = world.add_firearm("Colt", "Python", "A1");
    let changed = world.add_firearm("Ruger", "Mk IV", "B2");
    world.add_firearm("Glock", "19", "C3");
    let backup = world.backup(1);
    delete_firearm(&world, gone_firearm);
    world.edit(changed, |f| f.notes = Some("edited".into()));
    let source = world.open_typed(&backup).source_id;

    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();

    assert_eq!(list.firearms.len(), 1);
    assert_eq!(list.firearms[0].label, "Colt Python");
    assert!(list.accessories.is_empty() && list.policies.is_empty());
}

// 031 US2-2, FR-016: the same record, with its fields, creation date, past
// dispositions, main photo, and the photos and documents chosen.
#[test]
fn a_deleted_firearm_comes_back_as_the_same_record() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world.edit(id, |f| f.notes = Some("kept notes".into()));
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            photos::add_photo(conn, RecordRef::Firearm(id), &support::sample_png_bytes(), "a.png")?;
            photos::add_photo(conn, RecordRef::Firearm(id), &support::sample_png_bytes(), "b.png")
        })
        .unwrap();
    // A past disposition that was reversed.
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "INSERT INTO disposition_history (firearm_id, disposition_type, disposition_recipient,
                    disposition_date, disposition_price, reversed_at)
                 VALUES (?1, 'sold', 'Earlier buyer', '2025-01-01', 100, '2025-02-02')",
                [id],
            )
            .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    let uid = world.uid(Kind::Firearm, id);
    let created = world.firearm(id).created_at;
    let backup = world.backup(1);
    delete_firearm(&world, id);
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    assert_eq!((list.firearms[0].photo_count, list.firearms[0].document_count), (2, 0));
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);
    let comparison = world.compare(source, &target);
    assert!(comparison.differences.iter().filter(|d| d.chosen_at_first).count() == 2);
    assert!(comparison.fields.iter().any(|l| l.value == "kept notes"));
    let chosen: Vec<&str> = keys(&comparison);

    let result = world.apply(source, &target, &chosen, &Answers::default(), false).unwrap();

    let back = world.firearm(result.record_id);
    assert_eq!(world.uid(Kind::Firearm, back.id), uid, "the same record");
    assert_eq!(back.notes.as_deref(), Some("kept notes"));
    assert_eq!(back.created_at, created, "with the date it was first made");
    assert!(back.thumbnail_photo_id.is_some());
    let (photos, history): (i64, i64) = world
        .session
        .read(world.id(), |conn| {
            Ok((
                conn.query_row("SELECT count(*) FROM photos", [], |r| r.get(0)).unwrap(),
                conn.query_row("SELECT count(*) FROM disposition_history", [], |r| r.get(0))
                    .unwrap(),
            ))
        })
        .unwrap();
    assert_eq!((photos, history), (2, 1));
    // It is no longer listed as deleted.
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    assert!(list.firearms.is_empty());
}

// 031 US2-3, FR-017: a nickname another active firearm took is asked for again.
#[test]
fn a_taken_nickname_is_asked_for_again() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world.edit(id, |f| f.nickname = Some("Snake".into()));
    let backup = world.backup(1);
    delete_firearm(&world, id);
    let other = world.add_firearm("Ruger", "Mk IV", "B2");
    world.edit(other, |f| f.nickname = Some("Snake".into()));
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);
    let comparison = world.compare(source, &target);
    assert!(comparison.nickname_taken);

    let refused = world.apply(source, &target, &[], &Answers::default(), false).unwrap_err();
    assert_eq!(refused.code, "VALIDATION_ERROR");
    let answer = Answers { nickname: Some("Rattler".into()), ..Answers::default() };
    let result = world.apply(source, &target, &[], &answer, false).unwrap();

    assert_eq!(world.firearm(result.record_id).nickname.as_deref(), Some("Rattler"));
}

// 031 US2-4, FR-017: an active firearm with the same make, model and serial
// number refuses the restore, naming it.
#[test]
fn a_firearm_typed_in_again_refuses_the_restore() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    delete_firearm(&world, id);
    world.add_firearm("Colt", "Python", "A1");
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);

    let comparison = world.compare(source, &target);
    let err = world.apply(source, &target, &[], &Answers::default(), false).unwrap_err();

    assert!(comparison.refusal.as_deref().unwrap().contains("Colt Python"));
    assert_eq!(err.code, "VALIDATION_ERROR");
    let count: i64 = world
        .session
        .read(world.id(), |c| {
            Ok(c.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0)).unwrap())
        })
        .unwrap();
    assert_eq!(count, 1);
}

// 031 FR-013: remounting is an explicit choice, never automatic; a deleted
// host offers the items that were mounted on it and still exist.
#[test]
fn remounting_is_always_a_choice() {
    let world = World::new();
    let host = world.add_firearm("Colt", "Python", "A1");
    let scope = accessory(&world, "Leupold");
    world
        .session
        .write(world.id(), |conn| {
            mounts::mount_record(
                conn,
                &MountRecordInput {
                    item: RecordRef::Accessory(scope),
                    host: Some(RecordRef::Firearm(host)),
                },
            )
        })
        .unwrap();
    let backup = world.backup(1);
    // The accessory is deleted: restoring it offers its host, unchosen.
    world
        .session
        .write(world.id(), |conn| accessories::delete_accessory(conn, scope, true))
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Accessory, list.accessories[0].backup_id);
    let comparison = world.compare(source, &target);
    let mount = comparison.differences.iter().find(|d| d.key == "mount").unwrap();
    assert!(!mount.chosen_at_first);
    let result = world.apply(source, &target, &[], &Answers::default(), false).unwrap();
    let hosted: Option<i64> = world
        .session
        .read(world.id(), |c| {
            Ok(c.query_row("SELECT host_firearm_id FROM mounts", [], |r| r.get(0)).ok())
        })
        .unwrap();
    assert_eq!(hosted, None, "nothing is mounted unless chosen");
    // Deleted again, and restored with the mount chosen: now it is mounted.
    world
        .session
        .write(world.id(), |conn| accessories::delete_accessory(conn, result.record_id, true))
        .unwrap();
    let target = gone(Kind::Accessory, list.accessories[0].backup_id);
    world.apply(source, &target, &["mount"], &Answers::default(), false).unwrap();
    let hosted: Option<i64> = world
        .session
        .read(world.id(), |c| {
            Ok(c.query_row("SELECT host_firearm_id FROM mounts", [], |r| r.get(0)).ok())
        })
        .unwrap();
    assert_eq!(hosted, Some(host), "mounted because the user chose it");

    // The host is deleted with the accessory on it: restoring the host offers
    // the accessory, chosen only because it is mounted nowhere now.
    let again = world.backup(0);
    world.session.write(world.id(), |conn| firearms::delete_firearm(conn, host, true)).unwrap();
    let source = world.open_typed(&again).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);
    let comparison = world.compare(source, &target);
    let item = comparison.differences.iter().find(|d| d.section == "mountedItem").unwrap();
    assert!(item.chosen_at_first);
}

// 031 FR-013: an item disposed since the backup can't be mounted, so a deleted
// host doesn't offer it.
#[test]
fn a_disposed_item_is_not_offered_for_remounting() {
    let world = World::new();
    let host = world.add_firearm("Colt", "Python", "A1");
    let scope = accessory(&world, "Leupold");
    world
        .session
        .write(world.id(), |conn| {
            mounts::mount_record(
                conn,
                &MountRecordInput {
                    item: RecordRef::Accessory(scope),
                    host: Some(RecordRef::Firearm(host)),
                },
            )
        })
        .unwrap();
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            accessories::dispose_accessory(
                conn,
                scope,
                &serde_json::from_value(serde_json::json!({
                    "dispositionType": "sold", "recipient": "A buyer", "date": "2026-10-01",
                    "price": 500
                }))
                .unwrap(),
            )
        })
        .unwrap();
    delete_firearm(&world, host);
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Firearm, list.firearms[0].backup_id);

    let comparison = world.compare(source, &target);

    assert!(comparison.differences.iter().all(|d| d.section != "mountedItem"));
    world.apply(source, &target, &[], &Answers::default(), false).unwrap();
}

// 031 FR-013: a host disposed since the backup can't be mounted on, so a
// deleted accessory doesn't offer its old mount and still comes back.
#[test]
fn a_disposed_host_is_not_offered_for_mounting() {
    let world = World::new();
    let host = world.add_firearm("Colt", "Python", "A1");
    let scope = accessory(&world, "Leupold");
    world
        .session
        .write(world.id(), |conn| {
            mounts::mount_record(
                conn,
                &MountRecordInput {
                    item: RecordRef::Accessory(scope),
                    host: Some(RecordRef::Firearm(host)),
                },
            )
        })
        .unwrap();
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| accessories::delete_accessory(conn, scope, true))
        .unwrap();
    world
        .session
        .write(world.id(), |conn| {
            firearms::dispose_firearm(
                conn,
                host,
                &serde_json::from_value(serde_json::json!({
                    "dispositionType": "sold", "recipient": "A buyer", "date": "2026-10-01",
                    "price": 500
                }))
                .unwrap(),
            )
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    let list = restore::list_restore_deleted(&world.session, world.id(), source).unwrap();
    let target = gone(Kind::Accessory, list.accessories[0].backup_id);

    let comparison = world.compare(source, &target);

    assert!(comparison.differences.iter().all(|d| d.section != "mount"));
    world.apply(source, &target, &[], &Answers::default(), false).unwrap();
}
