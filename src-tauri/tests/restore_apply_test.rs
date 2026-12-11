//! Restoring chosen differences, with photos and documents (031 US1-2 to
//! US1-5, FR-012, FR-014, FR-015, FR-019, FR-020, SC-001, SC-002, SC-005).
//! Real backups of real databases; photos and documents are real files.

use crate::support;

use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::models::restore::{Answers, Kind};
use rusqlite::Connection;

use crate::restore_compare_test::{current, keys};
use crate::restore_sources_test::{World, fingerprint};

fn rows(world: &World, sql: &str) -> Vec<(String, Vec<u8>)> {
    world
        .session
        .read(world.id(), |conn: &Connection| {
            Ok(conn
                .prepare(sql)
                .unwrap()
                .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap())
        })
        .unwrap()
}

const PHOTOS: &str = "SELECT uid, original_bytes FROM photos ORDER BY id";
const DOCUMENTS: &str = "SELECT uid, file_bytes FROM document_attachments ORDER BY id";

fn add_photo(world: &World, firearm: i64, name: &str) {
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            photos::add_photo(conn, RecordRef::Firearm(firearm), &support::sample_png_bytes(), name)
        })
        .unwrap();
}

fn add_document(world: &World, firearm: i64, name: &str, text: &str) {
    world
        .session
        .write(world.id(), |conn| {
            documents::add_document(conn, DocumentOwner::Firearm(firearm), text.as_bytes(), name)
        })
        .unwrap();
}

fn delete_all(world: &World, sql: &str) {
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(sql, []).map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
}

// 031 US1-2: exactly the chosen differences take the backup's values.
#[test]
fn exactly_the_chosen_differences_are_restored() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world.edit(id, |f| {
        f.notes = Some("original".into());
        f.finish = Some("Blued".into());
    });
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.notes = Some("overwritten".into());
        f.finish = Some("Nickel".into());
        f.nickname = Some("Snake".into());
    });
    let before = fingerprint(&backup);
    let source = world.open_typed(&backup).source_id;

    let result = world
        .apply(source, &current(Kind::Firearm, id), &["field:notes"], &Answers::default(), true)
        .unwrap();

    let firearm = world.firearm(id);
    assert_eq!(result.record_id, id);
    assert_eq!(firearm.notes.as_deref(), Some("original"));
    assert_eq!(firearm.finish.as_deref(), Some("Nickel"), "what wasn't chosen stays");
    assert_eq!(firearm.nickname.as_deref(), Some("Snake"));
    assert_eq!(fingerprint(&backup), before, "the backup is unchanged (031 SC-002)");
    // A restore is a change: a backup is due, and the record is still found.
    let waiting: bool = world
        .session
        .read(world.id(), |conn| {
            conn.query_row("SELECT changes_waiting FROM app_state", [], |r| r.get(0))
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    assert!(waiting);
}

// 031 FR-010, FR-016: a tied group is restored whole, with the backup's own
// "updated" day.
#[test]
fn a_tied_group_comes_back_whole_with_the_backups_day() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    world.edit(id, |f| {
        f.estimated_value = Some(900);
        f.value_updated_on = Some("2026-03-04".into());
    });
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.estimated_value = Some(1200);
        f.value_updated_on = Some("2026-10-10".into());
    });
    let source = world.open_typed(&backup).source_id;

    world
        .apply(source, &current(Kind::Firearm, id), &["field:value"], &Answers::default(), true)
        .unwrap();

    let firearm = world.firearm(id);
    assert_eq!(firearm.estimated_value, Some(900));
    assert_eq!(firearm.value_updated_on.as_deref(), Some("2026-03-04"));
}

// 031 FR-015: replacing a value needs the confirmation, and without it nothing changes.
#[test]
fn replacing_a_value_needs_confirmation() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world.edit(id, |f| f.notes = Some("later".into()));
    let source = world.open_typed(&backup).source_id;

    let err = world
        .apply(source, &current(Kind::Firearm, id), &["field:notes"], &Answers::default(), false)
        .unwrap_err();

    assert_eq!(err.code, "CONFIRMATION_REQUIRED");
    assert_eq!(world.firearm(id).notes.as_deref(), Some("later"));
}

// 031 FR-014: a key the comparison didn't list, and an empty choice, are refused.
#[test]
fn an_unknown_key_and_an_empty_choice_are_refused() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world.edit(id, |f| f.notes = Some("later".into()));
    let source = world.open_typed(&backup).source_id;

    for keys in [&["field:serial"][..], &["photo:1"], &[]] {
        let err = world
            .apply(source, &current(Kind::Firearm, id), keys, &Answers::default(), true)
            .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{keys:?}");
    }
    assert_eq!(world.firearm(id).notes.as_deref(), Some("later"));
}

// 031 US1-5, SC-005: a choice the save rules refuse changes nothing and names the clash.
#[test]
fn a_choice_the_save_rules_refuse_changes_nothing() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world.edit(id, |f| {
        f.serial_number = Some("B2".into());
        f.notes = Some("later".into());
    });
    // Another active firearm now has the serial number the backup's record had.
    world.add_firearm("Colt", "Python", "A1");
    let source = world.open_typed(&backup).source_id;

    let err = world
        .apply(
            source,
            &current(Kind::Firearm, id),
            &["field:notes", "field:serial"],
            &Answers::default(),
            true,
        )
        .unwrap_err();

    assert!(err.message.contains("Colt Python"), "{}", err.message);
    let firearm = world.firearm(id);
    assert_eq!(firearm.serial_number.as_deref(), Some("B2"));
    assert_eq!(firearm.notes.as_deref(), Some("later"), "nothing of it is kept");
}

