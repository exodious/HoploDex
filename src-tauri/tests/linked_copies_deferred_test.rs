//! What stays listed and when a cycle retries: an unsettled conflict through a
//! cycle deferred by an open record form, settling when a save is refused too,
//! and a failing quiet-stretch cycle (042 FR-005, FR-007, FR-009, decision 4a). Real encrypted databases and
//! a real exchange folder; each "installation" has its own session and config.

use crate::import_db_sources_test::seed;
use crate::linked_copies_apply_lock_test::{keyed, on_statement};
use crate::linked_copies_support::Folder;
use crate::passphrase_dialog_test::{Scripted, ScriptedDialog};
use crate::support::{
    self, ManualClock, TEST_PASSPHRASE, TestEvents, passphrase, sample_png_bytes, test_session_at,
};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{
    Cycle, Line, MakeLinkedCopy, MakeLinkedCopyAsked, StripStatus, Why,
};
use hoplodex_lib::commands::photos::ops as photos;
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db::upgrade::testing::{self, Point};
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::firearm::FirearmInput;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::disk_space;
use hoplodex_lib::services::link::{self, Answer, Choice};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::{ByDocument, Reach};
use hoplodex_lib::session::grants::PickKind;
use hoplodex_lib::session::{Session, SessionId, lifecycle};
use rusqlite::ffi;
use tempfile::TempDir;

pub(crate) struct Desk {
    pub(crate) events: Arc<TestEvents>,
    _dir: TempDir,
    _config: TempDir,
    pub(crate) machine: Arc<MachineSettings>,
    pub(crate) session: Arc<Session>,
    pub(crate) path: PathBuf,
    pub(crate) clock: Arc<ManualClock>,
}

impl Desk {
    pub(crate) fn empty() -> Self {
        let config = TempDir::new().unwrap();
        let clock = ManualClock::at("2026-12-17T09:00:00+00:00");
        let (session, events) =
            test_session_at(&config.path().join("opened-documents"), clock.clone());
        let dir = TempDir::new().unwrap();
        Self {
            events,
            path: dir.path().join("Mine.hoplodex"),
            machine: Arc::new(MachineSettings::load(config.path()).unwrap()),
            session: Arc::new(session),
            _dir: dir,
            _config: config,
            clock,
        }
    }

    pub(crate) fn id(&self) -> hoplodex_lib::session::SessionId {
        self.session.current_id()
    }

    pub(crate) fn add(&self, model: &str, serial: &str) -> i64 {
        self.session
            .write(self.id(), |conn| {
                firearms::create_firearm(
                    conn,
                    &support::firearm("Marigold", model, serial),
                    false,
                    None,
                )
                .map(|created| created.id)
            })
            .unwrap()
    }

    pub(crate) fn id_of(&self, serial: &str) -> i64 {
        self.session
            .read(self.id(), |conn| {
                conn.query_row("SELECT id FROM firearms WHERE serial_number = ?1", [serial], |r| {
                    r.get(0)
                })
                .map_err(hoplodex_lib::commands::CommandError::from_db)
            })
            .unwrap()
    }

    pub(crate) fn set_notes(&self, id: i64, notes: &str) {
        self.session
            .write(self.id(), |conn| {
                let mut input = firearms::get_firearm(conn, id).map(|f| FirearmInput::from(&f))?;
                input.notes = Some(notes.into());
                firearms::update_firearm(conn, id, &input, false).map(|_| ())
            })
            .unwrap();
    }

    pub(crate) fn exchange(&self, why: Why) -> Cycle {
        linked::exchange(&self.session, &self.machine, why).unwrap().result
    }

    pub(crate) fn accept_all(&self) {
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
    }

    pub(crate) fn notes(&self, id: i64) -> Option<String> {
        self.session
            .read(self.id(), |conn| firearms::get_firearm(conn, id).map(|f| f.notes))
            .unwrap()
    }

    pub(crate) fn has_serial(&self, serial: &str) -> bool {
        self.session
            .read(self.id(), |conn| {
                conn.query_row(
                    "SELECT count(*) FROM firearms WHERE serial_number = ?1",
                    [serial],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(hoplodex_lib::commands::CommandError::from_db)
            })
            .unwrap()
            > 0
    }

    pub(crate) fn conflict_count(&self) -> usize {
        linked::get_link_state(&self.session, self.id()).unwrap().conflict_count
    }

    pub(crate) fn listed(&self) -> usize {
        linked::list_conflicts(&self.session, self.id()).unwrap().len()
    }
}

/// Two linked copies that have met: each accepted the other and nothing waits.
pub(crate) fn pair(folder: &Folder) -> (Desk, Desk) {
    pair_with(folder, |_| {})
}

/// [`pair`], with what `seed` puts in the collection before the copy is made.
pub(crate) fn pair_with(folder: &Folder, seed: impl FnOnce(&Desk)) -> (Desk, Desk) {
    let a = Desk::empty();
    lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
    a.session
        .write(a.id(), |conn| {
            support::answer_photo_storage(conn);
            Ok(())
        })
        .unwrap();
    linked::set_exchange_folder(&a.session, &a.machine, a.id(), folder.path()).unwrap();
    seed(&a);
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
    converge(&[&a, &b]);
    (a, b)
}

pub(crate) fn converge(desks: &[&Desk]) {
    for _ in 0..6 {
        for desk in desks {
            desk.accept_all();
            desk.exchange(Why::Now);
        }
    }
}

/// A record both copies hold, edited differently on each: one ordinary conflict.
fn conflicted(a: &Desk, b: &Desk, serial: &str) -> i64 {
    let shared = b.add("Anvil", serial);
    converge(&[a, b]);
    a.set_notes(a.id_of(serial), "from A");
    b.set_notes(shared, "from B");
    b.exchange(Why::Now);
    a.id_of(serial)
}

#[test]
fn a_deferred_cycle_keeps_the_unsettled_conflicts() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, "DF-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    assert_eq!((a.conflict_count(), a.listed()), (1, 1));

    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    assert_eq!(a.exchange(Why::NewFile), Cycle::Deferred);

    assert_eq!(a.conflict_count(), 1, "the banner stays while a form is open");
    assert_eq!(a.listed(), 1, "the conflict is still there to settle");
}

