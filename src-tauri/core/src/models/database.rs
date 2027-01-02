//! The shared types of 003 contracts/tauri-commands.md, camelCase over IPC and
//! mirrored by `src/features/databases/types.ts`. Each user story adds its own
//! `validate_*_input` here.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::commands::CommandError;
use crate::services::passphrase::{Passphrase, new_passphrase_problem};
use crate::services::review_dates::{PERIOD_MONTHS, ReviewPeriods};
use crate::session::SessionId;

/// A database file's extension, for databases and backups alike (003 research.md
/// §19).
pub const DATABASE_EXTENSION: &str = "hoplodex";

text_enum!(CloseReason {
    Closed => "closed",
    Switched => "switched",
    Quit => "quit",
    LockedByUser => "lockedByUser",
    Idle => "idle",
    ScreenLocked => "screenLocked",
    Sleep => "sleep",
    Shutdown => "shutdown",
    TakenOver => "takenOver",
});

text_enum!(OperationKind {
    Backup => "backup",
    PassphraseChange => "passphraseChange",
    Restore => "restore",
    Import => "import",
    Export => "export",
    DeleteBackups => "deleteBackups",
    MoveBackups => "moveBackups",
    // The backup made before an upgrade and the upgrade itself, begun by
    // `upgrade_database`; only the backup phase can be stopped (009
    // data-model.md "OperationKind").
    Upgrade => "upgrade",
    // 031: opening a backup as a restore source (a copy and upgrade of an
    // older layout can take a while), and applying a restore.
    OpenRestoreSource => "openRestoreSource",
    RestoreRecords => "restoreRecords",
    // 032: applying an import of records from another database.
    ImportRecords => "importRecords",
    // 032: checking what that import would do, which saves nothing.
    CheckImport => "checkImport",
    // #417: the copy and check a close or lock makes after a delete.
    Rebuild => "rebuild",
    // 042: one exchange of changes with the other linked copies.
    Exchange => "exchange",
    // 041: making a linked copy, an exchange whose stop is reported.
    MakeLinkedCopy => "makeLinkedCopy",
    // 042 FR-014: moving a linked copy here, with nothing open.
    MoveLinkedCopy => "moveLinkedCopy",
});

text_enum!(DraftKind {
    Firearm => "firearm",
    Accessory => "accessory",
    Policy => "policy",
    Location => "location",
    BulkEdit => "bulkEdit",
});

text_enum!(DraftMode {
    Add => "add",
    Edit => "edit",
    Dispose => "dispose",
    Restore => "restore",
    Coverage => "coverage",
});

text_enum!(BackupOutcome {
    Made => "made",
    NotDue => "notDue",
    AlreadyToday => "alreadyToday",
    Off => "off",
    Skipped => "skipped",
    Failed => "failed",
    NotAttempted => "notAttempted",
});

// Why a backup was not made. `Interrupted` only appears in a chooser notice
// (an unfinished backup found at startup), never in a `CloseOutcome`.
text_enum!(BackupFailureReason {
    LocationUnavailable => "locationUnavailable",
    InsufficientSpace => "insufficientSpace",
    Interrupted => "interrupted",
    Io => "io",
    DatabaseUnreachable => "databaseUnreachable",
    // 011 FR-004: inside a Flatpak, the custom backup location is outside
    // what this copy may reach.
    OutOfReach => "outOfReach",
});

// Why something is `available: false` when the reason is not that it is
// missing (011 contracts/tauri-commands.md "Shared types"): set only because of
// reach, so a Flatpak's row or setting says so instead of "not found".
text_enum!(UnavailableReason {
    OutOfReach => "outOfReach",
});

// A note shown once in the collection (003 contracts/ui-databases.md §10).
text_enum!(NoteKind {
    DiskEncryption => "diskEncryption",
    OpenedBackup => "openedBackup",
    Restored => "restored",
    // 009 FR-017: after an open or a restore that upgraded the database.
    Upgraded => "upgraded",
});

// The phases of a restore's `restore:progress` (003 contracts/tauri-commands.md).
// `Checking`, `Upgrading` and `Replacing` are indeterminate, with `total: 0`
// (009 contracts/tauri-commands.md "Events").
text_enum!(RestorePhase {
    Copying => "copying",
    Checking => "checking",
    // #417: switching the restored copy to incremental reclaim, with bytes.
    Rewriting => "rewriting",
    Upgrading => "upgrading",
    SavingCurrent => "savingCurrent",
    Replacing => "replacing",
});

