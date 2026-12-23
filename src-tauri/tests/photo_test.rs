//! Integration tests for `add_photo`/`set_thumbnail_photo`/`delete_photo`,
//! including thumbnail-fallback behavior (001 US4-1 to US4-3), run against a
//! real temporary SQLCipher database.

use crate::support;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::models::firearm::{FirearmInput, FirearmStatus};
use hoplodex_lib::models::photo::generate_thumbnail;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{OpenDatabase, Session};
use image::codecs::jpeg::JpegEncoder;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use support::{
    TestDb, exif_orientation, jpeg_of_scans, letter_color, letters_png, png_chunk, png_chunks,
    png_file, sample_png_bytes,
};

fn sample_firearm() -> FirearmInput {
    FirearmInput {
        storage_location_id: None,
        make: "Glock".into(),
        model: "19".into(),
        serial_number: Some("PH-1".into()),
        no_serial_attested: false,
        caliber: "9mm".into(),
        firearm_type_id: 1,
        notes: None,
        accessories: None,
        barrel_length_hundredths: None,
        overall_length_hundredths: None,
        weight_tenths_oz: None,
        capacity: None,
        finish: None,
        condition: None,
        status: FirearmStatus::Active,
        estimated_value: None,
        value_updated_on: None,
        verified_on: None,
        acquisition_type: None,
        acquisition_source: None,
        acquisition_date: None,
        acquisition_price: None,
        disposition_type: None,
        disposition_recipient: None,
        disposition_date: None,
        disposition_price: None,
        insurance_policy_id: None,
        nickname: None,
        scheduled_coverage_amount: None,
        origin: None,
        year_of_manufacture: None,
        country_of_manufacture: None,
        importer_name: None,
        original_make: None,
        original_model: None,
        original_serial_number: None,
        registration_class_id: None,
        registration_form: None,
        registration_approved: None,
        registered_to: None,
        cartridge: None,
        action_type_id: None,
        mounted_on: None,
    }
}

#[test]
fn scenario_1_first_photo_becomes_the_thumbnail() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();

    let photo = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "range-day.png",
    )
    .unwrap();

    assert!(!photo.thumbnail_bytes.is_empty(), "a real thumbnail must be generated");
    let updated = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(updated.thumbnail_photo_id, Some(photo.id));
}

#[test]
fn scenario_2_a_second_photo_can_be_explicitly_selected_as_thumbnail() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let first = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "a.png",
    )
    .unwrap();
    let second = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "b.png",
    )
    .unwrap();

    // Second photo does not automatically become the thumbnail.
    let after_second = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(after_second.thumbnail_photo_id, Some(first.id));

    let chosen =
        photo_ops::set_thumbnail_photo(&db.conn, RecordRef::Firearm(firearm.id), second.id)
            .unwrap();
    // The result is `{ thumbnailPhotoId }` (006 contracts/tauri-commands.md "Photos
    // and documents (amended)"), not the whole record.
    assert_eq!(serde_json::to_value(&chosen).unwrap(), json!({ "thumbnailPhotoId": second.id }));
    let updated = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(updated.thumbnail_photo_id, Some(second.id));
}

// 001 US4-3: with no photo left, `thumbnail_photo_id` is None, which is
// what makes the record show its type's generic drawing (FirearmThumbnail.test.tsx).
#[test]
fn scenario_3_deleting_the_thumbnail_falls_back_to_next_oldest_then_to_generic() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let first = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "a.png",
    )
    .unwrap();
    let second = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "b.png",
    )
    .unwrap();

    photo_ops::delete_photo(&db.conn, first.id, true).unwrap();
    let after_first_delete = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(
        after_first_delete.thumbnail_photo_id,
        Some(second.id),
        "falls back to the next-oldest remaining photo"
    );

    photo_ops::delete_photo(&db.conn, second.id, true).unwrap();
    let after_all_deleted = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(
        after_all_deleted.thumbnail_photo_id, None,
        "falls back to null (generic thumbnail) once no photos remain"
    );
}

#[test]
fn delete_photo_requires_confirmation() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let photo = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "a.png",
    )
    .unwrap();

    assert!(photo_ops::delete_photo(&db.conn, photo.id, false).is_err());
}

#[test]
fn rejects_a_file_that_is_neither_jpeg_nor_png() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();

    let err = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        b"MZ\x90\x00 a program",
        "a.exe",
    )
    .expect_err("only JPEG and PNG photos are kept");
    assert_eq!(err.code, "VALIDATION_ERROR");
}

#[test]
fn adds_a_photo_dropped_as_a_file_path() {
    let mut db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Range Day.PNG");
    std::fs::write(&path, sample_png_bytes()).unwrap();

    let photo = support::add_dropped_photo(
        &mut db,
        RecordRef::Firearm(firearm.id),
        &path,
        &Reach::Unconfined,
    )
    .unwrap();

    assert_eq!(photo.original_filename, "Range Day.PNG");
    assert_eq!(photo.mime_type, "image/png");
    assert_eq!(
        photo_ops::get_photo(&db.conn, photo.id).unwrap().original_bytes,
        sample_png_bytes()
    );
    let updated = firearm_ops::get_firearm(&db.conn, firearm.id).unwrap();
    assert_eq!(updated.thumbnail_photo_id, Some(photo.id), "the first photo is the thumbnail");
}

#[test]
fn a_dropped_path_that_is_not_a_photo_is_rejected() {
    let mut db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("receipt.pdf");
    std::fs::write(&path, b"%PDF-1.4").unwrap();

    let err = support::add_dropped_photo(
        &mut db,
        RecordRef::Firearm(firearm.id),
        &path,
        &Reach::Unconfined,
    )
    .expect_err("a PDF isn't a photo");
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert!(photo_ops::list_photos(&db.conn, RecordRef::Firearm(firearm.id)).unwrap().is_empty());
}

#[test]
fn a_dropped_path_that_no_longer_exists_is_reported() {
    let mut db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let dir = tempfile::tempdir().unwrap();

    let err = support::add_dropped_photo(
        &mut db,
        RecordRef::Firearm(firearm.id),
        &dir.path().join("gone.png"),
        &Reach::Unconfined,
    )
    .expect_err("a missing file can't be added");
    assert_eq!(err.code, "NOT_FOUND");
}