#[test]
fn a_refused_save_found_on_settling_keeps_the_ordinary_conflicts() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "RS-1");
    // The same make, model and serial number added on both: the save rules
    // refuse the second (041 FR-018). Only the ordinary conflict shows first.
    a.add("Twin", "DUP-1");
    b.add("Twin", "DUP-1");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(rows.len(), 1);
    let ordinary = rows[0].key.clone();

    let first = BTreeMap::from([(ordinary.clone(), Choice::Theirs)]);
    let outcome = linked::settle_conflicts(&a.session, &a.machine, a.id(), first).unwrap();
    assert_eq!(outcome.result, Cycle::Conflicts, "the rules refuse the twin");
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert_eq!(rows.len(), 2, "the ordinary conflict is still asked: {rows:?}");
    let refused = rows.iter().find(|r| r.refusal.is_some()).expect("the refused save").key.clone();

    let second = BTreeMap::from([(ordinary, Choice::Theirs), (refused, Choice::Mine)]);
    linked::settle_conflicts(&a.session, &a.machine, a.id(), second).unwrap();

    assert_eq!(a.conflict_count(), 0);
    assert_eq!(a.notes(mine).as_deref(), Some("from B"));
    assert!(a.has_serial("DUP-1"));
}

#[test]
fn a_failing_quiet_stretch_cycle_waits_another_stretch() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let tick = || lifecycle::exchange_tick(&a.session, &a.machine);
    a.add("Anvil", "QS-1");
    a.clock.advance(jiff::SignedDuration::from_secs(5 * 60));

    // A folder that is gone fails the cycle on every OS; a read-only one doesn't on Windows.
    let away = folder.path().with_extension("away");
    std::fs::rename(folder.path(), &away).unwrap();
    tick();
    std::fs::rename(&away, folder.path()).unwrap();

    let before = std::fs::read_dir(folder.path()).unwrap().count();
    tick();
    assert_eq!(
        std::fs::read_dir(folder.path()).unwrap().count(),
        before,
        "the next attempt waits another quiet stretch"
    );
    a.clock.advance(jiff::SignedDuration::from_secs(5 * 60));
    tick();
    assert!(std::fs::read_dir(folder.path()).unwrap().count() > before);
}

#[test]
fn settling_waits_for_an_open_record_form() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "FO-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();
    let choices = BTreeMap::from([(key, Choice::Theirs)]);

    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    let err = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices.clone())
        .expect_err("an explicit Settle doesn't override a form that is open (042 FR-007)");
    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "nothing applied");
    assert_eq!((a.conflict_count(), a.listed()), (1, 1), "nothing lost");

    linked::set_record_form_open(&a.session, &a.machine, a.id(), false).unwrap();
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();
    assert_eq!(a.notes(mine).as_deref(), Some("from B"));
    assert_eq!(a.conflict_count(), 0);
}

#[test]
fn unlinking_leaves_the_open_form_flag_alone() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    linked::unlink_collection(&a.session, &a.machine, a.id(), false).unwrap();

    // The form is still open, so the refusal still comes before anything else.
    let err = linked::apply_other_copy(&a.session, &a.machine, a.id(), BTreeMap::new())
        .expect_err("a form is open");
    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
}

/// A file at another copy's name that isn't a changes file, or declares a header
/// as long as one may be, which a reader reads in full before it finds out.
fn plant(folder: &Folder, copy: &str, number: u64, heavy: bool) {
    let path = folder.path().join(format!("{copy}-{number}.hoplodex-changes"));
    let mut bytes = Vec::new();
    if heavy {
        bytes.extend(b"HOPLOCHG");
        bytes.extend(1u16.to_be_bytes());
        bytes.extend((16u32 * 1024 * 1024).to_be_bytes());
    } else {
        bytes.extend(b"junk");
    }
    std::fs::write(&path, bytes).unwrap();
    if heavy {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_len(14 + 64 + 16 * 1024 * 1024)
            .unwrap();
    }
}

fn peer_of(a: &Desk) -> String {
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    state.copies.into_iter().find(|c| !c.is_this_copy).expect("the other copy").id
}

// 042 FR-027: the refused list is the first 100 files and a count; anyone who
// can reach the folder can plant names.
#[test]
fn only_the_first_hundred_refused_files_are_listed_and_the_rest_counted() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let peer = peer_of(&a);
    for n in 0..300 {
        plant(&folder, &peer, 1_000 + n, false);
    }
    // A scan reads a writer's next 64 files; what it read is remembered, so the
    // next cycles go on from there.
    for _ in 0..6 {
        a.exchange(Why::Now);
    }
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    assert_eq!(state.refused.len(), 100);
    assert!(state.refused_more > 0, "{} more", state.refused_more);
}

// 042 FR-027: past the bytes a scan reads, the rest is said once, not read.
#[test]
fn a_folder_with_more_than_a_scan_reads_says_so() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let peer = peer_of(&a);
    for n in 0..8 {
        plant(&folder, &peer, 1_000 + n, true);
    }
    a.exchange(Why::Now);
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    assert!(state.problems.iter().any(|p| p.kind == "tooMany"), "{:?}", state.problems);
}

// A watched cycle reads a copy's own files for two purposes: the read drops
// them, the header scan keeps them. Tidying (041 FR-040) must go on deleting
// this copy's own file once every copy has applied it, as it does unwatched
// (042 FR-027).
#[test]
fn a_cycle_still_tidies_its_own_file_once_every_copy_has_applied_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let before = folder.files();
    a.add("Anvil", "TY-1");
    a.exchange(Why::Now);
    let written: Vec<String> = folder.files().difference(&before).cloned().collect();
    assert!(!written.is_empty(), "the change reached the folder");

    converge(&[&a, &b]);

    let left: Vec<&String> = written.iter().filter(|n| folder.files().contains(*n)).collect();
    assert!(left.is_empty(), "every copy has applied it, so it is deleted: {left:?}");
}

// 042 FR-005, decision 4a: settling keeps listing the files a cycle refused
// and the problems it found, not only the conflicts it was asked about.
#[test]
fn settling_keeps_the_refused_files_listed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "ST-1");
    plant(&folder, &peer_of(&a), 1_000, false);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    assert_eq!(state.refused.len(), 1, "a planted file is listed as refused");
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    let choices = BTreeMap::from([(rows[0].key.clone(), Choice::Theirs)]);

    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(a.conflict_count(), 0);
    assert_eq!(a.notes(mine).as_deref(), Some("from B"));
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    assert_eq!(state.refused.len(), 1, "the refused file is still listed after settling");
}

// 042 FR-027: tidying, re-keying and pruning act on what the folder holds, so a
// write from a folder that was read only in part is refused, whoever asks:
// the cycle, or a command the person started, which is bounded too.
#[test]
fn a_write_from_part_of_a_folder_is_refused_and_a_cycle_says_so() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let peer = peer_of(&a);
    for n in 0..8 {
        plant(&folder, &peer, 1_000 + n, true);
    }
    let err = a
        .session
        .write(a.id(), |conn| hoplodex_lib::services::link::write(conn, folder.path()))
        .expect_err("a write from part of the folder");
    assert_eq!(err.code, "LINK_TOO_MANY_FILES");

    a.exchange(Why::Now);
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    assert!(state.problems.iter().any(|p| p.kind == "tooMany"), "{:?}", state.problems);
}

