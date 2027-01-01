//! The open database, if any (003 research.md §13; 003 data-model.md "In memory:
//! the session"). Replaces feature 001's always-open `DbHandle`: every
//! command reaches the database through [`Session::read`] or
//! [`Session::write`], which refuse when nothing is open. There is still one
//! connection and no pool.

pub mod clock;
pub mod exchange;
pub mod fingerprint;
pub mod grants;
pub mod idle;
pub mod lifecycle;
pub mod operations;
pub mod pending;
mod rebuild;
pub mod scoped;
pub mod upgrade;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, InterruptHandle};
use serde::Serialize;

use crate::commands::CommandError;
use crate::commands::import_export::ImportSessionStore;
use crate::db;
use crate::models::database::{
    ChooserNotice, CloseReason, DatabaseNotes, Draft, IdlePauseReason, LockSettings,
    OpenedBackupNote, OperationKind, PendingState,
};
use crate::services::passphrase::Passphrase;
use crate::services::passphrase_dialog::Prompts;
use crate::services::preview::{Preview, PreviewLoading};
use crate::services::sandbox::Reach;
use clock::{Clock, SystemClock};
use fingerprint::{FileFingerprint, FingerprintCheck};
use idle::IdleClock;
use operations::{Operations, StoppedOperation};

/// An open database: its connection, holding the file's exclusive lock and
/// (inside SQLCipher) the derived key, and what the session knows about it.
/// The passphrase itself is not here: the backend never keeps one (003 FR-007).
pub struct OpenDatabase {
    pub conn: Connection,
    pub path: PathBuf,
    /// The file name without its extension.
    pub name: String,
    pub database_id: String,
    /// Stops a long statement on `conn` from another thread.
    pub interrupt: InterruptHandle,
    /// The open form's unsaved input, mirrored from the frontend and written
    /// only by a lock or an OS shutdown (003 research.md §16).
    pub staged_draft: Option<Draft>,
    /// Where the database's pending changes stand (003 FR-039; 008 FR-003,
    /// research.md §6): a row that waits to be resumed or discarded blocks
    /// collection commands (`Unresolved`); one resumed whose form hasn't
    /// opened yet stays and lets them through (`Resuming`).
    pub pending: PendingState,
    /// The file as this session last left it, to notice a take-over
    /// (003 research.md §6).
    pub fingerprint: FileFingerprint,
    /// The file stopped being reachable while open. Every later write is
    /// refused with `DATABASE_UNAVAILABLE`, whatever the fingerprint says
    /// once it is back, and the close writes nothing (003 research.md §6).
    pub storage_lost: bool,
    /// The notes this open reports once: a backup opened directly, a
    /// restore. `disk_encryption` is not used here: it is kept in the file.
    pub notes: DatabaseNotes,
    /// How this computer locks, for the idle clock (003 FR-034, 043 FR-001):
    /// the defaults until `lifecycle::prepare` sets the computer's own.
    pub lock_settings: LockSettings,
    /// The one open document preview, if any. It lives and dies with this
    /// value, so every path that drops the `OpenDatabase` (lock, close,
    /// switch, sleep, shutdown, quit) ends the preview too: its TIFF helper
    /// is killed, its PDF bytes zeroized and its surface closed (007 research.md
    /// §20).
    pub preview: Option<Preview>,
    /// The id the last `open_preview` of this open took. Ids count up by one
    /// within a session, so a request for a replaced preview is refused
    /// (007 data-model.md "Preview").
    pub preview_seq: u64,
    /// A TIFF's `Load` still under way, which `close_preview` can end
    /// without waiting for it.
    pub preview_loading: Option<PreviewLoading>,
    /// Which open or unlock of a database this is, from a counter that only
    /// goes up in this run (008 research.md §1). Every accessor compares it
    /// with the id a request named, under the session's mutex, so a command
    /// that asks the user something and acts on the answer afterwards acts
    /// only in the session that asked (008 research.md §2; 007 research.md
    /// §18). A passphrase change keeps it.
    pub session_id: SessionId,
    /// The user answered "Open in another app" in the native confirmation
    /// for a document during this open. It dies with this value, so a lock,
    /// close or switch forgets it, and is never written anywhere (007 FR-012,
    /// research.md §17).
    pub external_open_confirmed: bool,
    /// The imports of this open whose conflicts wait to be decided (issue
    /// #64). They hold the file's plaintext rows and its record ids, so they
    /// belong to this value and nothing else: any path that drops the
    /// `OpenDatabase` (lock, idle lock, close, switch, restore, take-over,
    /// sleep, shutdown) drops them, and a later open of the same file starts
    /// with none.
    pub imports: ImportSessionStore,
    /// The backups opened to restore records from (031). Keyed connections
    /// to decrypted views of other files, so they belong to this value and
    /// nothing else: whatever drops the `OpenDatabase` closes them and
    /// deletes any temporary copy. They hold no passphrase.
    pub restore_sources: crate::services::restore::RestoreSources,
    /// What this open knows of its linked copies (042): memory only, so every
    /// path that drops the `OpenDatabase` drops it, a comparison's scratch copy
    /// included.
    pub exchange: exchange::ExchangeState,
}

/// The last [`SessionId`] handed out.
static SESSION_IDS: AtomicU64 = AtomicU64::new(0);

/// Which open of a database a request belongs to (008 research.md §1,
/// data-model.md "SessionId"). Every open, unlock and restore gets a new
/// one from a counter that only goes up within a run, so an id is never
/// handed out twice. `0` is never issued and means "none".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct SessionId(u64);

impl SessionId {
    /// No session: nothing is open.
    pub const NONE: SessionId = SessionId(0);

    /// The id a request named, or `None` for `0`, which is never issued.
    pub fn from_request(raw: u64) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }

    /// The next id, which no earlier call returned.
    fn next() -> Self {
        Self(SESSION_IDS.fetch_add(1, Ordering::Relaxed) + 1)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// What a session knew about its open database when something was read from
/// it (see [`Session::read_stamped`]); the session itself is the id the
/// request named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenStamp {
    pub external_open_confirmed: bool,
}

impl OpenDatabase {
    /// Wraps a connection from `db::create_database` or `db::open_database`,
    /// taking the file's fingerprint as the open left it.
    pub fn new(conn: Connection, path: &Path) -> Result<Self, CommandError> {
        let database_id = db::read_database_id(&conn).map_err(CommandError::from)?;
        let has_pending: bool = conn
            .query_row("SELECT EXISTS (SELECT 1 FROM pending_changes)", [], |row| row.get(0))
            .map_err(CommandError::from_db)?;
        // Every open starts a row in `Unresolved`, even one a session ended
        // while `Resuming` (008 research.md §6).
        let pending = if has_pending { PendingState::Unresolved } else { PendingState::None };
        let fingerprint =
            FileFingerprint::capture(path).map_err(|_| CommandError::database_unavailable(path))?;
        let interrupt = conn.get_interrupt_handle();
        Ok(Self {
            conn,
            path: path.to_owned(),
            name: database_name(path),
            database_id,
            interrupt,
            staged_draft: None,
            pending,
            fingerprint,
            storage_lost: false,
            notes: DatabaseNotes::default(),
            lock_settings: LockSettings::default(),
            preview: None,
            preview_seq: 0,
            preview_loading: None,
            session_id: SessionId::next(),
            external_open_confirmed: false,
            imports: ImportSessionStore::new(),
            restore_sources: crate::services::restore::RestoreSources::default(),
            exchange: exchange::ExchangeState::default(),
        })
    }

    /// Ends the document preview now, whatever it is: a TIFF's load is
    /// stopped and its helper killed, a PDF's bytes are zeroized and its
    /// surface closed (007 research.md §20). Returns the preview that was open,
    /// so a PDF can hand its surface to the next one before it is dropped;
    /// a caller that holds the session's lock drops it after letting go.
    pub fn end_preview(&mut self) -> Option<Preview> {
        if let Some(loading) = self.preview_loading.take()
            && let Some(helper) = loading.helper
        {
            helper.shutdown();
        }
        self.preview.take()
    }
}

/// The tracked threads still running, in any session.
static TRACKED: AtomicUsize = AtomicUsize::new(0);

/// How long a process exit waits for them.
const EXIT_WAIT: Duration = Duration::from_secs(30);

/// One running tracked thread. An exit that tears SQLCipher down under one
/// crashes, so the first registers a wait that runs before that teardown.
struct Tracked;

