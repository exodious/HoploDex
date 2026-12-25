//! Linked copies on the desktop (042): the exchange cycle that puts spec 041's
//! core to work, its timers and triggers, settling, notices, the per-computer
//! exchange folder, moving and unlinking a copy, and comparing with another
//! copy's file. Real encrypted databases and real folders; each "installation"
//! is its own session, config directory, machine identity and clock. The
//! journeys through the real app are E2E specs (`e2e/specs/linked-copies.e2e.ts`).
//!
//! These tests are written first (042 tasks.md T001, T028). They name the
//! functions the feature adds, and so do not build until it exists:
//!
//! - `commands::linked_copies::ops`: `exchange`, `get_link_state`,
//!   `list_conflicts`, `settle_conflicts`, `take_changes_summary`,
//!   `dismiss_changes_summary`, `set_exchange_folder`, `set_record_form_open`,
//!   `make_linked_copy`, `answer_link_notice`, `remove_linked_copy`,
//!   `unlink_collection`, `move_linked_copy_here`, `compare_other_copy`,
//!   `apply_other_copy`, `discard_other_copy`
//! - `session::lifecycle::exchange_tick`, the backend tick that runs the
//!   quiet stretch and the folder listing (042 research.md §3)
//! - `RecentEntry::exchange_folder` (042 research.md §4)
//! - `ChooserNotice::ChangesNotSent` (042 FR-009)

use crate::linked_copies_support::{Witness, all_bytes, contains, snapshot};
use crate::support::{self, ManualClock, TestEvents, passphrase, test_session_at};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, LinkState, MakeLinkedCopy, Outcome, Why};
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput};
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::services::link::Choice;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::passphrase::Passphrase;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use serde_json::json;
use tempfile::TempDir;

const START: &str = "2026-12-17T09:00:00+00:00";

/// A name that must reach no database, file or log through the summary.
const MARKER: &str = "Quincunx7";

/// One installation: its own computer, settings, session and clock, with the
/// collection it has open.
struct Desk {
    dir: TempDir,
    config: TempDir,
    machine: Arc<MachineSettings>,
    session: Arc<Session>,
    events: Arc<TestEvents>,
    clock: Arc<ManualClock>,
    path: PathBuf,
    name: String,
}

