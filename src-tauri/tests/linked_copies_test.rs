//! Two or more linked copies of a collection, kept in step through encrypted
//! changes files (041). Real databases, real files, no mocks.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::bulk_edit::{BulkEditInput, FieldChange, ops as bulk};
use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::import_export::{ImportSessionStore, ops as import_export};
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::mounts::{MountRecordInput, ops as mounts};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db::{self, OpenError};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::models::restore::{Answers, Kind};
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link::{
    self, Answer, Choice, CopyState, NoticeKind, Problem, RefusalReason, Status, Step, WaitReason,
};
use hoplodex_lib::services::spreadsheet::SpreadsheetFormat;
use hoplodex_lib::session::lifecycle;
use rusqlite::Connection;
use serde_json::json;
use tempfile::TempDir;

use crate::linked_copies_support::*;
use crate::restore_compare_test::current;
use crate::restore_sources_test::World;
use crate::support;

// --- Records ------------------------------------------------------------------

fn uid_at(conn: &Connection, table: &str, id: i64) -> String {
    text(conn, &format!("SELECT uid FROM {table} WHERE id = {id}"))
}

fn id_of(conn: &Connection, table: &str, uid: &str) -> i64 {
    conn.query_row(&format!("SELECT id FROM {table} WHERE uid = ?1"), [uid], |r| r.get(0))
        .unwrap_or_else(|e| panic!("{table} {uid}: {e}"))
}

fn add_firearm(conn: &Connection, make: &str, serial: &str) -> String {
    let id = firearms::create_firearm(conn, &support::firearm(make, "Model", serial), false, None)
        .unwrap()
        .id;
    uid_at(conn, "firearms", id)
}

fn add_accessory(conn: &Connection, make: &str) -> String {
    let id =
        accessories::create_accessory(conn, &support::accessory(make, "Model"), None).unwrap().id;
    uid_at(conn, "accessories", id)
}

fn add_policy(conn: &Connection, name: &str) -> String {
    let input = support::policy(name, "2026-01-01", "2027-01-01", None);
    let id = insurance::create_policy(conn, &input).unwrap().id;
    uid_at(conn, "insurance_policies", id)
}

fn add_location(conn: &Connection, name: &str) -> String {
    let input = StorageLocationInput { name: name.into(), notes: None };
    let id = locations::create_storage_location(conn, &input).unwrap().id;
    uid_at(conn, "storage_locations", id)
}

fn firearm_ref(conn: &Connection, uid: &str) -> RecordRef {
    RecordRef::Firearm(id_of(conn, "firearms", uid))
}

fn add_photo(conn: &Connection, firearm: &str, bytes: &[u8]) -> String {
    let id = photos::add_photo(conn, firearm_ref(conn, firearm), bytes, "photo.png").unwrap().id;
    uid_at(conn, "photos", id)
}

fn add_document(conn: &Connection, firearm: &str, words: &str) -> String {
    let owner = DocumentOwner::Firearm(id_of(conn, "firearms", firearm));
    let id = documents::add_document(conn, owner, words.as_bytes(), "receipt.txt").unwrap().id;
    uid_at(conn, "document_attachments", id)
}

fn set_notes(node: &Node, uid: &str, notes: &str) {
    let notes = notes.replace('\'', "''");
    node.run(&format!("UPDATE firearms SET notes = '{notes}' WHERE uid = '{uid}'"));
}

fn notes(node: &Node, uid: &str) -> Option<String> {
    node.conn().query_row("SELECT notes FROM firearms WHERE uid = ?1", [uid], |r| r.get(0)).unwrap()
}

fn delete_firearm(node: &Node, uid: &str) {
    firearms::delete_firearm(node.conn(), id_of(node.conn(), "firearms", uid), true).unwrap();
}

fn exists(node: &Node, table: &str, uid: &str) -> bool {
    node.conn()
        .query_row(&format!("SELECT count(*) FROM {table} WHERE uid = ?1"), [uid], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
        == 1
}

/// A collection with one firearm, linked: A on computer 1, B on computer 2.
fn linked_pair() -> (Folder, Node, Node, String) {
    let folder = Folder::new();
    let a = Node::new(1);
    let uid = add_firearm(a.conn(), "Colt", "A1");
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);
    (folder, a, b, uid)
}

/// [`linked_pair`] and C, made by A, on computer 3.
fn linked_trio() -> (Folder, Node, Node, Node, String) {
    let (folder, a, b, uid) = linked_pair();
    let c = a.make_copy(&folder, 3, "Otter desktop");
    settle(&[&a, &b, &c], &folder);
    (folder, a, b, c, uid)
}

/// The one new file a step wrote.
fn only(mut written: Vec<String>) -> String {
    assert_eq!(written.len(), 1, "{written:?}");
    written.remove(0)
}

fn link_rows(conn: &Connection) -> i64 {
    LINK_TABLES.iter().map(|table| count(conn, table)).sum()
}

fn refused(node: &Node, folder: &Folder, name: &str) -> Option<RefusalReason> {
    compare(node, folder).refused.into_iter().find(|(file, _)| file == name).map(|(_, why)| why)
}

fn held(node: &Node, folder: &Folder, name: &str) -> Option<WaitReason> {
    compare(node, folder).held.into_iter().find(|(file, _)| file == name).map(|(_, why)| why)
}

fn pending_notice(node: &Node, kind: NoticeKind, about: &str) -> String {
    link::notices(node.conn())
        .unwrap()
        .into_iter()
        .find(|n| n.kind == kind && n.about == about && n.needs_answer)
        .unwrap_or_else(|| panic!("no {kind:?} notice about {about} waits"))
        .id
}

fn state_of(node: &Node, copy: &str) -> CopyState {
    link::copies(node.conn())
        .unwrap()
        .into_iter()
        .find(|c| c.id == copy)
        .unwrap_or_else(|| panic!("copy {copy} is not listed"))
        .state
}

// --- Recording ----------------------------------------------------------------

/// Saves and deletes by every path a collection has.
fn every_save_and_delete(conn: &Connection, dir: &Path, round: u8) {
    let gun = add_firearm(conn, "Sig", &format!("S{round}"));
    let other = add_firearm(conn, "Ruger", &format!("R{round}"));
    let part = add_accessory(conn, &format!("Leupold{round}"));
    let policy = add_policy(conn, &format!("Policy {round}"));
    let place = add_location(conn, &format!("Safe {round}"));
    let id = id_of(conn, "firearms", &gun);

    let mut edited = support::firearm("Sig", "Model", &format!("S{round}"));
    edited.notes = Some("edited".into());
    firearms::update_firearm(conn, id, &edited, false).unwrap();

    let first = add_photo(conn, &gun, &support::sample_png_bytes());
    let second = add_photo(conn, &gun, &support::sample_png_bytes());
    photos::set_thumbnail_photo(conn, RecordRef::Firearm(id), id_of(conn, "photos", &second))
        .unwrap();
    photos::delete_photo(conn, id_of(conn, "photos", &first), true).unwrap();
    let document = add_document(conn, &gun, "a receipt");
    documents::delete_document(conn, id_of(conn, "document_attachments", &document), true).unwrap();

    let item = RecordRef::Accessory(id_of(conn, "accessories", &part));
    let on = MountRecordInput { item, host: Some(RecordRef::Firearm(id)) };
    mounts::mount_record(conn, &on).unwrap();
    mounts::mount_record(conn, &MountRecordInput { item, host: None }).unwrap();

    let place_id = id_of(conn, "storage_locations", &place);
    locations::move_to_storage_location(conn, &[RecordRef::Firearm(id)], Some(place_id)).unwrap();
    let policy_id = id_of(conn, "insurance_policies", &policy);
    insurance::assign_firearm_coverage(conn, id, Some(policy_id), Some(500)).unwrap();
    bulk::apply_bulk_edit(
        conn,
        &BulkEditInput {
            records: vec![RecordRef::Firearm(id)],
            fields: vec![FieldChange::Finish(Some("Blued".into()))],
        },
    )
    .unwrap();
    let dispose = serde_json::from_value(
        json!({ "dispositionType": "sold", "recipient": "Sam", "date": "2026-02-01", "price": 10 }),
    )
    .unwrap();
    firearms::dispose_firearm(conn, id, &dispose).unwrap();
    firearms::reverse_disposition(
        conn,
        id,
        &serde_json::from_value(json!({ "history": "keep" })).unwrap(),
    )
    .unwrap();

    let csv = dir.join(format!("import-{round}.csv"));
    fs::write(
        &csv,
        support::csv_file(&[support::csv_firearm("Glock", "19", &format!("I{round}"), &[])]),
    )
    .unwrap();
    import_export::import_collection(
        conn,
        support::read_import(&csv, SpreadsheetFormat::Csv),
        &ImportSessionStore::new(),
        &mut |_, _| {},
    )
    .unwrap();

    accessories::update_accessory(
        conn,
        id_of(conn, "accessories", &part),
        &support::accessory(&format!("Vortex{round}"), "Model"),
    )
    .unwrap();
    let spare_policy = add_policy(conn, &format!("Spare policy {round}"));
    let spare_policy_id = id_of(conn, "insurance_policies", &spare_policy);
    let renewed =
        support::policy(&format!("Spare policy {round}"), "2026-01-01", "2028-01-01", None);
    insurance::update_policy(conn, spare_policy_id, &renewed).unwrap();
    insurance::delete_policy(conn, spare_policy_id, true, None).unwrap();
    let shelf = add_location(conn, &format!("Spare shelf {round}"));
    let shelf_id = id_of(conn, "storage_locations", &shelf);
    let renamed = StorageLocationInput { name: format!("Top shelf {round}"), notes: None };
    locations::update_storage_location(conn, shelf_id, &renamed).unwrap();
    locations::delete_storage_location(conn, shelf_id, None).unwrap();

    firearms::delete_firearm(conn, id_of(conn, "firearms", &other), true).unwrap();
    accessories::delete_accessory(conn, id_of(conn, "accessories", &part), true).unwrap();
}

/// A restore from a backup, the one save path that needs a session.
fn restore_something(world: &World, serial: &str) {
    let id = world.add_firearm("Restore", "Model", serial);
    let backup = world.backup(1);
    world
        .session
        .write(world.id(), |conn| {
            conn.execute("UPDATE firearms SET notes = 'later' WHERE id = ?1", [id])
                .map_err(CommandError::from_db)
        })
        .unwrap();
    let source = world.open_typed(&backup).source_id;
    world
        .apply(source, &current(Kind::Firearm, id), &["field:notes"], &Answers::default(), true)
        .unwrap();
}

// 041 FR-009: an unlinked collection records nothing and writes no file.
#[test]
fn unlinked_collections_record_nothing_and_write_no_file() {
    let folder = Folder::new();
    let never = Node::new(1);
    every_save_and_delete(never.conn(), never.dir.path(), 1);
    assert!(write(&never, &folder).is_empty());
    assert_eq!(link_rows(never.conn()), 0, "a never-linked collection has empty link tables");
    assert!(folder.files().is_empty());

    let again = Node::new(1);
    let _unused = again.make_unopened(&folder, "Heron", "Zebra laptop");
    link::unlink(again.conn(), folder.path()).unwrap();
    let left = folder.files();
    every_save_and_delete(again.conn(), again.dir.path(), 2);
    assert!(write(&again, &folder).is_empty());
    assert_eq!(link_rows(again.conn()), 0, "unlinking leaves nothing recording");
    assert_eq!(folder.files(), left);

    let world = World::new();
    restore_something(&world, "U1");
    let rows = world.session.inspect(world.id(), |open| Ok(link_rows(&open.conn))).unwrap();
    assert_eq!(rows, 0, "a restore into an unlinked collection records nothing");
}

/// Columns whose change is not a change to send: identifiers and times every
/// copy keeps for itself, and the columns of an attachment, which is never
/// changed, only added or deleted (checked below).
const IGNORED: [(&str, &[&str]); 9] = [
    ("firearms", &["id", "uid", "created_at", "updated_at"]),
    ("accessories", &["id", "uid", "created_at", "updated_at"]),
    ("insurance_policies", &["id", "uid", "created_at", "updated_at"]),
    ("storage_locations", &["id", "uid", "created_at", "updated_at"]),
    (
        "photos",
        &[
            "id",
            "uid",
            "firearm_id",
            "accessory_id",
            "original_bytes",
            "original_filename",
            "mime_type",
            "thumbnail_bytes",
            "sort_order",
            "created_at",
        ],
    ),
    (
        "document_attachments",
        &[
            "id",
            "uid",
            "firearm_id",
            "accessory_id",
            "policy_id",
            "file_bytes",
            "original_filename",
            "mime_type",
            "created_at",
        ],
    ),
    ("mounts", &["id"]),
    ("disposition_history", &["id"]),
    ("insurance_policy_storage_locations", &[]),
];

