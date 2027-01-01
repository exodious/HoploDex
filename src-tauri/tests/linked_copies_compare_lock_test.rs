//! A held comparison with another copy through a screen lock or a sleep that
//! leaves the database open (042 FR-025): like a backup open for restoring, it
//! holds another file's key and decrypted view, so it goes with the lock, its
//! scratch copy deleted and the page told. Real encrypted databases.

use crate::linked_copies_support::Folder;
use crate::preview_support::{self, TestPreview};
use crate::restore_lock_test::{
    FILL, LONG_STEPS, Lock, LockInside, SLOW_CHECK_FILL, SLOW_STEPS, assert_no_open_file,
    collection_rows, damage_a_page, held_deletes, lock_now, sleep,
};
use crate::restore_sources_test::fingerprint;
use crate::support::{self, TestEvents, document_fixture, passphrase, test_session_at};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MakeLinkedCopy, Why};
use hoplodex_lib::commands::preview::ops as preview;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::{CloseReason, LockSettingsInput, OperationKind};
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link::{self, Answer, Choice};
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
    clock: Arc<support::ManualClock>,
}

impl Desk {
    fn empty() -> Self {
        let config = TempDir::new().unwrap();
        let clock = support::ManualClock::at("2026-12-18T09:00:00+00:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        let dir = TempDir::new().unwrap();
        Self {
            path: dir.path().join("Mine.hoplodex"),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            events,
            dir,
            _config: config,
            clock,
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
    // No screen lock, and an idle time no test reaches, so what stays is the question.
    databases::update_lock_settings(
        &a.session,
        a.id(),
        &a.machine,
        &LockSettingsInput { idle_minutes: 30, on_screen_lock: false },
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

// 043 FR-005: no setting keeps a database open through a sleep, so the
// comparison goes and the database locks.
#[test]
fn a_sleep_drops_the_comparison_and_locks() {
    let (_folder, a, _b) = comparing();
    lifecycle::will_sleep(&a.session, &a.machine);
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "the scratch copy is gone");
    assert_eq!(a.events.payloads("compare:ended").len(), 1, "the page is told");
    assert!(a.session.current_id() == hoplodex_lib::session::SessionId::NONE, "locked");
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

// 042 FR-025, research.md §2: a sleep stops a comparison at work, which then
// holds nothing and leaves no scratch copy. It lands with the comparison held
// after its copy, and the check of the copy never starts.
#[test]
fn a_sleep_during_a_comparison_stops_it() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let inside = LockInside::new(&a.session, &a.machine, sleep);
    let _hook = link::testing::run_at(link::testing::Step::ComparisonCopied, {
        let inside = inside.clone();
        move || inside.land()
    });
    let checks = Arc::new(AtomicUsize::new(0));
    let _scope = testing::scope(a.dir.path()).at_point(Point::CheckingCopy, {
        let checks = Arc::clone(&checks);
        move |conn| {
            if is_scratch(conn) {
                checks.fetch_add(1, Ordering::SeqCst);
            }
        }
    });

    let ended = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase());
    inside.finish();

    assert!(ended.is_err());
    assert_eq!(checks.load(Ordering::SeqCst), 0, "the check of the copy started");
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty());
}

// 042 research.md §2: making a linked copy is stopped too, and leaves no file.
// The sleep lands with the others' changes written and not yet named.
#[test]
fn a_sleep_while_making_a_copy_stops_it() {
    let (_folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let dir = TempDir::new().unwrap();
    let destination = dir.path().join("Third.hoplodex");
    let inside = LockInside::new(&a.session, &a.machine, sleep);
    let _hook = link::testing::run_at(link::testing::Step::TempWritten, {
        let inside = inside.clone();
        move || inside.land()
    });

    let ended = linked::make_linked_copy(
        &a.session,
        &a.machine,
        a.id(),
        &passphrase(),
        MakeLinkedCopy { this_name: None, name: "Desk C".into(), destination: destination.clone() },
    );
    inside.finish();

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

/// Holds the operation slot as `kind` on a thread of its own until `close`
/// returns, letting go a moment after it is asked to stop.
fn holding(a: &Desk, kind: OperationKind, close: impl FnOnce()) {
    let operation = a.session.operations().begin(kind, None).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !operation.is_canceled() && !done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(200));
            drop(operation);
        });
        close();
        done.store(true, Ordering::SeqCst);
    });
}