// --- Accessory photos (006 US1-12, FR-007a) -----------------------------------
//
// Photos belong to an owner, `RecordRef::Firearm(id)` or
// `RecordRef::Accessory(id)` (006 research.md §3, §21). Accessory inputs are built
// from the IPC shape (`AccessoryInput`'s camelCase JSON, 006
// contracts/tauri-commands.md), so these tests do not depend on how the struct
// is spelled.

fn parse<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("the JSON must fit the type")
}

/// An active Optic (kind 1) with a make and model.
fn sample_accessory(serial: &str) -> Value {
    json!({
        "accessoryKindId": 1,
        "make": "Leupold",
        "model": "VX-5HD",
        "serialNumber": serial,
        "status": "active",
    })
}

fn create_accessory(db: &TestDb, serial: &str) -> i64 {
    accessory_ops::create_accessory(&db.conn, &parse(sample_accessory(serial)), None).unwrap().id
}

fn accessory_thumbnail(db: &TestDb, id: i64) -> Option<i64> {
    db.conn
        .query_row("SELECT thumbnail_photo_id FROM accessories WHERE id = ?1", [id], |r| r.get(0))
        .unwrap()
}

fn count(db: &TestDb, table: &str) -> i64 {
    db.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn an_accessorys_first_photo_becomes_its_thumbnail() {
    let db = TestDb::new();
    let id = create_accessory(&db, "A-1");
    let owner = RecordRef::Accessory(id);

    let first = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    let second = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "b.png").unwrap();

    assert_eq!(first.owner, owner);
    assert!(!first.thumbnail_bytes.is_empty(), "a real thumbnail must be generated");
    assert_eq!(accessory_thumbnail(&db, id), Some(first.id));
    assert_ne!(second.id, first.id, "a second photo does not replace the thumbnail");
}

#[test]
fn an_accessory_photo_dropped_as_a_file_path_becomes_its_thumbnail() {
    let mut db = TestDb::new();
    let id = create_accessory(&db, "A-1");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Scope.PNG");
    std::fs::write(&path, sample_png_bytes()).unwrap();

    let photo =
        support::add_dropped_photo(&mut db, RecordRef::Accessory(id), &path, &Reach::Unconfined)
            .unwrap();

    assert_eq!(photo.owner, RecordRef::Accessory(id));
    assert_eq!(photo.original_filename, "Scope.PNG");
    assert_eq!(
        photo_ops::get_photo(&db.conn, photo.id).unwrap().original_bytes,
        sample_png_bytes()
    );
    assert_eq!(accessory_thumbnail(&db, id), Some(photo.id));
}

#[test]
fn an_accessorys_thumbnail_can_be_switched_and_the_result_is_the_photo_id() {
    let db = TestDb::new();
    let id = create_accessory(&db, "A-1");
    let owner = RecordRef::Accessory(id);
    let first = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    let second = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "b.png").unwrap();
    assert_eq!(accessory_thumbnail(&db, id), Some(first.id));

    let chosen = photo_ops::set_thumbnail_photo(&db.conn, owner, second.id).unwrap();

    assert_eq!(serde_json::to_value(&chosen).unwrap(), json!({ "thumbnailPhotoId": second.id }));
    assert_eq!(accessory_thumbnail(&db, id), Some(second.id));
}

/// A firearm and an accessory can have the same numeric id, so the owner's
/// kind is what keeps their photos apart.
#[test]
fn photos_are_listed_by_owner_and_only_that_owners() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let accessory = create_accessory(&db, "A-1");
    assert_eq!(firearm.id, accessory, "both tables start at 1, which is the point of this test");
    let other = create_accessory(&db, "A-2");

    let on_firearm = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "firearm.png",
    )
    .unwrap();
    let on_accessory = photo_ops::add_photo(
        &db.conn,
        RecordRef::Accessory(accessory),
        &sample_png_bytes(),
        "accessory.png",
    )
    .unwrap();
    photo_ops::add_photo(&db.conn, RecordRef::Accessory(other), &sample_png_bytes(), "other.png")
        .unwrap();

    let ids = |owner| -> Vec<i64> {
        photo_ops::list_photos(&db.conn, owner).unwrap().iter().map(|p| p.id).collect()
    };
    assert_eq!(ids(RecordRef::Firearm(firearm.id)), vec![on_firearm.id]);
    assert_eq!(ids(RecordRef::Accessory(accessory)), vec![on_accessory.id]);
    assert_eq!(ids(RecordRef::Accessory(other)).len(), 1);
}

#[test]
fn naming_a_photo_with_the_wrong_owner_is_not_found() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let accessory = create_accessory(&db, "A-1");
    let other = create_accessory(&db, "A-2");
    let firearm_photo = photo_ops::add_photo(
        &db.conn,
        RecordRef::Firearm(firearm.id),
        &sample_png_bytes(),
        "f.png",
    )
    .unwrap();
    let accessory_photo = photo_ops::add_photo(
        &db.conn,
        RecordRef::Accessory(accessory),
        &sample_png_bytes(),
        "a.png",
    )
    .unwrap();

    // Another accessory's photo, a firearm's photo under the accessory's
    // id (the same number), and an accessory's photo under the firearm's id.
    for (owner, photo_id) in [
        (RecordRef::Accessory(other), accessory_photo.id),
        (RecordRef::Accessory(accessory), firearm_photo.id),
        (RecordRef::Firearm(firearm.id), accessory_photo.id),
    ] {
        let err = photo_ops::set_thumbnail_photo(&db.conn, owner, photo_id)
            .expect_err("a photo of another owner can't be the thumbnail");
        assert_eq!(err.code, "NOT_FOUND", "{owner:?} / photo {photo_id}");
    }
    assert_eq!(accessory_thumbnail(&db, other), None, "nothing was changed");
    assert_eq!(accessory_thumbnail(&db, accessory), Some(accessory_photo.id));
}

#[test]
fn deleting_an_accessorys_thumbnail_falls_back_to_the_next_oldest_then_to_generic() {
    let db = TestDb::new();
    let id = create_accessory(&db, "A-1");
    let owner = RecordRef::Accessory(id);
    let first = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    let second = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "b.png").unwrap();

    photo_ops::delete_photo(&db.conn, first.id, true).unwrap();
    assert_eq!(accessory_thumbnail(&db, id), Some(second.id));

    photo_ops::delete_photo(&db.conn, second.id, true).unwrap();
    assert_eq!(accessory_thumbnail(&db, id), None);
}