// 042 FR-027: a folder read only in part is said once as one problem, also when
// settling finds it in the comparison and the write after the apply refuses.
#[test]
fn settling_says_too_many_files_once() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "TM-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let peer = peer_of(&a);
    for n in 0..8 {
        plant(&folder, &peer, 1_000 + n, true);
    }
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    let choices = BTreeMap::from([(rows[0].key.clone(), Choice::Theirs)]);

    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(a.notes(mine).as_deref(), Some("from B"));
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    let said = state.problems.iter().filter(|p| p.kind == "tooMany").count();
    assert_eq!(said, 1, "{:?}", state.problems);
}

// 042 FR-005: a choice made against rows that have changed since they were
// listed applies nothing; the rows are asked again with their new values.
#[test]
fn settling_rows_that_changed_since_they_were_listed_asks_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "ST-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();
    b.set_notes(b.id_of("ST-1"), "from B again");
    b.exchange(Why::Now);
    a.exchange(Why::Now);

    let choices = BTreeMap::from([(key, Choice::Theirs)]);
    let outcome = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert_eq!(outcome.result, Cycle::Conflicts);
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "nothing applied");
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    assert!(rows[0].theirs.as_deref().is_some_and(|v| v.contains("again")), "{rows:?}");
    assert!(rows[0].refusal.is_none());
}

// 042 FR-010: keeping mine takes nothing, so there is no "what changed" list.
#[test]
fn keeping_mine_on_every_conflict_lists_nothing_changed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, "KM-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();

    let choices = BTreeMap::from([(key, Choice::Mine)]);
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();

    assert!(linked::take_changes_summary(&a.session, a.id()).unwrap().is_none());
}

// 042 FR-004: when the read at the open reads nothing, the next listing runs a
// cycle rather than taking what waits as already seen.
#[test]
fn a_read_lost_at_the_open_is_made_up_at_the_next_listing() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    lifecycle::close_normal(&a.session, a.id(), &a.machine, CloseReason::Quit).unwrap();
    b.add("Anvil", "LR-1");
    b.exchange(Why::Now);

    let away = folder.path().with_extension("away");
    std::fs::rename(folder.path(), &away).unwrap();
    lifecycle::open(&a.session, &a.machine, &a.path, &passphrase(), false).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while linked::get_link_state(&a.session, a.id()).unwrap().last_exchange_at.is_none() {
        assert!(Instant::now() < deadline, "the read at the open never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::rename(&away, folder.path()).unwrap();
    a.clock.advance(jiff::SignedDuration::from_secs(60));
    lifecycle::exchange_tick(&a.session, &a.machine);

    assert!(a.has_serial("LR-1"));
}

// 042 FR-002: a folder that can be written in is accepted, whatever its
// read-only attribute says (Windows marks writable folders with it).
#[test]
fn an_exchange_folder_is_judged_by_whether_it_can_be_written_in() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let other = TempDir::new().unwrap();
    let original = std::fs::metadata(other.path()).unwrap().permissions();
    let mut marked = original.clone();
    marked.set_readonly(true);
    std::fs::set_permissions(other.path(), marked).unwrap();
    let probe = other.path().join("probe");
    let writable = std::fs::write(&probe, b"x").is_ok();
    if writable {
        std::fs::remove_file(&probe).unwrap();
    }

    let accepted =
        linked::set_exchange_folder(&a.session, &a.machine, a.id(), other.path()).is_ok();
    std::fs::set_permissions(other.path(), original).unwrap();

    assert_eq!(accepted, writable);
    linked::set_exchange_folder(&a.session, &a.machine, a.id(), other.path()).unwrap();
    assert!(
        std::fs::read_dir(other.path()).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("probe")),
        "the probe file is gone"
    );
}

/// Opens a record form in `desk` from another thread the first time the exchange
/// folder is read on this one, when the space for a working copy is asked for.
fn open_a_form_during_the_read(
    desk: &Desk,
) -> (disk_space::testing::FakeSpaceGuard, Arc<AtomicBool>) {
    let (session, machine, id) = (Arc::clone(&desk.session), Arc::clone(&desk.machine), desk.id());
    let opened = Arc::new(AtomicBool::new(false));
    let seam = Arc::clone(&opened);
    let guard = disk_space::testing::fake_available_space(move |_| {
        if !seam.swap(true, Ordering::SeqCst) {
            let (session, machine) = (Arc::clone(&session), Arc::clone(&machine));
            let (reported, report) = mpsc::channel();
            std::thread::spawn(move || {
                linked::set_record_form_open(&session, &machine, id, true).unwrap();
                let _ = reported.send(());
            });
            // A report that waits for the cycle never arrives in time.
            let _ = report.recv_timeout(Duration::from_secs(5));
        }
        None
    });
    (guard, opened)
}

// 042 FR-007: a form opened while a cycle reads the folder still defers the apply.
#[test]
fn a_form_opened_while_the_folder_is_read_defers_the_apply() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "MC-1");
    b.exchange(Why::Now);

    let (_seam, opened) = open_a_form_during_the_read(&a);
    assert_eq!(a.exchange(Why::NewFile), Cycle::Deferred);

    assert!(opened.load(Ordering::SeqCst), "the form was opened during the read");
    assert!(!a.has_serial("MC-1"), "nothing applied");
}

// 042 FR-004, FR-007: what a deferred cycle put off is tried again at the next
// listing, though no new file has arrived.
#[test]
fn a_deferred_cycle_is_tried_again_at_the_next_listing() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "RT-1");
    b.exchange(Why::Now);
    let tick = || lifecycle::exchange_tick(&a.session, &a.machine).map(|o| o.result);
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    assert_eq!(a.exchange(Why::NewFile), Cycle::Deferred);

    assert_eq!(tick(), None, "listings stay a minute apart");
    a.clock.advance(jiff::SignedDuration::from_secs(60));
    assert_eq!(tick(), Some(Cycle::Deferred));
}

// The same when the deferred cycle's own write can't reach the folder. Unix
// only: Windows won't rename a folder while a file in it is being read.
#[cfg(unix)]
#[test]
fn a_deferred_cycle_whose_write_fails_is_tried_again() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    b.add("Anvil", "WF-1");
    b.exchange(Why::Now);
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    a.add("Anvil", "WF-2");

    let away = folder.path().with_extension("away");
    let (from, to) = (folder.path().to_owned(), away.clone());
    let seam = disk_space::testing::fake_available_space(move |_| {
        let _ = std::fs::rename(&from, &to);
        None
    });
    assert_eq!(a.exchange(Why::NewFile), Cycle::FolderUnreachable);
    drop(seam);
    std::fs::rename(&away, folder.path()).unwrap();
    a.clock.advance(jiff::SignedDuration::from_secs(60));

    let ran = lifecycle::exchange_tick(&a.session, &a.machine).map(|o| o.result);
    assert_eq!(ran, Some(Cycle::Deferred));
}

