//! What applying another copy's changes does when something turns up while it
//! runs or some of it can't be saved (041 FR-018, FR-020, 042 FR-007,
//! FR-008). Real encrypted databases and a real exchange folder.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, c_int};
use std::rc::Rc;

use crate::import_db_sources_test::seed;
use crate::linked_copies_apply_lock_test::{on_statement, on_write};
use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::{Folder, Node, settle, snapshot, text, write as write_changes};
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
use hoplodex_lib::services::link::testing::{Step, run_at};
use hoplodex_lib::services::link::{self, Choice};
use rusqlite::{Connection, ffi};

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

// --- One pass, and a rehearsal only after a refusal (041 FR-020) -------------

/// How many rows of `table` this desk updates from now on.
fn updates(desk: &Desk, table: &'static str) -> Rc<Cell<usize>> {
    let seen = Rc::new(Cell::new(0));
    let counting = seen.clone();
    write(desk, |conn| {
        on_write(conn, move |op: c_int, written| {
            if op == ffi::SQLITE_UPDATE && written == table {
                counting.set(counting.get() + 1);
            }
        });
        Ok(())
    });
    seen
}

/// Ten records both hold, by serial number, with B's notes on each still to
/// reach A.
fn ten_edited_on_b(a: &Desk, b: &Desk, before: impl FnOnce()) {
    for n in 0..10 {
        b.add("Anvil", &format!("E-{n}"));
    }
    converge(&[a, b]);
    before();
    for n in 0..10 {
        b.set_notes(b.id_of(&format!("E-{n}")), "from B");
    }
    b.exchange(Why::Now);
}

/// The applied positions, and the marks another copy's changes left.
fn taken_in(desk: &Desk) -> String {
    write(desk, |conn| {
        Ok(text(
            conn,
            "SELECT (SELECT coalesce(group_concat(number), '') FROM link_applied) || ' ' ||
                 (SELECT count(*) FROM link_change
                  WHERE copy_id <> (SELECT copy_id FROM link_self))",
        ))
    })
}

#[test]
fn a_cycle_nothing_refuses_saves_each_record_once() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    ten_edited_on_b(&a, &b, || ());
    let saves = updates(&a, "firearms");

    assert_eq!(a.exchange(Why::Now), Cycle::Applied);

    assert_eq!(saves.get(), 10);
    assert_eq!(number(&a, "SELECT count(*) FROM firearms WHERE notes = 'from B'"), 10);
}

#[test]
fn settling_nothing_refuses_saves_each_record_once() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    ten_edited_on_b(&a, &b, || a.set_notes(a.id_of("E-0"), "from A"));
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();
    let saves = updates(&a, "firearms");

    let choices = BTreeMap::from([(key, Choice::Theirs)]);
    let outcome = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(outcome.result, Cycle::Applied);
    assert_eq!(saves.get(), 10);
    assert_eq!(number(&a, "SELECT count(*) FROM firearms WHERE notes = 'from B'"), 10);
}

#[test]
fn a_refused_apply_saves_nothing_and_lists_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Twin", "DUP-1");
    b.add("Twin", "DUP-2");
    b.add("Anvil", "CLEAN-1");
    b.exchange(Why::Now);
    a.add("Twin", "DUP-1");
    a.add("Twin", "DUP-2");
    a.add("Anvil", "OWN-1");
    let before = taken_in(&a);
    let files = folder.files();

    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);

    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(rows.len(), 2, "one for each independent refusal: {rows:?}");
    assert!(rows.iter().all(|r| r.refusal.is_some()), "{rows:?}");
    assert!(!a.has_serial("CLEAN-1"), "a change was saved");
    assert_eq!(taken_in(&a), before, "something was marked applied");
    assert_eq!(number(&a, "SELECT count(*) FROM link_change WHERE number IS NULL"), 0);
    assert!(!folder.files().is_subset(&files), "this copy's own changes weren't written");
}

