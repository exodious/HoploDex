//! Linked copies where something goes wrong: replaced keys, choices to keep,
//! folders that can't be used and work left unfinished (041). Real databases,
//! real files, no mocks.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ed25519_dalek::{Signer, SigningKey};
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::firearms::{DisposeInput, ops as firearms};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::mounts::{MountRecordInput, ops as mounts};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db::upgrade::{self, OpenMarker};
use hoplodex_lib::models::firearm::DispositionType;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::link::{self, Choice, CopyState, RefusalReason, Status};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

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

// --- Order of saving --------------------------------------------------------------

/// What A did since the two agreed is what B ends with, however it arrives.
fn arrives_whole(folder: &Folder, a: &Node, b: &Node) {
    write(a, folder);
    let found = compare(b, folder);
    apply(b, folder, &choose_conflicts(&found, Choice::Theirs));
    assert_same(a, b);
}

fn add_location(node: &Node, name: &str) -> String {
    let input = StorageLocationInput { name: name.into(), notes: None };
    let id = locations::create_storage_location(node.conn(), &input).unwrap().id;
    text(node.conn(), &format!("SELECT uid FROM storage_locations WHERE id = {id}"))
}

fn add_policy(node: &Node, name: &str, start: &str, end: &str) -> String {
    let input = support::policy(name, start, end, Some(1000));
    let id = insurance::create_policy(node.conn(), &input).unwrap().id;
    text(node.conn(), &format!("SELECT uid FROM insurance_policies WHERE id = {id}"))
}

// 041 FR-017: a renewed, replaced or re-created policy applies.
#[test]
fn a_policy_that_made_room_for_another_applies() {
    for way in ["ended early", "deleted", "renamed"] {
        let (folder, a, b, _) = linked_pair();
        let old = add_policy(&a, "Home", "2026-01-01", "2027-01-01");
        settle(&[&a, &b], &folder);
        let new_name = match way {
            "ended early" => {
                a.run("UPDATE insurance_policies SET effective_end_date = '2026-06-01'");
                "Renewal"
            }
            "deleted" => {
                let id = id_of(a.conn(), "insurance_policies", &old);
                insurance::delete_policy(a.conn(), id, true, None).unwrap();
                "Home"
            }
            _ => {
                a.run(
                    "UPDATE insurance_policies
                     SET name = 'Old', effective_end_date = '2026-06-01'",
                );
                "Home"
            }
        };
        add_policy(&a, new_name, "2026-06-01", "2027-06-01");
        arrives_whole(&folder, &a, &b);
    }
}

// 041 FR-017: names passed from one location to another arrive as they are.
#[test]
fn location_names_passed_on_apply() {
    for way in ["renamed", "deleted", "swapped"] {
        let (folder, a, b, _) = linked_pair();
        let home = add_location(&a, "Home");
        let shed = add_location(&a, "Shed");
        settle(&[&a, &b], &folder);
        let rename = |uid: &str, name: &str| {
            a.run(&format!("UPDATE storage_locations SET name = '{name}' WHERE uid = '{uid}'"));
        };
        match way {
            "renamed" => {
                rename(&home, "Old home");
                add_location(&a, "Home");
            }
            "deleted" => {
                let id = id_of(a.conn(), "storage_locations", &home);
                locations::delete_storage_location(a.conn(), id, None).unwrap();
                add_location(&a, "Home");
            }
            _ => {
                rename(&home, "Between");
                rename(&shed, "Home");
                rename(&home, "Shed");
            }
        }
        arrives_whole(&folder, &a, &b);
    }
}

// 041 FR-017: a serial number or nickname given up is free for the next record,
// new or not.
#[test]
fn serials_and_nicknames_passed_on_apply() {
    let (folder, a, b, first) = linked_pair();
    let mut guns = vec![first];
    for n in 2..=8 {
        let input = support::firearm("Colt", "Model", &format!("A{n}"));
        let id = firearms::create_firearm(a.conn(), &input, false, None).unwrap().id;
        guns.push(text(a.conn(), &format!("SELECT uid FROM firearms WHERE id = {id}")));
    }
    for (n, uid) in guns.iter().enumerate() {
        a.run(&format!("UPDATE firearms SET nickname = 'N{n}' WHERE uid = '{uid}'"));
    }
    settle(&[&a, &b], &folder);
    // Each takes the serial number and nickname of the one before it.
    for (n, uid) in guns.iter().enumerate().rev() {
        a.run(&format!(
            "UPDATE firearms SET nickname = NULL, serial_number = 'A{}' WHERE uid = '{uid}';
             UPDATE firearms SET nickname = 'N{}' WHERE uid = '{uid}'",
            n + 2,
            n + 1
        ));
    }
    let mut input = support::firearm("Colt", "Model", "A1");
    input.nickname = Some("N0".into());
    firearms::create_firearm(a.conn(), &input, false, None).unwrap();
    arrives_whole(&folder, &a, &b);
}

// 041 FR-017: mounts turned the other way round apply.
#[test]
fn reversed_mounts_apply() {
    let (folder, a, b, _) = linked_pair();
    // Several pairs, since the order they are saved in is by identifier.
    let pairs: Vec<[i64; 2]> = (0..8)
        .map(|n| {
            [0, 1].map(|half| {
                let input = support::accessory("Maker", &format!("M{n}-{half}"));
                accessories::create_accessory(a.conn(), &input, None).unwrap().id
            })
        })
        .collect();
    let mount = |item: i64, host: Option<i64>| {
        let input = MountRecordInput {
            item: RecordRef::Accessory(item),
            host: host.map(RecordRef::Accessory),
        };
        mounts::mount_record(a.conn(), &input).unwrap();
    };
    for [x, y] in &pairs {
        mount(*x, Some(*y));
    }
    settle(&[&a, &b], &folder);
    for [x, y] in &pairs {
        mount(*x, None);
        mount(*y, Some(*x));
    }
    arrives_whole(&folder, &a, &b);
}

