//! The size limits on what is attached (001 FR-007 and FR-010, amended
//! 2026-11-04): a photo at most 15 MiB, a document at most 30 MiB, and one
//! record's photos and documents at most 1 GiB together, each judged before
//! the file is read; and a file's type judged before the rest is read, a
//! document's from its name and first bytes, a photo's from its first bytes.
//! Run against a real temporary SQLCipher database, with the large files made
//! here (sparse where only their size matters).

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::support;

use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::import_export::ops as export_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::db;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use serde_json::json;
use support::{TestDb, document_fixture, sample_png_bytes};

const MIB: u64 = 1024 * 1024;
/// The limits, as the amendment states them (`models::rules` keeps them).
const MAX_PHOTO_BYTES: u64 = 15 * MIB;
const MAX_DOCUMENT_BYTES: u64 = 30 * MIB;
const MAX_ATTACHMENT_BYTES_PER_RECORD: u64 = 1024 * MIB;

fn new_firearm(db: &TestDb, serial: &str) -> RecordRef {
    let input = support::firearm("Glock", "19", serial);
    RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id)
}

fn count(db: &TestDb, table: &str) -> i64 {
    db.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row.get(0)).unwrap()
}

/// `head` followed by zeros to `size` bytes. A PNG decoder stops at the
/// image's end, so a PNG padded this way is still the same photo.
fn padded(head: &[u8], size: u64) -> Vec<u8> {
    let mut bytes = head.to_vec();
    bytes.resize(size as usize, 0);
    bytes
}

/// A file of `size` bytes holding only `head`, the rest a hole that is never
/// written, so a file of any size costs no disk.
fn sparse_file(dir: &Path, name: &str, head: &[u8], size: u64) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, head).unwrap();
    File::options().write(true).open(&path).unwrap().set_len(size).unwrap();
    path
}

/// 64 GiB: more than a test machine can allocate.
const HUGE: u64 = 64 * 1024 * 1024 * 1024;

// --- One photo, at most 15 MiB -------------------------------------------------

#[test]
fn a_photo_of_15_mib_is_added_and_one_byte_more_is_refused_before_it_is_read() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "PS-1");
    let dir = tempfile::tempdir().unwrap();

    // At the limit, from a file; just under, as bytes from the file chooser.
    let at = sparse_file(dir.path(), "at.png", &sample_png_bytes(), MAX_PHOTO_BYTES);
    photo_ops::add_photo_from_path(&db.conn, owner, &at, &Reach::Unconfined).unwrap();
    let under = padded(&sample_png_bytes(), MAX_PHOTO_BYTES - 1);
    photo_ops::add_photo(&db.conn, owner, &under, "under.png").unwrap();
    assert_eq!(count(&db, "photos"), 2);

    // Just over: refused by its size, not its content, which is no PNG at all
    // (an all-zero file would otherwise fail its header check).
    let over = sparse_file(dir.path(), "over.png", b"", MAX_PHOTO_BYTES + 1);
    let err = photo_ops::add_photo_from_path(&db.conn, owner, &over, &Reach::Unconfined)
        .expect_err("a photo over 15 MiB is refused");
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(err.message, "A photo can be at most 15 MiB.");
    assert_eq!(err.details.as_deref(), Some(&json!({ "limit": MAX_PHOTO_BYTES })));

    // A file far past what could be read into memory is refused the same way
    // (Unix only: NTFS reserves the space of a file extended without a hole).
    if cfg!(unix) {
        let huge = sparse_file(dir.path(), "huge.png", b"", HUGE);
        let err =
            photo_ops::add_photo_from_path(&db.conn, owner, &huge, &Reach::Unconfined).unwrap_err();
        assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    }

    // And as bytes.
    let over = padded(&sample_png_bytes(), MAX_PHOTO_BYTES + 1);
    let err = photo_ops::add_photo(&db.conn, owner, &over, "over.png").unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(count(&db, "photos"), 2);
}

// --- One document, at most 30 MiB ----------------------------------------------