#[test]
fn a_photo_row_needs_exactly_one_owner() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let accessory = create_accessory(&db, "A-1");
    let insert = |firearm_id: Option<i64>, accessory_id: Option<i64>| {
        db.conn.execute(
            "INSERT INTO photos (
                uid, firearm_id, accessory_id, original_bytes, original_filename, mime_type,
                thumbnail_bytes, sort_order, created_at
            ) VALUES (?3, ?1, ?2, x'00', 'p.png', 'image/png', x'00', 0, datetime('now'))",
            rusqlite::params![firearm_id, accessory_id, support::uid()],
        )
    };

    let both = insert(Some(firearm.id), Some(accessory)).expect_err("both owners");
    assert!(both.to_string().contains("CHECK constraint failed"), "{both}");
    let neither = insert(None, None).expect_err("no owner");
    assert!(neither.to_string().contains("CHECK constraint failed"), "{neither}");
    assert_eq!(count(&db, "photos"), 0);

    insert(None, Some(accessory)).expect("one owner is fine");
    insert(Some(firearm.id), None).expect("one owner is fine");
}

#[test]
fn deleting_an_accessory_deletes_its_photos_and_only_its_photos() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let gone = create_accessory(&db, "A-1");
    let kept = create_accessory(&db, "A-2");
    for owner in
        [RecordRef::Accessory(gone), RecordRef::Accessory(gone), RecordRef::Accessory(kept)]
    {
        photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "p.png").unwrap();
    }
    photo_ops::add_photo(&db.conn, RecordRef::Firearm(firearm.id), &sample_png_bytes(), "f.png")
        .unwrap();
    assert_eq!(count(&db, "photos"), 4);

    accessory_ops::delete_accessory(&db.conn, gone, true).unwrap();

    assert_eq!(count(&db, "photos"), 2);
    assert!(photo_ops::list_photos(&db.conn, RecordRef::Accessory(gone)).unwrap().is_empty());
    assert_eq!(photo_ops::list_photos(&db.conn, RecordRef::Accessory(kept)).unwrap().len(), 1);
    assert_eq!(photo_ops::list_photos(&db.conn, RecordRef::Firearm(firearm.id)).unwrap().len(), 1);
}

// --- At most 50 photos a record (001 FR-007, amended 2026-10-11; issue #95) ------

/// Gives `owner` its 50 photos.
fn fill_with_photos(db: &TestDb, owner: RecordRef) {
    for n in 0..50 {
        photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), &format!("{n}.png")).unwrap();
    }
}

#[test]
fn a_firearm_with_50_photos_refuses_another_and_stores_nothing() {
    let mut db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    fill_with_photos(&db, owner);

    let err = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "51.png")
        .expect_err("a 51st photo is refused");
    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
    assert_eq!(err.message, "This firearm has 50 photos, the most it can have.");
    assert_eq!(err.details.as_deref(), Some(&json!({ "limit": 50 })));
    assert_eq!(count(&db, "photos"), 50);

    // A dropped file is refused the same way.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dropped.png");
    std::fs::write(&path, sample_png_bytes()).unwrap();
    let err = support::add_dropped_photo(&mut db, owner, &path, &Reach::Unconfined).unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
    assert_eq!(count(&db, "photos"), 50);
}

#[test]
fn a_full_record_is_refused_before_the_photo_is_decoded() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    fill_with_photos(&db, owner);

    // Bytes that wouldn't decode: the limit is what's reported, so no
    // thumbnail is made for a photo that can't be kept.
    let err = photo_ops::add_photo(&db.conn, owner, b"not an image", "51.png").unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
}

#[test]
fn deleting_a_photo_from_a_full_record_makes_room_for_one_more() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    fill_with_photos(&db, owner);

    let first = photo_ops::list_photos(&db.conn, owner).unwrap()[0].id;
    photo_ops::delete_photo(&db.conn, first, true).unwrap();
    photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "again.png").unwrap();
    let err = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "more.png").unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
}

#[test]
fn the_photo_limit_is_each_records_own() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let accessory = create_accessory(&db, "A-1");
    fill_with_photos(&db, RecordRef::Accessory(accessory));

    let err = photo_ops::add_photo(
        &db.conn,
        RecordRef::Accessory(accessory),
        &sample_png_bytes(),
        "51.png",
    )
    .unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
    assert_eq!(err.message, "This accessory has 50 photos, the most it can have.");

    // Another record, firearm or accessory, still takes photos.
    let other = create_accessory(&db, "A-2");
    for owner in [RecordRef::Firearm(firearm.id), RecordRef::Accessory(other)] {
        photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    }
}

// --- Bounds on what a photo costs to read (code scanning alerts) -----------------

/// code scanning alert untrusted-images/cwe-770/src-tauri/src/commands/photos.rs#get_photo_thumbnail:
/// a stored thumbnail over 1 MiB, or a text one led by a NUL, which no
/// HoploDex makes, is refused by
/// `get_photo_thumbnail` and lists empty, and neither reads it: one longer
/// than any connection reads (`db::MAX_VALUE_BYTES`) would fail as `TooBig`
/// if it were. One of exactly 1 MiB still reads, and an empty one is empty.
#[test]
fn a_stored_thumbnail_over_1_mib_is_refused_unread_and_lists_empty() {
    use hoplodex_lib::db;
    use hoplodex_lib::models::photo::MAX_THUMBNAIL_BYTES;
    use rusqlite::limits::Limit;

    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    let photo = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    let blob = "zeroblob(?1)";
    // SQLite's `length` of this text is 0, as it stops at the first NUL.
    let text = "CAST(zeroblob(?1) AS TEXT)";
    let store = |value: &str, length: i64| {
        db.conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_000_000_000).unwrap();
        db.conn
            .execute(
                &format!("UPDATE photos SET thumbnail_bytes = {value} WHERE id = ?2"),
                rusqlite::params![length, photo.id],
            )
            .unwrap();
        db.conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, db::MAX_VALUE_BYTES).unwrap();
    };
    let max = MAX_THUMBNAIL_BYTES as i64;

    // An empty one is empty, not too large.
    store(blob, 0);
    assert!(photo_ops::get_photo_thumbnail(&db.conn, photo.id).unwrap().is_empty());

    store(blob, max);
    assert_eq!(photo_ops::get_photo_thumbnail(&db.conn, photo.id).unwrap().len() as i64, max);
    assert_eq!(
        photo_ops::list_photos(&db.conn, owner).unwrap()[0].thumbnail_bytes.len() as i64,
        max
    );

    for (value, length) in [
        (blob, max + 1),
        (blob, i64::from(db::MAX_VALUE_BYTES) + 1),
        (text, max + 1),
        (text, i64::from(db::MAX_VALUE_BYTES) + 1),
    ] {
        store(value, length);
        let err = photo_ops::get_photo_thumbnail(&db.conn, photo.id).unwrap_err();
        assert_eq!(err.code, "ATTACHMENT_TOO_LARGE", "{value} {length}");
        assert_eq!(
            err.message,
            "This photo's thumbnail is too large to show. HoploDex shows one of at most 1 MiB."
        );
        assert_eq!(err.details.as_deref(), Some(&json!({ "limit": MAX_THUMBNAIL_BYTES })));
        let listed = photo_ops::list_photos(&db.conn, owner).unwrap();
        assert!(listed[0].thumbnail_bytes.is_empty(), "{value} {length}");
    }
}

