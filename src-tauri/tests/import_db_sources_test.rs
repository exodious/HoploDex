//! Another HoploDex database opened as a read-only source (032 US1-1, US1-4,
//! FR-001 to FR-005, FR-015, SC-002; 032 research.md §1 to §3): any database
//! opens, by a path the recent list names or one the user picked, its own saved
//! passphrase is tried first, the open database's own file and damaged,
//! foreign-to-HoploDex or newer files are refused, and the other file is
//! never written. Real SQLCipher files in temp directories and a scripted
//! native dialog; `World` is 031's (`restore_sources_test`).

use crate::restore_sources_test::{START, World, fingerprint};
use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::import_database::ops as import_db;
use hoplodex_lib::db;
use hoplodex_lib::models::restore::{Origin, RestoreSourceInfo};
#[cfg(feature = "mock-keyring")]
use hoplodex_lib::services::keyring::Keyring;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::lifecycle;
use support::{ManualClock, TEST_PASSPHRASE, passphrase, test_session_at};
use tempfile::TempDir;

use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};

pub(crate) const OTHER_PASSPHRASE: &str = "another database, another passphrase";

pub(crate) fn other_passphrase() -> Passphrase {
    Passphrase::from_input(OTHER_PASSPHRASE.to_owned())
}

/// A second database, made by the app's own code in its own session and then
/// closed, so it is a file on disk that the open one has never held.
pub(crate) struct Other {
    pub(crate) path: PathBuf,
    /// Read only by the saved-passphrase cases, which need `mock-keyring`.
    #[cfg_attr(not(feature = "mock-keyring"), allow(dead_code))]
    pub(crate) database_id: String,
}

impl Other {
    /// Creates "<name>.hoplodex" next to the world's database, with `seed`
    /// run on its connection, and lists it among the databases this computer
    /// has opened.
    pub(crate) fn make(
        world: &World,
        name: &str,
        passphrase: &Passphrase,
        seed: impl FnOnce(&rusqlite::Connection),
    ) -> Self {
        let config = TempDir::new().unwrap();
        let (session, _) = test_session_at(&config.path().join("od"), ManualClock::at(START));
        let machine = MachineSettings::load(config.path()).unwrap();
        let path = world.dir.path().join(format!("{name}.hoplodex"));
        lifecycle::create(&session, &machine, &path, passphrase).unwrap();
        let database_id =
            session.inspect(session.current_id(), |o| Ok(o.database_id.clone())).unwrap();
        session
            .write(session.current_id(), |conn| {
                seed(conn);
                Ok(())
            })
            .unwrap();
        lifecycle::close_normal(
            &session,
            session.current_id(),
            &machine,
            hoplodex_lib::models::database::CloseReason::Closed,
        )
        .unwrap();
        world.machine.touch_recent(&path, name, &database_id, &world.folder());
        Self { path, database_id }
    }

    pub(crate) fn empty(world: &World, name: &str) -> Self {
        Self::make(world, name, &other_passphrase(), |_| {})
    }

    /// This computer saved its passphrase (the keyring stand-in holds it).
    #[cfg(feature = "mock-keyring")]
    pub(crate) fn save_passphrase(&self, world: &World, passphrase: &Passphrase) {
        world.machine.keyring().save(&self.database_id, passphrase).unwrap();
        world.machine.set_passphrase_saved(&self.path, &self.database_id, true);
    }
}

pub(crate) fn open_import(
    world: &World,
    path: &Path,
    script: &Arc<Scripted>,
) -> Result<RestoreSourceInfo, CommandError> {
    import_db::open_import_source(
        &world.session,
        world.id(),
        &world.machine,
        &ScriptedDialog(Arc::clone(script)),
        world.scratch.path(),
        &path.to_string_lossy(),
    )
}

pub(crate) fn open_typed(world: &World, other: &Other) -> RestoreSourceInfo {
    open_import(world, &other.path, &Scripted::answering([Some((OTHER_PASSPHRASE, None))])).unwrap()
}

fn never_asked() -> Arc<Scripted> {
    Scripted::answering([])
}

fn firearm_count(conn: &rusqlite::Connection) -> i64 {
    conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get(0)).unwrap()
}