// 042 FR-007: the same for an explicit Settle.
#[test]
fn a_form_opened_while_settling_reads_refuses_the_apply() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let mine = conflicted(&a, &b, "MS-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let key = linked::list_conflicts(&a.session, a.id()).unwrap()[0].key.clone();

    let (_seam, opened) = open_a_form_during_the_read(&a);
    let choices = BTreeMap::from([(key, Choice::Theirs)]);
    let err = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices)
        .expect_err("a form is open");

    assert!(opened.load(Ordering::SeqCst), "the form was opened during the read");
    assert_eq!(err.code, "OPERATION_IN_PROGRESS");
    assert_eq!(a.notes(mine).as_deref(), Some("from A"), "nothing applied");
}

// 042 FR-005: a refused save that was listed stays listed when another is found.
#[test]
fn settling_keeps_the_refused_saves_already_listed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, "KR-1");
    let add_on_both = |serial: &str| {
        a.add("Twin", serial);
        b.add("Twin", serial);
        b.exchange(Why::Now);
    };
    let refused = || -> Vec<String> {
        let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
        rows.iter().filter(|r| r.refusal.is_some()).map(|r| r.key.clone()).collect()
    };
    let settle = || {
        let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
        let choices = rows
            .iter()
            .map(|r| {
                let choice = if r.refusal.is_some() { Choice::Mine } else { Choice::Theirs };
                (r.key.clone(), choice)
            })
            .collect();
        linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap().result
    };
    add_on_both("DUP-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    assert_eq!(settle(), Cycle::Conflicts, "the rules refuse the twin");
    let first = refused();
    assert_eq!(first.len(), 1);

    add_on_both("DUP-2");
    assert_eq!(settle(), Cycle::Conflicts, "and the second twin");
    let both = refused();
    assert_eq!(both.len(), 2, "{both:?}");
    assert!(both.contains(&first[0]));

    assert_eq!(settle(), Cycle::Applied);
}

// 042 FR-004: a form that held nothing back writes nothing when it closes.
#[test]
fn closing_a_form_that_deferred_nothing_writes_nothing() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let files = || std::fs::read_dir(folder.path()).unwrap().count();
    let before = files();
    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    a.add("Anvil", "NW-1");

    let ran = linked::set_record_form_open(&a.session, &a.machine, a.id(), false).unwrap();

    assert_eq!(ran.map(|o| o.result), None);
    assert_eq!(files(), before, "the save waits for the quiet stretch");
}

// 042 FR-004: a folder that lists but can't be written is tried after the quiet
// stretch, not at every listing.
#[cfg(unix)]
#[test]
fn an_unwritable_folder_waits_for_the_quiet_stretch() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "UW-1");
    let mode = |mode| {
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(mode)).unwrap()
    };
    mode(0o500);
    let failed = a.exchange(Why::Now);
    a.clock.advance(jiff::SignedDuration::from_secs(60));
    let ran = lifecycle::exchange_tick(&a.session, &a.machine).map(|o| o.result);
    mode(0o700);

    assert_eq!(failed, Cycle::FolderUnreachable);
    assert_eq!(ran, None);
}

/// Until the guard is dropped, the exchange folder has no room left.
fn no_room_in(folder: &Folder) -> disk_space::testing::FakeSpaceGuard {
    let full = folder.path().to_owned();
    disk_space::testing::fake_available_space(move |dir| (dir == full).then_some(0))
}

// 042 FR-005: a conflict found is said though this copy's file has no room, and
// the same cycle doesn't run again at every listing.
#[test]
fn a_conflict_is_said_when_the_folder_has_no_room() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, "FF-1");
    let _full = no_room_in(&folder);
    let status = || linked::get_link_state(&a.session, a.id()).unwrap().status;

    assert_eq!(a.exchange(Why::Now), Cycle::FolderUnreachable);
    assert_eq!((a.conflict_count(), a.listed()), (1, 1));
    assert_eq!(status(), StripStatus::Conflicts);
    a.clock.advance(jiff::SignedDuration::from_secs(60));
    assert!(lifecycle::exchange_tick(&a.session, &a.machine).is_none());

    linked::set_record_form_open(&a.session, &a.machine, a.id(), true).unwrap();
    assert_eq!(a.exchange(Why::Now), Cycle::FolderUnreachable, "the same when deferred");
    assert_eq!(a.conflict_count(), 1);
}

#[test]
fn a_full_folder_is_said_when_there_is_nothing_to_apply() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    a.add("Anvil", "FN-1");
    let _full = no_room_in(&folder);

    assert_eq!(a.exchange(Why::Now), Cycle::FolderUnreachable);
    let status = linked::get_link_state(&a.session, a.id()).unwrap().status;
    assert_eq!(status, StripStatus::FolderUnreachable);
}

#[cfg(unix)]
#[test]
fn a_conflict_is_said_when_the_folder_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    conflicted(&a, &b, "UC-1");
    let mode = |mode| {
        std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(mode)).unwrap()
    };
    mode(0o500);
    let ran = a.exchange(Why::Now);
    mode(0o700);

    assert_eq!(ran, Cycle::FolderUnreachable);
    assert_eq!((a.conflict_count(), a.listed()), (1, 1));
}

// 042 FR-013, FR-017: a refused name or folder comes back on the field *Make a
// linked copy* has for it, before any passphrase is asked.
#[test]
fn a_refused_name_or_folder_names_the_forms_field() {
    let folder = Folder::new();
    let (a, _b) = pair(&folder);
    let other = TempDir::new().unwrap();
    let refused = |name: &str, reach: &Reach| {
        let token =
            a.session.hold_pick(a.id(), PickKind::CopyFolder, other.path().to_owned()).unwrap();
        let input = MakeLinkedCopyAsked {
            this_name: None,
            new_name: name.to_owned(),
            destination_token: token,
        };
        let dialog = ScriptedDialog(Scripted::answering([]));
        let err =
            linked::make_linked_copy_asked(&a.session, &a.machine, &dialog, reach, a.id(), input)
                .expect_err("refused");
        err.field_errors.unwrap().into_keys().collect::<Vec<_>>()
    };

    assert_eq!(refused("Safe: cabin", &Reach::Unconfined), ["newName"]);
    let nowhere =
        Reach::flatpak(Vec::new(), Vec::new(), Arc::new(ByDocument(|_: &str, _: &Path| None)));
    assert_eq!(refused("Study laptop", &nowhere), ["destination"]);
}

