# Contract: Tauri IPC Commands (feature 003 deltas)

This document amends `specs/001-firearms-inventory/contracts/tauri-commands.md`
(as already amended by feature 002). Everything there still holds unless a
section below says otherwise. When this feature lands, 001's document gets a
one-line "amended by 003" pointer at its introduction (every command now
needs an open database) and at its error shape (the new `details` field).

All commands stay `async` and off the UI thread. Passphrases cross IPC only as
arguments of the commands marked 🔑, are never returned, logged or echoed in
an error, and are zeroized in the backend when the command returns
(research §1).

---

## Changes to the common shape

```ts
type CommandError = {
  code: string;
  message: string;                          // safe to show; never contains a passphrase
  fieldErrors?: Record<string, string>;
  details?: Record<string, unknown>;        // NEW: structured data for specific codes (below)
};
```

`src/services/tauriClient.ts`'s `CommandFailure` gains `details`.

## Changes to every existing command

Every command in 001's and 002's contracts now runs against **the open
database**, and may additionally fail with:

| Code | When | Frontend response |
|---|---|---|
| `DATABASE_CLOSED` | no database is open (a race with a lock or close) | ignore; the `session:closed` event has already switched to the chooser |
| `PENDING_CHANGES_UNRESOLVED` | the open database has pending changes not yet resumed or discarded (FR-039) | show the pending-changes prompt |
| `DATABASE_TAKEN_OVER` | write commands only: the file was replaced or changed by another computer (FR-032, research §6); nothing was written | the session closes with `reason: "takenOver"` |
| `DATABASE_DAMAGED` | SQLite reported corruption (research §2) | show the damaged message with "Restore from a backup…" |
| `DATABASE_UNAVAILABLE` | write commands only: the database file can't be reached (its storage has disappeared), or a write hit an I/O error (FR-032, research §6); nothing was written, and every later write is refused the same way until the database is opened again | show the message; the form keeps its input; the session stays open until the user closes it |

`import_collection` and `export_collection` may also fail with
`OPERATION_STOPPED` (`details.operation`, plus `details.importedCount` for an
import) when the computer went to sleep mid-run (FR-037). `delete_all_backups`
may fail the same way, with `details.deletedCount`, and
`update_backup_settings` with `existingBackups` set, with `details.deletedCount`
or `details.leftBehindCount` and `details.folder`. The session is
already closed by then, so the chooser shows the notice.

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): every command not in 008's unscoped list is sent with a `HoploDex-Session` header naming the open session, and fails with `DATABASE_CLOSED` when it names another session or none; `import_collection` may also fail with `IMPORT_LIMIT_EXCEEDED`._

---

## Error codes added by this feature

