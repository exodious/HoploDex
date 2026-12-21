//! What the linked-copies screens say (042 FR-008, FR-010; issue #453): words
//! for both copies on every *Settle conflicts* and *Compare with another copy*
//! row, and a name, with its serial number, on every row and *What changed*
//! line. Real encrypted databases and a real exchange folder; each
//! "installation" has its own session and config.

use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::Folder;
use crate::restore_compare_test::current;
use crate::restore_sources_test::World;
use crate::support::{self, passphrase, sample_png_bytes};

use std::collections::{BTreeMap, BTreeSet};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::firearms::{DisposeInput, HistoryChoice, ReverseDispositionInput};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Conflict, Cycle, Line, MakeLinkedCopy, Why};
use hoplodex_lib::commands::mounts::MountRecordInput;
use hoplodex_lib::commands::mounts::ops as mounts;
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::firearm::DispositionType;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::restore::Kind;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link::Choice;
use hoplodex_lib::session::lifecycle;
use rusqlite::Connection;

const FIREARMS: &str = "firearms";
const ACCESSORIES: &str = "accessories";
const POLICIES: &str = "insurance_policies";
const LOCATIONS: &str = "storage_locations";

// -- Records, on either copy -----------------------------------------------------

fn write<T>(desk: &Desk, f: impl FnOnce(&Connection) -> Result<T, CommandError>) -> T {
    desk.session.write(desk.id(), f).unwrap()
}

fn read<T>(desk: &Desk, f: impl FnOnce(&Connection) -> Result<T, CommandError>) -> T {
    desk.session.read(desk.id(), f).unwrap()
}

/// The identifier a record has on every copy.
fn uid(desk: &Desk, table: &str, id: i64) -> String {
    read(desk, |conn| {
        conn.query_row(&format!("SELECT uid FROM {table} WHERE id = ?1"), [id], |r| r.get(0))
            .map_err(CommandError::from_db)
    })
}

/// The row number `uid` has on this copy.
fn here(desk: &Desk, table: &str, uid: &str) -> i64 {
    read(desk, |conn| {
        conn.query_row(&format!("SELECT id FROM {table} WHERE uid = ?1"), [uid], |r| r.get(0))
            .map_err(CommandError::from_db)
    })
}

fn set(desk: &Desk, table: &str, uid: &str, assignments: &str) {
    write(desk, |conn| {
        conn.execute(&format!("UPDATE {table} SET {assignments} WHERE uid = ?1"), [uid])
            .map_err(CommandError::from_db)
    });
}

fn firearm(desk: &Desk, serial: &str) -> String {
    uid(desk, FIREARMS, desk.add("Anvil", serial))
}

fn firearm_without_serial(desk: &Desk) -> String {
    let id = write(desk, |conn| {
        let mut input = support::firearm("Marigold", "Anvil", "");
        input.serial_number = None;
        input.no_serial_attested = true;
        firearms::create_firearm(conn, &input, false, None).map(|created| created.id)
    });
    uid(desk, FIREARMS, id)
}

fn accessory(desk: &Desk, model: &str, serial: Option<&str>) -> String {
    let id = write(desk, |conn| {
        let mut input = support::accessory("Marigold", model);
        input.serial_number = serial.map(str::to_owned);
        accessories::create_accessory(conn, &input, None).map(|created| created.id)
    });
    uid(desk, ACCESSORIES, id)
}

fn location(desk: &Desk, name: &str) -> String {
    let id = write(desk, |conn| {
        let input = StorageLocationInput { name: name.into(), notes: None };
        locations::create_storage_location(conn, &input).map(|made| made.id)
    });
    uid(desk, LOCATIONS, id)
}

/// A schedule-only policy, or with `limit` one with unscheduled coverage.
fn policy(desk: &Desk, name: &str, limit: Option<i64>) -> String {
    let id = write(desk, |conn| {
        let input = support::policy(name, "2026-01-01", "2027-12-31", limit);
        insurance::create_policy(conn, &input).map(|made| made.id)
    });
    uid(desk, POLICIES, id)
}