// The phases of `upgrade:progress` (009 contracts/tauri-commands.md "Events").
text_enum!(UpgradePhase {
    BackingUp => "backingUp",
    // #417: switching the file to incremental reclaim, with bytes.
    Rewriting => "rewriting",
    Upgrading => "upgrading",
});

text_enum!(BackupLocationKind {
    Default => "default",
    Custom => "custom",
});

// What `resolve_pending_changes` is told (003 FR-039; 008 FR-003, research.md
// §6): the prompt's two choices, and the two reports of whether the resumed
// form opened.
text_enum!(PendingAction {
    Resume => "resume",
    Opened => "opened",
    NotOpened => "notOpened",
    Discard => "discard",
});

/// Where a session's pending changes stand (008 data-model.md "PendingState",
/// 008 research.md §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingState {
    /// The database holds none.
    None,
    /// A row exists and collection commands are refused until the user
    /// resumes or discards it.
    Unresolved,
    /// The user chose Resume: the row stays, and collection commands are
    /// served so the record can load and its form open.
    Resuming,
}

// What to do with the backups at the old location when it changes (003 FR-026,
// research.md §22).
text_enum!(ExistingBackupsChoice {
    Move => "move",
    Leave => "leave",
    Delete => "delete",
});

// Why a move of backups left some at the old location (003 FR-026). `NameTaken`
// only when taken names were the only reason.
text_enum!(LeftBehindReason {
    NameTaken => "nameTaken",
    LocationUnavailable => "locationUnavailable",
    InsufficientSpace => "insufficientSpace",
    Io => "io",
});

// Why the idle clock is paused from the frontend (003 research.md §15). Running
// operations pause it from the backend's own registry.
text_enum!(IdlePauseReason {
    NativeDialog => "nativeDialog",
});

/// A recent-list entry as the chooser shows it (003 FR-012).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDatabase {
    pub path: String,
    /// The file name without its extension.
    pub name: String,
    /// ISO-8601 UTC. `None` when it has never been opened here (037 FR-012).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_opened_at: Option<String>,
    /// The file exists at `path`, and, inside a Flatpak, its folder is within
    /// reach.
    pub available: bool,
    /// 011 FR-004: set only when `available` is false because the file's
    /// folder is out of reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<UnavailableReason>,
    /// 003 FR-017, on this computer.
    pub passphrase_saved: bool,
    /// The backups at its backup location (003 FR-040), or `None` when this
    /// computer doesn't know where they are, can't read the folder, or a
    /// chosen folder isn't there. A missing default folder means none yet.
    pub backups: Option<BackupSummary>,
    /// The file's modification time, ISO-8601 UTC, when it has changed since
    /// this computer last closed it (003 FR-040): another computer, or something
    /// outside HoploDex, has written to it.
    pub changed_since_left_at: Option<String>,
    /// 044 FR-009: `None` when the period is Never or no passphrase is saved.
    pub passphrase_term: Option<PassphraseTerm>,
}

/// The periods a saved passphrase may be limited to, in days (044 FR-001).
pub const PASSPHRASE_PERIOD_DAYS: [u32; 5] = [1, 3, 7, 14, 30];

/// Where a saved passphrase stands in the chosen period (044 FR-009).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassphraseTerm {
    /// The period, in days.
    pub days: u32,
    /// UTC ISO-8601: when it runs out, or ran out.
    pub until: String,
    pub run_out: bool,
}

/// The backups of a database the chooser lists (003 FR-040), found by their
/// file names alone, so nothing is decrypted.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub count: usize,
    /// Local date and time, as `BackupInfo::made_at`. `None` when there are
    /// none.
    pub latest_made_at: Option<String>,
    pub oldest_made_at: Option<String>,
}

/// `remove_recent_database`'s answer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRemoved {
    pub removed: bool,
}

/// `set_document_opening`'s answer (007 contracts/tauri-commands.md "Setting
/// commands"): whether the setting changed, `false` when the user canceled
/// the confirmation or the value was already set.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentOpeningChanged {
    pub changed: bool,
}

/// `save_passphrase`'s and `forget_saved_passphrase`'s answer (003 FR-017,
/// FR-018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassphraseSaved {
    pub passphrase_saved: bool,
}

