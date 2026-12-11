//! Constitution V: deleting a firearm, photo or document must actually remove
//! its content, not just hide it. SQLite normally leaves deleted content in
//! the file (in place on its page, then on the free list); with the database
//! encrypted that is still recoverable by anyone holding the key, so deletion
//! zeroes freed pages (`secure_delete`) and vacuums the file back down.
//!
//! Run against a real temporary SQLCipher database — no mocks.

use crate::support;

use std::path::Path;

use hoplodex_lib::commands::accessories::ops as accessory_ops;
use hoplodex_lib::commands::documents::ops as document_ops;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::photos::ops as photo_ops;
use hoplodex_lib::models::record::RecordRef;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use support::{TestDb, firearm, sample_png_bytes};

const MARKER: &[u8] = b"HOPLODEX-WIPE-ME-0123456789ABCDEF";
/// Big enough to span many pages, so a leak can't hide in one.
const REPEATS: usize = 8_000;

fn marker_blob() -> Vec<u8> {
    MARKER.repeat(REPEATS)
}

/// The marker as a document: `add_document` keeps only what passes the
/// content check (007 FR-016), and a PDF's signature may be followed by anything.
fn marker_document() -> Vec<u8> {
    let mut bytes = b"%PDF-1.4\n".to_vec();
    bytes.extend(marker_blob());
    bytes
}

/// A real PNG (so the thumbnail generator accepts it) with the marker
/// appended after its final chunk, where decoders ignore it.
fn marker_png() -> Vec<u8> {
    let bytes = sample_png_bytes();
    // A private chunk before IEND (the last 12 bytes): what follows a
    // picture's end is not stored (040 FR-010).
    let body = [b"maRk".as_slice(), &marker_blob()].concat();
    let mut crc = u32::MAX;
    for &byte in &body {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(crc & 1));
        }
    }
    let end = bytes.len() - 12;
    [
        &bytes[..end],
        &(body.len() as u32 - 4).to_be_bytes(),
        &body,
        &(!crc).to_be_bytes(),
        &bytes[end..],
    ]
    .concat()
}

fn count_marker(bytes: &[u8]) -> usize {
    bytes.windows(MARKER.len()).filter(|window| *window == MARKER).count()
}

/// Everything the database holds, decrypted, as a plaintext file's bytes.
fn decrypted_export(conn: &Connection, dir: &Path) -> Vec<u8> {
    let path = dir.join("decrypted-export.db");
    let _ = std::fs::remove_file(&path);
    conn.execute("ATTACH DATABASE ?1 AS export KEY ''", [path.to_str().unwrap()]).unwrap();
    conn.query_row("SELECT sqlcipher_export('export')", [], |_| Ok(())).unwrap();
    conn.execute("DETACH DATABASE export", []).unwrap();
    std::fs::read(path).unwrap()
}

fn file_size(conn: &Connection) -> u64 {
    std::fs::metadata(conn.path().unwrap()).unwrap().len()
}

fn freelist_count(conn: &Connection) -> i64 {
    conn.query_row("PRAGMA freelist_count", [], |row| row.get(0)).unwrap()
}

/// Asserts the deleted marker is gone from the decrypted contents, that no
/// free pages remain to hold a remnant, and that the file gave the space
/// back.
fn assert_wiped(conn: &Connection, size_before_delete: u64, scratch: &Path) {
    assert_eq!(
        count_marker(&decrypted_export(conn, scratch)),
        0,
        "deleted content is still in the database"
    );
    assert_eq!(freelist_count(conn), 0, "freed pages were left in the file");
    let size_after = file_size(conn);
    let blob = (MARKER.len() * REPEATS) as u64;
    assert!(
        size_after + blob / 2 < size_before_delete,
        "the file kept the freed space: {size_before_delete} bytes before, {size_after} after"
    );
}

#[test]
fn the_search_can_see_the_marker_while_it_is_stored() {
    // Guards the other tests: a search that finds nothing proves nothing
    // unless it finds the marker when it is there.
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-0"), false, None).unwrap();
    document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        &marker_document(),
        "receipt.pdf",
    )
    .unwrap();

    // Markers that straddle a page boundary are split, so expect most, not all.
    assert!(count_marker(&decrypted_export(&db.conn, scratch.path())) > REPEATS / 2);
}