/// Makes `policy`'s unscheduled coverage apply at `at` only.
fn applies_at(desk: &Desk, policy: &str, name: &str, at: &[&str]) {
    let id = here(desk, POLICIES, policy);
    let mut input = support::policy(name, "2026-01-01", "2027-12-31", Some(1000));
    input.covers_every_storage_location = Some(false);
    input.storage_location_ids = at.iter().map(|uid| here(desk, LOCATIONS, uid)).collect();
    write(desk, |conn| insurance::update_policy(conn, id, &input).map(|_| ()));
}

fn store(desk: &Desk, firearm: &str, at: Option<&str>) {
    let record = RecordRef::Firearm(here(desk, FIREARMS, firearm));
    let at = at.map(|uid| here(desk, LOCATIONS, uid));
    write(desk, |conn| locations::move_to_storage_location(conn, &[record], at).map(|_| ()));
}

fn delete_location(desk: &Desk, location: &str) {
    let id = here(desk, LOCATIONS, location);
    write(desk, |conn| locations::delete_storage_location(conn, id, None).map(|_| ()));
}

fn cover(desk: &Desk, firearm: &str, scheduled: Option<(&str, i64)>) {
    let id = here(desk, FIREARMS, firearm);
    let policy = scheduled.map(|(uid, _)| here(desk, POLICIES, uid));
    let amount = scheduled.map(|(_, amount)| amount);
    write(desk, |conn| insurance::assign_firearm_coverage(conn, id, policy, amount).map(|_| ()));
}

fn record(desk: &Desk, table: &str, uid: &str) -> RecordRef {
    let id = here(desk, table, uid);
    if table == ACCESSORIES { RecordRef::Accessory(id) } else { RecordRef::Firearm(id) }
}

fn mount(desk: &Desk, item: (&str, &str), host: Option<(&str, &str)>) {
    let input = MountRecordInput {
        item: record(desk, item.0, item.1),
        host: host.map(|(table, uid)| record(desk, table, uid)),
    };
    write(desk, |conn| mounts::mount_record(conn, &input).map(|_| ()));
}

fn dispose_and_reverse(
    desk: &Desk,
    firearm: &str,
    how: DispositionType,
    to: &str,
    date: &str,
    price: i64,
    history: HistoryChoice,
) {
    let id = here(desk, FIREARMS, firearm);
    let disposal = DisposeInput {
        disposition_type: how,
        recipient: to.into(),
        date: date.into(),
        price,
        with_mounted: Vec::new(),
    };
    let reversal = ReverseDispositionInput { history, nickname: None, confirmed_warnings: false };
    write(desk, |conn| {
        firearms::dispose_firearm(conn, id, &disposal)?;
        firearms::reverse_disposition(conn, id, &reversal).map(|_| ())
    });
}

fn delete_firearm(desk: &Desk, firearm: &str) {
    let id = here(desk, FIREARMS, firearm);
    write(desk, |conn| firearms::delete_firearm(conn, id, true).map(|_| ()));
}

/// Adds a photo called `name`; `padding` makes its size its own.
fn photo(desk: &Desk, table: &str, owner: &str, name: &str, padding: usize) -> i64 {
    let owner = record(desk, table, owner);
    let mut bytes = sample_png_bytes();
    bytes.resize(bytes.len() + padding, 0);
    write(desk, |conn| photos::add_photo(conn, owner, &bytes, name).map(|added| added.id))
}

fn main_photo(desk: &Desk, table: &str, owner: &str, name: &str, nth: usize) {
    let column = if table == ACCESSORIES { "accessory_id" } else { "firearm_id" };
    let record = record(desk, table, owner);
    let id: i64 = read(desk, |conn| {
        conn.query_row(
            &format!(
                "SELECT id FROM photos WHERE original_filename = ?1
                   AND {column} = (SELECT id FROM {table} WHERE uid = ?2)
                 ORDER BY length(original_bytes) LIMIT 1 OFFSET {nth}"
            ),
            [name, owner],
            |r| r.get(0),
        )
        .map_err(CommandError::from_db)
    });
    write(desk, |conn| photos::set_thumbnail_photo(conn, record, id).map(|_| ()));
}

fn document(desk: &Desk, owner: &str, name: &str) -> i64 {
    let owner = record(desk, FIREARMS, owner);
    write(desk, |conn| {
        documents::add_document(conn, owner, b"%PDF-1.4\n%%EOF\n", name).map(|added| added.id)
    })
}