| Code | `details` | Message (summary) |
|---|---|---|
| `PASSPHRASE_INCORRECT` | `{ savedPassphraseFailed?: boolean, backupsAvailable?: boolean }` | "The passphrase is incorrect, or this file is not a HoploDex database or is damaged." (FR-006) |
| `DATABASE_NOT_FOUND` | `{ path }` | the file is not at that location |
| `DATABASE_UNREADABLE` | `{ path }` | no permission, or the storage is unavailable |
| `DATABASE_IN_USE` | — | "…is open in another copy of HoploDex on this or another computer." (FR-014) |
| `DATABASE_NEWER_VERSION` | — | "…was last used by a newer version of HoploDex. Update HoploDex to open it." (FR-014) |
| `DATABASE_OPEN_ELSEWHERE` | `{ machineName, since }` (`since` ISO-8601 UTC) | FR-032 refusal; the UI offers take-over |
| `DATABASE_EXISTS` | `{ path }` | create would overwrite an existing file |
| `DATABASE_DAMAGED` | `{ backupsAvailable: boolean }` | FR-028 |
| `INSUFFICIENT_SPACE` | `{ bytesNeeded, bytesAvailable, path }` | FR-016 |
| `DISK_FULL` | `{ path? }` | "The disk is full. Free some space on the drive that holds <path>, then try again." A write ran out of room while it was being made (SQLite's `SQLITE_FULL`, or the OS's `ENOSPC` / `ERROR_DISK_FULL` / `ERROR_HANDLE_DISK_FULL`): an open, a create, a save, a restore's or passphrase change's copy. Nothing the failed write began is kept. _Amended 2026-10-15: added for #110; a full disk used to be `INTERNAL_ERROR`. Unlike `INSUFFICIENT_SPACE`, which refuses before anything is written, it carries no sizes._ |
| `BACKUP_LOCATION_UNAVAILABLE` | `{ path, reason: "missing" \| "notWritable" \| "insufficientSpace" }` | FR-027 |
| `KEYRING_UNAVAILABLE` | — | FR-019 |
| `OPERATION_STOPPED` | `{ operation, importedCount?, deletedCount?, leftBehindCount?, folder? }` | FR-037 _Amended 2026-11-27 (issue #249): a stopped `resolve_import_conflicts` adds `undecidedCount` and `unmountedCount`, and the `operationStopped` notice below carries them as `undecidedCount?` and `unmountedCount?` ([008 tauri-commands.md](../../008-hardening-batch/contracts/tauri-commands.md))._ |
| `BACKUPS_AT_OLD_LOCATION` | `{ folder, count, totalBytes }` | a changed backup location needs the move / leave / delete choice first (FR-026, research §22); nothing was saved |
| `BACKUPS_NOT_ALL_DELETED` | `{ deletedCount, failedPaths }` | changing the location with `delete`: some backups at the old location couldn't be deleted, so the old location was kept and they are still the database's (research §22) |
| `OLD_BACKUP_LOCATION_UNAVAILABLE` | `{ folder }` | the old backup location can't be read, so its backups can't be moved or deleted from here; resend with `existingBackups: "leave"` to continue (FR-026); nothing was saved |
| `OPERATION_IN_PROGRESS` | `{ operation }` | another long-running operation is already running |
| `DATABASE_UNAVAILABLE` | `{ path }` | "HoploDex can't reach <path>. Nothing already saved was lost. Close the database and open it again once the drive or network is back." (FR-032) |
| `REPLACE_FAILED` | `{ path }` | the final rename was refused (for example the file was held by another program); the original is unchanged |
| `RESTORE_CANCELED` | — | "The current database couldn't be backed up, so the restore was canceled. Nothing has been changed." (FR-028: the "before restoring" backup failed) |
| `CONFIRMATION_REQUIRED` | — | existing code, reused for delete-all-backups and take-over |

`BACKUP_LOCATION_UNAVAILABLE` and `INSUFFICIENT_SPACE` are also how a move of
backups to a new location is refused before anything is written (FR-026).

_Amended 2026-10-15 (#110): a backup at close whose copy runs out of room part
way (or whose folder can't even hold the write check's probe file) fails with
`failureReason: "insufficientSpace"`, as a copy refused beforehand does, not
`io`._

_Amended by [spec 009](../../009-upgrade-readiness/contracts/tauri-commands.md#errors-added-and-amended): new codes `UPGRADE_NEEDED`, `UPGRADE_FAILED` and `UPGRADE_BACKUP_FAILED`; `DATABASE_NEWER_VERSION` gains `details.backupFolder` and the wording of 009 FR-018; `BACKUP_LOCATION_UNAVAILABLE`, `INSUFFICIENT_SPACE` and `OPERATION_STOPPED` also come from `upgrade_database`._

_Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#errors-added-and-amended): inside a Flatpak, `BACKUP_LOCATION_UNAVAILABLE`'s `reason` also takes `"outOfReach"` (the custom backup location is outside what that copy may reach), with the message parts of the new `LOCATION_OUT_OF_REACH`, which `open_database`, `locate_database`, `restore_backup` and `check_backup` also return (011 FR-004). Elsewhere nothing changes._

---

## Shared types

```ts
type RecentDatabase = {
  path: string;
  name: string;                 // file name without extension
  lastOpenedAt: string;         // ISO-8601 UTC
  available: boolean;           // the file exists at path (FR-012)
  passphraseSaved: boolean;     // FR-017, on this computer
  backups: BackupSummary | null; // FR-040; null when not known here, the folder can't be read,
                                //  or a chosen folder isn't there (a missing default folder is count 0)
  changedSinceLeftAt: string | null; // FR-040: the file's modification time (ISO-8601 UTC)
                                //  when later than the one recorded at this computer's last close
};

_Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#shared-types-amended): `RecentDatabase` also carries `unavailableReason?: "outOfReach"`, set only inside a Flatpak when `available` is false because the file's folder is outside what that copy may reach, so the row says so instead of "not found" (011 FR-004)._

_Amended 2026-12-07: `lastOpenedAt` is `lastOpenedAt?: string`, left out for a database listed but never opened here (one an export made, [spec 037 FR-012](../../037-export-database/spec.md))._

type BackupSummary = {          // FR-040, from the backup files' names at the cached backupFolder
  count: number;
  latestMadeAt: string | null;  // local "YYYY-MM-DDTHH:MM:SS", as BackupInfo.madeAt; null when none
  oldestMadeAt: string | null;
};

type ChooserNotice =
  | { kind: "closed"; reason: CloseReason; databasePath: string; idleMinutes?: number }  // a lock; idleMinutes for the idle lock
  | { kind: "operationStopped"; databasePath: string; operation: OperationKind; importedCount?: number; deletedCount?: number;
      leftBehindCount?: number; folder?: string }                                  // the last two for moveBackups
  | { kind: "backupsLeftBehind"; databasePath: string; folder: string; count: number } // a move cut short by a crash (research §22)
  | { kind: "pendingChangesLost"; databasePath: string }
  | { kind: "backupFailed"; databasePath: string; reason: "locationUnavailable" | "insufficientSpace" | "interrupted" | "io" | "databaseUnreachable" }
  | { kind: "takenOver"; databasePath: string };

_Amended by [spec 013](../../013-troubleshooting-log/data-model.md): `ChooserNotice` also takes `{ kind: "troubleshootingLog" }`, with no fields._

_Amended by [spec 043](../../043-lock-per-computer/contracts/tauri-commands.md): `ChooserNotice` also takes `{ kind: "lockMoved" }`, with no fields._

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): `ChooserNotice` also takes `{ kind: "rebuildFailed"; databasePath: string; diskNearlyFull: boolean }`, and `OperationKind` also takes `"rebuild"` ([commands and the session](../../../docs/architecture/commands-and-session.md))._

_Amended 2026-12-26: a lock, a quit or a sleep stops a passphrase change and the making of a linked copy. `OperationKind` also takes `"makeLinkedCopy"`, and the `operationStopped` notice takes `byLock?: true` for a passphrase change stopped by a lock other than sleep ([commands and the session](../../../docs/architecture/commands-and-session.md))._

_Amended 2026-12-30: and a restore and moving a linked copy here. `OperationKind` also takes `"moveLinkedCopy"`, `byLock` is also sent for a restore, and `move_linked_copy_here` then fails with `OPERATION_STOPPED` ([commands and the session](../../../docs/architecture/commands-and-session.md#a-lock-during-a-restore-a-move-here-an-exchange-or-a-comparison))._

type CloseReason =
  "closed" | "switched" | "quit" | "lockedByUser" | "idle" | "screenLocked" | "sleep" | "shutdown" | "takenOver";

type OperationKind =
  "backup" | "passphraseChange" | "restore" | "import" | "export" | "deleteBackups" | "moveBackups";

type CollectionSettings = {
  backups: {
    enabled: boolean;
    keepCount: number;                                  // 1–100
    location: { kind: "default" | "custom"; path: string; available: boolean };  // path resolved here
  };
  lock: { idleEnabled: boolean; idleMinutes: number; onScreenLock: boolean };   // 1–240
};

_Amended by [spec 043](../../043-lock-per-computer/contracts/tauri-commands.md): `lock` is `{ idleMinutes: number; onScreenLock: boolean }`, this computer's settings, with `idleMinutes` one of 1, 2, 5, 10, 15, 30; `idleEnabled` is gone._

_Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#shared-types-amended): the backup `location` (`BackupLocation`) also carries `unavailableReason?: "outOfReach"`, set only inside a Flatpak when `available` is false because the custom folder is outside what that copy may reach (011 FR-004)._

_Amended 2026-11-23: `path` is resolved as this computer uses the stored location: a custom one only when the user chose it here, now or before (`machine.json`'s `backupLocations`). When the database stores one that wasn't, `location` is `{ kind: "default", path: <the default folder>, … }` with `chosenElsewhere: true`, sent only then (code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder)._

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/tauri-commands.md): `CollectionSettings` also takes `review: { valueMonths: number; verificationMonths: number }`._

_Amended by [spec 040](../../040-photo-storage/contracts/tauri-commands.md#collectionsettings-amended-003-contractstauri-commandsmd): `CollectionSettings` also takes `photos: PhotoSettings`._

type PendingSummary = {
  formVersion: number;  // the frontend offers Resume only for a form version it knows
  kind: "firearm" | "policy";
  mode: "add" | "edit" | "dispose" | "restore" | "coverage";
  targetId: number | null;
  label: string;
  savedAt: string;
  resumable: boolean;   // false when the target no longer exists or formVersion is unknown
};

type Draft = {
  formVersion: number;
  kind: PendingSummary["kind"];
  mode: PendingSummary["mode"];
  targetId: number | null;
  label: string;
  values: unknown;      // the form's own state; ≤ 1 MiB serialized
};

type DatabaseStatus = {
  path: string;
  name: string;
  passphraseSaved: boolean;
  keyringAvailable: boolean;    // FR-019, for the settings' "This computer" section
  screenLockSupported: boolean; // FR-038, for the settings' "Locking" section
  settings: CollectionSettings;
  pendingChanges: PendingSummary | null;
  notes: {
    diskEncryption: boolean;                                       // FR-008, until dismissed
    openedBackup: { backupOfName: string; madeAt: string } | null; // research §9, once
    restoredWithPassphraseOf: string | null;                       // ISO time of the backup, once after a restore
    damagedFileKeptAt: string | null;                              // where a damaged database was set aside, once after a restore
  };
};

_Amended 2026-11-26: also carries `flatpak: boolean` (see `get_chooser_state`, #260)._

type CloseOutcome = {
  backup: "made" | "notDue" | "alreadyToday" | "off" | "skipped" | "failed" | "notAttempted";
  failureReason?: "locationUnavailable" | "insufficientSpace" | "io" | "databaseUnreachable"; // databaseUnreachable: research §6
};

_Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#shared-types-amended): `failureReason` also takes `"outOfReach"` inside a Flatpak, for a custom backup location outside what that copy may reach, as the outcome of a close, a lock or a quit (011 FR-004)._

type BackupInfo = { path: string; fileName: string; madeAt: string; sizeBytes: number };

type ExistingBackupsOutcome =
  | { action: "leave" }
  | { action: "delete"; deletedCount: number }
  | { action: "move"; movedCount: number;
      leftBehind: { count: number; folder: string;
                    reason: "nameTaken" | "locationUnavailable" | "insufficientSpace" | "io" } | null };
```

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): `DatabaseStatus` gains `sessionId`, and `PendingSummary` gains `savedByVersion` and `appVersion` (FR-015, FR-016)._

_Amended 2026-12-30: `PendingSummary.kind` and `Draft.kind` also take `"location"`, with mode `"add"` or `"edit"` ([#491](https://github.com/exodious/HoploDex/issues/491))._

_Amended 2027-01-02: `PendingSummary.kind` and `Draft.kind` also take `"bulkEdit"`, with mode `"edit"` and `targetId` `null` ([#496](https://github.com/exodious/HoploDex/issues/496))._

---

## Commands: choosing, creating and opening (User Stories 1, 2, 5)

### `get_chooser_state`
- **Input**: none
- **Output**: `{ recent: RecentDatabase[]; selectedPath: string | null; keyringAvailable: boolean; screenLockSupported: boolean; suggested: { folder: string; name: string }; notices: ChooserNotice[] }`
- _Amended 2026-11-26: this output and `DatabaseStatus` also carry `flatpak: boolean`, so the screens that choose a database or backup location say what a Flatpak reaches and how to grant another folder (#260)._
- Notices are returned once and then removed from `machine.json`. `selectedPath` is the most recent entry at startup (FR-021), or the database just locked or closed (FR-033).
- For each available entry, `backups` lists the backup folder cached in `machine.json` by file name, and `changedSinceLeftAt` compares the file's modification time with `leftModifiedAt` (data-model.md "Machine-local"). Nothing is decrypted, and an unavailable entry has neither (FR-040).

### `create_database` 🔑
- **Input**: `{ folder: string; name: string; passphrase: string; acknowledgedUnrecoverable: boolean }`
- **Output**: `DatabaseStatus` (the new database is open)
- **Errors**: `VALIDATION_ERROR` (`fieldErrors.name`, `.folder`, `.passphrase`; `.acknowledgedUnrecoverable` when false, FR-004), `DATABASE_EXISTS`
- Remembering the passphrase is offered at the prompt and in the settings (US5-1), not at creation.
- Creates `<folder>/<name>.hoplodex` with pinned settings, default `collection_settings`, a new `database_id`, and the open marker set. Adds the recent entry.

  _Amended 2026-11-04: no command takes or returns a passphrase. **Input**: `{ folder: string; name: string }`. The name and folder are checked first (`VALIDATION_ERROR` with `fieldErrors.name` or `.folder`, `DATABASE_EXISTS`, `LOCATION_OUT_OF_REACH`); then the native passphrase dialog asks for the passphrase twice with the acknowledgment (`services::passphrase_dialog`), and `PASSPHRASE_CANCELED` (new: "No passphrase was entered. Nothing has been changed.") answers its Cancel, with nothing made. The command runs on a blocking thread, since the dialog waits for the user._

  _Amended 2026-11-21: **Input**: `{ folderToken?: string; name: string }`. `folderToken` is what the new unscoped command `choose_database_folder` returned: no input, it opens the system's folder chooser from Rust while nothing is open and returns `{ token: string; path: string } | null` (`null` when canceled). Without a token the database goes in the suggested folder `get_chooser_state` reports, which the backend computes again. A token that isn't a held answer is `VALIDATION_ERROR` ("Choose it again: that choice is no longer available."), before the passphrase is asked for. A create that fails leaves the token for another try; one that succeeds uses it up._

  _Amended 2026-11-23 (code scanning alerts 98, 99): a "Lock now", a screen lock or a sleep that comes while the database is created still locks it once it is open, by its own lock settings, as it would have had it been open then (FR-033, FR-037, FR-038): the command fails with `DATABASE_CLOSED` ("The database opened, and HoploDex locked it at once because …"), and the chooser has the lock's `closed` notice._

  _Amended by [spec 043](../../043-lock-per-computer/spec.md): here and under `open_database` and `restore_backup`, the settings that decide are this computer's, not the database's own (043 FR-008)._

### `open_database` 🔑
- **Input**: `{ path: string; passphrase?: string; useSavedPassphrase?: boolean; rememberPassphrase?: boolean; takeOver?: boolean }`. Exactly one of `passphrase` or `useSavedPassphrase: true` is given.
- **Output**: `DatabaseStatus`
- **Errors**: `DATABASE_NOT_FOUND`, `DATABASE_UNREADABLE`, `DATABASE_IN_USE`, `PASSPHRASE_INCORRECT` (with `savedPassphraseFailed` when the saved one was used, US5-5), `DATABASE_NEWER_VERSION`, `DATABASE_OPEN_ELSEWHERE` (unless `takeOver: true`), `DATABASE_DAMAGED`
- `useSavedPassphrase` finds the saved passphrase through the recent entry's cached `databaseId`; when there is none, or it no longer opens the file, the open fails with `PASSPHRASE_INCORRECT { savedPassphraseFailed: true }`. `rememberPassphrase` on a computer without a keyring still opens the database, with `passphraseSaved: false`.
- Any other database that is open is closed first, as a `switched` close. The frontend only opens from the chooser, where nothing is open (FR-010: switching is a lock, then an open). On success with a typed passphrase: the recent entry is added or refreshed, and the keyring entry is written when `rememberPassphrase` is set, or refreshed when it was saved but failed (FR-018). Nothing is written to the file on any failure (FR-006, FR-014).

  _Amended by [spec 009](../../009-upgrade-readiness/contracts/tauri-commands.md#open_database-amended-fr-009-fr-010): when steps are due, `open_database` answers `UPGRADE_NEEDED` with the keyed database waiting and nothing written, until `upgrade_database` or `cancel_upgrade` (009 FR-009, FR-010)._

  _Amended 2026-11-04: **Input**: `{ path: string; useSavedPassphrase?: boolean; rememberPassphrase?: boolean; takeOver?: boolean }`, with no `passphrase`. Without `useSavedPassphrase`, the native passphrase dialog asks for it ("Open <name>", or "Take over <name>?" naming the computer the last open found it open on when `takeOver` is set), stays up while each passphrase is tried, and asks again under its field for a wrong one. Cancel before any try is `PASSPHRASE_CANCELED`; after a wrong passphrase it is that `PASSPHRASE_INCORRECT`, with `backupsAvailable` as before._

  _Amended 2026-11-21: a `path` that names a server or a device (`\\server\share`, `\\?\`, `\\.\`, `\??\`, or the same with forward slashes) is opened only when it is on the recent list, or when the user picked it in the new unscoped command `choose_database_file` (no input; the system's file chooser opened from Rust while nothing is open, returning `{ token: string; path: string } | null`). Otherwise it is `VALIDATION_ERROR`, before anything looks at the path. "Open another database file…" uses `choose_database_file` for every file, and sends its `path`; a failed open leaves the pick for another try. The same holds for `databasePath` in `list_backups`, `check_backup` and `restore_backup`._

  _Amended 2026-12-10 (code scanning alert paths/cwe-73/src-tauri/src/session/grants.rs#is_server_or_device): no path is taken for its spelling any more. `path` is opened only when it is on the recent list or picked in `choose_database_file`, local paths included; `databasePath` in `list_backups`, `check_backup` and `restore_backup` must be on the recent list; and `check_backup`'s `backupPath` must be in the database's backup folder. Anything else is `VALIDATION_ERROR`, before anything looks at the path ([the architecture](../../../docs/architecture/commands-and-session.md))._

  _Amended 2026-11-06: `takeOver` always asks in the native dialog, even with `useSavedPassphrase`, which it then ignores: typing the passphrase is the take-over's confirmation (FR-032), so the page can't skip it. A marker with a blank machine name reads as "another computer", in the message and in `machineName`._

  _Amended 2026-11-22: so does a recent entry `locate_database` re-pointed and that hasn't opened at its new path since: the saved passphrase isn't used for it, and the native dialog asks once. The open that succeeds there clears the mark, and refreshes the saved passphrase when the file is the database it was saved for, so the next open uses it again. A database whose stored id isn't 32 lowercase hex digits, the only form HoploDex writes, is refused as `DATABASE_DAMAGED` before anything is written._

  _Amended 2026-11-23 (code scanning alerts 98, 99): a "Lock now", a screen lock or a sleep that comes while it is opened still locks it once it is open, by its own lock settings, as it would have had it been open then (FR-033, FR-037, FR-038): the command fails with `DATABASE_CLOSED` ("The database opened, and HoploDex locked it at once because …"), and the chooser has the lock's `closed` notice. The passphrase that opened it is still saved or refreshed first, as on success (FR-018)._

  _Amended 2026-12-21: it is still saved or refreshed, as on success, but after the database is locked, not before. A lock that comes while it is saved gets the same answer. The idle lock counts as one of these locks, and its time runs while the keyring is asked after an open._

  _Amended 2026-11-23 (code scanning alert database-files/cwe-770/src-tauri/src/commands/firearms.rs#ops.list_firearms): a database with a name in `firearm_types`, `action_types`, `registration_classes` or `accessory_kinds`, or a `generic_thumbnail_key` in `firearm_types` or `accessory_kinds`, longer than 200 characters or 800 bytes, which no HoploDex writes, is `DATABASE_DAMAGED`, before anything is written; so are a copy (restore, passphrase change) and a backup with one._

  _Amended 2026-11-24: the lookup-length check is gone, and the schema is compared by each object's type, name and table, not its SQL text. Only a database HoploDex didn't write holds such a value, which [docs/attack-surface.md](../../../docs/attack-surface.md)'s threat model puts out of scope, so such a database now opens._

  _Amended by [spec 041](../../041-copy-changes/spec.md): `open_database` also fails with `DATABASE_LINKED_ELSEWHERE` when the file is a linked copy that belongs to another installation, with no `takeOver` and no "open anyway" (041 FR-006), and with the code of any other failure of a linked copy's part of opening (`LINK_*`; a damaged link is `DATABASE_DAMAGED`). Opening a linked copy on its own installation also starts its recording (041 FR-009), and a backup opened directly is opened unlinked (041 FR-008). The same holds for the open that follows `upgrade_database`._

### `remove_recent_database`
- **Input**: `{ path: string }` → **Output**: `{ removed: true }`
- Also deletes the saved keyring passphrase for it (FR-018). Never touches the file.

### `locate_database`
- **Input**: `{ path: string; newPath: string }` → **Output**: `RecentDatabase`
- Replaces an unavailable entry's path (FR-012) and keeps its other fields, except `leftModifiedAt`, which is forgotten: the file found may be a copy (FR-040).
  _Amended 2026-10-09 ([#62](https://github.com/exodious/HoploDex/issues/62)): the entry is also marked located (in `machine.json`, not in `RecentDatabase`) until the database opens at the new path. Until then `restore_backup` won't replace the file there, since nothing yet shows it is the database the entry's id and backup folder were cached from._
  _Amended 2026-11-21: a `newPath` that names a server or a device is taken only when the user picked it in `choose_database_file`, which uses that pick up; otherwise it is `VALIDATION_ERROR`, before anything looks at the path. **Locate…** uses `choose_database_file` for every file, and an entry located there opens from the recent list._
  _Amended 2026-11-22: until it opens at the new path, the entry's saved passphrase isn't used either: `open_database` asks in the native dialog (see its 2026-11-22 note)._
  _Amended 2026-11-23: the record of the backups this computer made of the database (`machine.json`'s `madeBackups`) stays at the old path, so the backups made before it was located are listed and restorable but never rotated (code scanning alert database-files/cwe-639/src-tauri/src/services/backups.rs#rotate)._
  _Amended 2026-12-10 (code scanning alert paths/cwe-73/src-tauri/src/session/grants.rs#is_server_or_device): every `newPath` must be the user's pick, local paths included. The entry records that (`picked`); one re-located by an earlier version is listed unavailable, without its path being looked up, until located again (data-model.md "Machine-local")._

---

## Commands: the open session

### `get_database_status`
- **Input**: none → **Output**: `DatabaseStatus` · **Errors**: `DATABASE_CLOSED`

### `resolve_pending_changes`
- **Input**: `{ action: "resume" | "discard" }`
- **Output**: `{ draft: Draft | null }`. `draft` is present for `resume` and absent for `discard`.
- Removes the `pending_changes` row either way (FR-039). Collection commands are accepted from then on.

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): four actions (`resume`, `opened`, `notOpened`, `discard`). `resume` keeps the row, and only `opened` or `discard` deletes it._

### `stage_pending_changes`
- **Input**: `{ draft: Draft | null }` → **Output**: `null`
- Keeps the draft in backend memory only (research §16). `null` clears it. Validated: `VALIDATION_ERROR` with `fieldErrors.values` over 1 MiB, `fieldErrors.mode` for a kind and mode that don't go together (`coverage`, `dispose` and `restore` are firearm-only), `fieldErrors.targetId` when a target is missing (or given for an add), `fieldErrors.label` over 200 characters.

  _Amended by [spec 006](../../006-accessory-links/contracts/tauri-commands.md#pending-changes-amended-content): `Draft.kind` also takes `"accessory"`, with the same modes as `"firearm"`, so `coverage`, `dispose` and `restore` are no longer firearm-only (006 FR-027)._

### `dismiss_note`
- **Input**: `{ note: "diskEncryption" | "openedBackup" | "restored" }` → **Output**: `null`
- `diskEncryption` sets `app_state.disk_encryption_note_dismissed` (housekeeping, FR-008). The other two are session-only.

  _Amended by [spec 009](../../009-upgrade-readiness/contracts/tauri-commands.md#dismiss_note-amended-fr-017): `note` also takes `"upgraded"`, session-only like the other two (009 FR-017)._

### `note_activity`
- **Input**: none → **Output**: `null`. Called at most once per second while there is input (research §15).

### `set_idle_paused`
- **Input**: `{ reason: "nativeDialog"; paused: boolean }` → **Output**: `null`

_Amended 2026-12-20: `note_activity`, and the end of a `set_idle_paused` pause, also restart the idle time of a database waiting for its upgrade ([009 research.md §5](../../009-upgrade-readiness/research.md))._

### `close_database`
- **Input**: `{ reason: "closed" | "switched" }` → **Output**: `CloseOutcome`
- The normal close (FR-010, FR-022, FR-025, FR-032). Emits `session:closing`, then, if a backup runs, `backup:progress`, then `session:closed`. Within the application a database is closed by locking it (`lock_database`); this command remains for the "couldn't be shown" panel (contracts/ui-databases.md §13, research §17).

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): served while pending changes are unresolved or resuming, leaving them as they were; the pending changes dialog offers it too (FR-017)._

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): after a delete, a normal close or lock first rewrites the file, emitting `rebuild:progress`; the backup is made from the new copy, which then replaces the file ([commands and the session](../../../docs/architecture/commands-and-session.md))._

### `lock_database`
- **Input**: `{ draft: Draft | null }` → **Output**: `CloseOutcome`

- "Lock now" (FR-033, FR-035). No confirmation. The draft, if any, becomes pending changes, and then the same normal close runs with `reason: "lockedByUser"`. The idle and screen-lock locks run the same procedure from the backend, using the staged draft.

  _Amended by [spec 042](../../042-linked-copies-desktop/spec.md): before the connection closes (a close or a lock, not a sleep or a shutdown), a linked collection's unsent changes are written, after `session:closing`; an exchange folder that can't be written doesn't fail it and leaves a chooser notice, `changesNotSent`. Nor does a folder that doesn't answer (042 FR-011)._

### `skip_backup`
- **Input**: none → **Output**: `null`. Stops the backup the current close is making (FR-027). The changes stay waiting. Anything else running is left alone.

### `quit_application`
- **Input**: none → **Output**: never returns normally (the process exits)
  _Amended 2026-11-06: a new command, `quit_listener_ready` (no input, no output), tells the backend the page listens for `app:quit-requested`. Until it does, a close or quit with no database open exits at once rather than emitting a request nobody can answer._
- Normal close with `reason: "quit"` if a database is open, then exit. The frontend calls it after `app:quit-requested` and the unsaved-changes question.

---

## Commands: settings (User Stories 3, 5, 6)

### `update_backup_settings`
- **Input**: `{ enabled: boolean; keepCount: number; location: { kind: "default" } | { kind: "custom"; path: string }; existingBackups?: "move" | "leave" | "delete" }`
- **Output**: `{ settings: CollectionSettings; existingBackups: ExistingBackupsOutcome | null }` (`null` when the location did not change, or the old folder held no backups; `{ action: "leave" }` after `leave` for an old folder that couldn't be read, whose backups weren't counted)
- **Errors**: `VALIDATION_ERROR` (`fieldErrors.keepCount`, `fieldErrors.location`); for a changed location, `BACKUPS_AT_OLD_LOCATION` or `OLD_BACKUP_LOCATION_UNAVAILABLE` when `existingBackups` is missing (or, for an unreadable old folder, is not `leave`); for `move`, `BACKUP_LOCATION_UNAVAILABLE` and `INSUFFICIENT_SPACE`, checked before anything is written; for `delete`, `BACKUPS_NOT_ALL_DELETED`; `OPERATION_IN_PROGRESS`; `OPERATION_STOPPED` (`move` or `delete` stopped by a sleep)
  _Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#commands-that-check-reach): inside a Flatpak, a custom `location.path` that differs from the saved location is checked for reach before anything is written (an unchanged one writes nothing, so saving the other settings isn't stopped): `VALIDATION_ERROR` with `fieldErrors.location` set to the out-of-reach message, and for `move`, `BACKUP_LOCATION_UNAVAILABLE` with `reason: "outOfReach"` (011 FR-004)._

  _Amended 2026-11-21: `location` is `{ kind: "default" } | { kind: "current" } | { kind: "chosen"; token: string }`: the page never names a folder. `current` keeps the saved location as it is. `token` is what the new scoped command `choose_backup_folder` returned: no input, it opens the system's folder chooser from Rust and returns `{ token: string; path: string } | null`, holding the folder for the open session. A token that isn't a held answer is `VALIDATION_ERROR`. A save that is refused, or that waits for `existingBackups` (`BACKUPS_AT_OLD_LOCATION`, `OLD_BACKUP_LOCATION_UNAVAILABLE`), leaves the token for the next call; one that saves uses it up._

  _Amended 2026-11-23: a `chosen` folder that saves is recorded in `machine.json` as chosen here for this database, which makes it the location used here. `current` keeps the saved location as it is and records nothing: one not set up on this computer stays saved as it is and is still not used here. Every folder chosen here stays recorded, and choosing `default` forgets none, so a location chosen here earlier that a restore brings back is still used, without `chosenElsewhere`. A changed location is judged by the folders as this computer resolves them (code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder)._

- A collection change (FR-025). Lowering `keepCount` does not delete anything straight away; the next successful backup rotates.
- **A changed location** (FR-026, research §22) is one whose resolved folder differs from the current one's. With backups of this database in the old folder, nothing is saved until the user has chosen:
  - `leave`: the settings are saved; the backups stay where they are and are no longer the database's.
  - `delete`: sent only after FR-029's destructive confirmation, which it stands for, as `takeOver: true` does for a take-over. The old folder's backups are deleted as by `delete_all_backups` (secure deletion, `backups_delete:progress`, stopping between files), and the settings are saved only if every one was deleted. Otherwise nothing is saved, and the command fails with `BACKUPS_NOT_ALL_DELETED`, or with `OPERATION_STOPPED` at a sleep.
  - `move`: the new folder's availability and space are checked, the settings are saved, then the backups are moved oldest first as a long-running operation (`moveBackups`), each hard-linked on the same drive, or copied, verified byte for byte and the original securely deleted. A name already taken at the new folder is never overwritten. The move ends at the first failure, keeping the new location; `leftBehind` reports what stayed in the old folder and why (`nameTaken` when names were the only reason). Nothing is rotated.
  - The cached backup folder in this computer's recent entry is refreshed whenever the location is saved (research §8, §11).
- **Progress** (`move`): `backups_move:progress` `{ processed; total; showNow }` in bytes, copying and reading back each counted (research §22); `showNow` as for `backup:progress`. The first event, with the total, is sent within 100 ms, once the checks have passed. A same-drive move reports each file's bytes as it is linked.

### `update_lock_settings`

_Amended by [spec 043](../../043-lock-per-computer/contracts/tauri-commands.md): the command saves this computer's settings (`idleMinutes`, one of 1, 2, 5, 10, 15, 30, and `onScreenLock`) to `machine.json`; `idleEnabled` is gone._
- **Input**: `{ idleEnabled: boolean; idleMinutes: number; onScreenLock: boolean }`
- **Output**: `CollectionSettings` · **Errors**: `VALIDATION_ERROR`
- A collection change (FR-025, FR-034). Takes effect at once: the idle clock restarts.

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/tauri-commands.md#new-update_review_settings): `update_review_settings` saves the two review periods._

### `save_passphrase` 🔑
- **Input**: `{ passphrase: string }` → **Output**: `{ passphraseSaved: true }`
- **Errors**: `PASSPHRASE_INCORRECT` (checked with the page-1 probe, research §1a; `fieldErrors.passphrase`), `KEYRING_UNAVAILABLE`
- The UI sends it only after the FR-017 confirmation.

  _Amended 2026-11-04: **Input**: none. The native passphrase dialog says what saving it gives away (the FR-017 confirmation) and asks for it; a passphrase that isn't the database's is asked for again there. `PASSPHRASE_CANCELED` answers its Cancel, and the close of the database takes it down._

### `forget_saved_passphrase`
- **Input**: `{ path?: string }` (defaults to the open database) → **Output**: `{ passphraseSaved: false }`
- **Errors**: `KEYRING_UNAVAILABLE` (the keyring can't be reached to delete it; nothing is changed)
- The keyring entry is per database id, so every recent entry for that database stops being marked saved.

---

## Commands: long-running operations (User Stories 3, 4)

Each registers in the operations registry (research §13): at most one at a
time (`OPERATION_IN_PROGRESS`); the idle clock pauses while it runs; and a
sleep stops it (FR-037).

### `change_passphrase` 🔑
- **Input**: `{ currentPassphrase: string; newPassphrase: string }`
- **Output**: `{ oldFileRemoved: boolean; oldFilePath?: string; passphraseSaved: boolean }`
- **Errors**: `PASSPHRASE_INCORRECT` (current, `fieldErrors.currentPassphrase`, checked on the file's first page, research §1a), `VALIDATION_ERROR` (new, `fieldErrors.newPassphrase`: too short, a NUL, or the same as the current passphrase once both are NFC-normalized), `INSUFFICIENT_SPACE` (checked before anything is written), `PENDING_CHANGES_UNRESOLVED` (the copy would drop them, FR-039), `REPLACE_FAILED` (the original is unchanged and is reopened with the current passphrase, so the session stays open), `OPERATION_STOPPED`, and `INTERNAL_ERROR` when the new copy fails its checks (research §4; nothing is changed)
- **Progress**: `passphrase_change:progress` `{ phase: "copying" | "checking" | "replacing"; processed: number; total: number }` (bytes; `checking` and `replacing` are indeterminate, with `total: 0`). The first `copying` event, with the total, is sent once the space check has passed and before the current passphrase is checked, whose key derivation takes longer than SC-005's 100 ms; a `PASSPHRASE_INCORRECT` refusal can follow it
- Copy, verify, then replace (FR-015, FR-016, research §3, §4). Sets `changes_waiting` in the new copy (FR-025). Updates the saved keyring passphrase when there is one (FR-018). If the old file cannot be removed, `oldFileRemoved: false` and `oldFilePath` are returned (US4-5).

  _Amended 2026-11-04: **Input**: none. The native passphrase dialog asks for the current passphrase and the new one twice, checks the new one as it is typed, and checks the current one against the file while it waits, asking again under that field when it is wrong; `PASSPHRASE_CANCELED` answers its Cancel. The copy starts once it has closed, so the first `copying` event comes after the current passphrase is checked._

  _Amended 2026-11-21: a photo or document over 31 MiB stored before 001's limits, which no connection reads ([001 spec FR-007, FR-010](../../001-firearms-inventory/spec.md)), doesn't stop the change: the copy carries it unchanged, with the rest._

  _Amended 2026-12-26: any lock or a quit stops it, not only a sleep, until the old file is being replaced._

### `list_backups`
- **Input**: `{ databasePath?: string }` (defaults to the open database; given for a damaged database that cannot be opened, research §8)
- **Output**: `{ folder: string; available: boolean; backups: BackupInfo[] }` (newest first). `BackupInfo.madeAt` is the local time in the backup's name, without a zone (`2026-09-25T14:30:05`)
- **Errors**: `NOT_FOUND` when `databasePath` is not in this computer's recent list, which is where its backup folder and id are cached

  _Amended 2026-12-10: a `databasePath` that isn't on the recent list is `VALIDATION_ERROR`, here and in `restore_backup`; `NOT_FOUND` is left for a listed entry with no cached backup folder or id (see [`open_database`](#open_database-))._

  _Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#shared-types-amended): the output (`BackupList`) also carries `unavailableReason?: "outOfReach"` when `available` is false because the backup folder is outside what a Flatpak may reach. That is not an error (011 FR-004)._

  _Amended by [spec 009](../../009-upgrade-readiness/contracts/tauri-commands.md#list_backups-amended-fr-013): each `BackupInfo` also carries `beforeUpgradeTo` (009 FR-013)._

### `restore_backup` 🔑
- **Input**: `{ backupPath: string; backupPassphrase: string; databasePath?: string }` (`databasePath` only when restoring a damaged database with nothing open)
- **Output**: `DatabaseStatus` (the restored database is open), with `notes.restoredWithPassphraseOf` set
- **Errors**: `PASSPHRASE_INCORRECT` (for the backup, checked on its first page before anything is copied), `DATABASE_DAMAGED` (the backup itself fails verification), `BACKUP_LOCATION_UNAVAILABLE` (checked before anything is written; not for a damaged database), `INSUFFICIENT_SPACE` (checked before anything is written: room for the restored copy in the database's folder and for the "before restoring" backup in the backup folder), `RESTORE_CANCELED` (the "before restoring" backup failed), `NOT_FOUND` (the backup is gone), `REPLACE_FAILED` (the database is then closed, since the backend holds no passphrase for it: `session:closed` is emitted and the user opens it again), `OPERATION_STOPPED`
- **Progress**: `restore:progress` `{ phase: "copying" | "checking" | "savingCurrent" | "replacing"; processed; total }`. The first `copying` event, with the total, is sent once the location and space checks have passed and before the backup's passphrase is checked, as for `change_passphrase`; a `PASSPHRASE_INCORRECT` refusal can follow it
  _Amended by [spec 011](../../011-flatpak/contracts/tauri-commands.md#commands-that-check-reach): inside a Flatpak, `restore_backup` also fails with `LOCATION_OUT_OF_REACH` when the backup file is outside what that copy may reach (`ReadFile`), and, with nothing open, when `databasePath` is (`DatabaseFolder`), before the "before restoring" backup or any scratch file; its "before" backup into an out-of-reach custom folder stops the restore with `BACKUP_LOCATION_UNAVAILABLE` and `reason: "outOfReach"`. `check_backup` checks only the backup file (`ReadFile`; `BackupCheck` has no folder to report) (011 FR-004)._

- _Amended by [spec 041](../../041-copy-changes/spec.md): `restore_backup` and `check_backup` also fail with `LINK_RESTORE_REFUSED` when the database to be replaced or the backup is linked (041 FR-041)._
- Steps in research §8. `savingCurrent` is the "before restoring" backup, made whatever the once-a-day limit says and even when automatic backups are off (FR-028); if it fails or is stopped, the restore is abandoned and the database is unchanged. A damaged database is renamed aside, not deleted, and its new path is returned in `notes.damagedFileKeptAt`.

  _Amended 2026-10-09 ([#62](https://github.com/exodious/HoploDex/issues/62)): with `databasePath`, the backend authorizes the target itself and no longer takes the web view's word for it. `databasePath` must be in this computer's recent list (as for `list_backups`), else `NOT_FOUND`. `backupPath` must be in that entry's cached backup folder, and the database id stored inside the backup (read when its passphrase is checked) must be the entry's cached one, else `VALIDATION_ERROR` with `fieldErrors.backupPath`. An entry `locate_database` re-pointed and that hasn't opened at its new path since is refused with `VALIDATION_ERROR` and `fieldErrors.databasePath`. What is at `databasePath` must be a regular file or nothing, never a symlink (not followed), a directory or anything else, else `VALIDATION_ERROR` with `fieldErrors.databasePath`; it is checked before anything is closed and again right before it is renamed aside, and what was renamed is checked after, so a swap in between is put back and refused with `REPLACE_FAILED`, as is a `damaged` name that is already taken. No refusal changes a file. The frontend needs no new code: the dialog only offers the listed backups and shows the message of any other refusal._

  _Amended by [spec 009](../../009-upgrade-readiness/contracts/tauri-commands.md#restore_backup-amended-fr-019): `restore_backup` takes `upgrade?: boolean`, refuses an older-layout backup without it as `UPGRADE_NEEDED`, upgrades the restored copy with it, and gains the progress phase `"upgrading"`; the new unscoped `check_backup` runs first (009 FR-019, [research.md §9](../../009-upgrade-readiness/research.md))._

  _Amended 2026-11-22: without `databasePath` too, the database id stored inside the backup must be the open database's, checked by `check_backup` and again before anything is copied, else `VALIDATION_ERROR` with `fieldErrors.backupPath`: only the open database's own backups replace it. A backup made before the database got a new id (one opened from a backup) is refused, as for a damaged database._

  _Amended 2026-11-26 ([#240](https://github.com/exodious/HoploDex/issues/240)): when a lock (Lock now, the idle lock, a screen lock, a sleep or a shutdown) closes the restored database before `notes.restoredWithPassphraseOf` and `notes.damagedFileKeptAt` are dismissed, the backend keeps them in memory by the database's id and puts them back in that database's `DatabaseStatus` at its next open in this run, so they are still shown once. `notes.upgraded` is not kept._

  _Amended 2026-12-21: the saved passphrase is refreshed before the restored database is reopened, not after. Over the open database, when there is a saved passphrase to refresh, a "Lock now", the idle lock, a screen lock (with "lock when the screen locks" on) or a sleep that came during the restore, or comes while the passphrase is refreshed, ends the session at once (`session:closed` and the chooser's `closed` notice). The restored database is then not reopened: the command fails with `DATABASE_CLOSED` ("The database opened, and HoploDex locked it at once because …"), and `notes.restoredWithPassphraseOf` is kept for the next open. It isn't reopened either when the session ended otherwise meanwhile._

  _Amended 2026-11-04: **Input**: `{ checkId: number; databasePath?: string; upgrade?: boolean }`, with no passphrase. `checkId` is what `check_backup` returned once the passphrase typed in the native dialog opened the backup; the backend kept that passphrase, wiped when dropped, and the restore uses it, once. A check that is gone (dropped at Cancel by the new unscoped `drop_backup_check { checkId }`, a screen lock, a sleep, a shutdown or a close) or was for another target is `OPERATION_STOPPED`, with nothing changed._

  _Amended 2026-11-23 (code scanning alerts 98, 99): a "Lock now", a screen lock or a sleep that comes while the restored database is opened still locks it once it is open, by its own lock settings, as it would have had it been open then (FR-033, FR-037, FR-038), or, for a restore over the open database, by the settings of the database it replaced too: the command fails with `DATABASE_CLOSED` ("The database opened, and HoploDex locked it at once because …"), and the chooser has the lock's `closed` notice. A restore over the open database also emits `session:closed` with `reason: "closed"` for the session it ended._

### `delete_all_backups`
- **Input**: `{ confirmed: boolean }` → **Output**: `{ deletedCount: number; failedPaths: string[] }`
- **Errors**: `CONFIRMATION_REQUIRED` when `confirmed` is false (FR-029);
  `OPERATION_STOPPED { operation: "deleteBackups", deletedCount }` when the
  computer went to sleep mid-run (FR-037)
- Deletes only this database's backups (the `<id8>` listing of research §7,
  never another database's files in a shared custom folder), each by secure
  deletion (research §12). It stops between files; a file whose overwrite
  was under way when stopped is removed without finishing it

  _Amended 2026-11-23: the folder is the backup location as this computer uses it (code scanning alert paths/cwe-73/src-tauri/src/services/backups.rs#resolve_folder)._
- **Progress**: `backups_delete:progress` `{ processed; total }` (files)

---

## Events (backend → frontend)

| Event | Payload | Meaning |
|---|---|---|
| `session:closing` | `{ reason: CloseReason }` | A normal close has started. The frontend shows the closing screen (a backup may follow) |
| `backup:progress` | `{ processed: number; total: number; showNow: boolean }` | bytes. `showNow` is true when the estimate is over 1 s (research §7). Otherwise the frontend shows the bar only if the close is still running 1 s later |
| `session:closed` | `{ reason: CloseReason; databasePath: string; outcome?: CloseOutcome; stoppedOperation?: OperationKind }` | The database is closed. The frontend drops **all** collection state and shows the chooser with `databasePath` selected (FR-020, FR-033). For `sleep`, `shutdown` and `takenOver` it is emitted **before** the backend finishes closing (research §14), so what is only known later (the stopped operation's count, pending changes that could not be kept) comes as chooser notices |
| `chooser:notices` | `{}` | A chooser notice was kept after the chooser may already be showing (an immediate close's later steps). The chooser calls `get_chooser_state` and adds its notices |
| `passphrase_change:progress`, `restore:progress`, `backups_delete:progress`, `backups_move:progress` | see above | |
| `import_collection:progress`, `export_collection:progress` | unchanged from 001 | |
| `system:clear-passphrase-fields` | `{}` | The screen locked or the computer is going to sleep. Every passphrase field resets (FR-007), whatever the state |
| `app:quit-requested` | `{}` | The window's close button or an application quit. The frontend asks about unsaved changes, then calls `quit_application` |

_Amended by [spec 008](../../008-hardening-batch/contracts/tauri-commands.md): `session:closing` and `session:closed` carry `sessionId`, and `import_collection:progress` carries `phase`._

_Amended 2026-12-20: `system:clear-passphrase-fields` is also sent at every wake, so a sleep HoploDex was not told of clears the fields too._

_Amended 2026-12-21: a restore that has reached the point of replacing the file isn't stopped by a sleep, so it has no `operationStopped` notice; the lock's `closed` notice still comes. `session:closed`, emitted first, may still name it in `stoppedOperation`, which the page doesn't show._

_Amended 2026-12-20: `system:clear-passphrase-fields` is also emitted when an unanswered upgrade question is dismissed after the idle time (009 FR-010)._

---

## `main.rs` registration

Added to `generate_handler!`: `get_chooser_state`, `create_database`,
`open_database`, `remove_recent_database`, `locate_database`,
`get_database_status`, `resolve_pending_changes`, `stage_pending_changes`,
`dismiss_note`, `note_activity`, `set_idle_paused`, `close_database`,
`lock_database`, `skip_backup`, `quit_application`,
`update_backup_settings`, `update_lock_settings`, `save_passphrase`,
`forget_saved_passphrase`, `change_passphrase`, `list_backups`,
`restore_backup`, `delete_all_backups`. `setup` no longer opens a database.
It manages `Session` (which holds the operations registry and the
`IdleClock`) and `MachineSettings`, starts the system-events listener
(research §14) and the idle clock's 1 s tick, and runs the startup sweeps:
decrypted document copies (001 FR-035), unfinished backup (research §7), and
interrupted swaps (research §4).