// 041 FR-018: a copy that chose nothing doesn't send again what points at a
// record another copy kept.
#[test]
fn only_the_copy_that_chose_to_keep_sends_pointers_again() {
    let (folder, a, b, c, first) = linked_trio();
    let second = add_firearm_numbered(&a, "A2");
    let safe = add_location(&a, "Safe");
    let attic = add_location(&a, "Attic");
    settle(&[&a, &b, &c], &folder);
    let store = |node: &Node, firearm: &str, place: &str| {
        let place = id_of(node.conn(), "storage_locations", place);
        locations::move_to_storage_location(
            node.conn(),
            &[firearm_ref(node, firearm)],
            Some(place),
        )
        .unwrap();
    };
    let id = id_of(a.conn(), "storage_locations", &safe);
    locations::delete_storage_location(a.conn(), id, None).unwrap();
    write(&a, &folder);
    store(&b, &first, &safe);
    let found = compare(&b, &folder);
    apply(&b, &folder, &choose_conflicts(&found, Choice::Mine));
    write(&b, &folder);

    store(&c, &second, &safe);
    write(&c, &folder);
    let found = compare(&c, &folder);
    apply(&c, &folder, &choose_conflicts(&found, Choice::Theirs));
    let found = compare(&b, &folder);
    apply(&b, &folder, &choose_conflicts(&found, Choice::Theirs));
    store(&b, &second, &attic);
    write(&c, &folder);
    assert!(change(&compare(&b, &folder), &second, "storageLocation").is_none());
}

fn add_firearm_numbered(node: &Node, serial: &str) -> String {
    let input = support::firearm("Colt", "Model", serial);
    let id = firearms::create_firearm(node.conn(), &input, false, None).unwrap().id;
    text(node.conn(), &format!("SELECT uid FROM firearms WHERE id = {id}"))
}

// --- Moves ------------------------------------------------------------------------

/// The copy at `node`, moved to computer `n`.
fn moved_to(node: &mut Node, n: u8) -> Node {
    node.close();
    let mut moved = Node::file_at(&node.path, n);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    moved
}

// 041 FR-007, FR-027: a copy made after a move still takes what was written
// before it.
#[test]
fn a_new_copy_knows_the_moves_its_maker_accepted() {
    let (folder, a, mut b, gun) = linked_pair();
    set_notes(&b, &gun, "before the move");
    let waiting = only(write(&b, &folder));
    let moved = moved_to(&mut b, 3);
    set_notes(&moved, &gun, "after the move");
    write(&moved, &folder);
    compare(&a, &folder);
    accept_all(&a, &folder);
    apply(&a, &folder, &BTreeMap::new());
    let c = a.make_copy(&folder, 4, "Otter desktop");
    assert_eq!(refused(&c, &folder, &waiting), None);
    settle(&[&a, &moved, &c], &folder);
    assert_same(&moved, &c);
}

// 041 FR-007, FR-030: two moves accepted newest first leave the newest keys.
#[test]
fn moves_accepted_out_of_order_keep_the_newest_keys() {
    let (folder, a, mut b, gun) = linked_pair();
    let id = b.id();
    let mut once = moved_to(&mut b, 3);
    set_notes(&once, &gun, "once");
    write(&once, &folder);
    let twice = moved_to(&mut once, 4);
    set_notes(&twice, &gun, "twice");
    write(&twice, &folder);
    compare(&a, &folder);

    let newest = public_of(&twice.sign_secret());
    let notice = |comparison: &str| {
        text(
            a.conn(),
            &format!(
                "SELECT id FROM link_notice WHERE kind = 'moved' AND sign_public {comparison} x'{}'",
                hex(&newest)
            ),
        )
    };
    for notice_id in [notice("="), notice("<>")] {
        link::answer(a.conn(), folder.path(), &notice_id, link::Answer::Accept).unwrap();
    }
    let listed =
        blob(a.conn(), &format!("SELECT sign_public FROM link_copy WHERE copy_id = '{id}'"));
    assert_eq!(listed, newest);
}

// 041 FR-038: a header carries at most 64 key replacements, so a copy with more
// waiting to be confirmed writes nothing (and takes no number) rather than a
// file every reader would refuse. The oracle is the owner's cap of 64: 64
// moves still write, a 65th is refused with LINK_TOO_MANY_KEY_CHANGES.
#[test]
fn a_copy_with_too_many_key_changes_waiting_writes_nothing() {
    let (folder, _a, mut b, gun) = linked_pair();
    let mut moved = moved_to(&mut b, 3);
    for n in 4..=66 {
        moved = moved_to(&mut moved, n);
    }
    let next = |node: &Node| -> i64 {
        node.conn().query_row("SELECT next_number FROM link_self", [], |r| r.get(0)).unwrap()
    };
    set_notes(&moved, &gun, "after 64 moves");
    let before = next(&moved);
    let written = write(&moved, &folder);
    assert_eq!(written.len(), 1, "64 key changes are carried: {written:?}");
    assert!(next(&moved) > before);

    let moved = moved_to(&mut moved, 67);
    set_notes(&moved, &gun, "after 65 moves");
    let held = (next(&moved), folder.bytes());
    let refused = link::write(moved.conn(), folder.path()).unwrap_err();
    assert_eq!(refused.code, "LINK_TOO_MANY_KEY_CHANGES");
    assert!((next(&moved), folder.bytes()) == held, "a number was taken or a file written");
}

// 041 FR-006: the refusal says to make a linked copy, and doesn't offer a move.
#[test]
fn a_copy_of_another_computer_says_to_make_one_for_this() {
    let (_folder, _a, mut b, _) = linked_pair();
    b.close();
    let refusal =
        hoplodex_lib::db::open_database(&b.path, &support::passphrase(), &computer(3), false)
            .map(drop)
            .unwrap_err();
    let shown = hoplodex_lib::commands::CommandError::from(refusal);
    assert_eq!(shown.code, "DATABASE_LINKED_ELSEWHERE");
    assert!(shown.message.ends_with("Make a linked copy for this computer instead."));
}

// --- Pointing at what was deleted ----------------------------------------------

fn number(node: &Node, query: &str) -> i64 {
    node.conn().query_row(query, [], |r| r.get(0)).unwrap()
}

fn add_accessory(node: &Node, model: &str) -> (i64, String) {
    let input = support::accessory("Maker", model);
    let id = accessories::create_accessory(node.conn(), &input, None).unwrap().id;
    (id, text(node.conn(), &format!("SELECT uid FROM accessories WHERE id = {id}")))
}

