//! Linked copies where something goes wrong: replaced keys, choices to keep,
//! folders that can't be used and work left unfinished (041). Real databases,
//! real files, no mocks.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::mounts::{MountRecordInput, ops as mounts};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db::upgrade::{self, OpenMarker};
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link::{self, Choice, CopyState, RefusalReason, Status};
use rusqlite::Connection;

use crate::linked_copies_support::*;
use crate::support;

fn add_firearm(conn: &Connection) -> String {
    let id = firearms::create_firearm(conn, &support::firearm("Colt", "Model", "A1"), false, None)
        .unwrap()
        .id;
    text(conn, &format!("SELECT uid FROM firearms WHERE id = {id}"))
}

fn id_of(conn: &Connection, table: &str, uid: &str) -> i64 {
    conn.query_row(&format!("SELECT id FROM {table} WHERE uid = ?1"), [uid], |r| r.get(0))
        .unwrap_or_else(|e| panic!("{table} {uid}: {e}"))
}

fn firearm_ref(node: &Node, uid: &str) -> RecordRef {
    RecordRef::Firearm(id_of(node.conn(), "firearms", uid))
}

fn set_notes(node: &Node, uid: &str, notes: &str) {
    node.run(&format!("UPDATE firearms SET notes = '{notes}' WHERE uid = '{uid}'"));
}

/// A collection with one firearm, linked: A on computer 1, B on computer 2.
fn linked_pair() -> (Folder, Node, Node, String) {
    let folder = Folder::new();
    let a = Node::new(1);
    let uid = add_firearm(a.conn());
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);
    (folder, a, b, uid)
}

fn linked_trio() -> (Folder, Node, Node, Node, String) {
    let (folder, a, b, uid) = linked_pair();
    let c = a.make_copy(&folder, 3, "Otter desktop");
    settle(&[&a, &b, &c], &folder);
    (folder, a, b, c, uid)
}

fn only(mut written: Vec<String>) -> String {
    assert_eq!(written.len(), 1, "{written:?}");
    written.remove(0)
}

fn refused(node: &Node, folder: &Folder, name: &str) -> Option<RefusalReason> {
    compare(node, folder).refused.into_iter().find(|(file, _)| file == name).map(|(_, why)| why)
}

fn state_of(node: &Node, copy: &str) -> CopyState {
    link::copies(node.conn()).unwrap().into_iter().find(|c| c.id == copy).unwrap().state
}

// --- Replaced keys --------------------------------------------------------------

/// A signing secret and receiving key, as someone who kept them would use them.
struct Held {
    sign: Vec<u8>,
    public: [u8; 32],
    receive: [u8; 32],
}

impl Held {
    fn new(seed: u8) -> Self {
        let sign = vec![seed; 32];
        Self { public: public_of(&sign), sign, receive: [seed; 32] }
    }

    /// What `reader` lists for `copy` now, with its secret.
    fn listed(reader: &Node, copy: &str, sign: Vec<u8>) -> Self {
        let column = |name: &str| -> [u8; 32] {
            blob(reader.conn(), &format!("SELECT {name} FROM link_copy WHERE copy_id = '{copy}'"))
                .try_into()
                .unwrap()
        };
        Self { public: column("sign_public"), receive: column("receive_public"), sign }
    }

    fn signature(&self, message: &[u8]) -> [u8; 64] {
        SigningKey::from_bytes(self.sign.as_slice().try_into().unwrap()).sign(message).to_bytes()
    }
}

fn public_of(secret: &[u8]) -> [u8; 32] {
    SigningKey::from_bytes(secret.try_into().unwrap()).verifying_key().to_bytes()
}