/// Locks A, and sends a sleep from another thread with the send at the close
/// held where its unfinished file is written and not yet named.
fn sleep_during_the_send(a: &Desk) {
    let sleeper = Arc::new(Mutex::new(None));
    let _hook = link::testing::run_at(link::testing::Step::TempWritten, {
        let (session, machine) = (Arc::clone(&a.session), Arc::clone(&a.machine));
        let sleeper = Arc::clone(&sleeper);
        move || {
            let (theirs, their_machine) = (Arc::clone(&session), Arc::clone(&machine));
            *sleeper.lock().unwrap() =
                Some(std::thread::spawn(move || lifecycle::will_sleep(&theirs, &their_machine)));
            let start = std::time::Instant::now();
            // Set only after the send has been told to stop.
            while !session.closing_immediately() {
                assert!(start.elapsed() < Duration::from_secs(30), "the sleep never began");
                std::thread::yield_now();
            }
        }
    });

    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::LockedByUser).unwrap();

    sleeper.lock().unwrap().take().expect("the send never wrote its file").join().unwrap();
}

// 003 FR-037, 042 FR-011: a sleep during the send at a close stops it, nothing
// more is written, and the chooser says the changes were not sent.
#[test]
fn a_sleep_during_the_send_at_a_close_stops_it() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let before = sent(&folder);

    sleep_during_the_send(&a);

    assert_eq!(sent(&folder), before);
    assert_eq!(notices(&a, "changesNotSent"), 1);
    assert_eq!(notices(&a, "operationStopped"), 0);
}

// The same while a move of backups has the operation slot.
#[test]
fn a_sleep_stops_the_send_while_another_operation_runs() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let before = sent(&folder);

    holding(&a, OperationKind::MoveBackups, || sleep_during_the_send(&a));

    assert_eq!(sent(&folder), before);
    assert_eq!(notices(&a, "changesNotSent"), 1);
}

// 042 FR-011: a lock sends even while another operation has the slot.
#[test]
fn a_lock_sends_while_another_operation_runs() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    grow(&a);
    let before = sent(&folder);

    holding(&a, OperationKind::MoveBackups, || {
        lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::LockedByUser).unwrap();
    });

    assert!(sent(&folder).len() > before.len());
    assert_eq!(notices(&a, "changesNotSent"), 0);
}

/// B adds a record and sends it, for A's next cycle to find.
fn b_sends_a_record(a: &Desk, b: &Desk) {
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    b.session
        .write(b.id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Anvil", "New", "HC-1"), false, None)
        })
        .unwrap();
    linked::exchange(&b.session, &b.machine, Why::Now).unwrap();
    assert_eq!(records(a), 0);
}

fn records(desk: &Desk) -> i64 {
    desk.session
        .read(desk.id(), |conn| {
            conn.query_row("SELECT count(*) FROM firearms", [], |r| r.get(0))
                .map_err(CommandError::from_db)
        })
        .unwrap()
}

// 042 FR-007, SC-002: changes wait while a comparison's rows are on the screen,
// and are applied when it is discarded.
#[test]
fn changes_wait_while_a_comparison_is_held() {
    let (_folder, a, b) = comparing();
    b_sends_a_record(&a, &b);

    let cycle = linked::exchange(&a.session, &a.machine, Why::NewFile).unwrap();
    assert_eq!(cycle.result, Cycle::Deferred);
    assert_eq!(records(&a), 0, "nothing applied under the rows");

    linked::discard_other_copy(&a.session, a.id()).unwrap();
    assert_eq!(records(&a), 1);
}