impl Tracked {
    fn start() -> Self {
        static AT_EXIT: std::sync::Once = std::sync::Once::new();
        AT_EXIT.call_once(|| {
            // The C runtime's, on every platform (`libc` is a Unix-only
            // dependency).
            unsafe extern "C" {
                fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
            }
            // SAFETY: `wait_for_tracked` is a plain function that neither
            // unwinds nor touches anything but a static.
            unsafe { atexit(wait_for_tracked) };
        });
        TRACKED.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Tracked {
    fn drop(&mut self) {
        TRACKED.fetch_sub(1, Ordering::SeqCst);
    }
}

extern "C" fn wait_for_tracked() {
    let deadline = std::time::Instant::now() + EXIT_WAIT;
    while TRACKED.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A database's name: its file name without the extension.
pub fn database_name(path: &Path) -> String {
    path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Tauri state: the open database, or none, and where the session reports
/// what happens to it.
///
/// A handle to shared state, so it is cheap to clone: every clone is the same
/// session. The preview commands need an `Arc<Session>` for the threads that
/// outlive a call (007 research.md §8's hook timer), which a command gets from
/// [`Session::shared`].
#[derive(Clone)]
pub struct Session(Arc<SessionInner>);

impl std::ops::Deref for Session {
    type Target = SessionInner;

    fn deref(&self) -> &SessionInner {
        &self.0
    }
}

/// A reading of the waiting slot's generation (009 research.md §4 "The slot's
/// life"): how many times the slot has been dropped, up to then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwaitingGeneration(u64);

/// How many "Lock now"s, screen locks, sleeps and idle locks have come in this
/// run, read as an open, create, restore or upgrade begins: what it installs is locked if
/// one of them came meanwhile (code scanning alerts
/// plaintext-lifetime/cwe-367/src-tauri/src/commands/backups.rs#ops.restore_open and
/// plaintext-lifetime/cwe-362/src-tauri/src/session/lifecycle.rs#lifecycle.open).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockGeneration {
    user: u64,
    screen: u64,
    sleep: u64,
    idle: u64,
}

/// The session a restore let go of while it asks the keyring (003 FR-018): no
/// database is open, and the page still shows the ended one.
struct SteppedAway {
    id: SessionId,
    path: PathBuf,
    database_id: String,
    /// When the backup restored from was made.
    made_at: Option<String>,
    /// The locks that had come when the restore began.
    since: LockGeneration,
    /// This computer's lock settings.
    settings: LockSettings,
    /// The lock that sent the page to the chooser, if one has.
    left: Option<CloseReason>,
}

/// What [`Session::wait_stepped_back`] came to.
pub(crate) enum SteppedBack {
    /// No restore had stepped away.
    NoneAway,
    /// Every restore has stepped back, or the time is up.
    Done,
    /// Another database is the session's.
    Another(SessionId),
}

/// What a [`Session`] holds.
pub struct SessionInner {
    /// How many times something has had to wait for the database, and how many
    /// of those have since got it.
    arrived: AtomicU64,
    served: AtomicU64,
    open: Mutex<Option<OpenDatabase>>,
    /// The open database's [`SessionId`], or 0 (`SessionId::NONE`) with
    /// nothing open: set by `install`, cleared by `forget_open` and
    /// `forget_open_if`, which `take` calls.
    /// Read without the mutex, by work running outside it (008 research.md
    /// §1, §11); the accessors still compare under the mutex.
    current: AtomicU64,
    /// The [`SessionId`] in which the page has a record form open (042 FR-007),
    /// or 0. Outside the mutex, which a cycle holds while it reads, so that a
    /// form opened meanwhile is known before anything is applied.
    form_open: AtomicU64,
    events: Arc<dyn SessionEvents>,
    /// Where `open_document` puts decrypted copies, deleted at every close
    /// (003 FR-022). `None` where nothing makes them.
    opened_documents_dir: Option<PathBuf>,
    /// The web view data folders whose WebView2 crash reports are deleted
    /// with those copies (#166). Empty where nothing makes them.
    web_view_folders: Vec<PathBuf>,
    /// What this run may reach on the filesystem (011 research.md §5), the
    /// same value the commands get as state, so closes started by OS events
    /// and upgrades can ask it too.
    reach: Arc<Reach>,
    /// The database most recently closed in this run, which the chooser
    /// selects (003 FR-033).
    last_closed: Mutex<Option<PathBuf>>,
    /// The long-running operation, if any (003 research.md §13).
    operations: Arc<Operations>,
    clock: Arc<dyn Clock>,
    /// The idle lock's clock (003 research.md §15).
    idle: IdleClock,
    /// The path of the database last installed, readable while a running
    /// operation holds the session, for the first step of an immediate
    /// close (003 FR-037).
    open_path: Mutex<Option<PathBuf>>,
    /// A close under way, and whether a sleep or shutdown has turned it
    /// immediate (003 data-model.md "Session states and transitions").
    closing: Mutex<Closing>,
    /// Signaled when a close under way finishes.
    closing_changed: Condvar,
    /// The threads deleting closed restore sources' copies, kept so a close
    /// or shutdown can wait for them: a process that exits while one still
    /// runs can crash in the SQLCipher teardown (031 FR-029).
    source_drops: Mutex<Vec<std::thread::JoinHandle<()>>>,
    /// The database waiting for the answer to the upgrade question (009
    /// research.md §4). Separate from `open`, so no collection command, scoped
    /// or not, can reach it.
    awaiting_upgrade: Mutex<Option<AwaitingUpgrade>>,
    /// How many times the waiting slot has been dropped (the generation). Only
    /// raised, and only changed, under `awaiting_upgrade`'s mutex. A database
    /// goes into the slot, or back into it, only if the generation is still
    /// the one read before it left the slot or before its key was derived, so
    /// a sleep, screen lock or shutdown that found the slot empty still wins
    /// (009 research.md §4 "The slot's life").
    awaiting_drops: AtomicU64,
    /// The `awaitingId` of the `upgrade_database` call that took the waiting
    /// database out of the slot and is still working, or 0: what
    /// `cancel_upgrade` finds the backup it stops by.
    upgrading: AtomicU64,
    /// A screen lock came while `upgrade_database` worked (since Upgrade was
    /// chosen): set by `lifecycle::screen_locked`, cleared as the next
    /// `upgrade_database` takes the waiting database, read at the end of the
    /// upgrade to decide whether the database opens (009 research.md §5
    /// "Sleep and shutdown").
    screen_locked_in_upgrade: AtomicBool,
    /// The locks that have come, raised even with nothing open
    /// ([`LockGeneration`]). Its mutex is never held while another is taken.
    locks_seen: Mutex<LockGeneration>,
    /// The passphrase dialogs on the screen, which a screen lock, a sleep or
    /// the close of the database they are for takes down (003 FR-007).
    prompts: Prompts,
    /// The backup `check_backup` opened with the passphrase typed for it,
    /// kept while the restore's confirmation is asked (amended 2026-11-04 to
    /// 003 FR-007, as 009 research.md §4 keeps one for the upgrade question).
    backup_check: Mutex<Option<BackupCheckHeld>>,
    /// How many times the held check has been dropped by a screen lock, a
    /// sleep, a shutdown or a close (the generation). Only raised under
    /// `backup_check`'s mutex. A check is held only if the generation is
    /// still the one read before its passphrase was asked for, so one of
    /// those that came while the backup was being checked still wins, as for
    /// the upgrade slot (`awaiting_drops`).
    backup_check_drops: AtomicU64,
    /// The database an open last found marked open on another computer, and
    /// that computer's name, for the take-over dialog's words.
    open_elsewhere: Mutex<Option<(PathBuf, String)>>,
    /// The files dropped onto the main window and the chooser answers not yet
    /// used, each bound to the session it arrived in ([`grants`]).
    grants: Mutex<grants::Grants>,
    /// A restore's one-time notes that a lock closed the database before they
    /// were dismissed, by the database's id: put back at its next open in
    /// this run (#240). Only memory, and never a passphrase.
    kept_restore_notes: Mutex<HashMap<String, DatabaseNotes>>,
    /// One per restore from its [`Session::step_away`] to its
    /// [`Session::step_back`], the newest last.
    stepped_away: Mutex<Vec<SteppedAway>>,
    /// Signaled when `stepped_away` is emptied.
    stepped_back: Condvar,
}

/// A checked backup and its passphrase, waiting for the restore's
/// confirmation. Dropped, and its passphrase wiped, when the restore takes
/// it, at Cancel, and at a screen lock, a sleep, a shutdown or a close.
pub struct BackupCheckHeld {
    /// The `checkId` the restore answers with.
    pub id: SessionId,
    /// The backup, as `check_backup` was given it.
    pub backup_path: String,
    /// The damaged database it replaces, or the open session's id.
    pub target: HeldTarget,
    pub passphrase: Passphrase,
}

/// What a held check restores into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeldTarget {
    At(String),
    Open(SessionId),
}

/// A backup opened directly that needs an upgrade: its stamp is taken inside
/// the upgrade transaction, not before the question, so Cancel leaves the
/// file untouched and still a backup (009 research.md §8).
pub struct AwaitingBackupStamp {
    /// The identity the file gets, which the backup before the upgrade is
    /// named and stamped with.
    pub new_database_id: String,
    /// What `prepare` shows once the file has become a database of its own.
    pub note: OpenedBackupNote,
}

/// The database waiting for the answer to the upgrade question (009 FR-010, data-model.md
/// "AwaitingUpgrade"): keyed and holding the file's exclusive lock, with
/// nothing written. Dropping it closes the connection, which releases the lock
/// and clears the key.
pub struct AwaitingUpgrade {
    /// The `awaitingId` the chooser answers with.
    pub id: SessionId,
    pub conn: Connection,
    pub path: PathBuf,
    pub name: String,
    pub database_id: String,
    /// The step names to apply, in order.
    pub steps_due: Vec<&'static str>,
    /// The open marker found at the question, compared again at Upgrade.
    pub marker_seen: db::SeenMarker,
    pub backup_stamp: Option<AwaitingBackupStamp>,
    /// A typed passphrase the open will save or refresh in the keyring once
    /// the upgrade succeeds (003 FR-017, FR-018); zeroized when dropped.
    pub save_passphrase: Option<Passphrase>,
    /// The database's backup location, resolved for this computer.
    pub backup_folder: PathBuf,
    /// The backup location is the default one, made when missing.
    pub backup_folder_is_default: bool,
    /// The last input while it waits, or the moment it went into the slot; its
    /// idle time runs from here (009 FR-010). Set by the slot.
    pub last_input: Timestamp,
}

/// A close under way.
#[derive(Default)]
pub(crate) struct Closing {
    /// A normal close of the database at this path has taken it out of the
    /// session and is finishing on its own thread (its backup).
    pub(crate) normal: Option<PathBuf>,
    /// The id of the session that normal close is ending, for the events
    /// an immediate close announces meanwhile (`SessionId::NONE` with none).
    pub(crate) normal_id: SessionId,
    /// An immediate close has begun (003 FR-037's step 1) and not finished.
    pub(crate) immediate: Option<ImmediateClose>,
    /// A quit came while that normal close was under way, so it starts or
    /// finishes no rebuild (#417).
    pub(crate) quitting: bool,
    /// The send of a linked copy's changes a normal close is making (042
    /// FR-011). It takes no operation slot, so another operation can't hold
    /// it up.
    pub(crate) send: Option<CloseSend>,
}

/// What an immediate close stops that send with.
pub(crate) struct CloseSend {
    pub(crate) canceled: Arc<AtomicBool>,
    pub(crate) interrupt: InterruptHandle,
}

/// An immediate close, from its first step to its last.
pub(crate) struct ImmediateClose {
    pub(crate) path: PathBuf,
    /// The operation its first step stopped.
    pub(crate) stopped: Option<StoppedOperation>,
    /// Steps 2 to 5 have been taken on by a thread, which the others wait
    /// for.
    pub(crate) completing: bool,
}

impl Default for Session {
    /// A session that reports to no one, for tests of its guards.
    fn default() -> Self {
        Self::new(Arc::new(NoEvents), None, Arc::new(Reach::Unconfined))
    }
}

impl Session {
    pub fn new(
        events: Arc<dyn SessionEvents>,
        opened_documents_dir: Option<PathBuf>,
        reach: Arc<Reach>,
    ) -> Self {
        Self(Arc::new(SessionInner {
            open: Mutex::new(None),
            current: AtomicU64::new(0),
            form_open: AtomicU64::new(0),
            events,
            opened_documents_dir,
            web_view_folders: Vec::new(),
            reach,
            last_closed: Mutex::new(None),
            operations: Arc::default(),
            clock: Arc::new(SystemClock),
            idle: IdleClock::default(),
            open_path: Mutex::new(None),
            closing: Mutex::new(Closing::default()),
            closing_changed: Condvar::new(),
            source_drops: Mutex::new(Vec::new()),
            awaiting_upgrade: Mutex::new(None),
            awaiting_drops: AtomicU64::new(0),
            arrived: AtomicU64::new(0),
            served: AtomicU64::new(0),
            upgrading: AtomicU64::new(0),
            screen_locked_in_upgrade: AtomicBool::new(false),
            locks_seen: Mutex::default(),
            prompts: Prompts::default(),
            backup_check: Mutex::new(None),
            backup_check_drops: AtomicU64::new(0),
            open_elsewhere: Mutex::new(None),
            grants: Mutex::default(),
            kept_restore_notes: Mutex::new(HashMap::new()),
            stepped_away: Mutex::new(Vec::new()),
            stepped_back: Condvar::new(),
        }))
    }

    /// The same session on another clock, for the tests. Before any clone of
    /// it exists.
    pub fn with_clock(self, clock: Arc<dyn Clock>) -> Self {
        let Ok(inner) = Arc::try_unwrap(self.0) else {
            panic!("a session that has been cloned can't change its clock");
        };
        Self(Arc::new(SessionInner { clock, ..inner }))
    }

    /// The same session, deleting the WebView2 crash reports in the web view
    /// data `folders` at every close (#166). Before any clone of it exists.
    pub fn with_web_view_folders(self, folders: Vec<PathBuf>) -> Self {
        let Ok(inner) = Arc::try_unwrap(self.0) else {
            panic!("a session that has been cloned can't change its web view folders");
        };
        Self(Arc::new(SessionInner { web_view_folders: folders, ..inner }))
    }

    /// Closes every backup opened to restore records from, deleting any
    /// temporary copy, and tells the page when there were any (031 FR-029).
    /// A screen lock calls it even when the database stays open, and a sleep
    /// before it locks, as they drop a held backup check: a source holds a key and a decrypted
    /// view of another file, and so does a held comparison with another copy
    /// (042 FR-025). The sources go out of the session's mutex before
    /// they are dropped, so securely deleting a large copy never holds it.
    /// A running operation holds the mutex, and a sleep must stop it before
    /// anything waits for it: so when it is held this closes the sources from
    /// a thread of its own, as soon as it is free.
    pub fn close_restore_sources(&self, reason: &str) {
        // A backup still being opened (an older one is copied and upgraded
        // first) is no source yet, but holds its key and a copy: stop it too.
        self.stop_restore_source_open();
        let taken = match self.open.try_lock() {
            Ok(mut open) => open.as_mut().map(take_held),
            Err(std::sync::TryLockError::WouldBlock) => {
                let session = self.shared();
                let reason = reason.to_owned();
                self.spawn_tracked(move || {
                    let taken = {
                        let mut open = session.lock();
                        open.as_mut().map(take_held)
                    };
                    session.announce_closed_sources(taken.unwrap_or_default(), &reason);
                });
                return;
            }
            Err(std::sync::TryLockError::Poisoned(_)) => panic!("session mutex poisoned"),
        };
        self.announce_closed_sources(taken.unwrap_or_default(), reason);
    }

    /// Asks a running `OpenRestoreSource` to stop (031 FR-029): its copy checks
    /// for the stop once per chunk, and its check and upgrade are interrupted
    /// ([`crate::db::stoppable`]). Does nothing when another operation, or
    /// none, is running.
    pub fn stop_restore_source_open(&self) -> Option<StoppedOperation> {
        self.operations().stop_kind(OperationKind::OpenRestoreSource)
    }

    fn announce_closed_sources(&self, taken: Held, reason: &str) {
        let (taken, compare) = taken;
        if let Some(compare) = compare {
            // Its scratch copy is securely deleted on a thread of its own too.
            self.drop_in_background(compare);
            self.events().emit("compare:ended", serde_json::json!({ "reason": reason }));
        }
        if !taken.is_empty() {
            // Securely deleting a large temporary copy takes a while, and a
            // sleep or shutdown can't wait for it before the lock: a thread
            // of its own drops them (a killed run's copy is swept at the next
            // start, 031 research.md §2).
            self.drop_in_background(taken);
            self.events().emit("restore_sources:closed", serde_json::json!({ "reason": reason }));
        }
    }

    /// The session this handle is a handle to, as an `Arc` of its own.
    pub fn shared(&self) -> Arc<Session> {
        Arc::new(self.clone())
    }
}

/// What a screen lock or a sleep takes out of an open database before any lock:
/// its restore sources and its held comparison with another copy.
type Held = (
    Vec<crate::services::restore::RestoreSource>,
    Option<crate::commands::linked_copies::CompareHeld>,
);

fn take_held(open: &mut OpenDatabase) -> Held {
    let compare = open.exchange.compare.take();
    // What waited on the comparison is read at the next listing.
    if compare.is_some() {
        open.exchange.folder_names = None;
    }
    (open.restore_sources.take_all(), compare)
}

impl SessionInner {
    /// Notes whether a record form is open in the session `id` (042 FR-007).
    /// Returns whether one was noted before.
    pub(crate) fn set_record_form_open(
        &self,
        id: SessionId,
        open: bool,
    ) -> Result<bool, CommandError> {
        if self.current_id() != id {
            return Err(CommandError::database_closed());
        }
        Ok(if open {
            self.form_open.swap(id.get(), Ordering::SeqCst) == id.get()
        } else {
            self.form_open.compare_exchange(id.get(), 0, Ordering::SeqCst, Ordering::SeqCst).is_ok()
        })
    }

    pub(crate) fn record_form_open(&self, id: SessionId) -> bool {
        self.form_open.load(Ordering::SeqCst) == id.get()
    }

    /// What this run may reach (011 research.md §5).
    pub fn reach(&self) -> &Arc<Reach> {
        &self.reach
    }

    pub fn operations(&self) -> &Operations {
        &self.operations
    }

    /// The registry itself, for whatever stops operations from another
    /// thread (a skip, a sleep).
    pub fn operations_handle(&self) -> Arc<Operations> {
        Arc::clone(&self.operations)
    }

    /// The open database's session id, or `SessionId::NONE`, without
    /// waiting on the session's mutex (a close may hold it for a while).
    pub fn current_id(&self) -> SessionId {
        SessionId(self.current.load(Ordering::SeqCst))
    }

    /// Whether a close or a lock is under way, for work outside the session's
    /// mutex that must send nothing once one has begun.
    pub(crate) fn is_closing(&self) -> bool {
        let closing = self.closing();
        closing.normal.is_some() || closing.immediate.is_some()
    }

    pub fn clock(&self) -> &dyn Clock {
        &*self.clock
    }

    pub fn idle(&self) -> &IdleClock {
        &self.idle
    }

    /// The passphrase dialogs on the screen.
    pub fn prompts(&self) -> &Prompts {
        &self.prompts
    }

    /// The held check's generation now, read before a backup's passphrase
    /// is asked for and passed to [`hold_backup_check`](Self::hold_backup_check).
    pub fn backup_check_generation(&self) -> u64 {
        self.backup_check_drops.load(Ordering::SeqCst)
    }

    /// Keeps a checked backup's passphrase for its restore, under a new
    /// `checkId`, in place of any held before, unless the check has been
    /// dropped since `generation` was read: the passphrase is wiped instead,
    /// and `None` returned.
    pub fn hold_backup_check(
        &self,
        backup_path: String,
        target: HeldTarget,
        passphrase: Passphrase,
        generation: u64,
    ) -> Option<SessionId> {
        let mut slot = self.backup_check.lock().expect("session mutex poisoned");
        if self.backup_check_drops.load(Ordering::SeqCst) != generation {
            drop(slot);
            drop(passphrase);
            return None;
        }
        let id = SessionId::next();
        let replaced = slot.replace(BackupCheckHeld { id, backup_path, target, passphrase });
        drop(slot);
        drop(replaced);
        Some(id)
    }

    /// The check held under `id`, taken out of the session.
    pub fn take_backup_check(&self, id: SessionId) -> Option<BackupCheckHeld> {
        let mut slot = self.backup_check.lock().expect("session mutex poisoned");
        if slot.as_ref().is_some_and(|held| held.id == id) { slot.take() } else { None }
    }

    /// Drops the held check, if any, wiping its passphrase.
    pub fn drop_backup_check(&self) {
        let dropped = {
            let mut slot = self.backup_check.lock().expect("session mutex poisoned");
            self.backup_check_drops.fetch_add(1, Ordering::SeqCst);
            slot.take()
        };
        drop(dropped);
    }

    /// Notes that an open or an upgrade found `path` (as `Reach::check`
    /// returned it) marked open on `machine_name`.
    /// Records the files of a drop onto the main window for the open session
    /// (code scanning alert `paths/cwe-73` on `add_document_from_path`). With
    /// nothing open there is nothing to attach them to, and they are not kept.
    pub fn record_drop(&self, paths: Vec<PathBuf>) {
        let id = self.current_id();
        if id == SessionId::NONE {
            return;
        }
        let now = self.clock.now().timestamp();
        self.grants().record_drop(id, paths, now);
    }

    /// Takes one drop of `path` in session `id`: refused with a fixed
    /// `VALIDATION_ERROR` unless the user dropped that file in this session
    /// moments ago, before anything looks at the file.
    pub fn take_drop(&self, id: SessionId, path: &Path) -> Result<PathBuf, CommandError> {
        let now = self.clock.now().timestamp();
        self.grants().take_drop(id, path, now)
    }

    /// Keeps the drops of session `id` while the user is asked how to store
    /// photos (040 research.md §2).
    pub fn hold_drops(&self, id: SessionId) {
        let now = self.clock.now().timestamp();
        self.grants().hold_drops(id, now);
    }

    /// Gives the held drops of session `id` one more lifetime.
    pub fn renew_drops(&self, id: SessionId) {
        let now = self.clock.now().timestamp();
        self.grants().renew_drops(id, now);
    }

    /// Holds what the user picked in a chooser Rust opened for session `id`,
    /// and returns the token the page answers with.
    pub fn hold_pick(
        &self,
        id: SessionId,
        kind: grants::PickKind,
        path: PathBuf,
    ) -> Result<String, CommandError> {
        let token = db::random_hex(16).map_err(|err| {
            log::error!("could not make a chooser token: {err}");
            CommandError::new("INTERNAL_ERROR", "Something went wrong. Please try again.")
        })?;
        Ok(self.grants().hold_pick(id, kind, path, token))
    }

    /// Takes the chooser answer held under `token` for session `id`: refused
    /// with a fixed `VALIDATION_ERROR` when there is none.
    pub fn take_pick(
        &self,
        id: SessionId,
        kind: grants::PickKind,
        token: &str,
    ) -> Result<PathBuf, CommandError> {
        self.grants().take_pick(id, kind, token)
    }

    /// Takes the chooser answer held for session `id` whose path is `path`,
    /// and returns its token: refused with a fixed `VALIDATION_ERROR` when
    /// there is none.
    pub fn take_pick_at(
        &self,
        id: SessionId,
        kind: grants::PickKind,
        path: &Path,
    ) -> Result<String, CommandError> {
        self.grants().take_pick_at(id, kind, path)
    }

    /// Whether the database waiting for the upgrade question is the one
    /// under `id`.
    pub fn is_awaiting(&self, id: SessionId) -> bool {
        self.awaiting().as_ref().is_some_and(|waiting| waiting.id == id)
    }

    /// Puts back a chooser answer [`take_pick`](Self::take_pick) took for an
    /// operation that then failed, under the same token, while session `id`
    /// is still the open one.
    pub fn put_back_pick(
        &self,
        id: SessionId,
        kind: grants::PickKind,
        token: String,
        path: PathBuf,
    ) {
        if self.current_id() == id {
            self.grants().hold_pick(id, kind, path, token);
        }
    }

    fn grants(&self) -> MutexGuard<'_, grants::Grants> {
        self.grants.lock().expect("session mutex poisoned")
    }

    pub fn note_open_elsewhere(&self, path: &Path, machine_name: &str) {
        *self.open_elsewhere.lock().expect("session mutex poisoned") =
            Some((path.to_owned(), machine_name.to_owned()));
    }

    /// The computer an open or an upgrade last found `path` marked open on.
    pub fn open_elsewhere(&self, path: &Path) -> Option<String> {
        let found = self.open_elsewhere.lock().expect("session mutex poisoned");
        found.as_ref().filter(|(seen, _)| seen == path).map(|(_, machine)| machine.clone())
    }

    /// The one place the session's mutex is waited for. While it is taken the
    /// wait goes through [`SessionEvents::waiting`], so that a waiting command
    /// can give up its worker thread and *Lock now* still be run.
    fn lock(&self) -> MutexGuard<'_, Option<OpenDatabase>> {
        if let Ok(guard) = self.open.try_lock() {
            return guard;
        }
        let mut guard = None;
        // Counted before it is said, for [`Self::let_waiters_in`].
        self.arrived.fetch_add(1, Ordering::SeqCst);
        self.events().waiting(&mut || {
            guard = Some(self.open.lock().expect("session mutex poisoned"));
            self.served.fetch_add(1, Ordering::SeqCst);
        });
        guard.expect("`waiting` runs the wait")
    }