/// Rewrites the file `name` with `replacement` as its only key replacement,
/// signed with `signer`.
fn forge(folder: &Folder, name: &str, replacement: Option<(&Held, &Held)>, signer: &Held) {
    const ENTRY: usize = 1 + 8 + 4 * 32 + 2 * 64;
    let file = File::read(&folder.file(name));
    let after = REPLACEMENTS_AT + 4 + file.replacements.len() * ENTRY;
    let mut bytes = file.bytes[..REPLACEMENTS_AT].to_vec();
    bytes.extend(u32::from(replacement.is_some()).to_be_bytes());
    if let Some((old, new)) = replacement {
        let mut fields = vec![2u8];
        fields.extend(1u64.to_be_bytes());
        for key in [old.public, old.receive, new.public, new.receive] {
            fields.extend(key);
        }
        let message =
            [b"HoploDex key replacement v1".as_slice(), &file.link, &file.writer, &fields].concat();
        bytes.extend(fields);
        bytes.extend(old.signature(&message));
        bytes.extend(new.signature(&message));
    }
    bytes.extend(&file.bytes[after..file.signed_len]);
    let header = (bytes.len() - PREAMBLE) as u32;
    bytes[10..14].copy_from_slice(&header.to_be_bytes());
    bytes.extend([0; 64]);
    bytes.extend(&file.database);
    resign(&mut bytes, &signer.sign);
    fs::write(folder.file(name), bytes).unwrap();
}

// 041 FR-027, FR-038: what the maker kept of a new copy's first keys signs
// nothing once the copy has replaced them.
#[test]
fn a_new_copys_replaced_first_keys_sign_nothing() {
    for path in ["in its own replacement", "beside a later file"] {
        let (folder, a, c, gun) = linked_pair();
        let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Target");
        let peeked = support::peek(&unopened);
        let id = text(&peeked, "SELECT copy_id FROM link_self");
        let first = Held::listed(&a, &id, blob(&peeked, "SELECT sign_secret FROM link_self"));
        drop(peeked);
        take_turn(&a, &folder);
        take_turn(&c, &folder);
        let mut d = Node::file_at(&unopened, 3);
        d.open();
        set_notes(&d, &gun, "from D");
        let name = only(write(&d, &folder));
        set_notes(&d, &gun, "from D again");
        let later = only(write(&d, &folder));
        compare(&c, &folder);

        if path == "in its own replacement" {
            forge(&folder, &name, Some((&Held::new(7), &first)), &first);
        } else {
            let attacker = Held::new(9);
            forge(&folder, &name, None, &first);
            forge(&folder, &later, Some((&first, &attacker)), &attacker);
        }
        assert_eq!(refused(&c, &folder, &name), Some(RefusalReason::Signature), "{path}");
    }
}

// 041 FR-027, FR-038: what a copy wrote before it moved still applies, but its
// old keys vouch for nothing beside a replacement of an attacker's own.
#[test]
fn a_moved_copys_old_keys_take_only_what_it_wrote_before_the_move() {
    let (folder, a, mut b, gun) = linked_pair();
    let old = Held::listed(&a, &b.id(), b.sign_secret());
    set_notes(&b, &gun, "before the move");
    let waiting = only(write(&b, &folder));
    b.close();
    let mut moved = Node::file_at(&b.path, 3);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    set_notes(&moved, &gun, "after the move");
    let first = only(write(&moved, &folder));
    compare(&a, &folder);
    accept_all(&a, &folder);
    assert_eq!(refused(&a, &folder, &waiting), None, "written before the move");
    set_notes(&moved, &gun, "and again");
    let second = only(write(&moved, &folder));

    let attacker = Held::new(9);
    forge(&folder, &first, None, &old);
    forge(&folder, &second, Some((&old, &attacker)), &attacker);
    assert_eq!(refused(&a, &folder, &first), Some(RefusalReason::Signature));
}

