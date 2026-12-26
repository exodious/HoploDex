//! The long-running operation, if one is running (003 research.md §13;
//! 003 data-model.md "Operations registry"): at most one at a time, each
//! stoppable. Loops check [`OperationGuard::is_canceled`] between rows or
//! chunks; a single long statement is stopped through its connection's
//! interrupt handle. The registry also pauses the idle clock (003 research.md
//! §15).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::InterruptHandle;

use crate::commands::CommandError;
use crate::models::database::OperationKind;

struct Running {
    kind: OperationKind,
    cancel: Arc<AtomicBool>,
    /// The user may stop it now: an import still reading its files
    /// (`cancel_import`, 008 research.md §11), or the backup before an
    /// upgrade (`cancel_upgrade`, 009 FR-016).
    user_stoppable: AtomicBool,
    /// A lock, close, quit or sleep stops it rather than waiting for it
    /// (037 FR-013).
    stops_with_session: AtomicBool,
    /// `cancel` was set by the user, not by the session ending or a sleep.
    user_stop: AtomicBool,
    interrupt: Option<InterruptHandle>,
    /// How far it got: rows imported, backups deleted; for a move of
    /// backups, how many are not yet moved.
    done: AtomicU64,
    /// A resolution of an import's conflicts: how many it left undecided
    /// (issue #249).
    undecided: AtomicU64,
    /// And how many saved rows' "Mounted on" cells it couldn't apply.
    unmounted: AtomicU64,
    /// The folder a move of backups is moving them from.
    folder: Mutex<Option<String>>,
    /// A restore past its last check, replacing the file.
    replacing: AtomicBool,
}

/// Kept in the session.
#[derive(Default)]
pub struct Operations {
    running: Mutex<Option<Arc<Running>>>,
    /// Signaled whenever an operation ends.
    ended: Condvar,
    /// A quit or the OS ending the app: the process exits soon.
    exiting: AtomicBool,
}

/// An operation asked to stop, as the stopper sees it (003 FR-037): what it
/// was and, once it has ended, how far it got.
#[derive(Clone)]
pub struct StoppedOperation(Arc<Running>);

impl StoppedOperation {
    pub fn kind(&self) -> OperationKind {
        self.0.kind
    }

    /// What it recorded with [`OperationGuard::record_done`].
    pub fn done(&self) -> u64 {
        self.0.done.load(Ordering::SeqCst)
    }

    /// What it recorded with [`OperationGuard::record_undecided`].
    pub fn undecided(&self) -> u64 {
        self.0.undecided.load(Ordering::SeqCst)
    }

    /// What it recorded with [`OperationGuard::record_unmounted`].
    pub fn unmounted(&self) -> u64 {
        self.0.unmounted.load(Ordering::SeqCst)
    }

    /// What it recorded with [`OperationGuard::record_folder`].
    pub fn folder(&self) -> Option<String> {
        self.0.folder.lock().expect("operation folder mutex poisoned").clone()
    }

    /// Whether it went on to replace the file, so wasn't stopped after all.
    pub fn is_replacing(&self) -> bool {
        self.0.replacing.load(Ordering::SeqCst)
    }
}

impl std::fmt::Debug for StoppedOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoppedOperation").field("kind", &self.0.kind).finish()
    }
}

/// Registration of a running operation, removed when dropped.
pub struct OperationGuard<'a> {
    operations: &'a Operations,
    running: Arc<Running>,
}

impl std::fmt::Debug for OperationGuard<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OperationGuard").field("kind", &self.running.kind).finish()
    }
}

impl OperationGuard<'_> {
    pub fn kind(&self) -> OperationKind {
        self.running.kind
    }

    /// The operation was asked to stop: finish the current row or chunk and
    /// return.
    pub fn is_canceled(&self) -> bool {
        self.running.cancel.load(Ordering::SeqCst)
    }

    /// The flag [`Self::is_canceled`] reads, for code that checks it from
    /// somewhere the guard can't be lent (042 FR-027's scan of a folder).
    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.running.cancel)
    }

    /// Whether the operation was asked to stop by the user
    /// (`cancel_import`), as opposed to a lock, a sleep or a quit ending the
    /// session (008 research.md §11).
    pub fn is_stopped_by_user(&self) -> bool {
        self.running.user_stop.load(Ordering::SeqCst)
    }

    /// Says whether the operation is in a phase the user may stop (an import
    /// reading its files, the backup before an upgrade); false once it passes
    /// the point of no return.
    pub fn set_user_stoppable(&self, stoppable: bool) {
        self.running.user_stoppable.store(stoppable, Ordering::SeqCst);
    }

    /// Whether the app is about to exit ([`Operations::set_exiting`]).
    pub fn is_app_exiting(&self) -> bool {
        self.operations.exiting.load(Ordering::SeqCst)
    }

    /// A lock, close, quit or sleep stops it from now on (037 FR-013).
    pub fn set_stops_with_session(&self) {
        self.running.stops_with_session.store(true, Ordering::SeqCst);
    }

    /// Set once it is past its last check for a stop (a file is about to be
    /// replaced, or a new copy has passed its own), so a lock from here on
    /// doesn't report it stopped (003 FR-037); cleared if the replacement
    /// fails.
    pub fn set_replacing(&self, replacing: bool) {
        self.running.replacing.store(replacing, Ordering::SeqCst);
    }

    /// Records how far it has got (rows imported, backups deleted), for the
    /// notice when a sleep stops it.
    pub fn record_done(&self, done: u64) {
        self.running.done.store(done, Ordering::SeqCst);
    }

    /// Records how many matching rows a stopped resolution left undecided,
    /// for the notice when a sleep stops it (issue #249).
    pub fn record_undecided(&self, undecided: u64) {
        self.running.undecided.store(undecided, Ordering::SeqCst);
    }

    /// Records how many saved rows' "Mounted on" cells a stopped resolution
    /// couldn't apply, for the notice when a sleep stops it (issue #249).
    pub fn record_unmounted(&self, unmounted: u64) {
        self.running.unmounted.store(unmounted, Ordering::SeqCst);
    }

    /// Records the folder a move of backups is moving them from, for the
    /// notice when a sleep stops it.
    pub fn record_folder(&self, folder: &std::path::Path) {
        *self.running.folder.lock().expect("operation folder mutex poisoned") =
            Some(folder.to_string_lossy().into_owned());
    }
}

