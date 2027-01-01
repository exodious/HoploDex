//! Linked copies with saved content hashes (042 SC-007): the match check
//! compares them instead of rereading every photo and document, and the
//! exchange lets pages in between its steps. Real encrypted databases, a real
//! exchange folder and the app's own lock. Nothing here passes or fails on
//! elapsed time: the 30 s limits only end a hang.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, Why};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::link::{self, Problem};
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::{Connection, OptionalExtension, ffi, params};
use sha2::{Digest, Sha256};

use crate::import_db_sources_test::seed;
use crate::linked_copies_apply_lock_test::{keyed, on_statement};
use crate::linked_copies_deferred_test::{Desk, converge, pair, pair_with};
use crate::linked_copies_support::{
    File, Folder, Node, Payload, apply, compare, resign, settle, take_turn, text, write,
};
use crate::support;

const HANG: Duration = Duration::from_secs(30);

// --- Two nodes ----------------------------------------------------------------

/// A and B, linked and level, with one firearm that has a photo and a document.
fn pair_of_nodes() -> (Folder, Node, Node) {
    let folder = Folder::new();
    let a = Node::new(1);
    add_firearm(a.conn(), "NODE-1");
    seed::photo(a.conn(), RecordRef::Firearm(1), "front.png");
    seed::document(a.conn(), RecordRef::Firearm(1), "receipt.txt");
    let b = a.make_copy(&folder, 2, "Desk B");
    settle(&[&a, &b], &folder);
    (folder, a, b)
}

fn add_firearm(conn: &Connection, serial: &str) {
    let input = support::firearm("Marigold", "Model", serial);
    hoplodex_lib::commands::firearms::ops::create_firearm(conn, &input, false, None).unwrap();
}

fn saved_hash(conn: &Connection, uid: &str) -> Option<Vec<u8>> {
    conn.query_row("SELECT sha256 FROM content_digest WHERE uid = ?1", [uid], |r| r.get(0))
        .optional()
        .unwrap()
}

