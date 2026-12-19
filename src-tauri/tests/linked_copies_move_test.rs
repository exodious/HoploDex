//! The moved copy says it is waiting until the others accept the move (042
//! US5-3). Real encrypted databases and a real exchange folder.

use std::fs;

use crate::linked_copies_deferred_test::{Desk, pair};
use crate::linked_copies_support::Folder;
use crate::support::passphrase;

use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{StripStatus, Why};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::session::lifecycle;

fn status(desk: &Desk) -> StripStatus {
    linked::get_link_state(&desk.session, desk.id()).unwrap().status
}

#[test]
fn a_moved_copy_waits_until_the_other_copy_accepts_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    let c = Desk::empty();
    fs::copy(&b.path, &c.path).unwrap();
    linked::move_linked_copy_here(&c.session, &c.machine, &c.path, &passphrase()).unwrap();
    lifecycle::open(&c.session, &c.machine, &c.path, &passphrase(), false).unwrap();
    linked::set_exchange_folder(&c.session, &c.machine, c.id(), folder.path()).unwrap();

    assert_eq!(status(&c), StripStatus::MoveWaiting);
    a.exchange(Why::Now);
    c.exchange(Why::Now);
    assert_eq!(status(&c), StripStatus::MoveWaiting, "seen, not yet accepted");

    a.accept_all();
    a.exchange(Why::Now);
    c.exchange(Why::Now);

    assert_ne!(status(&c), StripStatus::MoveWaiting);
}
