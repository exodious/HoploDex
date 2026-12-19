//! A lock, a close and a sleep don't wait for an exchange folder that hangs
//! (003 FR-037, 042 FR-011). The folder is a real one that stops answering:
//! nothing the app does in it comes back until the test lets go.

use std::time::{Duration, Instant};

use crate::linked_copies_deferred_test::{Desk, pair};
use crate::linked_copies_support::Folder;

use hoplodex_lib::commands::linked_copies::Why;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::services::link::testing::never_answers;
use hoplodex_lib::session::{SessionId, lifecycle};

/// The longest a close may take here: what the immediate close waits.
const LIMIT: Duration = Duration::from_secs(10);

fn not_sent(desk: &Desk) -> usize {
    desk.events.payloads("notice").iter().filter(|n| n["kind"] == "changesNotSent").count()
}

/// Runs `work`, failing rather than hanging with it.
fn within<T: Send + 'static>(limit: Duration, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(work()));
    finished.recv_timeout(limit).expect("it waited for the folder that hangs")
}

fn lock(desk: &Desk) -> std::thread::JoinHandle<()> {
    let (session, machine, id) = (desk.session.clone(), desk.machine.clone(), desk.id());
    std::thread::spawn(move || {
        lifecycle::close_normal(&session, id, &machine, CloseReason::LockedByUser).unwrap();
    })
}

#[test]
fn a_lock_gives_up_on_a_folder_that_hangs_and_says_nothing_was_sent() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "HG-1");
    let _hung = never_answers(folder.path());

    let locking = lock(&a);
    within(LIMIT, move || locking.join().unwrap());

    assert_eq!(a.session.current_id(), SessionId::NONE);
    assert_eq!(not_sent(&a), 1);
}

#[test]
fn a_sleep_during_a_send_that_hangs_closes_at_once() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "HG-2");
    let _hung = never_answers(folder.path());
    let locking = lock(&a);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!locking.is_finished(), "the send is waiting on the folder");

    let (session, machine) = (a.session.clone(), a.machine.clone());
    let asked = Instant::now();
    within(LIMIT, move || lifecycle::will_sleep(&session, &machine));
    within(LIMIT, move || locking.join().unwrap());

    assert!(asked.elapsed() < Duration::from_secs(2), "stopped, not timed out");
    assert_eq!(a.session.current_id(), SessionId::NONE);
    assert_eq!(not_sent(&a), 1);
}

#[test]
fn a_lock_during_a_cycle_that_hangs_does_not_wait_for_it() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "HG-3");
    let _hung = never_answers(folder.path());
    let (session, machine) = (a.session.clone(), a.machine.clone());
    let cycle = std::thread::spawn(move || {
        let _ = linked::exchange(&session, &machine, Why::Now);
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(!cycle.is_finished(), "the cycle is waiting on the folder");

    let locking = lock(&a);
    within(LIMIT, move || {
        cycle.join().unwrap();
        locking.join().unwrap();
    });

    assert_eq!(a.session.current_id(), SessionId::NONE);
}