/// Something to tell the user in the chooser, once (003 data-model.md
/// "Machine-local"). Kept in `machine.json` until shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ChooserNotice {
    /// A lock (003 FR-033); the chooser shows nothing for an ordinary close.
    Closed {
        reason: CloseReason,
        database_path: String,
        /// The idle duration, for an idle lock's "after <n> minutes without
        /// use".
        #[serde(default, skip_serializing_if = "Option::is_none")]
        idle_minutes: Option<i64>,
    },
    /// #417: a close couldn't rebuild the file, so what was deleted is still
    /// to be cleared from it.
    RebuildFailed {
        database_path: String,
        #[serde(default)]
        disk_nearly_full: bool,
    },
    /// 042 FR-011: a close or lock couldn't send this copy's changes to the
    /// exchange folder, so they wait for the next time it is open.
    ChangesNotSent {
        database_path: String,
    },
    OperationStopped {
        database_path: String,
        operation: OperationKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        imported_count: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        deleted_count: Option<u64>,
        /// A resolution of an import's conflicts: the matching rows it didn't
        /// reach or couldn't apply a decision to, decided by importing the
        /// file again (issue #249).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        undecided_count: Option<u64>,
        /// And the saved rows whose "Mounted on" cell couldn't be applied, so
        /// were imported unmounted (issue #249).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unmounted_count: Option<u64>,
        /// A move of backups (003 FR-026): how many are still in `folder`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        left_behind_count: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        /// A passphrase change or a restore stopped by a lock other than
        /// sleep, so that no cause is named (003 FR-037).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_lock: Option<bool>,
    },
    /// A move of backups cut short by a crash or a forced quit (003 research.md
    /// §22): `count` of them are still in `folder`.
    BackupsLeftBehind {
        database_path: String,
        folder: String,
        count: u64,
    },
    PendingChangesLost {
        database_path: String,
    },
    BackupFailed {
        database_path: String,
        reason: BackupFailureReason,
    },
    TakenOver {
        database_path: String,
    },
    /// The troubleshooting log is on by the version's default (013 FR-020).
    TroubleshootingLog,
    /// Locking is now a setting of this computer (043 FR-013).
    LockMoved,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupLocation {
    pub kind: BackupLocationKind,
    /// Resolved on this computer.
    pub path: String,
    pub available: bool,
    /// 011 FR-004: set only when `available` is false because the folder is
    /// out of reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<UnavailableReason>,
    /// The database stores a folder that wasn't chosen on this computer, so
    /// backups go to the default folder until the user chooses one here (code
    /// scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder).
    /// Sent only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub chosen_elsewhere: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettings {
    pub enabled: bool,
    /// 1–100.
    pub keep_count: i64,
    pub location: BackupLocation,
}

/// How this computer locks (043 FR-001): kept in its settings file, for every
/// database opened on it. The idle lock and the lock at sleep can't be turned
/// off, so there is nothing to say about them but the time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockSettings {
    /// One of [`IDLE_MINUTES`].
    pub idle_minutes: i64,
    pub on_screen_lock: bool,
}

/// The idle times a computer can choose (043 FR-004).
pub const IDLE_MINUTES: [i64; 6] = [1, 2, 5, 10, 15, 30];

impl Default for LockSettings {
    /// 043 FR-002: what a computer that chose nothing, or whose choice can't
    /// be read, locks by.
    fn default() -> Self {
        Self { idle_minutes: 10, on_screen_lock: true }
    }
}

/// The backup, review and photo settings kept inside the database
/// (`collection_settings`), and this computer's lock settings (043).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionSettings {
    pub backups: BackupSettings,
    pub lock: LockSettings,
    /// 023 FR-013: how old a value or a verification may get.
    pub review: ReviewPeriods,
    /// 040 FR-008: how added photos are stored.
    pub photos: PhotoSettings,
}

/// Whether a photo is stored as added or, over a limit, as a smaller copy
/// (040 FR-011 to FR-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhotoSize {
    Full,
    Smaller,
}

/// What happens to the details saved inside a photo (040 FR-016 to FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PhotoDetails {
    Keep,
    RemoveLocation,
    Remove,
}

impl PhotoSize {
    /// The value kept in `collection_settings.photo_size`.
    pub fn stored(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Smaller => "smaller",
        }
    }

    pub fn from_stored(value: &str) -> Option<Self> {
        [Self::Full, Self::Smaller].into_iter().find(|v| v.stored() == value)
    }
}

