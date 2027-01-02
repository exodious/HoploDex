/**
 * Mirrors src-tauri/core/src/models/database.rs: the shared types of
 * specs/003-database-protection-management/contracts/tauri-commands.md.
 */

import type { ReviewPeriods } from "../review/types";
export type CloseReason =
  | "closed"
  | "switched"
  | "quit"
  | "lockedByUser"
  | "idle"
  | "screenLocked"
  | "sleep"
  | "shutdown"
  | "takenOver";

export type OperationKind =
  | "backup"
  | "passphraseChange"
  | "restore"
  | "import"
  | "export"
  | "deleteBackups"
  | "moveBackups"
  /** The backup made before an upgrade (009 contracts/tauri-commands.md). */
  | "upgrade"
  /** Making a linked copy (041). */
  | "makeLinkedCopy"
  /** Moving a linked copy to this computer (042). */
  | "moveLinkedCopy"
  /** Checking what an import would do (032 contracts/tauri-commands.md). */
  | "checkImport"
  /** The copy and check a close or lock makes after a delete (#417). */
  | "rebuild";

/** Where a saved passphrase stands in the chosen period (044 FR-009). */
export interface PassphraseTerm {
  days: 1 | 3 | 7 | 14 | 30;
  /** ISO-8601 UTC: when it runs out, or ran out. */
  until: string;
  runOut: boolean;
}

/** Whether a saved passphrase's period has run out: it had when `term` was
 * fetched, or its date has passed since (044 research.md §8). */
export const hasRunOut = (term: PassphraseTerm | null | undefined): boolean =>
  !!term && (term.runOut || Date.parse(term.until) <= Date.now());

export interface RecentDatabase {
  path: string;
  /** The file name without its extension. */
  name: string;
  /** ISO-8601 UTC. Absent when it has never been opened here (037 FR-012). */
  lastOpenedAt?: string;
  /** The file exists at `path` (003 FR-012). */
  available: boolean;
  /** Set only when `available` is false because its folder is out of this
   * copy's reach (a Flatpak), so the row says so instead of "not found"
   * (011 FR-004). */
  unavailableReason?: "outOfReach";
  /** 003 FR-017, on this computer. */
  passphraseSaved: boolean;
  /** Its backups, by file name (003 FR-040); `null` when this computer doesn't
   * know where they are, can't read the folder, or a chosen folder isn't
   * there (a missing default folder means none yet). */
  backups: BackupSummary | null;
  /** ISO-8601 UTC: the file changed at this time, after this computer last
   * closed it (003 FR-040). */
  changedSinceLeftAt: string | null;
  /** 044 FR-009: `null` when the period is Never or nothing is saved. */
  passphraseTerm?: PassphraseTerm | null;
}

export interface BackupSummary {
  count: number;
  /** Local date and time, without a zone. `null` when there are none. */
  latestMadeAt: string | null;
  oldestMadeAt: string | null;
}

export type ChooserNotice =
  /** A lock; `idleMinutes` for the idle lock. */
  | { kind: "closed"; reason: CloseReason; databasePath: string; idleMinutes?: number }
  | {
      kind: "operationStopped";
      databasePath: string;
      operation: OperationKind;
      importedCount?: number;
      deletedCount?: number;
      /** For an import's conflicts: the matching rows left undecided (issue #249). */
      undecidedCount?: number;
      /** And the saved rows whose "Mounted on" cell couldn't be applied (issue #249). */
      unmountedCount?: number;
      /** For `moveBackups`: how many are still in `folder`. */
      leftBehindCount?: number;
      folder?: string;
      /** A passphrase change or a restore stopped by a lock other than sleep. */
      byLock?: boolean;
    }
  /** A move of backups cut short by a crash (003 research.md §22). */
  | { kind: "backupsLeftBehind"; databasePath: string; folder: string; count: number }
  | { kind: "pendingChangesLost"; databasePath: string }
  | {
      kind: "backupFailed";
      databasePath: string;
      reason:
        | "locationUnavailable"
        | "insufficientSpace"
        | "interrupted"
        | "io"
        | "databaseUnreachable"
        /** The custom backup location is out of this copy's reach (011 FR-004). */
        | "outOfReach";
    }
  | { kind: "takenOver"; databasePath: string }
  /** A close or lock couldn't send this linked copy's changes to its exchange folder (042 FR-011). */
  | { kind: "changesNotSent"; databasePath: string }
  /** A close couldn't rebuild the file, so what was deleted is still to be
   * cleared from it (#417). */
  | { kind: "rebuildFailed"; databasePath: string; diskNearlyFull: boolean }
  /** The troubleshooting log is on by the version's default (013 FR-020). */
  | { kind: "troubleshootingLog" }
  /** Locking is now a setting of this computer (043 FR-013). */
  | { kind: "lockMoved" };

