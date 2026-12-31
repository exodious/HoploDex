//! What a lock doesn't wait for once a step is stopped (003 FR-037, 042
//! FR-014): the overwrite of a restore's half-made "before restoring" backup,
//! and Move here's page check when the sleep came before it. Real encrypted
//! databases; every wait is for an event, and [`HANG`] only ends a run that
//! would never end.

use crate::linked_copies_support::Folder;
use crate::lock_test::{World, restore_open};
use crate::new_copy_lock_test::{HANG, Trip, lock_now, wait_for};
use crate::restore_lock_test::{held_deletes, sleep};
use crate::support::passphrase;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hoplodex_lib::commands::backups::ops as restoring;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::linked_copies::MakeLinkedCopy;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::services::backups;
use hoplodex_lib::session::lifecycle;
use hoplodex_lib::session::scoped::Target;
use tempfile::TempDir;

// 003 FR-037: the half-made backup is overwritten after the lock, not before
// it, and stays recorded until it is gone, past the backup the lock's close
// makes meanwhile.
#[test]
fn a_stopped_restores_half_made_backup_is_overwritten_after_the_lock() {
    let world = Arc::new(World::new());
    let backup = world.backed_up();
    // A day on, so that the lock's close backs up too.
    world.minutes(24 * 60);
    let folder = world.backup_folder();
    let id = world.database_id();
    let trip = Trip::new(&world.session, &world.machine, lock_now);
    let landing = trip.clone();
    world.events.on_event(move |event, payload| {
        if event == "restore:progress"
            && payload["phase"] == "savingCurrent"
            && payload["processed"].as_u64().unwrap() > 0
        {
            landing.land();
        }
    });
    let (release, held, hold) = held_deletes();
    let _hooks = testing::scope(&folder).before_scratch_delete(hold);

    let left = std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let restoring = scope.spawn(|| restore_open(&world, &backup));
        held.recv_timeout(HANG).expect("the half-made backup's overwrite never reached the hook");
        assert!(
            wait_for(|| restoring.is_finished() && !world.session.is_open()),
            "the lock waited for the overwrite"
        );
        // The lock has returned, its close and backup done, with the delete held.
        trip.finish();
        let left = world.machine.stopped_backups();
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(fs::metadata(&left[0]).unwrap().len() > 0, "nothing was written before the stop");
        assert_eq!(
            backups::list(&folder, &id).unwrap().len(),
            2,
            "the close's own backup wasn't made"
        );
        assert!(
            !world.session.wait_restore_drops(Duration::ZERO),
            "not a delete that quitting waits for"
        );
        drop(release);
        assert_eq!(restoring.join().unwrap().unwrap_err().code, "OPERATION_STOPPED");
        left[0].clone()
    });
    world.events.on_event(|_, _| {});

    assert!(world.session.wait_restore_drops(HANG), "a delete never ended");
    assert!(!left.exists(), "the half-made backup is left");
    assert!(world.machine.stopped_backups().is_empty());
    assert_eq!(world.machine.unfinished_backup(), None);
}

// 042 FR-014, 003 FR-037: a sleep asked before Move here's page check, which
// nothing can interrupt, stops the move without running it.
#[test]
fn a_sleep_before_the_moves_page_check_stops_it_there() {
    let world = World::new();
    world.create();
    let id = world.session.current_id();
    let folder = Folder::new();
    linked::set_exchange_folder(&world.session, &world.machine, id, folder.path()).unwrap();
    let out = TempDir::new().unwrap();
    let path = out.path().join("Other.hoplodex");
    linked::make_linked_copy(
        &world.session,
        &world.machine,
        id,
        &passphrase(),
        MakeLinkedCopy {
            this_name: Some("Desk A".into()),
            name: "Desk C".into(),
            destination: path.clone(),
        },
    )
    .unwrap();
    databases::lock_database(&world.session, id, &world.machine, None).unwrap();
    let before = fs::read(&path).unwrap();
    let trip = Trip::new(&world.session, &world.machine, sleep);
    let landing = trip.clone();
    let checked = Arc::new(AtomicBool::new(false));
    let past_pages = Arc::clone(&checked);
    let hooks = testing::scope(out.path())
        .at_point(Point::CheckingPages, move |_| landing.land())
        .at_point(Point::CheckingCopy, move |_| past_pages.store(true, Ordering::SeqCst));

    let moved = linked::move_linked_copy_here(&world.session, &world.machine, &path, &passphrase());
    trip.finish();
    drop(hooks);

    assert!(!checked.load(Ordering::SeqCst), "the page check ran");
    assert_eq!(moved.expect_err("the copy was moved").code, "OPERATION_STOPPED");
    assert!(fs::read(&path).unwrap() == before, "the copy changed");
}

// 003 FR-037: a quit stops a restore over a database that doesn't open.
#[test]
fn a_quit_stops_a_restore_over_a_damaged_database() {
    let world = World::new();
    let backup = world.backed_up();
    databases::lock_database(&world.session, world.session.current_id(), &world.machine, None)
        .unwrap();
    let before = fs::read(world.path()).unwrap();
    lifecycle::quit(&world.session, &world.machine);

    let restored = restoring::restore_backup(
        &world.session,
        &world.machine,
        &backup,
        &passphrase(),
        Target::At(&world.path_text()),
        false,
        world.session.reach(),
    );

    assert_eq!(restored.expect_err("the restore went through").code, "OPERATION_STOPPED");
    assert!(fs::read(world.path()).unwrap() == before, "the file changed");
}