// 031 FR-014: turning a disposed record active keeps its disposition in its history.
#[test]
fn restoring_the_status_keeps_the_disposition_in_the_history() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            hoplodex_lib::commands::firearms::ops::dispose_firearm(
                conn,
                id,
                &serde_json::from_value(serde_json::json!({
                    "dispositionType": "sold", "recipient": "A buyer", "date": "2026-10-01",
                    "price": 500
                }))
                .unwrap(),
            )
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    let comparison = world.compare(source, &current(Kind::Firearm, id));
    assert!(keys(&comparison).contains(&"field:status"));

    world
        .apply(source, &current(Kind::Firearm, id), &["field:status"], &Answers::default(), true)
        .unwrap();

    assert_eq!(format!("{:?}", world.firearm(id).status), "Active");
    let history: i64 = world
        .session
        .read(world.id(), |conn| {
            conn.query_row("SELECT count(*) FROM disposition_history", [], |r| r.get(0))
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    assert_eq!(history, 1);
}

// 031 US1-3, US1-4, FR-012, SC-001: a removed photo and document come back
// byte for byte and with their identifiers; what was added since stays.
#[test]
fn removed_photos_and_documents_come_back_and_added_ones_stay() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    add_photo(&world, id, "left.png");
    add_document(&world, id, "receipt.txt", "the receipt");
    let photos_before = rows(&world, PHOTOS);
    let documents_before = rows(&world, DOCUMENTS);
    let backup = world.backup(1);
    delete_all(&world, "DELETE FROM photos");
    delete_all(&world, "DELETE FROM document_attachments");
    add_photo(&world, id, "right.png");
    add_document(&world, id, "newer.txt", "added since");
    let source = world.open_typed(&backup).source_id;
    let comparison = world.compare(source, &current(Kind::Firearm, id));
    let ours: Vec<&str> = keys(&comparison)
        .into_iter()
        .filter(|k| k.starts_with("photo:") || k.starts_with("document:"))
        .collect();
    assert_eq!(ours.len(), 2);
    assert_eq!(comparison.staying.len(), 2, "what was added since is shown as staying");

    world.apply(source, &current(Kind::Firearm, id), &ours, &Answers::default(), true).unwrap();

    let photos_after = rows(&world, PHOTOS);
    let documents_after = rows(&world, DOCUMENTS);
    assert_eq!(photos_after.len(), 2);
    assert_eq!(documents_after.len(), 2);
    assert!(photos_after.contains(&photos_before[0]), "same identifier, same bytes");
    assert!(documents_after.contains(&documents_before[0]));
    // Restoring again from the same backup shows them as present.
    let again = world.compare(source, &current(Kind::Firearm, id));
    assert!(keys(&again).iter().all(|k| !k.starts_with("photo:") && !k.starts_with("document:")));
}

// 031 FR-012, SC-001: a backup whose stored date is not the usual text (damaged,
// or written by something else) is described whole and compared without a
// panic, even where cutting it to its date part would split a character.
#[test]
fn an_odd_stored_date_in_a_backup_is_compared_without_a_panic() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    add_photo(&world, id, "odd.png");
    world
        .session
        .write(world.id(), |conn| {
            conn.execute(
                "UPDATE photos SET created_at = 'a\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}'",
                [],
            )
            .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    let backup = world.backup(1);
    delete_all(&world, "DELETE FROM photos");
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    let photo = comparison
        .differences
        .iter()
        .find(|d| d.key.starts_with("photo:"))
        .expect("the removed photo is listed");
    assert!(photo.backup.contains("a\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"), "{photo:?}");
}

// 031 FR-012: the main photo is a choice when it differs.
#[test]
fn the_main_photo_can_be_put_back() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    add_photo(&world, id, "first.png");
    add_photo(&world, id, "second.png");
    let backup = world.backup(1);
    let first = world.firearm(id).thumbnail_photo_id.unwrap();
    let second = world
        .session
        .read(world.id(), |conn| {
            conn.query_row("SELECT id FROM photos WHERE id <> ?1", [first], |r| r.get::<_, i64>(0))
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    world
        .session
        .write(world.id(), |conn| photos::set_thumbnail_photo(conn, RecordRef::Firearm(id), second))
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    assert_eq!(keys(&world.compare(source, &current(Kind::Firearm, id))), ["main-photo"]);

    world
        .apply(source, &current(Kind::Firearm, id), &["main-photo"], &Answers::default(), true)
        .unwrap();

    assert_eq!(world.firearm(id).thumbnail_photo_id, Some(first));
}

// 031 FR-012: past the record's photo limit the restore is refused and changes nothing.
#[test]
fn a_restore_past_the_photo_limit_changes_nothing() {
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    add_photo(&world, id, "wanted.png");
    let backup = world.backup(1);
    delete_all(&world, "DELETE FROM photos");
    for n in 0..50 {
        add_photo(&world, id, &format!("filler{n}.png"));
    }
    let source = world.open_typed(&backup).source_id;
    let comparison = world.compare(source, &current(Kind::Firearm, id));
    let wanted: Vec<&str> =
        keys(&comparison).into_iter().filter(|k| k.starts_with("photo:")).collect();

    let err = world
        .apply(source, &current(Kind::Firearm, id), &wanted, &Answers::default(), true)
        .unwrap_err();

    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
    assert_eq!(rows(&world, PHOTOS).len(), 50);
}