/** Where backups go, resolved on this computer. */
export interface BackupLocation {
  kind: "default" | "custom";
  path: string;
  available: boolean;
  /** Set only when `available` is false because the folder is out of this
   * copy's reach (011 FR-004). */
  unavailableReason?: "outOfReach";
  /** The database stores a folder that wasn't chosen on this computer, so
   * backups go to the default folder (`kind` "default") until one is chosen
   * here. Absent otherwise. */
  chosenElsewhere?: boolean;
}

export interface CollectionSettings {
  backups: {
    enabled: boolean;
    /** 1–100. */
    keepCount: number;
    /** `path` is resolved on this computer. */
    location: BackupLocation;
  };
  /** This computer's lock settings (043), the same for every database:
   * `idleMinutes` is one of 1, 2, 5, 10, 15, 30. */
  lock: { idleMinutes: number; onScreenLock: boolean };
  /** 023 FR-013: how old a value or a verification may get, in months. */
  review: ReviewPeriods;
  photos: PhotoSettings;
}

/** How added photos are stored (040 FR-008): `null` until chosen. */
export interface PhotoSettings {
  size: "full" | "smaller" | null;
  details: "keep" | "removeLocation" | "remove" | null;
}

export interface PendingSummary {
  /** The form's draft version, which must be one this frontend knows. */
  formVersion: number;
  kind: "firearm" | "policy" | "accessory" | "location" | "bulkEdit";
  mode: "add" | "edit" | "dispose" | "restore" | "coverage";
  targetId: number | null;
  label: string;
  savedAt: string;
  /** False when the target no longer exists or `formVersion` is unknown. */
  resumable: boolean;
  /** The HoploDex version that last saved the database; null when none is
   * recorded (008 FR-015). */
  savedByVersion: string | null;
  /** This build's version, so the dialog words the message without guessing
   * which is newer. */
  appVersion: string;
}

export interface Draft {
  formVersion: number;
  kind: PendingSummary["kind"];
  mode: PendingSummary["mode"];
  targetId: number | null;
  label: string;
  /** The form's own state; at most 1 MiB serialized. */
  values: unknown;
}

export interface DatabaseStatus {
  /** This open's session id (008 research.md §1): never 0, and every
   * scoped command names it (008 research.md §2, §3). */
  sessionId: number;
  path: string;
  name: string;
  /** 003 FR-017, on this computer. */
  passphraseSaved: boolean;
  /** Passphrases can be saved on this computer (003 FR-019). */
  keyringAvailable: boolean;
  /** This desktop reports a screen lock (003 FR-038). */
  screenLockSupported: boolean;
  /** This copy runs as a Flatpak, so its choosers reach only its grants (#260). */
  flatpak: boolean;
  /** 044 FR-001: this computer's period in days, `null` for Never. */
  passphrasePeriodDays?: number | null;
  passphraseTerm?: PassphraseTerm | null;
  settings: CollectionSettings;
  pendingChanges: PendingSummary | null;
  notes: {
    /** 003 FR-008, until dismissed. */
    diskEncryption: boolean;
    /** 003 research.md §9, shown once. */
    openedBackup: OpenedBackupNote | null;
    /** ISO time of the backup, once after a restore. */
    restoredWithPassphraseOf: string | null;
    /** Where a damaged database was set aside, once after a restore. */
    damagedFileKeptAt: string | null;
    /** Once, after an open or a restore that upgraded the database
     * (009 FR-017). */
    upgraded: UpgradedNote | null;
  };
}

/** `notes.openedBackup`: a backup opened directly (003 research.md §9). */
export interface OpenedBackupNote {
  backupOfName: string;
  madeAt: string;
  /** The version a backup made before an upgrade was upgraded for, e.g.
   * "0.2.0"; `null` for any other (009 FR-013). */
  beforeUpgradeTo: string | null;
}

