//! What happens while a cycle or a Settle is running: a file that arrives after
//! the changes were listed, and a save made before the cycle has finished
//! (042 FR-004, FR-010, decision 1a). Real encrypted databases and a real
//! exchange folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::Folder;
use crate::support;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, Why};
use hoplodex_lib::services::link::Choice;
use hoplodex_lib::services::link::testing::{Step, run_at};
use hoplodex_lib::session::lifecycle;

fn files(folder: &Folder) -> BTreeSet<PathBuf> {
    std::fs::read_dir(folder.path()).unwrap().map(|e| e.unwrap().path()).collect()
}

/// Has `desk` send what it saved, and keeps the file out of the folder until
/// the returned closure puts it there.
fn held_back(folder: &Folder, desk: &Desk) -> impl Fn() + use<> {
    let before = files(folder);
    desk.exchange(Why::Now);
    let new: Vec<PathBuf> = files(folder).difference(&before).cloned().collect();
    assert_eq!(new.len(), 1, "one new file: {new:?}");
    let (file, aside) = (new[0].clone(), new[0].with_extension("aside"));
    std::fs::rename(&file, &aside).unwrap();
    move || {
        let _ = std::fs::rename(&aside, &file);
    }
}

#[test]
fn a_file_arriving_while_a_cycle_applies_is_applied_and_listed_with_the_rest() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "LT-1");
    b.exchange(Why::Now);
    b.add("Bellows", "LT-2");
    let arrive = held_back(&folder, &b);

    let hook = run_at(Step::BeforeApplyCommit, arrive);
    assert_eq!(a.exchange(Why::Now), Cycle::Deferred, "the list of changes is out of date");
    drop(hook);
    assert!(!a.has_serial("LT-1"), "nothing applied without being listed");

    assert_eq!(a.exchange(Why::NewFile), Cycle::Applied);
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().unwrap();
    assert_eq!(summary.new.len(), 2, "{summary:?}");
}

#[test]
fn a_file_arriving_while_settling_asks_for_a_retry() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Anvil", "LT-3");
    converge(&[&a, &b]);
    let mine = a.id_of("LT-3");
    a.set_notes(mine, "from A");
    b.set_notes(shared, "from B");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();
    let choices = BTreeMap::from([(key, Choice::Theirs)]);
    b.add("Anvil", "LT-4");
    let arrive = held_back(&folder, &b);

    let hook = run_at(Step::BeforeApplyCommit, arrive);
    let err = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices.clone())
        .expect_err("a file arrived");
    drop(hook);
    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
    assert!(!err.message.contains("form"), "no form is open: {}", err.message);
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "nothing applied");

    let again = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices.clone()).unwrap();
    assert_eq!(again.result, Cycle::Conflicts);
    assert_eq!(a.notes(mine).as_deref(), Some("from A"));
    linked::list_conflicts(&a.session, a.id()).unwrap(); // shown
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();
    assert_eq!(a.notes(mine).as_deref(), Some("from B"));
    assert!(a.has_serial("LT-4"));
}

#[test]
fn a_save_made_before_the_cycle_has_finished_is_sent_after_the_quiet_stretch() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "LT-5");

    // Once the file is written, the clock is read for the cycle's own rows, then
    // when the cycle keeps what it found, with the database free again.
    let (session, clock) = (a.session.clone(), a.clock.clone());
    let hook = run_at(Step::Renamed, move || {
        let session = session.clone();
        clock.on_reading(1, move || {
            session
                .write(session.current_id(), |conn| {
                    let input = support::firearm("Marigold", "Anvil", "LT-6");
                    firearms::create_firearm(conn, &input, false, None).map(drop)
                })
                .unwrap();
        });
    });
    a.exchange(Why::Now);
    drop(hook);
    assert!(a.has_serial("LT-6"), "the save happened during the cycle");

    let before = files(&folder);
    a.clock.advance(jiff::SignedDuration::from_secs(5 * 60));
    lifecycle::exchange_tick(&a.session, &a.machine);
    assert!(files(&folder).difference(&before).next().is_some(), "the save was never sent");
}