#[test]
fn a_document_of_30_mib_is_attached_and_one_byte_more_is_refused_before_it_is_read() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "DS-1");
    let dir = tempfile::tempdir().unwrap();

    let at = sparse_file(dir.path(), "at.txt", b"Receipt", MAX_DOCUMENT_BYTES);
    document_ops::add_document_from_path(&db.conn, owner, &at, &Reach::Unconfined).unwrap();
    let under = padded(b"%PDF-1.4 receipt", MAX_DOCUMENT_BYTES - 1);
    document_ops::add_document(&db.conn, owner, &under, "under.pdf").unwrap();
    assert_eq!(count(&db, "document_attachments"), 2);

    // An all-zero `.pdf` isn't a PDF: the size is what is reported.
    let over = sparse_file(dir.path(), "over.pdf", b"", MAX_DOCUMENT_BYTES + 1);
    let err = document_ops::add_document_from_path(&db.conn, owner, &over, &Reach::Unconfined)
        .expect_err("a document over 30 MiB is refused");
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(err.message, "A document can be at most 30 MiB.");
    assert_eq!(err.details.as_deref(), Some(&json!({ "limit": MAX_DOCUMENT_BYTES })));

    if cfg!(unix) {
        let huge = sparse_file(dir.path(), "huge.pdf", b"", HUGE);
        let err = document_ops::add_document_from_path(&db.conn, owner, &huge, &Reach::Unconfined)
            .unwrap_err();
        assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    }

    let over = padded(b"%PDF-1.4 receipt", MAX_DOCUMENT_BYTES + 1);
    let err = document_ops::add_document(&db.conn, owner, &over, "over.pdf").unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(count(&db, "document_attachments"), 2);
}

// --- A record's photos and documents, at most 1 GiB together --------------------

/// Stores a document of `size` zero bytes for `owner`, as SQLite makes it,
/// so a record nears its total without the test holding the bytes.
fn store_zero_document(db: &TestDb, owner: RecordRef, size: u64) {
    let (firearm_id, accessory_id) = owner.owner_columns();
    db.conn
        .execute(
            "INSERT INTO document_attachments
                (uid, firearm_id, accessory_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?1, ?2, ?3, zeroblob(?4), 'stored.pdf', 'application/pdf', datetime('now'))",
            rusqlite::params![support::uid(), firearm_id, accessory_id, size as i64],
        )
        .unwrap();
}

#[test]
fn a_record_takes_attachments_up_to_1_gib_together_and_refuses_one_past_it() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "TS-1");
    let other = new_firearm(&db, "TS-2");
    let photo = sample_png_bytes();
    let photo_size = photo.len() as u64;
    // Room left for the photo and 100 bytes more, in documents of the
    // largest size, since a connection reads no longer value
    // (`db::MAX_VALUE_BYTES`).
    let mut filler = MAX_ATTACHMENT_BYTES_PER_RECORD - photo_size - 100;
    let mut stored = 0;
    while filler > 0 {
        let size = filler.min(MAX_DOCUMENT_BYTES);
        store_zero_document(&db, owner, size);
        filler -= size;
        stored += 1;
    }

    // Photos count toward the same total as documents.
    photo_ops::add_photo(&db.conn, owner, &photo, "a.png").unwrap();

    // 101 bytes is one past what's left; 99 is just under.
    let err = document_ops::add_document(&db.conn, owner, &[b'a'; 101], "over.txt")
        .expect_err("a document past the record's total is refused");
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(err.message, "This firearm's photos and documents can total at most 1 GiB.");
    assert_eq!(err.details.as_deref(), Some(&json!({ "limit": MAX_ATTACHMENT_BYTES_PER_RECORD })));
    document_ops::add_document(&db.conn, owner, &[b'a'; 99], "under.txt").unwrap();

    // One byte left: two is refused, from a file too, and one fills it exactly.
    let dir = tempfile::tempdir().unwrap();
    let two = dir.path().join("two.txt");
    std::fs::write(&two, b"ab").unwrap();
    let err = document_ops::add_document_from_path(&db.conn, owner, &two, &Reach::Unconfined)
        .unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    document_ops::add_document(&db.conn, owner, b"a", "at.txt").unwrap();

    // Full: a photo is refused as a document is, and nothing is stored.
    let err = photo_ops::add_photo(&db.conn, owner, &photo, "b.png").unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    let path = dir.path().join("b.png");
    std::fs::write(&path, &photo).unwrap();
    let err =
        photo_ops::add_photo_from_path(&db.conn, owner, &path, &Reach::Unconfined).unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(count(&db, "photos"), 1);
    assert_eq!(count(&db, "document_attachments"), stored + 2);

    // The total is each record's own.
    photo_ops::add_photo(&db.conn, other, &photo, "c.png").unwrap();
}