// The same when a screen lock drops the comparison: the next listing reads again.
#[test]
fn changes_that_waited_apply_after_a_screen_lock_drops_the_comparison() {
    let (_folder, a, b) = comparing();
    b_sends_a_record(&a, &b);
    linked::exchange(&a.session, &a.machine, Why::NewFile).unwrap();

    lifecycle::screen_locked(&a.session, &a.machine);
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    a.clock.advance(jiff::SignedDuration::from_secs(60));
    lifecycle::exchange_tick(&a.session, &a.machine);

    assert_eq!(records(&a), 1);
}

// 041 FR-019: a choice apply holds back, pointing at something declined, isn't
// counted as taken, also when the listing that counts is stopped (here, fails)
// after the take is saved.
#[test]
fn a_change_held_back_is_not_counted_as_taken() {
    for counting_fails in [false, true] {
        held_back_is_not_counted(counting_fails);
    }
}

fn held_back_is_not_counted(counting_fails: bool) {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let id = a
        .session
        .write(a.id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Anvil", "Both", "HB-1"), false, None)
                .map(|created| created.id)
        })
        .unwrap();
    a.settle();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    b.settle();
    // A place only the other copy has, with the shared record moved into it.
    b.session
        .write(b.id(), |conn| {
            let safe = StorageLocationInput { name: "Safe".into(), notes: None };
            locations::create_storage_location(conn, &safe)?;
            conn.execute(
                "UPDATE firearms SET storage_location_id =
                     (SELECT id FROM storage_locations WHERE name = 'Safe')
                 WHERE serial_number = 'HB-1'",
                [],
            )
            .map_err(CommandError::from_db)
        })
        .unwrap();
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();

    let listed = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&listed);
    let counting = link::testing::run_at(link::Step::ListingRecord, move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let rows = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap();
    drop(counting);
    // One listing before anything is saved and the apply's own, then the one
    // that counts.
    let whole = listed.swap(0, Ordering::SeqCst);
    assert_eq!(rows.len(), 2, "{rows:?}");
    let choices = rows
        .iter()
        .map(|r| {
            let choice = if r.field_group == "added" { Choice::Mine } else { Choice::Theirs };
            (r.key.clone(), choice)
        })
        .collect();
    let count = Arc::clone(&listed);
    let counting = link::testing::run_at(link::Step::ListingRecord, move || {
        if count.fetch_add(1, Ordering::SeqCst) == 2 * whole && counting_fails {
            // Cleared with the hook's guard.
            std::mem::forget(link::testing::fail_at(link::Step::ListingRecord));
        }
    });
    let applied = linked::apply_other_copy(&a.session, &a.machine, a.id(), choices).unwrap();
    drop(counting);
    assert!(listed.load(Ordering::SeqCst) > 2 * whole, "the counting listing never ran");

    assert_eq!(applied.applied, 0);
    let place = a
        .session
        .read(a.id(), |conn| firearms::get_firearm(conn, id).map(|f| f.storage_location_id))
        .unwrap();
    assert_eq!(place, None);
}

// 042 SC-002: a choice made on rows that are out of date takes nothing; the rows
// are listed again, as they are now.
#[test]
fn taking_on_rows_that_changed_lists_them_again() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let id = a
        .session
        .write(a.id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Anvil", "Both", "SR-1"), false, None)
                .map(|created| created.id)
        })
        .unwrap();
    a.settle();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    b.settle();
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    assert!(
        linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap().is_empty()
    );

    let note = |text: &str| {
        a.session
            .write(a.id(), |conn| {
                conn.execute("UPDATE firearms SET notes = ?1 WHERE id = ?2", (text, id))
                    .map_err(CommandError::from_db)
            })
            .unwrap()
    };
    let notes =
        || a.session.read(a.id(), |conn| firearms::get_firearm(conn, id).map(|f| f.notes)).unwrap();
    // Takes theirs on every listed row, and returns the rows of a refusal.
    let take = |keys: &[String]| {
        let choices: BTreeMap<_, _> =
            keys.iter().map(|key| (key.clone(), Choice::Theirs)).collect();
        linked::apply_other_copy(&a.session, &a.machine, a.id(), choices)
    };
    let keys_of = |err: CommandError| -> Vec<String> {
        assert_eq!(err.code, "LINK_ROWS_CHANGED");
        err.details.unwrap()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["key"].as_str().unwrap().to_owned())
            .collect()
    };

    // A row that is new since the listing.
    note("edited once");
    let keys = keys_of(take(&[]).expect_err("a new difference"));
    assert_eq!(keys.len(), 1);
    // A row whose value changed since it was listed again.
    note("edited twice");
    let keys = keys_of(take(&keys).expect_err("another value"));
    assert_eq!(notes().as_deref(), Some("edited twice"), "nothing taken");

    take(&keys).unwrap();
    assert_ne!(notes().as_deref(), Some("edited twice"));
}