impl Desk {
    /// An installation with nothing open yet.
    fn empty(name: &str) -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at(START);
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        let dir = TempDir::new().unwrap();
        Self {
            path: dir.path().join("Mine.hoplodex"),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            dir,
            config,
            events,
            clock,
            name: name.into(),
        }
    }

    /// A new, unlinked collection, left open.
    fn blank(name: &str) -> Self {
        let desk = Self::empty(name);
        lifecycle::create(&desk.session, &desk.machine, &desk.path, &passphrase()).unwrap();
        desk.write(|conn| {
            support::answer_photo_storage(conn);
            Ok(())
        });
        desk
    }

    fn id(&self) -> SessionId {
        self.session.current_id()
    }

    fn read<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> Result<T, CommandError>) -> T {
        self.session.read(self.id(), f).unwrap()
    }

    fn write<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> Result<T, CommandError>) -> T {
        self.session.write(self.id(), f).unwrap()
    }

    fn open(&self) {
        lifecycle::open(&self.session, &self.machine, &self.path, &passphrase(), false).unwrap();
    }

    fn add(&self, make: &str, model: &str, serial: &str) -> i64 {
        self.write(|conn| {
            firearms::create_firearm(conn, &support::firearm(make, model, serial), false, None)
                .map(|created| created.id)
        })
    }

    fn set_notes(&self, id: i64, notes: &str) {
        self.write(|conn| {
            let mut input = firearms::get_firearm(conn, id).map(|f| FirearmInput::from(&f))?;
            input.notes = Some(notes.into());
            firearms::update_firearm(conn, id, &input, false).map(|_| ())
        });
    }

    fn notes(&self, id: i64) -> Option<String> {
        self.read(|conn| firearms::get_firearm(conn, id).map(|f| f.notes))
    }

    fn remove(&self, id: i64) {
        self.write(|conn| firearms::delete_firearm(conn, id, true).map(|_| ()));
    }

    fn has_serial(&self, serial: &str) -> bool {
        self.read(|conn| {
            conn.query_row(
                "SELECT count(*) FROM firearms WHERE serial_number = ?1",
                [serial],
                |r| r.get::<_, i64>(0),
            )
            .map(|n| n > 0)
            .map_err(CommandError::from_db)
        })
    }

    fn firearm_count(&self) -> i64 {
        self.read(|conn| {
            conn.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0))
                .map_err(CommandError::from_db)
        })
    }

    fn id_of(&self, serial: &str) -> i64 {
        self.read(|conn| {
            conn.query_row("SELECT id FROM firearms WHERE serial_number = ?1", [serial], |r| {
                r.get(0)
            })
            .map_err(CommandError::from_db)
        })
    }

    fn exchange(&self, why: Why) -> Outcome {
        linked::exchange(&self.session, &self.machine, why).unwrap()
    }

    fn state(&self) -> LinkState {
        linked::get_link_state(&self.session, self.id()).unwrap()
    }

    fn set_folder(&self, folder: &Path) {
        linked::set_exchange_folder(&self.session, &self.machine, self.id(), folder).unwrap();
    }

    /// Accepts every notice that waits for an answer.
    fn accept_all(&self) {
        for notice in self.state().notices.into_iter().filter(|n| n.needs_answer) {
            linked::answer_link_notice(
                &self.session,
                &self.machine,
                self.id(),
                &notice.id,
                hoplodex_lib::services::link::Answer::Accept,
            )
            .unwrap();
        }
    }

    /// Makes a linked copy of this collection for another computer and opens
    /// it there, as a person would, with the same folder chosen.
    fn link_to(&self, folder: &Path, name: &str) -> Desk {
        self.set_folder(folder);
        let other = Desk::empty(name);
        linked::make_linked_copy(
            &self.session,
            &self.machine,
            self.id(),
            &passphrase(),
            MakeLinkedCopy {
                this_name: Some(self.name.clone()),
                name: name.into(),
                destination: other.path.clone(),
            },
        )
        .unwrap();
        other.open();
        other.set_folder(folder);
        other.exchange(Why::Now);
        other
    }

    fn finished_files(folder: &Path) -> BTreeSet<String> {
        fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| crate::linked_copies_support::is_finished_name(n))
            .collect()
    }

    fn seconds(&self, n: i64) {
        self.clock.advance(jiff::SignedDuration::from_secs(n));
    }
}

/// Two linked copies that have met: each accepted the other and nothing waits.
fn pair(folder: &Folder) -> (Desk, Desk) {
    let a = Desk::blank("Desk A");
    let b = a.link_to(folder.path(), "Desk B");
    converge(&[&a, &b]);
    (a, b)
}

type Folder = crate::linked_copies_support::Folder;

/// Rounds of accepting notices and exchanging until nothing more happens.
fn converge(desks: &[&Desk]) {
    for _ in 0..6 {
        for desk in desks {
            desk.accept_all();
            desk.exchange(Why::Now);
        }
    }
}

fn code<T: std::fmt::Debug>(result: Result<T, CommandError>) -> String {
    result.expect_err("the command should have been refused").code.to_string()
}

// --- 042 US2: changes flow without asking ---------------------------------------

#[test]
fn cycle_applies_clean_changes_and_lists_them() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let edited = b.add("Marigold", "Anvil", "ED-1");
    let doomed = b.add("Marigold", "Zephyr", "DEL-1");
    converge(&[&a, &b]);
    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();
    let a_edited = a.id_of("ED-1");
    b.add("Marigold", "Newcomer", "NEW-1");
    b.set_notes(edited, "range gun");
    b.remove(doomed);
    b.exchange(Why::Now);

    let outcome = a.exchange(Why::Now);

    assert_eq!(outcome.result, Cycle::Applied, "no choice was needed");
    assert_eq!(a.state().conflict_count, 0);
    assert!(a.has_serial("NEW-1") && !a.has_serial("DEL-1"));
    assert_eq!(a.notes(a_edited).as_deref(), Some("range gun"));
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary");
    assert!(summary.new.iter().any(|l| l.label.contains("Newcomer") && l.from == "Desk B"));
    assert!(summary.changed.iter().any(|l| l.label.contains("Anvil") && !l.groups.is_empty()));
    assert!(
        summary.deleted.iter().any(|l| l.label.contains("Zephyr")),
        "the deleted record's label was read before it was wiped: {summary:?}"
    );
}