fn number(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

fn mismatched(found: &[Problem]) -> bool {
    found.iter().any(|p| matches!(p, Problem::Mismatch { .. }))
}

/// The problems either copy reports over a few turns.
fn problems(nodes: &[&Node], folder: &Folder) -> Vec<Problem> {
    let mut found = Vec::new();
    for _ in 0..3 {
        for node in nodes {
            found.extend(compare(node, folder).problems);
            take_turn(node, folder);
        }
    }
    found
}

/// Changes a stored file's content with HoploDex closed, leaving no change row.
fn behind_the_back(node: &mut Node, sql: &str) {
    node.close();
    let raw = keyed(&node.path);
    assert_eq!(raw.execute(sql, []).unwrap(), 1, "{sql}");
    drop(raw);
    node.open();
}

// 041 FR-022, criterion 3.
#[test]
fn a_photo_or_document_with_other_content_is_reported_as_not_matching() {
    for sql in [
        "UPDATE photos SET original_bytes = original_bytes || x'00'",
        "UPDATE document_attachments SET file_bytes = file_bytes || x'00'",
    ] {
        let (folder, mut a, b) = pair_of_nodes();
        assert!(!mismatched(&problems(&[&a, &b], &folder)), "{sql}: before the change");
        behind_the_back(&mut a, sql);
        a.run("UPDATE firearms SET finish = 'x'");
        assert!(mismatched(&problems(&[&a, &b], &folder)), "{sql}");
    }
}

// Criterion 4: a hash is worked out from a copy's own bytes, never taken.
#[test]
fn a_sent_photo_carries_no_hash_and_the_receiver_works_out_its_own() {
    let (folder, a, b) = pair_of_nodes();
    seed::photo(a.conn(), RecordRef::Firearm(1), "back.png");
    let uid = text(a.conn(), "SELECT uid FROM photos ORDER BY id DESC LIMIT 1");
    let written = write(&a, &folder);
    assert_eq!(written.len(), 1);
    let payload = File::read(&folder.file(&written[0])).read_by(&b);
    assert_eq!(number(&payload.conn, "SELECT count(*) FROM photos"), 1, "the photo is sent");
    assert_eq!(number(&payload.conn, "SELECT count(*) FROM content_digest"), 0);

    take_turn(&b, &folder);

    let bytes: Vec<u8> = b
        .conn()
        .query_row("SELECT original_bytes FROM photos WHERE uid = ?1", [&uid], |r| r.get(0))
        .unwrap();
    assert_eq!(saved_hash(b.conn(), &uid), Some(Sha256::digest(&bytes).to_vec()));
}

// Criterion 4.
#[test]
fn deleting_a_photo_or_document_leaves_no_hash() {
    let (_folder, a, _b) = pair_of_nodes();
    let photo = text(a.conn(), "SELECT uid FROM photos");
    let document = text(a.conn(), "SELECT uid FROM document_attachments");
    assert!(saved_hash(a.conn(), &photo).is_some(), "the photo has no hash to lose");
    assert!(saved_hash(a.conn(), &document).is_some(), "the document has no hash to lose");

    a.run("DELETE FROM photos; DELETE FROM document_attachments;");

    assert_eq!(number(a.conn(), "SELECT count(*) FROM content_digest"), 0);
}

// Criterion 4.
#[test]
fn changing_a_photo_or_documents_bytes_leaves_no_old_hash() {
    let (_folder, a, _b) = pair_of_nodes();
    for (table, column) in [("photos", "original_bytes"), ("document_attachments", "file_bytes")] {
        let uid = text(a.conn(), &format!("SELECT uid FROM {table}"));
        assert!(saved_hash(a.conn(), &uid).is_some(), "{table}: no hash to lose");

        a.run(&format!("UPDATE {table} SET {column} = {column} || x'00'"));

        assert_eq!(saved_hash(a.conn(), &uid), None, "{table}");
    }
}

// --- A file from before the hashes --------------------------------------------

/// Rewrites `name`, one of `writer`'s files, as a build without saved hashes
/// wrote it: no hash table, and a match value made the other way.
fn make_older(folder: &Folder, name: &str, writer: &Node, reader: &Node) {
    let path = folder.file(name);
    let file = File::read(&path);
    let payload = file.read_by(reader);
    let triggers: Vec<String> = payload
        .conn
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'trigger' AND sql LIKE '%content_digest%'",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for trigger in triggers {
        payload.conn.execute_batch(&format!("DROP TRIGGER {trigger}")).unwrap();
    }
    payload
        .conn
        .execute_batch(
            "DROP TABLE IF EXISTS content_digest;
             DELETE FROM schema_migrations WHERE name LIKE '%_content_digests';
             UPDATE link_fingerprint SET sha256 = zeroblob(32);",
        )
        .unwrap();
    let Payload { conn, path: database, .. } = payload;
    drop(conn);
    let database = fs::read(database).unwrap();

    // The header gives the database's length, then its hash.
    let mut bytes = file.bytes.clone();
    let mut old = (file.database.len() as u64).to_be_bytes().to_vec();
    old.extend_from_slice(&Sha256::digest(&file.database));
    let at = bytes.windows(old.len()).position(|w| w == old).expect("the database's entry");
    bytes[at..at + 8].copy_from_slice(&(database.len() as u64).to_be_bytes());
    bytes[at + 8..at + 40].copy_from_slice(&Sha256::digest(&database));
    bytes.truncate(file.signed_len + 64);
    bytes.extend(database);
    resign(&mut bytes, &writer.sign_secret());
    fs::write(&path, bytes).unwrap();
}

// Criterion 5.
#[test]
fn an_older_changes_file_applies_and_is_not_checked_for_a_match() {
    let (folder, mut a, b) = pair_of_nodes();
    behind_the_back(&mut a, "UPDATE photos SET original_bytes = original_bytes || x'00'");
    a.run("UPDATE firearms SET finish = 'older'");
    let written = write(&a, &folder);
    assert_eq!(written.len(), 1);
    make_older(&folder, &written[0], &a, &b);

    let comparison = compare(&b, &folder);
    assert!(comparison.refused.is_empty(), "{:?}", comparison.refused);
    apply(&b, &folder, &Default::default());

    assert_eq!(text(b.conn(), "SELECT finish FROM firearms"), "older");
    let found = compare(&b, &folder).problems;
    assert!(!mismatched(&found), "{found:?}");
    write(&b, &folder);

    // By the copy that read the older file: the other one checks its files anyway.
    a.run("UPDATE firearms SET finish = 'current'");
    write(&a, &folder);
    apply(&b, &folder, &Default::default());
    let found = compare(&b, &folder).problems;
    assert!(mismatched(&found), "B no longer checks A's files: {found:?}");
}

// --- What arrives while an exchange runs --------------------------------------

type Arrived = Arc<Mutex<Option<JoinHandle<()>>>>;