fn mount_on(node: &Node, accessory: &str, host: RecordRef) {
    let item = RecordRef::Accessory(id_of(node.conn(), "accessories", accessory));
    mounts::mount_record(node.conn(), &MountRecordInput { item, host: Some(host) }).unwrap();
}

/// B has pointed something at `target`, which A has deleted and not yet told of:
/// A is asked about `target`, and either choice leaves the copies the same.
fn pointed_at_what_was_deleted(folder: &Folder, a: &Node, b: &Node, target: &str, choice: Choice) {
    write(b, folder);
    let found = compare(a, folder);
    assert_eq!(change(&found, target, "added").map(|c| c.status), Some(Status::Conflict));
    apply(a, folder, &choose_conflicts(&found, choice));
    write(a, folder);
    settle(&[a, b], folder);
    assert_same(a, b);
}

// 041 FR-018, FR-019: a location, mount host or policy deleted here, that
// another copy points something at, is brought back or stays deleted by choice.
#[test]
fn a_pointer_at_what_was_deleted_here_is_a_conflict() {
    for choice in [Choice::Mine, Choice::Theirs] {
        let kept = i64::from(choice == Choice::Theirs);

        for new in [false, true] {
            let (folder, a, b, gun) = linked_pair();
            let place = add_location(&a, "Safe");
            settle(&[&a, &b], &folder);
            let here = id_of(b.conn(), "storage_locations", &place);
            let record = if new {
                let uid = add_firearm_numbered(&b, "B2");
                firearm_ref(&b, &uid)
            } else {
                firearm_ref(&b, &gun)
            };
            locations::move_to_storage_location(b.conn(), &[record], Some(here)).unwrap();
            let id = id_of(a.conn(), "storage_locations", &place);
            locations::delete_storage_location(a.conn(), id, None).unwrap();
            pointed_at_what_was_deleted(&folder, &a, &b, &place, choice);
            let stored = "SELECT count(*) FROM firearms WHERE storage_location_id IS NOT NULL";
            assert_eq!(number(&a, stored), kept, "new record: {new}");
        }

        let (folder, a, b, gun) = linked_pair();
        let policy = add_policy(&a, "Cover", "2026-01-01", "2027-01-01");
        settle(&[&a, &b], &folder);
        let firearm = id_of(b.conn(), "firearms", &gun);
        let here = id_of(b.conn(), "insurance_policies", &policy);
        insurance::assign_firearm_coverage(b.conn(), firearm, Some(here), Some(500)).unwrap();
        let id = id_of(a.conn(), "insurance_policies", &policy);
        insurance::delete_policy(a.conn(), id, true, None).unwrap();
        pointed_at_what_was_deleted(&folder, &a, &b, &policy, choice);
        let scheduled = "SELECT count(*) FROM firearms WHERE insurance_policy_id IS NOT NULL";
        assert_eq!(number(&a, scheduled), kept);

        for new in [false, true] {
            let (folder, a, b, gun) = linked_pair();
            let (_, item) = add_accessory(&a, "Scope");
            settle(&[&a, &b], &folder);
            let item = if new { add_accessory(&b, "Light").1 } else { item };
            mount_on(&b, &item, firearm_ref(&b, &gun));
            firearms::delete_firearm(a.conn(), id_of(a.conn(), "firearms", &gun), true).unwrap();
            pointed_at_what_was_deleted(&folder, &a, &b, &gun, choice);
            assert_eq!(count(a.conn(), "mounts"), kept, "new record: {new}");
        }

        let (folder, a, b, _) = linked_pair();
        let safe = add_location(&a, "Safe");
        let attic = add_location(&a, "Attic");
        let mut input = support::policy("Cover", "2026-01-01", "2027-01-01", Some(1000));
        input.covers_every_storage_location = Some(false);
        input.storage_location_ids = vec![id_of(a.conn(), "storage_locations", &attic)];
        insurance::create_policy(a.conn(), &input).unwrap();
        settle(&[&a, &b], &folder);
        input.storage_location_ids =
            [&safe, &attic].map(|uid| id_of(b.conn(), "storage_locations", uid)).to_vec();
        insurance::update_policy(b.conn(), number(&b, "SELECT id FROM insurance_policies"), &input)
            .unwrap();
        let id = id_of(a.conn(), "storage_locations", &safe);
        locations::delete_storage_location(a.conn(), id, None).unwrap();
        pointed_at_what_was_deleted(&folder, &a, &b, &safe, choice);
        assert_eq!(count(a.conn(), "insurance_policy_storage_locations"), 1 + kept);
    }
}

// 041 FR-019: staying deleted tells the copy that pointed there.
#[test]
fn leaving_it_deleted_sends_the_empty_link() {
    let (folder, a, b, gun) = linked_pair();
    let place = add_location(&a, "Safe");
    settle(&[&a, &b], &folder);
    let here = id_of(b.conn(), "storage_locations", &place);
    locations::move_to_storage_location(b.conn(), &[firearm_ref(&b, &gun)], Some(here)).unwrap();
    let id = id_of(a.conn(), "storage_locations", &place);
    locations::delete_storage_location(a.conn(), id, None).unwrap();
    write(&b, &folder);
    let found = compare(&a, &folder);
    apply(&a, &folder, &choose_conflicts(&found, Choice::Mine));
    write(&a, &folder);
    assert!(change(&compare(&b, &folder), &gun, "storageLocation").is_some());
}

// 041 FR-018: with three copies, the delete may be one taken from another copy,
// or one that arrives along with the pointer.
#[test]
fn a_third_copys_delete_never_empties_a_pointer_unasked() {
    for heard_first in [true, false] {
        let (folder, a, b, c, gun) = linked_trio();
        let place = add_location(&a, "Safe");
        settle(&[&a, &b, &c], &folder);
        let id = id_of(a.conn(), "storage_locations", &place);
        locations::delete_storage_location(a.conn(), id, None).unwrap();
        write(&a, &folder);
        if heard_first {
            take_turn(&c, &folder);
        }
        let here = id_of(b.conn(), "storage_locations", &place);
        locations::move_to_storage_location(b.conn(), &[firearm_ref(&b, &gun)], Some(here))
            .unwrap();
        write(&b, &folder);
        let group = if heard_first { "added" } else { "deleted" };
        let found = compare(&c, &folder);
        assert_eq!(change(&found, &place, group).map(|c| c.status), Some(Status::Conflict));
        let bring_back = if heard_first { Choice::Theirs } else { Choice::Mine };
        apply(&c, &folder, &choose_conflicts(&found, bring_back));
        let stored = "SELECT count(*) FROM firearms WHERE storage_location_id IS NOT NULL";
        assert_eq!(number(&c, stored), 1);
    }
}