#[test]
fn cycle_with_a_conflict_applies_nothing_and_still_writes() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Marigold", "Anvil", "CF-1");
    converge(&[&a, &b]);
    let mine = a.id_of("CF-1");
    a.set_notes(mine, "from A");
    b.set_notes(shared, "from B");
    b.add("Marigold", "Clean", "CF-2");
    b.exchange(Why::Now);
    let before = Desk::finished_files(folder.path());

    let outcome = a.exchange(Why::Now);

    assert_eq!(outcome.result, Cycle::Conflicts);
    assert!(!a.has_serial("CF-2"), "a clean change waits while any conflict does (042 FR-005)");
    assert_eq!(a.state().conflict_count, 1);
    assert!(outcome.written >= 1);
    assert!(Desk::finished_files(folder.path()).len() > before.len(), "A's own file was written");
}

#[test]
fn settle_needs_every_choice_then_applies_and_writes() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Marigold", "Anvil", "ST-1");
    converge(&[&a, &b]);
    let mine = a.id_of("ST-1");
    a.set_notes(mine, "from A");
    b.set_notes(shared, "from B");
    b.exchange(Why::Now);
    a.exchange(Why::Now);
    let conflicts = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].label.as_deref().is_some_and(|l| l.contains("Anvil")));
    assert_eq!(conflicts[0].mine.as_deref().map(|v| v.contains("from A")), Some(true));
    assert_eq!(conflicts[0].theirs.as_deref().map(|v| v.contains("from B")), Some(true));

    let missing = linked::settle_conflicts(&a.session, &a.machine, a.id(), BTreeMap::new());
    assert_eq!(code(missing), "LINK_CHOICE_NEEDED");
    assert_eq!(a.state().conflict_count, 1, "nothing was applied");

    let choices = BTreeMap::from([(conflicts[0].key.clone(), Choice::Mine)]);
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(a.state().conflict_count, 0);
    assert_eq!(a.notes(mine).as_deref(), Some("from A"));
    let outcome = b.exchange(Why::Now);
    assert_ne!(outcome.result, Cycle::Conflicts, "the settled choice is not asked again");
    assert_eq!(b.state().conflict_count, 0);
    assert_eq!(b.notes(shared).as_deref(), Some("from A"));
}

#[test]
fn a_refused_save_is_asked_like_a_conflict() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    // The same make, model and serial number, added on both before either saw
    // the other: the save rules refuse the second (041 FR-018).
    a.add("Marigold", "Twin", "DUP-1");
    b.add("Marigold", "Twin", "DUP-1");
    b.exchange(Why::Now);

    let outcome = a.exchange(Why::Now);

    assert_eq!(outcome.result, Cycle::Conflicts);
    let conflicts = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert!(conflicts[0].refusal.is_some(), "the rule's message is shown on the item");
    assert!(conflicts[0].label.as_deref().is_some_and(|l| l.contains("Twin")));
    let choices = BTreeMap::from([(conflicts[0].key.clone(), Choice::Mine)]);
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();
    assert_eq!(a.state().conflict_count, 0);
    assert_eq!(a.firearm_count(), 1, "keep mine leaves one record with that serial number");
}

#[test]
fn an_unanswered_notice_stops_the_cycle() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    // B makes a third copy: A did not, so A is asked about it (041 FR-036).
    let c = b.link_to(folder.path(), "Desk C");
    c.add("Marigold", "Anvil", "NT-1");
    c.exchange(Why::Now);
    let before = Desk::finished_files(folder.path());

    let outcome = a.exchange(Why::Now);

    assert_eq!(outcome.result, Cycle::NoticeWaiting);
    assert_eq!(outcome.written, 0, "nothing is written while a notice waits");
    assert_eq!(Desk::finished_files(folder.path()), before);
    assert!(!a.has_serial("NT-1"));
    assert!(a.state().notices.iter().any(|n| n.needs_answer));
    a.accept_all();
    assert_eq!(a.exchange(Why::Now).result, Cycle::Applied);
    assert!(a.has_serial("NT-1"));
}