#[test]
fn every_connection_zeroes_deleted_content() {
    let db = TestDb::new();
    let mode: i64 = db.conn.query_row("PRAGMA secure_delete", [], |row| row.get(0)).unwrap();
    assert_eq!(mode, 1, "PRAGMA secure_delete must be ON right after the key is applied");
}

#[test]
fn deleting_a_document_wipes_its_bytes_and_returns_the_space() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-1"), false, None).unwrap();
    let document = document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        &marker_document(),
        "receipt.pdf",
    )
    .unwrap();
    let size_before = file_size(&db.conn);

    document_ops::delete_document(&db.conn, document.id, true).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
}

#[test]
fn deleting_a_photo_wipes_its_bytes_and_returns_the_space() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-2"), false, None).unwrap();
    let photo =
        photo_ops::add_photo(&db.conn, RecordRef::Firearm(created.id), &marker_png(), "range.png")
            .unwrap();
    let size_before = file_size(&db.conn);

    photo_ops::delete_photo(&db.conn, photo.id, true).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
}

#[test]
fn deleting_a_firearm_wipes_its_photos_and_documents_too() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-3"), false, None).unwrap();
    photo_ops::add_photo(&db.conn, RecordRef::Firearm(created.id), &marker_png(), "range.png")
        .unwrap();
    document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        &marker_document(),
        "receipt.pdf",
    )
    .unwrap();
    let size_before = file_size(&db.conn);

    firearm_ops::delete_firearm(&db.conn, created.id, true).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
}

/// 004 SC-005 / research.md §14: a custom
/// cartridge used by one firearm is gone from the file, its index entry
/// included, once that firearm is deleted.
#[test]
fn deleting_a_firearm_wipes_its_custom_cartridge() {
    const CARTRIDGE: &str = "Zyxwv Wildcat Special";
    // The index is a trigram one: it stores the lowercased three-character
    // pieces of a value, never the whole word (0002_fts5.sql).
    const INDEX_TOKENS: [&str; 3] = ["zyx", "yxw", "xwv"];
    let contains = |haystack: &[u8], needle: &str| {
        haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
    };
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created = firearm_ops::create_firearm(
        &db.conn,
        &hoplodex_lib::models::firearm::FirearmInput {
            cartridge: Some(CARTRIDGE.into()),
            caliber: ".30".into(),
            ..firearm("Glock", "19", "W-6")
        },
        false,
        None,
    )
    .unwrap();
    firearm_ops::create_firearm(&db.conn, &firearm("Ruger", "LCP", "W-7"), false, None).unwrap();
    // Guard: the search sees the text and its index tokens while stored.
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(contains(&before, CARTRIDGE));
    for token in INDEX_TOKENS {
        assert!(contains(&before, token), "the full-text index holds {token:?}");
    }

    firearm_ops::delete_firearm(&db.conn, created.id, true).unwrap();

    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, CARTRIDGE), "the cartridge is still in the database");
    assert!(!contains(&after, "Zyxwv"), "a remnant was left");
    for token in INDEX_TOKENS {
        assert!(!contains(&after, token), "the index kept {token:?}");
    }
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

/// 027 FR-008, constitution V: an Acquired from value used by one record of
/// each kind is gone from the file, both rebuilt indexes and both new column
/// indexes included, once they are deleted.
#[test]
fn deleting_records_wipes_their_acquired_from() {
    const SOURCE: &str = "Qzvkj Outfitters";
    const INDEX_TOKENS: [&str; 3] = ["qzv", "zvk", "vkj"];
    let contains = |haystack: &[u8], needle: &str| {
        haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
    };
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let gun = firearm_ops::create_firearm(
        &db.conn,
        &hoplodex_lib::models::firearm::FirearmInput {
            acquisition_source: Some(SOURCE.into()),
            ..firearm("Glock", "19", "W-8")
        },
        false,
        None,
    )
    .unwrap();
    let part = accessory_ops::create_accessory(
        &db.conn,
        &serde_json::from_value(json!({
            "accessoryKindId": 1, "make": "Make", "model": "Model", "status": "active",
            "acquisitionSource": SOURCE
        }))
        .unwrap(),
        None,
    )
    .unwrap();
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(contains(&before, SOURCE));
    for token in INDEX_TOKENS {
        assert!(contains(&before, token), "the full-text indexes hold {token:?}");
    }

    firearm_ops::delete_firearm(&db.conn, gun.id, true).unwrap();
    accessory_ops::delete_accessory(&db.conn, part.id, true).unwrap();

    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, SOURCE), "Acquired from is still in the database");
    assert!(!contains(&after, "Qzvkj"), "a remnant was left");
    for token in INDEX_TOKENS {
        assert!(!contains(&after, token), "an index kept {token:?}");
    }
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