// 041 FR-010: every column of every recorded table, changed, adds a row for its
// group. A column added later without coverage fails here.
#[test]
fn every_column_change_is_recorded_under_its_group() {
    let folder = Folder::new();
    let a = Node::new(1);
    let conn = a.conn();
    let gun = add_firearm(conn, "Colt", "A1");
    let host = add_firearm(conn, "Sig", "H1");
    let other_host = add_firearm(conn, "Ruger", "H2");
    let part = add_accessory(conn, "Leupold");
    let policy = add_policy(conn, "Home");
    add_policy(conn, "Range");
    let place = add_location(conn, "Safe");
    add_location(conn, "Cabinet");
    let strap = add_accessory(conn, "Blackhawk");
    let sight = add_accessory(conn, "Aimpoint");
    let rail = add_accessory(conn, "Magpul");
    add_photo(conn, &gun, &support::sample_png_bytes());
    add_photo(conn, &gun, &support::sample_png_bytes());
    let _b = a.make_unopened(&folder, "Heron", "Zebra laptop");

    let g = format!("WHERE uid = '{gun}'");
    let p = format!("WHERE uid = '{part}'");
    let y = format!("WHERE uid = '{policy}'");
    let l = format!("WHERE uid = '{place}'");
    let firearm = |set: &str| format!("UPDATE firearms SET {set} {g}");
    let accessory = |set: &str| format!("UPDATE accessories SET {set} {p}");
    let second_photo = "(SELECT max(id) FROM photos)";
    // (table, column, statement, kind, identifier, field group), in an order
    // each statement's constraints allow.
    let mut cases: Vec<(&str, &str, String, &str, &str, &str)> = Vec::new();
    let mut f = |column: &'static str, set: &str, group: &'static str| {
        cases.push(("firearms", column, firearm(set), "firearm", &gun, group));
    };
    f("make", "make = 'Smith'", "make");
    f("model", "model = 'Other'", "model");
    f("serial_number", "serial_number = 'A2'", "serial");
    f("no_serial_attested", "serial_number = NULL, no_serial_attested = 1", "serial");
    f("caliber", "caliber = '45'", "caliber");
    f("cartridge", "cartridge = '45 ACP'", "cartridge");
    f("nickname", "nickname = 'Snake'", "nickname");
    f("notes", "notes = 'note'", "notes");
    f("accessories", "accessories = 'sling'", "accessories");
    f("capacity", "capacity = 8", "type");
    f("barrel_length_hundredths", "barrel_length_hundredths = 400", "type");
    f(
        "action_type_id",
        "action_type_id = (SELECT action_type_id FROM firearm_type_actions WHERE firearm_type_id = 1 LIMIT 1)",
        "type",
    );
    f("firearm_type_id", "firearm_type_id = 2, action_type_id = NULL", "type");
    f("overall_length_hundredths", "overall_length_hundredths = 700", "overallLength");
    f("weight_tenths_oz", "weight_tenths_oz = 250", "weight");
    f("finish", "finish = 'Blued'", "finish");
    f("condition", "condition = 'good'", "condition");
    f("origin", "origin = 'imported'", "origin");
    f("year_of_manufacture", "year_of_manufacture = 1980", "origin");
    f("country_of_manufacture", "country_of_manufacture = 'Italy'", "origin");
    f("importer_name", "importer_name = 'Acme'", "origin");
    f("original_make", "original_make = 'Old'", "origin");
    f("original_model", "original_model = 'Older'", "origin");
    f("original_serial_number", "original_serial_number = 'X9'", "origin");
    f("registration_class_id", "registration_class_id = 1", "registration");
    f("registration_form", "registration_form = 'Form 4'", "registration");
    f("registration_approved", "registration_approved = '2026-01-02'", "registration");
    f("registered_to", "registered_to = 'Trust'", "registration");
    f("estimated_value", "estimated_value = 900", "value");
    f("value_updated_on", "value_updated_on = '2026-03-04'", "value");
    f("verified_on", "verified_on = '2026-03-05'", "verified");
    f("acquisition_type", "acquisition_type = 'bought'", "acquired");
    f("acquisition_source", "acquisition_source = 'Shop'", "acquired");
    f("acquisition_date", "acquisition_date = '2020-01-01'", "acquired");
    f("acquisition_price", "acquisition_price = 400", "acquired");
    f(
        "status",
        "status = 'disposed', disposition_type = 'sold', disposition_recipient = 'Sam', \
         disposition_date = '2026-04-01', disposition_price = 5",
        "status",
    );
    f("disposition_type", "disposition_type = 'gifted'", "status");
    f("disposition_recipient", "disposition_recipient = 'Alex'", "status");
    f("disposition_date", "disposition_date = '2026-04-02'", "status");
    f("disposition_price", "disposition_price = 6", "status");
    f(
        "insurance_policy_id",
        "insurance_policy_id = (SELECT id FROM insurance_policies WHERE name = 'Home'), scheduled_coverage_amount = 100",
        "coverage",
    );
    f("scheduled_coverage_amount", "scheduled_coverage_amount = 200", "coverage");
    f(
        "storage_location_id",
        "storage_location_id = (SELECT id FROM storage_locations WHERE name = 'Safe')",
        "storageLocation",
    );
    f("thumbnail_photo_id", &format!("thumbnail_photo_id = {second_photo}"), "mainPhoto");

    let mut c = |column: &'static str, set: &str, group: &'static str| {
        cases.push(("accessories", column, accessory(set), "accessory", &part, group));
    };
    c("accessory_kind_id", "accessory_kind_id = 2", "kind");
    c("make", "make = 'Vortex'", "make");
    c("model", "model = 'Other'", "model");
    c("serial_number", "serial_number = 'S1'", "serial");
    c("caliber", "caliber = '45'", "caliber");
    c("cartridge", "cartridge = '45 ACP'", "cartridge");
    c("notes", "notes = 'note'", "notes");
    c("estimated_value", "estimated_value = 90", "value");
    c("value_updated_on", "value_updated_on = '2026-03-04'", "value");
    c("verified_on", "verified_on = '2026-03-05'", "verified");
    c("acquisition_type", "acquisition_type = 'bought'", "acquired");
    c("acquisition_source", "acquisition_source = 'Shop'", "acquired");
    c("acquisition_date", "acquisition_date = '2020-01-01'", "acquired");
    c("acquisition_price", "acquisition_price = 40", "acquired");
    c(
        "status",
        "status = 'disposed', disposition_type = 'sold', disposition_recipient = 'Sam', \
         disposition_date = '2026-04-01', disposition_price = 5",
        "status",
    );
    c("disposition_type", "disposition_type = 'gifted'", "status");
    c("disposition_recipient", "disposition_recipient = 'Alex'", "status");
    c("disposition_date", "disposition_date = '2026-04-02'", "status");
    c("disposition_price", "disposition_price = 6", "status");
    c(
        "insurance_policy_id",
        "insurance_policy_id = (SELECT id FROM insurance_policies WHERE name = 'Home'), scheduled_coverage_amount = 100",
        "coverage",
    );
    c("scheduled_coverage_amount", "scheduled_coverage_amount = 200", "coverage");
    c(
        "storage_location_id",
        "storage_location_id = (SELECT id FROM storage_locations WHERE name = 'Safe')",
        "storageLocation",
    );
    c("thumbnail_photo_id", &format!("thumbnail_photo_id = {second_photo}"), "mainPhoto");

    let mut i = |column: &'static str, set: &str, group: &'static str| {
        cases.push((
            "insurance_policies",
            column,
            format!("UPDATE insurance_policies SET {set} {y}"),
            "policy",
            &policy,
            group,
        ));
    };
    i("name", "name = 'House'", "name");
    i("policy_number", "policy_number = '2'", "policyNumber");
    i("insurance_company", "insurance_company = 'Other'", "company");
    i("company_contact", "company_contact = 'c'", "companyContact");
    i("agent_name", "agent_name = 'a'", "agent");
    i("agent_contact", "agent_contact = 'ac'", "agentContact");
    i("notes", "notes = 'n'", "notes");
    i("blanket_coverage_limit", "blanket_coverage_limit = 20000", "blanket");
    i("limit_per_record", "limit_per_record = 100", "blanket");
    i("mounted_accessories_share_limit", "mounted_accessories_share_limit = 1", "blanket");
    i("covers_unattached_accessories", "covers_unattached_accessories = 0", "blanket");
    i("covers_every_storage_location", "covers_every_storage_location = 0", "blanket");
    i("effective_start_date", "effective_start_date = '2026-02-01'", "dates");
    i("effective_end_date", "effective_end_date = '2027-02-01'", "dates");
    cases.push((
        "insurance_policy_storage_locations",
        "policy_id",
        format!(
            "INSERT INTO insurance_policy_storage_locations SELECT p.id, l.id FROM insurance_policies p, \
             storage_locations l WHERE p.uid = '{policy}' AND l.uid = '{place}'"
        ),
        "policy",
        &policy,
        "blanket",
    ));
    cases.push((
        "insurance_policy_storage_locations",
        "storage_location_id",
        "UPDATE insurance_policy_storage_locations SET storage_location_id = \
         (SELECT id FROM storage_locations WHERE name = 'Cabinet')"
            .into(),
        "policy",
        &policy,
        "blanket",
    ));
    for (column, set) in [("name", "name = 'Vault'"), ("notes", "notes = 'n'")] {
        cases.push((
            "storage_locations",
            column,
            format!("UPDATE storage_locations SET {set} {l}"),
            "location",
            &place,
            column,
        ));
    }
    let id_sql = |table: &str, uid: &str| format!("(SELECT id FROM {table} WHERE uid = '{uid}')");
    for (column, statement) in [
        (
            "item_accessory_id",
            format!(
                "INSERT INTO mounts (item_accessory_id, host_firearm_id) VALUES ({}, {})",
                id_sql("accessories", &strap),
                id_sql("firearms", &host)
            ),
        ),
        (
            "host_firearm_id",
            format!("UPDATE mounts SET host_firearm_id = {}", id_sql("firearms", &other_host)),
        ),
    ] {
        cases.push(("mounts", column, statement, "accessory", &strap, "mount"));
    }
    // The other two columns of a mount, by their own rows.
    for (column, statement) in [
        (
            "item_firearm_id",
            format!(
                "INSERT INTO mounts (item_firearm_id, host_accessory_id) VALUES ({}, {})",
                id_sql("firearms", &host),
                id_sql("accessories", &sight)
            ),
        ),
        (
            "host_accessory_id",
            format!(
                "UPDATE mounts SET host_accessory_id = {} WHERE item_firearm_id IS NOT NULL",
                id_sql("accessories", &rail)
            ),
        ),
    ] {
        cases.push(("mounts", column, statement, "firearm", &host, "mount"));
    }
    a.run("DELETE FROM link_change");
    cases.push((
        "disposition_history",
        "firearm_id",
        format!(
            "INSERT INTO disposition_history (firearm_id, disposition_type, disposition_recipient, \
             disposition_date, reversed_at) VALUES ({}, 'sold', 'Sam', '2026-01-01', '2026-01-02T00:00:00Z')",
            id_sql("firearms", &gun)
        ),
        "firearm",
        &gun,
        "dispositionHistory",
    ));
    for (column, set) in [
        ("disposition_type", "disposition_type = 'gifted'"),
        ("disposition_recipient", "disposition_recipient = 'Alex'"),
        ("disposition_date", "disposition_date = '2026-01-03'"),
        ("disposition_price", "disposition_price = 3"),
        ("reversed_at", "reversed_at = '2026-01-04T00:00:00Z'"),
    ] {
        cases.push((
            "disposition_history",
            column,
            format!("UPDATE disposition_history SET {set}"),
            "firearm",
            &gun,
            "dispositionHistory",
        ));
    }
    cases.push((
        "disposition_history",
        "accessory_id",
        format!(
            "INSERT INTO disposition_history (accessory_id, disposition_type, disposition_recipient, \
             disposition_date, reversed_at) VALUES ({}, 'sold', 'Sam', '2026-01-01', '2026-01-02T00:00:00Z')",
            id_sql("accessories", &part)
        ),
        "accessory",
        &part,
        "dispositionHistory",
    ));

    // Every column is either covered by a case or ignored on purpose.
    for (table, ignored) in IGNORED {
        let columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for column in columns {
            let covered = cases.iter().any(|case| case.0 == table && case.1 == column);
            assert!(
                covered || ignored.contains(&column.as_str()),
                "{table}.{column} is not covered"
            );
        }
    }

    let mut missing = Vec::new();
    for (table, column, statement, kind, uid, group) in &cases {
        a.run("DELETE FROM link_change");
        a.run(statement);
        let recorded: i64 = conn
            .query_row(
                "SELECT count(*) FROM link_change WHERE kind = ?1 AND uid = ?2 AND field_group = ?3",
                [*kind, *uid, *group],
                |r| r.get(0),
            )
            .unwrap();
        if recorded != 1 {
            missing.push(format!("{table}.{column} → {kind} {group}"));
        }
    }
    assert!(missing.is_empty(), "not recorded: {missing:?}");

    // Attachments are recorded as added and deleted.
    for (kind, add) in [("photo", true), ("document", false)] {
        a.run("DELETE FROM link_change");
        let uid = if add {
            add_photo(conn, &other_host, &support::sample_png_bytes())
        } else {
            add_document(conn, &other_host, "words")
        };
        let row =
            format!("SELECT field_group FROM link_change WHERE kind = '{kind}' AND uid = '{uid}'");
        assert_eq!(text(conn, &row), "added");
        let table = if add { "photos" } else { "document_attachments" };
        a.run(&format!("DELETE FROM {table} WHERE uid = '{uid}'"));
        assert_eq!(text(conn, &row), "deleted");
    }
}

