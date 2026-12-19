//! A held comparison with another copy through a screen lock or a sleep that
//! leaves the database open (042 FR-025): like a backup open for restoring, it
//! holds another file's key and decrypted view, so it goes with the lock, its
//! scratch copy deleted and the page told. Real encrypted databases.

use crate::linked_copies_support::Folder;
use crate::support::{self, TestEvents, passphrase, test_session_at};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{MakeLinkedCopy, Why};
use hoplodex_lib::db;
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput, OperationKind};
use hoplodex_lib::services::link::Answer;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::Connection;
use tempfile::TempDir;

struct Desk {
    dir: TempDir,
    _config: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    events: Arc<TestEvents>,
    path: PathBuf,
}

impl Desk {
    fn empty() -> Self {
        let config = TempDir::new().unwrap();
        let (session, events) = test_session_at(
            &config.path().join("opened-documents"),
            support::ManualClock::at("2026-12-18T09:00:00+00:00"),
        );
        let dir = TempDir::new().unwrap();
        Self {
            path: dir.path().join("Mine.hoplodex"),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            events,
            dir,
            _config: config,
        }
    }

    fn id(&self) -> hoplodex_lib::session::SessionId {
        self.session.current_id()
    }

    fn settle(&self) {
        for _ in 0..4 {
            let state = linked::get_link_state(&self.session, self.id()).unwrap();
            for notice in state.notices.into_iter().filter(|n| n.needs_answer) {
                linked::answer_link_notice(
                    &self.session,
                    &self.machine,
                    self.id(),
                    &notice.id,
                    Answer::Accept,
                )
                .unwrap();
            }
            linked::exchange(&self.session, &self.machine, Why::Now).unwrap();
        }
    }

    /// The comparison's scratch copies beside the collection.
    fn scratch(&self) -> Vec<String> {
        listing(self.dir.path()).into_iter().filter(|n| n.starts_with(".compare-")).collect()
    }
}

fn listing(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
}

/// A's open session holding a comparison with B's closed file.
fn comparing() -> (Folder, Desk, Desk) {
    let folder = Folder::new();
    let a = Desk::empty();
    lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
    a.session
        .write(a.id(), |conn| {
            support::answer_photo_storage(conn);
            Ok(())
        })
        .unwrap();
    linked::set_exchange_folder(&a.session, &a.machine, a.id(), folder.path()).unwrap();
    // Neither lock option closes the database, so what stays is the question.
    databases::update_lock_settings(
        &a.session,
        a.id(),
        &a.machine,
        &LockSettingsInput { idle_enabled: false, idle_minutes: 5, on_screen_lock: false },
    )
    .unwrap();
    let b = Desk::empty();
    linked::make_linked_copy(
        &a.session,
        &a.machine,
        a.id(),
        &passphrase(),
        MakeLinkedCopy {
            this_name: Some("Desk A".into()),
            name: "Desk B".into(),
            destination: b.path.clone(),
        },
    )
    .unwrap();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    linked::set_exchange_folder(&b.session, &b.machine, b.id(), folder.path()).unwrap();
    a.settle();
    b.settle();
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap();
    assert_eq!(a.scratch().len(), 1, "the comparison holds a scratch copy of the other file");
    (folder, a, b)
}

fn assert_dropped(a: &Desk, why: &str) {
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "the scratch copy is gone after {why}");
    assert_eq!(
        a.events.payloads("compare:ended").len(),
        1,
        "the page is told the comparison ended after {why}"
    );
    let err = linked::apply_other_copy(&a.session, &a.machine, a.id(), BTreeMap::new())
        .expect_err("nothing is left to apply");
    assert_eq!(err.code, "LINK_COPY_UNREADABLE");
    assert!(a.session.current_id() != hoplodex_lib::session::SessionId::NONE, "still open");
}

#[test]
fn a_screen_lock_that_leaves_the_database_open_drops_the_comparison() {
    let (_folder, a, _b) = comparing();
    lifecycle::screen_locked(&a.session, &a.machine);
    assert_dropped(&a, "a screen lock");
}

#[test]
fn a_sleep_that_leaves_the_database_open_drops_the_comparison() {
    let (_folder, a, _b) = comparing();
    lifecycle::will_sleep(&a.session, &a.machine);
    assert_dropped(&a, "a sleep");
}

#[test]
fn a_screen_lock_with_nothing_compared_tells_the_page_nothing() {
    let (_folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    lifecycle::screen_locked(&a.session, &a.machine);
    assert!(a.events.payloads("compare:ended").is_empty());
}

#[test]
fn taking_from_the_other_copy_waits_for_an_open_record_form() {
    let (_folder, a, _b) = comparing();
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();

    let err = linked::apply_other_copy(&a.session, &a.machine, a.id(), BTreeMap::new())
        .expect_err("a form is open (042 FR-007)");
    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
    assert_eq!(a.scratch().len(), 1, "the comparison is still held, nothing lost");

    linked::set_record_form_open(&a.session, &a.machine, a.id(), false).unwrap();
    linked::apply_other_copy(&a.session, &a.machine, a.id(), BTreeMap::new())
        .expect("the same apply goes through once the form is closed");
}

/// Makes `desk`'s database big enough that copying and checking it takes a while.
fn grow(desk: &Desk) {
    desk.session
        .write(desk.id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Anvil", "Big", "BG-1"), false, None)?;
            conn.execute("UPDATE firearms SET notes = hex(zeroblob(8000000))", [])
                .map_err(CommandError::from_db)
        })
        .unwrap();
}