/// 005 SC-007, constitution V: a "Registered to"
/// value and a form used by one firearm are gone from the file, the index
/// included, once it is deleted.
#[test]
fn deleting_a_firearm_wipes_its_registration_details() {
    const OWNER: &str = "Zqxjv Holdings";
    const FORM: &str = "Vkbnq Form";
    const INDEX_TOKENS: [&str; 6] = ["zqx", "qxj", "xjv", "vkb", "kbn", "bnq"];
    let contains = |haystack: &[u8], needle: &str| {
        haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
    };
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created = firearm_ops::create_firearm(
        &db.conn,
        &hoplodex_lib::models::firearm::FirearmInput {
            registration_class_id: Some(1),
            registration_form: Some(FORM.into()),
            registered_to: Some(OWNER.into()),
            ..firearm("Glock", "19", "W-8")
        },
        false,
        None,
    )
    .unwrap();
    firearm_ops::create_firearm(&db.conn, &firearm("Ruger", "LCP", "W-9"), false, None).unwrap();
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(contains(&before, OWNER));
    assert!(contains(&before, FORM));

    firearm_ops::delete_firearm(&db.conn, created.id, true).unwrap();

    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, OWNER), "Registered to is still in the database");
    assert!(!contains(&after, FORM), "the form is still in the database");
    for token in INDEX_TOKENS {
        assert!(!contains(&after, token), "the index kept {token:?}");
    }
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

#[test]
fn deleting_one_attachment_leaves_the_others_intact() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-4"), false, None).unwrap();
    let keep = document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        &marker_document(),
        "keep.pdf",
    )
    .unwrap();
    let doomed = document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        b"%PDF-1.4 to be deleted",
        "gone.pdf",
    )
    .unwrap();

    document_ops::delete_document(&db.conn, doomed.id, true).unwrap();

    let kept = document_ops::get_document(&db.conn, keep.id).unwrap();
    assert_eq!(kept.file_bytes, marker_document(), "the vacuum must not disturb what stays");
}

#[test]
fn an_unconfirmed_delete_changes_nothing() {
    let db = TestDb::new();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-5"), false, None).unwrap();
    let document = document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        &marker_document(),
        "receipt.pdf",
    )
    .unwrap();

    assert!(document_ops::delete_document(&db.conn, document.id, false).is_err());
    assert!(document_ops::get_document(&db.conn, document.id).is_ok());
}

// --- Accessories (006 SC-006, constitution V) ---------------------------------
//
// The database file is encrypted, so the bytes are looked for in its decrypted
// contents (`decrypted_export`), exactly as for a firearm: a search of the
// encrypted file itself could never find plaintext, deleted or not.
// Accessory inputs are built from the IPC shape (`AccessoryInput`'s camelCase
// JSON), so these tests do not depend on how the struct is spelled.

fn parse<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).expect("the JSON must fit the type")
}

fn create_accessory(db: &TestDb, make: &str, serial: &str, notes: &str) -> i64 {
    let input = json!({
        "accessoryKindId": 1,
        "make": make,
        "model": "Wipe model",
        "serialNumber": serial,
        "notes": notes,
        "status": "active",
    });
    accessory_ops::create_accessory(&db.conn, &parse(input), None).unwrap().id
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
}

fn row_count(db: &TestDb, table: &str) -> i64 {
    db.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
}