// 007 FR-014, 042 FR-011: the preview ends and the close is announced before the
// changes are written, so a slow folder holds up neither.
#[test]
fn a_lock_clears_the_preview_and_the_page_before_it_sends() {
    let (folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let firearm = preview_support::new_firearm(&a.session);
    let pdf = document_fixture("three-pages.pdf");
    let document = preview_support::add_document(&a.session, firearm, "receipt.pdf", &pdf);
    let shown = TestPreview::new();
    preview::open_preview(&a.session, a.id(), &shown.env, document).unwrap();
    let surface = shown.surfaces.only();
    let before = sent(&folder);
    let untouched = listing(folder.path());

    // Whether the preview was gone, and what the folder held, at the announcement.
    let announced = Arc::new(Mutex::new(None));
    {
        let (announced, path) = (Arc::clone(&announced), folder.path().to_owned());
        a.events.on_event(move |event, _| {
            if event == "session:closing" {
                *announced.lock().unwrap() = Some((surface.is_closed(), listing(&path)));
            }
        });
    }
    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::LockedByUser).unwrap();
    a.events.on_event(|_, _| {});

    let (closed, mut held) = announced.lock().unwrap().take().expect("announced");
    assert!(closed, "the preview is over");
    let mut untouched = untouched;
    held.sort();
    untouched.sort();
    assert_eq!(held, untouched, "nothing is written yet");
    assert!(sent(&folder).len() > before.len(), "the changes are sent afterwards");
}

// 003 FR-037 step 5, 042 FR-024: a close at a sleep waits for a stopped
// exchange to unwind, and says nothing of it.
#[test]
fn a_sleep_waits_for_the_stopped_exchange() {
    let (_folder, a, _b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    databases::update_lock_settings(
        &a.session,
        a.id(),
        &a.machine,
        &LockSettingsInput { idle_minutes: 5, on_screen_lock: false },
    )
    .unwrap();
    let operation = a.session.operations().begin(OperationKind::Exchange, None).unwrap();
    operation.set_stops_with_session();
    let unwound = AtomicBool::new(false);

    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !operation.is_canceled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(300));
            unwound.store(true, Ordering::SeqCst);
            drop(operation);
        });
        lifecycle::will_sleep(&a.session, &a.machine);
        assert!(unwound.load(Ordering::SeqCst), "the close was done before the exchange was");
    });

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
        .filter(|(name, _)| {
            ![
                "0014_record_numbers",
                "0015_linked_copies",
                "0016_remove_lock_settings",
                "0018_content_digests",
            ]
            .contains(name)
        })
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
        let names_in = |conn: &Connection| -> Vec<String> {
            conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        // The older layout still has the lock columns, which keep their defaults.
        let kept = names_in(&source);
        let columns: Vec<String> =
            names_in(&conn).into_iter().filter(|name| kept.contains(name)).collect();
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

// 042 FR-025, 003 FR-037: the check of the other file and its upgrade can't be
// interrupted, so a lock that comes before each stops the comparison there,
// before the next step makes anything keyed.
fn locked_after(step: link::testing::Step, then: link::testing::Step) -> CommandError {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    let (session, machine) = (a.session.clone(), a.machine.clone());
    let _lock = link::testing::run_at(step, move || lifecycle::screen_locked(&session, &machine));
    // Reaching the next step would fail with something else.
    let _reached = link::testing::fail_at(then);
    let err = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase())
        .expect_err("a lock stops the comparison");
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "no scratch copy is left");
    err
}