// 042 FR-008: a conflict names its field group as the rest of the app does (031).
#[test]
fn a_conflict_names_its_field_group_as_the_app_does() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let theirs = b.add("Anvil", "GL-1");
    converge(&[&a, &b]);
    let change = |desk: &Desk, id: i64, value: i64, day: &str, serial: &str| {
        desk.session
            .write(desk.id(), |conn| {
                conn.execute(
                    "UPDATE firearms SET estimated_value = ?1, value_updated_on = ?2,
                         verified_on = ?2, serial_number = ?3 WHERE id = ?4",
                    (value, day, serial, id),
                )
                .map_err(hoplodex_lib::commands::CommandError::from_db)
            })
            .unwrap();
    };
    change(&a, a.id_of("GL-1"), 62_000, "2026-12-01", "GL-1A");
    change(&b, theirs, 65_000, "2026-12-02", "GL-1B");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);

    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    let mut labels: Vec<&str> = rows.iter().map(|r| r.group_label.as_str()).collect();
    labels.sort_unstable();
    assert_eq!(labels, ["Estimated value", "Last verified", "Serial number"]);
}

// 042 FR-014: a file picked with "Open a database file…" is still the person's
// pick after it moved here, for the open that follows.
#[test]
fn a_picked_copy_moved_here_then_opens() {
    let folder = Folder::new();
    let (_a, b) = pair(&folder);
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    let here = Desk::empty();
    std::fs::copy(&b.path, &here.path).unwrap();
    here.session.hold_pick(SessionId::NONE, PickKind::DatabaseFile, here.path.clone()).unwrap();
    let path = here.path.to_string_lossy().into_owned();
    let dialog = ScriptedDialog(Scripted::answering([Some((TEST_PASSPHRASE, None))]));

    linked::move_linked_copy_here_asked(&here.session, &here.machine, &dialog, &path).unwrap();

    here.session
        .take_pick_at(SessionId::NONE, PickKind::DatabaseFile, &here.path)
        .expect("the pick the following open takes");
}

/// A full exchange folder, on this thread, until the guard is dropped.
fn full(folder: &Folder) -> disk_space::testing::FakeSpaceGuard {
    let short = folder.path().to_owned();
    disk_space::testing::fake_available_space(move |dir| (dir == short).then_some(0))
}

// 042 FR-003, FR-010: what was applied is told and listed even though the write
// after it failed, and the write is made later.
#[test]
fn a_write_that_fails_after_an_apply_still_tells_what_changed() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    a.add("Model 1", "SN-1");
    a.exchange(Why::Now);
    let told = b.events.payloads("collection:changed").len();

    let space = full(&folder);
    assert_eq!(b.exchange(Why::Now), Cycle::FolderUnreachable);
    drop(space);

    assert!(b.has_serial("SN-1"));
    assert_eq!(b.events.payloads("collection:changed").len(), told + 1);
    assert!(linked::take_changes_summary(&b.session, b.id()).unwrap().is_some());
    assert_ne!(b.exchange(Why::Now), Cycle::FolderUnreachable);
}

// 042 FR-005: the same for a settle, whose choices are then no longer asked.
#[test]
fn a_write_that_fails_after_a_settle_keeps_the_settle() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let id = conflicted(&a, &b, "SN-1");
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let choices: BTreeMap<String, Choice> = linked::list_conflicts(&a.session, a.id())
        .unwrap()
        .into_iter()
        .map(|row| (row.key, Choice::Theirs))
        .collect();

    let space = full(&folder);
    let outcome = linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();
    drop(space);

    assert_eq!(outcome.result, Cycle::FolderUnreachable);
    assert_eq!(a.notes(id).as_deref(), Some("from B"));
    assert_eq!(a.conflict_count(), 0);
    assert!(linked::take_changes_summary(&a.session, a.id()).unwrap().is_some());
}

// -- 042 FR-008: what the rows and "What changed" say ----------------------------

fn add_document(desk: &Desk, firearm: i64) {
    desk.session
        .write(desk.id(), |conn| {
            documents::add_document(
                conn,
                RecordRef::Firearm(firearm),
                b"%PDF-1.4\n%%EOF\n",
                "receipt.pdf",
            )
            .map(drop)
        })
        .unwrap();
}

fn add_photo(desk: &Desk, firearm: i64, name: &str) -> i64 {
    desk.session
        .write(desk.id(), |conn| {
            photos::add_photo(conn, RecordRef::Firearm(firearm), &sample_png_bytes(), name)
                .map(|added| added.id)
        })
        .unwrap()
}

fn set_main_photo(desk: &Desk, firearm: i64, photo: i64) {
    desk.session
        .write(desk.id(), |conn| {
            photos::set_thumbnail_photo(conn, RecordRef::Firearm(firearm), photo).map(drop)
        })
        .unwrap();
}

#[test]
fn deleted_here_with_only_a_document_added_there_says_so() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let gone = a.add("Anvil", "DOC-1");
    converge(&[&a, &b]);
    a.session.write(a.id(), |conn| firearms::delete_firearm(conn, gone, true).map(drop)).unwrap();
    add_document(&b, gone);

    b.exchange(Why::Now);
    a.exchange(Why::Now);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();

    assert_eq!(rows[0].theirs.as_deref(), Some("Changed there (document added)"));
}

#[test]
fn users_of_a_deleted_location_are_named_from_every_waiting_file() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shed = a
        .session
        .write(a.id(), |conn| {
            let input = StorageLocationInput { name: "Shed".into(), notes: None };
            locations::create_storage_location(conn, &input).map(|made| made.id)
        })
        .unwrap();
    converge(&[&a, &b]);
    a.session
        .write(a.id(), |conn| locations::delete_storage_location(conn, shed, None).map(drop))
        .unwrap();
    for serial in ["USE-1", "USE-2"] {
        let added = b.add("Anvil", serial);
        b.session
            .write(b.id(), |conn| {
                let record = [RecordRef::Firearm(added)];
                locations::move_to_storage_location(conn, &record, Some(shed)).map(drop)
            })
            .unwrap();
        b.exchange(Why::Now);
    }

    a.exchange(Why::Now);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();

    let said = rows.iter().find(|r| r.kind == "location").unwrap().theirs.clone().unwrap();
    for name in ["Marigold Anvil \u{b7} USE-1", "Marigold Anvil \u{b7} USE-2"] {
        assert!(said.contains(&format!("{name} now uses it")), "{said:?}");
    }
}