/// 006 SC-006: a deleted accessory's serial number, notes, photo and document are
/// gone from the file, the full-text index included, and the space comes back.
#[test]
fn deleting_an_accessory_wipes_its_serial_number_notes_photo_and_document() {
    const SERIAL: &str = "Qzxjv-7731";
    const NOTES: &str = "Wvkbnq remembered purchase";
    // The index is a trigram one: it stores the lowercased three-character
    // pieces of a value, never the whole word (0002_fts5.sql).
    // (The first piece of each value, "qzx" and "wvk", is not kept as plain
    // bytes in the index's pages, so the guard uses the inner ones.)
    const INDEX_TOKENS: [&str; 5] = ["zxj", "xjv", "vkb", "kbn", "bnq"];
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let doomed = create_accessory(&db, "Leupold", SERIAL, NOTES);
    let kept = create_accessory(&db, "Aimpoint", "KEEP-1", "kept notes");
    let owner = RecordRef::Accessory(doomed);
    photo_ops::add_photo(&db.conn, owner, &marker_png(), "scope.png").unwrap();
    document_ops::add_document(&db.conn, owner, &marker_document(), "warranty.pdf").unwrap();
    // Guard: the search sees every one of them while stored.
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(contains(&before, SERIAL));
    assert!(contains(&before, NOTES));
    assert!(count_marker(&before) > REPEATS, "the photo's and the document's markers");
    for token in INDEX_TOKENS {
        assert!(contains(&before, token), "the full-text index holds {token:?}");
    }
    let size_before = file_size(&db.conn);

    accessory_ops::delete_accessory(&db.conn, doomed, true).unwrap();

    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, SERIAL), "the serial number is still in the database");
    assert!(!contains(&after, "Qzxjv"), "a remnant of the serial number was left");
    assert!(!contains(&after, NOTES), "the notes are still in the database");
    assert!(!contains(&after, "Wvkbnq"), "a remnant of the notes was left");
    assert_eq!(count_marker(&after), 0, "the photo or the document is still in the database");
    for token in INDEX_TOKENS {
        assert!(!contains(&after, token), "the index kept {token:?}");
    }
    assert_eq!(row_count(&db, "photos"), 0, "the photo row is gone");
    assert_eq!(row_count(&db, "document_attachments"), 0, "the document row is gone");
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
    let blob = (MARKER.len() * REPEATS) as u64;
    assert!(
        file_size(&db.conn) + blob < size_before,
        "the file kept the freed space of the photo and the document"
    );
    assert!(contains(&after, "KEEP-1"), "the other accessory is untouched");
    assert!(accessory_ops::get_accessory(&db.conn, kept).is_ok());
}

#[test]
fn deleting_an_accessorys_document_wipes_its_bytes_and_returns_the_space() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let id = create_accessory(&db, "Leupold", "W-A1", "notes");
    let document = document_ops::add_document(
        &db.conn,
        RecordRef::Accessory(id),
        &marker_document(),
        "warranty.pdf",
    )
    .unwrap();
    let size_before = file_size(&db.conn);

    document_ops::delete_document(&db.conn, document.id, true).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
}

#[test]
fn deleting_an_accessorys_photo_wipes_its_bytes_and_returns_the_space() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let id = create_accessory(&db, "Leupold", "W-A2", "notes");
    let photo =
        photo_ops::add_photo(&db.conn, RecordRef::Accessory(id), &marker_png(), "scope.png")
            .unwrap();
    let size_before = file_size(&db.conn);

    photo_ops::delete_photo(&db.conn, photo.id, true).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
}

/// 006 SC-006 with mounts (006 FR-015): a deleted accessory that carried records
/// leaves no `mounts` row, its unique values are gone from the file, and
/// the records that were on it are still there, unmounted.
#[test]
fn deleting_an_accessory_host_unmounts_what_was_on_it_and_wipes_its_values() {
    const SERIAL: &str = "Qzhost-5519";
    const NOTES: &str = "Xvhost remembered purchase";
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let host = create_accessory(&db, "Pelican", SERIAL, NOTES);
    let optic = create_accessory(&db, "Leupold", "ON-1", "rides on the host");
    let rifle =
        firearm_ops::create_firearm(&db.conn, &firearm("Ruger", "Precision", "R-1"), false, None)
            .unwrap()
            .id;
    let doomed = RecordRef::Accessory(host);
    for item in [RecordRef::Accessory(optic), RecordRef::Firearm(rifle)] {
        let input = json!({ "item": item, "host": doomed });
        hoplodex_lib::commands::mounts::ops::mount_record(&db.conn, &parse(input)).unwrap();
    }
    assert_eq!(row_count(&db, "mounts"), 2);
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(contains(&before, SERIAL));
    assert!(contains(&before, NOTES));

    accessory_ops::delete_accessory(&db.conn, host, true).unwrap();

    assert_eq!(row_count(&db, "mounts"), 0, "no mount names the deleted host");
    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, SERIAL), "the serial number is still in the database");
    assert!(!contains(&after, "Qzhost"), "a remnant of the serial number was left");
    assert!(!contains(&after, NOTES), "the notes are still in the database");
    assert!(!contains(&after, "Xvhost"), "a remnant of the notes was left");
    assert!(contains(&after, "ON-1"), "the record that was on it is untouched");
    assert!(contains(&after, "rides on the host"));
    assert!(contains(&after, "R-1"));
    let shown =
        serde_json::to_value(accessory_ops::get_accessory(&db.conn, optic).unwrap()).unwrap();
    assert_eq!(shown["status"], "active");
    assert_eq!(shown["mountedOn"], Value::Null);
    let rifle_shown =
        serde_json::to_value(firearm_ops::get_firearm_detail(&db.conn, rifle).unwrap()).unwrap();
    assert_eq!(rifle_shown["status"], "active");
    assert_eq!(rifle_shown["mountedOn"], Value::Null);
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