/// A JPEG of `width` × `height` as its headers state it, made from a small
/// real one: its frame marker set to `frame` (0xC0 baseline, 0xC2
/// progressive), and with `first_scan_one_component` a first scan that holds
/// only the first of its components, as a multi-scan baseline JPEG's does.
/// Only the headers are true, as in the alert's own example: a few hundred
/// bytes that, before the limits, took 1.5 GiB to decode and were accepted.
fn crafted_jpeg(
    gray: bool,
    frame: u8,
    width: u16,
    height: u16,
    first_scan_one_component: bool,
) -> Vec<u8> {
    use image::codecs::jpeg::JpegEncoder;
    use image::{DynamicImage, ImageEncoder};

    let image = if gray { DynamicImage::new_luma8(16, 16) } else { DynamicImage::new_rgb8(16, 16) };
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .write_image(image.as_bytes(), 16, 16, image.color().into())
        .unwrap();
    let mut at = 2;
    loop {
        assert_eq!(jpeg[at], 0xFF);
        let marker = jpeg[at + 1];
        let length = usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        if marker == 0xC0 {
            jpeg[at + 1] = frame;
            jpeg[at + 5..at + 7].copy_from_slice(&height.to_be_bytes());
            jpeg[at + 7..at + 9].copy_from_slice(&width.to_be_bytes());
        }
        if marker == 0xDA {
            if frame == 0xC2 {
                // A progressive JPEG's first scan is a DC one: Se is 0.
                let components = usize::from(jpeg[at + 4]);
                jpeg[at + 6 + 2 * components] = 0;
            }
            if first_scan_one_component {
                let first = [jpeg[at + 5], jpeg[at + 6]];
                let scan = [0xFF, 0xDA, 0x00, 0x08, 0x01, first[0], first[1], 0x00, 0x3F, 0x00];
                jpeg.splice(at..at + 2 + length, scan);
            }
            return jpeg;
        }
        at += 2 + length;
    }
}

/// code scanning alert untrusted-images/cwe-789/src-tauri/src/models/photo.rs#generate_thumbnail:
/// a photo over 16,384 pixels on a side, or a progressive or multi-scan JPEG
/// over 64 megapixels (which zune-jpeg decodes through coefficient planes
/// outside the 512 MiB budget), is refused from its headers and nothing is
/// stored. The alert's own example, a progressive 23,170 × 23,170 grayscale
/// JPEG of a few KiB, took 1.5 GiB and was accepted.
#[test]
fn a_photo_past_the_pixel_limits_is_refused_and_nothing_is_stored() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);

    for (name, bytes) in [
        ("progressive", crafted_jpeg(true, 0xC2, 23_170, 23_170, false)),
        ("progressive, one row past 64 MP", crafted_jpeg(true, 0xC2, 8_192, 8_193, false)),
        ("multi-scan baseline", crafted_jpeg(false, 0xC0, 8_192, 8_193, true)),
        ("baseline, one pixel past the side", crafted_jpeg(true, 0xC0, 16_385, 8, false)),
    ] {
        let err = photo_ops::add_photo(&db.conn, owner, &bytes, "big.jpg").unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{name}");
        assert_eq!(err.message, "big.jpg has more pixels than HoploDex reads.", "{name}");
    }
    assert_eq!(count(&db, "photos"), 0);

    // At 64 MP the pixel count alone doesn't refuse a progressive one (its
    // made-up scan data may still fail to decode), and a real baseline JPEG
    // is added as before.
    let at_limit = crafted_jpeg(true, 0xC2, 8_192, 8_192, false);
    if let Err(err) = photo_ops::add_photo(&db.conn, owner, &at_limit, "at.jpg") {
        assert_ne!(err.message, "at.jpg has more pixels than HoploDex reads.");
    }
    let real = crafted_jpeg(false, 0xC0, 16, 16, false);
    photo_ops::add_photo(&db.conn, owner, &real, "real.jpg").unwrap();
}

/// code scanning alert untrusted-images/cwe-789/src-tauri/src/models/photo.rs#generate_thumbnail,
/// as its accepted option (a) says: a baseline JPEG every component of which
/// is in its first scan is still added over 64 megapixels, decoded from a copy
/// that leaves out the segments decoding doesn't need (here an APP0 of length
/// 6 and a comment), not refused as having more pixels than HoploDex reads.
#[test]
fn a_baseline_jpeg_over_64_megapixels_is_still_added() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    let mut jpeg = crafted_jpeg(true, 0xC0, 8_192, 8_193, false);
    let scan = jpeg.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let skipped = [0xFF, 0xE0, 0x00, 0x06, 0, 0, 0, 0, 0xFF, 0xFE, 0x00, 0x04, b'h', b'i'];
    jpeg.splice(scan..scan, skipped);

    let photo = photo_ops::add_photo(&db.conn, owner, &jpeg, "large.jpg").unwrap();
    assert!(!photo_ops::get_photo_thumbnail(&db.conn, photo.id).unwrap().is_empty());
    assert_eq!(count(&db, "photos"), 1);
}