// 032 US1-1, FR-001, FR-002: a listed database opens as an other source,
// whose name is the file's, and it is not this database's.
#[test]
fn a_listed_database_opens_as_an_other_source() {
    let world = World::new();
    let other = Other::make(&world, "Dad's collection", &other_passphrase(), |conn| {
        firearms::create_firearm(conn, &support::firearm("Colt", "Python", "A1"), false, None)
            .unwrap();
    });

    let info = open_typed(&world, &other);

    assert_eq!(info.origin, Origin::Other);
    assert_eq!(info.name, "Dad's collection");
    assert!(!info.upgraded);
    assert_eq!(world.with_source(info.source_id, firearm_count), 1);
    assert_eq!(world.source_count(), 1);
}

// 032 FR-001: a path in neither the recent list nor picked is not taken; a
// picked one is taken once and put back after a refused open.
#[test]
fn only_a_listed_or_picked_path_is_taken() {
    let world = World::new();
    let other = Other::empty(&world, "Listed");
    let stranger = world.dir.path().join("Stranger.hoplodex");
    fs::copy(&other.path, &stranger).unwrap();

    let err = open_import(&world, &stranger, &never_asked()).unwrap_err();
    assert_eq!(err.code, "NOT_FOUND");

    world.session.hold_pick(world.id(), PickKind::ImportDatabase, stranger.clone()).unwrap();
    // A refused open (canceled passphrase) puts the pick back.
    let canceled = open_import(&world, &stranger, &Scripted::answering([None]));
    assert_eq!(canceled.unwrap_err().code, "PASSPHRASE_CANCELED");
    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);
    open_import(&world, &stranger, &script).unwrap();
    // And a successful one used it up.
    let again = open_import(&world, &stranger, &never_asked()).unwrap_err();
    assert_eq!(again.code, "NOT_FOUND");
}

// 032 FR-003, Q6: the other database's own saved passphrase, found through its
// recent entry, opens it with no dialog.
#[cfg(feature = "mock-keyring")]
#[test]
fn the_other_databases_saved_passphrase_opens_it_without_asking() {
    let world = World::with_keyring(Keyring::mock(None));
    let other = Other::empty(&world, "Saved");
    other.save_passphrase(&world, &other_passphrase());
    let script = never_asked();

    let info = open_import(&world, &other.path, &script).unwrap();

    assert!(script.asked().is_empty(), "no dialog was shown");
    assert_eq!(info.origin, Origin::Other);
}

// 032 FR-003: the open database's saved passphrase is not tried on the other
// one, and a saved passphrase that does not open it falls through to the
// dialog without showing as the user's wrong entry.
#[cfg(feature = "mock-keyring")]
#[test]
fn a_saved_passphrase_that_does_not_open_it_falls_through_to_the_dialog() {
    let world = World::with_keyring(Keyring::mock(None));
    world.machine.keyring().save(&world.database_id(), &passphrase()).unwrap();
    let other = Other::empty(&world, "Stale");
    other.save_passphrase(&world, &passphrase()); // the wrong one is what is saved
    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);

    open_import(&world, &other.path, &script).unwrap();

    assert_eq!(script.asked().len(), 1, "asked once, and not as a retry");
}

// 032 FR-003: a recent entry re-located onto another file since it last opened
// does not lend its saved passphrase to that file: the dialog asks, as
// `open_database` does for it.
#[cfg(feature = "mock-keyring")]
#[test]
fn a_re_located_entrys_saved_passphrase_is_not_tried_on_the_new_file() {
    let world = World::with_keyring(Keyring::mock(None));
    let other = Other::empty(&world, "Moved");
    other.save_passphrase(&world, &Passphrase::from_input(OTHER_PASSPHRASE.to_owned()));
    let elsewhere = other.path.with_file_name("Elsewhere.hoplodex");
    std::fs::copy(&other.path, &elsewhere).unwrap();
    world.machine.locate_recent(&other.path, &elsewhere).unwrap();
    let script = Scripted::answering([Some((OTHER_PASSPHRASE, None))]);

    open_import(&world, &elsewhere, &script).unwrap();

    assert_eq!(script.asked().len(), 1, "the saved passphrase was not used silently");
}

// 032 FR-003: no recent entry's saved passphrase, so the dialog asks, and a
// wrong entry is asked for again.
#[test]
fn without_a_saved_passphrase_the_dialog_asks_and_asks_again_after_a_wrong_one() {
    let world = World::new();
    let other = Other::empty(&world, "Asked");
    let script = Scripted::answering([Some(("not it", None)), Some((OTHER_PASSPHRASE, None))]);

    open_import(&world, &other.path, &script).unwrap();

    assert_eq!(script.asked().len(), 1);
    assert_eq!(world.source_count(), 1);
}

