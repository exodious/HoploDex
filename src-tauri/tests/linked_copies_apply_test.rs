//! What applying another copy's changes does when something turns up while it
//! runs or some of it can't be saved (041 FR-018, FR-020, 042 FR-007,
//! FR-008). Real encrypted databases and a real exchange folder.

use std::collections::BTreeMap;

use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::Folder;
use crate::support::{self, TEST_PASSPHRASE};

use hoplodex_lib::commands::accessories::ops as accessories;
use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::DisposeInput;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Conflict, Cycle, Why};
use hoplodex_lib::commands::mounts::MountRecordInput;
use hoplodex_lib::commands::mounts::ops as mounts;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::models::firearm::DispositionType;
use hoplodex_lib::models::record::{DocumentOwner, RecordRef};
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link::Choice;
use hoplodex_lib::services::link::testing::{Step, run_at};
use rusqlite::Connection;

fn write<T>(
    desk: &Desk,
    work: impl FnOnce(&Connection) -> Result<T, hoplodex_lib::commands::CommandError>,
) -> T {
    desk.session.write(desk.id(), work).unwrap()
}

fn number(desk: &Desk, sql: &str) -> i64 {
    write(desk, |conn| Ok(conn.query_row(sql, [], |r| r.get(0)).unwrap()))
}

fn add_location(desk: &Desk, name: &str) -> i64 {
    let input = StorageLocationInput { name: name.into(), notes: None };
    write(desk, |conn| locations::create_storage_location(conn, &input)).id
}

fn open_form_during_apply(desk: &Desk) -> impl Drop + use<> {
    let (session, machine, id) = (desk.session.clone(), desk.machine.clone(), desk.id());
    run_at(Step::BeforeApplyCommit, move || {
        linked::set_record_form_open(&session, &machine, id, true).unwrap();
    })
}

/// The rows B is asked about, after A's change reaches it.
fn asked(a: &Desk, b: &Desk) -> Vec<Conflict> {
    a.exchange(Why::Now);
    assert_eq!(b.exchange(Why::Now), Cycle::Conflicts, "asked, not stalled");
    linked::list_conflicts(&b.session, b.id()).unwrap()
}

/// Keeps what B has for every row, and checks that nothing is left to ask.
fn keep_mine(b: &Desk, rows: &[Conflict]) {
    assert!(!rows.is_empty() && rows.iter().all(|r| r.refusal.is_some()), "{rows:?}");
    let choices = rows.iter().map(|r| (r.key.clone(), Choice::Mine)).collect();
    let outcome = linked::settle_conflicts(&b.session, &b.machine, b.id(), choices).unwrap();
    assert_eq!(outcome.result, Cycle::Applied);
    assert_eq!(b.conflict_count(), 0);
}

#[test]
fn a_form_opened_while_a_cycle_applies_leaves_the_changes_waiting() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "AP-1");
    b.exchange(Why::Now);

    let opened = open_form_during_apply(&a);
    assert_eq!(a.exchange(Why::Now), Cycle::Deferred);
    drop(opened);
    assert!(!a.has_serial("AP-1"), "nothing applied");

    linked::set_record_form_open(&a.session, &a.machine, a.id(), false).unwrap();
    assert!(a.has_serial("AP-1"), "the changes were still waiting");
}

#[test]
fn a_form_opened_while_settling_leaves_everything_to_settle() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Anvil", "AP-2");
    converge(&[&a, &b]);
    let mine = a.id_of("AP-2");
    a.set_notes(mine, "from A");
    b.set_notes(shared, "from B");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();

    let _opened = open_form_during_apply(&a);
    let choices = BTreeMap::from([(key, Choice::Theirs)]);
    let err = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap_err();

    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "nothing applied");
    assert_eq!(a.conflict_count(), 1);
}

#[test]
fn a_document_over_the_limit_is_asked_about() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = a.add("Anvil", "LM-1");
    converge(&[&a, &b]);
    let theirs = b.id_of("LM-1");
    for (desk, firearm) in [(&a, shared), (&b, theirs)] {
        for n in 0..26 {
            let words = format!("receipt {TEST_PASSPHRASE} {n}");
            write(desk, |conn| {
                let owner = DocumentOwner::Firearm(firearm);
                documents::add_document(conn, owner, words.as_bytes(), "receipt.txt")
            });
        }
    }

    let rows = asked(&a, &b);

    keep_mine(&b, &rows);
    assert_eq!(number(&b, "SELECT count(*) FROM document_attachments"), 50);
}