// 041 FR-009, FR-010: saves by any path are recorded, also after a reopen, and
// the change table holds no value, name or content.
#[test]
fn saves_by_any_path_are_recorded_without_their_values() {
    let folder = Folder::new();
    let world = World::new();
    let changes =
        || world.session.inspect(world.id(), |open| Ok(count(&open.conn, "link_change"))).unwrap();
    let copy = TempDir::new().unwrap();
    world
        .session
        .write(world.id(), |conn| {
            link::make_copy(
                conn,
                &world.machine.identity(),
                &support::passphrase(),
                &copy.path().join("Copy.hoplodex"),
                folder.path(),
                "Heron",
                "Zebra laptop",
            )
        })
        .unwrap();
    assert_eq!(changes(), 0);

    lifecycle::close_normal(&world.session, world.id(), &world.machine, CloseReason::Closed)
        .unwrap();
    lifecycle::open(&world.session, &world.machine, &world.path(), &support::passphrase(), false)
        .unwrap();

    let dir = TempDir::new().unwrap();
    world
        .session
        .write(world.id(), |conn| {
            support::answer_photo_storage(conn);
            every_save_and_delete(conn, dir.path(), 1);
            Ok(())
        })
        .unwrap();
    let after_saves = changes();
    assert!(after_saves > 0);
    restore_something(&world, "Q7");
    assert!(changes() > after_saves, "a restore is recorded");

    let held = world
        .session
        .inspect(world.id(), |open| {
            let mut stmt = open.conn.prepare("SELECT * FROM link_change").unwrap();
            let columns: Vec<String> = stmt.column_names().map(str::to_owned).collect();
            let rows: Vec<String> = stmt
                .query_map([], |r| {
                    Ok((0..columns.len())
                        .map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i)))
                        .collect::<Vec<_>>()
                        .join(" "))
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            Ok((columns, rows.join("\n")))
        })
        .unwrap();
    assert_eq!(held.0, ["kind", "uid", "field_group", "copy_id", "number", "ref"]);
    for value in ["Sig", "Ruger", "edited", "Blued", "a receipt", "photo.png", "receipt.txt", "Sam"]
    {
        assert!(!held.1.contains(value), "the change table holds {value:?}");
    }
}

// 041 FR-009: the rewrite at close and an upgrade record nothing.
#[test]
fn the_rewrite_at_close_and_an_upgrade_record_nothing() {
    let folder = Folder::new();
    let world = World::new();
    let id = world.add_firearm("Colt", "Python", "A1");
    let copy = TempDir::new().unwrap();
    world
        .session
        .write(world.id(), |conn| {
            link::make_copy(
                conn,
                &world.machine.identity(),
                &support::passphrase(),
                &copy.path().join("Copy.hoplodex"),
                folder.path(),
                "Heron",
                "Zebra laptop",
            )?;
            conn.execute("UPDATE firearms SET notes = 'x' WHERE id = ?1", [id])
                .map_err(CommandError::from_db)?;
            conn.execute("UPDATE app_state SET rebuild_due = 1", []).map_err(CommandError::from_db)
        })
        .unwrap();
    let rows =
        || world.session.inspect(world.id(), |open| Ok(count(&open.conn, "link_change"))).unwrap();
    let before = rows();
    assert!(before > 0, "the save was recorded");
    lifecycle::close_normal(&world.session, world.id(), &world.machine, CloseReason::Closed)
        .unwrap();
    lifecycle::open(&world.session, &world.machine, &world.path(), &support::passphrase(), false)
        .unwrap();
    assert_eq!(rows(), before, "the rewrite added or lost rows");

    let mut a = Node::new(1);
    let uid = add_firearm(a.conn(), "Colt", "A1");
    a.run(&format!(
        "INSERT INTO disposition_history (firearm_id, disposition_type, disposition_recipient, disposition_date, reversed_at) \
         SELECT id, 'sold', 'Sam', '2026-01-01', '2026-01-02T00:00:00Z' FROM firearms WHERE uid = '{uid}'"
    ));
    let _copy = a.make_unopened(&folder, "Heron", "Zebra laptop");
    a.close();
    let _scope = db::upgrade::testing::scope(a.dir.path())
        .extra_steps(&[db::upgrade::testing::HISTORY_UID_FILL]);
    let opened = db::open_database(&a.path, &support::passphrase(), &a.machine, false).unwrap();
    let db::Opened::UpgradeDue { conn, .. } = opened else { panic!("the test step is due") };
    db::upgrade::upgrade(&conn, &db::upgrade::build_steps(&a.path), None, &mut |_, _| {}).unwrap();
    assert_eq!(count(&conn, "link_change"), 0, "an upgrade's writes are not changes");
}

// --- Linking ------------------------------------------------------------------

// 041 FR-002, FR-003: a new copy starts identical, with its own identity, and a
// copy made from it is, once accepted, waited for.
#[test]
fn a_new_copy_starts_identical_and_is_waited_for() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    add_photo(a.conn(), &gun, &support::sample_png_bytes());
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    assert_same(&a, &b);
    let database_id = "SELECT database_id FROM app_state";
    assert_ne!(text(a.conn(), database_id), text(b.conn(), database_id));
    assert_ne!(a.id(), b.id());
    assert_eq!(
        text(a.conn(), "SELECT link_id FROM link_self"),
        text(b.conn(), "SELECT link_id FROM link_self")
    );
    settle(&[&a, &b], &folder);

    let c = b.make_copy(&folder, 3, "Otter desktop");
    settle(&[&b, &c], &folder);
    take_turn(&a, &folder);
    set_notes(&a, &gun, "from A");
    let file = only(write(&a, &folder));
    take_turn(&b, &folder);
    take_turn(&a, &folder);
    assert!(folder.files().contains(&file), "C has not applied it yet");
    settle(&[&a, &b, &c], &folder);
    assert!(!folder.files().contains(&file));
    assert_eq!(notes(&c, &gun).as_deref(), Some("from A"));
}

// --- One copy, one installation -----------------------------------------------

fn refuses(path: &Path, computer_n: u8) {
    let before = fs::read(path).unwrap();
    for take_over in [false, true] {
        let outcome =
            db::open_database(path, &support::passphrase(), &computer(computer_n), take_over);
        assert!(
            matches!(outcome, Err(OpenError::LinkedElsewhere)),
            "computer {computer_n}: {:?}",
            outcome.err()
        );
    }
    assert_eq!(fs::read(path).unwrap(), before, "a refused open changed the file");
}

// 041 FR-005, FR-006: a new copy belongs to the first other installation that
// opens it, and every other is refused without a way to open anyway.
#[test]
fn a_linked_copy_opens_only_on_its_own_installation() {
    let (folder, a, mut b, _) = linked_pair();
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Otter desktop");
    refuses(&unopened, 1);
    refuses(&unopened, 2);
    let mut c = Node::file_at(&unopened, 3);
    c.open();
    c.close();
    refuses(&c.path, 1);
    refuses(&c.path, 2);
    b.close();
    refuses(&b.path, 1);
    b.open();
}

// 041 FR-006, FR-008: unlinked collections open as before, and a backup opened
// as a collection of its own is unlinked.
#[test]
fn unlinked_collections_and_backups_opened_directly_open_anywhere() {
    let mut a = Node::new(1);
    a.abandon();
    let outcome = db::open_database(&a.path, &support::passphrase(), &computer(2), false);
    assert!(matches!(outcome, Err(OpenError::OpenElsewhere { .. })), "{:?}", outcome.err());
    let conn = db::open_database(&a.path, &support::passphrase(), &computer(2), true).unwrap();
    drop(conn.expect_ready());

    let folder = Folder::new();
    let world = World::new();
    let copy = TempDir::new().unwrap();
    world
        .session
        .write(world.id(), |conn| {
            link::make_copy(
                conn,
                &world.machine.identity(),
                &support::passphrase(),
                &copy.path().join("Copy.hoplodex"),
                folder.path(),
                "Heron",
                "Zebra laptop",
            )
        })
        .unwrap();
    world.add_firearm("Colt", "Python", "A1");
    lifecycle::close_normal(&world.session, world.id(), &world.machine, CloseReason::Closed)
        .unwrap();
    let backup =
        fs::read_dir(world.folder()).unwrap().next().expect("a backup at close").unwrap().path();

    // Opened the way the app opens it, on another installation.
    let other = World::new();
    lifecycle::close_normal(&other.session, other.id(), &other.machine, CloseReason::Closed)
        .unwrap();
    let own = other.scratch.path().join("Mine.hoplodex");
    fs::copy(&backup, &own).unwrap();
    lifecycle::open(&other.session, &other.machine, &own, &support::passphrase(), false).unwrap();
    let rows = other.session.inspect(other.id(), |open| Ok(link_rows(&open.conn))).unwrap();
    assert_eq!(rows, 0, "a backup opened as its own collection is unlinked");
}

// 041 FR-007: a deliberate move takes a copy to a new installation with its
// unsent changes.
#[test]
fn moving_a_copy_keeps_its_unsent_changes() {
    let (folder, a, mut b, gun) = linked_pair();
    set_notes(&b, &gun, "unsent");
    b.close();
    let mut moved = Node::file_at(&b.path, 3);
    refuses(&moved.path, 3);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    // An open file is held exclusively, so the refusal is checked closed.
    moved.close();
    refuses(&moved.path, 2);
    moved.open();
    write(&moved, &folder);
    compare(&a, &folder);
    accept_all(&a, &folder);
    apply(&a, &folder, &BTreeMap::new());
    assert_eq!(notes(&a, &gun).as_deref(), Some("unsent"));
}

// 041 FR-005: no computer name in the link tables, a changes file or a new copy.
#[test]
fn no_computer_name_is_stored_or_sent() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");
    let new_copy = all_bytes(&support::peek(&unopened));
    assert!(!contains(&new_copy, b"Marigold"), "the new copy names a computer");

    let mut b = Node::file_at(&unopened, 2);
    b.open();
    settle(&[&a, &b], &folder);
    set_notes(&a, &gun, "x");
    let name = only(write(&a, &folder));
    let file = File::read(&folder.file(&name));
    assert!(!contains(&file.bytes, b"Marigold"));
    assert!(!contains(&all_bytes(&file.read_by(&b).conn), b"Marigold"));
    for node in [&a, &b] {
        for table in LINK_TABLES {
            let rows: String = node
                .conn()
                .prepare(&format!("SELECT * FROM {table}"))
                .unwrap()
                .query_map([], |r| {
                    Ok((0..r.as_ref().column_count())
                        .map(|i| format!("{:?}", r.get::<_, rusqlite::types::Value>(i)))
                        .collect::<String>())
                })
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(!rows.contains("Marigold"), "{table} names a computer");
        }
    }
}

// --- Files ----------------------------------------------------------------------

// 041 FR-012, FR-013, FR-014: a file holds what changed and what it points to,
// opens only for its recipients, and is named by writer and number.
#[test]
fn a_file_holds_only_what_changed_and_what_it_points_to() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let quiet = add_firearm(a.conn(), "Sig", "Q1");
    add_photo(a.conn(), &gun, &support::sample_png_bytes());
    let policy = add_policy(a.conn(), "Home");
    a.run(&format!(
        "UPDATE firearms SET insurance_policy_id = (SELECT id FROM insurance_policies WHERE uid = '{policy}'), \
         scheduled_coverage_amount = 5 WHERE uid = '{gun}'"
    ));
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    set_notes(&a, &gun, "first");
    write(&a, &folder);
    let first =
        folder.files().iter().filter(|n| n.starts_with(&a.id())).map(|n| number_of(n)).min();
    assert_eq!(first, Some(1));
    settle(&[&a, &b], &folder);
    assert!(write(&a, &folder).is_empty(), "nothing to say writes nothing");

    set_notes(&a, &gun, "changed");
    let name = only(write(&a, &folder));
    assert!(is_finished_name(&name) && name.len() <= 69, "{name}");
    assert!(name.starts_with(&a.id()) && number_of(&name) > 1, "{name}");
    set_notes(&a, &gun, "again");
    let next = only(write(&a, &folder));
    assert_eq!(number_of(&next), number_of(&name) + 1);

    let file = File::read(&folder.file(&name));
    assert_eq!(hex(&file.writer), a.id());
    assert_eq!(file.locked.len(), 1, "one recipient, B");
    assert_eq!(hex(&file.locked[0].recipient), b.id());
    let payload = file.read_by(&b);
    let passphrase =
        hoplodex_lib::services::passphrase::Passphrase::from_input(payload.passphrase.clone());
    drop(db::check_copy(&payload.path, &passphrase).expect("the schema check passes"));
    assert_eq!(text(&payload.conn, "SELECT group_concat(uid) FROM firearms"), gun);
    assert!(!contains(&all_bytes(&payload.conn), quiet.as_bytes()));
    assert_eq!(count(&payload.conn, "photos"), 0, "an unchanged photo is not sent");
    assert_eq!(text(&payload.conn, "SELECT uid FROM insurance_policies"), policy);
    assert_eq!(
        text(
            &payload.conn,
            "SELECT group_concat(kind || ':' || uid || ':' || field_group) FROM link_change"
        ),
        format!("firearm:{gun}:notes")
    );
}