// 041 FR-018: a mount host brought back is still mounted on what it was on.
#[test]
fn a_host_brought_back_keeps_its_own_mount() {
    let (folder, a, b, _) = linked_pair();
    let (rail, _) = add_accessory(&a, "Rail");
    let (_, host) = add_accessory(&a, "Riser");
    let (_, item) = add_accessory(&a, "Light");
    mount_on(&a, &host, RecordRef::Accessory(rail));
    settle(&[&a, &b], &folder);
    mount_on(&b, &item, RecordRef::Accessory(id_of(b.conn(), "accessories", &host)));
    let id = id_of(a.conn(), "accessories", &host);
    accessories::delete_accessory(a.conn(), id, true).unwrap();
    pointed_at_what_was_deleted(&folder, &a, &b, &host, Choice::Theirs);
    assert_eq!(count(b.conn(), "mounts"), 2);
}

// 041 FR-027: a first opening that fails for another reason doesn't call the
// copy damaged.
#[test]
fn a_failed_first_opening_is_not_reported_as_damage() {
    let (folder, a, _, _) = linked_pair();
    let (_dir, path) = a.make_unopened(&folder, "Heron", "Target");
    let open = || {
        hoplodex_lib::db::open_database(&path, &support::passphrase(), &computer(3), false)
            .map(drop)
    };
    let stop = link::testing::fail_at(link::Step::FirstOpening);
    let shown = hoplodex_lib::commands::CommandError::from(open().unwrap_err());
    assert_eq!(shown.code, "INTERNAL_ERROR");
    drop(stop);
    open().unwrap();
}

// --- Pointing at something new and not taken -------------------------------------

/// Where the gun is kept, its policy and amount, what the light is mounted on,
/// and where the unscheduled coverage applies, by name.
fn where_things_point(node: &Node) -> String {
    text(
        node.conn(),
        "SELECT concat_ws('|',
             (SELECT l.name FROM firearms f
              JOIN storage_locations l ON l.id = f.storage_location_id),
             (SELECT p.name FROM firearms f
              JOIN insurance_policies p ON p.id = f.insurance_policy_id),
             (SELECT scheduled_coverage_amount FROM firearms),
             (SELECT a.model FROM mounts m JOIN accessories a ON a.id = m.host_accessory_id),
             (SELECT group_concat(l.name) FROM insurance_policy_storage_locations s
              JOIN storage_locations l ON l.id = s.storage_location_id))",
    )
}

/// A and B agree on where everything points; then B points it all at things new
/// to A.
fn pointed_at_new_things() -> (Folder, Node, Node, String) {
    let (folder, a, b, gun) = linked_pair();
    let safe = add_location(&a, "Safe");
    let policy = |node: &Node, name: &str| {
        let input = support::policy(name, "2026-01-01", "2027-01-01", None);
        insurance::create_policy(node.conn(), &input).unwrap().id
    };
    let old = policy(&a, "Old");
    let firearm = id_of(a.conn(), "firearms", &gun);
    insurance::assign_firearm_coverage(a.conn(), firearm, Some(old), Some(100)).unwrap();
    locations::move_to_storage_location(
        a.conn(),
        &[firearm_ref(&a, &gun)],
        Some(id_of(a.conn(), "storage_locations", &safe)),
    )
    .unwrap();
    let (riser, _) = add_accessory(&a, "Riser");
    let (_, light) = add_accessory(&a, "Light");
    mount_on(&a, &light, RecordRef::Accessory(riser));
    let mut cover = support::policy("Cover", "2026-01-01", "2027-01-01", Some(1000));
    cover.covers_every_storage_location = Some(false);
    cover.storage_location_ids = vec![id_of(a.conn(), "storage_locations", &safe)];
    let cover_id = insurance::create_policy(a.conn(), &cover).unwrap().id;
    let cover_uid =
        text(a.conn(), &format!("SELECT uid FROM insurance_policies WHERE id = {cover_id}"));
    settle(&[&a, &b], &folder);

    let attic = add_location(&b, "Attic");
    let attic = id_of(b.conn(), "storage_locations", &attic);
    let new = policy(&b, "New");
    let firearm = id_of(b.conn(), "firearms", &gun);
    insurance::assign_firearm_coverage(b.conn(), firearm, Some(new), Some(500)).unwrap();
    locations::move_to_storage_location(b.conn(), &[firearm_ref(&b, &gun)], Some(attic)).unwrap();
    let (rail, _) = add_accessory(&b, "Rail");
    mount_on(&b, &light, RecordRef::Accessory(rail));
    cover.storage_location_ids = vec![attic];
    let cover_id = id_of(b.conn(), "insurance_policies", &cover_uid);
    insurance::update_policy(b.conn(), cover_id, &cover).unwrap();
    (folder, a, b, gun)
}

const AS_AGREED: &str = "Safe|Old|100|Riser|Safe";

// 041 FR-019: not taking something new keeps what pointed elsewhere as it was,
// and the other copy gets that back.
#[test]
fn a_new_thing_not_taken_leaves_what_points_as_it_was() {
    let (folder, a, b, _) = pointed_at_new_things();
    write(&b, &folder);
    let found = compare(&a, &folder);
    let choices = found
        .changes
        .iter()
        .filter(|c| c.field_group == "added")
        .map(|c| (c.key.clone(), Choice::Mine))
        .collect();
    apply(&a, &folder, &choices);
    assert_eq!(where_things_point(&a), AS_AGREED);
    write(&a, &folder);
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);
    assert_eq!(where_things_point(&b), AS_AGREED);
}