#[test]
fn incoming_changes_wait_while_a_record_form_is_open() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Marigold", "Anvil", "FM-1");
    b.exchange(Why::Now);
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();

    assert_eq!(a.exchange(Why::Now).result, Cycle::Deferred);
    assert!(!a.has_serial("FM-1"));

    let ran = linked::set_record_form_open(&a.session, &a.machine, a.id(), false).unwrap();
    assert_eq!(ran.map(|o| o.result), Some(Cycle::Applied), "closing the form runs the cycle");
    assert!(a.has_serial("FM-1"));
}

#[test]
fn a_new_copy_is_refused_while_changes_wait() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Marigold", "Anvil", "WT-1");
    b.exchange(Why::Now);
    let make = |name: &str| {
        let third = Desk::empty(name);
        let made = linked::make_linked_copy(
            &a.session,
            &a.machine,
            a.id(),
            &passphrase(),
            MakeLinkedCopy { this_name: None, name: name.into(), destination: third.path.clone() },
        );
        (third, made)
    };

    let (_, refused) = make("Desk C");
    assert_eq!(code(refused), "LINK_CHANGES_WAITING");

    a.exchange(Why::Now);
    let (third, made) = make("Desk C");
    made.unwrap();
    assert!(third.path.exists());
}

// --- 042 US1: link a copy, the exchange folder ------------------------------------

#[test]
fn the_exchange_folder_is_kept_per_computer() {
    let folder = Folder::new();
    let a = Desk::blank("Desk A");
    let b = a.link_to(folder.path(), "Desk B");
    a.exchange(Why::Now);

    let entry = a.machine.recent_entry(&a.path).expect("the open collection is listed");
    assert_eq!(entry.exchange_folder.as_deref(), Some(folder.path()));
    assert!(a.machine.recent_entry(&b.path).is_none(), "each computer keeps its own");
    assert!(
        !contains(&bytes_of(&a), folder.path().to_string_lossy().as_bytes()),
        "the folder is in no table of the database"
    );
    for (name, bytes) in folder.bytes() {
        assert!(
            !contains(&bytes, folder.path().to_string_lossy().as_bytes()),
            "{name} names the folder"
        );
    }

    // An older machine.json, written before the setting, still loads.
    let file = a.config.path().join("machine.json");
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for entry in json["recentDatabases"].as_array_mut().expect("the recent list") {
        let map = entry.as_object_mut().unwrap();
        map.retain(|key, _| !key.to_lowercase().contains("exchange"));
    }
    fs::write(&file, serde_json::to_vec(&json).unwrap()).unwrap();
    let reloaded = MachineSettings::load(a.config.path()).unwrap();
    let entry = reloaded.recent_entry(&a.path).expect("the entry survives");
    assert_eq!(entry.exchange_folder, None);
}

/// Every text and blob the open collection holds.
fn bytes_of(desk: &Desk) -> Vec<u8> {
    desk.read(|conn| Ok(all_bytes(conn)))
}

/// What the open collection holds, by hidden identifier.
fn snapshot_of(desk: &Desk) -> BTreeMap<String, String> {
    desk.read(|conn| Ok(snapshot(conn)))
}

// --- timers and triggers -----------------------------------------------------------