// 041 FR-012: a stopped write leaves no file and never reuses its number; only
// finished names are read; a damaged file is refused.
#[test]
fn a_stopped_write_uses_up_its_number_and_only_whole_files_are_read() {
    let (folder, a, b, gun) = linked_pair();
    let mut last = 0;
    for step in [Step::NumberTaken, Step::TempWritten] {
        set_notes(&a, &gun, &format!("{step:?}"));
        let before = folder.files();
        {
            let _stop = link::testing::fail_at(step);
            link::write(a.conn(), folder.path()).expect_err("stopped");
        }
        let finished: Vec<_> =
            folder.files().difference(&before).filter(|n| is_finished_name(n)).cloned().collect();
        assert!(finished.is_empty(), "{step:?} left {finished:?}");
        let name = only(write(&a, &folder));
        assert!(number_of(&name) > last + 1, "{step:?}: the number was reused");
        last = number_of(&name);
        take_turn(&b, &folder);
        assert_eq!(notes(&b, &gun), Some(format!("{step:?}")), "the skipped number held it back");
        take_turn(&a, &folder);
        assert!(folder.files().iter().all(|n| !n.ends_with(".tmp")), "a temporary file stayed");
    }

    // A crash after the rename: the next write still works and reads.
    set_notes(&a, &gun, "renamed");
    {
        let _stop = link::testing::fail_at(Step::Renamed);
        link::write(a.conn(), folder.path()).expect_err("stopped");
    }
    set_notes(&a, &gun, "after");
    write(&a, &folder);
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("after"));
    settle(&[&a, &b], &folder);

    // A leftover temporary file is securely deleted by its writer; another's
    // is ignored by readers.
    let leftover = folder.file(&format!("{}-900.hoplodex-changes.tmp", a.id()));
    assert!(leftover.file_name().unwrap().len() <= 73);
    fs::write(&leftover, vec![0xA5u8; 8192]).unwrap();
    let witness = Witness::on(leftover);
    let foreign = format!("{}-1.hoplodex-changes.tmp", "f".repeat(32));
    fs::write(folder.file(&foreign), b"half a file").unwrap();
    set_notes(&a, &gun, "next");
    let name = only(write(&a, &folder));
    witness.assert_wiped();
    assert_eq!(refused(&b, &folder, &foreign), None);
    assert_eq!(held(&b, &folder, &foreign), None);

    // Truncated, then damaged.
    let whole = fs::read(folder.file(&name)).unwrap();
    fs::write(folder.file(&name), &whole[..whole.len() - 1]).unwrap();
    assert_eq!(refused(&b, &folder, &name), Some(RefusalReason::Damaged));
    let mut flipped = whole.clone();
    let at = flipped.len() - 100;
    flipped[at] ^= 1;
    fs::write(folder.file(&name), &flipped).unwrap();
    assert_eq!(refused(&b, &folder, &name), Some(RefusalReason::Damaged));
    assert!(compare(&b, &folder).changes.is_empty());
    fs::write(folder.file(&name), &whole).unwrap();
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("next"));
}

// 041 FR-014, FR-015: a file stays until every copy has confirmed it, only its
// writer deletes it, and a settled exchange writes nothing more.
#[test]
fn a_file_stays_until_confirmed_and_only_its_writer_deletes_it() {
    let (folder, a, b, c, gun) = linked_trio();
    set_notes(&a, &gun, "new");
    let file = only(write(&a, &folder));
    take_turn(&b, &folder);
    assert!(folder.files().contains(&file), "a reader never deletes");
    take_turn(&a, &folder);
    assert!(folder.files().contains(&file), "C has not confirmed it");
    take_turn(&c, &folder);
    assert!(folder.files().contains(&file), "only A deletes it");
    settle(&[&a, &b, &c], &folder);
    assert!(!folder.files().contains(&file));
    let quiet = folder.files();
    for node in [&a, &b, &c] {
        assert!(take_turn(node, &folder).is_empty());
    }
    assert_eq!(folder.files(), quiet);
}

// 041 FR-016, FR-021: nothing applies twice, and a file waits for its writer's
// previous one and for what that writer had applied.
#[test]
fn files_apply_once_and_in_their_order() {
    let (folder, a, b, c, gun) = linked_trio();
    set_notes(&a, &gun, "one");
    let first = only(write(&a, &folder));
    a.run(&format!("UPDATE firearms SET finish = 'Blued' WHERE uid = '{gun}'"));
    let second = only(write(&a, &folder));
    let kept = fs::read(folder.file(&first)).unwrap();

    fs::remove_file(folder.file(&first)).unwrap();
    assert_eq!(held(&b, &folder, &second), Some(WaitReason::Predecessor));
    assert!(compare(&b, &folder).changes.is_empty());
    fs::write(folder.file(&first), &kept).unwrap();
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("one"));

    // B settles over A's change after seeing it; C must see A's first.
    set_notes(&b, &gun, "two");
    let from_b = only(write(&b, &folder));
    fs::remove_file(folder.file(&first)).unwrap();
    assert_eq!(held(&c, &folder, &from_b), Some(WaitReason::Predecessor));
    fs::write(folder.file(&first), &kept).unwrap();
    take_turn(&c, &folder);
    assert_eq!(notes(&c, &gun).as_deref(), Some("two"));
    fs::write(folder.file(&first), &kept).unwrap();
    assert!(compare(&c, &folder).changes.is_empty(), "applied twice");
}

// --- Comparing and applying ----------------------------------------------------

// 041 FR-017: per field group, a change, the same value or a conflict.
#[test]
fn each_field_group_is_a_change_the_same_value_or_a_conflict() {
    // (kind, table, group, change on A, a different change on B)
    const CASES: &[(&str, &str, &str, &str, &str)] = &[
        ("firearm", "firearms", "make", "make = 'Ma'", "make = 'Mb'"),
        ("firearm", "firearms", "model", "model = 'Ma'", "model = 'Mb'"),
        (
            "firearm",
            "firearms",
            "serial",
            "serial_number = serial_number || 'a'",
            "serial_number = serial_number || 'b'",
        ),
        ("firearm", "firearms", "type", "capacity = 8", "capacity = 9"),
        ("firearm", "firearms", "caliber", "caliber = 'a'", "caliber = 'b'"),
        ("firearm", "firearms", "cartridge", "cartridge = 'a'", "cartridge = 'b'"),
        ("firearm", "firearms", "nickname", "nickname = uid || 'a'", "nickname = uid || 'b'"),
        ("firearm", "firearms", "notes", "notes = 'a'", "notes = 'b'"),
        ("firearm", "firearms", "accessories", "accessories = 'a'", "accessories = 'b'"),
        (
            "firearm",
            "firearms",
            "overallLength",
            "overall_length_hundredths = 7",
            "overall_length_hundredths = 8",
        ),
        ("firearm", "firearms", "weight", "weight_tenths_oz = 7", "weight_tenths_oz = 8"),
        ("firearm", "firearms", "finish", "finish = 'a'", "finish = 'b'"),
        ("firearm", "firearms", "condition", "condition = 'good'", "condition = 'fair'"),
        (
            "firearm",
            "firearms",
            "origin",
            "origin = 'domestic', year_of_manufacture = 1980",
            "origin = 'domestic', year_of_manufacture = 1981",
        ),
        (
            "firearm",
            "firearms",
            "registration",
            "registration_class_id = 1",
            "registration_class_id = 2",
        ),
        (
            "firearm",
            "firearms",
            "status",
            "status = 'disposed', disposition_type = 'sold', disposition_recipient = 'a', disposition_date = '2026-01-01', disposition_price = 1",
            "status = 'disposed', disposition_type = 'gifted', disposition_recipient = 'b', disposition_date = '2026-01-01', disposition_price = 1",
        ),
        ("firearm", "firearms", "value", "estimated_value = 1", "estimated_value = 2"),
        (
            "firearm",
            "firearms",
            "verified",
            "verified_on = '2026-01-01'",
            "verified_on = '2026-01-02'",
        ),
        ("firearm", "firearms", "acquired", "acquisition_source = 'a'", "acquisition_source = 'b'"),
        (
            "firearm",
            "firearms",
            "storageLocation",
            "storage_location_id = (SELECT id FROM storage_locations WHERE name = 'Safe')",
            "storage_location_id = (SELECT id FROM storage_locations WHERE name = 'Cabinet')",
        ),
        ("accessory", "accessories", "kind", "accessory_kind_id = 2", "accessory_kind_id = 3"),
        ("accessory", "accessories", "make", "make = 'Ma'", "make = 'Mb'"),
        ("accessory", "accessories", "notes", "notes = 'a'", "notes = 'b'"),
        ("accessory", "accessories", "value", "estimated_value = 1", "estimated_value = 2"),
        ("policy", "insurance_policies", "name", "name = name || ' a'", "name = name || ' b'"),
        (
            "policy",
            "insurance_policies",
            "policyNumber",
            "policy_number = 'a'",
            "policy_number = 'b'",
        ),
        ("policy", "insurance_policies", "notes", "notes = 'a'", "notes = 'b'"),
        (
            "policy",
            "insurance_policies",
            "dates",
            "effective_end_date = '2028-01-01'",
            "effective_end_date = '2029-01-01'",
        ),
        (
            "policy",
            "insurance_policies",
            "blanket",
            "blanket_coverage_limit = 1",
            "blanket_coverage_limit = 2",
        ),
        ("location", "storage_locations", "name", "name = name || ' a'", "name = name || ' b'"),
        ("location", "storage_locations", "notes", "notes = 'a'", "notes = 'b'"),
    ];
    let folder = Folder::new();
    let a = Node::new(1);
    add_location(a.conn(), "Safe");
    add_location(a.conn(), "Cabinet");
    // Three records per case: changed on A only, the same on both, different.
    let records: Vec<[String; 3]> = CASES
        .iter()
        .enumerate()
        .map(|(i, case)| {
            [0, 1, 2].map(|k| match case.0 {
                "firearm" => add_firearm(a.conn(), "Colt", &format!("S{i}-{k}")),
                "accessory" => add_accessory(a.conn(), &format!("L{i}-{k}")),
                "policy" => add_policy(a.conn(), &format!("P{i}-{k}")),
                _ => add_location(a.conn(), &format!("W{i}-{k}")),
            })
        })
        .collect();
    // Unscheduled coverage may not overlap, so the three policies given it
    // each get a year of their own.
    for (case, uids) in CASES.iter().zip(&records) {
        if case.2 == "blanket" {
            for (year, uid) in (2030..).zip(uids) {
                a.run(&format!(
                    "UPDATE insurance_policies SET effective_start_date = '{year}-01-01', \
                     effective_end_date = '{year}-06-01', blanket_coverage_limit = 10, limit_per_record = 1, \
                     mounted_accessories_share_limit = 0, covers_unattached_accessories = 0, \
                     covers_every_storage_location = 1 WHERE uid = '{uid}'"
                ));
            }
        }
    }
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    let set = |node: &Node, table: &str, assignment: &str, uid: &str| {
        node.run(&format!("UPDATE {table} SET {assignment} WHERE uid = '{uid}'"));
    };
    for (case, [changed, same, conflicting]) in CASES.iter().zip(&records) {
        set(&a, case.1, case.3, changed);
        set(&a, case.1, case.3, same);
        set(&b, case.1, case.3, same);
        set(&a, case.1, case.3, conflicting);
        set(&b, case.1, case.4, conflicting);
    }
    write(&a, &folder);
    let comparison = compare(&b, &folder);
    let mut wrong = Vec::new();
    for (case, [changed, same, conflicting]) in CASES.iter().zip(&records) {
        let status = |uid: &str| {
            change(&comparison, uid, case.2).filter(|c| c.kind == case.0).map(|c| c.status)
        };
        for (what, uid, expected) in [
            ("changed", changed, Some(Status::Change)),
            ("same value", same, None),
            ("conflict", conflicting, Some(Status::Conflict)),
        ] {
            if status(uid) != expected {
                wrong.push(format!("{} {} {what}: {:?}", case.0, case.2, status(uid)));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let choices = choose_conflicts(&comparison, Choice::Theirs);
    apply(&b, &folder, &choices);
    write(&b, &folder);
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);
}

// 041 FR-017: photos, documents, the main photo, mounts, coverage and history.
#[test]
fn attachments_main_photo_mounts_coverage_and_history_are_exchanged() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let other = add_firearm(a.conn(), "Sig", "A2");
    let part = add_accessory(a.conn(), "Leupold");
    let policy = add_policy(a.conn(), "Home");
    let old_photo = add_photo(a.conn(), &gun, &support::sample_png_bytes());
    let old_document = add_document(a.conn(), &gun, "old words");
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    let conn = a.conn();
    let photo = add_photo(conn, &gun, &support::sample_png_bytes());
    let document = add_document(conn, &gun, "new words");
    photos::set_thumbnail_photo(conn, firearm_ref(conn, &gun), id_of(conn, "photos", &photo))
        .unwrap();
    let item = RecordRef::Accessory(id_of(conn, "accessories", &part));
    mounts::mount_record(conn, &MountRecordInput { item, host: Some(firearm_ref(conn, &gun)) })
        .unwrap();
    insurance::assign_firearm_coverage(
        conn,
        id_of(conn, "firearms", &gun),
        Some(id_of(conn, "insurance_policies", &policy)),
        Some(300),
    )
    .unwrap();
    let dispose = serde_json::from_value(
        json!({ "dispositionType": "sold", "recipient": "Sam", "date": "2026-02-01", "price": 1 }),
    )
    .unwrap();
    firearms::dispose_firearm(conn, id_of(conn, "firearms", &other), &dispose).unwrap();
    firearms::reverse_disposition(
        conn,
        id_of(conn, "firearms", &other),
        &serde_json::from_value(json!({ "history": "keep" })).unwrap(),
    )
    .unwrap();
    write(&a, &folder);
    let comparison = compare(&b, &folder);
    for (uid, group) in [
        (&photo, "added"),
        (&document, "added"),
        (&gun, "mainPhoto"),
        (&part, "mount"),
        (&gun, "coverage"),
        (&other, "dispositionHistory"),
    ] {
        assert!(change(&comparison, uid, group).is_some(), "{group} of {uid} is not listed");
    }
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);

    photos::delete_photo(a.conn(), id_of(a.conn(), "photos", &old_photo), true).unwrap();
    documents::delete_document(
        a.conn(),
        id_of(a.conn(), "document_attachments", &old_document),
        true,
    )
    .unwrap();
    mounts::mount_record(a.conn(), &MountRecordInput { item, host: None }).unwrap();
    write(&a, &folder);
    let comparison = compare(&b, &folder);
    assert!(change(&comparison, &old_photo, "deleted").is_some());
    assert!(change(&comparison, &old_document, "deleted").is_some());
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);

    // Both mount the same item elsewhere: a conflict.
    let mount_on = |node: &Node, host: &str| {
        let conn = node.conn();
        let item = RecordRef::Accessory(id_of(conn, "accessories", &part));
        mounts::mount_record(conn, &MountRecordInput { item, host: Some(firearm_ref(conn, host)) })
            .unwrap();
    };
    mount_on(&a, &gun);
    mount_on(&b, &other);
    write(&a, &folder);
    let comparison = compare(&b, &folder);
    assert_eq!(change(&comparison, &part, "mount").unwrap().status, Status::Conflict);
}