#[test]
fn what_a_record_already_holds_past_a_limit_stays_and_still_opens() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "TS-3");
    // A document over 30 MiB, as a database made before the limit holds it.
    let big = padded(b"%PDF-1.4 old scan", MAX_DOCUMENT_BYTES + 1);
    let (firearm_id, _) = owner.owner_columns();
    db.conn
        .execute(
            "INSERT INTO document_attachments
                (uid, firearm_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?1, ?2, ?3, 'old.pdf', 'application/pdf', datetime('now'))",
            rusqlite::params![support::uid(), firearm_id, big],
        )
        .unwrap();
    let id = db.conn.last_insert_rowid();

    let stored = document_ops::get_document(&db.conn, id).unwrap();
    assert_eq!(stored.file_bytes.len() as u64, MAX_DOCUMENT_BYTES + 1);
    assert_eq!(document_ops::list_documents(&db.conn, owner).unwrap().len(), 1);
    // The record still takes a small one.
    document_ops::add_document(&db.conn, owner, b"%PDF-1.4 receipt", "new.pdf").unwrap();
}

/// A photo and a document longer than any connection reads (`db::MAX_VALUE_BYTES`,
/// 31 MiB), as a database made before the limits can hold (001 FR-007 and FR-010,
/// amended 2026-11-21): the record still lists all its photos and documents, the
/// photo's thumbnail still shows, both can be deleted, and only opening one of the
/// two fails, with `ATTACHMENT_TOO_LARGE`.
#[test]
fn an_attachment_past_what_a_connection_reads_still_lists_and_only_it_fails_to_open() {
    use rusqlite::limits::Limit;

    let db = TestDb::new();
    let owner = new_firearm(&db, "TS-4");
    let (firearm_id, _) = owner.owner_columns();
    let past = i64::from(db::MAX_VALUE_BYTES) + 1;
    // Stored as a connection without the limit, as before 2026-11-21, stores it.
    db.conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_000_000_000).unwrap();
    db.conn
        .execute(
            "INSERT INTO document_attachments
                (uid, firearm_id, file_bytes, original_filename, mime_type, created_at)
             VALUES (?1, ?2, zeroblob(?3), 'old scan.pdf', 'application/pdf', datetime('now'))",
            rusqlite::params![support::uid(), firearm_id, past],
        )
        .unwrap();
    let big_document = db.conn.last_insert_rowid();
    let thumbnail = document_ops::add_document(&db.conn, owner, b"%PDF-1.4 receipt", "new.pdf")
        .map(|_| photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "new.png").unwrap())
        .unwrap()
        .thumbnail_bytes;
    db.conn
        .execute(
            "INSERT INTO photos
                (uid, firearm_id, original_bytes, original_filename, mime_type, thumbnail_bytes,
                 sort_order, created_at)
             VALUES (?1, ?2, zeroblob(?3), 'old.png', 'image/png', ?4, 1, datetime('now'))",
            rusqlite::params![support::uid(), firearm_id, past, thumbnail],
        )
        .unwrap();
    let big_photo = db.conn.last_insert_rowid();
    db.conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, db::MAX_VALUE_BYTES).unwrap();

    let documents = document_ops::list_documents(&db.conn, owner).unwrap();
    assert_eq!(
        documents.iter().map(|d| d.original_filename.as_str()).collect::<Vec<_>>(),
        ["old scan.pdf", "new.pdf"]
    );
    let photos = photo_ops::list_photos(&db.conn, owner).unwrap();
    assert_eq!(photos.len(), 2);
    assert_eq!(
        photo_ops::get_photo_summary(&db.conn, big_photo).unwrap().thumbnail_bytes,
        thumbnail
    );

    let limit = json!({ "limit": db::MAX_VALUE_BYTES });
    let err = document_ops::get_document(&db.conn, big_document).unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(
        err.message,
        "This document is too large to open. HoploDex opens one of at most 31 MiB."
    );
    assert_eq!(err.details.as_deref(), Some(&limit));
    let err = photo_ops::get_photo(&db.conn, big_photo).unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(
        err.message,
        "This photo is too large to open. HoploDex opens one of at most 31 MiB."
    );
    // The others open.
    document_ops::get_document(&db.conn, documents[1].id).unwrap();
    photo_ops::get_photo(&db.conn, photos[0].id).unwrap();

    // An export holding the photo fails as a whole, and leaves nothing.
    let dest = tempfile::tempdir().unwrap();
    let records = export_ops::export_records(&db.conn, "all", None).unwrap();
    let err = export_ops::export_collection(
        &db.conn,
        dest.path(),
        "export",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(
        err.message,
        "old.png on Glock 19 is too large to export. HoploDex exports photos of at most 31 MiB."
    );
    assert_eq!(err.details.as_deref(), Some(&limit));
    assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);

    // And so does one holding the document (025 FR-007).
    photo_ops::delete_photo(&db.conn, big_photo, true).unwrap();
    let err = export_ops::export_collection(
        &db.conn,
        dest.path(),
        "export",
        SpreadsheetFormat::Csv,
        &records,
        &mut |_, _| {},
        &Reach::Unconfined,
    )
    .unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(
        err.message,
        "old scan.pdf on Glock 19 is too large to export. HoploDex exports documents of at most \
         31 MiB."
    );
    assert_eq!(err.details.as_deref(), Some(&limit));
    assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);

    document_ops::delete_document(&db.conn, big_document, true).unwrap();
    assert_eq!(count(&db, "document_attachments"), 1);
    assert_eq!(count(&db, "photos"), 1);
}

