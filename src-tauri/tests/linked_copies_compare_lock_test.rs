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

use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{MakeLinkedCopy, Why};
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput};
use hoplodex_lib::services::link::Answer;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::{Session, lifecycle};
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