// 041 FR-018, FR-019: new records, deletes and deletes against changes.
#[test]
fn new_and_deleted_records_are_listed_and_a_deleted_one_can_come_back() {
    let folder = Folder::new();
    let a = Node::new(1);
    let clean = add_firearm(a.conn(), "Colt", "C1");
    let kept_there = add_firearm(a.conn(), "Colt", "C2");
    let kept_here = add_firearm(a.conn(), "Colt", "C3");
    add_photo(a.conn(), &kept_here, &support::sample_png_bytes());
    add_document(a.conn(), &kept_here, "its papers");
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    let new_gun = add_firearm(a.conn(), "Sig", "N1");
    let new_part = add_accessory(a.conn(), "Leupold");
    let new_policy = add_policy(a.conn(), "Cabin");
    let new_place = add_location(a.conn(), "Attic");
    delete_firearm(&a, &clean);
    delete_firearm(&a, &kept_there);
    set_notes(&b, &kept_there, "still mine");
    set_notes(&a, &kept_here, "changed on A");
    delete_firearm(&b, &kept_here);
    write(&a, &folder);
    let comparison = compare(&b, &folder);
    for uid in [&new_gun, &new_part, &new_policy, &new_place] {
        assert_eq!(change(&comparison, uid, "added").map(|c| c.status), Some(Status::Change));
    }
    assert_eq!(change(&comparison, &clean, "deleted").map(|c| c.status), Some(Status::Change));
    assert_eq!(
        change(&comparison, &kept_there, "deleted").map(|c| c.status),
        Some(Status::Conflict)
    );
    let brought: Vec<_> = comparison.changes.iter().filter(|c| c.uid == kept_here).collect();
    assert!(brought.iter().any(|c| c.status == Status::Conflict), "{brought:?}");

    let mut choices = choose_conflicts(&comparison, Choice::Mine);
    for c in
        comparison.changes.iter().filter(|c| c.uid == kept_here && c.status == Status::Conflict)
    {
        choices.insert(c.key.clone(), Choice::Theirs);
    }
    apply(&b, &folder, &choices);
    write(&b, &folder);
    assert!(!exists(&b, "firearms", &clean));
    assert!(exists(&b, "firearms", &kept_there));
    assert!(exists(&b, "firearms", &kept_here), "brought back");
    settle(&[&a, &b], &folder);
    assert!(exists(&a, "firearms", &kept_there), "keep mine reached A");
    assert_eq!(count(b.conn(), "photos"), 1, "its photo followed");
    assert_eq!(count(b.conn(), "document_attachments"), 1, "its document followed");
    assert_same(&a, &b);
}

// 041 FR-020: a trial run reports what the save rules would refuse.
#[test]
fn a_trial_run_reports_a_refusal_and_changes_nothing() {
    for what in ["firearm", "policy"] {
        let (folder, a, b, _) = linked_pair();
        for node in [&a, &b] {
            if what == "firearm" {
                add_firearm(node.conn(), "Same", "DUP1");
            } else {
                add_policy(node.conn(), "Twice");
            }
        }
        write(&a, &folder);
        let before = snapshot(b.conn());
        let files = folder.bytes();
        let err = link::trial(b.conn(), folder.path(), &BTreeMap::new()).expect_err("refused");
        let name = if what == "firearm" { "Same" } else { "Twice" };
        assert!(err.message.contains(name), "{}", err.message);
        assert_eq!(snapshot(b.conn()), before);
        assert_eq!(folder.bytes(), files);
    }
}

// 041 FR-021: a refusal or stop saves nothing and keeps the files; a damaged,
// wrongly signed, foreign or newer file is refused.
#[test]
fn a_refused_or_stopped_apply_saves_nothing() {
    let (folder, a, b, gun) = linked_pair();
    add_firearm(a.conn(), "Same", "DUP1");
    add_firearm(b.conn(), "Same", "DUP1");
    set_notes(&a, &gun, "with it");
    write(&a, &folder);
    let before = snapshot(b.conn());
    let files = folder.bytes();
    link::apply(b.conn(), folder.path(), &BTreeMap::new()).expect_err("a duplicate");
    assert_eq!((snapshot(b.conn()), folder.bytes()), (before, files));

    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "stopped");
    let name = only(write(&a, &folder));
    let before = snapshot(b.conn());
    {
        let _stop = link::testing::fail_at(Step::BeforeApplyCommit);
        link::apply(b.conn(), folder.path(), &BTreeMap::new()).expect_err("stopped");
    }
    assert_eq!(snapshot(b.conn()), before);
    assert!(folder.files().contains(&name));

    let whole = fs::read(folder.file(&name)).unwrap();
    let signed = File::read(&folder.file(&name)).signed_len;
    let mut bad_signature = whole.clone();
    bad_signature[signed] ^= 1;
    let mut newer = whole.clone();
    newer[9] = 2;
    let (other_folder, other_a, _other_b, other_gun) = linked_pair();
    set_notes(&other_a, &other_gun, "another link");
    let foreign_name = only(write(&other_a, &other_folder));
    let foreign = fs::read(other_folder.file(&foreign_name)).unwrap();
    for (bytes, file, why) in [
        (&bad_signature, &name, RefusalReason::Signature),
        (&newer, &name, RefusalReason::Newer),
        (&foreign, &foreign_name, RefusalReason::OtherLink),
    ] {
        fs::write(folder.file(file), bytes).unwrap();
        assert_eq!(refused(&b, &folder, file), Some(why), "{why:?}");
        assert_eq!(snapshot(b.conn()), before);
        fs::write(folder.file(&name), &whole).unwrap();
        if file != &name {
            fs::remove_file(folder.file(file)).unwrap();
        }
    }
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("stopped"));
}

// 041 FR-017 to FR-019: every kind of change both ways, and the copies match.
#[test]
fn changes_made_on_both_copies_end_up_on_both() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let gone = add_firearm(a.conn(), "Colt", "A2");
    let part = add_accessory(a.conn(), "Leupold");
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    every_save_and_delete(a.conn(), a.dir.path(), 1);
    every_save_and_delete(b.conn(), b.dir.path(), 2);
    set_notes(&a, &gun, "from A");
    b.run(&format!("UPDATE firearms SET finish = 'from B' WHERE uid = '{gun}'"));
    delete_firearm(&a, &gone);
    b.run(&format!("UPDATE accessories SET notes = 'from B' WHERE uid = '{part}'"));
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);
    assert_eq!(notes(&b, &gun).as_deref(), Some("from A"));
    assert!(!exists(&b, "firearms", &gone));
}

// 041 FR-019, decision 3: a choice travels, and two different choices ask again.
#[test]
fn a_settled_conflict_is_not_asked_again_unless_both_settled_it() {
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "A's");
    set_notes(&b, &gun, "B's");
    write(&a, &folder);
    write(&b, &folder);

    // Only B settles, keeping its own: A takes it without a question.
    let comparison = compare(&b, &folder);
    apply(&b, &folder, &choose_conflicts(&comparison, Choice::Mine));
    write(&b, &folder);
    let on_a = compare(&a, &folder);
    assert_eq!(change(&on_a, &gun, "notes").map(|c| c.status), Some(Status::Change));
    settle(&[&a, &b], &folder);
    assert_eq!(
        (notes(&a, &gun).as_deref(), notes(&b, &gun).as_deref()),
        (Some("B's"), Some("B's"))
    );

    // Both settle before seeing the other's choice, differently: asked again.
    set_notes(&a, &gun, "A again");
    set_notes(&b, &gun, "B again");
    write(&a, &folder);
    write(&b, &folder);
    let on_a = compare(&a, &folder);
    let on_b = compare(&b, &folder);
    apply(&a, &folder, &choose_conflicts(&on_a, Choice::Mine));
    apply(&b, &folder, &choose_conflicts(&on_b, Choice::Mine));
    write(&a, &folder);
    write(&b, &folder);
    let again = compare(&a, &folder);
    assert_eq!(change(&again, &gun, "notes").map(|c| c.status), Some(Status::Conflict));
}

// 041 FR-003: three copies converge, one of them exchanging only at the end.
#[test]
fn three_copies_converge() {
    let (folder, a, b, c, gun) = linked_trio();
    set_notes(&a, &gun, "A's notes");
    b.run(&format!("UPDATE firearms SET finish = 'B finish' WHERE uid = '{gun}'"));
    c.run(&format!("UPDATE firearms SET nickname = 'C name' WHERE uid = '{gun}'"));
    add_firearm(c.conn(), "Sig", "C9");
    write(&c, &folder);
    settle(&[&a, &b], &folder);
    set_notes(&b, &gun, "B's later");
    settle(&[&a, &b], &folder);
    settle(&[&a, &b, &c], &folder);
    assert_same(&a, &b);
    assert_same(&a, &c);
    assert_eq!(notes(&c, &gun).as_deref(), Some("B's later"));
}

// --- Match and fallback ----------------------------------------------------------

/// The problems any of `nodes` reports over a few turns.
fn problems(nodes: &[&Node], folder: &Folder) -> Vec<Problem> {
    let mut found = Vec::new();
    for _ in 0..3 {
        for node in nodes {
            found.extend(compare(node, folder).problems);
            take_turn(node, folder);
        }
    }
    found
}

// 041 FR-022, FR-023: a matching pair reports nothing; a change behind the
// core's back and an old copy put back are each reported; a lost file can be
// given up on.
#[test]
fn copies_that_no_longer_match_are_reported() {
    let (folder, mut a, b, gun) = linked_pair();
    set_notes(&a, &gun, "fine");
    assert!(problems(&[&a, &b], &folder).is_empty());

    a.close();
    let raw = Connection::open(&a.path).unwrap();
    raw.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&raw, "main").unwrap();
    raw.execute("UPDATE firearms SET notes = 'behind the back'", []).unwrap();
    drop(raw);
    a.open();
    a.run(&format!("UPDATE firearms SET finish = 'x' WHERE uid = '{gun}'"));
    let found = problems(&[&a, &b], &folder);
    assert!(found.iter().any(|p| matches!(p, Problem::Mismatch { .. })), "{found:?}");

    let (folder, mut a, b, gun) = linked_pair();
    a.close();
    let old = fs::read(&a.path).unwrap();
    a.open();
    set_notes(&a, &gun, "newer");
    settle(&[&a, &b], &folder);
    a.close();
    fs::write(&a.path, &old).unwrap();
    a.open();
    set_notes(&a, &gun, "older again");
    write(&a, &folder);
    let found = compare(&b, &folder).problems;
    assert!(found.iter().any(|p| matches!(p, Problem::Numbering { .. })), "{found:?}");

    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "lost");
    let lost = only(write(&a, &folder));
    a.run(&format!("UPDATE firearms SET finish = 'kept' WHERE uid = '{gun}'"));
    let next = only(write(&a, &folder));
    fs::remove_file(folder.file(&lost)).unwrap();
    assert_eq!(held(&b, &folder, &next), Some(WaitReason::Predecessor));
    link::give_up(b.conn(), &a.id(), number_of(&lost)).unwrap();
    take_turn(&b, &folder);
    assert_eq!(held(&b, &folder, &next), None);
}