/// 001 FR-007: the original of a photo with more
/// pixels than HoploDex shows is refused from its header, before any of it
/// reaches the web view, and it stays stored; one at the limit, and an
/// ordinary photo, are read as before. A header of a few hundred bytes
/// stands for a small file that declares large dimensions.
#[test]
fn a_photo_with_too_many_pixels_is_refused_for_display_and_stays_stored() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    let normal = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();
    let other = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "b.png").unwrap();
    let store = |id: i64, bytes: &[u8]| {
        db.conn
            .execute("UPDATE photos SET original_bytes = ?1 WHERE id = ?2", (bytes, id))
            .unwrap();
    };

    assert_eq!(photo_ops::get_photo_original(&db.conn, normal.id).unwrap(), sample_png_bytes());

    let at_limit = crafted_jpeg(true, 0xC0, 16_384, 8_192, false);
    store(normal.id, &at_limit);
    assert_eq!(photo_ops::get_photo_original(&db.conn, normal.id).unwrap(), at_limit);

    for (name, bytes) in [
        ("one row past the limit", crafted_jpeg(true, 0xC0, 16_384, 8_193, false)),
        ("at the side limit", crafted_jpeg(true, 0xC0, 16_384, 16_384, false)),
        ("not a photo", b"not a photo".to_vec()),
    ] {
        store(normal.id, &bytes);
        let err = photo_ops::get_photo_original(&db.conn, normal.id).unwrap_err();
        assert_eq!(err.code, "ATTACHMENT_TOO_LARGE", "{name}");
        assert_eq!(err.message, "This photo has too many pixels to show.", "{name}");
        assert_eq!(err.details.as_deref(), Some(&json!({ "limitPixels": 134_217_728 })), "{name}");
        // The photo is untouched, its thumbnail still reads, and its record's other photo opens.
        assert_eq!(photo_ops::get_photo(&db.conn, normal.id).unwrap().original_bytes, bytes);
        assert!(!photo_ops::get_photo_thumbnail(&db.conn, normal.id).unwrap().is_empty());
        photo_ops::get_photo_original(&db.conn, other.id).unwrap();
    }
}

/// 001 FR-007: a new photo with more pixels than HoploDex shows is refused
/// when it is added, from its header and with the same message as one past
/// the other limits, and nothing is stored.
#[test]
fn a_photo_with_too_many_pixels_is_not_added() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);

    // Baseline, one component in its first scan: past 64 MP but within the side limit.
    let err = photo_ops::add_photo(
        &db.conn,
        owner,
        &crafted_jpeg(true, 0xC0, 16_384, 8_193, false),
        "big.jpg",
    )
    .unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(err.message, "big.jpg has more pixels than HoploDex reads.");
    assert_eq!(count(&db, "photos"), 0);
}

/// 030 FR-002, FR-005, FR-006: the slideshow learns which photos exist from
/// `list_photo_refs`: every record's, disposed ones included, as an id and its
/// owner and nothing more.
#[test]
fn list_photo_refs_names_every_records_photos_by_id_and_owner() {
    let db = TestDb::new();
    assert!(photo_ops::list_photo_refs(&db.conn).unwrap().is_empty());
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let accessory = create_accessory(&db, "A-1");
    let add = |owner| {
        photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "secret-name.png").unwrap().id
    };
    let first = add(RecordRef::Firearm(firearm.id));
    let second = add(RecordRef::Accessory(accessory));
    let third = add(RecordRef::Firearm(firearm.id));
    firearm_ops::dispose_firearm(
        &db.conn,
        firearm.id,
        &parse(json!({
            "dispositionType": "sold", "recipient": "A dealer", "date": "2026-01-02", "price": 1
        })),
    )
    .unwrap();

    let refs = photo_ops::list_photo_refs(&db.conn).unwrap();

    assert_eq!(
        serde_json::to_value(refs).unwrap(),
        json!([
            { "id": first, "owner": { "kind": "firearm", "id": firearm.id } },
            { "id": second, "owner": { "kind": "accessory", "id": accessory } },
            { "id": third, "owner": { "kind": "firearm", "id": firearm.id } },
        ])
    );
}

/// A JPEG of `real` size whose frame marker is preceded by a comment (and,
/// with `short_app0`, by two APP0 segments of length 6) that holds a frame
/// marker of its own, of size `inner`.
fn jpeg_with_marker_in_comment(real: (u16, u16), inner: (u16, u16), short_app0: bool) -> Vec<u8> {
    let base = crafted_jpeg(true, 0xC0, real.0, real.1, false);
    let mut frame = 2;
    while base[frame + 1] != 0xC0 {
        frame += 2 + usize::from(u16::from_be_bytes([base[frame + 2], base[frame + 3]]));
    }
    let [ih, il] = inner.1.to_be_bytes();
    let [iw, ilw] = inner.0.to_be_bytes();
    let comment = [
        &[0xFF, 0xFE, 0x00, 0x0F][..],
        &[0xFF, 0xC0, 0x00, 0x0B, 0x08, ih, il, iw, ilw, 0x01, 0x01, 0x11, 0x00],
    ]
    .concat();
    let app0: &[u8] = if short_app0 { b"\xFF\xE0\x00\x06JFIF" } else { b"" };
    [&base[..2], app0, &comment, &base[2..frame], app0, &base[frame..]].concat()
}

/// A JPEG's size is the one its real frame marker says: a marker inside a
/// comment or another segment is passed over by that segment's length, on
/// add and on display.
#[test]
fn a_jpegs_size_is_judged_by_its_frame_marker_and_not_by_one_inside_a_segment() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    let shown = |bytes: &[u8]| {
        db.conn.execute("UPDATE photos SET original_bytes = ?1", [bytes]).unwrap();
    };
    let ordinary = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "a.png").unwrap();

    // A small frame with a large size in its comment is the small photo it is.
    let small = jpeg_with_marker_in_comment((16, 16), (16_384, 16_384), false);
    photo_ops::add_photo(&db.conn, owner, &small, "small.jpg").unwrap();
    for short_app0 in [false, true] {
        shown(&jpeg_with_marker_in_comment((16, 16), (16_384, 16_384), short_app0));
        photo_ops::get_photo_original(&db.conn, ordinary.id).unwrap();
    }

    // A large frame with a small size in its comment is the large one: refused
    // for display, and not added.
    for short_app0 in [false, true] {
        shown(&jpeg_with_marker_in_comment((16_384, 16_384), (16, 16), short_app0));
        let err = photo_ops::get_photo_original(&db.conn, ordinary.id).unwrap_err();
        assert_eq!(err.code, "ATTACHMENT_TOO_LARGE", "short_app0 {short_app0}");
    }
    let before = count(&db, "photos");
    for (name, bytes) in [
        ("plain", jpeg_with_marker_in_comment((16_384, 16_384), (16, 16), false)),
        ("short APP0", jpeg_with_marker_in_comment((8_000, 8_000), (16, 16), true)),
    ] {
        let err = photo_ops::add_photo(&db.conn, owner, &bytes, "big.jpg").unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{name}");
    }
    assert_eq!(count(&db, "photos"), before);
}