#[test]
fn a_lock_after_the_copy_stops_the_comparison_before_its_key_is_derived() {
    use link::testing::Step;
    let err = locked_after(Step::ComparisonCopied, Step::ComparisonChecked);
    assert_eq!(err.code, "LINK_CANCELED");
}

#[test]
fn a_lock_after_the_check_stops_the_comparison_before_its_upgrade() {
    use link::testing::Step;
    let err = locked_after(Step::ComparisonChecked, Step::ComparisonUpgraded);
    assert_eq!(err.code, "LINK_CANCELED");
}

/// B's closed file with rows for a check to work through, A holding nothing.
fn closed_copy_with_rows(a: &Desk, b: &Desk, fill: &str) {
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    lifecycle::open(&b.session, &b.machine, &b.path, &passphrase(), false).unwrap();
    b.session
        .write(b.id(), |conn| conn.execute_batch(fill).map_err(CommandError::from_db))
        .unwrap();
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
}

/// Whether `conn` is a comparison's scratch copy.
fn is_scratch(conn: &Connection) -> bool {
    conn.path().is_some_and(|path| path.contains(".compare-"))
}

/// Compares with a lock landing at `point` in the scratch copy. Returns how
/// often `end` was reached afterwards.
fn lock_while_comparing(older: bool, point: Point, end: Point, lock: Lock) -> usize {
    let (_folder, a, b) = comparing();
    closed_copy_with_rows(&a, &b, FILL);
    a.session
        .write(a.id(), |conn| {
            firearms::create_firearm(conn, &support::firearm("Anvil", "One", "A1"), false, None)
        })
        .unwrap();
    let before = collection_rows(&a.session);
    assert!(!before.is_empty(), "nothing to compare");
    let file = fingerprint(&b.path);
    let inside = LockInside::new(&a.session, &a.machine, lock);
    let reached = Arc::new(AtomicUsize::new(0));
    let steps: &[_] = if older { LONG_STEPS } else { &[] };
    let scope = testing::scope(a.dir.path())
        .extra_steps(steps)
        .at_point(point, {
            let inside = inside.clone();
            move |conn| {
                if is_scratch(conn) {
                    inside.land();
                }
            }
        })
        .at_point(end, {
            let reached = Arc::clone(&reached);
            move |conn| {
                if is_scratch(conn) {
                    reached.fetch_add(1, Ordering::SeqCst);
                }
            }
        });

    let compared = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase());
    inside.finish();
    drop(scope);

    compared.expect_err("the comparison went on past the lock");
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "a scratch copy is left");
    assert_eq!(fingerprint(&b.path), file, "the chosen file changed");
    assert!(!a.session.is_open(), "the lock left the collection open");
    lifecycle::open(&a.session, &a.machine, &a.path, &passphrase(), false).unwrap();
    assert_eq!(collection_rows(&a.session), before, "the collection changed");
    let err = linked::apply_other_copy(&a.session, &a.machine, a.id(), BTreeMap::new())
        .expect_err("nothing is held");
    assert_eq!(err.code, "LINK_COPY_UNREADABLE");
    reached.load(Ordering::SeqCst)
}

// 003 FR-037, 042 FR-025 (code scanning alert 159): a lock stops the database
// check of the other copy.
#[test]
fn a_lock_stops_the_check_of_a_comparison() {
    let ran_on = lock_while_comparing(false, Point::CheckingCopy, Point::CopyChecked, lock_now);
    assert_eq!(ran_on, 0, "the check ran to its end after the lock");
}

// 003 FR-037, 042 FR-025 (code scanning alert 159): a sleep stops the upgrade of
// an older copy, which never commits.
#[test]
fn a_sleep_stops_the_upgrade_of_a_compared_copy() {
    let ran_on = lock_while_comparing(true, Point::AfterStep(1), Point::BeforeCommit, sleep);
    assert_eq!(ran_on, 0, "the upgrade went on to commit after the lock");
}