#[test]
fn a_refused_settle_saves_nothing_and_lists_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = add_location(&a, "Safe");
    converge(&[&a, &b]);
    write(&a, |conn| locations::delete_storage_location(conn, shared, None));
    a.add("Twin", "DUP-1");
    a.exchange(Why::Now);
    let mut policy = support::policy("Home", "2026-01-01", "2027-01-01", Some(10_000));
    policy.covers_every_storage_location = Some(false);
    policy.storage_location_ids =
        vec![number(&b, "SELECT id FROM storage_locations WHERE name = 'Safe'")];
    write(&b, |conn| insurance::create_policy(conn, &policy));
    b.add("Twin", "DUP-1");

    assert_eq!(b.exchange(Why::Now), Cycle::Conflicts);
    let delete = linked::list_conflicts(&b.session, b.id()).unwrap()[0].key.clone();
    // Keeping the location lists the twin the rules refuse.
    let keep = BTreeMap::from([(delete.clone(), Choice::Mine)]);
    let outcome = linked::settle_conflicts(&b.session, &b.machine, b.id(), keep).unwrap();
    assert_eq!(outcome.result, Cycle::Conflicts);
    let rows = linked::list_conflicts(&b.session, b.id()).unwrap();
    let twin = rows.iter().find(|r| r.refusal.is_some()).expect("the twin").key.clone();
    let before = taken_in(&b);

    // Deleting it is refused for something else.
    let choices = BTreeMap::from([(delete, Choice::Theirs), (twin.clone(), Choice::Mine)]);
    let outcome = linked::settle_conflicts(&b.session, &b.machine, b.id(), choices).unwrap();

    assert_eq!(outcome.result, Cycle::Conflicts);
    let rows = linked::list_conflicts(&b.session, b.id()).unwrap();
    assert_eq!(rows.len(), 2, "both refusals: {rows:?}");
    assert!(rows.iter().all(|r| r.refusal.is_some()), "{rows:?}");
    assert!(rows.iter().any(|r| r.key == twin), "the listed row was dropped: {rows:?}");
    assert_eq!(taken_in(&b), before, "something was marked applied");
    assert_eq!(number(&b, "SELECT count(*) FROM storage_locations WHERE name = 'Safe'"), 1);
}

#[test]
fn settling_lists_every_new_refusal() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Anvil", "ST-1");
    converge(&[&a, &b]);
    a.set_notes(a.id_of("ST-1"), "from A");
    b.set_notes(shared, "from B");
    b.add("Twin", "DUP-1");
    b.add("Twin", "DUP-2");
    b.exchange(Why::Now);
    a.add("Twin", "DUP-1");
    a.add("Twin", "DUP-2");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(rows.len(), 1, "only the conflict is listed yet: {rows:?}");
    let choices = BTreeMap::from([(rows[0].key.clone(), Choice::Theirs)]);

    let outcome = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(outcome.result, Cycle::Conflicts);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(rows.iter().filter(|r| r.refusal.is_some()).count(), 2, "{rows:?}");
}

#[test]
fn a_failure_that_is_no_refusal_runs_one_pass() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    ten_edited_on_b(&a, &b, || ());
    write(&a, |conn| {
        conn.execute_batch(
            "CREATE TEMP TRIGGER fails BEFORE UPDATE ON firearms WHEN OLD.serial_number = 'E-3'
             BEGIN SELECT RAISE(ABORT, 'test'); END",
        )
        .unwrap();
        Ok(())
    });
    let saves = updates(&a, "firearms");

    let err = linked::exchange(&a.session, &a.machine, Why::Now).unwrap_err();

    assert_eq!(err.code, "INTERNAL_ERROR");
    assert_eq!(saves.get(), 9, "each other record is saved once");
    assert_eq!(number(&a, "SELECT count(*) FROM firearms WHERE notes = 'from B'"), 0);
}