/** `notes.upgraded` (009 FR-017). */
export interface UpgradedNote {
  /** The version it was upgraded for. */
  version: string;
  /** The backup made before the upgrade; for a restore, the backup restored
   * from. */
  backupPath: string;
  /** False when the backup was saved in a folder the user chose (009 FR-012). */
  atBackupLocation: boolean;
}

export interface CloseOutcome {
  backup: "made" | "notDue" | "alreadyToday" | "off" | "skipped" | "failed" | "notAttempted";
  failureReason?:
    | "locationUnavailable"
    | "insufficientSpace"
    | "io"
    | "databaseUnreachable"
    /** The custom backup location is out of this copy's reach (011 FR-004). */
    | "outOfReach";
}

export interface BackupInfo {
  path: string;
  fileName: string;
  madeAt: string;
  sizeBytes: number;
  /** "0.2.0" for a backup made before upgrading to it (009 FR-013). */
  beforeUpgradeTo: string | null;
}

/** Where the create dialog suggests putting a new database (003 FR-009). */
export interface SuggestedLocation {
  folder: string;
  name: string;
}

/** `get_chooser_state`: everything the chooser shows before a database is
 * open. */
export interface ChooserState {
  /** Most recent first. */
  recent: RecentDatabase[];
  /** The row selected when the chooser appears (003 FR-021, FR-033). */
  selectedPath: string | null;
  /** 003 FR-019. */
  keyringAvailable: boolean;
  /** 003 FR-038. */
  screenLockSupported: boolean;
  /** This copy runs as a Flatpak, so its choosers reach only its grants (#260). */
  flatpak: boolean;
  suggested: SuggestedLocation;
  /** Shown once, then gone. */
  notices: ChooserNotice[];
}

/** `create_database`'s input. */
/** Where a new database goes. Its passphrase, and the 003 FR-004
 * acknowledgment, are asked for in the native dialog. */
export interface CreateDatabaseInput {
  /** The folder picked in `choose_database_folder`'s chooser, by its token;
   * without one, the suggested folder. */
  folderToken?: string;
  name: string;
}

/** A note shown once in the collection (003 contracts/ui-databases.md §10). */
export type NoteKind = "diskEncryption" | "openedBackup" | "restored" | "upgraded";

/** `list_backups`: a database's backup folder and what is in it (003 FR-028). */
export interface BackupList {
  folder: string;
  /** The folder exists on this computer. */
  available: boolean;
  /** Set only when `available` is false because the folder is out of this
   * copy's reach (011 FR-004). */
  unavailableReason?: "outOfReach";
  /** Newest first. */
  backups: BackupInfo[];
}

/** `delete_all_backups`'s answer (003 FR-029). */
export interface BackupsDeleted {
  deletedCount: number;
  /** Backups that could not be deleted, left in place. */
  failedPaths: string[];
}

/** Where backups go, as `update_backup_settings` takes it. */
export type BackupLocationInput =
  | { kind: "default" }
  /** The location saved now, as it is. */
  | { kind: "current" }
  /** A folder picked in `choose_backup_folder`'s chooser, by its token. */
  | { kind: "chosen"; token: string };

/** What to do with the backups at the old location when it changes
 * (003 FR-026). */
export type ExistingBackupsChoice = "move" | "leave" | "delete";

/** `update_backup_settings`'s input (003 FR-024, FR-026). */
export interface BackupSettingsInput {
  enabled: boolean;
  /** 1–100. */
  keepCount: number;
  location: BackupLocationInput;
  /** Sent once the user has been asked, after `BACKUPS_AT_OLD_LOCATION` or
   * `OLD_BACKUP_LOCATION_UNAVAILABLE`. */
  existingBackups?: ExistingBackupsChoice;
}

/** What was done with the backups at the old location (003 FR-026). */
export type ExistingBackupsOutcome =
  | { action: "leave" }
  | { action: "delete"; deletedCount: number }
  | {
      action: "move";
      movedCount: number;
      /** `nameTaken` only when taken names were the only reason. */
      leftBehind: {
        count: number;
        folder: string;
        reason: "nameTaken" | "locationUnavailable" | "insufficientSpace" | "io";
      } | null;
    };