// 003 FR-037 (#455): the close doesn't wait for the scratch copy to be overwritten.
#[test]
fn a_lock_does_not_wait_for_a_comparisons_scratch_copy_to_be_overwritten() {
    let (_folder, a, b) = comparing();
    closed_copy_with_rows(&a, &b, FILL);
    let inside = LockInside::new(&a.session, &a.machine, lock_now);
    let (release, held, hold) = held_deletes();
    let _scope = testing::scope(a.dir.path())
        .at_point(Point::CheckingCopy, {
            let inside = inside.clone();
            move |conn| {
                if is_scratch(conn) {
                    inside.land();
                }
            }
        })
        .before_scratch_delete(hold);

    std::thread::scope(|scope| {
        // Owned here, so a failed assertion releases the delete.
        let release = release;
        let comparing =
            scope.spawn(|| linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()));
        held.recv_timeout(Duration::from_secs(30)).expect("the scratch copy was never deleted");

        assert_no_open_file(".compare-");
        let took = inside.finish();
        assert!(took < Duration::from_secs(30), "the lock waited for the overwrite: {took:?}");
        assert!(!a.session.is_open(), "the collection is still open");
        assert!(
            !a.session.operations().is_running(),
            "the lock gave up waiting: the overwrite holds the stopped comparison"
        );
        assert!(!a.scratch().is_empty(), "the delete wasn't held");
        assert!(
            !a.session.wait_restore_drops(Duration::from_millis(100)),
            "a quit would not wait for the overwrite"
        );
        drop(release);
        comparing.join().unwrap().expect_err("the comparison went on past the lock");
    });

    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "the scratch copy is left");
}

// 042 FR-022 (#455): damage in the other copy's data is still refused.
#[test]
fn a_copy_with_damaged_data_is_refused_for_comparison() {
    let (_folder, a, b) = comparing();
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    damage_a_page(&b.path, &passphrase(), false);

    let err = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase())
        .expect_err("a damaged copy was compared");

    assert_eq!(err.code, "LINK_COPY_UNREADABLE");
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty());
}

/// Compares with a copy whose `fill` or `steps` keep one statement running, with
/// Lock now landing while it does. `end` is reached only if that statement ran to
/// its end.
fn lock_while_a_comparisons_statement_runs(
    fill: &str,
    steps: &'static [(&'static str, &'static str)],
    point: Point,
    end: Point,
) {
    let (_folder, a, b) = comparing();
    closed_copy_with_rows(&a, &b, fill);
    let inside = LockInside::new(&a.session, &a.machine, lock_now);
    let reached = Arc::new(AtomicUsize::new(0));
    let scope = testing::scope(a.dir.path())
        .extra_steps(steps)
        .at_point(point, {
            let inside = inside.clone();
            move |conn| {
                if is_scratch(conn) {
                    inside.land_in_statement(conn);
                }
            }
        })
        .at_point(end, {
            let reached = Arc::clone(&reached);
            move |conn| {
                if is_scratch(conn) {
                    reached.fetch_add(1, Ordering::SeqCst);
                }
            }
        });

    let compared = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase());
    inside.finish();
    drop(scope);

    compared.expect_err("the comparison went on past the lock");
    assert!(a.session.wait_restore_drops(Duration::from_secs(30)));
    assert!(a.scratch().is_empty(), "a scratch copy is left");
    assert_eq!(reached.load(Ordering::SeqCst), 0, "the statement ran to its end after the lock");
}

// 003 FR-037, 042 FR-025 (code scanning alert 159): a lock interrupts the running
// database check.
#[test]
fn a_lock_while_a_comparisons_check_runs_stops_it() {
    lock_while_a_comparisons_statement_runs(
        SLOW_CHECK_FILL,
        &[],
        Point::CheckingCopy,
        Point::CopyChecked,
    );
}

// 003 FR-037, 042 FR-025 (code scanning alert 159): a lock interrupts a running
// upgrade step.
#[test]
fn a_lock_while_a_comparisons_upgrade_step_runs_stops_it() {
    lock_while_a_comparisons_statement_runs(
        FILL,
        SLOW_STEPS,
        Point::AfterStep(1),
        Point::AfterStep(2),
    );
}
