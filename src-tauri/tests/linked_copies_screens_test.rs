//! What the finished linked-copies screens need from the backend (042 FR-001,
//! FR-019, FR-022, FR-026; issues #450, #452, #454): the file check before
//! *Compare* asks for a passphrase, the applied counts, the other changes beside
//! the conflicts, and the notices that are only read. Real encrypted databases
//! and a real exchange folder. What the state newly carries is read as the JSON
//! the page gets.

use crate::linked_copies_deferred_test::{Desk, converge, pair};
use crate::linked_copies_support::Folder;
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::support::passphrase;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MakeLinkedCopy, Summary, Why};
use hoplodex_lib::services::chooser::{Chooser, Pick, choose};
use hoplodex_lib::services::link::Choice;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::lifecycle;
use serde_json::{Value, json};
use tempfile::TempDir;

const OWN: &str = "That is this collection's own file.";
const UNREADABLE: &str = "That file can't be read.";
const INCOMPLETE: &str =
    "That file isn't a complete HoploDex collection. Check that the copy finished.";
const NOT_A_COLLECTION: &str = "That file isn't a HoploDex collection.";

// -- 042 FR-022: a wrong file is refused before the passphrase is asked ----------

/// Every file that cannot be a collection, with what is said about it.
fn wrong_files(dir: &Path) -> Vec<(&'static str, PathBuf, &'static str)> {
    let file = |name: &str, bytes: Vec<u8>| {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    let folder = dir.join("a folder.hoplodex");
    std::fs::create_dir(&folder).unwrap();
    let plain = dir.join("plain.hoplodex");
    rusqlite::Connection::open(&plain).unwrap().execute_batch("CREATE TABLE t (x)").unwrap();
    let bytes = std::fs::read(&plain).unwrap();
    assert!(bytes.starts_with(b"SQLite format 3\0"), "the sample is an unencrypted database");
    assert_eq!(bytes.len() % 4096, 0, "and only its header can tell it apart");
    vec![
        ("missing", dir.join("gone.hoplodex"), UNREADABLE),
        ("a folder", folder, UNREADABLE),
        ("empty", file("empty.hoplodex", Vec::new()), INCOMPLETE),
        ("short", file("short.hoplodex", vec![7; 4095]), INCOMPLETE),
        ("a document", file("document.pdf", vec![b'%'; 5000]), INCOMPLETE),
        ("unencrypted", plain, NOT_A_COLLECTION),
    ]
}

/// *Next* on step 2: the file is held, as after choosing, and compared. The
/// dialog is cancelled as soon as it is shown; returns the refusal and how often
/// the passphrase window was asked for.
fn next(a: &Desk, file: &Path) -> (CommandError, usize) {
    let token = a.session.hold_pick(a.id(), PickKind::OtherCopy, file.to_owned()).unwrap();
    let script = Scripted::answering([None]);
    let err = linked::compare_other_copy_asked(
        &a.session,
        &ScriptedDialog(Arc::clone(&script)),
        &Reach::Unconfined,
        a.id(),
        &token,
    )
    .expect_err("nothing is compared");
    (err, script.asked().len())
}

#[test]
fn the_own_file_is_refused_without_asking() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);

    let (err, asked) = next(&a, &a.path);

    assert_eq!(asked, 0, "the passphrase window was asked for");
    assert_eq!(err.message, OWN);
}

#[test]
fn files_that_cannot_be_collections_are_refused_without_asking() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let dir = TempDir::new().unwrap();

    for (what, path, message) in wrong_files(dir.path()) {
        let (err, asked) = next(&a, &path);
        assert_eq!(asked, 0, "{what}: the passphrase window was asked for");
        assert_eq!(err.message, message, "{what}");
    }

    let (err, asked) = next(&a, &b.path);
    assert_eq!(asked, 1, "a real copy is asked about once");
    assert_eq!(err.code, "PASSPHRASE_CANCELED");
}

/// A chooser in which the person picks one file.
struct Picks(PathBuf);

impl Chooser for Picks {
    fn pick(&self, _pick: Pick) -> Vec<PathBuf> {
        vec![self.0.clone()]
    }
}

#[test]
fn a_bad_file_is_refused_when_chosen_and_not_held() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let dir = TempDir::new().unwrap();
    let chosen = |path: &Path| {
        tauri::async_runtime::block_on(choose(
            &a.session,
            a.id(),
            || true,
            Arc::new(Picks(path.to_owned())),
            Pick::OtherCopyFile,
            PickKind::OtherCopy,
        ))
    };
    let held = |path: &Path| a.session.take_pick_at(a.id(), PickKind::OtherCopy, path).is_ok();

    let mut wrong = wrong_files(dir.path());
    wrong.push(("the own file", a.path.clone(), OWN));
    for (what, path, message) in wrong {
        let err = chosen(&path).expect_err(what);
        assert_eq!(err.message, message, "{what}");
        assert!(!held(&path), "{what} was held");
    }

    chosen(&b.path).expect("a real copy is accepted");
    assert!(held(&b.path));
}