// 041 FR-019, FR-024: the same taking from the other copy's collection.
#[test]
fn a_new_thing_not_taken_from_a_copy_leaves_what_points_as_it_was() {
    let (folder, a, b, gun) = pointed_at_new_things();
    let found = link::compare_copy(a.conn(), &b.path, &support::passphrase()).unwrap();
    let choices = found
        .changes
        .iter()
        .filter(|c| c.field_group != "added")
        .map(|c| (c.key.clone(), Choice::Theirs))
        .collect();
    link::apply_copy(a.conn(), &b.path, &support::passphrase(), &choices).unwrap();
    assert_eq!(where_things_point(&a), AS_AGREED);
    write(&a, &folder);
    let told = compare(&b, &folder);
    for group in ["storageLocation", "coverage"] {
        assert!(change(&told, &gun, group).is_some(), "{group}");
    }
}

// --- A deleted mount host --------------------------------------------------------

// 041 FR-009, FR-018: what was mounted on a host since deleted no longer points
// at it, so the delete asks nothing.
#[test]
fn a_deleted_host_is_no_longer_pointed_at() {
    for new in [false, true] {
        let (folder, a, b, _) = linked_pair();
        let (_, riser) = add_accessory(&a, "Riser");
        let (_, light) = add_accessory(&a, "Light");
        settle(&[&a, &b], &folder);
        let host = if new { add_accessory(&b, "Rail").1 } else { riser };
        let id = id_of(b.conn(), "accessories", &host);
        mount_on(&b, &light, RecordRef::Accessory(id));
        write(&b, &folder);
        accessories::delete_accessory(b.conn(), id, true).unwrap();
        write(&b, &folder);
        let found = compare(&a, &folder);
        assert!(change(&found, &host, "added").is_none());
        let deleted = change(&found, &host, "deleted").map(|c| c.status);
        assert_eq!(deleted, (!new).then_some(Status::Change));
        settle(&[&a, &b], &folder);
        assert_same(&a, &b);
    }
}

// --- What a save or a disposal would undo ---------------------------------------

// 041 FR-017: two records that swapped serial numbers apply.
#[test]
fn swapped_serial_numbers_apply() {
    let (folder, a, b, first) = linked_pair();
    let second = add_firearm_numbered(&a, "A2");
    settle(&[&a, &b], &folder);
    for (uid, serial) in [(&first, "spare"), (&second, "A1"), (&first, "A2")] {
        a.run(&format!("UPDATE firearms SET serial_number = '{serial}' WHERE uid = '{uid}'"));
    }
    arrives_whole(&folder, &a, &b);
}

// 041 FR-019: a main photo not taken is not replaced by another on either copy.
#[test]
fn a_main_photo_not_taken_leaves_the_one_here() {
    let (folder, a, b, gun) = linked_pair();
    add_photo(&a, &gun);
    let main = add_photo(&a, &gun);
    photos::set_thumbnail_photo(a.conn(), firearm_ref(&a, &gun), main).unwrap();
    settle(&[&a, &b], &folder);
    let mine = main_photo(&a);
    let added = add_photo(&b, &gun);
    photos::set_thumbnail_photo(b.conn(), firearm_ref(&b, &gun), added).unwrap();
    let theirs = main_photo(&b);
    write(&b, &folder);
    let key = change(&compare(&a, &folder), &theirs, "added").unwrap().key.clone();
    apply(&a, &folder, &BTreeMap::from([(key, Choice::Mine)]));
    assert_eq!(main_photo(&a), mine);
    write(&a, &folder);
    settle(&[&a, &b], &folder);
    assert_eq!(main_photo(&a), mine);
    assert_same(&a, &b);
}

// 041 FR-019: a disposal doesn't take off a mount its writer hasn't seen without
// a choice, whichever of the two records was disposed of.
#[test]
fn a_disposal_over_an_unseen_mount_is_a_conflict() {
    for host_disposed in [true, false] {
        let (folder, a, b, gun) = linked_pair();
        let (_, scope) = add_accessory(&a, "Scope");
        settle(&[&a, &b], &folder);
        mount_on(&a, &scope, firearm_ref(&a, &gun));
        let input = DisposeInput {
            disposition_type: DispositionType::Sold,
            recipient: "Saffron Traders".into(),
            date: "2026-01-02".into(),
            price: 100,
            with_mounted: Vec::new(),
        };
        let disposed = if host_disposed {
            firearms::dispose_firearm(b.conn(), id_of(b.conn(), "firearms", &gun), &input).unwrap();
            &gun
        } else {
            let id = id_of(b.conn(), "accessories", &scope);
            accessories::dispose_accessory(b.conn(), id, &input).unwrap();
            &scope
        };
        write(&b, &folder);
        let found = compare(&a, &folder);
        assert_eq!(
            change(&found, disposed, "status").map(|c| c.status),
            Some(Status::Conflict),
            "host disposed: {host_disposed}"
        );
        apply(&a, &folder, &choose_conflicts(&found, Choice::Mine));
        assert_eq!(count(a.conn(), "mounts"), 1);
        write(&a, &folder);
        settle(&[&a, &b], &folder);
        assert_same(&a, &b);
    }
}

// --- Reading the folder ---------------------------------------------------------

/// Makes the database in `name` one a newer HoploDex laid out.
fn lay_out_newer(folder: &Folder, writer: &Node, name: &str) {
    let file = File::read(&folder.file(name));
    let key = blob(
        writer.conn(),
        &format!(
            "SELECT file_key FROM link_file WHERE writer = '{}' AND number = {}",
            writer.id(),
            file.number
        ),
    );
    let payload = file.database(&key);
    payload
        .conn
        .execute("INSERT INTO schema_migrations VALUES ('9999_newer', '2026-01-01')", [])
        .unwrap();
    payload.conn.close().unwrap();
    let database = fs::read(&payload.path).unwrap();
    assert!(file.replacements.is_empty());
    let at = REPLACEMENTS_AT + 4;
    let mut bytes = file.bytes[..file.signed_len + 64].to_vec();
    bytes[at..at + 8].copy_from_slice(&(database.len() as u64).to_be_bytes());
    bytes[at + 8..at + 40].copy_from_slice(&Sha256::digest(&database));
    bytes.extend(database);
    resign(&mut bytes, &writer.sign_secret());
    fs::write(folder.file(name), bytes).unwrap();
}