// -- What the screens are sent ---------------------------------------------------

/// The other copy's changes arrive here and conflict.
fn meet(a: &Desk, b: &Desk) -> Vec<Conflict> {
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    linked::list_conflicts(&a.session, a.id()).unwrap()
}

/// The other copy is closed and its file compared with this collection.
fn compare(a: &Desk, b: &Desk) -> Vec<Conflict> {
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap()
}

/// The other copy's changes arrive here and apply; the lines that changed.
fn applied(a: &Desk, b: &Desk) -> Vec<Line> {
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Applied);
    linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary").changed
}

fn row<'a>(rows: &'a [Conflict], uid: &str, group: &str) -> &'a Conflict {
    rows.iter()
        .find(|r| r.uid == uid && r.field_group == group)
        .unwrap_or_else(|| panic!("no {group} row for {uid} in {rows:#?}"))
}

/// What the row shows for this copy and for the other.
fn words(row: &Conflict) -> (&str, &str) {
    (row.mine.as_deref().unwrap_or("—"), row.theirs.as_deref().unwrap_or("—"))
}

fn heading(row: &Conflict) -> &str {
    row.label.as_deref().unwrap_or("Unnamed record")
}

/// `name, size, added YYYY-MM-DD`, as a photo or document is described.
fn assert_file(shown: &str, name: &str) {
    let rest = shown.strip_prefix(&format!("{name}, ")).unwrap_or_else(|| {
        panic!("{shown:?} doesn't start with {name:?}");
    });
    let (size, added) = rest.split_once(", added ").unwrap_or_else(|| {
        panic!("{shown:?} has no date added");
    });
    assert!(size.ends_with("bytes") || size.ends_with("KB"), "{shown:?} has no size");
    assert_eq!(added.len(), 10, "{shown:?} ends with the date only");
}

// -- 042 FR-008: Settle conflicts ------------------------------------------------

#[test]
fn a_storage_location_conflict_names_both_places() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let safe = location(&a, "Gun safe");
    let closet = location(&a, "Closet");
    let cabin = location(&a, "Cabin");
    let moved = firearm(&a, "SL-1");
    let cleared = firearm(&a, "SL-2");
    store(&a, &cleared, Some(&cabin));
    converge(&[&a, &b]);
    store(&a, &moved, Some(&safe));
    store(&b, &moved, Some(&closet));
    store(&a, &cleared, Some(&safe));
    store(&b, &cleared, None);

    let rows = meet(&a, &b);

    assert_eq!(words(row(&rows, &moved, "storageLocation")), ("Gun safe", "Closet"));
    assert_eq!(words(row(&rows, &cleared, "storageLocation")), ("Gun safe", "None"));
}

#[test]
fn a_coverage_conflict_names_the_policy_and_amount() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let home = policy(&a, "Home policy", None);
    let travel = policy(&a, "Travel policy", None);
    let added = firearm(&a, "CV-1");
    let dropped = firearm(&a, "CV-2");
    cover(&a, &dropped, Some((&home, 500)));
    converge(&[&a, &b]);
    cover(&a, &added, Some((&home, 1200)));
    cover(&b, &added, Some((&travel, 900)));
    cover(&a, &dropped, Some((&travel, 800)));
    cover(&b, &dropped, None);

    let rows = meet(&a, &b);

    assert_eq!(
        words(row(&rows, &added, "coverage")),
        ("Home policy, $1,200", "Travel policy, $900")
    );
    assert_eq!(words(row(&rows, &dropped, "coverage")), ("Travel policy, $800", "Not scheduled"));
}

#[test]
fn a_mounting_conflict_names_the_hosts_with_serial_numbers() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let first = firearm(&a, "H-1");
    let second = firearm(&a, "H-2");
    let rail = accessory(&a, "Rail", Some("R-1"));
    let optic = accessory(&a, "Optic", None);
    let light = accessory(&a, "Light", None);
    mount(&a, (ACCESSORIES, &light), Some((FIREARMS, &second)));
    converge(&[&a, &b]);
    mount(&a, (ACCESSORIES, &optic), Some((FIREARMS, &first)));
    mount(&b, (ACCESSORIES, &optic), Some((ACCESSORIES, &rail)));
    mount(&a, (ACCESSORIES, &light), Some((FIREARMS, &first)));
    mount(&b, (ACCESSORIES, &light), None);

    let rows = meet(&a, &b);

    assert_eq!(words(row(&rows, &optic, "mount")), ("Marigold Anvil · H-1", "Marigold Rail · R-1"));
    assert_eq!(words(row(&rows, &light, "mount")), ("Marigold Anvil · H-1", "Not mounted"));
}