impl PhotoDetails {
    /// The value kept in `collection_settings.photo_details`.
    pub fn stored(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::RemoveLocation => "remove_location",
            Self::Remove => "remove",
        }
    }

    pub fn from_stored(value: &str) -> Option<Self> {
        [Self::Keep, Self::RemoveLocation, Self::Remove].into_iter().find(|v| v.stored() == value)
    }
}

/// The two answers, `None` until the user chooses one (040 data-model.md). As
/// `update_photo_settings`' input, `None` leaves an answer as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoSettings {
    pub size: Option<PhotoSize>,
    pub details: Option<PhotoDetails>,
}

pub type PhotoSettingsInput = PhotoSettings;

impl PhotoSettings {
    /// The answers as `collection_settings` holds them.
    pub fn from_stored(size: Option<String>, details: Option<String>) -> Self {
        Self {
            size: size.as_deref().and_then(PhotoSize::from_stored),
            details: details.as_deref().and_then(PhotoDetails::from_stored),
        }
    }
}

/// The pending changes a database holds, as the prompt describes them
/// (003 FR-039).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSummary {
    /// The form's draft version, which the frontend checks it still knows.
    pub form_version: i64,
    pub kind: DraftKind,
    pub mode: DraftMode,
    pub target_id: Option<i64>,
    pub label: String,
    pub saved_at: String,
    /// False when the target no longer exists or the form version is unknown.
    pub resumable: bool,
    /// The HoploDex version that last saved the database
    /// (`app_state.last_saved_version`), `None` when none is recorded
    /// (008 FR-015, FR-016).
    pub saved_by_version: Option<String>,
    /// This build's version, so the frontend words the message without
    /// guessing which is newer.
    pub app_version: String,
}

/// A form's unsaved input, mirrored from the frontend (003 research.md §16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub form_version: i64,
    pub kind: DraftKind,
    pub mode: DraftMode,
    pub target_id: Option<i64>,
    pub label: String,
    /// The form's own state, opaque to the backend; at most 1 MiB serialized.
    pub values: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedBackupNote {
    pub backup_of_name: String,
    pub made_at: String,
    /// The version a backup made before an upgrade was upgraded for, e.g.
    /// `0.2.0`, from the backup's stamp (009 FR-013); `None` for any other.
    pub before_upgrade_to: Option<String>,
}

/// An open or a restore upgraded the database (009 FR-017), shown once.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradedNote {
    /// `APP_VERSION`, the version it was upgraded for.
    pub version: String,
    /// The backup made before the upgrade; for a restore, the backup restored
    /// from.
    pub backup_path: String,
    /// `false` when the backup was saved in a folder the user chose (009
    /// FR-012), so it is not in the backup list.
    pub at_backup_location: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseNotes {
    /// 003 FR-008, until dismissed.
    pub disk_encryption: bool,
    /// 003 research.md §9, once.
    pub opened_backup: Option<OpenedBackupNote>,
    /// ISO time of the backup, once after a restore.
    pub restored_with_passphrase_of: Option<String>,
    /// Where a damaged database was set aside, once after a restore.
    pub damaged_file_kept_at: Option<String>,
    /// 009 FR-017, once after an open or a restore that upgraded the database.
    pub upgraded: Option<UpgradedNote>,
}

/// What restoring a backup would do, from `check_backup` (009 FR-019).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCheck {
    /// The version the backup is upgraded for when restored, or `None` when
    /// it is in the current layout.
    pub upgrade_to: Option<String>,
}

/// What `check_backup` found once the passphrase typed in the dialog opened
/// the backup (amended 2026-11-04 to 009 FR-019): the `checkId` the restore
/// sends, under which the backend keeps that passphrase, and the version the
/// backup is upgraded for.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckedBackup {
    pub check_id: SessionId,
    pub upgrade_to: Option<String>,
}

/// The payload of `upgrade:progress` (009 contracts/tauri-commands.md
/// "Events"): bytes of the backup made before an upgrade, then the upgrade's
/// steps. `Upgrading` is sent once with `processed = total = 0` and again after
/// each step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradeProgress {
    pub phase: UpgradePhase,
    pub processed: u64,
    pub total: u64,
    /// The backup is expected to take over a second: show the dialog at once
    /// (003 SC-005).
    pub show_now: bool,
}

impl UpgradeProgress {
    /// The event this is sent as.
    pub const EVENT: &'static str = "upgrade:progress";
}