// 041 FR-027, FR-030: another copy can't pass on a notice signed with keys that
// were replaced.
#[test]
fn a_replaced_key_signs_no_notice_passed_on_by_another_copy() {
    let (folder, a, c, _) = linked_pair();
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Target");
    let peeked = support::peek(&unopened);
    let id = text(&peeked, "SELECT copy_id FROM link_self");
    let first = blob(&peeked, "SELECT sign_secret FROM link_self");
    drop(peeked);
    take_turn(&a, &folder);
    take_turn(&c, &folder);
    let mut d = Node::file_at(&unopened, 3);
    d.open();
    settle(&[&a, &c, &d], &folder);

    let link_id = id_bytes(&text(a.conn(), "SELECT link_id FROM link_self"));
    let message = [
        b"HoploDex link notice v1".as_slice(),
        &link_id,
        b"left",
        id.as_bytes(),
        id.as_bytes(),
        &1u64.to_be_bytes(),
        &0u64.to_be_bytes(),
    ]
    .concat();
    let signature = SigningKey::from_bytes(first.as_slice().try_into().unwrap()).sign(&message);
    a.run(&format!(
        "INSERT INTO link_notice (id, kind, about_copy, by_copy, at, signature)
         VALUES ('forged', 'left', '{id}', '{id}', '1970-01-01T00:00:01Z', x'{}')",
        hex(&signature.to_bytes())
    ));
    write(&a, &folder);
    compare(&c, &folder);
    assert_eq!(state_of(&c, &id), CopyState::Linked);
}

// 041 FR-005, FR-039: a computer whose copy left the link can be linked again.
#[test]
fn a_computer_whose_copy_left_takes_a_new_one() {
    let (folder, a, b, _) = linked_pair();
    link::unlink(b.conn(), folder.path()).unwrap();
    take_turn(&a, &folder);
    a.make_copy(&folder, 2, "Again");
}

// --- Choices ----------------------------------------------------------------------

fn add_photo(node: &Node, firearm: &str) -> i64 {
    let owner = firearm_ref(node, firearm);
    photos::add_photo(node.conn(), owner, &support::sample_png_bytes(), "photo.png").unwrap().id
}

fn main_photo(node: &Node) -> String {
    text(node.conn(), "SELECT p.uid FROM firearms f JOIN photos p ON p.id = f.thumbnail_photo_id")
}

// 041 FR-019: keeping this copy's main photo holds although the other copy's
// new one is taken.
#[test]
fn a_kept_main_photo_stays_when_the_others_new_photo_is_taken() {
    let (folder, a, b, gun) = linked_pair();
    add_photo(&a, &gun);
    add_photo(&a, &gun);
    settle(&[&a, &b], &folder);
    let added = add_photo(&a, &gun);
    photos::set_thumbnail_photo(a.conn(), firearm_ref(&a, &gun), added).unwrap();
    let second: i64 = b
        .conn()
        .query_row("SELECT id FROM photos ORDER BY sort_order DESC LIMIT 1", [], |r| r.get(0))
        .unwrap();
    photos::set_thumbnail_photo(b.conn(), firearm_ref(&b, &gun), second).unwrap();
    let mine = main_photo(&b);
    write(&a, &folder);
    let found = compare(&b, &folder);
    assert_eq!(change(&found, &gun, "mainPhoto").map(|c| c.status), Some(Status::Conflict));
    apply(&b, &folder, &choose_conflicts(&found, Choice::Mine));
    assert_eq!(main_photo(&b), mine);
    assert_eq!(count(b.conn(), "photos"), 3);
}

// 041 FR-018, FR-019: a kept record keeps a photo the other copy deleted before
// deleting the record.
#[test]
fn a_kept_record_keeps_the_photos_deleted_before_it() {
    let (folder, a, b, gun) = linked_pair();
    let photo = add_photo(&a, &gun);
    settle(&[&a, &b], &folder);
    photos::delete_photo(a.conn(), photo, true).unwrap();
    firearms::delete_firearm(a.conn(), id_of(a.conn(), "firearms", &gun), true).unwrap();
    write(&a, &folder);
    let found = compare(&b, &folder);
    let key = change(&found, &gun, "deleted").unwrap().key.clone();
    apply(&b, &folder, &BTreeMap::from([(key, Choice::Mine)]));
    assert_eq!(count(b.conn(), "photos"), 1);
    write(&b, &folder);
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);
}