/// At the first statement of `desk`'s exchange that `at` picks (`when` as in
/// `on_statement`), starts `request` on its own thread, and lets the exchange
/// go on only once that thread is waiting for the database.
fn arrive(
    desk: &Desk,
    when: u32,
    at: fn(&str) -> bool,
    request: impl FnOnce(&Session) + Send + 'static,
) -> Arrived {
    let arrived = Arrived::default();
    let (session, events, slot) = (desk.session.clone(), desk.events.clone(), arrived.clone());
    let mut request = Some(request);
    desk.session
        .write(desk.id(), |conn| {
            on_statement(conn, when, move |sql| {
                if request.is_none() || !at(sql) {
                    return;
                }
                let request = request.take().expect("checked above");
                let (waiting, waited) = mpsc::channel();
                events.on_waiting(move || {
                    let _ = waiting.send(());
                });
                let session = session.clone();
                *slot.lock().unwrap() = Some(thread::spawn(move || request(&session)));
                waited.recv_timeout(HANG).expect("the request never waited");
            });
            Ok(())
        })
        .unwrap();
    arrived
}

fn answered(arrived: &Arrived) {
    let request = arrived.lock().unwrap().take().expect("the chosen statement never ran");
    request.join().expect("the request");
}

/// The first statement of reading what other copies wrote.
fn reading(sql: &str) -> bool {
    sql == "SAVEPOINT hd_link"
}

fn hash_saved(sql: &str) -> bool {
    sql.trim_start().starts_with("INSERT") && sql.contains("content_digest")
}

const STARTS: u32 = ffi::SQLITE_TRACE_STMT;
const ENDS: u32 = ffi::SQLITE_TRACE_PROFILE;

/// The files that have appeared in `folder` since `before`.
fn sent(folder: &Path, before: &BTreeSet<String>) -> usize {
    link::finished_names(folder).unwrap().iter().filter(|n| !before.contains(*n)).count()
}

fn names(folder: &Folder) -> BTreeSet<String> {
    link::finished_names(folder.path()).unwrap().into_iter().collect()
}

/// A record both copies hold, then changed by A and sent: its row on B.
fn one_change_waiting(a: &Desk, b: &Desk) -> i64 {
    let id = b.add("Anvil", "DG-1");
    converge(&[a, b]);
    a.set_notes(a.id_of("DG-1"), "from A");
    a.exchange(Why::Now);
    id
}

/// Locks `session` from inside a request, returning once the stop is asked.
fn lock_from(desk: &Desk) -> (Arc<Mutex<Option<JoinHandle<()>>>>, impl FnOnce() + Send + use<>) {
    let locking = Arc::new(Mutex::new(None));
    let (session, machine, slot) = (desk.session.clone(), desk.machine.clone(), locking.clone());
    (locking, move || {
        let locker = session.clone();
        *slot.lock().unwrap() = Some(thread::spawn(move || {
            lifecycle::lock(&locker, locker.current_id(), &machine, CloseReason::Idle, None)
                .expect("the lock");
        }));
        let started = Instant::now();
        while !session.operations().is_canceled() {
            assert!(started.elapsed() < HANG, "the lock never asked to stop");
            thread::sleep(Duration::from_millis(1));
        }
    })
}

// Criterion 6.
#[test]
fn a_page_request_is_answered_before_the_exchange_ends() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    one_change_waiting(&a, &b);
    let before = names(&folder);
    let sent_when_answered = Arc::new(Mutex::new(None));
    let (seen, at, files) = (sent_when_answered.clone(), folder.path().to_owned(), before.clone());
    let arrived = arrive(&b, STARTS, reading, move |session| {
        session
            .read(session.current_id(), |_| {
                *seen.lock().unwrap() = Some(sent(&at, &files));
                Ok(())
            })
            .unwrap();
    });

    assert_eq!(b.exchange(Why::Now), Cycle::Applied);
    answered(&arrived);

    assert_eq!(sent(folder.path(), &before), 1, "the exchange sent its file");
    assert_eq!(*sent_when_answered.lock().unwrap(), Some(0), "answered only after the exchange");
}

// Criterion 7.
#[test]
fn a_save_between_reading_and_applying_is_not_overwritten() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let id = one_change_waiting(&a, &b);
    let saved = Arc::new(Mutex::new(None));
    let seen = saved.clone();
    let arrived = arrive(&b, STARTS, reading, move |session| {
        session
            .write(session.current_id(), |conn| {
                let sql = "UPDATE firearms SET notes = 'from B' WHERE id = ?1
                           AND coalesce(notes, '') <> 'from A'";
                *seen.lock().unwrap() = Some(conn.execute(sql, params![id]).unwrap());
                Ok(())
            })
            .unwrap();
    });

    let outcome = b.exchange(Why::Now);
    answered(&arrived);

    assert_eq!(*saved.lock().unwrap(), Some(1), "applied before the save was let in");
    assert_eq!(outcome, Cycle::Conflicts);
    assert_eq!(b.notes(id).as_deref(), Some("from B"));
    assert_eq!(b.listed(), 1);
}