// --- Whole files: databases and backups (003 research.md §12) ---------------

mod whole_files {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    use hoplodex_lib::services::secure_delete::{self, WipeControl, Wiped, testing};
    use tempfile::TempDir;

    const MIB: u64 = 1 << 20;

    /// A file of `len` non-zero bytes, and a handle on the same data that
    /// outlives the deletion, so the test can see what was left in it. (Not a
    /// second hard link: a file with other names is only unlinked, never
    /// overwritten, #63.)
    fn file_with_witness(dir: &TempDir, len: u64) -> (PathBuf, fs::File) {
        let path = dir.path().join("Backup.hoplodex");
        fs::write(&path, vec![0xA5u8; len as usize]).unwrap();
        let witness = fs::File::open(&path).unwrap();
        (path, witness)
    }

    /// What the witness handle still holds.
    fn left_in(mut witness: &fs::File) -> Vec<u8> {
        use std::io::{Read, Seek, SeekFrom};
        let mut bytes = Vec::new();
        witness.seek(SeekFrom::Start(0)).unwrap();
        witness.read_to_end(&mut bytes).unwrap();
        bytes
    }

    fn delete_with_progress(path: &Path) -> (std::io::Result<Wiped>, Vec<(u64, u64)>) {
        let mut reported = Vec::new();
        let mut progress = |done: u64, total: u64| reported.push((done, total));
        let result = secure_delete::secure_delete_whole_file(
            path,
            WipeControl { progress: Some(&mut progress), cancel: None },
        );
        (result, reported)
    }

    #[test]
    fn a_large_file_is_overwritten_in_one_mebibyte_chunks_with_progress() {
        let dir = TempDir::new().unwrap();
        let len = 2 * MIB + MIB / 2;
        let (path, witness) = file_with_witness(&dir, len);

        let (result, reported) = delete_with_progress(&path);

        assert!(matches!(result, Ok(Wiped::Deleted)), "{result:?}");
        assert!(!path.exists());
        assert_eq!(reported, vec![(MIB, len), (2 * MIB, len), (len, len)]);
        assert!(left_in(&witness).iter().all(|b| *b == 0), "the data was overwritten");
    }

    #[test]
    fn a_small_file_keeps_the_small_chunks() {
        let dir = TempDir::new().unwrap();
        let len = 200 * 1024;
        let (path, _witness) = file_with_witness(&dir, len);

        let (_, reported) = delete_with_progress(&path);

        let steps: Vec<u64> = reported.iter().map(|(done, _)| *done).collect();
        assert_eq!(steps, vec![64 * 1024, 128 * 1024, 192 * 1024, len]);
    }

    #[test]
    fn a_failed_discard_step_is_ignored() {
        let dir = TempDir::new().unwrap();
        let (path, witness) = file_with_witness(&dir, 3 * MIB);
        let _refused = testing::fail_discard();

        let (result, _) = delete_with_progress(&path);

        assert!(matches!(result, Ok(Wiped::Deleted)), "{result:?}");
        assert!(!path.exists());
        assert!(left_in(&witness).iter().all(|b| *b == 0));
    }