/// Ordinary JPEGs are as before: baseline, with an Exif segment that holds a
/// frame marker of its own (as a thumbnail's does), and progressive.
#[test]
fn ordinary_jpegs_are_added_and_shown_as_before() {
    let db = TestDb::new();
    let firearm = firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);

    let baseline = crafted_jpeg(false, 0xC0, 16, 16, false);
    let exif = [
        &[0xFF, 0xE1, 0x00, 0x15][..],
        b"Exif\0\0",
        &[0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00],
    ]
    .concat();
    let with_exif = [&baseline[..2], &exif, &baseline[2..]].concat();
    for (name, bytes) in [("baseline", baseline), ("exif", with_exif)] {
        let photo = photo_ops::add_photo(&db.conn, owner, &bytes, "photo.jpg").unwrap();
        assert_eq!(photo_ops::get_photo_original(&db.conn, photo.id).unwrap(), bytes, "{name}");
    }

    let progressive = crafted_jpeg(true, 0xC2, 4_000, 3_000, false);
    let photo = photo_ops::get_photo(&db.conn, 1).unwrap();
    db.conn
        .execute("UPDATE photos SET original_bytes = ?1 WHERE id = ?2", (&progressive, photo.id))
        .unwrap();
    assert_eq!(photo_ops::get_photo_original(&db.conn, photo.id).unwrap(), progressive);
}

/// code scanning alert untrusted-images/cwe-835/src-tauri/src/models/photo.rs#generate_thumbnail:
/// a progressive JPEG whose closing `FF D9` is a restart marker `FF D0` looped
/// forever in zune-jpeg 0.4. Its decode now returns, whatever it returns.
#[test]
fn a_progressive_jpeg_ending_in_a_restart_marker_does_not_hang() {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x43, 0x00];
    jpeg.extend([1; 64]);
    // One 8 x 8 progressive gray frame, a DC table whose one code (`0`) is a
    // difference of nothing, and a DC scan of that one bit.
    jpeg.extend([0xFF, 0xC2, 0x00, 0x0B, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
    jpeg.extend([0xFF, 0xC4, 0x00, 0x14, 0x00, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    jpeg.extend([0xFF, 0xDA, 0x00, 0x08, 1, 1, 0x00, 0, 0, 0, 0x7F, 0xFF, 0xD9]);

    let decodes_in_time = |bytes: Vec<u8>| {
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(generate_thumbnail("dc.jpg", &bytes).map(drop)));
        wait.recv_timeout(std::time::Duration::from_secs(20)).expect("the decode returns")
    };
    decodes_in_time(jpeg.clone()).expect("the whole file decodes");
    *jpeg.last_mut().unwrap() = 0xD0;
    // Refused or shown as far as it got: only returning is the point.
    let _ = decodes_in_time(jpeg);
}

/// A JPEG is decoded in at most 100 scans (the owner's decision, 2026-12-09):
/// each can cost a pass, and zune-jpeg caps them for a progressive one only.
#[test]
fn a_jpeg_of_more_than_100_scans_is_refused_and_nothing_is_stored() {
    let db = TestDb::new();
    let owner = RecordRef::Firearm(
        firearm_ops::create_firearm(&db.conn, &sample_firearm(), false, None).unwrap().id,
    );

    let err =
        photo_ops::add_photo(&db.conn, owner, &jpeg_of_scans(3, 101), "scans.jpg").unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(err.message, "Could not decode the image file.");
    assert!(photo_ops::list_photos(&db.conn, owner).unwrap().is_empty());

    generate_thumbnail("scans.jpg", &jpeg_of_scans(3, 100)).expect("100 scans are read");
}

/// Ten scans, as ImageMagick writes a progressive JPEG (`-interlace Plane`).
#[test]
fn an_ordinary_progressive_jpeg_is_still_read() {
    let jpeg: &[u8] = include_bytes!("fixtures/progressive.jpg");
    generate_thumbnail("progressive.jpg", jpeg).expect("a progressive JPEG loads");
}

/// The scans are those of the picture: what follows its end (a motion photo's
/// video, a second picture) isn't counted.
#[test]
fn what_follows_a_jpegs_end_is_not_counted_as_scans() {
    let mut jpeg = jpeg_of_scans(3, 3);
    jpeg.extend([0xFF, 0xDA].repeat(500));
    generate_thumbnail("motion.jpg", &jpeg).expect("the trailer is no scan");
}

/// zune-jpeg passes over a restart marker between two segments by a length,
/// so the end of picture after one here is inside what it skips: the scans
/// past it still count.
#[test]
fn an_end_marker_zune_jpeg_skips_hides_no_scans() {
    let mut jpeg = jpeg_of_scans(3, 101);
    // After the first scan: an empty comment, then RST0 over an end marker.
    let second_scan = jpeg.windows(2).enumerate().filter(|(_, w)| w == &[0xFF, 0xDA]).nth(1);
    let at = second_scan.unwrap().0;
    jpeg.splice(at..at, [0xFF, 0xFE, 0x00, 0x02, 0xFF, 0xD0, 0x00, 0x04, 0xFF, 0xD9]);

    let err = generate_thumbnail("hidden.jpg", &jpeg).unwrap_err();
    assert_eq!(err.message, "Could not decode the image file.");
}

/// zune-jpeg reads an APP0 of length 6 one byte past its end, so it takes
/// what follows differently than the segment lengths say: an end of picture
/// found after one, before or after the first scan, hides no scans.
#[test]
fn scans_behind_an_app0_of_length_6_are_counted() {
    const APP0: &[u8] = b"\xFF\xE0\x00\x06ABCD";
    // Before the first scan, a scan and an end that are inside a comment to a
    // reader that took the `FF` after the APP0.
    let before = [APP0, b"\xFF\xDA\x00\x06\xFF\xFE\x00\x04\xFF\xD9"].concat();
    // After it, an end of picture whose `FF` such a reader takes.
    let after = [APP0, b"\xFF\xD9"].concat();
    for (name, scan, inserted) in [("before", 0, before), ("after", 1, after)] {
        let mut jpeg = jpeg_of_scans(3, 101);
        let at = jpeg.windows(2).enumerate().filter(|(_, w)| w == &[0xFF, 0xDA]).nth(scan);
        let at = at.unwrap().0;
        jpeg.splice(at..at, inserted);

        let err = generate_thumbnail("hidden.jpg", &jpeg).expect_err(name);
        assert_eq!(err.message, "Could not decode the image file.", "{name}");
    }
}

/// Over 64 megapixels the decoder is handed a copy without the APPn segments,
/// so its scans are counted too: here an APP5 says it is `ht` bytes long, and
/// where the Extended XMP name is spoiled it ends after 116, at a scan and an
/// end of picture that would be all there is to count.
#[test]
fn a_large_jpegs_scans_are_counted_as_decoded() {
    let mut picture = jpeg_of_scans(1, 101);
    let frame = picture.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    picture[frame + 5..frame + 9].copy_from_slice(&[0x20, 0x01, 0x20, 0x00]);
    let first_scan = picture.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();

    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE5];
    jpeg.extend(b"http://ns.adobe.com/xmp/extension/\0");
    jpeg.resize(4 + 0x74, 0);
    jpeg.extend(&picture[frame..first_scan + 10]);
    jpeg.extend([0xFF, 0xD9]);
    jpeg.resize(4 + usize::from(u16::from_be_bytes(*b"ht")), 0);
    jpeg.extend(&picture[2..]);

    let err = generate_thumbnail("large.jpg", &jpeg).unwrap_err();
    assert_eq!(err.message, "Could not decode the image file.");
}

/// A JPEG that is little but Extended XMP segments, which zune-jpeg 0.5 would
/// go back over after each one (minutes at this size), is read at once: it
/// never sees them.
#[test]
fn a_jpeg_full_of_extended_xmp_segments_is_read_at_once() {
    let jpeg = support::full_of_extended_xmp(&crafted_jpeg(false, 0xC0, 16, 16, false), 8 << 20);

    let started = std::time::Instant::now();
    let _ = generate_thumbnail("xmp.jpg", &jpeg);
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(10), "{took:?}");
}