#[test]
fn a_main_photo_conflict_names_the_files_and_tells_same_names_apart() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let named = firearm(&a, "MP-1");
    let twins = firearm(&a, "MP-2");
    for name in ["front.png", "left.png", "right.png"] {
        photo(&a, FIREARMS, &named, name, 0);
    }
    photo(&a, FIREARMS, &twins, "front.png", 0);
    photo(&a, FIREARMS, &twins, "IMG_0001.png", 0);
    photo(&a, FIREARMS, &twins, "IMG_0001.png", 4096);
    converge(&[&a, &b]);
    main_photo(&a, FIREARMS, &named, "left.png", 0);
    main_photo(&b, FIREARMS, &named, "right.png", 0);
    main_photo(&a, FIREARMS, &twins, "IMG_0001.png", 0);
    main_photo(&b, FIREARMS, &twins, "IMG_0001.png", 1);

    let rows = meet(&a, &b);

    assert_eq!(words(row(&rows, &named, "mainPhoto")), ("left.png", "right.png"));
    let (mine, theirs) = words(row(&rows, &twins, "mainPhoto"));
    assert_file(mine, "IMG_0001.png");
    assert_file(theirs, "IMG_0001.png");
    assert_ne!(mine, theirs);
}

#[test]
fn a_disposition_history_conflict_lists_each_past_disposition() {
    use DispositionType::{Gifted, Sold, Traded};
    use HistoryChoice::Keep;
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let both = firearm(&a, "DH-1");
    let one = firearm(&a, "DH-2");
    converge(&[&a, &b]);
    dispose_and_reverse(&a, &both, Sold, "Pat", "2026-03-01", 400, Keep);
    dispose_and_reverse(&a, &both, Gifted, "Lee", "2026-05-03", 100, Keep);
    dispose_and_reverse(&b, &both, Traded, "Sam", "2026-04-02", 250, Keep);
    dispose_and_reverse(&a, &one, Sold, "Pat", "2026-03-01", 400, Keep);

    let rows = meet(&a, &b);

    let (mine, theirs) = words(row(&rows, &both, "dispositionHistory"));
    let mut entries: Vec<&str> = mine.split("; ").collect();
    entries.sort_unstable();
    assert_eq!(entries.len(), 2, "{mine:?}");
    assert!(entries[0].starts_with("Gifted to Lee, 2026-05-03, $100, reversed "), "{mine:?}");
    assert!(entries[1].starts_with("Sold to Pat, 2026-03-01, $400, reversed "), "{mine:?}");
    let reversed = theirs.strip_prefix("Traded to Sam, 2026-04-02, $250, reversed ");
    assert_eq!(reversed.map(str::len), Some(10), "{theirs:?}");
    // A copy with no history never changed it, so "None" is only ever seen
    // comparing the two.
    let rows = compare(&a, &b);
    assert_eq!(words(row(&rows, &one, "dispositionHistory")).1, "None");
}

#[test]
fn changed_here_and_deleted_there_lists_only_what_the_other_copy_has_not_seen() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let one = firearm(&a, "CD-1");
    let two = firearm(&a, "CD-2");
    converge(&[&a, &b]);
    // Exchanged already, so not a change the other copy hasn't seen.
    set(&a, FIREARMS, &one, "caliber = '45 ACP'");
    converge(&[&a, &b]);
    photo(&a, FIREARMS, &one, "new.png", 0);
    set(&a, FIREARMS, &two, "notes = 'kept'");
    photo(&a, FIREARMS, &two, "new.png", 0);
    delete_firearm(&b, &one);
    delete_firearm(&b, &two);

    let rows = meet(&a, &b);

    let first = row(&rows, &one, "deleted");
    assert_eq!(words(first), ("Changed here (photo added)", "Deleted"));
    assert_eq!(first.group_label, "Record");
    assert_eq!(
        words(row(&rows, &two, "deleted")),
        ("Changed here (notes, photo added)", "Deleted")
    );
}