#[test]
fn the_quiet_stretch_writes_after_five_minutes() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let files = || Desk::finished_files(folder.path()).len();
    let tick = || lifecycle::exchange_tick(&a.session, &a.machine);
    let at_start = files();

    // Nothing saved: five minutes of quiet writes nothing.
    a.seconds(5 * 60);
    tick();
    assert_eq!(files(), at_start);

    a.add("Marigold", "Anvil", "QS-1");
    a.seconds(5 * 60 - 1);
    tick();
    assert_eq!(files(), at_start, "not yet five minutes");
    a.seconds(1);
    tick();
    assert_eq!(files(), at_start + 1, "five minutes after the last save");

    // A second quiet stretch with nothing new writes nothing more.
    a.seconds(10 * 60);
    tick();
    assert_eq!(files(), at_start + 1);

    // A save in between resets the clock.
    a.add("Marigold", "Anvil", "QS-2");
    a.seconds(3 * 60);
    a.add("Marigold", "Anvil", "QS-3");
    a.seconds(4 * 60);
    tick();
    assert_eq!(files(), at_start + 1, "four minutes after the last save");
    a.seconds(60);
    tick();
    assert_eq!(files(), at_start + 2);
}

#[test]
fn close_and_lock_write_before_the_connection_closes() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let files = || Desk::finished_files(folder.path()).len();
    let mut serial = 0;
    let mut edit = |a: &Desk| {
        serial += 1;
        a.add("Marigold", "Anvil", &format!("CL-{serial}"));
    };

    let before = files();
    edit(&a);
    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::Quit).unwrap();
    assert_eq!(files(), before + 1, "a normal close writes");
    a.open();

    edit(&a);
    lifecycle::lock(&a.session, a.id(), &a.machine, CloseReason::LockedByUser, None).unwrap();
    assert_eq!(files(), before + 2, "a lock by the user writes");
    a.open();

    databases::update_lock_settings(
        &a.session,
        a.id(),
        &a.machine,
        &LockSettingsInput { idle_minutes: 5, on_screen_lock: true },
    )
    .unwrap();
    edit(&a);
    a.seconds(6 * 60);
    assert!(lifecycle::idle_tick(&a.session, &a.machine));
    assert_eq!(files(), before + 3, "an idle lock writes");
    a.open();

    edit(&a);
    lifecycle::screen_locked(&a.session, &a.machine);
    assert_eq!(files(), before + 4, "a screen lock writes");
    a.open();

    // Sleep and shutdown do no slow work: they write nothing (042 FR-009).
    edit(&a);
    lifecycle::will_sleep(&a.session, &a.machine);
    assert_eq!(files(), before + 4, "sleep writes nothing");
    lifecycle::finish_on_wake(&a.session, &a.machine);
    a.open();
    // The reopen's own cycle sends what sleep left, in its own time.
    let opened = Instant::now();
    while files() < before + 5 {
        assert!(opened.elapsed() < Duration::from_secs(30), "the edit left by sleep was not sent");
        std::thread::sleep(Duration::from_millis(10));
    }
    edit(&a);
    lifecycle::will_shut_down(&a.session, &a.machine);
    assert_eq!(files(), before + 5, "shutdown writes nothing");
}

#[test]
fn an_unreachable_folder_never_stops_a_close() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Marigold", "Anvil", "UN-1");
    fs::remove_dir_all(folder.path()).unwrap();

    let started = Instant::now();
    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::Quit)
        .expect("the close finishes");

    // A hang guard, not a speed limit.
    assert!(started.elapsed() < Duration::from_secs(30));
    assert!(
        a.events.payloads("notice").contains(&json!({
            "kind": "changesNotSent",
            "databasePath": a.path.to_string_lossy(),
        })),
        "the chooser says the changes were not sent"
    );
    fs::create_dir_all(folder.path()).unwrap();
}

#[test]
fn open_runs_a_cycle() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::Quit).unwrap();
    b.add("Marigold", "Anvil", "OP-1");
    b.exchange(Why::Now);

    a.open();

    // In the background: the open returns first, the changes arrive soon after.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !a.has_serial("OP-1") {
        assert!(Instant::now() < deadline, "the waiting file was never applied");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_changed_folder_listing_starts_a_cycle() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let tick = |desk: &Desk| {
        desk.seconds(60);
        lifecycle::exchange_tick(&desk.session, &desk.machine)
    };
    tick(&a);

    // Unchanged names, a temporary name and a stray file start nothing.
    assert!(tick(&a).is_none(), "an unchanged listing");
    fs::write(folder.file(&format!("{}-9.hoplodex-changes.tmp", "a".repeat(32))), b"x").unwrap();
    fs::write(folder.file("notes.txt"), b"x").unwrap();
    assert!(tick(&a).is_none(), "a temporary name and a stray file");

    // A new finished name does.
    b.add("Marigold", "Anvil", "LS-1");
    b.exchange(Why::Now);
    let outcome = tick(&a).expect("a new finished name starts a cycle");
    assert_eq!(outcome.result, Cycle::Applied);
    assert!(a.has_serial("LS-1"));
}