// -- 042 FR-019: what the strip counts --------------------------------------------

fn state(desk: &Desk) -> Value {
    serde_json::to_value(linked::get_link_state(&desk.session, desk.id()).unwrap()).unwrap()
}

fn summary(desk: &Desk) -> Summary {
    linked::take_changes_summary(&desk.session, desk.id()).unwrap().expect("a summary")
}

/// `from`'s changes reach `to` and apply.
fn send(from: &Desk, to: &Desk) {
    from.exchange(Why::Now);
    assert_eq!(to.exchange(Why::Now), Cycle::Applied);
}

fn delete(desk: &Desk, serial: &str) {
    let id = desk.id_of(serial);
    desk.session
        .write(desk.id(), |conn| firearms::delete_firearm(conn, id, true).map(|_| ()))
        .unwrap();
}

/// A third linked copy, made from `a`.
fn third(folder: &Folder, a: &Desk, b: &Desk) -> Desk {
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
    converge(&[a, b, &c]);
    c
}

#[test]
fn applied_records_are_counted_once_across_applies() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let c = third(&folder, &a, &b);
    b.add("Anvil", "SH-1");
    converge(&[&a, &b, &c]);
    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();

    // Added, then changed twice, before anything is dismissed.
    b.add("Anvil", "CN-1");
    send(&b, &a);
    for notes in ["once", "twice"] {
        b.set_notes(b.id_of("CN-1"), notes);
        send(&b, &a);
    }
    let listed = summary(&a);
    assert_eq!((listed.new.len(), listed.changed.len(), listed.deleted.len()), (1, 0, 0));
    assert_eq!(
        state(&a)["applied"],
        json!({ "from": "Desk B", "new": 1, "changed": 0, "deleted": 0 })
    );

    // One record changed by two copies is one record, and no one sender.
    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();
    b.set_notes(b.id_of("SH-1"), "from B");
    send(&b, &a);
    c.exchange(Why::Now);
    c.set_notes(c.id_of("SH-1"), "from C");
    send(&c, &a);
    let listed = serde_json::to_value(summary(&a)).unwrap();
    let changed = listed["changed"].as_array().unwrap();
    assert_eq!(changed.len(), 1, "one line per record: {changed:?}");
    let mut senders = vec![changed[0]["from"].clone()];
    senders.extend(changed[0]["alsoFrom"].as_array().into_iter().flatten().cloned());
    senders.sort_by_key(Value::to_string);
    assert_eq!(senders, [json!("Desk B"), json!("Desk C")], "both senders are named");
    assert_eq!(state(&a)["applied"], json!({ "new": 0, "changed": 1, "deleted": 0 }));
}

#[test]
fn a_record_added_then_deleted_counts_as_deleted_only() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "AD-1");
    send(&b, &a);
    delete(&b, "AD-1");
    send(&b, &a);

    let listed = summary(&a);

    assert_eq!((listed.new.len(), listed.changed.len(), listed.deleted.len()), (0, 0, 1));
}

// -- 042 FR-005, FR-009: what applies along with the conflicts --------------------

/// The serial numbers of `names` that each group of the other changes names,
/// each line from Desk B.
fn others(desk: &Desk, names: &[&str]) -> [Vec<String>; 3] {
    let state = state(desk);
    ["new", "changed", "deleted"].map(|group| {
        state["otherChanges"][group]
            .as_array()
            .unwrap_or_else(|| panic!("no {group} list in {}", state["otherChanges"]))
            .iter()
            .map(|line| {
                assert_eq!(line["from"], "Desk B");
                let label = line["label"].as_str().unwrap();
                names
                    .iter()
                    .find(|name| label.contains(**name))
                    .map_or_else(|| label.to_owned(), |name| (*name).to_owned())
            })
            .collect()
    })
}

/// Both hold `serials`; then both change the notes of the first: a conflict.
/// `then` is what else the other copy does before this copy hears of it.
fn conflicted(a: &Desk, b: &Desk, serials: &[&str], then: impl FnOnce()) {
    for serial in serials {
        b.add("Anvil", serial);
    }
    converge(&[a, b]);
    a.set_notes(a.id_of(serials[0]), "from A");
    b.set_notes(b.id_of(serials[0]), "from B");
    then();
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
}