// 041 FR-021: a newer layout is told as such, not as damage.
#[test]
fn a_newer_database_layout_is_refused_as_newer() {
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "new");
    let name = only(write(&a, &folder));
    lay_out_newer(&folder, &a, &name);
    assert_eq!(refused(&b, &folder, &name), Some(RefusalReason::Newer));
}

// 041 FR-021: a failure on this computer stops the read, so no other file is
// applied without the one it kept from being read.
#[cfg(unix)]
#[test]
fn a_working_copy_that_cant_be_made_is_not_reported_as_damage() {
    use std::os::unix::fs::PermissionsExt;
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "new");
    write(&a, &folder);
    let mode = |mode| fs::set_permissions(b.dir.path(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    let found = link::compare(b.conn(), folder.path());
    mode(0o700);
    assert!(found.is_err(), "{found:?}");
}

// 041 FR-016: however many files wait, only a few are held open at once.
#[cfg(target_os = "linux")]
#[test]
fn many_waiting_files_are_read_within_a_low_open_file_limit() {
    const CHILD: &str = "HOPLODEX_LOW_FILE_LIMIT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let child = std::process::Command::new("prlimit")
            .arg("--nofile=48:")
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "linked_copies_faults_test::many_waiting_files_are_read_within_a_low_open_file_limit",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && out.contains("1 passed"), "{out}");
        return;
    }
    let (folder, a, b, gun) = linked_pair();
    for n in 0..60 {
        set_notes(&a, &gun, &format!("note {n}"));
        write(&a, &folder);
    }
    let found = compare(&b, &folder);
    assert!(found.refused.is_empty() && found.held.is_empty(), "{:?}", found.refused);
    apply(&b, &folder, &BTreeMap::new());
    assert_eq!(text(b.conn(), "SELECT notes FROM firearms"), "note 59");
}

// 041 FR-012: a folder without room is told before a file is
// begun, so no number is used up and nothing is left in it: a changes file, a
// re-issue and a key supplement alike.
#[test]
fn a_folder_without_room_takes_no_number_and_leaves_nothing() {
    let refused = |node: &Node, folder: &Folder, act: &dyn Fn() -> Option<String>| {
        let next = "SELECT CAST(next_number AS TEXT) FROM link_self";
        let (files, number) = (folder.files(), text(node.conn(), next));
        let short = folder.path().to_owned();
        let _space =
            disk_space::testing::fake_available_space(move |dir| (dir == short).then_some(0));
        assert_eq!(act().as_deref(), Some("INSUFFICIENT_SPACE"));
        assert!(folder.files().is_subset(&files), "{:?}", folder.files());
        assert_eq!(text(node.conn(), next), number);
    };
    let writing = |node: &Node, folder: &Folder| {
        link::write(node.conn(), folder.path()).err().map(|e| e.code)
    };

    let (folder, a, _b, c, gun) = linked_trio();
    set_notes(&a, &gun, "waiting");
    refused(&a, &folder, &|| writing(&a, &folder));
    let original = only(write(&a, &folder));
    refused(&a, &folder, &|| {
        link::remove_copy(a.conn(), folder.path(), &c.id()).err().map(|e| e.code)
    });
    assert!(folder.files().contains(&original));

    let (folder, a, _b, gun) = linked_pair();
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Otter desktop");
    set_notes(&a, &gun, "for the new copy");
    write(&a, &folder);
    let mut new = Node::file_at(&unopened, 3);
    new.open();
    write(&new, &folder);
    compare(&a, &folder);
    refused(&a, &folder, &|| writing(&a, &folder));
    assert!(write(&a, &folder).iter().any(|name| File::read(&folder.file(name)).kind == 1));
}

// 041 FR-039: a file locked to a key this copy has since replaced is its own
// doing, not another copy using its name.
#[test]
fn a_key_replaced_at_first_opening_raises_no_alarm() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn());
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");
    set_notes(&a, &gun, "before the opening");
    write(&a, &folder);
    let mut b = Node::file_at(&unopened, 2);
    b.open();
    write(&b, &folder);
    take_turn(&a, &folder);
    take_turn(&b, &folder);
    let found = compare(&b, &folder);
    assert!(found.problems.is_empty(), "{:?}", found.problems);
}

// 041 FR-039: a file whose signature fails raises no alarm, whoever it says it
// locks to.
#[test]
fn a_planted_file_raises_no_alarm_about_this_copys_keys() {
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "new");
    let name = only(write(&a, &folder));
    let file = File::read(&folder.file(&name));
    let key = file.locked[0].recipient_key;
    let mut bytes = file.bytes;
    let at = bytes.windows(32).position(|window| window == key).unwrap();
    bytes[at] ^= 1;
    fs::write(folder.file(&name), bytes).unwrap();
    let found = compare(&b, &folder);
    assert_eq!(found.refused, [(name, RefusalReason::Signature)]);
    assert!(found.problems.is_empty(), "{:?}", found.problems);
}

// 041 FR-039: whoever opened the new copy first leaves nothing of their own in
// the folder, but the supplement made for their key is still reported.
#[test]
fn a_supplement_for_a_key_this_copy_never_had_raises_the_alarm() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn());
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");
    set_notes(&a, &gun, "waiting");
    write(&a, &folder);
    let mut other = Node::file_at(&unopened, 3);
    other.open();
    let theirs = only(write(&other, &folder));
    let (supplements, confirmations): (Vec<_>, Vec<_>) =
        write(&a, &folder).into_iter().partition(|name| File::read(&folder.file(name)).kind == 1);
    let supplement = only(supplements);
    for name in confirmations.iter().chain([&theirs]) {
        fs::remove_file(folder.file(name)).unwrap();
    }

    let mut real = Node::file_at(&unopened, 2);
    real.open();
    let found = compare(&real, &folder);
    assert!(found.problems.contains(&link::Problem::LeftOut), "{:?}", found.problems);

    let file = File::read(&folder.file(&supplement));
    let key = file.locked[0].recipient_key;
    let mut bytes = file.bytes;
    let at = bytes.windows(32).position(|window| window == key).unwrap();
    bytes[at] ^= 1;
    fs::write(folder.file(&supplement), bytes).unwrap();
    let found = compare(&real, &folder);
    assert_eq!(found.refused, [(supplement, RefusalReason::Signature)]);
    assert!(found.problems.is_empty(), "{:?}", found.problems);
}