// --- 042 US5, US6, US4: move, unlink, remove --------------------------------------

#[test]
fn a_linked_copy_of_another_computer_is_refused_then_moves_here() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    // The same file, now on another computer.
    let new_computer = Desk::empty("Desk B on a new computer");
    fs::copy(&b.path, &new_computer.path).unwrap();

    let refused = lifecycle::open(
        &new_computer.session,
        &new_computer.machine,
        &new_computer.path,
        &passphrase(),
        false,
    );
    assert_eq!(code(refused), "DATABASE_LINKED_ELSEWHERE");

    linked::move_linked_copy_here(
        &new_computer.session,
        &new_computer.machine,
        &new_computer.path,
        &passphrase(),
    )
    .unwrap();
    new_computer.open();
    new_computer.set_folder(folder.path());
    new_computer.exchange(Why::Now);

    a.exchange(Why::Now);
    let moved: Vec<_> = a.state().notices.into_iter().filter(|n| n.kind == "moved").collect();
    assert_eq!(moved.len(), 1, "the other copy hears of the move");
    assert!(moved[0].needs_answer);
}

#[test]
fn unlink_sends_first_and_clears_everything() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    a.add("Marigold", "Anvil", "UL-1");
    let before = Desk::finished_files(folder.path()).len();

    linked::unlink_collection(&a.session, &a.machine, a.id(), true).unwrap();

    assert!(Desk::finished_files(folder.path()).len() > before, "the unsent changes were sent");
    assert!(!a.state().linked);
    assert_eq!(a.read(|c| Ok(crate::linked_copies_support::count(c, "link_self"))), 0);

    // The last copy to unlink deletes every file of the link.
    converge(&[&b]);
    linked::unlink_collection(&b.session, &b.machine, b.id(), false).unwrap();
    assert!(Desk::finished_files(folder.path()).is_empty());
}

#[test]
fn unlink_with_an_unreachable_folder_changes_nothing() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Marigold", "Anvil", "UL-2");
    fs::remove_dir_all(folder.path()).unwrap();

    let refused = linked::unlink_collection(&a.session, &a.machine, a.id(), true);

    assert_eq!(code(refused), "LINK_FOLDER_UNAVAILABLE");
    assert!(a.state().linked, "nothing was lost");
    fs::create_dir_all(folder.path()).unwrap();
}

#[test]
fn remove_copy_then_cycle() {
    let folder = Folder::new();
    let a = Desk::blank("Desk A");
    let b = a.link_to(folder.path(), "Desk B");
    let c = a.link_to(folder.path(), "Desk C");
    converge(&[&a, &b, &c]);
    let c_id = a
        .state()
        .copies
        .iter()
        .find(|copy| copy.name == "Desk C")
        .map(|copy| copy.id.clone())
        .expect("A lists Desk C");

    linked::remove_linked_copy(&a.session, &a.machine, a.id(), &c_id).unwrap();
    for notice in b.state().notices.iter().filter(|n| n.needs_answer) {
        linked::answer_link_notice(
            &b.session,
            &b.machine,
            b.id(),
            &notice.id,
            hoplodex_lib::services::link::Answer::Accept,
        )
        .unwrap();
    }
    a.exchange(Why::Now);
    b.exchange(Why::Now);

    c.add("Marigold", "Anvil", "RM-1");
    c.exchange(Why::Now);
    a.exchange(Why::Now);
    b.exchange(Why::Now);
    assert!(!a.has_serial("RM-1") && !b.has_serial("RM-1"), "the removed copy's files never apply");
}

// --- summary and plaintext --------------------------------------------------------