    #[test]
    fn a_stopped_overwrite_still_removes_the_file() {
        let dir = TempDir::new().unwrap();
        let (path, witness) = file_with_witness(&dir, 3 * MIB);
        let mut chunks = 0;
        let mut progress = |_: u64, _: u64| chunks += 1;
        // Asked before each chunk: go on once, then stop.
        let asked = std::cell::Cell::new(0);
        let stop_after_one = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };

        let result = secure_delete::secure_delete_whole_file(
            &path,
            WipeControl { progress: Some(&mut progress), cancel: Some(&stop_after_one) },
        );

        assert!(matches!(result, Ok(Wiped::Stopped)), "{result:?}");
        assert!(!path.exists(), "nothing half overwritten is left to look like a backup");
        assert_eq!(chunks, 1);
        let left = left_in(&witness);
        assert!(left[..MIB as usize].iter().all(|b| *b == 0));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_overwritten_is_left_alone_and_reported() {
        let dir = TempDir::new().unwrap();
        let (path, _witness) = file_with_witness(&dir, MIB);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();

        let (result, _) = delete_with_progress(&path);

        assert!(result.is_err());
        assert!(path.exists(), "unlinking it would leave its data unwiped");
    }
}

// --- Document names (007 T028, research.md §19) -------------------------------
//
// A document's filename is also kept in `document_names_fts`, a trigram index
// (0002_fts5.sql): the whole name in `document_attachments`, its lowercased
// three-character pieces in the index. Both must be gone after a delete,
// including from the index's own segments, so the bytes are looked for in the
// database's decrypted contents, as for every other test here (the encrypted
// file itself can't hold plaintext, deleted or not).

const DOCUMENT_NAME: &str = "Zqkvw-Xjhgf statement.pdf";
/// The index's pieces of that name, leaving out the first, which the index
/// does not keep as plain bytes.
const DOCUMENT_NAME_TOKENS: [&str; 5] = ["qkv", "kvw", "xjh", "jhg", "hgf"];

fn assert_no_document_name(bytes: &[u8]) {
    assert!(!contains(bytes, DOCUMENT_NAME), "the filename is still in the database");
    assert!(!contains(bytes, "Zqkvw"), "a remnant of the filename was left");
    for token in DOCUMENT_NAME_TOKENS {
        assert!(!contains(bytes, token), "the index kept {token:?}");
    }
}

fn assert_document_name_stored(bytes: &[u8]) {
    assert!(contains(bytes, DOCUMENT_NAME), "the search can't see the filename");
    for token in DOCUMENT_NAME_TOKENS {
        assert!(contains(bytes, token), "the full-text index holds {token:?}");
    }
}

