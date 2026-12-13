//! A linked copy put back from an old backup (041 FR-023). Real databases.

use std::collections::BTreeMap;
use std::fs;

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::services::link::Problem;

use crate::linked_copies_support::*;
use crate::support;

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