/// A database from elsewhere whose `document_attachments` is a view that makes
/// a document's bytes with `zeroblob(...)`, the review's lead for alert #108.
/// Reopened, it is refused as damaged before any table is read
/// (`db::check_schema`). On a connection that already holds it, HoploDex still
/// lists the document from its metadata and refuses to read its 900 MB with
/// `ATTACHMENT_TOO_LARGE` (`db::MAX_VALUE_BYTES`), where a connection without
/// the limit would make all of it.
#[test]
fn a_crafted_view_of_a_huge_zeroblob_is_refused_at_open_and_never_made() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "TS-5");
    let firearm_id = owner.owner_columns().0.unwrap();
    db.conn
        .execute_batch(&format!(
            "DROP TABLE document_attachments;
             CREATE VIEW document_attachments AS
                 SELECT 1 AS id, 'crafted' AS uid, {firearm_id} AS firearm_id,
                        NULL AS accessory_id, NULL AS policy_id, zeroblob(900000000) AS file_bytes,
                        'crafted.pdf' AS original_filename, 'application/pdf' AS mime_type,
                        '2026-01-01T00:00:00Z' AS created_at;"
        ))
        .unwrap();

    let documents = document_ops::list_documents(&db.conn, owner).unwrap();
    assert_eq!(
        documents.iter().map(|d| d.original_filename.as_str()).collect::<Vec<_>>(),
        ["crafted.pdf"]
    );
    let err = document_ops::get_document(&db.conn, documents[0].id).unwrap_err();
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");

    let path = db.path();
    let (conn, _dir) = db.into_parts();
    drop(conn);
    let reopened =
        db::open_database(&path, &support::passphrase(), &support::test_machine(), false);
    assert!(matches!(reopened, Err(db::OpenError::Damaged)), "{reopened:?}");
}

// --- A type judged by its name and first bytes ---------------------------------

