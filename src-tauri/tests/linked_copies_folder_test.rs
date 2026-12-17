//! What a linked copy does with files in the exchange folder that are not what
//! they claim to be (041 FR-013, FR-028). Real databases, real files, no mocks.

use std::fs;
use std::path::Path;

use hoplodex_lib::services::link;
use sha2::{Digest, Sha256};

use crate::linked_copies_support::*;
use crate::support;

/// A trio with a firearm, and a file of A's that B and C have not applied.
fn trio_with_a_waiting_file() -> (Folder, Node, Node, Node, String) {
    let folder = Folder::new();
    let a = Node::new(1);
    let id = hoplodex_lib::commands::firearms::ops::create_firearm(
        a.conn(),
        &support::firearm("Colt", "Model", "A1"),
        false,
        None,
    )
    .unwrap()
    .id;
    let uid = text(a.conn(), &format!("SELECT uid FROM firearms WHERE id = {id}"));
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);
    let c = a.make_copy(&folder, 3, "Otter desktop");
    settle(&[&a, &b, &c], &folder);
    a.run(&format!("UPDATE firearms SET notes = 'waiting' WHERE uid = '{uid}'"));
    let name = write(&a, &folder).pop().expect("a file for the others");
    assert!(folder.files().contains(&name));
    (folder, a, b, c, name)
}

/// Puts a database in the file that its key does not open, and a header that
/// names it, signed again with `secret` when given.
fn swap_database(path: &Path, secret: Option<&[u8]>) {
    let file = File::read(path);
    let junk = vec![0x5a; file.database.len()];
    let old = Sha256::digest(&file.database);
    let mut bytes = file.bytes.clone();
    let at = bytes[..file.signed_len].windows(32).position(|w| w == old.as_slice()).unwrap();
    bytes[at..at + 32].copy_from_slice(&Sha256::digest(&junk));
    bytes.truncate(file.signed_len + 64);
    bytes.extend(&junk);
    if let Some(secret) = secret {
        resign(&mut bytes, secret);
    }
    fs::write(path, bytes).unwrap();
}

// 041 FR-028, FR-029: a file in the folder that only claims to be this copy's own
// waiting file is not one: a removal writes on whatever it is.
#[test]
fn a_file_only_named_as_this_copys_own_is_not_written_again() {
    let (folder, a, _b, c, name) = trio_with_a_waiting_file();
    // Its signature does not hold: someone who reaches the folder wrote it.
    swap_database(&folder.file(&name), None);
    link::remove_copy(a.conn(), folder.path(), &c.id()).expect("the removal is written");
    write(&a, &folder);
}

// A damaged file of its own, even one this copy signed, is passed over.
#[test]
fn an_own_waiting_file_that_does_not_open_with_its_key_does_not_stop_a_write() {
    let (folder, a, _b, c, name) = trio_with_a_waiting_file();
    swap_database(&folder.file(&name), Some(&a.sign_secret()));
    link::remove_copy(a.conn(), folder.path(), &c.id()).expect("the removal is written");
    write(&a, &folder);
}