// Criterion 8, between steps.
#[test]
fn a_lock_between_steps_applies_and_sends_nothing_more() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let id = one_change_waiting(&a, &b);
    let before = names(&folder);
    let (locking, lock) = lock_from(&b);
    let (at, files) = (folder.path().to_owned(), before.clone());
    let arrived = arrive(&b, STARTS, reading, move |session| {
        session
            .read(session.current_id(), |_| {
                // Let in only once the exchange is over: there is nothing to stop.
                if sent(&at, &files) == 0 {
                    lock();
                }
                Ok(())
            })
            .unwrap();
    });

    let _ = linked::exchange(&b.session, &b.machine, Why::Now);
    answered(&arrived);
    locking.lock().unwrap().take().expect("not let in between the steps").join().unwrap();

    let notes: Option<String> = keyed(&b.path)
        .query_row("SELECT notes FROM firearms WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert_eq!(notes, None, "applied after the lock");
    assert_eq!(sent(folder.path(), &before), 0, "sent after the lock");
}

// --- Filling in ---------------------------------------------------------------

const PHOTOS: i64 = 20;
const PHOTO_BYTES: usize = 1_000_000;

/// Two copies holding [`PHOTOS`] large photos, with B's hashes gone, as after
/// the upgrade, and one change from A waiting for B.
fn unhashed(folder: &Folder) -> (Desk, Desk) {
    let (a, b) = pair_with(folder, |desk| {
        desk.add("Anvil", "DG-1");
        desk.session
            .write(desk.id(), |conn| {
                let mut bytes = support::sample_png_bytes();
                bytes.resize(PHOTO_BYTES, 0x5A);
                for i in 0..PHOTOS {
                    conn.execute(
                        "INSERT INTO photos (uid, firearm_id, original_bytes, original_filename,
                             mime_type, thumbnail_bytes, sort_order, created_at)
                         VALUES (?1, 1, ?2, 'photo.png', 'image/png', x'5A', ?3, datetime('now'))",
                        params![support::uid(), bytes, i],
                    )
                    .unwrap();
                }
                Ok(())
            })
            .unwrap();
    });
    b.session
        .write(b.id(), |conn| {
            conn.execute("DELETE FROM content_digest", []).unwrap();
            Ok(())
        })
        .unwrap();
    a.set_notes(a.id_of("DG-1"), "from A");
    a.exchange(Why::Now);
    (a, b)
}

fn hashes(session: &Session) -> i64 {
    session
        .read(session.current_id(), |conn| Ok(number(conn, "SELECT count(*) FROM content_digest")))
        .unwrap()
}

// Criterion 9.
#[test]
fn filling_in_missing_hashes_lets_pages_in_and_covers_later_photos() {
    let folder = Folder::new();
    let (_a, b) = unhashed(&folder);
    let part_way = Arc::new(Mutex::new(None));
    let seen = part_way.clone();
    let arrived = arrive(&b, ENDS, hash_saved, move |session| {
        *seen.lock().unwrap() = Some(hashes(session));
    });

    b.exchange(Why::Now);
    answered(&arrived);

    let part_way = part_way.lock().unwrap().expect("no answer");
    assert!((1..PHOTOS).contains(&part_way), "answered with {part_way} of {PHOTOS} hashed");
    assert_eq!(hashes(&b.session), PHOTOS);

    b.session
        .write(b.id(), |conn| {
            seed::photo(conn, RecordRef::Firearm(1), "later.png");
            Ok(())
        })
        .unwrap();
    b.exchange(Why::Now);
    assert_eq!(hashes(&b.session), PHOTOS + 1);
}

// Criterion 8, while filling in.
#[test]
fn a_lock_while_filling_in_keeps_what_is_done_and_sends_nothing() {
    let folder = Folder::new();
    let (_a, b) = unhashed(&folder);
    let before = names(&folder);
    let done = Arc::new(Mutex::new(None));
    let seen = done.clone();
    let (locking, lock) = lock_from(&b);
    let arrived = arrive(&b, ENDS, hash_saved, move |session| {
        session
            .read(session.current_id(), |conn| {
                let count = number(conn, "SELECT count(*) FROM content_digest");
                *seen.lock().unwrap() = Some(count);
                // Let in only once all are done: there is nothing to stop.
                if count < PHOTOS {
                    lock();
                }
                Ok(())
            })
            .unwrap();
    });

    let _ = linked::exchange(&b.session, &b.machine, Why::Now);
    answered(&arrived);
    let done = done.lock().unwrap().expect("no answer");
    assert!((1..PHOTOS).contains(&done), "let in with {done} of {PHOTOS} hashed");
    locking.lock().unwrap().take().expect("no lock").join().unwrap();
    assert_eq!(number(&keyed(&b.path), "SELECT count(*) FROM content_digest"), done);
    assert_eq!(sent(folder.path(), &before), 0, "sent after the lock");
}