#[test]
fn deleted_here_and_changed_there_lists_only_what_this_copy_has_not_seen() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let gone = firearm(&a, "DC-1");
    converge(&[&a, &b]);
    set(&b, FIREARMS, &gone, "notes = 'seen already'");
    converge(&[&a, &b]);
    delete_firearm(&a, &gone);
    set(&b, FIREARMS, &gone, "caliber = '45 ACP'");

    let rows = meet(&a, &b);

    let row = row(&rows, &gone, "added");
    assert_eq!(words(row), ("Deleted", "Changed there (caliber)"));
    assert_eq!(row.group_label, "Record");
}

#[test]
fn deleted_here_with_only_a_photo_added_there_says_so() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let gone = firearm(&a, "PA-1");
    converge(&[&a, &b]);
    delete_firearm(&a, &gone);
    photo(&b, FIREARMS, &gone, "new.png", 0);

    let rows = meet(&a, &b);

    assert_eq!(words(row(&rows, &gone, "added")), ("Deleted", "Changed there (photo added)"));
}

#[test]
fn deleted_there_but_newly_used_here_names_what_uses_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let safe = location(&a, "Safe");
    let shed = location(&a, "Shed");
    let attic = location(&a, "Attic");
    let home = policy(&a, "Home policy", Some(1000));
    applies_at(&a, &home, "Home policy", &[&safe]);
    let moved = firearm(&a, "LU-1");
    converge(&[&a, &b]);
    delete_location(&b, &shed);
    delete_location(&b, &attic);
    store(&a, &moved, Some(&shed));
    applies_at(&a, &home, "Home policy", &[&safe, &attic]);

    let rows = meet(&a, &b);

    let firearm_put = row(&rows, &shed, "deleted");
    assert_eq!(words(firearm_put), ("Changed here (Marigold Anvil · LU-1 now uses it)", "Deleted"));
    assert_eq!(firearm_put.group_label, "Location");
    assert_eq!(
        words(row(&rows, &attic, "deleted")),
        ("Changed here (Home policy now uses it)", "Deleted")
    );
}

#[test]
fn deleted_here_but_newly_used_there_names_what_uses_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shed = location(&a, "Shed");
    let moved = firearm(&a, "LU-2");
    converge(&[&a, &b]);
    delete_location(&a, &shed);
    store(&b, &moved, Some(&shed));

    let rows = meet(&a, &b);

    let row = row(&rows, &shed, "added");
    assert_eq!(words(row), ("Deleted", "Changed there (Marigold Anvil · LU-2 now uses it)"));
    assert_eq!(row.group_label, "Location");
}

#[test]
fn a_deleted_location_or_policy_is_called_that() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let kept = location(&a, "Kept here");
    let gone = location(&a, "Gone here");
    let home = policy(&a, "Home policy", None);
    converge(&[&a, &b]);
    set(&a, LOCATIONS, &kept, "notes = 'upstairs'");
    set(&a, POLICIES, &home, "notes = 'renewed'");
    delete_location(&b, &kept);
    let id = here(&b, POLICIES, &home);
    write(&b, |conn| insurance::delete_policy(conn, id, true, None).map(|_| ()));
    delete_location(&a, &gone);
    set(&b, LOCATIONS, &gone, "notes = 'downstairs'");

    let rows = meet(&a, &b);

    let location_row = row(&rows, &kept, "deleted");
    assert_eq!(location_row.group_label, "Location");
    assert_eq!(words(location_row), ("Changed here (notes)", "Deleted"));
    let policy_row = row(&rows, &home, "deleted");
    assert_eq!(policy_row.group_label, "Policy");
    assert_eq!(words(policy_row), ("Changed here (notes)", "Deleted"));
    let back = row(&rows, &gone, "added");
    assert_eq!(back.group_label, "Location");
    assert_eq!(words(back), ("Deleted", "Changed there (notes)"));
}

