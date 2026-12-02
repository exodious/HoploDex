# Contract: new Tauri commands (spec 031)

All seven are **scoped**: they take `session: ScopedSession`, so a request names its session in the `HoploDex-Session` header and a late one is `DATABASE_CLOSED` with nothing run (008 research.md §2). None is added to `UNSCOPED_COMMANDS`. Each is in `commands_list.rs`'s `COMMANDS`, `generate_handler!` and `capabilities/default.json` (`acl_manifest_test.rs`, `session_scope_test.rs`). Listing a database's backups reuses `list_backups`; no command takes a backup's path from the page except one `list_backups` returned or one picked through `choose_restore_backup_file`.

Errors use the existing codes. New: `RESTORE_SOURCE_CLOSED` (the source is gone: closed, locked or never opened), `RESTORE_NOT_THIS_DATABASE` (a backup of another database). Reused: `NOT_FOUND`, `PASSPHRASE_INCORRECT`, `PASSPHRASE_CANCELLED`, `DATABASE_DAMAGED`, `DATABASE_NEWER_VERSION`, `DATABASE_IN_USE`, `INSUFFICIENT_SPACE`, `OPERATION_STOPPED`, `OPERATION_IN_PROGRESS`, `CONFIRMATION_REQUIRED`, `VALIDATION_ERROR` (with `fieldErrors`), `LOCATION_OUT_OF_REACH`.

## `choose_restore_backup_file() -> ChosenPath | null`

Opens the OS file chooser in Rust (`Pick::BackupFile`, as `choose_database_file`'s `Pick::DatabaseFile`), holds the pick under the session, returns the chosen path's display shape and a token. `null` when cancelled. A pick made before a lock is gone after it.

## `open_restore_source(backupPath) -> RestoreSourceInfo`

Opens one backup as a source: the listed path (`list_backups`'s, within the backup folder) or a path `choose_restore_backup_file` returned, which is accepted once. Tries the saved passphrase, then asks in the native dialog. Registered as the operation `OpenRestoreSource` (progress event `restore_source:progress { phase: "copying" | "checking" | "upgrading", processed, total }`, stoppable by a lock, sleep or Cancel).

```ts
type RestoreSourceInfo = {
  sourceId: number;
  madeAt: string | null;       // from the file name or stamp
  sizeBytes: number;
  upgraded: boolean;           // read through a temporary copy
  closedSourceIds: number[];   // the source used least recently, closed to make room (at most five are open)
};
```

Refuses: the open database's own file, another name for it, or a file already open as a source (`VALIDATION_ERROR`, "That is the open database itself" / "already open"); not found; damaged; not a HoploDex database; another database's (`RESTORE_NOT_THIS_DATABASE`); newer version; in use; not enough space for the copy (`INSUFFICIENT_SPACE`).

## `close_restore_sources() -> void`

Closes every source of this session and deletes any temporary copy. The dialog calls it when it closes. Idempotent.

Event (not a command): `restore_sources:closed { reason: "screen-lock" | "sleep" | "closed" }`, so an open dialog says its backups were closed.

## `list_restore_deleted(sourceId) -> DeletedList`

What the backup holds that the database lacks, for firearms, accessories and policies.

```ts
type DeletedList = {
  firearms:    { backupId: number; label: string; photoCount: number; documentCount: number }[];
  accessories: { backupId: number; label: string; photoCount: number; documentCount: number }[];
  policies:    { backupId: number; label: string; startDate: string; endDate: string }[];
};
```

## `compare_restore(sourceId, target) -> RestoreComparison`

```ts
type RestoreTarget =
  | { kind: "firearm" | "accessory" | "policy"; recordId: number }      // exists now
  | { kind: "firearm" | "accessory" | "policy"; backupId: number };     // deleted since
```

Returns the comparison in [data-model.md](../data-model.md). A record the backup does not hold is not an error: `heldInBackup: false` with no differences (spec US3-5). Reads only; bytes are not read.

## `get_restore_thumbnail(sourceId, photoBackupId) -> bytes`

One photo's thumbnail from the backup, for the comparison. A photo id the source does not hold: `NOT_FOUND`.

## `apply_restore(sourceId, target, chosenKeys, answers, confirmed) -> RestoreResult`

```ts
type ApplyRestore = {
  sourceId: number;
  target: RestoreTarget;
  chosenKeys: string[];                            // keys from the latest comparison
  answers: {
    insurance?: "withoutPolicy" | "alsoRestorePolicy";
    nickname?: string | null;                      // a deleted firearm whose nickname is taken: another one, or "" for none (the page sends "" until one is typed)
  };
  confirmed: boolean;
};
type RestoreResult = { recordId: number; kind: string; restored: Record<string, number> };
```

Recomputes the comparison, refuses unknown keys (`VALIDATION_ERROR`), a missing insurance answer when one is asked, and `confirmed: false` when a current value would be replaced (`CONFIRMATION_REQUIRED`). Runs as the operation `RestoreRecords`, in one transaction through the save rules; any refusal (rules, limits, an identity clash naming the other record) changes nothing. Marks a backup due as any change does.

## Frontend

`src/features/restore/restoreService.ts` wraps these with `invokeCommand`, as the other services do, and the types above live in `types.ts`. No identifier from a record other than the ids above reaches the page.