/// A deletes `uid` while B has newly pointed something at it: B is asked, and
/// either choice leaves the copies the same.
fn deleted_under_a_new_pointer(folder: &Folder, a: &Node, b: &Node, uid: &str, choice: Choice) {
    write(a, folder);
    let found = compare(b, folder);
    assert_eq!(change(&found, uid, "deleted").map(|c| c.status), Some(Status::Conflict));
    apply(b, folder, &choose_conflicts(&found, choice));
    write(b, folder);
    settle(&[a, b], folder);
    assert_same(a, b);
}

// 041 FR-018: a location, mount host or policy this copy has newly pointed
// something at is not deleted without a choice.
#[test]
fn a_delete_under_a_new_pointer_is_a_conflict() {
    for choice in [Choice::Mine, Choice::Theirs] {
        let kept = i64::from(choice == Choice::Mine);

        let (folder, a, b, gun) = linked_pair();
        let input = StorageLocationInput { name: "Safe".into(), notes: None };
        let id = locations::create_storage_location(a.conn(), &input).unwrap().id;
        let place = text(a.conn(), "SELECT uid FROM storage_locations");
        settle(&[&a, &b], &folder);
        let here = id_of(b.conn(), "storage_locations", &place);
        locations::move_to_storage_location(b.conn(), &[firearm_ref(&b, &gun)], Some(here))
            .unwrap();
        locations::delete_storage_location(a.conn(), id, None).unwrap();
        deleted_under_a_new_pointer(&folder, &a, &b, &place, choice);
        let in_place = "SELECT count(*) FROM firearms WHERE storage_location_id IS NOT NULL";
        assert_eq!(a.conn().query_row(in_place, [], |r| r.get::<_, i64>(0)).unwrap(), kept);

        let (folder, a, b, gun) = linked_pair();
        accessories::create_accessory(a.conn(), &support::accessory("Leupold", "Model"), None)
            .unwrap();
        settle(&[&a, &b], &folder);
        let item = b.conn().query_row("SELECT id FROM accessories", [], |r| r.get(0)).unwrap();
        let input = MountRecordInput {
            item: RecordRef::Accessory(item),
            host: Some(firearm_ref(&b, &gun)),
        };
        mounts::mount_record(b.conn(), &input).unwrap();
        firearms::delete_firearm(a.conn(), id_of(a.conn(), "firearms", &gun), true).unwrap();
        deleted_under_a_new_pointer(&folder, &a, &b, &gun, choice);
        assert_eq!(count(a.conn(), "mounts"), kept);

        let (folder, a, b, gun) = linked_pair();
        let input = support::policy("Cover", "2026-01-01", "2027-01-01", None);
        let id = insurance::create_policy(a.conn(), &input).unwrap().id;
        let policy = text(a.conn(), "SELECT uid FROM insurance_policies");
        settle(&[&a, &b], &folder);
        let firearm = id_of(b.conn(), "firearms", &gun);
        let here = id_of(b.conn(), "insurance_policies", &policy);
        insurance::assign_firearm_coverage(b.conn(), firearm, Some(here), Some(500)).unwrap();
        insurance::delete_policy(a.conn(), id, true, None).unwrap();
        deleted_under_a_new_pointer(&folder, &a, &b, &policy, choice);
        assert_eq!(count(a.conn(), "insurance_policies"), kept);
    }
}

// --- Removing, failing and finishing ---------------------------------------------

// 041 FR-030: accepting a removal also removes the copies the removed one made
// that were never opened.
#[test]
fn an_accepted_removal_takes_the_never_opened_copies_with_it() {
    let (folder, a, b, c, _) = linked_trio();
    let (_dir, unopened) = c.make_unopened(&folder, "Heron", "Never opened");
    let never = text(&support::peek(&unopened), "SELECT copy_id FROM link_self");
    take_turn(&c, &folder);
    compare(&a, &folder);
    accept_all(&a, &folder);
    link::remove_copy(b.conn(), folder.path(), &c.id()).unwrap();
    compare(&a, &folder);
    accept_all(&a, &folder);
    assert_eq!(state_of(&a, &never), CopyState::Removed);
}