// 032 Q7, 032 FR-002: a backup and a copy of the open database are accepted as
// any other database (they are not refused for being this database's).
#[test]
fn a_backup_or_copy_of_this_database_is_accepted() {
    let world = World::new();
    world.add_firearm("Colt", "Python", "A1");
    let backup = world.backup(1);
    let copy = world.dir.path().join("Copy of mine.hoplodex");
    fs::copy(world.path(), &copy).unwrap();

    for file in [&backup, &copy] {
        world.session.hold_pick(world.id(), PickKind::ImportDatabase, file.clone()).unwrap();
        let info = open_import(&world, file, &Scripted::answering([Some((TEST_PASSPHRASE, None))]))
            .unwrap();
        assert_eq!(info.origin, Origin::Other);
        assert_eq!(world.with_source(info.source_id, firearm_count), 1);
    }
    assert_eq!(world.source_count(), 2);
}

// 032 FR-002: the open database's own file, by its path or another name for
// it, is refused before it is opened, and its lock survives.
#[test]
fn the_open_databases_own_file_is_refused() {
    let world = World::new();
    let own = world.path();
    let mut names = vec![own.clone()];
    let hard = world.dir.path().join("Hard link.hoplodex");
    fs::hard_link(&own, &hard).unwrap();
    names.push(hard);
    #[cfg(unix)]
    {
        let soft = world.dir.path().join("Soft link.hoplodex");
        std::os::unix::fs::symlink(&own, &soft).unwrap();
        names.push(soft);
    }
    for path in names {
        world.session.hold_pick(world.id(), PickKind::ImportDatabase, path.clone()).unwrap();
        let err = open_import(&world, &path, &never_asked()).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR", "{}", path.display());
    }

    let second = db::connect(&own, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&second, "main", &passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&second, "main").unwrap();
    second.busy_timeout(std::time::Duration::ZERO).unwrap();
    assert!(
        second.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0)).is_err(),
        "the open database is still locked against a second connection"
    );
    assert_eq!(world.source_count(), 0);
}

// 032 FR-004, US1-4: damaged, not-a-database, empty and newer-layout files are
// refused with their reasons; nothing is left open and a save still works.
#[test]
fn damaged_empty_text_and_newer_files_are_refused_and_change_nothing() {
    let world = World::new();
    let good = Other::empty(&world, "Good");
    let bytes = fs::read(&good.path).unwrap();
    let file = |tag: &str| world.dir.path().join(format!("{tag}.hoplodex"));
    let truncated = file("truncated");
    fs::write(&truncated, &bytes[..bytes.len() / 3]).unwrap();
    let text = file("text");
    fs::write(&text, b"this is not a database, it is only text").unwrap();
    let empty = file("empty");
    fs::write(&empty, b"").unwrap();
    let newer = file("newer");
    fs::copy(&good.path, &newer).unwrap();
    {
        let conn = db::connect(&newer, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        db::cipher::key(&conn, "main", &other_passphrase()).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (name, applied_at) VALUES ('9999_from_the_future', 'now')",
            [],
        )
        .unwrap();
    }

    for (path, codes) in [
        (&truncated, &["DATABASE_DAMAGED", "PASSPHRASE_CANCELED"][..]),
        (&text, &["PASSPHRASE_CANCELED"]),
        (&empty, &["PASSPHRASE_CANCELED"]),
        (&newer, &["DATABASE_NEWER_VERSION"]),
    ] {
        world.session.hold_pick(world.id(), PickKind::ImportDatabase, path.clone()).unwrap();
        let before = fingerprint(path);
        let err = open_import(&world, path, &Scripted::answering([Some((OTHER_PASSPHRASE, None))]))
            .unwrap_err();
        assert!(codes.contains(&err.code.as_str()), "{}: {}", path.display(), err.code);
        assert_eq!(fingerprint(path), before, "{} was left alone", path.display());
    }

    assert_eq!(world.source_count(), 0);
    world.add_firearm("Colt", "Python", "STILL-WORKS");
}

// 032 FR-004: a database another program holds exclusively is reported in use.
#[test]
fn a_database_in_use_is_reported_as_in_use() {
    let world = World::new();
    let other = Other::empty(&world, "Busy");
    let holder = db::connect(&other.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&holder, "main", &other_passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&holder, "main").unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE").unwrap();

    let err =
        open_import(&world, &other.path, &Scripted::answering([Some((OTHER_PASSPHRASE, None))]))
            .unwrap_err();

    assert_eq!(err.code, "DATABASE_IN_USE");
    drop(holder);
    assert_eq!(world.source_count(), 0);
}