#[test]
fn deleting_a_document_wipes_its_filename_from_the_table_and_the_index() {
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let created =
        firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-N1"), false, None)
            .unwrap();
    firearm_ops::create_firearm(&db.conn, &firearm("Ruger", "LCP", "W-N2"), false, None).unwrap();
    let document = document_ops::add_document(
        &db.conn,
        RecordRef::Firearm(created.id),
        b"%PDF-1.4\n%%EOF\n",
        DOCUMENT_NAME,
    )
    .unwrap();
    assert_document_name_stored(&decrypted_export(&db.conn, scratch.path()));

    document_ops::delete_document(&db.conn, document.id, true).unwrap();

    assert_no_document_name(&decrypted_export(&db.conn, scratch.path()));
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

#[test]
fn deleting_the_record_that_owned_a_document_wipes_its_filename_too() {
    for owner_is_firearm in [true, false] {
        let db = TestDb::new();
        let scratch = tempfile::TempDir::new().unwrap();
        let owner = if owner_is_firearm {
            let id =
                firearm_ops::create_firearm(&db.conn, &firearm("Glock", "19", "W-N3"), false, None)
                    .unwrap()
                    .id;
            RecordRef::Firearm(id)
        } else {
            RecordRef::Accessory(create_accessory(&db, "Leupold", "W-N4", "notes"))
        };
        document_ops::add_document(&db.conn, owner, b"%PDF-1.4\n%%EOF\n", DOCUMENT_NAME).unwrap();
        assert_document_name_stored(&decrypted_export(&db.conn, scratch.path()));

        match owner {
            RecordRef::Firearm(id) => {
                firearm_ops::delete_firearm(&db.conn, id, true).unwrap();
            }
            RecordRef::Accessory(id) => {
                accessory_ops::delete_accessory(&db.conn, id, true).unwrap();
            }
        }

        assert_no_document_name(&decrypted_export(&db.conn, scratch.path()));
        assert_eq!(row_count(&db, "document_attachments"), 0);
        assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
    }
}

/// 019 US2-3, 019 FR-005, 019 research.md §4: deleting a policy deletes its
/// documents, and neither their content nor their names (in the table or in
/// the document-names index's trigram pieces) stay in the file.
#[test]
fn deleting_a_policy_wipes_its_documents_and_their_names() {
    use hoplodex_lib::commands::insurance::ops as insurance_ops;
    use hoplodex_lib::models::record::DocumentOwner;

    const NAME: &str = "Qzvkw rider letter.pdf";
    // Lowercased trigram pieces of the name (0002_fts5.sql).
    const INDEX_TOKENS: [&str; 3] = ["qzv", "zvk", "vkw"];
    let contains = |haystack: &[u8], needle: &str| {
        haystack.windows(needle.len()).any(|window| window == needle.as_bytes())
    };
    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let policy = insurance_ops::create_policy(
        &db.conn,
        &support::policy("Rider", "2001-01-01", "2098-01-01", None),
    )
    .unwrap();
    let kept = insurance_ops::create_policy(
        &db.conn,
        &support::policy("Kept", "2001-01-01", "2098-01-01", None),
    )
    .unwrap();
    let owner = DocumentOwner::Policy(policy.id);
    document_ops::add_document(&db.conn, owner, &marker_document(), NAME).unwrap();
    document_ops::add_document(&db.conn, owner, &marker_document(), "second.pdf").unwrap();
    let other = document_ops::add_document(
        &db.conn,
        DocumentOwner::Policy(kept.id),
        b"%PDF-1.4 kept",
        "kept.pdf",
    )
    .unwrap();
    // Guard: the search sees the content, the name and its index pieces.
    let before = decrypted_export(&db.conn, scratch.path());
    assert!(count_marker(&before) > 0);
    assert!(contains(&before, NAME));
    for token in INDEX_TOKENS {
        assert!(contains(&before, token), "the full-text index holds {token:?}");
    }
    let size_before = file_size(&db.conn);

    insurance_ops::delete_policy(&db.conn, policy.id, true, None).unwrap();

    assert_wiped(&db.conn, size_before, scratch.path());
    let after = decrypted_export(&db.conn, scratch.path());
    assert!(!contains(&after, NAME), "the name is still in the database");
    for token in INDEX_TOKENS {
        assert!(!contains(&after, token), "the index kept {token:?}");
    }
    // Another policy's document is untouched.
    assert_eq!(
        document_ops::get_document(&db.conn, other.id).unwrap().file_bytes,
        b"%PDF-1.4 kept"
    );
}

/// 024 FR-012, 024 research.md §4: a deleted policy's words leave the policy
/// search index's segments too, with no document to prompt the cleanup.
#[test]
fn deleting_a_policy_without_documents_wipes_its_words() {
    use hoplodex_lib::commands::insurance::ops as insurance_ops;
    use hoplodex_lib::models::insurance_policy::InsurancePolicyInput;

    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let doomed = insurance_ops::create_policy(
        &db.conn,
        &InsurancePolicyInput {
            notes: Some(DOCUMENT_NAME.into()),
            ..support::policy("Doomed rider", "2001-01-01", "2098-01-01", None)
        },
    )
    .unwrap();
    insurance_ops::create_policy(
        &db.conn,
        &support::policy("Kept", "2001-01-01", "2098-01-01", None),
    )
    .unwrap();
    // Guard: the search sees the word and its index pieces while stored.
    assert_document_name_stored(&decrypted_export(&db.conn, scratch.path()));

    insurance_ops::delete_policy(&db.conn, doomed.id, true, None).unwrap();

    assert_no_document_name(&decrypted_export(&db.conn, scratch.path()));
    assert_eq!(freelist_count(&db.conn), 0, "freed pages were left in the file");
}

// --- Storage locations (029, #366) --------------------------------------------
//
// A location has no search index, so what could keep its name and notes is the
// file's own pages and the rollback journal beside it. Both are encrypted in
// the app, so these tests run the same commands on a plaintext copy with the
// pragmas `db::configure` sets, where the raw bytes can be searched.

const LOCATION_NAME: &str = "Qxvzk gun safe";
const LOCATION_NOTES: &str = "Jwqpf combination behind the drawer";

/// A plaintext copy of `db`, open with the settings every app connection has,
/// and its path.
fn plaintext_copy(db: &TestDb, scratch: &Path) -> (Connection, std::path::PathBuf) {
    let path = scratch.join("plain.hoplodex");
    let _ = std::fs::remove_file(&path);
    db.conn.execute("ATTACH DATABASE ?1 AS plain KEY ''", [path.to_str().unwrap()]).unwrap();
    db.conn.query_row("SELECT sqlcipher_export('plain')", [], |_| Ok(())).unwrap();
    db.conn.execute("DETACH DATABASE plain", []).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (pragma, value) in [
        ("foreign_keys", "ON"),
        ("secure_delete", "ON"),
        ("locking_mode", "EXCLUSIVE"),
        ("journal_size_limit", "0"),
    ] {
        conn.pragma_update(None, pragma, value).unwrap();
    }
    (conn, path)
}

/// The text's place in the file and, if there is one, the journal.
fn where_found(path: &Path, text: &str) -> Vec<&'static str> {
    let mut journal = path.as_os_str().to_owned();
    journal.push("-journal");
    let mut found = Vec::new();
    if contains(&std::fs::read(path).unwrap(), text) {
        found.push("the database file");
    }
    if std::fs::read(&journal).is_ok_and(|bytes| contains(&bytes, text)) {
        found.push("its journal");
    }
    found
}

