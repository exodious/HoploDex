//! *Lock now* while commands wait for the collection (003 FR-035): a command
//! that has to wait gives up its worker thread, so the lock still runs and can
//! stop what holds the collection (041 FR-021). A real encrypted database, the
//! app's own lock and the app's own wait, on a runtime with one worker thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use hoplodex_lib::commands::CommandError;
use hoplodex_lib::commands::databases::ops as databases;
use hoplodex_lib::ipc;
use hoplodex_lib::models::database::{ChooserNotice, OperationKind};
use hoplodex_lib::services::machine_settings::MachineSettings;
use hoplodex_lib::services::sandbox::Reach;
use hoplodex_lib::session::{Session, SessionEvents, lifecycle};
use tempfile::TempDir;

use crate::support::passphrase;

/// Only for a hang: everything waited for here happens at once.
const HANG: Duration = Duration::from_secs(30);

/// The app's wait, on events that also say when a command starts waiting.
struct WaitingEvents(Sender<()>);

impl SessionEvents for WaitingEvents {
    fn emit(&self, _event: &str, _payload: serde_json::Value) {}
    fn notice(&self, _notice: ChooserNotice) {}
    fn waiting(&self, wait: &mut dyn FnMut()) {
        let _ = self.0.send(());
        ipc::wait_off_the_workers(wait);
    }
}

#[test]
fn lock_now_runs_while_commands_wait_for_the_collection() {
    let dir = TempDir::new().unwrap();
    let (waits, waiting) = channel();
    let session = Session::new(
        Arc::new(WaitingEvents(waits)),
        Some(dir.path().join("opened-documents")),
        Arc::new(Reach::Unconfined),
    );
    let machine = Arc::new(MachineSettings::load(dir.path()).unwrap());
    lifecycle::create(&session, &machine, &dir.path().join("Mine.hoplodex"), &passphrase())
        .unwrap();
    let id = session.current_id();
    while waiting.try_recv().is_ok() {}

    // Holds the collection as an apply of another copy's changes does, until a
    // lock asks it to stop.
    let (held, is_held) = channel();
    let give_up = Arc::new(AtomicBool::new(false));
    let holder = std::thread::spawn({
        let (session, give_up) = (session.clone(), give_up.clone());
        move || {
            let operation = session.operations().begin(OperationKind::Exchange, None).unwrap();
            operation.set_stops_with_session();
            session.write(id, |_| {
                held.send(()).unwrap();
                while !operation.is_canceled() && !give_up.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(operation.is_canceled())
            })
        }
    });
    is_held.recv_timeout(HANG).expect("the collection is held");

    // As the app's commands are run: async tasks that call the blocking `ops`.
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).build().unwrap();
    let read = || {
        let session = session.clone();
        runtime.spawn(async move {
            session.read(id, |conn| {
                conn.query_row("SELECT count(*) FROM firearms", [], |row| row.get::<_, i64>(0))
                    .map_err(CommandError::from_db)
            })
        })
    };
    let first = read();
    let read_waited = waiting.recv_timeout(HANG).is_ok();
    let second = read();
    let lock = runtime.spawn({
        let (session, machine) = (session.clone(), machine.clone());
        async move { databases::lock_database(&session, id, &machine, None) }
    });

    let deadline = Instant::now() + HANG;
    while !holder.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    // Lets everything end, so that a failure is reported instead of hanging.
    give_up.store(true, Ordering::SeqCst);
    let stopped = holder.join().unwrap().unwrap();
    let (first, second, lock) = runtime.block_on(async { (first.await, second.await, lock.await) });

    assert!(read_waited, "the read never asked how to wait");
    assert!(stopped, "Lock now didn't run while a command waited for the collection");
    lock.unwrap().unwrap();
    assert!(!session.is_open());
    for read in [first, second] {
        match read.unwrap() {
            Ok(count) => assert_eq!(count, 0),
            Err(err) => assert_eq!(err.code, "DATABASE_CLOSED"),
        }
    }
}