#[test]
fn the_summary_is_memory_only() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let doomed = b.add("Marigold", MARKER, "SM-1");
    converge(&[&a, &b]);
    b.remove(doomed);
    b.exchange(Why::Now);
    a.exchange(Why::Now);

    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary");
    assert!(summary.deleted.iter().any(|l| l.label.contains(MARKER)));

    // The deleted record's name is in memory only: no table, no file.
    assert!(!contains(&bytes_of(&a), MARKER.as_bytes()));
    for dir in [a.dir.path(), a.config.path()] {
        assert!(!any_file_contains(dir, MARKER.as_bytes()), "{} holds the name", dir.display());
    }
    assert!(!any_file_contains(folder.path(), MARKER.as_bytes()));

    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();
    assert!(linked::take_changes_summary(&a.session, a.id()).unwrap().is_none());

    // And a lock drops it too.
    let again = b.add("Marigold", "Anvil", "SM-2");
    b.remove(again);
    b.exchange(Why::Now);
    a.exchange(Why::Now);
    lifecycle::lock(&a.session, a.id(), &a.machine, CloseReason::LockedByUser, None).unwrap();
    a.open();
    assert!(linked::take_changes_summary(&a.session, a.id()).unwrap().is_none());
}

fn any_file_contains(dir: &Path, needle: &[u8]) -> bool {
    fs::read_dir(dir).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            any_file_contains(&path, needle)
        } else {
            fs::read(&path).map(|bytes| contains(&bytes, needle)).unwrap_or(false)
        }
    })
}

#[test]
fn no_changes_file_outlives_its_use() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let doomed = b.add("Marigold", MARKER, "NF-1");
    converge(&[&a, &b]);
    b.remove(doomed);
    b.add("Marigold", "Anvil", "NF-2");
    converge(&[&a, &b]);

    assert!(a.has_serial("NF-2") && !a.has_serial("NF-1"));
    for (name, bytes) in folder.bytes() {
        assert!(!contains(&bytes, MARKER.as_bytes()), "{name} still holds the deleted name");
    }
}

// --- every command refuses without a link or a session ----------------------------

#[test]
fn commands_refuse_without_a_link_or_a_session() {
    let unlinked = Desk::blank("Desk A");
    let (s, m, id) = (&unlinked.session, &unlinked.machine, unlinked.id());
    let refused = [
        code(linked::exchange(s, m, Why::Now)),
        code(linked::list_conflicts(s, id)),
        code(linked::settle_conflicts(s, m, id, BTreeMap::new())),
        code(linked::answer_link_notice(
            s,
            m,
            id,
            "none",
            hoplodex_lib::services::link::Answer::Accept,
        )),
        code(linked::remove_linked_copy(s, m, id, "none")),
        code(linked::unlink_collection(s, m, id, false)),
    ];
    assert!(refused.iter().all(|c| c == "LINK_NOT_LINKED"), "{refused:?}");
    assert!(!linked::get_link_state(s, id).unwrap().linked);

    // With nothing open, and through a session id that has ended.
    let stale = id;
    lifecycle::close_normal(s, id, m, CloseReason::Quit).unwrap();
    assert_eq!(code(linked::exchange(s, m, Why::Now)), "DATABASE_CLOSED");
    assert_eq!(code(linked::list_conflicts(s, stale)), "DATABASE_CLOSED");
    assert_eq!(code(linked::get_link_state(s, stale)), "DATABASE_CLOSED");
    assert_eq!(code(linked::unlink_collection(s, m, stale, false)), "DATABASE_CLOSED");
}

// --- 042 US7: compare with another copy ---------------------------------------------

/// Two copies that have drifted apart: A's open session, and B's closed file,
/// each with an edit and a record the other lacks.
fn drifted() -> (Folder, Desk, Desk, i64) {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = b.add("Marigold", "Anvil", "CP-1");
    converge(&[&a, &b]);
    let mine = a.id_of("CP-1");
    a.set_notes(mine, "from A");
    a.add("Marigold", "OnlyA", "CP-A");
    b.set_notes(shared, "from B");
    b.add("Marigold", "OnlyB", "CP-B");
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    (folder, a, b, mine)
}