/// What the page does on *Settle…*: reads the state, then the rows. Returns the
/// choice that takes the other copy's side of each.
fn shown(desk: &Desk) -> BTreeMap<String, Choice> {
    state(desk);
    linked::list_conflicts(&desk.session, desk.id())
        .unwrap()
        .into_iter()
        .map(|row| (row.key, Choice::Theirs))
        .collect()
}

fn settle(desk: &Desk, choices: BTreeMap<String, Choice>) -> Cycle {
    linked::settle_conflicts(&desk.session, &desk.machine, desk.id(), choices).unwrap().result
}

#[test]
fn other_changes_are_listed_with_their_deletes() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let names = ["CF-1", "CH-1", "DL-1", "NW-1"];
    conflicted(&a, &b, &names[..3], || {
        b.add("Anvil", "NW-1");
        b.set_notes(b.id_of("CH-1"), "changed there");
        delete(&b, "DL-1");
    });

    let [new, changed, deleted] = others(&a, &names);

    assert_eq!(new, ["NW-1"]);
    assert_eq!(changed, ["CH-1"], "the conflicting record isn't one of the others");
    assert_eq!(deleted, ["DL-1"]);

    // A save the rules refuse is asked about, so it isn't listed here either.
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "DL-2");
    converge(&[&a, &b]);
    a.add("Twin", "DUP-1");
    b.add("Twin", "DUP-1");
    delete(&b, "DL-2");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);

    let [new, changed, deleted] = others(&a, &["DUP-1", "DL-2"]);

    assert_eq!((new, changed), (vec![], vec![]));
    assert_eq!(deleted, ["DL-2"]);
}

#[test]
fn settle_refuses_when_more_changes_arrived() {
    // A new record.
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, &["CF-1"], || {});
    let choices = shown(&a);
    b.add("Anvil", "LATE-1");
    b.exchange(Why::Now);

    assert_eq!(settle(&a, choices), Cycle::Conflicts);
    assert!(!a.has_serial("LATE-1"), "a change nobody was shown was applied");
    assert_eq!(a.notes(a.id_of("CF-1")).as_deref(), Some("from A"), "nothing is applied");
    assert_eq!(others(&a, &["LATE-1"])[0], ["LATE-1"], "the new list is there to read");

    // A newer value of a field that was listed.
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, &["CF-1", "CH-1"], || b.set_notes(b.id_of("CH-1"), "first"));
    let choices = shown(&a);
    b.set_notes(b.id_of("CH-1"), "second");
    b.exchange(Why::Now);

    assert_eq!(settle(&a, choices), Cycle::Conflicts);
    assert_eq!(a.notes(a.id_of("CH-1")), None, "a value nobody was shown was applied");
}

#[test]
fn settle_applies_when_nothing_changed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, &["CF-1"], || {
        b.add("Anvil", "NW-1");
    });
    let choices = shown(&a);

    assert_eq!(settle(&a, choices), Cycle::Applied);
    assert!(a.has_serial("NW-1"));
    assert_eq!(a.notes(a.id_of("CF-1")).as_deref(), Some("from B"));

    // A change that disappeared since it was shown doesn't refuse.
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, &["CF-1"], || {
        b.add("Anvil", "GONE-1");
    });
    let choices = shown(&a);
    delete(&b, "GONE-1");
    b.exchange(Why::Now);

    assert_eq!(settle(&a, choices), Cycle::Applied);
    assert!(!a.has_serial("GONE-1"));
}

// -- 042 FR-012: the notices that are only read -----------------------------------

#[test]
fn opened_and_left_notices_reach_the_state_but_not_this_copys_own() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let c = third(&folder, &a, &b);
    linked::unlink_collection(&c.session, &c.machine, c.id(), false).unwrap();
    converge(&[&a, &b]);
    let notices = |desk: &Desk| -> Vec<(String, String, bool)> {
        linked::get_link_state(&desk.session, desk.id())
            .unwrap()
            .notices
            .into_iter()
            .map(|n| (n.kind, n.about, n.needs_answer))
            .collect()
    };
    let read_only = |kind: &str, about: &str| (kind.to_owned(), about.to_owned(), false);

    let heard = notices(&a);

    assert!(heard.contains(&read_only("opened", "Desk B")), "{heard:?}");
    assert!(heard.contains(&read_only("left", "Desk C")), "{heard:?}");
    let own = notices(&b);
    assert!(
        own.iter().all(|(kind, about, _)| (kind.as_str(), about.as_str()) != ("opened", "Desk B")),
        "{own:?}"
    );
    // The sample is a real one: B still hears of the others.
    assert!(own.contains(&read_only("left", "Desk C")), "{own:?}");
}