#[test]
fn a_photo_and_document_deleted_here_and_sent_again_are_described() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let c = Desk::empty();
    linked::make_linked_copy(
        &a.session,
        &a.machine,
        a.id(),
        &passphrase(),
        MakeLinkedCopy { this_name: None, name: "Desk C".into(), destination: c.path.clone() },
    )
    .unwrap();
    lifecycle::open(&c.session, &c.machine, &c.path, &passphrase(), false).unwrap();
    linked::set_exchange_folder(&c.session, &c.machine, c.id(), folder.path()).unwrap();
    converge(&[&a, &b, &c]);
    let shared = firearm(&a, "RS-1");
    let picture = photo(&a, FIREARMS, &shared, "left.png", 0);
    let paper = document(&a, &shared, "receipt.pdf");
    converge(&[&a, &b, &c]);

    // Desk A deletes the photo and the document; Desk C deletes the record;
    // Desk B changed it, keeps it, and so sends it again with what it holds.
    write(&a, |conn| {
        photos::delete_photo(conn, picture, true)?;
        documents::delete_document(conn, paper, true).map(|_| ())
    });
    delete_firearm(&c, &shared);
    set(&b, FIREARMS, &shared, "notes = 'still mine'");
    let kept = meet(&b, &c);
    let choices = BTreeMap::from([(row(&kept, &shared, "deleted").key.clone(), Choice::Mine)]);
    linked::settle_conflicts(&b.session, &b.machine, b.id(), choices).unwrap();

    let rows = meet(&a, &b);

    for (kind, label, name) in
        [("photo", "Photo", "left.png"), ("document", "Document", "receipt.pdf")]
    {
        let sent = rows
            .iter()
            .find(|r| r.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} row in {rows:#?}"));
        assert_eq!(sent.group_label, label);
        let (mine, theirs) = words(sent);
        assert_eq!(mine, "Deleted");
        assert_file(theirs, name);
    }
}

// -- 042 FR-008, FR-023: Compare with another copy -------------------------------

#[test]
fn compare_words_a_record_and_a_location_only_the_other_copy_has() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let theirs = firearm(&b, "OB-1");
    let boat = location(&b, "Boat");

    let rows = compare(&a, &b);

    let record_row = row(&rows, &theirs, "added");
    assert_eq!(record_row.group_label, "Record");
    assert_eq!(words(record_row), ("Not here", "In the collection"));
    let location_row = row(&rows, &boat, "added");
    assert_eq!(location_row.group_label, "Location");
    assert_eq!(words(location_row), ("Not here", "In the collection"));
}

#[test]
fn compare_describes_a_photo_and_document_only_the_other_copy_has() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = firearm(&a, "PD-1");
    converge(&[&a, &b]);
    photo(&b, FIREARMS, &shared, "left.png", 0);
    document(&b, &shared, "receipt.pdf");

    let rows = compare(&a, &b);

    for (kind, label, name) in
        [("photo", "Photo", "left.png"), ("document", "Document", "receipt.pdf")]
    {
        let only = rows
            .iter()
            .find(|r| r.kind == kind)
            .unwrap_or_else(|| panic!("no {kind} row in {rows:#?}"));
        assert_eq!(only.group_label, label);
        let (mine, theirs) = words(only);
        assert_eq!(mine, "Not on the record");
        assert_file(theirs, name);
    }
}