/// The open database, as the frontend needs it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseStatus {
    /// This open's session id (008 research.md §1): what every scoped
    /// command's `HoploDex-Session` header must carry. Never 0.
    pub session_id: SessionId,
    pub path: String,
    pub name: String,
    /// 003 FR-017, on this computer.
    pub passphrase_saved: bool,
    /// Passphrases can be saved on this computer (003 FR-019), for the
    /// settings' "This computer" section.
    pub keyring_available: bool,
    /// This desktop reports a screen lock (003 FR-038), for the settings'
    /// "Locking" section.
    pub screen_lock_supported: bool,
    /// This copy runs as a Flatpak, so its choosers reach only its grants (#260).
    pub flatpak: bool,
    pub settings: CollectionSettings,
    pub pending_changes: Option<PendingSummary>,
    pub notes: DatabaseNotes,
    /// 044 FR-001: this computer's period, `None` for Never.
    pub passphrase_period_days: Option<u32>,
    /// 044 FR-009, as `RecentDatabase::passphrase_term`.
    pub passphrase_term: Option<PassphraseTerm>,
}

/// What a normal close did about the backup.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseOutcome {
    pub backup: BackupOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<BackupFailureReason>,
}

impl CloseOutcome {
    pub fn backup(backup: BackupOutcome) -> Self {
        Self { backup, failure_reason: None }
    }
}

/// `list_backups`'s answer: a database's backup folder and what is in it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupList {
    pub folder: String,
    /// The folder exists on this computer.
    pub available: bool,
    /// 011 FR-004: set only when `available` is false because the folder is
    /// out of reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unavailable_reason: Option<UnavailableReason>,
    /// Newest first.
    pub backups: Vec<BackupInfo>,
}

/// `delete_all_backups`'s answer (003 FR-029).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupsDeleted {
    pub deleted_count: u64,
    /// The backups that could not be deleted, left in place.
    pub failed_paths: Vec<String>,
}

/// `change_passphrase`'s answer (003 FR-016, FR-018, US4-5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PassphraseChanged {
    /// The previous file was securely deleted.
    pub old_file_removed: bool,
    /// Where the previous file still is, opening with the old passphrase,
    /// when it couldn't be deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_file_path: Option<String>,
    /// The passphrase saved in this computer's keyring was updated to the
    /// new one.
    pub passphrase_saved: bool,
}

/// Where backups go, as the settings dialog sends it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BackupLocationInput {
    /// A "HoploDex backups" folder next to the database.
    Default,
    /// A folder the user chose on this computer, recorded as chosen here.
    Custom { path: String },
    /// The location saved now, as it is: one not set up on this computer stays
    /// saved, and is still not used here (code scanning alert
    /// paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder).
    Saved,
}

/// Where backups go, as the settings dialog sends it: never a folder's path,
/// which only Rust holds (`choose_backup_folder`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BackupLocationChoice {
    /// A "HoploDex backups" folder next to the database.
    Default,
    /// The location saved now, as it is.
    Current,
    /// The folder the user picked in `choose_backup_folder`, by its token.
    Chosen { token: String },
}

/// `update_lock_settings`'s input (003 FR-034, FR-038; 043 FR-011).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockSettingsInput {
    pub idle_minutes: i64,
    pub on_screen_lock: bool,
}

/// `resolve_pending_changes`'s answer: the draft after `resume`, the
/// summary for the dialog after `notOpened`, and nothing after `opened` or
/// `discard`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingResolved {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<Draft>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<PendingSummary>,
}

/// `update_backup_settings`'s input (003 FR-024, FR-026).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettingsInput {
    pub enabled: bool,
    pub keep_count: i64,
    pub location: BackupLocationInput,
    /// For a changed location with backups at the old one: what to do with
    /// them. Absent until the user has been asked (003 research.md §22).
    #[serde(default)]
    pub existing_backups: Option<ExistingBackupsChoice>,
}

/// Backups a move left at the old location, and why (003 FR-026).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftBehind {
    pub count: u64,
    pub folder: String,
    pub reason: LeftBehindReason,
}

/// What was done with the backups at the old location (003 FR-026).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ExistingBackupsOutcome {
    Leave,
    Delete { deleted_count: u64 },
    Move { moved_count: u64, left_behind: Option<LeftBehind> },
}