impl Drop for OperationGuard<'_> {
    fn drop(&mut self) {
        let mut running = self.operations.lock();
        if running.as_ref().is_some_and(|current| Arc::ptr_eq(current, &self.running)) {
            *running = None;
        }
        self.operations.ended.notify_all();
    }
}

impl Operations {
    fn lock(&self) -> MutexGuard<'_, Option<Arc<Running>>> {
        self.running.lock().expect("operations mutex poisoned")
    }

    /// Registers `kind` as the running operation, with the interrupt handle
    /// of the connection its long statement runs on, if any. Refused with
    /// `OPERATION_IN_PROGRESS` while another one runs.
    pub fn begin(
        &self,
        kind: OperationKind,
        interrupt: Option<InterruptHandle>,
    ) -> Result<OperationGuard<'_>, CommandError> {
        let mut running = self.lock();
        if let Some(current) = running.as_ref() {
            return Err(CommandError::operation_in_progress(current.kind));
        }
        let registered = Arc::new(Running {
            kind,
            cancel: Arc::new(AtomicBool::new(false)),
            user_stoppable: AtomicBool::new(false),
            stops_with_session: AtomicBool::new(false),
            user_stop: AtomicBool::new(false),
            interrupt,
            done: AtomicU64::new(0),
            undecided: AtomicU64::new(0),
            unmounted: AtomicU64::new(0),
            folder: Mutex::new(None),
            replacing: AtomicBool::new(false),
        });
        *running = Some(Arc::clone(&registered));
        Ok(OperationGuard { operations: self, running: registered })
    }

    /// The app is about to exit, so what still runs has to be brief.
    pub fn set_exiting(&self) {
        self.exiting.store(true, Ordering::SeqCst);
    }

    /// Whether [`set_exiting`](Self::set_exiting) was called.
    pub(crate) fn is_exiting(&self) -> bool {
        self.exiting.load(Ordering::SeqCst)
    }

    pub fn is_running(&self) -> bool {
        self.lock().is_some()
    }

    /// What is running, if anything.
    pub fn running_kind(&self) -> Option<OperationKind> {
        self.lock().as_ref().map(|running| running.kind)
    }

    /// Whether the running operation, if any, was asked to stop.
    pub fn is_canceled(&self) -> bool {
        self.lock().as_ref().is_some_and(|running| running.cancel.load(Ordering::SeqCst))
    }

    /// Asks the running operation to stop, interrupting its statement, and
    /// returns what it was (003 FR-037).
    pub fn stop_running(&self) -> Option<OperationKind> {
        self.stop().map(|stopped| stopped.kind())
    }

    /// Like [`stop_running`](Self::stop_running), keeping hold of the
    /// operation to learn how far it got once it has ended.
    pub fn stop(&self) -> Option<StoppedOperation> {
        self.stop_matching(|_| true)
    }

    /// Like [`stop`](Self::stop), but only if the running operation is a
    /// `kind`: a lock must not stop a backup that began meanwhile (031 FR-029).
    pub fn stop_kind(&self, kind: OperationKind) -> Option<StoppedOperation> {
        self.stop_matching(|running| running.kind == kind)
    }

    /// Like [`stop`](Self::stop), but only if the running operation ends with
    /// the session ([`OperationGuard::set_stops_with_session`]).
    pub fn stop_with_session(&self) -> Option<StoppedOperation> {
        self.stop_matching(|running| running.stops_with_session.load(Ordering::SeqCst))
    }

    fn stop_matching(&self, wanted: impl Fn(&Running) -> bool) -> Option<StoppedOperation> {
        let running = self.lock();
        let running = running.as_ref().filter(|running| wanted(running))?;
        running.cancel.store(true, Ordering::SeqCst);
        if let Some(interrupt) = &running.interrupt {
            interrupt.interrupt();
        }
        Some(StoppedOperation(Arc::clone(running)))
    }

    /// `cancel_import`, `cancel_upgrade`: stops the running operation if it is
    /// a `kind` in a phase the user may stop, marking the stop as the user's.
    /// Does nothing otherwise. Returns whether it stopped one.
    pub fn stop_by_user(&self, kind: OperationKind) -> bool {
        let running = self.lock();
        let Some(running) = running.as_ref() else { return false };
        if running.kind != kind || !running.user_stoppable.load(Ordering::SeqCst) {
            return false;
        }
        running.user_stop.store(true, Ordering::SeqCst);
        running.cancel.store(true, Ordering::SeqCst);
        true
    }

    /// Waits up to `timeout` for `stopped` to end. Returns whether it has.
    pub fn wait_ended(&self, stopped: &StoppedOperation, timeout: Duration) -> bool {
        let running = self.lock();
        let (_running, waited) = self
            .ended
            .wait_timeout_while(running, timeout, |running| {
                running.as_ref().is_some_and(|current| Arc::ptr_eq(current, &stopped.0))
            })
            .expect("operations mutex poisoned");
        !waited.timed_out()
    }
}