#[test]
fn compare_words_both_sides_of_every_field_group() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let safe = location(&a, "Gun safe");
    let place = location(&a, "Cabin");
    let home = policy(&a, "Home policy", Some(1000));
    let listed = policy(&a, "Listed", None);
    let host = firearm(&a, "EG-HOST");
    let all = firearm(&a, "EG-1");
    let sold = firearm(&a, "EG-2");
    let extra = accessory(&a, "Optic", Some("EG-A1"));
    let given = accessory(&a, "Sling", Some("EG-A2"));
    for (table, owner) in [(FIREARMS, &all), (ACCESSORIES, &extra)] {
        photo(&a, table, owner, "front.png", 0);
        photo(&a, table, owner, "side.png", 0);
    }
    converge(&[&a, &b]);

    // Past dispositions first: disposing takes mounts off.
    dispose_and_reverse(
        &b,
        &all,
        DispositionType::Sold,
        "Pat",
        "2026-03-01",
        400,
        HistoryChoice::Keep,
    );
    write(&b, |conn| {
        conn.execute(
            "INSERT INTO disposition_history (accessory_id, disposition_type,
                 disposition_recipient, disposition_date, disposition_price, reversed_at)
             SELECT id, 'sold', 'Pat', '2026-03-01', 400, '2026-03-05 10:00:00'
             FROM accessories WHERE uid = ?1",
            [&extra],
        )
        .map_err(CommandError::from_db)
    });
    set(
        &b,
        FIREARMS,
        &all,
        "make = 'Cobalt', model = 'Hammer', serial_number = 'EG-1B', barrel_length_hundredths = 450,
         caliber = '45 ACP', cartridge = '45 Auto', nickname = 'Old', notes = 'theirs',
         accessories = 'case', overall_length_hundredths = 800, weight_tenths_oz = 300,
         finish = 'blued', condition = 'good', origin = 'domestic',
         registration_class_id = (SELECT min(id) FROM registration_classes),
         estimated_value = 500, value_updated_on = '2026-12-01', verified_on = '2026-12-02',
         acquisition_source = 'a shop'",
    );
    set(
        &b,
        ACCESSORIES,
        &extra,
        "accessory_kind_id = 2, make = 'Cobalt', model = 'Glass', serial_number = 'EG-A1B',
         caliber = '45 ACP', cartridge = '45 Auto', notes = 'theirs', estimated_value = 50,
         value_updated_on = '2026-12-01', verified_on = '2026-12-02',
         acquisition_source = 'a shop'",
    );
    for (table, uid) in [(FIREARMS, &sold), (ACCESSORIES, &given)] {
        set(
            &b,
            table,
            uid,
            "status = 'disposed', disposition_type = 'gifted', disposition_recipient = 'Lee',
             disposition_date = '2026-05-03', disposition_price = 0",
        );
    }
    cover(&b, &all, Some((&listed, 300)));
    let schedule = here(&b, POLICIES, &listed);
    set(
        &b,
        ACCESSORIES,
        &extra,
        &format!("insurance_policy_id = {schedule}, scheduled_coverage_amount = 60"),
    );
    main_photo(&b, FIREARMS, &all, "side.png", 0);
    main_photo(&b, ACCESSORIES, &extra, "side.png", 0);
    mount(&b, (FIREARMS, &all), Some((FIREARMS, &host)));
    mount(&b, (ACCESSORIES, &extra), Some((FIREARMS, &host)));
    // What is mounted goes where its host goes.
    store(&b, &host, Some(&safe));
    set(
        &b,
        POLICIES,
        &home,
        "name = 'Cabin policy', policy_number = 'P-2', insurance_company = 'Other Co',
         company_contact = 'desk', agent_name = 'Kim', agent_contact = 'phone',
         notes = 'theirs', blanket_coverage_limit = 2000, limit_per_record = 2000,
         effective_end_date = '2028-12-31'",
    );
    set(&b, LOCATIONS, &place, "name = 'Boat', notes = 'theirs'");

    let rows = compare(&a, &b);

    let expected: BTreeSet<(String, String)> = [
        (
            &all,
            "make model serial type caliber cartridge nickname notes accessories overallLength \
             weight finish condition origin registration value verified acquired \
             storageLocation coverage mainPhoto mount dispositionHistory",
        ),
        (&host, "storageLocation"),
        (&sold, "status"),
        (
            &extra,
            "kind make model serial caliber cartridge notes value verified acquired \
             storageLocation coverage mainPhoto mount dispositionHistory",
        ),
        (&given, "status"),
        (&home, "name policyNumber company companyContact agent agentContact notes blanket dates"),
        (&place, "name notes"),
    ]
    .iter()
    .flat_map(|(uid, groups)| {
        groups.split_whitespace().map(move |group| ((*uid).clone(), group.to_owned()))
    })
    .collect();
    let listed: BTreeSet<(String, String)> =
        rows.iter().map(|r| (r.uid.clone(), r.field_group.clone())).collect();
    assert_eq!(listed, expected, "a field group with no row hides a difference");
    let blank: Vec<String> = rows
        .iter()
        .filter(|r| {
            [&r.mine, &r.theirs].iter().any(|side| side.as_deref().is_none_or(str::is_empty))
        })
        .map(|r| format!("{} {}", r.kind, r.field_group))
        .collect();
    assert_eq!(blank, Vec::<String>::new(), "rows with a side left blank");
}

