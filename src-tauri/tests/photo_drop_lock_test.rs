//! A dropped photo's file is read only once the add holds the decode lock, so
//! that adds waiting for it hold no file in memory. Real SQLCipher file in a
//! temp directory.

use crate::support::{self, TestDb, sample_png_bytes};

use std::thread;
use std::time::Duration;

use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::commands::photos::ops::{self as photo_ops, DECODING};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{OpenDatabase, Session};
use rusqlite::Connection;

/// How long the add gets to read its file, were it going to read it before
/// the lock. It only ever gives the wrong order time to show: the right order
/// reads after the lock whatever the pause, so it never fails for slowness.
const TIME_TO_READ: Duration = Duration::from_millis(300);

#[test]
fn a_dropped_photo_waiting_for_the_decode_lock_has_not_read_its_file() {
    let mut db = TestDb::new();
    let input = support::firearm("Glock", "19", "DROP-LOCK-1");
    let owner =
        RecordRef::Firearm(firearm_ops::create_firearm(&db.conn, &input, false, None).unwrap().id);
    support::answer_photo_storage(&db.conn);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dropped.png");
    std::fs::write(&path, sample_png_bytes()).unwrap();

    let conn = std::mem::replace(&mut db.conn, Connection::open_in_memory().unwrap());
    let session = Session::default();
    session.install(OpenDatabase::new(conn, &db.path()).unwrap());
    let id = session.current_id();
    session.record_drop(vec![path.clone()]);

    let decoding = DECODING.lock().unwrap();
    let add = {
        let (session, path) = (session.clone(), path.clone());
        thread::spawn(move || {
            photo_ops::add_dropped_photo(&session, id, owner, &path, &Reach::Unconfined)
        })
    };
    thread::sleep(TIME_TO_READ);
    // Whatever the add read before waiting is the photo; what it reads after
    // is this, which is no photo.
    std::fs::write(&path, b"changed while the add waited").unwrap();
    drop(decoding);

    let Err(refused) = add.join().unwrap() else {
        panic!("the file was read before the decode lock");
    };
    assert_eq!(refused.code, "VALIDATION_ERROR");
    let stored = session.read(id, |conn| photo_ops::list_photos(conn, owner)).unwrap();
    assert!(stored.is_empty(), "nothing was stored");
}