#[test]
fn a_deleted_location_does_not_name_records_that_already_used_it() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shed = a
        .session
        .write(a.id(), |conn| {
            let input = StorageLocationInput { name: "Shed".into(), notes: None };
            locations::create_storage_location(conn, &input).map(|made| made.id)
        })
        .unwrap();
    let edited = a.add("Anvil", "OLD-USE-1");
    let documented = a.add("Anvil", "OLD-USE-2");
    a.session
        .write(a.id(), |conn| {
            let records = [RecordRef::Firearm(edited), RecordRef::Firearm(documented)];
            locations::move_to_storage_location(conn, &records, Some(shed)).map(drop)
        })
        .unwrap();
    converge(&[&a, &b]);
    a.session
        .write(a.id(), |conn| {
            firearms::delete_firearm(conn, edited, true)?;
            firearms::delete_firearm(conn, documented, true)?;
            locations::delete_storage_location(conn, shed, None).map(drop)
        })
        .unwrap();
    b.session
        .write(b.id(), |conn| {
            let mut input = firearms::get_firearm(conn, edited).map(|f| FirearmInput::from(&f))?;
            input.notes = Some("still here".into());
            firearms::update_firearm(conn, edited, &input, false).map(drop)
        })
        .unwrap();
    add_document(&b, documented);

    b.exchange(Why::Now);
    a.exchange(Why::Now);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();

    let row = rows.iter().find(|r| r.kind == "location").unwrap();
    assert_eq!(row.theirs.as_deref(), Some("In the collection"));
}

#[test]
fn a_main_photo_added_in_an_earlier_waiting_file_is_named() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = a.add("Anvil", "MAIN-1");
    add_photo(&a, shared, "front.png");
    let left = add_photo(&a, shared, "left.png");
    converge(&[&a, &b]);
    set_main_photo(&a, shared, left);
    let right = add_photo(&b, shared, "right.png");
    b.exchange(Why::Now);
    set_main_photo(&b, shared, right);
    b.exchange(Why::Now);

    a.exchange(Why::Now);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();

    let row = rows.iter().find(|r| r.field_group == "mainPhoto").unwrap();
    assert_eq!(row.theirs.as_deref(), Some("right.png"));
}

#[test]
fn what_changed_keeps_one_line_for_a_record_renamed_and_given_a_document() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let shared = a.add("Anvil", "OLD-1");
    converge(&[&a, &b]);
    linked::take_changes_summary(&a.session, a.id()).unwrap();
    b.session
        .write(b.id(), |conn| {
            let input = support::firearm("Marigold", "Anvil", "NEW-1");
            firearms::update_firearm(conn, shared, &input, false).map(drop)
        })
        .unwrap();
    add_document(&b, shared);

    b.exchange(Why::Now);
    a.exchange(Why::Now);
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary");

    assert_eq!(summary.changed.len(), 1, "{:?}", summary.changed);
}

// 042 FR-010, research.md §8: a changed record is named as it is after the
// apply, a deleted one as it was.
#[test]
fn what_changed_names_changed_records_as_they_are_now() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let corrected = a.add("Anvil", "OLD-9");
    a.add("Anvil", "GONE-1");
    a.session
        .write(a.id(), |conn| {
            let mut input = support::firearm("Marigold", "Anvil", "");
            input.serial_number = None;
            input.no_serial_attested = true;
            firearms::create_firearm(conn, &input, false, None).map(drop)
        })
        .unwrap();
    converge(&[&a, &b]);
    linked::take_changes_summary(&a.session, a.id()).unwrap();
    let rename = |desk: &Desk, id: i64, serial: &str| {
        let input = support::firearm("Marigold", "Anvil", serial);
        desk.session
            .write(desk.id(), |conn| firearms::update_firearm(conn, id, &input, false).map(drop))
            .unwrap();
    };
    // Row numbers are each copy's own.
    let (corrected_there, gone) = (b.id_of("OLD-9"), b.id_of("GONE-1"));
    let unnumbered_there: i64 = b
        .session
        .read(b.id(), |conn| {
            conn.query_row("SELECT id FROM firearms WHERE serial_number IS NULL", [], |r| r.get(0))
                .map_err(hoplodex_lib::commands::CommandError::from_db)
        })
        .unwrap();
    rename(&b, corrected_there, "NEW-9");
    rename(&b, unnumbered_there, "ADDED-1");
    b.session.write(b.id(), |conn| firearms::delete_firearm(conn, gone, true).map(drop)).unwrap();

    b.exchange(Why::Now);
    a.exchange(Why::Now);
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary");

    let labels =
        |lines: &[Line]| -> Vec<String> { lines.iter().map(|line| line.label.clone()).collect() };
    assert_eq!(labels(&summary.changed), ["Marigold Anvil · ADDED-1", "Marigold Anvil · NEW-9"]);
    assert_eq!(labels(&summary.deleted), ["Marigold Anvil · GONE-1"]);

    // The same after settling a conflict.
    linked::dismiss_changes_summary(&a.session, a.id()).unwrap();
    a.set_notes(corrected, "mine");
    b.set_notes(corrected_there, "theirs");
    rename(&b, corrected_there, "NEWER-9");
    b.exchange(Why::Now);
    assert_eq!(a.exchange(Why::Now), Cycle::Conflicts);
    let rows = linked::list_conflicts(&a.session, a.id()).unwrap();
    let choices = rows.iter().map(|row| (row.key.clone(), Choice::Theirs)).collect();
    linked::settle_conflicts(&a.session, &a.machine, a.id(), choices).unwrap();
    let summary = linked::take_changes_summary(&a.session, a.id()).unwrap().expect("a summary");

    assert_eq!(labels(&summary.changed), ["Marigold Anvil · NEWER-9"]);
}

// 003 FR-037: the exit that follows a quit would abandon a delete left to
// another thread, so the making thread overwrites the stopped copy itself.
#[test]
fn a_quit_overwrites_the_stopped_linked_copy_on_the_making_thread() {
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
    let out = TempDir::new().unwrap();
    let destination = out.path().join("Desk C.hoplodex");

    let (quitting, quit) = mpsc::channel();
    let (deleting, deleted_on) = mpsc::channel();
    let (session, machine) = (a.session.clone(), a.machine.clone());
    let _hooks = testing::scope(out.path())
        .at_point(Point::CheckingCopy, move |_| {
            let (session, machine) = (session.clone(), machine.clone());
            let operations = session.clone();
            let thread = std::thread::spawn(move || lifecycle::quit(&session, &machine));
            quitting.send(thread).unwrap();
            let start = Instant::now();
            while !operations.operations().is_canceled()
                && start.elapsed() < Duration::from_secs(30)
            {
                std::thread::yield_now();
            }
        })
        .before_scratch_delete(move |_| deleting.send(std::thread::current().id()).unwrap());

    linked::make_linked_copy(
        &a.session,
        &a.machine,
        a.id(),
        &passphrase(),
        MakeLinkedCopy {
            this_name: Some("Desk A".into()),
            name: "Desk C".into(),
            destination: destination.clone(),
        },
    )
    .expect_err("the copy was made");
    quit.try_recv().expect("the check was never reached").join().unwrap();

    assert_eq!(deleted_on.try_recv().unwrap(), std::thread::current().id());
    assert!(!destination.exists());
}