#[test]
fn a_document_whose_first_bytes_are_not_its_type_is_refused_and_nothing_is_stored() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "HS-1");
    let dir = tempfile::tempdir().unwrap();

    // A real Word document with bytes before its first entry: the whole-file
    // check finds the package, but a `.docx` must begin as one.
    let mut prefixed = b"not a zip header".to_vec();
    prefixed.extend(document_fixture("sample.docx"));
    let path = dir.path().join("prefixed.docx");
    std::fs::write(&path, &prefixed).unwrap();
    let err = document_ops::add_document_from_path(&db.conn, owner, &path, &Reach::Unconfined)
        .expect_err("a .docx that doesn't begin as a ZIP is refused");
    assert_eq!(err.code, "DOCUMENT_CONTENT_MISMATCH");
    let err = document_ops::add_document(&db.conn, owner, &prefixed, "prefixed.docx").unwrap_err();
    assert_eq!(err.code, "DOCUMENT_CONTENT_MISMATCH");

    // A `.pdf` that begins as a compound file.
    let mut ole = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    ole.resize(4096, 0);
    let path = sparse_file(dir.path(), "scan.pdf", &ole, MAX_DOCUMENT_BYTES);
    let err = document_ops::add_document_from_path(&db.conn, owner, &path, &Reach::Unconfined)
        .unwrap_err();
    assert_eq!(err.code, "DOCUMENT_CONTENT_MISMATCH");
    assert_eq!(count(&db, "document_attachments"), 0);

    // The unprefixed document is attached.
    let path = dir.path().join("plain.docx");
    std::fs::write(&path, document_fixture("sample.docx")).unwrap();
    document_ops::add_document_from_path(&db.conn, owner, &path, &Reach::Unconfined).unwrap();
}

#[test]
fn a_photo_takes_the_type_its_first_bytes_show_and_a_non_photo_is_refused() {
    let db = TestDb::new();
    let owner = new_firearm(&db, "HS-2");
    let dir = tempfile::tempdir().unwrap();

    // A PNG named as a JPEG is a PNG, dropped or sent.
    let path = dir.path().join("holster.jpg");
    std::fs::write(&path, sample_png_bytes()).unwrap();
    let dropped =
        photo_ops::add_photo_from_path(&db.conn, owner, &path, &Reach::Unconfined).unwrap();
    assert_eq!(dropped.mime_type, "image/png");
    assert_eq!(dropped.original_filename, "holster.jpg");
    let sent = photo_ops::add_photo(&db.conn, owner, &sample_png_bytes(), "holster.jpg").unwrap();
    assert_eq!(sent.mime_type, "image/png");

    // A PDF under a photo's name is refused, and nothing is stored.
    let path = dir.path().join("photo.jpg");
    std::fs::write(&path, b"%PDF-1.4 a receipt").unwrap();
    let err =
        photo_ops::add_photo_from_path(&db.conn, owner, &path, &Reach::Unconfined).unwrap_err();
    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(err.message, "photo.jpg isn't a JPEG or PNG photo.");
    let err =
        photo_ops::add_photo(&db.conn, owner, b"%PDF-1.4 a receipt", "photo.png").unwrap_err();
    assert_eq!(err.message, "photo.png isn't a JPEG or PNG photo.");
    assert_eq!(count(&db, "photos"), 2);
}

/// 019 US1-8, 019 research.md §3: a policy's documents can total 1 GiB, as a
/// record's photos and documents can; a policy has no photos, so the message
/// names only documents.
#[test]
fn a_policy_takes_documents_up_to_1_gib_and_refuses_one_past_it() {
    use hoplodex_lib::commands::insurance::ops as insurance_ops;
    use hoplodex_lib::models::record::DocumentOwner;

    let db = TestDb::new();
    let input = support::policy("Rider", "2001-01-01", "2098-01-01", None);
    let policy_id = insurance_ops::create_policy(&db.conn, &input).unwrap().id;
    let owner = DocumentOwner::Policy(policy_id);
    let mut filler = MAX_ATTACHMENT_BYTES_PER_RECORD - 100;
    while filler > 0 {
        let size = filler.min(MAX_DOCUMENT_BYTES);
        db.conn
            .execute(
                "INSERT INTO document_attachments
                    (uid, policy_id, file_bytes, original_filename, mime_type, created_at)
                 VALUES (?1, ?2, zeroblob(?3), 'stored.pdf', 'application/pdf', datetime('now'))",
                rusqlite::params![support::uid(), policy_id, size as i64],
            )
            .unwrap();
        filler -= size;
    }

    let err = document_ops::add_document(&db.conn, owner, &[b'a'; 101], "over.txt")
        .expect_err("a document past the policy's total is refused");
    assert_eq!(err.code, "ATTACHMENT_TOO_LARGE");
    assert_eq!(err.message, "This policy's documents can total at most 1 GiB.");
    assert_eq!(err.details.as_deref(), Some(&json!({ "limit": MAX_ATTACHMENT_BYTES_PER_RECORD })));
    document_ops::add_document(&db.conn, owner, &[b'a'; 100], "at.txt").unwrap();
}