#[test]
fn a_settle_failure_that_is_no_refusal_runs_one_pass() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    ten_edited_on_b(&a, &b, || a.set_notes(a.id_of("E-0"), "from A"));
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();
    write(&a, |conn| {
        conn.execute_batch(
            "CREATE TEMP TRIGGER fails BEFORE UPDATE ON firearms WHEN OLD.serial_number = 'E-3'
             BEGIN SELECT RAISE(ABORT, 'test'); END",
        )
        .unwrap();
        Ok(())
    });
    let saves = updates(&a, "firearms");
    let choices = BTreeMap::from([(key, Choice::Theirs)]);

    let err = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap_err();

    assert_eq!(err.code, "INTERNAL_ERROR");
    assert_eq!(saves.get(), 9, "each other record is saved once");
}

#[test]
fn a_rehearsal_that_finds_nothing_returns_the_applys_error() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Twin", "DUP-1");
    b.exchange(Why::Now);
    a.add("Twin", "DUP-1");
    let before = taken_in(&a);
    let away = tempfile::TempDir::new().unwrap();
    let (from, to) = (folder.path().to_owned(), away.path().to_owned());
    let moved = Rc::new(Cell::new(false));
    let done = moved.clone();
    write(&a, |conn| {
        let mut saving = false;
        on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
            saving |= sql.starts_with("SAVEPOINT hd_mount_save");
            if saving && !done.get() && sql.starts_with("ROLLBACK TO hd_link") {
                done.set(true);
                for entry in std::fs::read_dir(&from).unwrap() {
                    let entry = entry.unwrap();
                    std::fs::rename(entry.path(), to.join(entry.file_name())).unwrap();
                }
            }
        });
        Ok(())
    });

    let outcome = linked::exchange(&a.session, &a.machine, Why::Now);

    assert!(moved.get(), "no pass was rolled back");
    let err = outcome.expect_err("the refused apply's own error");
    assert!(err.details.is_some_and(|d| d.get("keys").is_some()), "{}", err.code);
    assert_eq!(a.conflict_count(), 0);
    assert_eq!(taken_in(&a), before);
}

// --- The same outcome, and nothing kept --------------------------------------

/// What the search index finds for `word`, by identifier.
fn hits(desk: &Desk, word: &str) -> String {
    write(desk, |conn| {
        Ok(text(
            conn,
            &format!(
                "SELECT coalesce(group_concat(uid), '') FROM (
                     SELECT uid FROM firearms WHERE id IN
                         (SELECT rowid FROM firearms_fts WHERE firearms_fts MATCH '{word}')
                     UNION ALL SELECT uid FROM accessories WHERE id IN
                         (SELECT rowid FROM accessories_fts WHERE accessories_fts MATCH '{word}')
                     ORDER BY 1)"
            ),
        ))
    })
}

/// Edits, adds, deletes, mounts and photos in one apply.
#[test]
fn a_mixed_apply_ends_as_the_sender_does() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let edited = b.add("Edited", "MX-1");
    let deleted = b.add("Deleted", "MX-2");
    let host = b.add("Host", "MX-3");
    let pictured = b.add("Pictured", "MX-4");
    let optic = write(&b, |conn| Ok(seed::accessory(conn, "Marigold", "Optic")));
    converge(&[&a, &b]);
    b.set_notes(edited, "bluebell");
    write(&b, |conn| {
        firearms::delete_firearm(conn, deleted, true)?;
        seed::mount(conn, RecordRef::Accessory(optic), RecordRef::Firearm(host));
        seed::photo(conn, RecordRef::Firearm(pictured), "front.png");
        Ok(())
    });
    let added = b.add("Added", "MX-5");
    write(&b, |conn| {
        seed::photo(conn, RecordRef::Firearm(added), "side.png");
        Ok(())
    });
    b.exchange(Why::Now);

    assert_eq!(a.exchange(Why::Now), Cycle::Applied);

    let held = |desk: &Desk| write(desk, |conn| Ok(snapshot(conn)));
    assert_eq!(held(&a), held(&b));
    for word in ["bluebell", "Added", "Deleted", "Optic"] {
        assert_eq!(hits(&a, word), hits(&b, word), "search for {word}");
    }
    assert!(!hits(&a, "bluebell").is_empty() && hits(&a, "Deleted").is_empty());
    for table in ["firearms_fts", "accessories_fts", "document_names_fts"] {
        write(&a, |conn| {
            let check = format!("INSERT INTO {table} ({table}) VALUES ('integrity-check')");
            conn.execute_batch(&check).unwrap();
            Ok(())
        });
    }
    let marks = write(&a, |conn| {
        Ok(text(
            conn,
            "SELECT group_concat(line, '; ') FROM (
                 SELECT c.kind || ' ' || coalesce(f.model, x.model, '?') || ' ' || c.field_group
                     || ' ' || coalesce(c.number, '-')
                     || iif(c.copy_id = (SELECT copy_id FROM link_self), ' own', ' B') AS line
                 FROM link_change c
                 LEFT JOIN firearms f ON f.uid = c.uid
                 LEFT JOIN accessories x ON x.uid = c.uid
                 ORDER BY 1)",
        ))
    });
    assert_eq!(
        marks,
        "accessory Optic mount 4 B; firearm ? deleted 4 B; firearm Added added 4 B; \
         firearm Added mainPhoto 4 B; firearm Edited notes 4 B; firearm Pictured mainPhoto 4 B; \
         photo ? added 4 B; photo ? added 4 B"
    );
    let applied = write(&a, |conn| {
        Ok(text(conn, "SELECT group_concat(number ORDER BY number) FROM link_applied"))
    });
    assert_eq!(applied, "4");
}