fn create_location(conn: &Connection) -> i64 {
    use hoplodex_lib::commands::storage_locations::ops as location_ops;
    use hoplodex_lib::models::storage_location::StorageLocationInput;
    location_ops::create_storage_location(
        conn,
        &StorageLocationInput { name: LOCATION_NAME.into(), notes: Some(LOCATION_NOTES.into()) },
    )
    .unwrap()
    .id
}

/// #366: a deleted location's name and notes are gone from the file and the
/// journal, as a deleted record's are.
#[test]
fn deleting_a_storage_location_wipes_its_name_and_notes() {
    use hoplodex_lib::commands::storage_locations::ops as location_ops;

    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let (conn, path) = plaintext_copy(&db, scratch.path());
    let id = create_location(&conn);
    let mut kept = firearm("Glock", "19", "W-9");
    kept.storage_location_id = Some(id);
    firearm_ops::create_firearm(&conn, &kept, false, None).unwrap();
    // Guard: the search sees both while they are stored.
    assert!(!where_found(&path, LOCATION_NAME).is_empty());
    assert!(!where_found(&path, LOCATION_NOTES).is_empty());

    location_ops::delete_storage_location(&conn, id, None).unwrap();

    for text in [LOCATION_NAME, "Qxvzk", LOCATION_NOTES, "Jwqpf"] {
        assert_eq!(where_found(&path, text), Vec::<&str>::new(), "{text:?} was left");
    }
    assert_eq!(freelist_count(&conn), 0, "freed pages were left in the file");
}

/// #366: a renamed location's earlier name and notes are gone from the file's
/// pages (`secure_delete`). The journal still holds the page as it was before
/// the change until a later write overwrites it, as it does for an edit to a
/// record, so that is not asserted here.
#[test]
fn renaming_a_storage_location_wipes_its_earlier_name_and_notes() {
    use hoplodex_lib::commands::storage_locations::ops as location_ops;
    use hoplodex_lib::models::storage_location::StorageLocationInput;

    let db = TestDb::new();
    let scratch = tempfile::TempDir::new().unwrap();
    let (conn, path) = plaintext_copy(&db, scratch.path());
    let id = create_location(&conn);
    assert!(!where_found(&path, LOCATION_NAME).is_empty());

    location_ops::update_storage_location(
        &conn,
        id,
        &StorageLocationInput { name: "Closet".into(), notes: None },
    )
    .unwrap();

    let file = std::fs::read(&path).unwrap();
    assert!(contains(&file, "Closet"), "the search sees the new name");
    for text in [LOCATION_NAME, "Qxvzk", LOCATION_NOTES, "Jwqpf"] {
        assert!(!contains(&file, text), "{text:?} was left in the database file");
    }
}
