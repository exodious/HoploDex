//! A linked copy put back from an old backup (041 FR-023). Real databases.

use std::collections::BTreeMap;
use std::fs;

use hoplodex_lib::commands::backups::ops as backups_ops;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::db;
use hoplodex_lib::models::database::{BackupOutcome, CloseReason};
use hoplodex_lib::models::restore::{Answers, Kind};
use hoplodex_lib::services::backups;
use hoplodex_lib::services::link::{self, Problem};
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::lifecycle;
use hoplodex_lib::session::scoped::Target;

use crate::linked_copies_support::*;
use crate::restore_compare_test::current;
use crate::restore_sources_test::World;
use crate::support;

fn close(world: &World) -> BackupOutcome {
    lifecycle::close_normal(&world.session, world.id(), &world.machine, CloseReason::Closed)
        .unwrap()
        .backup
}

fn open(world: &World) {
    lifecycle::open(&world.session, &world.machine, &world.path(), &support::passphrase(), false)
        .unwrap();
}

fn set_notes(world: &World, notes: &str) {
    world
        .session
        .write(world.id(), |conn| {
            conn.execute_batch(&format!("UPDATE firearms SET notes = '{notes}'")).unwrap();
            Ok(())
        })
        .unwrap();
}

fn send(world: &World, folder: &Folder) {
    world
        .session
        .write(world.id(), |conn| {
            link::write(conn, folder.path()).unwrap();
            Ok(())
        })
        .unwrap();
}

fn receive(node: &Node, folder: &Folder) -> String {
    compare(node, folder);
    accept_all(node, folder);
    apply(node, folder, &BTreeMap::new());
    text(node.conn(), "SELECT notes FROM firearms")
}

// 041 FR-006: a backup made before a copy moved is not restored over the moved
// copy, which would no longer open; it opens on its own, and records are still
// restored from it and sent on.
#[test]
fn a_backup_from_before_a_move_is_not_restored_over_the_moved_copy() {
    let folder = Folder::new();
    let a = Node::new(3);
    firearms::create_firearm(a.conn(), &support::firearm("Colt", "Model", "A1"), false, None)
        .unwrap();
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");

    let first = World::new();
    close(&first);
    fs::copy(&unopened, first.path()).unwrap();
    open(&first);
    set_notes(&first, "before the move");
    send(&first, &folder);
    assert_eq!(receive(&a, &folder), "before the move");
    let database_id = first.database_id();
    assert_eq!(close(&first), BackupOutcome::Made);
    let made = backups::list(&first.folder(), &database_id).unwrap().remove(0);

    let second = World::new();
    close(&second);
    fs::copy(first.path(), second.path()).unwrap();
    fs::create_dir_all(second.folder()).unwrap();
    let backup = second.folder().join(std::path::Path::new(&made.path).file_name().unwrap());
    fs::copy(&made.path, &backup).unwrap();
    link::move_here(&second.path(), &support::passphrase(), &second.machine.identity()).unwrap();
    open(&second);
    set_notes(&second, "after the move");
    send(&second, &folder);
    assert_eq!(receive(&a, &folder), "after the move");

    let restore = |target| {
        backups_ops::restore_backup(
            &second.session,
            &second.machine,
            &backup.to_string_lossy(),
            &support::passphrase(),
            target,
            false,
            &Reach::Unconfined,
        )
        .expect_err("the restore is refused")
        .code
    };
    let live = fs::read(second.path()).unwrap();
    assert_eq!(restore(Target::Open(second.id())), "DATABASE_LINKED_ELSEWHERE");
    assert_eq!(fs::read(second.path()).unwrap(), live);

    let source = second.open_typed(&backup).source_id;
    let id = second
        .session
        .inspect(second.id(), |open| {
            Ok(open.conn.query_row("SELECT id FROM firearms", [], |r| r.get(0)).unwrap())
        })
        .unwrap();
    second
        .apply(source, &current(Kind::Firearm, id), &["field:notes"], &Answers::default(), true)
        .unwrap();
    send(&second, &folder);
    assert_eq!(receive(&a, &folder), "before the move");

    close(&second);
    let live = fs::read(second.path()).unwrap();
    let path = second.path().to_string_lossy().into_owned();
    assert_eq!(restore(Target::At(&path)), "DATABASE_LINKED_ELSEWHERE");
    assert_eq!(fs::read(second.path()).unwrap(), live);
    open(&second);

    let alone =
        db::open_database(&backup, &support::passphrase(), &second.machine.identity(), false)
            .expect("the backup opens on its own")
            .expect_ready();
    assert_eq!(count(&alone, "link_self"), 0);
}

// 041 FR-023: numbers the others have already had are not written again, so
// what a restored copy saves still reaches them, and they report it.
#[test]
fn a_restored_copy_writes_past_the_numbers_the_others_have_had() {
    let folder = Folder::new();
    let mut a = Node::new(1);
    firearms::create_firearm(a.conn(), &support::firearm("Colt", "Model", "A1"), false, None)
        .unwrap();
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    a.close();
    let old = fs::read(&a.path).unwrap();
    a.open();
    for notes in ["one", "two", "three"] {
        a.run(&format!("UPDATE firearms SET notes = '{notes}'"));
        settle(&[&a, &b], &folder);
    }

    a.close();
    fs::write(&a.path, &old).unwrap();
    a.open();
    a.run("UPDATE firearms SET notes = 'after the restore'");
    write(&a, &folder);

    let found = compare(&b, &folder).problems;
    assert!(found.iter().any(|p| matches!(p, Problem::Numbering { .. })), "{found:?}");
    apply(&b, &folder, &BTreeMap::new());
    let notes: String = b.conn().query_row("SELECT notes FROM firearms", [], |r| r.get(0)).unwrap();
    assert_eq!(notes, "after the restore");
}
