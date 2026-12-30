//! A lock, a stop or a rollback while another copy's changes apply (041 FR-021):
//! nothing of it is saved, nothing is marked applied, and it all applies at the
//! next exchange. Real encrypted databases and the app's own lock, started from
//! a chosen database statement on the thread applying.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hoplodex_lib::commands::firearms::ops as firearms;
use hoplodex_lib::commands::insurance::ops as insurance;
use hoplodex_lib::commands::linked_copies::ops as linked;
use hoplodex_lib::commands::linked_copies::{Cycle, MakeLinkedCopy, Why};
use hoplodex_lib::commands::storage_locations::ops as locations;
use hoplodex_lib::db;
use hoplodex_lib::models::database::CloseReason;
use hoplodex_lib::models::record::RecordRef;
use hoplodex_lib::models::storage_location::StorageLocationInput;
use hoplodex_lib::services::link;
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::session::{Session, lifecycle};
use rusqlite::{Connection, ffi};
use tempfile::TempDir;

use crate::import_db_sources_test::seed;
use crate::linked_copies_support::{Folder, Node, settle, snapshot, text, write};
use crate::support::{self, TEST_PASSPHRASE, passphrase, test_session};

// --- Two installations -------------------------------------------------------

struct Desk {
    _dir: TempDir,
    session: Arc<Session>,
    machine: Arc<MachineSettings>,
    path: PathBuf,
}

impl Desk {
    fn empty() -> Self {
        let dir = TempDir::new().unwrap();
        let (session, _) = test_session(&dir.path().join("opened-documents"));
        Self {
            session: Arc::new(session),
            machine: Arc::new(MachineSettings::load(dir.path()).unwrap()),
            path: dir.path().join("Mine.hoplodex"),
            _dir: dir,
        }
    }

    fn open(&self) {
        lifecycle::open(&self.session, &self.machine, &self.path, &passphrase(), false).unwrap();
    }

    fn with<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        self.session.write(self.session.current_id(), |c| Ok(f(c))).unwrap()
    }

    /// None while another exchange holds the session, or once it is locked.
    fn exchange(&self) -> Option<Cycle> {
        linked::exchange(&self.session, &self.machine, Why::Now).ok().map(|o| o.result)
    }
}

/// A and B, linked and level, both open.
struct Pair {
    _folder: Folder,
    a: Desk,
    b: Desk,
}

impl Pair {
    /// `before` is what both hold when B is made.
    fn new(before: impl FnOnce(&Connection)) -> Self {
        let folder = Folder::new();
        let a = Desk::empty();
        lifecycle::create(&a.session, &a.machine, &a.path, &passphrase()).unwrap();
        a.with(|c| {
            support::answer_photo_storage(c);
            before(c);
        });
        linked::set_exchange_folder(&a.session, &a.machine, a.session.current_id(), folder.path())
            .unwrap();
        let b = Desk::empty();
        linked::make_linked_copy(
            &a.session,
            &a.machine,
            a.session.current_id(),
            &passphrase(),
            MakeLinkedCopy {
                this_name: Some("Desk A".into()),
                name: "Desk B".into(),
                destination: b.path.clone(),
            },
        )
        .unwrap();
        b.open();
        linked::set_exchange_folder(&b.session, &b.machine, b.session.current_id(), folder.path())
            .unwrap();
        for _ in 0..4 {
            a.exchange();
            b.exchange();
        }
        Self { _folder: folder, a, b }
    }

    /// A's changes, written to the folder for B to take.
    fn a_changes(&self, change: impl FnOnce(&Connection)) {
        self.a.with(change);
        self.a.exchange();
    }