// -- Headings and What changed ----------------------------------------------------

fn headings(rows: &[Conflict]) -> BTreeSet<String> {
    rows.iter().map(|r| heading(r).to_owned()).collect()
}

fn line_labels(lines: &[Line]) -> Vec<&str> {
    let mut labels: Vec<&str> = lines.iter().map(|l| l.label.as_str()).collect();
    labels.sort_unstable();
    labels
}

#[test]
fn same_models_are_told_apart_by_serial_number() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let records = [
        (FIREARMS, firearm(&a, "S-1")),
        (FIREARMS, firearm(&a, "S-2")),
        (ACCESSORIES, accessory(&a, "Sling", Some("A-1"))),
        (ACCESSORIES, accessory(&a, "Sling", Some("A-2"))),
    ];
    converge(&[&a, &b]);
    let named = [
        "Marigold Anvil · S-1",
        "Marigold Anvil · S-2",
        "Marigold Sling · A-1",
        "Marigold Sling · A-2",
    ];
    let expected: BTreeSet<String> = named.iter().map(|n| (*n).to_owned()).collect();
    let notes = |desk: &Desk, text: &str| {
        for (table, uid) in &records {
            set(desk, table, uid, &format!("notes = '{text}'"));
        }
    };

    notes(&b, "first");
    assert_eq!(line_labels(&applied(&a, &b)), named, "What changed");

    converge(&[&a, &b]);
    notes(&a, "mine");
    notes(&b, "theirs");
    assert_eq!(headings(&meet(&a, &b)), expected, "Settle conflicts");

    assert_eq!(headings(&compare(&a, &b)), expected, "Compare");
}

#[test]
fn an_accessory_without_a_serial_number_is_named() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let sling = accessory(&a, "Sling", None);
    converge(&[&a, &b]);
    set(&a, ACCESSORIES, &sling, "notes = 'mine'");
    set(&b, ACCESSORIES, &sling, "notes = 'theirs'");

    let rows = meet(&a, &b);

    assert_eq!(heading(row(&rows, &sling, "notes")), "Marigold Sling");
}

#[test]
fn a_firearm_without_a_serial_number_is_named_by_make_and_model() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let plain = firearm_without_serial(&a);
    converge(&[&a, &b]);
    set(&a, FIREARMS, &plain, "notes = 'mine'");
    set(&b, FIREARMS, &plain, "notes = 'theirs'");

    let rows = meet(&a, &b);

    assert_eq!(heading(row(&rows, &plain, "notes")), "Marigold Anvil");
}

#[test]
fn same_named_records_stay_separate_lines_in_what_changed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let records = [
        (FIREARMS, firearm_without_serial(&a)),
        (FIREARMS, firearm_without_serial(&a)),
        (ACCESSORIES, accessory(&a, "Sling", None)),
        (ACCESSORIES, accessory(&a, "Sling", None)),
    ];
    converge(&[&a, &b]);
    for (table, uid) in &records {
        set(&b, table, uid, "notes = 'theirs'");
    }

    let lines = applied(&a, &b);

    assert_eq!(
        line_labels(&lines),
        ["Marigold Anvil", "Marigold Anvil", "Marigold Sling", "Marigold Sling"]
    );
}

#[test]
fn a_changed_field_and_an_added_photo_are_one_line() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let one = firearm(&a, "OL-1");
    // The first photo becomes the main one; the one added later doesn't.
    photo(&a, FIREARMS, &one, "front.png", 0);
    converge(&[&a, &b]);
    set(&b, FIREARMS, &one, "notes = 'theirs'");
    photo(&b, FIREARMS, &one, "left.png", 0);

    let lines = applied(&a, &b);

    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].groups, ["Notes", "Photos"]);
}

// 031 FR-008: the serial number is added to linked copies' names only.
#[test]
fn restore_records_headings_carry_no_serial_number() {
    let world = World::new();
    let id = world.add_firearm("Marigold", "Anvil", "RR-1");
    let backup = world.backup(1);
    world.edit(id, |f| f.notes = Some("changed".into()));
    let source = world.open_typed(&backup).source_id;

    let comparison = world.compare(source, &current(Kind::Firearm, id));

    assert_eq!(comparison.label, "Marigold Anvil");
}
