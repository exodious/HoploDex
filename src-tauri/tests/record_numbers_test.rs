//! Issue #406: a record's number is never given to a later record, so a
//! command that names a record by a number it remembered across a gap (a batch
//! of photos, one file per step) can't reach a different record than the one the
//! user picked. Real SQLCipher files, no mocks.
//!
//! Written before the code: the tests that fail until the step that makes
//! `firearms`, `accessories`, `insurance_policies` and `storage_locations`
//! `AUTOINCREMENT` exists (spec 406 testing.md, tests 1 and 2).

use crate::support::{self, TestDb};

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::insurance::ops as insurance_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::commands::storage_locations::ops as location_ops;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;

const SAMPLE_PDF_BYTES: &[u8] = b"%PDF-1.4 sample receipt contents";

fn new_firearm(db: &TestDb, serial: &str) -> i64 {
    firearm_ops::create_firearm(&db.conn, &support::firearm("Ruger", "10/22", serial), false, None)
        .unwrap()
        .id
}

fn new_accessory(db: &TestDb, model: &str) -> i64 {
    accessory_ops::create_accessory(&db.conn, &support::accessory("Leupold", model), None)
        .unwrap()
        .id
}

fn new_policy(db: &TestDb, name: &str) -> i64 {
    let input = support::policy(name, "2026-01-01", "2027-01-01", None);
    insurance_ops::create_policy(&db.conn, &input).unwrap().id
}

fn new_location(db: &TestDb, name: &str) -> i64 {
    let input = StorageLocationInput { name: name.into(), notes: None };
    location_ops::create_storage_location(&db.conn, &input).unwrap().id
}

/// The largest number `table` has ever held, which `sqlite_sequence` keeps for
/// a table that never reuses one.
fn highest_given(db: &TestDb, table: &str) -> Option<i64> {
    db.conn
        .query_row("SELECT seq FROM sqlite_sequence WHERE name = ?1", [table], |row| row.get(0))
        .ok()
}

/// 406: delete the newest record, create another, and the new one has a number
/// no earlier record had.
#[test]
fn a_deleted_records_number_is_not_given_to_the_next_one() {
    let db = TestDb::new();

    let (first, second) = (new_firearm(&db, "SN-1"), new_firearm(&db, "SN-2"));
    firearm_ops::delete_firearm(&db.conn, second, true).unwrap();
    let third = new_firearm(&db, "SN-3");
    assert!(third > second, "firearm {third} was given a number {second} had held (first {first})");

    let (first, second) = (new_accessory(&db, "VX-3"), new_accessory(&db, "VX-5"));
    accessory_ops::delete_accessory(&db.conn, second, true).unwrap();
    let third = new_accessory(&db, "VX-6");
    assert!(
        third > second,
        "accessory {third} was given a number {second} had held (first {first})"
    );

    let (first, second) = (new_policy(&db, "Home"), new_policy(&db, "Range"));
    insurance_ops::delete_policy(&db.conn, second, true, None).unwrap();
    let third = new_policy(&db, "Club");
    assert!(third > second, "policy {third} was given a number {second} had held (first {first})");

    let (first, second) = (new_location(&db, "Safe"), new_location(&db, "Cabin"));
    location_ops::delete_storage_location(&db.conn, second, None).unwrap();
    let third = new_location(&db, "Vault");
    assert!(
        third > second,
        "location {third} was given a number {second} had held (first {first})"
    );
}

/// 406: the table remembers the highest number it gave, not only the highest
/// still in it, so the number of a record deleted long ago stays unused too.
#[test]
fn the_four_tables_keep_the_highest_number_they_gave() {
    let db = TestDb::new();
    let firearm = new_firearm(&db, "SN-1");
    let accessory = new_accessory(&db, "VX-3");
    let policy = new_policy(&db, "Home");
    let location = new_location(&db, "Safe");
    for (table, id) in [
        ("firearms", firearm),
        ("accessories", accessory),
        ("insurance_policies", policy),
        ("storage_locations", location),
    ] {
        assert_eq!(highest_given(&db, table), Some(id), "{table} keeps no high-water mark");
    }
}

/// 406, the reported case: a batch adds one file at a time to the record the
/// user picked. The record is deleted and a new one made between two files; the
/// second file finds no owner, and the new record has no photo.
#[test]
fn a_photo_batch_does_not_land_on_a_new_record() {
    let db = TestDb::new();
    let picked = new_firearm(&db, "SN-1");
    let png = support::sample_png_bytes();
    photo_ops::add_photo(&db.conn, RecordRef::Firearm(picked), &png, "first.png").unwrap();

    firearm_ops::delete_firearm(&db.conn, picked, true).unwrap();
    let newcomer = new_firearm(&db, "SN-2");

    let refused = photo_ops::add_photo(&db.conn, RecordRef::Firearm(picked), &png, "second.png");
    let error = refused.expect_err("the second file was added to a record the user didn't pick");
    assert_eq!(error.code, "NOT_FOUND", "{error:?}");
    let photos = photo_ops::list_photos(&db.conn, RecordRef::Firearm(newcomer)).unwrap();
    assert!(photos.is_empty(), "the new record took {} photo(s) meant for another", photos.len());
}

/// 406: the same for a batch of documents, on an accessory.
#[test]
fn a_document_batch_does_not_land_on_a_new_record() {
    let db = TestDb::new();
    let picked = new_accessory(&db, "VX-3");
    document_ops::add_document(&db.conn, RecordRef::Accessory(picked), SAMPLE_PDF_BYTES, "a.pdf")
        .unwrap();

    accessory_ops::delete_accessory(&db.conn, picked, true).unwrap();
    let newcomer = new_accessory(&db, "VX-5");

    let refused = document_ops::add_document(
        &db.conn,
        RecordRef::Accessory(picked),
        SAMPLE_PDF_BYTES,
        "b.pdf",
    );
    let error = refused.expect_err("the second file was attached to a record the user didn't pick");
    assert_eq!(error.code, "NOT_FOUND", "{error:?}");
    let documents = document_ops::list_documents(&db.conn, RecordRef::Accessory(newcomer)).unwrap();
    assert!(
        documents.is_empty(),
        "the new record took {} document(s) meant for another",
        documents.len()
    );
}