// 041 FR-024: comparing whole copies, then a new linked copy.
#[test]
fn whole_copies_can_be_compared_and_relinked() {
    let (folder, a, mut b, gun) = linked_pair();
    let only_here = add_firearm(a.conn(), "Keep", "K1");
    set_notes(&b, &gun, "on B");
    let only_there = add_firearm(b.conn(), "Sig", "T1");
    b.close();
    let comparison = link::compare_copy(a.conn(), &b.path, &support::passphrase()).unwrap();
    assert!(comparison.changes.iter().all(|c| c.uid != only_here), "nothing is deleted on its own");
    let choices = comparison.changes.iter().map(|c| (c.key.clone(), Choice::Theirs)).collect();
    link::apply_copy(a.conn(), &b.path, &support::passphrase(), &choices).unwrap();
    assert!(exists(&a, "firearms", &only_there));
    assert!(exists(&a, "firearms", &only_here));
    assert_eq!(notes(&a, &gun).as_deref(), Some("on B"));

    let b_id =
        link::copies(a.conn()).unwrap().into_iter().find(|c| c.name == "Zebra laptop").unwrap().id;
    link::remove_copy(a.conn(), folder.path(), &b_id).unwrap();
    let fresh = a.make_copy(&folder, 4, "Fresh");
    assert_same(&a, &fresh);
}

// --- Unlinking ------------------------------------------------------------------

// 041 FR-025, FR-026: unlinking clears the copy; its waiting files still apply
// and are deleted once all have them; the last copy deletes everything.
#[test]
fn unlinking_keeps_waiting_changes_and_leaves_nothing_behind() {
    let (folder, a, b, c, gun) = linked_trio();
    set_notes(&a, &gun, "before leaving");
    let waiting = only(write(&a, &folder));
    link::unlink(a.conn(), folder.path()).unwrap();
    assert_eq!(link_rows(a.conn()), 0);
    set_notes(&a, &gun, "after leaving");
    assert_eq!(link_rows(a.conn()), 0, "recording stopped");
    assert!(folder.files().contains(&waiting), "its waiting file stays");

    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("before leaving"));
    let witness = Witness::on(folder.file(&waiting));
    settle(&[&b, &c], &folder);
    witness.assert_wiped();
    assert_eq!(state_of(&b, &text(c.conn(), "SELECT copy_id FROM link_self")), CopyState::Linked);
    assert!(link::copies(b.conn()).unwrap().iter().any(|copy| copy.state == CopyState::Left));

    set_notes(&b, &gun, "B only");
    write(&b, &folder);
    link::unlink(c.conn(), folder.path()).unwrap();
    take_turn(&b, &folder);
    let witnesses: Vec<_> = folder.files().iter().map(|f| Witness::on(folder.file(f))).collect();
    link::unlink(b.conn(), folder.path()).unwrap();
    assert!(folder.files().is_empty(), "{:?}", folder.files());
    for witness in witnesses {
        witness.assert_wiped();
    }
}

// --- Keys and removal ---------------------------------------------------------

// 041 FR-027: every copy has keys of its own, replaced at first opening and at
// a move, and no copy holds another's private key.
#[test]
fn each_copy_has_its_own_keys() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");
    let first = support::peek(&unopened);
    let first_secrets = [
        blob(&first, "SELECT sign_secret FROM link_self"),
        blob(&first, "SELECT receive_secret FROM link_self"),
    ];
    drop(first);
    let mut b = Node::file_at(&unopened, 2);
    b.open();
    let second_secrets = [b.sign_secret(), b.receive_secret()];
    assert_ne!(first_secrets[0], second_secrets[0]);
    assert_ne!(first_secrets[1], second_secrets[1]);
    settle(&[&a, &b], &folder);
    for (holder, other) in [(&a, &b), (&b, &a)] {
        let held = all_bytes(holder.conn());
        assert!(!contains(&held, &other.sign_secret()));
        assert!(!contains(&held, &other.receive_secret()));
    }
    assert!(!contains(&all_bytes(a.conn()), &second_secrets[0]));

    // A move makes new keys, and the old ones sign and read nothing more.
    b.close();
    let mut moved = Node::file_at(&b.path, 3);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    assert_ne!(moved.sign_secret(), second_secrets[0]);
    assert_ne!(moved.receive_secret(), second_secrets[1]);
    write(&moved, &folder);
    settle(&[&a, &moved], &folder);
    set_notes(&a, &gun, "new keys");
    let file = File::read(&folder.file(&only(write(&a, &folder))));
    assert!(file.unlock(&file.locked[0], &second_secrets[1]).is_none(), "the old key reads it");

    set_notes(&moved, &gun, "from new keys");
    let name = only(write(&moved, &folder));
    let mut forged = fs::read(folder.file(&name)).unwrap();
    resign(&mut forged, &second_secrets[0]);
    fs::write(folder.file(&name), &forged).unwrap();
    assert_eq!(refused(&a, &folder, &name), Some(RefusalReason::Signature));
}

// 041 FR-028, FR-029: a removed copy, its database in hand, reads nothing new
// and nothing it signs applies.
#[test]
fn a_removed_copy_reads_and_writes_nothing() {
    let (folder, a, b, c, gun) = linked_trio();
    let removed = c.id();
    link::remove_copy(a.conn(), folder.path(), &removed).unwrap();
    set_notes(&a, &gun, "secret from C");
    let name = only(write(&a, &folder));
    let file = File::read(&folder.file(&name));
    assert!(file.locked.iter().all(|l| hex(&l.recipient) != removed));
    for entry in &file.locked {
        assert!(file.unlock(entry, &c.receive_secret()).is_none(), "C opens it");
    }

    set_notes(&c, &gun, "C's change");
    let from_c = only(write(&c, &folder));
    let before = snapshot(a.conn());
    assert_eq!(refused(&a, &folder, &from_c), Some(RefusalReason::Signature));
    assert!(compare(&a, &folder).changes.is_empty());

    // Made to look like B's.
    let mut forged = fs::read(folder.file(&from_c)).unwrap_or_else(|_| {
        set_notes(&c, &gun, "again");
        fs::read(folder.file(&only(write(&c, &folder)))).unwrap()
    });
    forged[WRITER_AT..WRITER_AT + 16].copy_from_slice(&id_bytes(&b.id()));
    resign(&mut forged, &c.sign_secret());
    let as_b = format!("{}-{}.hoplodex-changes", b.id(), 900);
    fs::write(folder.file(&as_b), &forged).unwrap();
    assert_eq!(refused(&a, &folder, &as_b), Some(RefusalReason::Signature));
    assert_eq!(snapshot(a.conn()), before);
}

// 041 FR-029, FR-031: the removed copy's waiting files go, and the others'
// are re-issued and apply once.
#[test]
fn a_removal_re_issues_the_waiting_files_and_nothing_applies_twice() {
    let (folder, a, b, c, gun) = linked_trio();
    let d = a.make_copy(&folder, 4, "Fourth");
    settle(&[&a, &b, &c, &d], &folder);
    let removed = c.id();
    set_notes(&c, &gun, "C waiting");
    let from_c = only(write(&c, &folder));
    set_notes(&a, &gun, "A waiting");
    let original = only(write(&a, &folder));
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("A waiting"));
    let original_bytes = fs::read(folder.file(&original)).unwrap();
    let witnesses = [Witness::on(folder.file(&from_c)), Witness::on(folder.file(&original))];
    let old_key = File::read(&folder.file(&original));

    link::remove_copy(a.conn(), folder.path(), &removed).unwrap();
    for witness in witnesses {
        witness.assert_wiped();
    }
    let reissue = folder
        .files()
        .into_iter()
        .map(|name| (File::read(&folder.file(&name)), name))
        .find(|(file, _)| file.reissues == number_of(&original))
        .expect("a re-issue");
    assert_ne!(number_of(&reissue.1), number_of(&original));
    assert_eq!(
        (reissue.0.previous_number, reissue.0.previous_id),
        (old_key.previous_number, old_key.previous_id)
    );
    assert!(reissue.0.locked.iter().all(|l| reissue.0.unlock(l, &c.receive_secret()).is_none()));
    assert_ne!(reissue.0.key_for(&b), old_key.key_for(&b), "a new file key");

    accept_all(&b, &folder);
    compare(&b, &folder);
    accept_all(&b, &folder);
    assert!(compare(&b, &folder).changes.is_empty(), "B had applied the original");

    compare(&d, &folder);
    accept_all(&d, &folder);
    let on_d = compare(&d, &folder);
    assert_eq!(change(&on_d, &gun, "notes").map(|c| c.status), Some(Status::Change));
    apply(&d, &folder, &BTreeMap::new());
    fs::write(folder.file(&original), &original_bytes).unwrap();
    assert!(compare(&d, &folder).changes.is_empty(), "the original applied after its re-issue");
    assert_eq!(notes(&d, &gun).as_deref(), Some("A waiting"));
    fs::remove_file(folder.file(&original)).unwrap();

    a.run(&format!("UPDATE firearms SET finish = 'after' WHERE uid = '{gun}'"));
    write(&a, &folder);
    take_turn(&d, &folder);
    assert_eq!(
        text(d.conn(), &format!("SELECT finish FROM firearms WHERE uid = '{gun}'")),
        "after"
    );
}

// 041 FR-030: each copy answers a removal before it writes or applies; it can
// remove the sender instead.
#[test]
fn a_removal_waits_for_every_copys_answer() {
    let (folder, a, b, c, gun) = linked_trio();
    let removed = c.id();
    let a_id = a.id();
    set_notes(&b, &gun, "B unsent");
    link::remove_copy(a.conn(), folder.path(), &removed).unwrap();
    compare(&b, &folder);
    let notice = pending_notice(&b, NoticeKind::Removed, &removed);
    assert_eq!(link::write(b.conn(), folder.path()).unwrap_err().code, "LINK_NOTICE_UNANSWERED");
    assert_eq!(
        link::apply(b.conn(), folder.path(), &BTreeMap::new()).unwrap_err().code,
        "LINK_NOTICE_UNANSWERED"
    );
    link::answer(b.conn(), folder.path(), &notice, Answer::Accept).unwrap();
    settle(&[&a, &b], &folder);
    assert_same(&a, &b);
    assert_eq!(state_of(&b, &removed), CopyState::Removed);

    // The sender is the one not to trust.
    let (folder, a2, b2, c2, _) = linked_trio();
    let (sender, gone) = (a2.id(), c2.id());
    link::remove_copy(a2.conn(), folder.path(), &gone).unwrap();
    compare(&b2, &folder);
    link::answer(
        b2.conn(),
        folder.path(),
        &pending_notice(&b2, NoticeKind::Removed, &gone),
        Answer::Remove,
    )
    .unwrap();
    assert_eq!(state_of(&b2, &sender), CopyState::Removed);
    assert_eq!(state_of(&b2, &gone), CopyState::Linked, "C stays linked on B");
    assert_ne!(a_id, sender);

    // The copies the removed one made are listed.
    let (folder, a3, b3, _) = linked_pair();
    let child = b3.make_copy(&folder, 4, "B's child");
    settle(&[&a3, &b3, &child], &folder);
    link::remove_copy(a3.conn(), folder.path(), &b3.id()).unwrap();
    let listed = link::copies(a3.conn()).unwrap();
    assert!(
        listed
            .iter()
            .any(|copy| copy.id == child.id() && copy.made_by.as_deref() == Some(b3.id().as_str()))
    );
}

// --- New and moved copies -------------------------------------------------------