/// `update_backup_settings`'s answer: the saved settings, and what was done
/// with the backups at the old location, `None` when the location did not
/// change or no backups were there.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettingsSaved {
    pub settings: CollectionSettings,
    pub existing_backups: Option<ExistingBackupsOutcome>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub path: String,
    pub file_name: String,
    pub made_at: String,
    pub size_bytes: u64,
    /// `0.2.0` for a backup made before upgrading to it, from its file name
    /// (009 FR-013).
    pub before_upgrade_to: Option<String>,
}

/// Where the create dialog suggests putting a new database (003 FR-009,
/// research.md §19).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedLocation {
    pub folder: String,
    pub name: String,
}

/// Everything the chooser shows before a database is open.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChooserState {
    /// Most recent first.
    pub recent: Vec<RecentDatabase>,
    /// The row selected when the chooser appears (003 FR-021, FR-033).
    pub selected_path: Option<String>,
    /// 003 FR-019.
    pub keyring_available: bool,
    /// 003 FR-038: whether this desktop reports a screen lock.
    pub screen_lock_supported: bool,
    /// This copy runs as a Flatpak, so its choosers reach only its grants (#260).
    pub flatpak: bool,
    pub suggested: SuggestedLocation,
    /// Shown once, then gone.
    pub notices: Vec<ChooserNotice>,
}

/// The most characters a database name may have.
const MAX_NAME_CHARS: usize = 120;
/// The most bytes a database name may take. File names are limited to 255
/// bytes, and the longest one made from a database name, a backup being
/// written (`<name> YYYY-MM-DD HHMMSS <id8>.hoplodex.partial`, 003 research.md
/// §7), adds 44, so a name of 120 accented or non-Latin characters could
/// otherwise make files that can't be created.
const MAX_NAME_BYTES: usize = 200;
/// Characters a file name can't hold on at least one supported OS.
const FORBIDDEN_NAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("Enter a name.")
    } else if name.chars().count() > MAX_NAME_CHARS {
        Some("Use at most 120 characters.")
    } else if name.len() > MAX_NAME_BYTES {
        Some("Use a shorter name.")
    } else if name.chars().any(|c| FORBIDDEN_NAME_CHARS.contains(&c) || c.is_control()) {
        Some("A name can't contain < > : \" / \\ | ? * or control characters.")
    } else if name == "." || name == ".." {
        Some("Choose a different name.")
    } else if name.ends_with(' ') || name.ends_with('.') {
        Some("A name can't end with a space or a dot.")
    } else {
        None
    }
}

/// A folder may not exist yet: the suggested `<Documents>/HoploDex` usually
/// doesn't on first run, and creating the database makes it. One that exists
/// must be a folder HoploDex can write to.
fn folder_problem(folder: &Path) -> Option<&'static str> {
    if folder.as_os_str().is_empty() {
        return Some("Enter a folder.");
    }
    if !folder.is_absolute() {
        return Some("Enter the full path of a folder.");
    }
    match fs::metadata(folder) {
        Ok(meta) if !meta.is_dir() => Some("This isn't a folder."),
        Ok(meta) if meta.permissions().readonly() => Some("HoploDex can't write to this folder."),
        _ => None,
    }
}

/// Checks the create dialog's input (003 data-model.md "Validation rules") and
/// returns the file to create, `<folder>/<name>.hoplodex`. Every field's
/// problem is reported at once; `DATABASE_EXISTS` only once the fields are
/// right.
pub fn validate_create_database_input(
    folder: &str,
    name: &str,
    passphrase: &Passphrase,
    acknowledged_unrecoverable: bool,
) -> Result<PathBuf, CommandError> {
    let mut errors = location_problems(folder, name);
    if let Some(problem) = new_passphrase_problem(passphrase) {
        errors.insert("passphrase".to_owned(), problem.to_owned());
    }
    // 003 FR-004: there is no recovery, and the user has said they know it.
    if !acknowledged_unrecoverable {
        errors.insert(
            "acknowledgedUnrecoverable".to_owned(),
            "Confirm that you have stored the passphrase somewhere safe.".to_owned(),
        );
    }
    if !errors.is_empty() {
        return Err(CommandError::validation("Check the new database's details.", errors));
    }
    free_target(folder, name)
}