// 041 FR-040: a supplement no linked copy signed, or a real one under another
// name, doesn't stand for the real one.
#[test]
fn a_planted_supplement_does_not_stop_the_real_one() {
    for renamed in [false, true] {
        let (folder, a, _b, gun) = linked_pair();
        let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Otter desktop");
        set_notes(&a, &gun, "for the new copy");
        write(&a, &folder);
        let mut new = Node::file_at(&unopened, 3);
        new.open();
        write(&new, &folder);
        compare(&a, &folder);
        let supplements = || -> Vec<String> {
            folder
                .files()
                .into_iter()
                .filter(|name| File::read(&folder.file(name)).kind == 1)
                .collect()
        };
        write(&a, &folder);
        let planted = only(supplements());
        if renamed {
            let other = format!("{}-1000.hoplodex-changes", a.id());
            fs::rename(folder.file(&planted), folder.file(&other)).unwrap();
        } else {
            let file = File::read(&folder.file(&planted));
            let mut bytes = file.bytes;
            bytes[file.signed_len] ^= 1;
            fs::write(folder.file(&planted), bytes).unwrap();
        }

        write(&a, &folder);
        assert_eq!(supplements().len(), 2, "renamed: {renamed}");
        write(&a, &folder);
        assert_eq!(supplements().len(), 2, "written again, renamed: {renamed}");
        take_turn(&new, &folder);
        assert_eq!(text(new.conn(), "SELECT notes FROM firearms"), "for the new copy");
    }
}

// 041 FR-040: a supplement another linked copy signed counts, so it isn't
// written twice.
#[test]
fn another_copys_supplement_is_not_written_again() {
    let (folder, a, b, mut c, gun) = linked_trio();
    let d = a.make_copy(&folder, 4, "Fourth");
    settle(&[&a, &b, &c, &d], &folder);
    set_notes(&a, &gun, "before leaving");
    let waiting = only(write(&a, &folder));
    let left = a.id();
    link::unlink(a.conn(), folder.path()).unwrap();
    c.close();
    let mut moved = Node::file_at(&c.path, 5);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    write(&moved, &folder);

    let supplied_by = |node: &Node| {
        let before = folder.files();
        compare(node, &folder);
        accept_all(node, &folder);
        write(node, &folder);
        folder
            .files()
            .difference(&before)
            .map(|name| File::read(&folder.file(name)))
            .filter(|file| file.kind == 1)
            .flat_map(|file| file.locked)
            .filter(|entry| hex(&entry.writer) == left && entry.number == number_of(&waiting))
            .count()
    };
    assert_eq!(supplied_by(&b), 1);
    assert_eq!(supplied_by(&d), 0);
}

// 041 FR-002, FR-018: with no other copy waiting, a new copy starts with all
// that is here, so none of it is sent to it again.
#[test]
fn a_sole_copys_unsent_changes_are_not_sent_to_its_new_copy() {
    let (folder, a, b, uid) = linked_pair();
    link::unlink(b.conn(), folder.path()).unwrap();
    take_turn(&a, &folder);
    assert!(
        !link::copies(a.conn())
            .unwrap()
            .iter()
            .any(|c| c.id != a.id() && c.state == CopyState::Linked)
    );
    set_notes(&a, &uid, "before the copy");
    let c = a.make_copy(&folder, 3, "Otter desktop");
    set_notes(&c, &uid, "on the new copy");
    write(&a, &folder);
    let found = compare(&c, &folder);
    assert!(found.changes.iter().all(|change| change.uid != uid), "{:?}", found.changes);
}

// 041 FR-024, FR-030, FR-036: the whole-copy compare waits for the answers too.
#[test]
fn nothing_is_taken_from_a_copy_until_the_report_is_answered() {
    let (folder, a, b, uid) = linked_pair();
    let c = a.make_copy(&folder, 3, "Otter desktop");
    set_notes(&c, &uid, "on the new copy");
    compare(&b, &folder);
    let found = link::compare_copy(b.conn(), &c.path, &support::passphrase()).unwrap();
    let choices: BTreeMap<String, Choice> =
        found.changes.iter().map(|change| (change.key.clone(), Choice::Theirs)).collect();
    let before = snapshot(b.conn());
    let refused = link::apply_copy(b.conn(), &c.path, &support::passphrase(), &choices);
    assert_eq!(refused.unwrap_err().code, "LINK_NOTICE_UNANSWERED");
    assert_eq!(snapshot(b.conn()), before);

    accept_all(&b, &folder);
    link::apply_copy(b.conn(), &c.path, &support::passphrase(), &choices).unwrap();
    assert_eq!(
        text(b.conn(), &format!("SELECT notes FROM firearms WHERE uid = '{uid}'")),
        "on the new copy"
    );
}

// --- An edit waiting from a copy that left ---------------------------------------

/// `b` edits the notes, without having seen the others' edit, and leaves.
fn edit_then_leave(b: &Node, folder: &Folder, uid: &str) {
    set_notes(b, uid, "on the copy that left");
    write(b, folder);
    link::unlink(b.conn(), folder.path()).unwrap();
}

fn assert_notes_conflict(node: &Node, folder: &Folder, uid: &str) {
    let found = compare(node, folder);
    let status = change(&found, uid, "notes").map(|change| change.status);
    assert_eq!(status, Some(Status::Conflict), "{:?}", found.changes);
}

fn notes_of(node: &Node, uid: &str) -> String {
    text(node.conn(), &format!("SELECT notes FROM firearms WHERE uid = '{uid}'"))
}

// 041 FR-017, FR-026: a sent mark stays while a left copy's file hasn't seen it.
#[test]
fn writing_before_applying_a_left_copys_edit_keeps_the_conflict() {
    let (folder, a, b, uid) = linked_pair();
    set_notes(&a, &uid, "here");
    write(&a, &folder);
    edit_then_leave(&b, &folder, &uid);
    write(&a, &folder);
    assert_notes_conflict(&a, &folder, &uid);

    apply(&a, &folder, &choose_conflicts(&compare(&a, &folder), Choice::Mine));
    write(&a, &folder);
    write(&a, &folder);
    assert_eq!(count(a.conn(), "link_change"), 0);
}