#[test]
fn a_mount_on_a_disposed_host_is_asked_about() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let host = a.add("Anvil", "MT-1");
    let optic = write(&a, |conn| {
        accessories::create_accessory(conn, &support::accessory("Marigold", "Optic"), None)
    })
    .id;
    converge(&[&a, &b]);
    let theirs = b.id_of("MT-1");
    write(&b, |conn| {
        let input = DisposeInput {
            disposition_type: DispositionType::Sold,
            recipient: "Jane".into(),
            date: "2026-12-01".into(),
            price: 100,
            with_mounted: Vec::new(),
        };
        firearms::dispose_firearm(conn, theirs, &input)
    });
    write(&a, |conn| {
        let input = MountRecordInput {
            item: RecordRef::Accessory(optic),
            host: Some(RecordRef::Firearm(host)),
        };
        mounts::mount_record(conn, &input)
    });

    let rows = asked(&a, &b);

    keep_mine(&b, &rows);
    assert_eq!(number(&b, "SELECT count(*) FROM mounts"), 0);
}

#[test]
fn a_location_a_policy_only_covers_here_is_asked_about() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = add_location(&a, "Safe");
    converge(&[&a, &b]);
    let mut policy = support::policy("Home", "2026-01-01", "2027-01-01", Some(10_000));
    policy.covers_every_storage_location = Some(false);
    policy.storage_location_ids =
        vec![number(&b, "SELECT id FROM storage_locations WHERE name = 'Safe'")];
    write(&b, |conn| insurance::create_policy(conn, &policy));
    write(&a, |conn| locations::delete_storage_location(conn, shared, None));

    // B's policy makes it a conflict; choosing the deletion is what the save
    // rules refuse.
    let rows = asked(&a, &b);
    let delete = rows.iter().map(|r| (r.key.clone(), Choice::Theirs)).collect();
    let outcome = linked::settle_conflicts(&b.session, &b.machine, b.id(), delete).unwrap();
    assert_eq!(outcome.result, Cycle::Conflicts, "asked again, not an error");

    keep_mine(&b, &linked::list_conflicts(&b.session, b.id()).unwrap());
    assert_eq!(number(&b, "SELECT count(*) FROM storage_locations WHERE name = 'Safe'"), 1);
}

#[test]
fn a_change_held_back_by_a_refused_add_is_not_said_to_have_applied() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Anvil", "HB-1");
    converge(&[&a, &b]);
    for desk in [&a, &b] {
        linked::dismiss_changes_summary(&desk.session, desk.id()).unwrap();
    }
    add_location(&a, "Vault");
    let vault = add_location(&b, "Vault");
    write(&b, |conn| {
        locations::move_to_storage_location(conn, &[RecordRef::Firearm(shared)], Some(vault))
    });

    let rows = asked(&b, &a);

    keep_mine(&a, &rows);
    assert_eq!(
        number(&a, "SELECT count(*) FROM firearms WHERE storage_location_id IS NOT NULL"),
        0,
        "the move waits with the location it points at"
    );
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap();
    assert!(summary.is_none(), "nothing was taken: {summary:?}");
}

// What fails whatever is chosen is an error, not a question with no answer.
#[test]
fn a_new_record_with_more_documents_than_fit_is_an_error_not_a_question() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let new = a.add("Anvil", "NP-1");
    write(&a, |conn| {
        documents::add_document(conn, DocumentOwner::Firearm(new), b"receipt", "receipt.txt")
    });
    // More than the app lets a record have, as a copy that holds them would
    // send them.
    write(&a, |conn| {
        conn.execute_batch("CREATE TEMP TABLE one AS SELECT * FROM document_attachments").unwrap();
        for n in 0..50 {
            conn.execute_batch(&format!(
                "UPDATE one SET id = NULL, uid = '00000000-0000-4000-8000-{n:012}';
                 INSERT INTO document_attachments SELECT * FROM one"
            ))
            .unwrap();
        }
        Ok(())
    });
    a.exchange(Why::Now);

    let err = linked::exchange(&b.session, &b.machine, Why::Now).unwrap_err();

    assert_eq!(err.code, "ATTACHMENT_LIMIT_REACHED");
    assert_eq!(b.conflict_count(), 0);
}

#[test]
fn a_database_failure_while_applying_is_an_error_not_a_question() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = a.add("Anvil", "DB-1");
    converge(&[&a, &b]);
    write(&b, |conn| {
        conn.execute_batch(
            "CREATE TRIGGER fails BEFORE INSERT ON document_attachments
             BEGIN SELECT RAISE(ABORT, 'test'); END",
        )
        .unwrap();
        Ok(())
    });
    write(&a, |conn| {
        documents::add_document(conn, DocumentOwner::Firearm(shared), b"receipt", "receipt.txt")
    });
    a.exchange(Why::Now);

    let err = linked::exchange(&b.session, &b.machine, Why::Now).unwrap_err();

    assert_eq!(err.code, "INTERNAL_ERROR");
    assert_eq!(b.conflict_count(), 0);
}