/// The copy zune-jpeg reads differs from the photo where the name of an
/// Extended XMP segment sits, even across a segment's length: the frame is
/// still checked in the photo itself. Here an APP5 says it is `ht` (26,740)
/// bytes long: after that many is a 128 megapixel frame, and in the spoiled
/// copy (116 bytes) a small photo.
#[test]
fn a_segment_length_that_spells_the_xmp_name_is_still_judged_as_stored() {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE5];
    jpeg.extend(b"http://ns.adobe.com/xmp/extension/\0");
    jpeg.resize(4 + 0x74, 0);
    jpeg.extend(&crafted_jpeg(false, 0xC0, 16, 16, false)[2..]);
    jpeg.resize(4 + usize::from(u16::from_be_bytes(*b"ht")), 0);
    jpeg.extend(&crafted_jpeg(true, 0xC0, 16_000, 8_000, false)[2..]);

    let err = generate_thumbnail("two.jpg", &jpeg).unwrap_err();
    assert_eq!(err.message, "Could not decode the image file.");
}

// Issue #449: what the web view is handed of a rotated PNG (001 FR-007). The
// function the `get_photo_original` command calls, `view_photo`, is run against
// a real database.

/// The stored photo is `stored` exactly, whatever adding one would make of it.
/// Returns its id and what viewing it hands out.
fn viewed(stored: &[u8]) -> (TestDb, i64, Vec<u8>) {
    let mut db = TestDb::new();
    let input = sample_firearm();
    let firearm = firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap();
    let owner = RecordRef::Firearm(firearm.id);
    let photo = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "view.png").unwrap();
    db.conn
        .execute("UPDATE photos SET original_bytes = ?1", [stored])
        .expect("storing the fixture");
    let conn = std::mem::replace(&mut db.conn, Connection::open_in_memory().unwrap());
    let session = Session::default();
    session.install(OpenDatabase::new(conn, &db.path()).unwrap());
    let id = session.current_id();
    let shown = photo_ops::view_photo(&session, id, photo.id, &|_| {}).unwrap();
    let row = session.read(id, |conn| photo_ops::get_photo(conn, photo.id)).unwrap();
    assert_eq!(row.original_bytes, stored, "viewing changed the stored photo");
    assert_eq!(row.thumbnail_bytes, photo.thumbnail_bytes, "viewing changed the thumbnail");
    (db, photo.id, shown)
}

fn shown_as_stored(stored: &[u8], why: &str) {
    assert!(viewed(stored).2 == stored, "{why}: not the stored bytes");
}

/// The letters of an RGB PNG's pixels, row by row.
fn letters_of(png: &[u8]) -> Vec<String> {
    let picture = image::load_from_memory(png).unwrap().into_rgb8();
    picture
        .rows()
        .map(|row| {
            row.map(|pixel| {
                (b'A'..=b'F').find(|&l| letter_color(l) == pixel.0).expect("a changed color")
                    as char
            })
            .collect()
        })
        .collect()
}

#[test]
fn a_rotation_tag_turns_or_mirrors_the_picture_shown() {
    let landscape: &[&str] = &["ABC", "DEF"];
    let portrait: &[&str] = &["AB", "CD", "EF"];
    // By tag, 2 to 8: what each picture looks like the right way up.
    let cases: [(u16, &[&str], &[&str]); 7] = [
        (2, &["CBA", "FED"], &["BA", "DC", "FE"]),
        (3, &["FED", "CBA"], &["FE", "DC", "BA"]),
        (4, &["DEF", "ABC"], &["EF", "CD", "AB"]),
        (5, &["AD", "BE", "CF"], &["ACE", "BDF"]),
        (6, &["DA", "EB", "FC"], &["ECA", "FDB"]),
        (7, &["FC", "EB", "DA"], &["FDB", "ECA"]),
        (8, &["CF", "BE", "AD"], &["BDF", "ACE"]),
    ];
    for (tag, turned_landscape, turned_portrait) in cases {
        for (stored, expected) in [(landscape, turned_landscape), (portrait, turned_portrait)] {
            let shown = viewed(&letters_png(stored, Some(&exif_orientation(tag)))).2;
            assert_eq!(letters_of(&shown), expected, "tag {tag} of {stored:?}");
            assert!(
                !png_chunks(&shown).iter().any(|(kind, _)| kind == b"eXIf"),
                "tag {tag}: the copy still carries camera data"
            );
        }
    }
}