// 041 FR-002, FR-025: a copy or an unlinking that fails leaves no link state.
#[test]
fn a_failed_copy_or_unlinking_is_taken_back() {
    let folder = Folder::new();
    let missing = folder.path().join("not here");
    let make = |node: &Node, destination: &Path, exchange: &Path| {
        link::make_copy(
            node.conn(),
            &node.machine,
            &support::passphrase(),
            destination,
            exchange,
            "This",
            "That",
        )
    };

    let alone = Node::new(1);
    make(&alone, &missing.join("Mine.hoplodex"), folder.path()).unwrap_err();
    assert_eq!(LINK_TABLES.iter().map(|t| count(alone.conn(), t)).sum::<i64>(), 0);

    let (folder, a, b, _) = linked_pair();
    let destination = a.dir.path().join("Other.hoplodex");
    make(&a, &destination, &missing).unwrap_err();
    assert!(!destination.exists());
    assert_eq!(link::copies(a.conn()).unwrap().len(), 2);

    link::unlink(a.conn(), &missing).unwrap_err();
    write(&a, &folder);
    compare(&b, &folder);
    assert_eq!(state_of(&b, &a.id()), CopyState::Linked);
}

// 041 FR-031: a re-issue the folder stopped is finished by the next write.
#[test]
fn a_stopped_re_issue_is_finished_by_the_next_write() {
    let (folder, a, _b, c, gun) = linked_trio();
    set_notes(&a, &gun, "waiting");
    let original = only(write(&a, &folder));
    link::remove_copy(a.conn(), &folder.path().join("not here"), &c.id()).unwrap_err();
    write(&a, &folder);
    assert!(!folder.files().contains(&original));
    assert!(
        folder
            .files()
            .iter()
            .any(|name| File::read(&folder.file(name)).reissues == number_of(&original))
    );
}

// 041 FR-040: writing to a folder without a waiting file keeps its key, so it
// is still deleted once applied.
#[test]
fn a_write_to_another_folder_keeps_the_waiting_files_keys() {
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "waiting");
    let name = only(write(&a, &folder));
    write(&a, &Folder::new());
    let witness = Witness::on(folder.file(&name));
    settle(&[&b, &a], &folder);
    witness.assert_wiped();
}

// 041 FR-008: a backup that is upgraded into a database of its own is unlinked
// with its stamp.
#[test]
fn an_upgrade_that_takes_a_backup_stamp_unlinks() {
    let (_folder, a, _b, _) = linked_pair();
    let marker = OpenMarker::now(&a.machine).taking_backup_stamp_as("f".repeat(32));
    upgrade::upgrade(a.conn(), &[], Some(&marker), &mut |_, _| {}).unwrap();
    assert_eq!(LINK_TABLES.iter().map(|t| count(a.conn(), t)).sum::<i64>(), 0);
}

// 041 FR-032, FR-033: a working database a stopped process left beside the
// collection is securely deleted at the next write; another collection's stays.
#[test]
fn a_left_over_working_database_is_deleted_at_the_next_write() {
    let (folder, a, _b, _) = linked_pair();
    let id = text(a.conn(), "SELECT database_id FROM app_state");
    let working = |id: &str, suffix: &str| {
        let path = a.dir.path().join(format!(".link-{id}-0123456789abcdef.hoplodex{suffix}"));
        fs::write(&path, b"left over").unwrap();
        path
    };
    let left = [working(&id, ""), working(&id, "-journal")].map(Witness::on);
    let other = working(&"0".repeat(32), "");
    write(&a, &folder);
    for witness in left {
        witness.assert_wiped();
    }
    assert!(other.exists());
}
