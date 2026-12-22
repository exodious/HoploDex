//! *Apply choices* applies nothing that wasn't shown (042 FR-005): a newer value
//! of anything listed, or of what an added record brings with it, asks again,
//! and a value that reads as it did does not.

use std::collections::BTreeMap;

use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::Folder;
use crate::support::sample_png_bytes;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, Outcome, Why};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::services::link::Choice;

/// A conflict on `CF-1`'s notes, after `then` on the other copy.
fn conflicted(a: &Desk, b: &Desk, then: impl FnOnce()) {
    b.add("Anvil", "CF-1");
    converge(&[a, b]);
    a.set_notes(a.id_of("CF-1"), "from A");
    b.set_notes(b.id_of("CF-1"), "from B");
    then();
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
}

/// The rows as the page lists them, each chosen `to`.
fn shown(desk: &Desk, to: Choice) -> BTreeMap<String, Choice> {
    linked::list_conflicts(&desk.session, desk.id())
        .unwrap()
        .into_iter()
        .map(|row| (row.key, to))
        .collect()
}

fn settle(desk: &Desk, choices: BTreeMap<String, Choice>) -> Outcome {
    linked::settle_conflicts(&desk.session, &desk.machine, desk.id(), choices).unwrap()
}

fn add_photo(desk: &Desk, serial: &str) {
    let record = RecordRef::Firearm(desk.id_of(serial));
    desk.session
        .write(desk.id(), |conn| {
            photos::add_photo(conn, record, &sample_png_bytes(), "new.png").map(drop)
        })
        .unwrap();
}

/// A settle that came back because something newer arrived.
fn asked_again(a: &Desk, choices: BTreeMap<String, Choice>) {
    let outcome = settle(a, choices);
    assert_eq!(outcome.result, Cycle::Conflicts);
    assert!(outcome.arrived);
    assert_eq!(a.notes(a.id_of("CF-1")).as_deref(), Some("from A"), "nothing is applied");
}

#[test]
fn a_later_edit_of_a_listed_new_record_is_asked_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, || {
        b.add("Anvil", "LATE-1");
    });
    let choices = shown(&a, Choice::Theirs);
    b.set_notes(b.id_of("LATE-1"), "edited since");
    b.exchange(Why::Now);

    asked_again(&a, choices);
    assert!(!a.has_serial("LATE-1"));

    // Once shown, it applies.
    assert_eq!(settle(&a, shown(&a, Choice::Theirs)).result, Cycle::Applied);
    assert_eq!(a.notes(a.id_of("LATE-1")).as_deref(), Some("edited since"));
}

#[test]
fn a_later_photo_of_a_listed_new_record_is_asked_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, || {
        b.add("Anvil", "LATE-1");
    });
    let choices = shown(&a, Choice::Theirs);
    add_photo(&b, "LATE-1");
    b.exchange(Why::Now);

    asked_again(&a, choices);
    assert!(!a.has_serial("LATE-1"));
}

#[test]
fn a_later_photo_of_a_record_asked_to_be_brought_back_is_asked_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "BK-1");
    // The main photo is a value of the record itself, so it has one already.
    add_photo(&b, "BK-1");
    converge(&[&a, &b]);
    let gone = a.id_of("BK-1");
    a.session.write(a.id(), |conn| firearms::delete_firearm(conn, gone, true).map(|_| ())).unwrap();
    add_photo(&b, "BK-1");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let choices = shown(&a, Choice::Theirs);
    // The row already says "photo added", so it reads the same with another.
    add_photo(&b, "BK-1");
    b.exchange(Why::Now);

    let outcome = settle(&a, choices);
    assert_eq!(outcome.result, Cycle::Conflicts);
    assert!(outcome.arrived);
    assert!(!a.has_serial("BK-1"), "brought back with a photo nobody was shown");
}

/// The other copy takes this one's edit of `CF-1` in, keeping its own, so that
/// here its value is no longer a conflict.
fn answered_there(b: &Desk) {
    assert_eq!(b.exchange(Why::Now), Cycle::Conflicts);
    assert_eq!(settle(b, shown(b, Choice::Mine)).result, Cycle::Applied);
}

#[test]
fn a_listed_conflict_now_clean_with_the_same_value_applies() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, || {});
    let choices = shown(&a, Choice::Theirs);
    answered_there(&b);

    assert_eq!(settle(&a, choices).result, Cycle::Applied);
    assert_eq!(a.notes(a.id_of("CF-1")).as_deref(), Some("from B"));
}

#[test]
fn a_listed_conflict_now_clean_with_a_newer_value_is_asked_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, || {});
    let choices = shown(&a, Choice::Theirs);
    answered_there(&b);
    b.set_notes(b.id_of("CF-1"), "newer");
    b.exchange(Why::Now);

    asked_again(&a, choices);
}