// 041 FR-035, FR-037: every other copy is told who made or moved a copy, and
// the list names them.
#[test]
fn new_and_moved_copies_are_reported_on_every_other_copy() {
    let (folder, a, b, c, _) = linked_trio();
    let mut d = b.make_copy(&folder, 4, "Falcon workshop");
    let made = d.id();
    take_turn(&b, &folder);
    compare(&a, &folder);
    // C hears of D through A, not from B's file.
    let b_files: Vec<_> = folder.files().into_iter().filter(|f| f.starts_with(&b.id())).collect();
    let kept: Vec<_> =
        b_files.iter().map(|f| (f.clone(), fs::read(folder.file(f)).unwrap())).collect();
    accept_all(&a, &folder);
    write(&a, &folder);
    for (name, _) in &kept {
        fs::remove_file(folder.file(name)).unwrap();
    }
    compare(&c, &folder);
    let notice = link::notices(c.conn())
        .unwrap()
        .into_iter()
        .find(|n| n.kind == NoticeKind::Made && n.about == made)
        .expect("C is told of D");
    assert_eq!(notice.by, b.id(), "B made it, however the notice arrived");
    assert_eq!(notice.name.as_deref(), Some("Falcon workshop"));
    assert!(!notice.at.is_empty() && !notice.received_at.is_empty());
    for (name, bytes) in kept {
        fs::write(folder.file(&name), bytes).unwrap();
    }
    settle(&[&a, &b, &c, &d], &folder);

    d.close();
    let mut moved = Node::file_at(&d.path, 5);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    write(&moved, &folder);
    for node in [&a, &b, &c] {
        compare(node, &folder);
        let notices = link::notices(node.conn()).unwrap();
        let notice = notices
            .iter()
            .find(|n| n.kind == NoticeKind::Moved && n.about == made)
            .expect("told of the move");
        assert_eq!(notice.by, made);
        assert!(notice.needs_answer);
        accept_all(node, &folder);
    }
    let listed = link::copies(a.conn()).unwrap();
    let entry = listed.iter().find(|copy| copy.id == made).unwrap();
    assert_eq!(entry.name, "Falcon workshop");
    assert_eq!(entry.made_by.as_deref(), Some(b.id().as_str()));
    assert!(
        entry.moved_at.is_some() && entry.heard_at.is_some() && entry.first_opened_at.is_some()
    );

    // A relayed notice altered to name another maker is refused.
    let (folder, a, b, c, _) = linked_trio();
    let d = b.make_copy(&folder, 4, "Fourth");
    let made = d.id();
    take_turn(&b, &folder);
    compare(&a, &folder);
    accept_all(&a, &folder);
    a.run(&format!(
        "UPDATE link_notice SET by_copy = '{}' WHERE kind = 'made' AND about_copy = '{made}'",
        a.id()
    ));
    for name in folder.files().into_iter().filter(|f| f.starts_with(&b.id())) {
        fs::remove_file(folder.file(&name)).unwrap();
    }
    write(&a, &folder);
    compare(&c, &folder);
    assert!(
        link::notices(c.conn()).unwrap().iter().all(|n| !(n.about == made && n.by == a.id())),
        "an altered notice was taken"
    );
}

// 041 FR-036: until answered, nothing is written or applied; accepting writes
// only a key supplement; each copy answers for itself.
#[test]
fn a_new_copy_gets_nothing_until_accepted() {
    let (folder, a, b, c, gun) = linked_trio();
    let before = folder.bytes();
    let d = a.make_copy(&folder, 4, "Fourth");
    let aside = a.dir.path().join("aside");
    fs::create_dir(&aside).unwrap();
    let told: Vec<_> = folder.files().into_iter().filter(|n| !before.contains_key(n)).collect();
    for name in &told {
        fs::rename(folder.file(name), aside.join(name)).unwrap();
    }
    set_notes(&c, &gun, "waiting on C");
    let waiting = only(write(&c, &folder));
    for name in &told {
        fs::rename(aside.join(name), folder.file(name)).unwrap();
    }
    let made = d.id();
    take_turn(&a, &folder);
    compare(&c, &folder);
    let notice = pending_notice(&c, NoticeKind::Made, &made);
    assert_eq!(link::write(c.conn(), folder.path()).unwrap_err().code, "LINK_NOTICE_UNANSWERED");
    assert_eq!(held(&d, &folder, &waiting), Some(WaitReason::Key));

    // A's answer is not C's.
    take_turn(&b, &folder);
    assert!(link::notices(c.conn()).unwrap().iter().any(|n| n.id == notice && n.needs_answer));

    let before = folder.bytes();
    link::answer(c.conn(), folder.path(), &notice, Answer::Accept).unwrap();
    write(&c, &folder);
    let after = folder.bytes();
    let new: Vec<_> = after.keys().filter(|k| !before.contains_key(*k)).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(File::read(&folder.file(new[0])).kind, 1, "a key supplement");
    for (name, bytes) in &before {
        assert!(after.get(name).is_none_or(|b| b == bytes), "{name} was changed");
    }
    compare(&d, &folder);
    accept_all(&d, &folder);
    assert_eq!(held(&d, &folder, &waiting), None);
    take_turn(&d, &folder);
    assert_eq!(notes(&d, &gun).as_deref(), Some("waiting on C"));
    assert!(compare(&d, &folder).changes.is_empty(), "applied twice");

    for answer in [Answer::Remove, Answer::RemoveWithMaker] {
        let (folder, a, b, c, _) = linked_trio();
        let d = b.make_copy(&folder, 4, "Fourth");
        let (made, maker) = (d.id(), b.id());
        take_turn(&b, &folder);
        compare(&c, &folder);
        link::answer(c.conn(), folder.path(), &pending_notice(&c, NoticeKind::Made, &made), answer)
            .unwrap();
        assert_eq!(state_of(&c, &made), CopyState::Removed);
        let maker_state = state_of(&c, &maker);
        assert_eq!(
            maker_state == CopyState::Removed,
            answer == Answer::RemoveWithMaker,
            "{maker_state:?}"
        );
        drop(a);
    }
}

// 041 FR-037: names travel only inside the encrypted database.
#[test]
fn a_copys_name_is_never_in_the_clear() {
    let (folder, a, b, gun) = linked_pair();
    set_notes(&a, &gun, "x");
    write(&a, &folder);
    set_notes(&b, &gun, "y");
    write(&b, &folder);
    compare(&a, &folder);
    accept_all(&a, &folder);
    let found = compare(&a, &folder);
    apply(&a, &folder, &choose_conflicts(&found, Choice::Mine));
    let _third = a.make_copy(&folder, 3, "Secretive otter");
    write(&a, &folder);
    assert!(!folder.files().is_empty());
    for name in folder.files() {
        let bytes = fs::read(folder.file(&name)).unwrap();
        for held in ["Zebra laptop", "Secretive otter", "copy 1"] {
            assert!(!name.contains(held));
            assert!(!contains(&bytes, held.as_bytes()), "{name} holds {held:?} in the clear");
        }
    }
}

// 041 FR-038, FR-040: new keys are handed over signed by the old and the new,
// and waiting files are opened by a supplement without being written again.
#[test]
fn new_keys_are_handed_over_and_waiting_files_are_not_rewritten() {
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    let c = a.make_copy(&folder, 3, "Otter desktop");
    settle(&[&a, &c], &folder);
    let (_dir, unopened) = a.make_unopened(&folder, "Heron", "Zebra laptop");
    take_turn(&c, &folder);
    set_notes(&a, &gun, "waiting for B");
    let waiting = only(write(&a, &folder));
    let waiting_bytes = fs::read(folder.file(&waiting)).unwrap();

    let mut b = Node::file_at(&unopened, 2);
    b.open();
    let handover = only(write(&b, &folder));
    let file = File::read(&folder.file(&handover));
    assert_eq!(file.replacements.len(), 1);
    assert_eq!(file.replacements[0].reason, 1);
    assert!(file.replacement_verifies(&file.replacements[0]));
    assert!(file.signature_verifies(&file.replacements[0].new_sign));
    assert_ne!(file.replacements[0].old_receive, file.replacements[0].new_receive);

    // Each half of the double signature, and the writer and link, matter.
    for (at, what) in [
        (OLD_SIGNATURE_AT, "old signature"),
        (NEW_SIGNATURE_AT, "new signature"),
        (WRITER_AT, "writer"),
        (LINK_AT, "link"),
    ] {
        let whole = fs::read(folder.file(&handover)).unwrap();
        let mut doctored = whole.clone();
        doctored[at] ^= 1;
        resign(&mut doctored, &b.sign_secret());
        fs::write(folder.file(&handover), &doctored).unwrap();
        let mut c_view = compare(&c, &folder);
        c_view.refused.retain(|(name, _)| name == &handover);
        assert!(!c_view.refused.is_empty() || held(&c, &folder, &handover).is_some(), "{what}");
        fs::write(folder.file(&handover), &whole).unwrap();
    }

    compare(&c, &folder);
    assert!(
        link::notices(c.conn())
            .unwrap()
            .iter()
            .all(|n| !(n.kind == NoticeKind::Opened && n.needs_answer))
    );
    let before = folder.bytes();
    take_turn(&a, &folder);
    let supplement: Vec<_> = folder
        .files()
        .into_iter()
        .filter(|n| !before.contains_key(n) && n.starts_with(&a.id()))
        .map(|n| File::read(&folder.file(&n)))
        .filter(|f| f.kind == 1)
        .collect();
    assert_eq!(supplement.len(), 1, "one supplement");
    assert!(supplement[0].locked.iter().any(|l| l.number == number_of(&waiting)
        && supplement[0].unlock(l, &b.receive_secret()).is_some()));
    assert!(supplement[0].database.is_empty(), "no content is sent again");
    assert!(folder.bytes().get(&waiting).is_none_or(|bytes| *bytes == waiting_bytes));
    take_turn(&b, &folder);
    assert_eq!(notes(&b, &gun).as_deref(), Some("waiting for B"));

    // A copy that hears of the new keys only from another takes them too.
    let (folder3, a3, b3, c3, gun3) = linked_trio();
    let (_dir3, unopened3) = a3.make_unopened(&folder3, "Heron", "Fourth");
    for node in [&a3, &b3, &c3] {
        take_turn(node, &folder3);
    }
    let mut d3 = Node::file_at(&unopened3, 4);
    d3.open();
    let from_d = only(write(&d3, &folder3));
    let new_keys = File::read(&folder3.file(&from_d)).replacements[0].clone();
    compare(&a3, &folder3);
    set_notes(&a3, &gun3, "relayed");
    write(&a3, &folder3);
    fs::remove_file(folder3.file(&from_d)).unwrap();
    compare(&c3, &folder3);
    let held_by_c = blob(
        c3.conn(),
        &format!("SELECT receive_public FROM link_copy WHERE copy_id = '{}'", d3.id()),
    );
    assert_eq!(held_by_c, new_keys.new_receive.to_vec(), "C did not take D's keys from A");

    // A move is asked about.
    b.close();
    let mut moved = Node::file_at(&b.path, 4);
    link::move_here(&moved.path, &support::passphrase(), &moved.machine).unwrap();
    moved.open();
    write(&moved, &folder);
    compare(&a, &folder);
    pending_notice(&a, NoticeKind::Moved, &moved.id());

    // A copy that left: another writes the supplement for its files.
    let (folder, a, b, c, gun) = linked_trio();
    let before = folder.bytes();
    let d = a.make_copy(&folder, 4, "Fourth");
    let aside = a.dir.path().join("aside");
    fs::create_dir(&aside).unwrap();
    let told: Vec<_> = folder.files().into_iter().filter(|n| !before.contains_key(n)).collect();
    for name in &told {
        fs::rename(folder.file(name), aside.join(name)).unwrap();
    }
    set_notes(&c, &gun, "C leaving");
    write(&c, &folder);
    link::unlink(c.conn(), folder.path()).unwrap();
    for name in &told {
        fs::rename(aside.join(name), folder.file(name)).unwrap();
    }
    settle(&[&a, &b, &d], &folder);
    assert_eq!(notes(&d, &gun).as_deref(), Some("C leaving"));
}

// 041 FR-039, FR-030: a second replacement of the same keys is tampering, and
// removing a maker removes the copies it made that were never opened.
#[test]
fn a_second_replacement_of_the_same_keys_is_tampering() {
    for answer in [Answer::Remove, Answer::RemoveWithMaker] {
        let (folder, a, b, c, gun) = linked_trio();
        let (_dir, unopened) = b.make_unopened(&folder, "Heron", "Target");
        take_turn(&b, &folder);
        take_turn(&a, &folder);
        take_turn(&c, &folder);

        let mut fake = Node::file_at(&unopened, 5);
        fake.open();
        let taken = fake.id();
        write(&fake, &folder);
        compare(&a, &folder);
        accept_all(&a, &folder);
        let fake_bytes = folder.bytes();
        compare(&a, &folder);
        assert!(
            compare(&a, &folder).problems.iter().all(|p| !matches!(p, Problem::Tampering { .. })),
            "the same replacement twice is not tampering"
        );
        assert_eq!(folder.bytes(), fake_bytes);

        let mut real = Node::file_at(&unopened, 4);
        real.open();
        set_notes(&real, &gun, "real");
        let from_real = only(write(&real, &folder));
        let found = compare(&a, &folder);
        assert!(
            found
                .problems
                .iter()
                .any(|p| matches!(p, Problem::Tampering { copy } if *copy == taken)),
            "{:?}",
            found.problems
        );
        assert!(
            found.refused.iter().any(|(name, _)| name == &from_real)
                || found.held.iter().any(|(name, _)| name == &from_real)
        );
        assert!(found.changes.iter().all(|c| c.from != taken));
        assert_eq!(
            link::write(a.conn(), folder.path()).unwrap_err().code,
            "LINK_NOTICE_UNANSWERED"
        );

        let out = compare(&real, &folder);
        assert!(out.problems.contains(&Problem::LeftOut), "{:?}", out.problems);

        link::answer(
            a.conn(),
            folder.path(),
            &pending_notice(&a, NoticeKind::Tampering, &taken),
            answer,
        )
        .unwrap();
        assert_eq!(state_of(&a, &taken), CopyState::Removed);
        assert_eq!(state_of(&a, &b.id()) == CopyState::Removed, answer == Answer::RemoveWithMaker);
        write(&a, &folder);
        compare(&c, &folder);
        assert!(
            compare(&c, &folder).problems.iter().any(|p| matches!(p, Problem::Tampering { .. }))
                || state_of(&c, &taken) == CopyState::Removed,
            "C was not told"
        );
    }

    // Removing a maker removes what it made and was never opened.
    let (folder, a, b, c, _) = linked_trio();
    let (_dir, unopened) = b.make_unopened(&folder, "Heron", "Never opened");
    take_turn(&b, &folder);
    compare(&c, &folder);
    accept_all(&c, &folder);
    let never = text(&support::peek(&unopened), "SELECT copy_id FROM link_self");
    link::remove_copy(c.conn(), folder.path(), &b.id()).unwrap();
    assert_eq!(state_of(&c, &never), CopyState::Removed);
    drop(a);
}