/// Runs `work` on another thread and sends a sleep while it is the tracked
/// exchange. Returns what it ended with.
fn stopped_by_sleep<T: Send>(a: &Desk, work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let running = scope.spawn(work);
        while a.session.operations().running_kind() != Some(OperationKind::Exchange) {
            assert!(!running.is_finished(), "it never registered as the tracked exchange");
            std::hint::spin_loop();
        }
        lifecycle::will_sleep(&a.session, &a.machine);
        running.join().unwrap()
    })
}

// 042 FR-025, research.md §2: a sleep stops a comparison at work, which then
// holds nothing and leaves no scratch copy.
#[test]
fn a_sleep_during_a_comparison_stops_it() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    grow(&b);
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();

    let ended = stopped_by_sleep(&a, || {
        linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase())
    });

    assert!(ended.is_err());
    assert!(a.scratch().is_empty());
}

// 042 research.md §2: making a linked copy is stopped too, and leaves no file.
#[test]
fn a_sleep_while_making_a_copy_stops_it() {
    let (_folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let dir = TempDir::new().unwrap();
    let destination = dir.path().join("Third.hoplodex");

    let ended = stopped_by_sleep(&a, || {
        linked::make_linked_copy(
            &a.session,
            &a.machine,
            a.id(),
            &passphrase(),
            MakeLinkedCopy {
                this_name: None,
                name: "Desk C".into(),
                destination: destination.clone(),
            },
        )
    });

    assert!(ended.is_err());
    assert!(!destination.exists());
}

/// The finished changes files in the exchange folder.
fn sent(folder: &Folder) -> Vec<String> {
    let mut names = listing(folder.path());
    names.retain(|name| name.ends_with(".hoplodex-changes"));
    names.sort();
    names
}

fn notices(desk: &Desk, kind: &str) -> usize {
    desk.events.payloads("notice").iter().filter(|n| n["kind"] == kind).count()
}

// 003 FR-037, 042 FR-011: a sleep during the send at a close stops it, nothing
// more is written, and the chooser says the changes were not sent.
#[test]
fn a_sleep_during_the_send_at_a_close_stops_it() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let before = sent(&folder);
    let id = a.id();

    stopped_by_sleep(&a, || {
        lifecycle::close_normal(&a.session, id, &a.machine, CloseReason::LockedByUser)
    })
    .unwrap();

    assert_eq!(sent(&folder), before);
    assert_eq!(notices(&a, "changesNotSent"), 1);
    assert_eq!(notices(&a, "operationStopped"), 0);
}

#[test]
fn a_close_without_a_sleep_sends_the_changes() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let before = sent(&folder);

    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::LockedByUser).unwrap();

    assert!(sent(&folder).len() > before.len());
    assert_eq!(notices(&a, "changesNotSent"), 0);
}

// 042 FR-025: only the other file's contents are copied, so a read-only file's
// scratch copy can still be brought up to date and deleted.
#[test]
fn a_read_only_file_is_compared_and_its_scratch_copy_deleted() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let original = std::fs::metadata(&b.path).unwrap().permissions();
    let mut marked = original.clone();
    marked.set_readonly(true);
    std::fs::set_permissions(&b.path, marked).unwrap();

    linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap();
    linked::discard_other_copy(&a.session, a.id()).unwrap();

    std::fs::set_permissions(&b.path, original).unwrap();
    assert!(a.scratch().is_empty(), "{:?}", a.scratch());
}

// 042 FR-022: a copy in an older layout is upgraded on its scratch copy.
#[test]
fn a_copy_in_an_older_layout_is_compared() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let older = b.dir.path().join("Older.hoplodex");
    make_older(&b.path, &older);

    linked::compare_other_copy(&a.session, a.id(), &older, &passphrase()).unwrap();
}

/// A database as a release before record numbers and linked copies made it,
/// holding `source`'s settings and firearms.
fn make_older(source: &Path, path: &Path) {
    let steps: Vec<(&str, &str)> = db::MIGRATIONS
        .iter()
        .filter(|(name, _)| !["0014_record_numbers", "0015_linked_copies"].contains(name))
        .copied()
        .collect();
    let open = |file: &Path| {
        let conn = Connection::open(file).unwrap();
        conn.pragma_update(None, "key", support::TEST_PASSPHRASE).unwrap();
        db::cipher::apply_cipher_settings(&conn, "main").unwrap();
        conn
    };
    let (conn, source) = (open(path), open(source));
    db::upgrade::upgrade(&conn, &steps, None, &mut |_, _| {}).unwrap();
    for table in ["collection_settings", "firearms", "app_state"] {
        let columns: Vec<String> = conn
            .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let names = columns.join(", ");
        let marks = vec!["?"; columns.len()].join(", ");
        let mut rows = source.prepare(&format!("SELECT {names} FROM {table}")).unwrap();
        let mut rows = rows.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values: Vec<rusqlite::types::Value> =
                (0..columns.len()).map(|i| row.get(i).unwrap()).collect();
            conn.execute(
                &format!("INSERT INTO {table} ({names}) VALUES ({marks})"),
                rusqlite::params_from_iter(values),
            )
            .unwrap();
        }
    }
}