/// The SQL of each statement still prepared on one of the app's tables. The
/// search index keeps its own.
fn left_prepared(conn: &Connection) -> Vec<String> {
    let tables: BTreeSet<String> = conn
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table'
                 AND name NOT LIKE '%fts%' AND name NOT LIKE 'sqlite%'",
        )
        .and_then(|mut stmt| stmt.query_map([], |r| r.get(0))?.collect())
        .unwrap();
    let mut found = Vec::new();
    let mut stmt = std::ptr::null_mut();
    loop {
        stmt = unsafe { ffi::sqlite3_next_stmt(conn.handle(), stmt) };
        if stmt.is_null() {
            return found;
        }
        let sql = unsafe { CStr::from_ptr(ffi::sqlite3_sql(stmt)) }.to_string_lossy().into_owned();
        let mut words = sql.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        if words.any(|w| tables.contains(w)) {
            found.push(sql);
        }
    }
}

#[test]
fn no_statement_of_an_apply_outlives_it() {
    // The two the app calls: an exchange and Settle apply, a rehearsal tries.
    for (entry, case) in ["apply", "trial"]
        .into_iter()
        .flat_map(|e| ["saved", "refused", "interrupted"].map(|c| (e, c)))
    {
        let folder = Folder::new();
        let a = Node::new(1);
        for serial in ["N-1", "N-2", "N-3"] {
            let input = support::firearm("Marigold", "Anvil", serial);
            firearms::create_firearm(a.conn(), &input, false, None).unwrap();
        }
        let b = a.make_copy(&folder, 2, "Desk B");
        settle(&[&a, &b], &folder);
        a.run("UPDATE firearms SET notes = 'new'");
        if case == "refused" {
            for node in [&a, &b] {
                let input = support::firearm("Marigold", "Twin", "DUP");
                firearms::create_firearm(node.conn(), &input, false, None).unwrap();
            }
        }
        write_changes(&a, &folder);
        if case == "interrupted" {
            let interrupt = b.conn().get_interrupt_handle();
            on_statement(b.conn(), ffi::SQLITE_TRACE_STMT, move |sql| {
                if sql.trim_start().starts_with("UPDATE firearms") {
                    interrupt.interrupt();
                }
            });
        }
        // The setup's own are not the apply's.
        b.conn().flush_prepared_statement_cache();

        let chosen = BTreeMap::new();
        let ran = if entry == "trial" {
            link::trial(b.conn(), folder.path(), &chosen)
        } else {
            link::apply_unless(b.conn(), folder.path(), &chosen, &|| false).map(drop)
        };

        assert_eq!(ran.is_ok(), case == "saved", "{entry}, {case}");
        assert_eq!(left_prepared(b.conn()), Vec::<String>::new(), "{entry}, {case}");
    }
}