/// The name and folder of a database to create, checked before its
/// passphrase is asked for in the dialog (amended 2026-11-04), so a refusal
/// never costs a typed passphrase: the path it will have.
pub fn validate_create_location(folder: &str, name: &str) -> Result<PathBuf, CommandError> {
    let errors = location_problems(folder, name);
    if !errors.is_empty() {
        return Err(CommandError::validation("Check the new database's details.", errors));
    }
    free_target(folder, name)
}

fn location_problems(folder: &str, name: &str) -> HashMap<String, String> {
    let mut errors = HashMap::new();
    if let Some(problem) = name_problem(name) {
        errors.insert("name".to_owned(), problem.to_owned());
    }
    if let Some(problem) = folder_problem(Path::new(folder)) {
        errors.insert("folder".to_owned(), problem.to_owned());
    }
    errors
}

/// The new database's path, unless something is there already.
fn free_target(folder: &str, name: &str) -> Result<PathBuf, CommandError> {
    let target = Path::new(folder).join(format!("{name}.{DATABASE_EXTENSION}"));
    // `symlink_metadata`, so even a dangling link at the path counts as taken.
    if fs::symlink_metadata(&target).is_ok() {
        return Err(CommandError::database_exists(&target));
    }
    Ok(target)
}

/// The most backups a database may keep (003 data-model.md).
const MAX_KEEP_COUNT: i64 = 100;

/// Checks the backup settings (003 data-model.md "Validation rules") and
/// returns the location to store as `collection_settings.backup_location`
/// stores it: `default`, or the absolute path; `None` keeps the saved one.
/// A path that does not exist is accepted, so a location on another
/// computer's drive can be kept; the settings then report it unavailable here.
pub fn validate_backup_settings_input(
    input: &BackupSettingsInput,
) -> Result<Option<String>, CommandError> {
    let mut errors = HashMap::new();
    if !(1..=MAX_KEEP_COUNT).contains(&input.keep_count) {
        errors.insert("keepCount".to_owned(), "Keep between 1 and 100 backups.".to_owned());
    }
    let location = match &input.location {
        BackupLocationInput::Saved => None,
        BackupLocationInput::Default => Some("default".to_owned()),
        BackupLocationInput::Custom { path } => {
            if path.trim().is_empty() {
                errors.insert("location".to_owned(), "Choose a folder.".to_owned());
            } else if !Path::new(path).is_absolute() {
                errors.insert("location".to_owned(), "Enter the full path of a folder.".to_owned());
            } else if path.chars().any(char::is_control) {
                errors.insert(
                    "location".to_owned(),
                    "A folder can't contain control characters.".to_owned(),
                );
            }
            Some(path.clone())
        }
    };
    if !errors.is_empty() {
        return Err(CommandError::validation("Check the backup settings.", errors));
    }
    Ok(location)
}

/// `update_review_settings`'s input (023 FR-013), in months.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSettingsInput {
    pub value_months: u32,
    pub verification_months: u32,
}

/// 023 FR-013: each period one of `review_dates::PERIOD_MONTHS`.
pub fn validate_review_settings_input(input: &ReviewSettingsInput) -> Result<(), CommandError> {
    let mut errors = std::collections::HashMap::new();
    for (field, months) in
        [("valueMonths", input.value_months), ("verificationMonths", input.verification_months)]
    {
        if !PERIOD_MONTHS.contains(&months) {
            errors.insert(
                field.to_owned(),
                "Choose 3 months, 6 months, 1 year, 2 years, 3 years or 5 years.".to_owned(),
            );
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CommandError::validation("Check the review periods.", errors))
    }
}

/// Checks the passphrase period (044 FR-001): Never, or one of
/// [`PASSPHRASE_PERIOD_DAYS`].
pub fn validate_passphrase_period(days: Option<u32>) -> Result<(), CommandError> {
    if days.is_none_or(|days| PASSPHRASE_PERIOD_DAYS.contains(&days)) {
        return Ok(());
    }
    Err(CommandError::validation(
        "Check the passphrase period.",
        [("days".to_owned(), "Choose one of the listed periods.".to_owned())].into(),
    ))
}

/// Checks the lock settings (043 FR-011): the idle time is one of
/// [`IDLE_MINUTES`].
pub fn validate_lock_settings_input(input: &LockSettingsInput) -> Result<(), CommandError> {
    if IDLE_MINUTES.contains(&input.idle_minutes) {
        return Ok(());
    }
    Err(CommandError::validation(
        "Check the lock settings.",
        [("idleMinutes".to_owned(), "Choose one of the listed times.".to_owned())].into(),
    ))
}