// 042 SC-007.
#[test]
fn photos_that_arrive_are_hashed_with_pages_let_in() {
    let folder = Folder::new();
    let (a, b) = pair(&folder);
    let id = a.add("Anvil", "DF-90");
    a.session
        .write(a.id(), |conn| {
            seed::photo(conn, RecordRef::Firearm(id), "front.png");
            seed::photo(conn, RecordRef::Firearm(id), "back.png");
            Ok(())
        })
        .unwrap();
    a.exchange(Why::Now);

    let answer = Arc::new(Mutex::new(None));
    let request = Arc::new(Mutex::new(None));
    let (session, events) = (b.session.clone(), b.events.clone());
    let (seen, slot) = (answer.clone(), request.clone());
    b.session
        .write(b.id(), |conn| {
            on_statement(conn, ffi::SQLITE_TRACE_PROFILE, move |sql| {
                let hash_saved =
                    sql.trim_start().starts_with("INSERT") && sql.contains("content_digest");
                if !hash_saved || slot.lock().unwrap().is_some() {
                    return;
                }
                let (waiting, waited) = mpsc::channel();
                events.on_waiting(move || {
                    let _ = waiting.send(());
                });
                let (session, seen) = (session.clone(), seen.clone());
                *slot.lock().unwrap() = Some(thread::spawn(move || {
                    session
                        .read(session.current_id(), |conn| {
                            let sql = "SELECT count(*) FROM content_digest";
                            *seen.lock().unwrap() =
                                Some(conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap());
                            Ok(())
                        })
                        .unwrap();
                }));
                waited.recv_timeout(Duration::from_secs(30)).expect("the request never waited");
            });
            Ok(())
        })
        .unwrap();

    assert_eq!(b.exchange(Why::Now), Cycle::Applied);
    request.lock().unwrap().take().expect("nothing was hashed").join().unwrap();

    assert_eq!(*answer.lock().unwrap(), Some(1), "answered only after both were hashed");
}

/// A has one photo, and both copies hold it.
fn pair_with_a_photo(folder: &Folder) -> (Desk, Desk) {
    pair_with(folder, |a| {
        let id = a.add("Anvil", "PH-1");
        a.session
            .write(a.id(), |conn| {
                seed::photo(conn, RecordRef::Firearm(id), "front.png");
                Ok(())
            })
            .unwrap();
    })
}

fn saved_hashes(desk: &Desk) -> i64 {
    let count = "SELECT count(*) FROM content_digest";
    desk.session
        .read(desk.id(), |conn| Ok(conn.query_row(count, [], |r| r.get(0)).expect("the count")))
        .unwrap()
}

// 042 SC-007: a new copy takes no hash from its maker.
#[test]
fn a_new_copy_hashes_its_own_bytes_at_its_first_exchange() {
    let folder = Folder::new();
    let (a, _b) = pair_with_a_photo(&folder);
    assert_eq!(saved_hashes(&a), 1, "the maker hashed its photo");
    let c = Desk::empty();
    let copy =
        MakeLinkedCopy { this_name: None, name: "Desk C".into(), destination: c.path.clone() };
    linked::make_linked_copy(&a.session, &a.machine, a.id(), &passphrase(), copy).unwrap();
    // Read before it is opened, which exchanges.
    let count = "SELECT count(*) FROM content_digest";
    let made: i64 = keyed(&c.path).query_row(count, [], |r| r.get(0)).unwrap();
    assert_eq!(made, 0, "the new copy started with its maker's hashes");

    lifecycle::open(&c.session, &c.machine, &c.path, &passphrase(), false).unwrap();
    linked::set_exchange_folder(&c.session, &c.machine, c.id(), folder.path()).unwrap();
    converge(&[&a, &c]);
    assert_eq!(saved_hashes(&c), 1);
    let state = linked::get_link_state(&c.session, c.id()).unwrap();
    assert!(!state.problems.iter().any(|p| p.kind == "mismatch"), "{:?}", state.problems);
}

/// A sends a note change and a new photo, which wait for B.
fn a_change_and_a_photo_waiting(a: &Desk) {
    let id = a.id_of("PH-1");
    a.set_notes(id, "from A");
    a.session
        .write(a.id(), |conn| {
            seed::photo(conn, RecordRef::Firearm(id), "back.png");
            Ok(())
        })
        .unwrap();
    a.exchange(Why::Now);
}

fn told(desk: &Desk) -> usize {
    desk.events.payloads("collection:changed").len()
}

// 042 FR-003: the pages hear of an apply as soon as it commits, before the
// arrived photo is hashed, before this copy sends and before a page is let in.
#[test]
fn pages_are_told_of_an_apply_before_anything_else_happens() {
    let folder = Folder::new();
    let (a, b) = pair_with_a_photo(&folder);
    a_change_and_a_photo_waiting(&a);
    let before = told(&b);
    let files = link::finished_names(folder.path()).unwrap().len();

    // What happened, in order: the pages told (with the files then in the
    // folder) and each content hash saved.
    let order = Arc::new(Mutex::new(Vec::new()));
    let (log, path) = (order.clone(), folder.path().to_owned());
    b.events.on_event(move |event, _| {
        if event == "collection:changed" {
            let files = link::finished_names(&path).unwrap().len();
            log.lock().unwrap().push(format!("told, {files} files"));
        }
    });
    // A page asked for while applying, and what had been told when it was let in.
    let heard = Arc::new(Mutex::new(None));
    let asked: Arc<Mutex<Option<thread::JoinHandle<()>>>> = Arc::default();
    let (session, events, slot, out) =
        (b.session.clone(), b.events.clone(), asked.clone(), heard.clone());
    let hashed = order.clone();
    b.session
        .write(b.id(), |conn| {
            on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
                if sql.trim_start().starts_with("INSERT") && sql.contains("content_digest") {
                    hashed.lock().unwrap().push("hashed".to_owned());
                }
                let applying = sql.starts_with("UPDATE") && sql.contains("firearms");
                if !applying || slot.lock().unwrap().is_some() {
                    return;
                }
                let (waiting, waited) = mpsc::channel();
                events.on_waiting(move || {
                    let _ = waiting.send(());
                });
                let (session, events, out) = (session.clone(), events.clone(), out.clone());
                *slot.lock().unwrap() = Some(thread::spawn(move || {
                    session
                        .read(session.current_id(), |_| {
                            *out.lock().unwrap() =
                                Some(events.payloads("collection:changed").len());
                            Ok(())
                        })
                        .unwrap();
                }));
                waited.recv_timeout(Duration::from_secs(30)).expect("the request never waited");
            });
            Ok(())
        })
        .unwrap();

    assert_eq!(b.exchange(Why::Now), Cycle::Applied);
    let request = asked.lock().unwrap().take().expect("nothing was applied");
    request.join().unwrap();

    let told_first = [format!("told, {files} files"), "hashed".to_owned()];
    assert_eq!(*order.lock().unwrap(), told_first, "told once, before hashing and sending");
    assert_eq!(*heard.lock().unwrap(), Some(before + 1), "a page was let in before being told");
    assert_eq!(saved_hashes(&b), 2);
    assert!(link::finished_names(folder.path()).unwrap().len() > files);
}