// 032 FR-015, SC-002: opening and reading write nothing to the other file and
// let another program take it exclusively meanwhile.
#[test]
fn the_other_file_is_never_written_or_locked_against_others() {
    let world = World::new();
    let other = Other::make(&world, "Quiet", &other_passphrase(), |conn| {
        firearms::create_firearm(conn, &support::firearm("Colt", "Python", "A1"), false, None)
            .unwrap();
    });
    let before = fingerprint(&other.path);
    let info = open_typed(&world, &other);

    world.with_source(info.source_id, |conn| {
        firearm_count(conn);
        assert!(conn.execute("DELETE FROM firearms", []).is_err(), "the source is read-only");
    });
    let second = db::connect(&other.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    db::cipher::key(&second, "main", &other_passphrase()).unwrap();
    db::cipher::apply_cipher_settings(&second, "main").unwrap();
    second.pragma_update(None, "locking_mode", "EXCLUSIVE").unwrap();
    second.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0)).unwrap();
    drop(second);

    assert_eq!(fingerprint(&other.path), before, "its bytes and time are unchanged");
}

// 032 FR-005: other databases and backups share the pool of five; a sixth
// closes the one used least recently, never refusing.
#[test]
fn a_sixth_source_closes_the_one_used_least_recently() {
    let world = World::new();
    let others: Vec<Other> = (1..=6).map(|n| Other::empty(&world, &format!("Db {n}"))).collect();
    let ids: Vec<u64> = others[..5].iter().map(|o| open_typed(&world, o).source_id).collect();
    assert_eq!(world.source_count(), 5);

    let sixth = open_typed(&world, &others[5]);

    assert_eq!(sixth.closed_source_ids, [ids[0]], "the first opened, never used since");
    assert_eq!(world.source_count(), 5);
    assert!(!world.is_open(ids[0]));
}

// 032 FR-005: the same file is not opened twice.
#[test]
fn the_same_database_is_not_opened_twice() {
    let world = World::new();
    let other = Other::empty(&world, "Once");
    open_typed(&world, &other);

    let err = open_import(&world, &other.path, &never_asked()).unwrap_err();

    assert_eq!(err.code, "VALIDATION_ERROR");
    assert_eq!(world.source_count(), 1);
}

/// What the import tests put in a database made by [`Other::make`], on its connection.
pub(crate) mod seed {
    use super::*;
    use hoplodex_lib::commands::accessories::ops as accessories;
    use hoplodex_lib::commands::insurance::ops as insurance;
    use hoplodex_lib::models::firearm::FirearmStatus;
    use hoplodex_lib::models::record::RecordRef;
    use hoplodex_lib::services::mounts;

    pub(crate) fn firearm(
        conn: &rusqlite::Connection,
        make: &str,
        model: &str,
        serial: &str,
    ) -> i64 {
        firearms::create_firearm(conn, &support::firearm(make, model, serial), false, None)
            .unwrap()
            .id
    }

    pub(crate) fn accessory(conn: &rusqlite::Connection, make: &str, model: &str) -> i64 {
        accessories::create_accessory(conn, &support::accessory(make, model), None).unwrap().id
    }

    pub(crate) fn policy(conn: &rusqlite::Connection, name: &str, start: &str, end: &str) -> i64 {
        insurance::create_policy(conn, &support::policy(name, start, end, None)).unwrap().id
    }

    pub(crate) fn mount(conn: &rusqlite::Connection, item: RecordRef, host: RecordRef) {
        mounts::save_form_mount(conn, item, FirearmStatus::Active, Some(host)).unwrap();
    }

    pub(crate) fn photo(conn: &rusqlite::Connection, owner: RecordRef, name: &str) {
        support::answer_photo_storage(conn);
        hoplodex_lib::commands::photos::ops::add_photo(
            conn,
            owner,
            &support::sample_png_bytes(),
            name,
        )
        .unwrap();
    }

    pub(crate) fn document(conn: &rusqlite::Connection, owner: RecordRef, name: &str) {
        use hoplodex_lib::models::record::DocumentOwner;
        hoplodex_lib::commands::documents::ops::add_document(
            conn,
            DocumentOwner::from(owner),
            name.as_bytes(),
            name,
        )
        .unwrap();
    }
}