// --- File layout ------------------------------------------------------------------

/// Every byte of the signed part and the signature, and a spread of the
/// database, changed one at a time, plus cuts and additions: each must be
/// refused or held, listing and changing nothing.
fn every_damage_is_refused(reader: &Node, folder: &Folder, name: &str) {
    let whole = fs::read(folder.file(name)).unwrap();
    let file = File::read(&folder.file(name));
    let before = snapshot(reader.conn());
    let mut damaged: Vec<Vec<u8>> = (0..file.signed_len + 64)
        .chain((file.signed_len + 64..whole.len()).step_by(997))
        .map(|at| {
            let mut bytes = whole.clone();
            bytes[at] ^= 1;
            bytes
        })
        .collect();
    damaged.push(whole[..whole.len() - 1].to_vec());
    damaged.push(whole[..PREAMBLE - 1].to_vec());
    damaged.push([whole.as_slice(), b"x"].concat());
    let alone = Folder::new();
    for bytes in damaged {
        fs::write(alone.file(name), &bytes).unwrap();
        let view = link::compare(reader.conn(), alone.path()).expect("a damaged file is no error");
        assert!(view.changes.is_empty(), "a damaged file listed changes");
        assert!(!view.refused.is_empty() || !view.held.is_empty(), "a damaged file was taken");
    }
    assert_eq!(snapshot(reader.conn()), before);
}

// 041 FR-013: a file's bytes and database are as the layout says, in all four
// variants, and damage of any byte is refused.
#[test]
fn files_are_laid_out_as_specified() {
    let (folder, a, b, c, gun) = linked_trio();

    // A changes file.
    set_notes(&a, &gun, "layout");
    let name = only(write(&a, &folder));
    let file = File::read(&folder.file(&name));
    assert_eq!(
        (file.kind, hex(&file.writer), file.number, file.reissues),
        (0, a.id(), number_of(&name), 0)
    );
    assert_eq!(hex(&file.link), text(a.conn(), "SELECT link_id FROM link_self"));
    assert!(file.replacements.is_empty());
    assert_ne!(file.file_id, [0; 16]);
    let public = blob(
        a.conn(),
        "SELECT sign_public FROM link_copy WHERE copy_id = (SELECT copy_id FROM link_self)",
    );
    assert!(file.signature_verifies(&public));
    let recipients: BTreeSet<String> = file.locked.iter().map(|l| hex(&l.recipient)).collect();
    assert_eq!(recipients, BTreeSet::from([b.id(), c.id()]));
    for locked in &file.locked {
        let node = if hex(&locked.recipient) == b.id() { &b } else { &c };
        let held = blob(
            node.conn(),
            "SELECT receive_public FROM link_copy WHERE copy_id = (SELECT copy_id FROM link_self)",
        );
        assert_eq!(locked.recipient_key.to_vec(), held);
    }
    let payload = file.read_by(&b);
    assert_eq!(count(&payload.conn, "link_self"), 0, "private keys never leave");
    assert_eq!(count(&payload.conn, "link_file"), 0);
    assert_eq!(count(&payload.conn, "link_fingerprint"), 1);
    assert_eq!(count(&payload.conn, "link_copy"), 3);
    assert_eq!(count(&payload.conn, "link_change"), 1);
    assert_eq!(
        text(
            &payload.conn,
            "SELECT count(*) || '' FROM link_copy WHERE confirmed_number IS NOT NULL OR heard_at IS NOT NULL"
        ),
        "0"
    );
    assert_eq!(
        text(
            &payload.conn,
            "SELECT count(*) || '' FROM link_notice WHERE received_at IS NOT NULL OR answer IS NOT NULL"
        ),
        "0"
    );
    let secrets = all_bytes(&payload.conn);
    for node in [&a, &b, &c] {
        assert!(
            !contains(&secrets, &node.sign_secret()) && !contains(&secrets, &node.receive_secret())
        );
    }
    every_damage_is_refused(&b, &folder, &name);

    // Wrong counts, honestly signed.
    let whole = fs::read(folder.file(&name)).unwrap();
    // The database length follows the empty list of key replacements.
    let at = REPLACEMENTS_AT + 4;
    for length in [0u64, file.database.len() as u64 - 1, file.database.len() as u64 + 1, u64::MAX] {
        let mut wrong = whole.clone();
        wrong[at..at + 8].copy_from_slice(&length.to_be_bytes());
        resign(&mut wrong, &a.sign_secret());
        fs::write(folder.file(&name), &wrong).unwrap();
        assert_eq!(refused(&b, &folder, &name), Some(RefusalReason::Damaged), "{length}");
    }
    for count_value in [0u32, 1, u32::MAX] {
        let mut wrong = whole.clone();
        // The recipient count follows the database length and hash.
        let at = REPLACEMENTS_AT + 4 + 8 + 32;
        wrong[at..at + 4].copy_from_slice(&count_value.to_be_bytes());
        resign(&mut wrong, &a.sign_secret());
        fs::write(folder.file(&name), &wrong).unwrap();
        assert_eq!(refused(&b, &folder, &name), Some(RefusalReason::Damaged), "{count_value}");
    }
    fs::write(folder.file(&name), &whole).unwrap();

    // A re-issue.
    link::remove_copy(a.conn(), folder.path(), &c.id()).unwrap();
    let reissue = folder
        .files()
        .into_iter()
        .find(|n| File::read(&folder.file(n)).reissues == number_of(&name))
        .expect("a re-issue");
    every_damage_is_refused(&b, &folder, &reissue);
    accept_all(&b, &folder);
    take_turn(&b, &folder);
    settle(&[&a, &b], &folder);

    // A key supplement and a file handing over new keys.
    set_notes(&a, &gun, "for the new one");
    write(&a, &folder);
    let d = a.make_copy(&folder, 4, "Fourth");
    let handover = only(write(&d, &folder));
    assert_eq!(File::read(&folder.file(&handover)).replacements.len(), 1);
    every_damage_is_refused(&a, &folder, &handover);
    take_turn(&a, &folder);
    let supplement = folder
        .files()
        .into_iter()
        .find(|n| File::read(&folder.file(n)).kind == 1)
        .expect("a supplement");
    let parsed = File::read(&folder.file(&supplement));
    assert!(parsed.database.is_empty() && parsed.number == number_of(&supplement));
    assert!(parsed.locked.iter().all(|l| hex(&l.recipient) == d.id()));
    every_damage_is_refused(&d, &folder, &supplement);
}

// --- Deleted is gone ------------------------------------------------------------

// 041 FR-033: every file the core deletes is overwritten first.
#[test]
fn every_deleted_changes_file_is_overwritten() {
    let (folder, a, b, gun) = linked_pair();
    for round in ["one", "two"] {
        set_notes(&a, &gun, round);
        let name = only(write(&a, &folder));
        let witness = Witness::on(folder.file(&name));
        take_turn(&b, &folder);
        settle(&[&a, &b], &folder);
        set_notes(&b, &gun, &format!("{round} back"));
        settle(&[&a, &b], &folder);
        witness.assert_wiped();
    }
    let leftover = folder.file(&format!("{}-999.hoplodex-changes.tmp", a.id()));
    fs::write(&leftover, vec![0x5Au8; 1 << 20]).unwrap();
    let witness = Witness::on(leftover);
    set_notes(&a, &gun, "sweep");
    write(&a, &folder);
    witness.assert_wiped();
}

// 041 FR-032 to FR-034: a deleted record's text is gone from every copy and
// from the folder once all have confirmed.
#[test]
fn a_deleted_record_is_gone_from_every_copy_and_the_folder() {
    const MARKER: &str = "HOPLODEX-WIPE-ME-0123456789ABCDEF";
    let folder = Folder::new();
    let a = Node::new(1);
    let gun = add_firearm(a.conn(), "Colt", "A1");
    set_notes(&a, &gun, &MARKER.repeat(100));
    add_document(a.conn(), &gun, &MARKER.repeat(100));
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);
    set_notes(&a, &gun, &format!("{MARKER} edited"));
    write(&a, &folder);
    delete_firearm(&a, &gun);
    settle(&[&a, &b], &folder);
    assert!(!exists(&b, "firearms", &gun));
    for node in [&a, &b] {
        assert!(!contains(&all_bytes(node.conn()), MARKER.as_bytes()));
        let plain = node.dir.path().join("plain.db");
        // The app's connection doesn't create files.
        fs::File::create(&plain).unwrap();
        node.conn()
            .execute("ATTACH DATABASE ?1 AS plain KEY ''", [plain.to_str().unwrap()])
            .unwrap();
        node.conn().query_row("SELECT sqlcipher_export('plain')", [], |_| Ok(())).unwrap();
        node.run("DETACH DATABASE plain");
        assert!(!contains(&fs::read(&plain).unwrap(), MARKER.as_bytes()), "left in the file");
    }
    for name in folder.files() {
        let file = File::read(&folder.file(&name));
        if let Some(key) = file.key_for(&a).or_else(|| file.key_for(&b)) {
            assert!(!contains(&all_bytes(&file.database(&key).conn), MARKER.as_bytes()), "{name}");
        }
    }
}

// --- Budget -----------------------------------------------------------------------

const RECORDS: usize = 10_000;
const BUDGET: Duration = Duration::from_secs(1);

// Constitution IV: recording, writing, comparing, applying and fingerprinting
// each stay within an action's budget at 10,000 records.
#[test]
#[ignore = "release only: see docs/development/testing.md"]
fn exchanging_stays_within_the_budgets_at_10k_records() {
    let folder = Folder::new();
    let a = Node::new(1);
    a.run(&format!(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {RECORDS}) \
         INSERT INTO firearms (uid, make, model, serial_number, caliber, firearm_type_id, created_at, updated_at) \
         SELECT lower(printf('%08x-0000-4000-8000-%012x', i, i)), 'Glock', 'M' || i, 'P' || i, '9mm', 1, \
         datetime('now'), datetime('now') FROM n"
    ));
    let b = a.make_copy(&folder, 2, "Zebra laptop");
    settle(&[&a, &b], &folder);

    let timed = |what: &str, work: &mut dyn FnMut()| {
        support::assert_budget(what, BUDGET, || {
            let started = Instant::now();
            work();
            started.elapsed()
        });
    };
    // Half the collection: all of it takes about 1 s linked or not.
    let every: Vec<RecordRef> = a
        .conn()
        .prepare("SELECT id FROM firearms WHERE id <= 5000")
        .unwrap()
        .query_map([], |r| r.get(0).map(RecordRef::Firearm))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut round = 0;
    timed("a bulk edit while linked", &mut || {
        round += 1;
        let fields = vec![FieldChange::Finish(Some(format!("round {round}")))];
        bulk::apply_bulk_edit(a.conn(), &BulkEditInput { records: every.clone(), fields }).unwrap();
    });
    // Everything the bulk edit changed crosses over untimed: applying all
    // 10,000 at once is long-running work, not one action.
    settle(&[&a, &b], &folder);
    timed("writing", &mut || {
        round += 1;
        a.run(&format!("UPDATE firearms SET notes = 'round {round}' WHERE id <= 100"));
        write(&a, &folder);
    });
    timed("comparing", &mut || {
        compare(&b, &folder);
    });
    timed("applying", &mut || {
        link::trial(b.conn(), folder.path(), &BTreeMap::new()).unwrap();
    });
    // With nothing left to send, comparing includes checking the fingerprints.
    apply(&b, &folder, &BTreeMap::new());
    settle(&[&a, &b], &folder);
    timed("fingerprinting", &mut || {
        set_notes(&a, "00000001-0000-4000-8000-000000000001", "one");
        write(&a, &folder);
    });
}