// 042 FR-025: a lock right after the apply leaves the pages told, once.
#[test]
fn pages_are_told_once_of_an_apply_a_lock_follows() {
    let folder = Folder::new();
    let (a, b) = pair_with_a_photo(&folder);
    a_change_and_a_photo_waiting(&a);
    let before = told(&b);

    // Locked at the arrived photo's hash, which comes after the apply commits.
    let locking: Arc<Mutex<Option<thread::JoinHandle<()>>>> = Arc::default();
    let (session, machine, slot) = (b.session.clone(), b.machine.clone(), locking.clone());
    // Once only: the closing send hashes too.
    let fired = AtomicBool::new(false);
    b.session
        .write(b.id(), |conn| {
            on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
                let hashing =
                    sql.trim_start().starts_with("INSERT") && sql.contains("content_digest");
                if !hashing || fired.swap(true, Ordering::SeqCst) {
                    return;
                }
                let (locker, machine) = (session.clone(), machine.clone());
                *slot.lock().unwrap() = Some(thread::spawn(move || {
                    lifecycle::lock(
                        &locker,
                        locker.current_id(),
                        &machine,
                        CloseReason::Idle,
                        None,
                    )
                    .expect("the lock");
                }));
                let started = Instant::now();
                while !session.operations().is_canceled() {
                    assert!(started.elapsed() < Duration::from_secs(30), "the lock never asked");
                    thread::sleep(Duration::from_millis(1));
                }
            });
            Ok(())
        })
        .unwrap();

    let _ = linked::exchange(&b.session, &b.machine, Why::Now);
    let lock = locking.lock().unwrap().take().expect("nothing was hashed");
    lock.join().unwrap();

    assert_eq!(told(&b), before + 1);
}

// 042 SC-007: a hash that can't be saved (a full disk) stops nothing that
// would go ahead without it.
#[test]
fn the_last_copy_unlinks_when_a_hash_cannot_be_saved() {
    let folder = Folder::new();
    let (a, b) = pair_with_a_photo(&folder);
    let state = linked::get_link_state(&a.session, a.id()).unwrap();
    let other = state.copies.iter().find(|c| c.name == "Desk B").expect("A lists Desk B");
    linked::remove_linked_copy(&a.session, &a.machine, a.id(), &other.id).unwrap();
    drop(b);
    a.session
        .write(a.id(), |conn| {
            conn.execute_batch(
                "DELETE FROM content_digest;
                 CREATE TRIGGER no_room BEFORE INSERT ON content_digest
                 BEGIN SELECT RAISE(ABORT, 'no room'); END;",
            )
            .unwrap();
            Ok(())
        })
        .unwrap();

    linked::unlink_collection(&a.session, &a.machine, a.id(), false).unwrap();

    assert!(!linked::get_link_state(&a.session, a.id()).unwrap().linked);
}

/// Desk A comparing with the closed Desk B, whose note on `CO-1` also waits in
/// the changes folder. `CO-2` is the same in both. With the choice of every
/// listed row, all taking Desk B's side.
fn comparing_with_a_change_waiting(folder: &Folder) -> (Desk, Desk, BTreeMap<String, Choice>) {
    let (a, b) = pair_with(folder, |a| {
        a.add("Anvil", "CO-1");
        a.add("Anvil", "CO-2");
    });
    b.set_notes(b.id_of("CO-1"), "from B");
    b.exchange(Why::Now);
    lifecycle::close_normal(&b.session, b.id(), &b.machine, CloseReason::Quit).unwrap();
    let rows = linked::compare_other_copy(&a.session, a.id(), &b.path, &passphrase()).unwrap();
    let choices = rows.into_iter().map(|row| (row.key, Choice::Theirs)).collect();
    (a, b, choices)
}

/// Exchanges on `a` with *Apply* pressed while the cycle reads: what the cycle did, and what the apply answered.
fn apply_while_a_cycle_reads(
    a: &Desk,
    choices: BTreeMap<String, Choice>,
) -> (Cycle, Result<usize, hoplodex_lib::commands::CommandError>) {
    let applying = Arc::new(Mutex::new(None));
    let (session, machine, events, slot) =
        (a.session.clone(), a.machine.clone(), a.events.clone(), applying.clone());
    // The reading is what runs after the look for missing hashes.
    let mut hashes_looked_for = false;
    a.session
        .write(a.id(), |conn| {
            on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
                if !hashes_looked_for {
                    hashes_looked_for = sql.contains("content_digest");
                    return;
                }
                if slot.lock().unwrap().is_some() {
                    return;
                }
                let (waiting, waited) = mpsc::channel();
                events.on_waiting(move || {
                    let _ = waiting.send(());
                });
                let (session, machine, choices) =
                    (session.clone(), machine.clone(), choices.clone());
                *slot.lock().unwrap() = Some(thread::spawn(move || {
                    linked::apply_other_copy(&session, &machine, session.current_id(), choices)
                        .map(|done| done.applied)
                }));
                waited.recv_timeout(Duration::from_secs(30)).expect("the apply never waited");
            });
            Ok(())
        })
        .unwrap();

    let cycle = a.exchange(Why::Now);
    let apply = applying.lock().unwrap().take().expect("nothing was read");
    (cycle, apply.join().unwrap())
}

// 042 FR-007: incoming changes wait while the comparison is on screen, also
// while its choices are being applied.
#[test]
fn a_cycle_waits_while_a_comparison_is_being_applied() {
    let folder = Folder::new();
    let (a, _b, choices) = comparing_with_a_change_waiting(&folder);

    let (cycle, applied) = apply_while_a_cycle_reads(&a, choices);

    assert_eq!(cycle, Cycle::Deferred);
    assert_eq!(applied.expect("the rows had not changed"), 1);
    assert_eq!(a.notes(a.id_of("CO-1")).as_deref(), Some("from B"));
}

#[test]
fn a_refused_apply_keeps_changes_waiting_until_the_comparison_closes() {
    let folder = Folder::new();
    let (a, _b, choices) = comparing_with_a_change_waiting(&folder);
    // A new difference, so the apply is refused and the comparison stays.
    a.set_notes(a.id_of("CO-2"), "from A");

    let (cycle, applied) = apply_while_a_cycle_reads(&a, choices);

    assert_eq!(cycle, Cycle::Deferred);
    assert!(applied.is_err(), "{applied:?}");
    assert_eq!(a.exchange(Why::Now), Cycle::Deferred);
    assert_eq!(a.notes(a.id_of("CO-1")), None);
    linked::discard_other_copy(&a.session, a.id()).unwrap();
    assert_eq!(a.notes(a.id_of("CO-1")).as_deref(), Some("from B"));
}