/** `update_backup_settings`'s answer. `existingBackups` is `null` when the
 * location did not change or no backups were at the old one. */
export interface BackupSettingsSaved {
  settings: CollectionSettings;
  existingBackups: ExistingBackupsOutcome | null;
}

/** `BACKUP_LOCATION_UNAVAILABLE`'s details: the folder and why it can't be
 * used. `outOfReach` is a Flatpak's (011 contracts/tauri-commands.md). */
export interface BackupLocationUnavailableDetails {
  path: string;
  reason: "missing" | "notWritable" | "insufficientSpace" | "outOfReach";
}

/** `BACKUPS_AT_OLD_LOCATION`'s details: the backups the question is
 * about. */
export interface OldLocationBackups {
  folder: string;
  count: number;
  totalBytes: number;
}

/** `backup:progress`: bytes copied by the backup a close is making; also
 * `backups_move:progress`, bytes copied and read back by a move of backups
 * (003 FR-026). */
export interface BackupProgress {
  processed: number;
  total: number;
  /** The copy is expected to take over a second: show the bar at once. */
  showNow: boolean;
}

/** `restore:progress` (003 contracts/tauri-commands.md). `checking`,
 * `upgrading` and `replacing` are indeterminate, with `total: 0`. `rewriting`
 * is the copy of an older database being rewritten (#417). */
export interface RestoreProgress {
  phase: "copying" | "checking" | "rewriting" | "upgrading" | "savingCurrent" | "replacing";
  processed: number;
  total: number;
}

/** `rebuild:progress`, while a close or lock rewrites the file after a delete
 * (#417): bytes while copying; `checking` and `replacing` are indeterminate,
 * with `total: 0`. */
export interface RebuildProgress {
  phase: "copying" | "checking" | "replacing";
  processed: number;
  total: number;
}

/** `passphrase_change:progress`: bytes while copying; `checking` and
 * `replacing` are indeterminate, with `total: 0`. */
export interface PassphraseChangeProgress {
  phase: "copying" | "checking" | "replacing";
  processed: number;
  total: number;
}

/** `change_passphrase`'s answer (003 FR-016, FR-018). */
export interface PassphraseChanged {
  /** The previous file was securely deleted. */
  oldFileRemoved: boolean;
  /** Where the previous file still is, when it couldn't be deleted. */
  oldFilePath?: string;
  /** The passphrase saved in this computer's keyring was updated. */
  passphraseSaved: boolean;
}

/** `save_passphrase`'s and `forget_saved_passphrase`'s answer. */
export interface PassphraseSaved {
  passphraseSaved: boolean;
}

/** `backups_delete:progress`: files deleted so far. */
export interface CountProgress {
  processed: number;
  total: number;
}

/** `update_lock_settings`'s input (003 FR-034, FR-038). */
export type LockSettingsInput = CollectionSettings["lock"];

/** `upgrade:progress` (009 contracts/tauri-commands.md): bytes of the backup
 * made before an upgrade, then the upgrade's steps. `upgrading` is sent once
 * with `processed = total = 0` and again after each step. */
export interface UpgradeProgress {
  /** `rewriting`: an older database is rewritten so that deleting is fast
   * (#417). */
  phase: "backingUp" | "rewriting" | "upgrading";
  processed: number;
  total: number;
  /** The backup is expected to take over a second: show the dialog at once. */
  showNow: boolean;
}

/** `check_backup`'s answer (009 FR-019): the version the backup will be
 * upgraded for when restored, or `null` when it is in the current layout. */
export interface BackupCheck {
  /** What `restore_backup` sends: the backend keeps the passphrase that
   * opened the backup under it until then. */
  checkId: number;
  upgradeTo: string | null;
}

/** `UPGRADE_NEEDED`'s details from `open_database`: the database waits, with
 * nothing written, under `awaitingId` (009 FR-010). A restore's carry only
 * `version`. */
export interface UpgradeNeededDetails {
  awaitingId: number;
  version: string;
  backupFolder: string;
}

/** `UPGRADE_FAILED`'s details (009 FR-015); a `DISK_FULL` from `upgrade_database`
 * carries them too, beside its `path`. */
export interface UpgradeFailedDetails {
  backupPath: string;
  atBackupLocation: boolean;
}