    /// Whether something waits for the open database.
    pub(crate) fn anyone_waiting(&self) -> bool {
        self.served.load(Ordering::SeqCst) < self.arrived.load(Ordering::SeqCst)
    }

    /// Called without the session held, by work done in steps: returns once
    /// whatever already waits for the database has had it. Releasing the mutex
    /// alone would let this thread take it straight back.
    pub(crate) fn let_waiters_in(&self) {
        let waiting = self.arrived.load(Ordering::SeqCst);
        while self.served.load(Ordering::SeqCst) < waiting && !self.open.is_poisoned() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The open database, unless an immediate close has begun: from its
    /// first step no command reaches the database (003 FR-037).
    fn open_guard(&self) -> Result<MutexGuard<'_, Option<OpenDatabase>>, CommandError> {
        let guard = self.lock();
        if self.closing_immediately() {
            return Err(CommandError::database_closed());
        }
        Ok(guard)
    }

    /// The open database, only if it is the session `id`, which is compared
    /// under the session's mutex, before anything else: another session
    /// open, nothing open and an immediate close under way are all
    /// `DATABASE_CLOSED` (008 research.md §2, FR-004). The guard is held for
    /// the caller's work, so a close can't come between the check and it.
    fn open_guard_of(
        &self,
        id: SessionId,
    ) -> Result<MutexGuard<'_, Option<OpenDatabase>>, CommandError> {
        let guard = self.open_guard()?;
        match guard.as_ref() {
            Some(open) if open.session_id == id => Ok(guard),
            _ => Err(CommandError::database_closed()),
        }
    }

    /// Holds the session `id` for a whole operation that closes and reopens
    /// the database in between (a restore), so no command runs against it
    /// half-way. `DATABASE_CLOSED` once an immediate close has begun, or
    /// when `id` isn't the open session.
    pub(crate) fn hold(
        &self,
        id: SessionId,
    ) -> Result<MutexGuard<'_, Option<OpenDatabase>>, CommandError> {
        self.open_guard_of(id)
    }

    /// Holds the session whatever is under way, for the close itself.
    pub(crate) fn hold_for_close(&self) -> MutexGuard<'_, Option<OpenDatabase>> {
        self.lock()
    }

    pub(crate) fn closing(&self) -> MutexGuard<'_, Closing> {
        self.closing.lock().expect("session mutex poisoned")
    }

    /// Tells whoever waits for a close under way that it has moved on.
    pub(crate) fn closing_changed(&self) {
        self.closing_changed.notify_all();
    }

    /// Drops `value` on a thread of its own, which [`Self::wait_restore_drops`]
    /// waits for.
    pub fn drop_in_background<T: Send + 'static>(&self, value: T) {
        self.spawn_tracked(move || drop(value));
    }

    /// Runs `work` on a thread of its own, which [`Self::wait_restore_drops`]
    /// waits for. Finished threads are forgotten as each new one starts.
    /// A process exit waits for them too.
    pub fn spawn_tracked(&self, work: impl FnOnce() + Send + 'static) {
        let running = Tracked::start();
        let mut drops = self.source_drops.lock().expect("session mutex poisoned");
        drops.retain(|handle| !handle.is_finished());
        drops.push(std::thread::spawn(move || {
            let _running = running;
            work();
        }));
    }

    /// Waits up to `timeout` for the threads deleting closed restore sources.
    /// Returns whether none is left running.
    pub fn wait_restore_drops(&self, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let mut drops = self.source_drops.lock().expect("session mutex poisoned");
            drops.retain(|handle| !handle.is_finished());
            if drops.is_empty() {
                return true;
            }
            drop(drops);
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits up to `timeout` for the close under way, if any, to finish, and
    /// for the closed restore sources' copies to be deleted.
    /// Returns whether nothing is closing any more.
    pub(crate) fn wait_closed(&self, timeout: Duration) -> bool {
        self.wait_restore_drops(timeout);
        let closing = self.closing();
        let (_closing, waited) = self
            .closing_changed
            .wait_timeout_while(closing, timeout, |closing| {
                closing.normal.is_some() || closing.immediate.is_some()
            })
            .expect("session mutex poisoned");
        !waited.timed_out()
    }

    /// A sleep, shutdown or quit came during the close under way, which
    /// then leaves the file as it is (#417).
    pub fn abandons_rebuild(&self) -> bool {
        let closing = self.closing();
        closing.immediate.is_some() || closing.quitting
    }

    /// An immediate close has begun and not finished.
    pub fn closing_immediately(&self) -> bool {
        self.closing().immediate.is_some()
    }

    /// The path of the database last made the open one, if it is still
    /// open as far as the session knows.
    pub fn open_path(&self) -> Option<PathBuf> {
        self.open_path.lock().expect("session mutex poisoned").clone()
    }

    /// An operation that closed and reopened the database in place (a
    /// restore, a passphrase change) put `open` back: the idle time starts
    /// again, and its session id is the current one (a restore's is new, a
    /// passphrase change's is the one it had).
    pub(crate) fn reinstalled(&self, open: &OpenDatabase) {
        self.current.store(open.session_id.get(), Ordering::SeqCst);
        self.idle.start(open.lock_settings.clone(), self.clock.now().timestamp());
    }

    pub fn events(&self) -> &dyn SessionEvents {
        &*self.events
    }

    /// Runs a query against the open database, if it is the session `id`
    /// (every accessor below does the same: the id is compared under the
    /// session's mutex, before the fingerprint check and before `query`
    /// runs, and a mismatch or nothing open is `DATABASE_CLOSED` with
    /// nothing run).
    ///
    /// Collection commands are refused with `PENDING_CHANGES_UNRESOLVED`
    /// while the database's pending changes wait to be resumed or discarded
    /// (003 FR-039; `PendingState::Unresolved`, and not once they are being
    /// resumed), and this and [`write`](Self::write) are how they reach it.
    pub fn read<T>(
        &self,
        id: SessionId,
        query: impl FnOnce(&Connection) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut open = self.open_guard_of(id)?;
        let open = open.as_mut().ok_or_else(CommandError::database_closed)?;
        if open.pending == PendingState::Unresolved {
            return Err(CommandError::pending_changes_unresolved());
        }
        let result = query(&open.conn);
        storage_lost_if_unreachable(open, result)
    }

    /// [`read`](Self::read), and the [`OpenStamp`] of the open it read from,
    /// for a command that acts on the open later (`open_document`).
    pub fn read_stamped<T>(
        &self,
        id: SessionId,
        query: impl FnOnce(&Connection) -> Result<T, CommandError>,
    ) -> Result<(T, OpenStamp), CommandError> {
        let mut open = self.open_guard_of(id)?;
        let open = open.as_mut().ok_or_else(CommandError::database_closed)?;
        if open.pending == PendingState::Unresolved {
            return Err(CommandError::pending_changes_unresolved());
        }
        let stamp = OpenStamp { external_open_confirmed: open.external_open_confirmed };
        let result = query(&open.conn);
        storage_lost_if_unreachable(open, result).map(|value| (value, stamp))
    }

    /// Runs anything that changes the open database, after checking that
    /// the file at its path is still the one this session last wrote
    /// (003 FR-032, research.md §6):
    /// - replaced, or changed by someone else: another computer has taken
    ///   the database over. Nothing is written, and the session closes
    ///   without writing anything more (`DATABASE_TAKEN_OVER`).
    /// - unreachable: its drive or network share has gone. Nothing is
    ///   written, and the session stays open but refuses every later write
    ///   (`DATABASE_UNAVAILABLE`), since a remounted drive can come back
    ///   looking replaced.
    ///
    /// The fingerprint is refreshed afterwards, so this session's own writes
    /// never look like someone else's.
    pub fn write<T>(
        &self,
        id: SessionId,
        change: impl FnOnce(&Connection) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.write_checked(id, true, |open| change(&open.conn))
    }

    /// [`write`](Self::write), for a change that also needs what the open
    /// itself keeps (an import's held conflicts, [`OpenDatabase::imports`]):
    /// they are reached only through the open that made them.
    pub fn write_open<T>(
        &self,
        id: SessionId,
        change: impl FnOnce(&OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.write_checked(id, true, |open| change(open))
    }

    /// Like [`write`](Self::write), for the session's own housekeeping (a
    /// dismissed note, resolving pending changes), which unresolved pending
    /// changes don't hold up.
    pub fn write_housekeeping<T>(
        &self,
        id: SessionId,
        change: impl FnOnce(&Connection) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.write_checked(id, false, |open| change(&open.conn))
    }

    /// The one place a write is checked. `collection` is false for the
    /// session's own housekeeping, which unresolved pending changes don't
    /// hold up; `change` may alter what the session keeps about the open
    /// (resolving pending changes does).
    fn write_checked<T>(
        &self,
        id: SessionId,
        collection: bool,
        change: impl FnOnce(&mut OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.write_checked_with(id, collection, true, change)
    }

    /// [`write_open`](Self::write_open) for what is no save of the collection,
    /// a trial run that is always rolled back (032 `check_import`) or the
    /// content hashes linked copies keep (042 SC-007): the file may be touched
    /// while it runs, so it is checked first and its fingerprint refreshed
    /// after, but the save is not recorded as one by this version.
    pub fn trial_open<T>(
        &self,
        id: SessionId,
        change: impl FnOnce(&OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        self.write_checked_with(id, true, false, |open| change(open))
    }

    fn write_checked_with<T>(
        &self,
        id: SessionId,
        collection: bool,
        record_version: bool,
        change: impl FnOnce(&mut OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut guard = self.open_guard_of(id)?;
        let open = guard.as_mut().ok_or_else(CommandError::database_closed)?;
        if collection && open.pending == PendingState::Unresolved {
            return Err(CommandError::pending_changes_unresolved());
        }
        if open.storage_lost {
            return Err(CommandError::database_unavailable(&open.path));
        }
        match open.fingerprint.check(&open.path) {
            FingerprintCheck::Same => {}
            FingerprintCheck::Replaced => {
                let open = guard.take().expect("checked above");
                drop(guard);
                lifecycle::close_taken_over(self, open);
                return Err(CommandError::database_taken_over());
            }
            FingerprintCheck::Unreachable => {
                log::warn!("{} can no longer be reached", crate::logging::place(&open.path));
                open.storage_lost = true;
                return Err(CommandError::database_unavailable(&open.path));
            }
        }
        let changes_before = open.conn.total_changes();
        let result = change(open);
        let result = storage_lost_if_unreachable(open, result);
        // 008 FR-015: a write that changed rows (a trigger's included) is a
        // save by this version, even when it then returns an error: an import
        // stopped or failed part-way has committed its earlier batches.
        // shortcut: a failed write that rolled everything back also counts
        // (SQLite's total never goes down), so it records the version too.
        if record_version
            && !open.storage_lost
            && open.conn.total_changes() != changes_before
            && let Err(err) = db::record_saved_version(&open.conn)
        {
            log::warn!("could not record the saving version: {}", crate::logging::db_error(&err));
        }
        // 042 FR-004: a save starts the quiet stretch after which changes are sent.
        if record_version && !open.storage_lost && open.conn.total_changes() != changes_before {
            open.exchange.note_saved(self.clock.now().timestamp().as_second());
        }
        if open.exchange.sent.take() {
            open.exchange.saved_since_write = false;
        }
        if !open.storage_lost {
            match FileFingerprint::capture(&open.path) {
                Ok(fingerprint) => open.fingerprint = fingerprint,
                Err(err) => {
                    log::warn!(
                        "{} can no longer be reached: {err}",
                        crate::logging::place(&open.path)
                    );
                    open.storage_lost = true;
                }
            }
        }
        result
    }

    /// Runs `look` against the open database itself, for the session's own
    /// commands (its status, its notes), which describe the database rather
    /// than read the collection.
    pub fn inspect<T>(
        &self,
        id: SessionId,
        look: impl FnOnce(&OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let open = self.open_guard_of(id)?;
        look(open.as_ref().ok_or_else(CommandError::database_closed)?)
    }

    /// Like [`inspect`](Self::inspect), for what the session itself keeps
    /// about the open database (its notes, a confirmation, a copy outside
    /// the database), never the file. Unlike [`write`](Self::write) it
    /// neither checks the file's fingerprint nor refuses while pending
    /// changes wait. `open_document` writes a decrypted copy through it:
    /// a close or lock takes the same lock before it clears the copies
    /// folder, so what is written there is either cleared by it or never
    /// written (007 research.md §18).
    pub fn inspect_mut<T>(
        &self,
        id: SessionId,
        change: impl FnOnce(&mut OpenDatabase) -> Result<T, CommandError>,
    ) -> Result<T, CommandError> {
        let mut open = self.open_guard_of(id)?;
        change(open.as_mut().ok_or_else(CommandError::database_closed)?)
    }

    pub fn is_open(&self) -> bool {
        self.lock().is_some()
    }

    /// Makes `open` the session's database, and starts the idle clock on
    /// this computer's lock settings.
    pub fn install(&self, mut open: OpenDatabase) {
        let kept = self
            .kept_restore_notes
            .lock()
            .expect("session mutex poisoned")
            .remove(&open.database_id);
        if let Some(kept) = kept
            && open.notes.restored_with_passphrase_of.is_none()
            && open.notes.damaged_file_kept_at.is_none()
        {
            open.notes.restored_with_passphrase_of = kept.restored_with_passphrase_of;
            open.notes.damaged_file_kept_at = kept.damaged_file_kept_at;
        }
        let mut slot = self.lock();
        self.idle.start(open.lock_settings.clone(), self.clock.now().timestamp());
        *self.open_path.lock().expect("session mutex poisoned") = Some(open.path.clone());
        self.current.store(open.session_id.get(), Ordering::SeqCst);
        *slot = Some(open);
    }

    /// Removes the open database from the session, for a close: from here
    /// on every command is refused with `DATABASE_CLOSED`. Only the session
    /// `id`: another session open, or nothing, is `None`, compared under the
    /// mutex, so a late close can't end the session opened after it
    /// (008 research.md §2).
    pub fn take(&self, id: SessionId) -> Option<OpenDatabase> {
        let taken = {
            let mut slot = self.lock();
            if slot.as_ref().is_none_or(|open| open.session_id != id) {
                return None;
            }
            slot.take()
        };
        #[cfg(feature = "upgrade-test-steps")]
        if let Some(open) = &taken {
            crate::db::upgrade::testing::session_clear(
                &open.path,
                crate::db::upgrade::testing::Clearing::Take,
            );
        }
        self.forget_open_if(id);
        taken
    }

    /// A lock is closing `open`: its restore notes not yet dismissed are kept
    /// for its next open (#240).
    pub(crate) fn keep_restore_notes(&self, open: &OpenDatabase) {
        let notes = &open.notes;
        if notes.restored_with_passphrase_of.is_some() || notes.damaged_file_kept_at.is_some() {
            let kept = DatabaseNotes {
                restored_with_passphrase_of: notes.restored_with_passphrase_of.clone(),
                damaged_file_kept_at: notes.damaged_file_kept_at.clone(),
                ..DatabaseNotes::default()
            };
            self.kept_restore_notes
                .lock()
                .expect("session mutex poisoned")
                .insert(open.database_id.clone(), kept);
        }
    }

    /// Ends the open database's preview, if one is open, before anything else
    /// of a close is announced: the surface is gone from the screen and the
    /// helper dead by then (007 FR-014, SC-006). For a close that has begun but
    /// has not yet taken the database (an immediate one). The preview is
    /// dropped outside the session's lock.
    pub(crate) fn end_preview(&self) {
        let ended = self.lock().as_mut().and_then(OpenDatabase::end_preview);
        drop(ended);
    }

    /// Nothing is open any more, however it closed: the idle clock stops,
    /// and the dialogs asked for the open database go with it, as does a
    /// backup checked to restore over it (only one is ever open).
    ///
    /// For a caller that holds the slot itself, so nothing can be installed
    /// meanwhile; any other uses [`Self::forget_open_if`].
    pub(crate) fn forget_open(&self) {
        self.current.store(0, Ordering::SeqCst);
        self.clear_open_state();
    }

    /// [`Self::forget_open`] for the session `id` only: with the slot held,
    /// the state is cleared when `id` is still the current session, so a
    /// database installed since keeps its own. Whether it was cleared.
    pub(crate) fn forget_open_if(&self, id: SessionId) -> bool {
        let _slot = self.lock();
        if self.current.compare_exchange(id.get(), 0, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return false;
        }
        self.clear_open_state();
        true
    }

    fn clear_open_state(&self) {
        self.idle.stop();
        *self.open_path.lock().expect("session mutex poisoned") = None;
        self.prompts.dismiss_bound();
        self.grants().clear();
        let dropped = {
            let mut slot = self.backup_check.lock().expect("session mutex poisoned");
            self.backup_check_drops.fetch_add(1, Ordering::SeqCst);
            let for_open =
                slot.as_ref().is_some_and(|check| matches!(check.target, HeldTarget::Open(_)));
            if for_open { slot.take() } else { None }
        };
        drop(dropped);
    }

    fn awaiting(&self) -> MutexGuard<'_, Option<AwaitingUpgrade>> {
        self.awaiting_upgrade.lock().expect("session mutex poisoned")
    }

    /// The slot's generation now. Taking the slot's guard is the proof that
    /// the mutex is held.
    fn generation(&self, _slot: &MutexGuard<'_, Option<AwaitingUpgrade>>) -> AwaitingGeneration {
        AwaitingGeneration(self.awaiting_drops.load(Ordering::SeqCst))
    }

    /// Puts a database that needs an upgrade in the waiting slot, in place of
    /// any other (009 research.md §4), if the slot has not been dropped since
    /// `generation` was read. Otherwise a sleep, screen lock, shutdown or
    /// another open came while its key was being derived: the database is
    /// dropped instead (its connection closes and the passphrase to be saved
    /// is zeroized). Returns whether it is waiting.
    pub(crate) fn wait_for_upgrade(
        &self,
        mut waiting: AwaitingUpgrade,
        generation: AwaitingGeneration,
    ) -> bool {
        waiting.last_input = self.clock().now().timestamp();
        let (replaced, unplaced) = {
            let mut slot = self.awaiting();
            if self.generation(&slot) == generation {
                (slot.replace(waiting), None)
            } else {
                (None, Some(waiting))
            }
        };
        // Connections close outside the slot's lock.
        let placed = unplaced.is_none();
        drop(replaced);
        drop(unplaced);
        placed
    }

    /// Drops the waiting database, if there is one: its connection closes, the
    /// file's lock is released and the key cleared, and nothing was written.
    /// Called when any open, create or restore begins, at quit, sleep, wake,
    /// screen lock and shutdown (009 research.md §4). Raises the slot's generation,
    /// and returns the new one: what an open that begins here passes to
    /// [`wait_for_upgrade`](Self::wait_for_upgrade).
    pub fn drop_awaiting_upgrade(&self) -> AwaitingGeneration {
        let (dropped, generation) = {
            let mut slot = self.awaiting();
            let generation = self.awaiting_drops.fetch_add(1, Ordering::SeqCst) + 1;
            (slot.take(), AwaitingGeneration(generation))
        };
        // Its connection closes outside the slot's lock.
        drop(dropped);
        generation
    }

    /// Puts a database back in the waiting slot after the backup before its
    /// upgrade could not be made, for a retry under the same id, if the slot
    /// has not been dropped since `generation` was read (when it took the
    /// database out). Returns whether it was put back; if not, the database
    /// is dropped here.
    pub(crate) fn put_back_for_upgrade(
        &self,
        mut waiting: AwaitingUpgrade,
        generation: AwaitingGeneration,
    ) -> bool {
        waiting.last_input = self.clock().now().timestamp();
        let mut slot = self.awaiting();
        if self.generation(&slot) != generation {
            drop(slot);
            drop(waiting);
            return false;
        }
        *slot = Some(waiting);
        true
    }

    /// Input to the window starts the waiting database's idle time again.
    pub(crate) fn restart_awaiting_idle(&self) {
        let now = self.clock().now().timestamp();
        if let Some(waiting) = self.awaiting().as_mut() {
            waiting.last_input = now;
        }
    }

    /// Drops the waiting database, as Cancel does, once it has had no input for
    /// `limit` (009 FR-010). The check and the take are one step under the
    /// slot's lock, so an Upgrade that took it is left alone. Returns whether
    /// it was dropped.
    pub(crate) fn drop_unanswered_upgrade(&self, limit: SignedDuration) -> bool {
        let now = self.clock().now().timestamp();
        let dropped = {
            let mut slot = self.awaiting();
            if self.idle().is_paused(IdlePauseReason::NativeDialog) {
                return false;
            }
            slot.take_if(|waiting| now.duration_since(waiting.last_input) >= limit)
        };
        // Its connection closes outside the slot's lock.
        dropped.is_some()
    }

    /// The `awaitingId` of the upgrade at work, or `SessionId::NONE`.
    pub(crate) fn upgrading_id(&self) -> SessionId {
        SessionId(self.upgrading.load(Ordering::SeqCst))
    }

    pub(crate) fn set_upgrading_id(&self, id: SessionId) {
        self.upgrading.store(id.get(), Ordering::SeqCst);
    }

    /// A screen lock came: if `upgrade_database` is working (the waiting
    /// database is out of the slot, so the lock's drop found nothing), it is
    /// remembered for the end of the upgrade.
    pub(crate) fn note_screen_lock_for_upgrade(&self) {
        if self.upgrading_id() != SessionId::NONE {
            self.screen_locked_in_upgrade.store(true, Ordering::SeqCst);
        }
    }

    /// A new `upgrade_database` begins: no screen lock has come yet.
    pub(crate) fn clear_screen_lock_for_upgrade(&self) {
        self.screen_locked_in_upgrade.store(false, Ordering::SeqCst);
    }

    /// Whether a screen lock came since `upgrade_database` last took the
    /// waiting database.
    pub(crate) fn screen_locked_in_upgrade(&self) -> bool {
        self.screen_locked_in_upgrade.load(Ordering::SeqCst)
    }

    /// Keeps `passphrase` with the database waiting under `id`, to save or
    /// refresh in the keyring once it is upgraded and open (003 FR-017,
    /// FR-018; 009 research.md §4 "The passphrase"). Nothing happens for any
    /// other id.
    /// With `only_for`, only if the waiting database is that one (a saved
    /// passphrase refreshed, never carried over to another database).
    pub(crate) fn keep_passphrase_for_upgrade(
        &self,
        id: SessionId,
        passphrase: Passphrase,
        only_for: Option<&str>,
    ) {
        if let Some(waiting) = self.awaiting().as_mut().filter(|waiting| {
            // The id it will have once open: a backup opened directly gets one
            // of its own.
            let will_be = waiting
                .backup_stamp
                .as_ref()
                .map_or(waiting.database_id.as_str(), |stamp| stamp.new_database_id.as_str());
            waiting.id == id && only_for.is_none_or(|database| database == will_be)
        }) {
            waiting.save_passphrase = Some(passphrase);
        }
    }

    /// The locks that have come so far: what an open, create or restore reads
    /// before it derives a key, and an upgrade as it starts, to pass to
    /// [`lock_due_since`](Self::lock_due_since).
    pub fn lock_generation(&self) -> LockGeneration {
        *self.locks_seen.lock().expect("session mutex poisoned")
    }

    /// A "Lock now", screen lock, sleep or idle lock came, whether or not
    /// anything is open. Raised before the lock looks for an open database, so one that
    /// finds nothing yet is still seen by the open that installs it.
    pub(crate) fn note_lock(&self, reason: CloseReason) {
        let mut seen = self.locks_seen.lock().expect("session mutex poisoned");
        match reason {
            CloseReason::LockedByUser => seen.user += 1,
            CloseReason::ScreenLocked => seen.screen += 1,
            CloseReason::Sleep => seen.sleep += 1,
            CloseReason::Idle => seen.idle += 1,
            _ => {}
        }
        drop(seen);
        self.leave_if_due();
    }

    /// A restore that has closed the session `id` of the database at `path`,
    /// and is about to ask the keyring: until [`step_back`](Self::step_back), a
    /// lock sends the page to the chooser at once, one that came since `since`
    /// included (003 FR-033, FR-037, FR-038). The caller calls
    /// [`leave_if_due`](Self::leave_if_due) once it has let go of the session
    /// slot, which sends the page to the chooser for a lock already noted, so a
    /// lock noted before or during the keyring save reaches the page at once.
    pub(crate) fn step_away(
        &self,
        id: SessionId,
        path: &Path,
        database_id: &str,
        made_at: Option<String>,
        since: LockGeneration,
        settings: LockSettings,
    ) {
        let away = SteppedAway {
            id,
            path: path.to_owned(),
            database_id: database_id.to_owned(),
            made_at,
            since,
            settings,
            left: None,
        };
        self.stepped_away.lock().expect("session mutex poisoned").push(away);
    }

    /// Ends the [`step_away`](Self::step_away) of the session `id`: the lock
    /// that sent the page to the chooser, if one did.
    pub(crate) fn step_back(&self, id: SessionId) -> Option<CloseReason> {
        let mut away = self.stepped_away.lock().expect("session mutex poisoned");
        let ours = away.iter().position(|away| away.id == id);
        let left = ours.and_then(|at| away.remove(at).left);
        self.stepped_back.notify_all();
        left
    }

    /// Waits, for at most `timeout`, for every restore that stepped away to
    /// step back: a quit or a shutdown waits for the keyring's answer, as it
    /// did when the restore held the session across it. Stops waiting while
    /// another database than `tried` is the session's: the caller closes that
    /// one first and waits again.
    pub(crate) fn wait_stepped_back(&self, timeout: Duration, tried: SessionId) -> SteppedBack {
        let deadline = Instant::now() + timeout;
        let mut away = self.stepped_away.lock().expect("session mutex poisoned");
        if away.is_empty() {
            return SteppedBack::NoneAway;
        }
        while !away.is_empty() {
            // Read without the slot, which the restore takes before this mutex.
            let current = self.current_id();
            if current != SessionId::NONE
                && current != tried
                && away.iter().all(|away| away.id != current)
            {
                return SteppedBack::Another(current);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            // In slices: an open doesn't signal `stepped_back`.
            away = self
                .stepped_back
                .wait_timeout(away, left.min(Duration::from_millis(50)))
                .expect("session mutex poisoned")
                .0;
        }
        SteppedBack::Done
    }

    /// Whether a restore has stepped away, its page is still up, and the
    /// database it left is still the session's: another one opened since is
    /// no part of it.
    pub(crate) fn is_away(&self) -> bool {
        let away = self.stepped_away.lock().expect("session mutex poisoned");
        away.last().is_some_and(|away| away.left.is_none() && self.current_id() == away.id)
    }

    pub(crate) fn leave_if_due(&self) {
        let (since, on_screen_lock) =
            match self.stepped_away.lock().expect("session mutex poisoned").last() {
                Some(away) if away.left.is_none() => (away.since, away.settings.on_screen_lock),
                _ => return,
            };
        if let Some(reason) = self.lock_due_since(since, on_screen_lock) {
            self.leave(reason);
        }
    }

    /// Sends the page of a restore that stepped away to the chooser, for a lock
    /// of `reason`, as a close would.
    fn leave(&self, reason: CloseReason) {
        let (id, path, database_id, made_at, idle_minutes) = {
            let mut away = self.stepped_away.lock().expect("session mutex poisoned");
            let Some(away) = away.last_mut().filter(|away| away.left.is_none()) else {
                return;
            };
            // Only the session the restore stepped away from: a shutdown has
            // ended it, or another database is open now, and neither is left.
            if self.current_id() != away.id {
                return;
            }
            away.left = Some(reason);
            (
                away.id,
                away.path.clone(),
                away.database_id.clone(),
                away.made_at.clone(),
                away.settings.idle_minutes,
            )
        };
        // Before the page hears of it, so an open from the chooser finds it.
        self.keep_restored_passphrase_note(&database_id, made_at);
        // A sleep that came while the restore copied has said so itself.
        if self.closing().immediate.is_some() {
            return;
        }
        #[cfg(feature = "upgrade-test-steps")]
        crate::db::upgrade::testing::session_clear(
            &path,
            crate::db::upgrade::testing::Clearing::Leave,
        );
        if !self.forget_open_if(id) {
            return;
        }
        self.set_last_closed(&path);
        let path = path.to_string_lossy().into_owned();
        self.events().notice(ChooserNotice::Closed {
            reason,
            database_path: path.clone(),
            idle_minutes: (reason == CloseReason::Idle).then_some(idle_minutes),
        });
        self.events().emit(
            "session:closed",
            serde_json::json!({ "reason": reason, "databasePath": path, "sessionId": id }),
        );
    }

    /// Keeps, for the next open of the database `database_id`, that a restore
    /// left it with the passphrase of the backup made at `made_at`, when the
    /// restore didn't reopen it (003 FR-028, #240).
    pub(crate) fn keep_restored_passphrase_note(&self, database_id: &str, made_at: Option<String>) {
        self.kept_restore_notes
            .lock()
            .expect("session mutex poisoned")
            .entry(database_id.to_owned())
            .or_default()
            .restored_with_passphrase_of = made_at;
    }

    /// The lock that the database just installed is due, if one came since
    /// `since` that would have locked it, had it been open then: any "Lock
    /// now", a screen lock with "lock when the screen locks" on
    /// (`on_screen_lock`), a sleep, an idle lock (003 FR-033, FR-034, FR-037,
    /// FR-038; 043 FR-008).
    /// Read after the install, so a screen lock or
    /// sleep noted after this read finds the database and locks it itself; a
    /// "Lock now" noted then is for the session it names, which a restore
    /// may have ended, and is not caught (code scanning alert
    /// plaintext-lifetime/cwe-367/src-tauri/src/commands/backups.rs#ops.restore_open).
    pub(crate) fn lock_due_since(
        &self,
        since: LockGeneration,
        on_screen_lock: bool,
    ) -> Option<CloseReason> {
        let seen = self.lock_generation();
        if seen.user != since.user {
            Some(CloseReason::LockedByUser)
        } else if seen.screen != since.screen && on_screen_lock {
            Some(CloseReason::ScreenLocked)
        } else if seen.sleep != since.sleep {
            Some(CloseReason::Sleep)
        } else if seen.idle != since.idle {
            Some(CloseReason::Idle)
        } else {
            None
        }
    }

    /// The database most recently closed in this run, if any.
    pub fn last_closed(&self) -> Option<PathBuf> {
        self.last_closed.lock().expect("session mutex poisoned").clone()
    }

    pub(crate) fn set_last_closed(&self, path: &Path) {
        *self.last_closed.lock().expect("session mutex poisoned") = Some(path.to_owned());
    }

    /// Deletes this session's decrypted document copies (003 FR-022), and
    /// the crash reports WebView2 left, which can hold the same (#166).
    pub(crate) fn clear_opened_documents(&self) {
        for leftover in
            crate::services::crash_reports::sweep_web_view_reports(&self.web_view_folders)
        {
            log::warn!(
                "could not delete a web view crash report in {}",
                crate::logging::place(&leftover)
            );
        }
        let Some(dir) = &self.opened_documents_dir else { return };
        if !crate::commands::documents::ops::clear_opened_documents(dir).is_empty() {
            log::warn!(
                "could not delete all opened-document copies in {}",
                crate::logging::place(dir)
            );
        }
    }
}

/// SQLite reports an I/O error, or can't reopen a file, when the drive
/// under an open database has gone (`CommandError::from_db` gives these
/// `DATABASE_UNAVAILABLE`): the same as finding it unreachable beforehand.
/// A full disk (`DISK_FULL`) leaves the session working, and names the
/// database's file.
fn storage_lost_if_unreachable<T>(
    open: &mut OpenDatabase,
    result: Result<T, CommandError>,
) -> Result<T, CommandError> {
    match result {
        Err(err) if err.code == CommandError::DATABASE_UNAVAILABLE => {
            open.storage_lost = true;
            // An import that saved rows before the drive went says how many
            // (issue #302), so its files are used up, not put back.
            Err(CommandError::database_unavailable(&open.path)
                .with_imported_count(err.imported_count().unwrap_or(0)))
        }
        Err(err) => Err(err.located_at(&open.path)),
        Ok(value) => Ok(value),
    }
}

/// Tells a chooser already showing that notices are waiting.
pub const CHOOSER_NOTICES: &str = "chooser:notices";

/// Where the session reports what happens to it: the frontend and
/// `machine.json` in the app, a recorder in the tests.
pub trait SessionEvents: Send + Sync {
    fn emit(&self, event: &str, payload: serde_json::Value);
    /// Emits to the main web view only (the preview events, 007 contracts/
    /// tauri-commands.md "Events"), where the app keeps them from the PDF
    /// surface's web view.
    fn emit_to_main(&self, event: &str, payload: serde_json::Value) {
        self.emit(event, payload);
    }
    /// Keeps a notice for the chooser to show next.
    fn notice(&self, notice: ChooserNotice);
    /// Waits for the open database while something else holds it: runs `wait`,
    /// which blocks, exactly once before returning.
    fn waiting(&self, wait: &mut dyn FnMut()) {
        wait()
    }
}

struct NoEvents;

impl SessionEvents for NoEvents {
    fn emit(&self, _event: &str, _payload: serde_json::Value) {}
    fn notice(&self, _notice: ChooserNotice) {}
}