    /// Unlocks B, and exchanges until it holds what A holds.
    fn assert_the_next_exchange_applies_everything(&self) {
        let want = self.a.with(snapshot);
        self.b.open();
        let started = Instant::now();
        loop {
            self.b.exchange();
            let held = self.b.with(snapshot);
            if held == want {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "the next exchange does not apply what the lock left out"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// What B holds and what it has noted as applied or to send.
fn held(conn: &Connection) -> (BTreeMap<String, String>, String) {
    let marks = text(
        conn,
        "SELECT (SELECT coalesce(sum(number), 0) FROM link_applied) || ' ' ||
             coalesce((SELECT group_concat(kind || uid || field_group || copy_id ||
                 coalesce(number, ''), ';' ORDER BY kind, uid, field_group)
                 FROM link_change), '')",
    );
    (snapshot(conn), marks)
}

/// [`held`] of the closed file: reopening starts an exchange of its own.
fn held_in_the_file(path: &Path) -> (BTreeMap<String, String>, String) {
    held(&keyed(path))
}

pub(crate) fn keyed(path: &Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    conn.pragma_update(None, "key", TEST_PASSPHRASE).unwrap();
    db::cipher::apply_cipher_settings(&conn, "main").unwrap();
    conn
}

// --- Hooks on the applying connection ----------------------------------------

type Statement = Box<dyn FnMut(&str)>;
type Write = Box<dyn FnMut(c_int, &str)>;

unsafe extern "C" fn traced(
    kind: c_uint,
    user: *mut c_void,
    stmt: *mut c_void,
    x: *mut c_void,
) -> c_int {
    // A trigger's statements come as comments, with the statement that ran it.
    let inner = kind == ffi::SQLITE_TRACE_STMT as c_uint
        && unsafe { CStr::from_ptr(x.cast::<c_char>()) }.to_bytes().starts_with(b"--");
    if !inner {
        let sql = unsafe { CStr::from_ptr(ffi::sqlite3_sql(stmt.cast())) }.to_string_lossy();
        unsafe { (*user.cast::<Statement>())(&sql) };
    }
    0
}

/// Calls `f` as each statement starts (`SQLITE_TRACE_STMT`) or ends
/// (`SQLITE_TRACE_PROFILE`). The closure lives as long as the process.
pub(crate) fn on_statement(conn: &Connection, when: u32, f: impl FnMut(&str) + 'static) {
    let user = Box::into_raw(Box::new(Box::new(f) as Statement));
    unsafe { ffi::sqlite3_trace_v2(conn.handle(), when, Some(traced), user.cast()) };
}

unsafe extern "C" fn written(
    user: *mut c_void,
    op: c_int,
    _: *const c_char,
    table: *const c_char,
    _: i64,
) {
    let table = unsafe { CStr::from_ptr(table) }.to_string_lossy();
    unsafe { (*user.cast::<Write>())(op, &table) };
}

/// Calls `f` for each row inserted, updated or deleted.
pub(crate) fn on_write(conn: &Connection, f: impl FnMut(c_int, &str) + 'static) {
    let user = Box::into_raw(Box::new(Box::new(f) as Write));
    unsafe { ffi::sqlite3_update_hook(conn.handle(), Some(written), user.cast()) };
}

/// The app's lock of one desk, asked from a hook.
#[derive(Clone)]
struct Lock {
    session: Arc<Session>,
    machine: Arc<MachineSettings>,
    thread: Rc<RefCell<Option<JoinHandle<()>>>>,
    seen: Rc<Cell<usize>>,
}

impl Lock {
    fn on(desk: &Desk) -> Self {
        Self {
            session: desk.session.clone(),
            machine: desk.machine.clone(),
            thread: Rc::default(),
            seen: Rc::default(),
        }
    }

    /// Locks at the `n`th call, returning once the stop is set.
    fn at(&self, n: usize) {
        self.seen.set(self.seen.get() + 1);
        if self.seen.get() != n {
            return;
        }
        let (session, machine) = (self.session.clone(), self.machine.clone());
        *self.thread.borrow_mut() = Some(std::thread::spawn(move || {
            lifecycle::lock(&session, session.current_id(), &machine, CloseReason::Idle, None)
                .expect("the lock");
        }));
        let started = Instant::now();
        while !self.session.operations().is_canceled() {
            assert!(started.elapsed() < Duration::from_secs(10), "the lock never asked to stop");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn asked(&self) -> bool {
        self.thread.borrow().is_some()
    }

    fn join(&self) {
        let thread = self.thread.borrow_mut().take().expect("the chosen statement never ran");
        thread.join().unwrap();
    }
}

// --- Records ------------------------------------------------------------------

/// Twenty firearms, numbered 1 to 20.
fn twenty(conn: &Connection) {
    for i in 1..=20 {
        let input = support::firearm("Maker", &format!("Model {i}"), &format!("SN{i:02}"));
        firearms::create_firearm(conn, &input, false, None).unwrap();
    }
}

fn run_sql(sql: &'static str) -> impl FnOnce(&Connection) {
    move |conn| conn.execute_batch(sql).unwrap_or_else(|e| panic!("{sql}: {e}"))
}

// --- A lock that interrupts a write (041 FR-021) ------------------------------

/// Locks B at what `trip` hooks, and checks that nothing of A's changes stayed.
fn lock_applies_nothing_then_all(pair: &Pair, label: &str, trip: impl FnOnce(&Connection, Lock)) {
    let before = pair.b.with(held);
    let lock = Lock::on(&pair.b);
    pair.b.with(|c| trip(c, lock.clone()));
    pair.b.exchange();
    lock.join();
    assert_eq!(
        held_in_the_file(&pair.b.path),
        before,
        "{label}: the lock left part of the changes applied, or marked"
    );
    pair.assert_the_next_exchange_applies_everything();
}

// 041 FR-021: a lock while a record is saved.
#[test]
fn a_lock_while_a_record_saves_applies_nothing_then_all() {
    // Ten records save in the apply's one pass: the lock lands at the 5th.
    let (label, at) = ("real apply", 5);
    let pair = Pair::new(twenty);
    pair.a_changes(run_sql("UPDATE firearms SET finish = 'Parkerized' WHERE id <= 10"));
    lock_applies_nothing_then_all(&pair, label, |conn, lock| {
        on_write(conn, move |op, table| {
            if op == ffi::SQLITE_UPDATE && table == "firearms" {
                lock.at(at);
            }
        });
    });
}

// 041 FR-021: a lock while a delete tidies up (search index merge, space
// return), inside the same transaction.
#[test]
fn a_lock_while_a_delete_tidies_up_applies_nothing_then_all() {
    // Three deletes: 12 index merges and 3 space returns in the one pass.
    for (label, needle, at) in [
        ("real apply, index merge", "'optimize'", 2),
        ("real apply, space return", "incremental_vacuum", 1),
    ] {
        let pair = Pair::new(twenty);
        pair.a_changes(run_sql(
            "UPDATE firearms SET finish = 'Parkerized' WHERE id <= 10;
             DELETE FROM firearms WHERE id > 17;",
        ));
        lock_applies_nothing_then_all(&pair, label, |conn, lock| {
            on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
                if sql.contains(needle) {
                    lock.at(at);
                }
            });
        });
    }
}

// --- A stop between two writes (041 FR-021) -----------------------------------

struct Loop {
    label: &'static str,
    before: fn(&Connection),
    changes: fn(&Connection),
    /// The last statement of one item's work, and which time it ends.
    ends: fn(&str) -> bool,
    nth: usize,
    /// What the next item would write.
    next: (c_int, &'static str),
}

const DOCUMENTED: &str = "UPDATE firearms SET thumbnail_photo_id =
    (SELECT max(id) FROM photos WHERE firearm_id = firearms.id) WHERE id <= 2";

fn two_photos_each(conn: &Connection) {
    twenty(conn);
    for id in [1, 2] {
        seed::photo(conn, RecordRef::Firearm(id), "front.png");
        seed::photo(conn, RecordRef::Firearm(id), "back.png");
    }
}

fn two_policies(conn: &Connection) {
    twenty(conn);
    seed::policy(conn, "First policy", "2026-01-01", "2026-12-31");
    seed::policy(conn, "Second policy", "2027-01-01", "2027-12-31");
}

fn two_locations(conn: &Connection) {
    twenty(conn);
    for name in ["First safe", "Second safe"] {
        let input = StorageLocationInput { name: name.into(), notes: None };
        locations::create_storage_location(conn, &input).unwrap();
    }
}

fn two_scopes(conn: &Connection) {
    twenty(conn);
    seed::accessory(conn, "Leupold", "VX-3");
    seed::accessory(conn, "Nightforce", "NX8");
}

fn mount_both(conn: &Connection) {
    for id in [1, 2] {
        seed::mount(conn, RecordRef::Accessory(id), RecordRef::Firearm(id));
    }
}

fn add_two_photos(conn: &Connection) {
    for id in [1, 2] {
        seed::photo(conn, RecordRef::Firearm(id), "front.png");
    }
}

fn delete_two_photos(conn: &Connection) {
    for id in [1, 2] {
        let photo: i64 = conn
            .query_row("SELECT max(id) FROM photos WHERE firearm_id = ?1", [id], |r| r.get(0))
            .unwrap();
        hoplodex_lib::commands::photos::ops::delete_photo(conn, photo, true).unwrap();
    }
}

fn delete_two_policies(conn: &Connection) {
    for id in [1, 2] {
        insurance::delete_policy(conn, id, true, None).unwrap();
    }
}

fn delete_two_locations(conn: &Connection) {
    for id in [1, 2] {
        locations::delete_storage_location(conn, id, None).unwrap();
    }
}

fn space_returned(sql: &str) -> bool {
    sql.contains("incremental_vacuum")
}

fn saved(sql: &str) -> bool {
    sql == "RELEASE hd_mount_save"
}

// 041 FR-021: once a stop is asked for, nothing more is saved or deleted.
#[test]
fn a_stop_between_two_writes_changes_nothing_more() {
    let loops = [
        Loop {
            label: "record deletes",
            before: twenty,
            changes: |c| run_sql("DELETE FROM firearms WHERE id > 18")(c),
            ends: space_returned,
            nth: 1,
            next: (ffi::SQLITE_DELETE, "firearms"),
        },
        Loop {
            label: "photo deletes",
            before: two_photos_each,
            changes: delete_two_photos,
            ends: space_returned,
            nth: 1,
            next: (ffi::SQLITE_DELETE, "photos"),
        },
        Loop {
            label: "policy deletes",
            before: two_policies,
            changes: delete_two_policies,
            ends: space_returned,
            nth: 1,
            next: (ffi::SQLITE_DELETE, "insurance_policies"),
        },
        Loop {
            label: "location deletes",
            before: two_locations,
            changes: delete_two_locations,
            ends: space_returned,
            nth: 1,
            next: (ffi::SQLITE_DELETE, "storage_locations"),
        },
        Loop {
            label: "record saves",
            before: twenty,
            changes: |c| run_sql("UPDATE firearms SET finish = 'Parkerized' WHERE id <= 2")(c),
            ends: saved,
            // A save holds its own savepoint inside the item's.
            nth: 2,
            next: (ffi::SQLITE_UPDATE, "firearms"),
        },
        Loop {
            label: "mounts",
            before: two_scopes,
            changes: mount_both,
            ends: |sql| sql.trim_start().starts_with("INSERT INTO mounts"),
            nth: 1,
            next: (ffi::SQLITE_INSERT, "mounts"),
        },
        Loop {
            label: "photos and documents",
            before: twenty,
            changes: add_two_photos,
            ends: |sql| sql.trim_start().starts_with("INSERT INTO photos"),
            nth: 1,
            next: (ffi::SQLITE_INSERT, "photos"),
        },
        Loop {
            label: "main photos",
            before: two_photos_each,
            changes: |c| run_sql(DOCUMENTED)(c),
            ends: |sql| sql.contains("thumbnail_photo_id IS NULL"),
            nth: 1,
            next: (ffi::SQLITE_UPDATE, "firearms"),
        },
        Loop {
            label: "past dispositions",
            before: twenty,
            changes: |c| {
                run_sql(
                    "INSERT INTO disposition_history (firearm_id, disposition_type,
                         disposition_recipient, disposition_date, reversed_at)
                     VALUES (1, 'sold', 'One', '2021-05-06', '2022-01-01 00:00:00'),
                         (2, 'sold', 'Two', '2021-05-06', '2022-01-01 00:00:00')",
                )(c)
            },
            ends: |sql| sql.trim_start().starts_with("INSERT INTO disposition_history"),
            nth: 1,
            next: (ffi::SQLITE_INSERT, "disposition_history"),
        },
    ];
    let mut wrong = Vec::new();
    for case in loops {
        let pair = Pair::new(case.before);
        pair.a_changes(case.changes);
        let before = pair.b.with(held);
        let lock = Lock::on(&pair.b);
        let after = Rc::new(Cell::new(0));
        pair.b.with(|c| {
            let (asking, counting, after) = (lock.clone(), lock.clone(), after.clone());
            on_write(c, move |op, table| {
                if counting.asked() && (op, table) == case.next {
                    after.set(after.get() + 1);
                }
            });
            on_statement(c, ffi::SQLITE_TRACE_PROFILE, move |sql| {
                if (case.ends)(sql) {
                    asking.at(case.nth);
                }
            });
        });
        pair.b.exchange();
        lock.join();
        assert_eq!(held_in_the_file(&pair.b.path), before, "{}: left applied", case.label);
        if after.get() != 0 {
            wrong.push(case.label);
        }
    }
    assert!(wrong.is_empty(), "written after a stop was asked for: {wrong:?}");
}

// --- The rehearsal after a refusal (041 FR-020, FR-021) -----------------------

/// A record both copies add for themselves, so the rules refuse A's on B.
fn twin(conn: &Connection) {
    let input = support::firearm("Maker", "Twin", "DUP");
    firearms::create_firearm(conn, &input, false, None).unwrap();
}

/// B is about to be refused A's twin, along with ten edits it could take.
fn refused_on_b() -> Pair {
    let pair = Pair::new(twenty);
    pair.b.with(twin);
    pair.a_changes(|c| {
        twin(c);
        run_sql("UPDATE firearms SET finish = 'Parkerized' WHERE id <= 10")(c);
    });
    pair
}

/// The records, and what was taken in from the other copy. A lock may still send
/// this copy's own twin, which numbers its mark.
fn taken(conn: &Connection) -> (BTreeMap<String, String>, String) {
    let marks = text(
        conn,
        "SELECT (SELECT coalesce(sum(number), 0) FROM link_applied) || ' ' ||
             (SELECT count(*) FROM link_change
              WHERE copy_id <> (SELECT copy_id FROM link_self))",
    );
    (snapshot(conn), marks)
}

/// Calls `f` once, at the first record the rehearsal saves: after a pass that
/// saved has been rolled back.
fn in_the_rehearsal(conn: &Connection, mut f: impl FnMut() + 'static) -> Rc<Cell<bool>> {
    let hit = Rc::new(Cell::new(false));
    let (landed, mut saving, mut rolled_back) = (hit.clone(), false, false);
    on_statement(conn, ffi::SQLITE_TRACE_STMT, move |sql| {
        saving |= sql.starts_with("SAVEPOINT hd_mount_save");
        rolled_back |= saving && sql.starts_with("ROLLBACK TO hd_link");
        if rolled_back && !landed.get() && sql.trim_start().starts_with("UPDATE firearms") {
            landed.set(true);
            f();
        }
    });
    hit
}

#[test]
fn a_rollback_during_the_rehearsal_saves_nothing() {
    let pair = refused_on_b();
    let before = pair.b.with(held);
    let hit = pair.b.with(|c| {
        let interrupt = c.get_interrupt_handle();
        in_the_rehearsal(c, move || interrupt.interrupt())
    });

    let outcome = linked::exchange(&pair.b.session, &pair.b.machine, Why::Now);

    assert!(hit.get(), "no save after a rolled back pass");
    assert!(outcome.is_err(), "the exchange reported no error after the rollback");
    assert_eq!(pair.b.with(held), before, "changes were saved after the rollback");
}

#[test]
fn a_lock_during_the_rehearsal_saves_nothing() {
    let pair = refused_on_b();
    let before = pair.b.with(taken);
    let lock = Lock::on(&pair.b);
    let asking = lock.clone();
    let hit = pair.b.with(|c| in_the_rehearsal(c, move || asking.at(1)));

    pair.b.exchange();
    lock.join();

    assert!(hit.get(), "no save after a rolled back pass");
    let after = taken(&keyed(&pair.b.path));
    assert_eq!(after, before, "the lock left changes applied, or marked");
}

// --- A rollback with no lock (041 FR-021) -------------------------------------

fn pair_of_nodes() -> (Folder, Node, Node) {
    let folder = Folder::new();
    let a = Node::new(1);
    twenty(a.conn());
    let b = a.make_copy(&folder, 2, "Desk B");
    settle(&[&a, &b], &folder);
    (folder, a, b)
}

/// The database rolls back while one record, not the last, is saved.
#[test]
fn a_rollback_during_a_save_applies_nothing() {
    let (folder, a, b) = pair_of_nodes();
    a.run("UPDATE firearms SET notes = 'new'");
    write(&a, &folder);
    let uid = text(b.conn(), "SELECT uid FROM firearms ORDER BY uid LIMIT 1 OFFSET 1");
    b.run(&format!(
        "CREATE TEMP TRIGGER probe BEFORE UPDATE ON firearms WHEN OLD.uid = '{uid}'
         BEGIN SELECT RAISE(ROLLBACK, 'probe'); END"
    ));
    let before = held(b.conn());

    let applied = link::apply(b.conn(), folder.path(), &BTreeMap::new());

    applied.expect_err("a rolled back apply reports the save's error");
    assert_eq!(held(b.conn()), before, "records were saved after the rollback");
}

/// The statement tidying up after a delete is interrupted, and no stop is asked.
#[test]
fn a_rollback_during_a_delete_tidy_up_applies_nothing() {
    for needle in ["'optimize'", "incremental_vacuum"] {
        let (folder, a, b) = pair_of_nodes();
        a.run(
            "UPDATE firearms SET notes = 'new' WHERE id <= 10;
             DELETE FROM firearms WHERE id > 17;",
        );
        write(&a, &folder);
        let before = held(b.conn());
        let interrupt = b.conn().get_interrupt_handle();
        let mut done = false;
        on_statement(b.conn(), ffi::SQLITE_TRACE_STMT, move |sql| {
            if !done && sql.contains(needle) {
                done = true;
                interrupt.interrupt();
            }
        });

        let applied = link::apply(b.conn(), folder.path(), &BTreeMap::new());

        assert!(applied.is_err(), "{needle}: the apply reported no error after the rollback");
        assert_eq!(held(b.conn()), before, "{needle}: changes were saved after the rollback");
        assert_eq!(applied.unwrap_err().code, "INTERNAL_ERROR", "{needle}");
    }
}

// 041 FR-021: a stop between two records rolls the apply back, with no veto to
// catch it at the commit.
#[test]
fn a_stop_between_two_records_fails_the_whole_apply() {
    let (folder, a, b) = pair_of_nodes();
    a.run("UPDATE firearms SET notes = 'new' WHERE id <= 2");
    write(&a, &folder);
    let before = held(b.conn());
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (set, mut seen) = (flag.clone(), 0);
    on_statement(b.conn(), ffi::SQLITE_TRACE_PROFILE, move |sql| {
        if saved(sql) {
            seen += 1;
            if seen == 2 {
                set.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    });
    let watch = link::Watch { canceled: Some(flag.clone()), seen: Default::default() };

    let applied = link::watching(watch, || link::apply(b.conn(), folder.path(), &BTreeMap::new()));

    assert!(flag.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(held(b.conn()), before, "something was committed after a stop");
    assert_eq!(applied.expect_err("stopped").code, "LINK_CANCELED");
}

// --- A refused save is still retried (041 FR-018) -----------------------------

#[test]
fn a_save_refused_until_another_frees_its_nickname_is_retried() {
    let folder = Folder::new();
    let a = Node::new(1);
    let mut first = support::firearm("Colt", "Python", "A1");
    first.nickname = Some("Anvil".into());
    let first = firearms::create_firearm(a.conn(), &first, false, None).unwrap().id;
    let b = a.make_copy(&folder, 2, "Desk B");
    settle(&[&a, &b], &folder);
    // The new record is added before the old one's disposal is saved.
    a.run(&format!(
        "UPDATE firearms SET status = 'disposed', disposition_type = 'sold',
             disposition_recipient = 'Dad', disposition_date = '2026-01-02' WHERE id = {first}"
    ));
    let mut second = support::firearm("Ruger", "GP100", "B2");
    second.nickname = Some("Anvil".into());
    firearms::create_firearm(a.conn(), &second, false, None).unwrap();
    write(&a, &folder);

    link::apply(b.conn(), folder.path(), &BTreeMap::new()).expect("the refused save is retried");

    assert_eq!(snapshot(b.conn()), snapshot(a.conn()));
}
