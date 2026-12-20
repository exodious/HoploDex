//! More files in the exchange folder than a scan reads (042 FR-027): writing
//! and cycles still refuse, removing a copy and unlinking go ahead. Real
//! files, planted at a linked copy's name so they are read.

use crate::linked_copies_deferred_test::{Desk, pair};
use crate::linked_copies_support::Folder;

use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, Why};
use hoplodex_lib::services::link::{Answer, CopyState};

/// Far more than a scan reads, so that what it remembers of them doesn't bring
/// the folder under the limit during a test.
const MANY: u64 = 6_000;

fn copy_id(desk: &Desk, this: bool) -> String {
    let state = linked::get_link_state(&desk.session, desk.id()).unwrap();
    state.copies.into_iter().find(|c| c.is_this_copy == this).expect("the copy").id
}

fn plant(folder: &Folder, copy: &str) {
    for number in 0..MANY {
        let name = format!("{copy}-{}.hoplodex-changes", 1_000_000 + number);
        std::fs::write(folder.path().join(name), b"junk").unwrap();
    }
}

fn files_of(folder: &Folder, copy: &str) -> usize {
    std::fs::read_dir(folder.path())
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(copy))
        .count()
}

#[test]
fn an_exchange_refuses_to_write_over_the_limit() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    plant(&folder, &copy_id(&a, true));
    a.add("Anvil", "OL-1");
    let before = files_of(&folder, &copy_id(&a, true));

    let outcome = linked::exchange(&a.session, &a.machine, Why::Now).unwrap();

    assert_eq!(outcome.result, Cycle::Nothing, "nothing is written from part of the folder");
    assert_eq!(files_of(&folder, &copy_id(&a, true)), before, "nothing written or tidied");
}

#[test]
fn removing_a_copy_goes_ahead_over_the_limit_and_deletes_its_files_by_name() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let (mine, theirs) = (copy_id(&a, true), copy_id(&a, false));
    b.add("Anvil", "OL-2");
    b.exchange(Why::Now);
    plant(&folder, &mine);
    assert!(files_of(&folder, &theirs) > 0);

    linked::remove_linked_copy(&a.session, &a.machine, a.id(), &theirs).unwrap();

    assert_eq!(files_of(&folder, &theirs), 0);
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    let removed = state.copies.iter().find(|c| c.id == theirs);
    assert!(removed.is_none_or(|c| c.state != CopyState::Linked));
}

#[test]
fn unlinking_sends_first_and_goes_ahead_over_the_limit() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = copy_id(&a, true);
    a.add("Anvil", "OL-3");
    plant(&folder, &mine);

    linked::unlink_collection(&a.session, &a.machine, a.id(), true).unwrap();

    assert!(linked::get_link_state(&a.session, a.id()).unwrap().copies.is_empty());
    b.exchange(Why::Now);
    for notice in linked::get_link_state(&b.session, b.id()).unwrap().notices {
        if notice.needs_answer {
            linked::answer_link_notice(&b.session, &b.machine, b.id(), &notice.id, Answer::Accept)
                .unwrap();
        }
    }
    b.exchange(Why::Now);
    assert!(b.has_serial("OL-3"), "the unsent record went before the unlink");
}

#[test]
fn giving_up_on_a_file_goes_ahead_over_the_limit() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let theirs = copy_id(&a, false);
    plant(&folder, &theirs);

    linked::give_up_file(&a.session, a.id(), &theirs, 1_000_000).unwrap();
}

// 042 FR-027, FR-011: a folder full of names planted for a known copy is looked
// at in batches on a few threads of the folder's, not one thread per name, so a
// cycle holding the session doesn't stall for seconds.
#[test]
fn a_folder_of_planted_names_is_looked_at_on_few_threads() {
    use hoplodex_lib::services::link::testing::folder_threads;
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let theirs = copy_id(&a, false);
    for number in 0..30_000u64 {
        let name = format!("{theirs}-{}.hoplodex-changes", 1_000_000 + number);
        std::fs::write(folder.path().join(name), b"junk").unwrap();
    }
    let before = folder_threads();

    let _ = linked::exchange(&a.session, &a.machine, Why::Now);

    let used = folder_threads() - before;
    assert!(used < 5_000, "{used} threads of the folder's for 30,000 names");
}