#[test]
fn no_tag_and_tag_1_are_shown_as_stored() {
    shown_as_stored(&letters_png(&["ABC", "DEF"], None), "no tag");
    shown_as_stored(&letters_png(&["ABC", "DEF"], Some(&exif_orientation(1))), "tag 1");
}

#[test]
fn an_unreadable_tag_is_shown_as_stored_without_an_error() {
    let cut_short = exif_orientation(6)[..12].to_vec();
    for (exif, why) in [
        (b"not camera data".to_vec(), "garbage"),
        (exif_orientation(9), "a value of 9"),
        (cut_short, "cut short"),
    ] {
        shown_as_stored(&letters_png(&["ABC", "DEF"], Some(&exif)), why);
    }
}

#[test]
fn a_tagged_jpeg_is_shown_as_stored() {
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .encode_image(&image::RgbImage::from_pixel(3, 2, image::Rgb([200, 30, 30])))
        .unwrap();
    let exif = [b"Exif\0\0".as_slice(), &exif_orientation(6)].concat();
    let mut app1 = vec![0xFF, 0xE1];
    app1.extend((exif.len() as u16 + 2).to_be_bytes());
    app1.extend(exif);
    jpeg.splice(2..2, app1);
    shown_as_stored(&jpeg, "a JPEG with tag 6");
}

#[test]
fn the_display_copy_keeps_depth_transparency_and_the_color_chunks() {
    let tag = png_chunk(b"eXIf", &exif_orientation(6));
    let profile = [b"test\0\0".as_slice(), &support::zlib_stored(b"a made up profile")].concat();
    let colors: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"iCCP", profile),
        (b"sRGB", vec![0]),
        (b"gAMA", 45455u32.to_be_bytes().to_vec()),
        (b"cHRM", (1u32..=8).flat_map(u32::to_be_bytes).collect()),
        (b"cICP", vec![9, 16, 0, 1]),
        (b"mDCV", vec![7; 24]),
        (b"cLLI", vec![3; 8]),
        (b"sBIT", vec![10, 11, 12, 13]),
    ];
    let mut before: Vec<Vec<u8>> = colors.iter().map(|(k, data)| png_chunk(k, data)).collect();
    before.push(tag.clone());
    // 16-bit RGBA, 2 x 1: pixels whose low bytes and alpha an 8-bit copy would lose.
    let left = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0x40, 0x01];
    let right = [0xFE, 0xDC, 0xBA, 0x98, 0x76, 0x54, 0xFF, 0xFF];
    let stored = png_file((2, 1), (16, 6), &before, &[[left, right].concat()]);
    let shown = viewed(&stored).2;

    let picture = image::load_from_memory(&shown).unwrap();
    assert_eq!((picture.width(), picture.height()), (1, 2), "turned");
    assert_eq!(picture.color(), image::ColorType::Rgba16);
    let words =
        |p: [u8; 8]| image::Rgba([0, 2, 4, 6].map(|i| u16::from_be_bytes([p[i], p[i + 1]])));
    let picture = picture.into_rgba16();
    assert_eq!((picture[(0, 0)], picture[(0, 1)]), (words(left), words(right)));
    let chunks = png_chunks(&shown);
    let data_at = chunks.iter().position(|(kind, _)| kind == b"IDAT").unwrap();
    for (kind, data) in &colors {
        let found = chunks[..data_at].iter().find(|(k, _)| k == *kind);
        assert_eq!(
            found.map(|(_, d)| d),
            Some(data),
            "{} before the picture data",
            String::from_utf8_lossy(*kind)
        );
    }

    // A palette with one see-through color. Its sBIT is 3 bytes long, which no
    // longer fits once the copy has an alpha channel.
    let before = [
        png_chunk(b"sBIT", &[5, 6, 5]),
        png_chunk(b"PLTE", &[255, 0, 0, 0, 255, 0]),
        png_chunk(b"tRNS", &[0x80]),
        tag,
    ];
    let shown = viewed(&png_file((2, 1), (8, 3), &before, &[vec![0, 1]])).2;
    let picture = image::load_from_memory(&shown).unwrap().into_rgba8();
    assert_eq!(picture.dimensions(), (1, 2));
    assert_eq!(picture[(0, 0)].0, [255, 0, 0, 0x80]);
    assert_eq!(picture[(0, 1)].0, [0, 255, 0, 255]);
    assert!(
        !png_chunks(&shown).iter().any(|(kind, data)| kind == b"sBIT" && data.len() != 4),
        "an sBIT of the wrong length"
    );
}

#[test]
fn a_tagged_png_that_cannot_be_decoded_is_shown_as_stored() {
    let mut broken = letters_png(&["ABC", "DEF"], Some(&exif_orientation(6)));
    // The first byte of the picture data's zlib header.
    let at = broken.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
    broken[at] = 0;
    shown_as_stored(&broken, "broken picture data");
}

#[test]
fn an_animated_png_is_shown_as_stored() {
    let still = letters_png(&["ABC", "DEF"], Some(&exif_orientation(6)));
    let second = letters_png(&["FED", "CBA"], None);
    let data = &png_chunks(&second).into_iter().find(|(k, _)| k == b"IDAT").unwrap().1;
    let frame = |sequence: u32| {
        let mut control = sequence.to_be_bytes().to_vec();
        for value in [3u32, 2, 0, 0] {
            control.extend(value.to_be_bytes());
        }
        control.extend([0, 1, 0, 10, 0, 0]);
        png_chunk(b"fcTL", &control)
    };
    let mut animated = still;
    let data_at = animated.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let control = [png_chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]), frame(0)].concat();
    animated.splice(data_at..data_at, control);
    let end = animated.len() - 12;
    let next = [&2u32.to_be_bytes()[..], data].concat();
    animated.splice(end..end, [frame(1), png_chunk(b"fdAT", &next)].concat());
    shown_as_stored(&animated, "an animated PNG");
}