#[test]
fn compare_with_another_copy_lists_every_difference_and_deletes_nothing() {
    let (_folder, a, b, mine) = drifted();
    let other = b.path.clone();
    let before = snapshot_of(&a);

    // Refused: the open collection's own file, a file that is no collection,
    // and the wrong passphrase.
    assert_eq!(
        code(linked::compare_other_copy(&a.session, a.id(), &a.path, &passphrase())),
        "VALIDATION_ERROR"
    );
    let junk = a.dir.path().join("junk.hoplodex");
    fs::write(&junk, b"not a collection at all").unwrap();
    assert_eq!(
        code(linked::compare_other_copy(&a.session, a.id(), &junk, &passphrase())),
        "LINK_COPY_UNREADABLE"
    );
    let wrong = Passphrase::from_input("a different and longer passphrase".to_owned());
    assert_eq!(
        code(linked::compare_other_copy(&a.session, a.id(), &other, &wrong)),
        "PASSPHRASE_INCORRECT"
    );

    // Every difference is a row, including the record only B has.
    let rows = linked::compare_other_copy(&a.session, a.id(), &other, &passphrase()).unwrap();
    assert!(rows.iter().any(|r| r.label.as_deref().is_some_and(|l| l.contains("OnlyB"))));
    assert!(rows.iter().any(|r| r.label.as_deref().is_some_and(|l| l.contains("Anvil"))
        && r.mine.is_some()
        && r.theirs.is_some()));
    assert!(rows.iter().all(|r| !r.key.is_empty()));

    // Nothing applies without a choice for every row, and nothing changed.
    let one = BTreeMap::from([(rows[0].key.clone(), Choice::Theirs)]);
    assert_eq!(
        code(linked::apply_other_copy(&a.session, &a.machine, a.id(), one)),
        "LINK_CHOICE_NEEDED"
    );
    assert_eq!(snapshot_of(&a), before, "nothing was applied");

    // All or nothing: keep mine everywhere changes nothing; take theirs for
    // the added record adds it and still deletes nothing.
    let choices: BTreeMap<_, _> = rows
        .iter()
        .map(|r| {
            let theirs = r.label.as_deref().is_some_and(|l| l.contains("OnlyB"));
            (r.key.clone(), if theirs { Choice::Theirs } else { Choice::Mine })
        })
        .collect();
    linked::apply_other_copy(&a.session, &a.machine, a.id(), choices).unwrap();
    assert!(a.has_serial("CP-B"), "added by the choice");
    assert!(a.has_serial("CP-A"), "a record only A has stays");
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "keep mine kept it");
}

#[test]
fn compare_scratch_copy_is_deleted_on_close_lock_and_stop() {
    let (_folder, a, b, _) = drifted();
    let other = b.path.clone();
    let baseline: BTreeSet<_> = listing(a.dir.path());
    let scratch = || -> Vec<PathBuf> {
        listing(a.dir.path())
            .difference(&baseline)
            .cloned()
            .map(|n| a.dir.path().join(n))
            .filter(|p| p.is_file())
            .collect()
    };

    // Closing the dialog discards it, and what it held is overwritten.
    linked::compare_other_copy(&a.session, a.id(), &other, &passphrase()).unwrap();
    let witnesses: Vec<_> =
        scratch().into_iter().filter(|p| p.is_file()).map(Witness::on).collect();
    assert!(!witnesses.is_empty(), "a scratch copy of the other collection exists");
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    assert!(scratch().is_empty());
    witnesses.into_iter().for_each(Witness::assert_wiped);

    // A lock, and the app stopping, discard it too.
    linked::compare_other_copy(&a.session, a.id(), &other, &passphrase()).unwrap();
    lifecycle::lock(&a.session, a.id(), &a.machine, CloseReason::LockedByUser, None).unwrap();
    assert!(scratch().is_empty(), "a lock removed it");
    a.open();
    linked::compare_other_copy(&a.session, a.id(), &other, &passphrase()).unwrap();
    lifecycle::quit(&a.session, &a.machine);
    assert!(scratch().is_empty(), "quitting removed it");
}

fn listing(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
}