// 041 FR-017, FR-026: the same when another copy has confirmed the mark.
#[test]
fn a_third_copys_confirmation_leaves_the_conflict_with_a_left_copy() {
    let (folder, a, b, c, uid) = linked_trio();
    set_notes(&a, &uid, "here");
    write(&a, &folder);
    take_turn(&c, &folder);
    take_turn(&a, &folder);
    edit_then_leave(&b, &folder, &uid);
    write(&a, &folder);
    assert_notes_conflict(&a, &folder, &uid);
}

// --- A new copy while changes wait -----------------------------------------------

/// Tries to make a copy of `node`, which must be refused with nothing changed.
fn assert_no_copy_yet(node: &Node, folder: &Folder) {
    let destination = node.dir.path().join("Other.hoplodex");
    let held = (all_bytes(node.conn()), folder.bytes());
    let refused = link::make_copy(
        node.conn(),
        &node.machine,
        &support::passphrase(),
        &destination,
        folder.path(),
        "This",
        "That",
    );
    assert_eq!(refused.unwrap_err().code, "LINK_CHANGES_WAITING");
    assert!(!destination.exists());
    assert!((all_bytes(node.conn()), folder.bytes()) == held, "something was changed");
}

// 041 FR-003, FR-017: a new copy would take a waiting edit over its maker's
// without asking, so none is made until it is applied.
#[test]
fn no_copy_is_made_while_another_copys_edit_waits() {
    for leaves in [false, true] {
        let (folder, a, b, uid) = linked_pair();
        set_notes(&a, &uid, "here");
        write(&a, &folder);
        set_notes(&b, &uid, "there");
        write(&b, &folder);
        if leaves {
            link::unlink(b.conn(), folder.path()).unwrap();
        }
        assert_no_copy_yet(&a, &folder);

        let found = compare(&a, &folder);
        apply(&a, &folder, &choose_conflicts(&found, Choice::Mine));
        let c = a.make_copy(&folder, 3, "Otter desktop");
        write(&a, &folder);
        let found = compare(&c, &folder);
        assert!(change(&found, &uid, "notes").is_none(), "{:?}", found.changes);
        assert_eq!(notes_of(&c, &uid), "here");
    }
}

// 041 FR-003, FR-023: a file that can't be read yet still waits, until it is
// given up on.
#[test]
fn a_held_file_stops_a_copy_until_it_is_given_up() {
    let (folder, a, b, uid) = linked_pair();
    let writer = b.id();
    set_notes(&b, &uid, "first");
    let first = only(write(&b, &folder));
    set_notes(&b, &uid, "second");
    let second = only(write(&b, &folder));
    fs::remove_file(folder.file(&first)).unwrap();
    assert_no_copy_yet(&a, &folder);

    link::give_up(a.conn(), &writer, number_of(&second)).unwrap();
    a.make_copy(&folder, 3, "Otter desktop");
}

// 041 FR-003: a refused file and one with nothing to apply don't wait.
#[test]
fn a_planted_or_empty_file_does_not_stop_a_copy() {
    let (folder, a, b, uid) = linked_pair();
    set_notes(&b, &uid, "planted");
    let name = only(write(&b, &folder));
    let mut bytes = fs::read(folder.file(&name)).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(folder.file(&name), bytes).unwrap();
    a.make_copy(&folder, 3, "Otter desktop");

    let (folder, a, b, _) = linked_pair();
    link::unlink(b.conn(), folder.path()).unwrap();
    a.make_copy(&folder, 3, "Otter desktop");
}

// 041 FR-003, FR-021: a verified file in a newer database layout waits until
// this app is updated; one that can't be verified waits for nothing.
#[test]
fn a_newer_layout_stops_a_copy_only_when_its_signature_verifies() {
    let make = |node: &Node, folder: &Folder| {
        link::make_copy(
            node.conn(),
            &node.machine,
            &support::passphrase(),
            &node.dir.path().join("Other.hoplodex"),
            folder.path(),
            "This",
            "That",
        )
    };
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "from the newer app");
    let name = only(write(&a, &folder));
    let whole = fs::read(folder.file(&name)).unwrap();

    let mut planted = whole.clone();
    planted[9] = 2;
    fs::write(folder.file(&name), &planted).unwrap();
    make(&b, &folder).unwrap();
    fs::remove_file(b.dir.path().join("Other.hoplodex")).unwrap();
    fs::write(folder.file(&name), &whole).unwrap();

    lay_out_newer(&folder, &a, &name);
    let held = (all_bytes(b.conn()), folder.bytes());
    let refused = make(&b, &folder).unwrap_err();
    assert_eq!(refused.code, "LINK_CHANGES_WAITING");
    assert!(refused.message.contains("Update HoploDex"), "{}", refused.message);
    assert!(!b.dir.path().join("Other.hoplodex").exists());
    assert!((all_bytes(b.conn()), folder.bytes()) == held, "something was changed");

    let mut forged = fs::read(folder.file(&name)).unwrap();
    let signed = File::read(&folder.file(&name)).signed_len;
    forged[signed] ^= 1;
    fs::write(folder.file(&name), forged).unwrap();
    make(&b, &folder).unwrap();
}

// 041 FR-013, FR-028: a copy a file's notice makes known is the writer of a
// file in the same folder, and that file is read in the same pass, not refused
// as the file of a stranger. The oracle is who made whom in this test.
#[test]
fn a_file_of_a_copy_learned_in_the_same_read_is_not_refused() {
    let (folder, a, b, _gun) = linked_pair();
    let c = b.make_copy(&folder, 3, "Otter desktop");
    let written = write(&c, &folder);
    assert!(!written.is_empty(), "the new copy writes a file for the others");
    let comparison = compare(&a, &folder);
    assert!(comparison.refused.is_empty(), "{:?}", comparison.refused);
    assert!(written.iter().all(|name| {
        comparison.held.iter().any(|(held, _)| held == name) || !folder.files().contains(name)
    }));
}
