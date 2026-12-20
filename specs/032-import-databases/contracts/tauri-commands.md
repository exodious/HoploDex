# Contract: new Tauri commands (spec 032)

Five new commands, all **scoped** (`session: ScopedSession`, the session named in the `HoploDex-Session` header; a late request is `DATABASE_CLOSED` with nothing run, 008 research.md §2). None is added to `UNSCOPED_COMMANDS`. Each is in `commands_list.rs`'s `COMMANDS`, `generate_handler!`, `capabilities/default.json` and `permissions/` (`acl_manifest_test.rs`, `session_scope_test.rs`). Closing sources reuses 031's `close_restore_sources`; listing this computer's databases reuses `list_databases` (its `recent` rows); thumbnails are not shown. The shapes are in [data-model.md](../data-model.md).

Errors are the existing codes (`NOT_FOUND`, `PASSPHRASE_INCORRECT`, `PASSPHRASE_CANCELED`, `DATABASE_DAMAGED`, `DATABASE_NEWER_VERSION`, `DATABASE_IN_USE`, `INSUFFICIENT_SPACE`, `OPERATION_STOPPED`, `OPERATION_IN_PROGRESS`, `CONFIRMATION_REQUIRED`, `VALIDATION_ERROR` with `fieldErrors`, `RESTORE_SOURCE_CLOSED`, `LOCATION_OUT_OF_REACH`). `RESTORE_NOT_THIS_DATABASE` is not returned for an `other` source.

## `choose_import_database_file() -> ChosenPath | null`

The OS file chooser, in Rust (`Pick::DatabaseFile`, `PickKind::ImportDatabase`), the pick held under the session and returned as the display shape plus a token, as `choose_restore_backup_file` does. `null` if canceled. A pick made before a lock is gone after it.

## `open_import_source(databasePath) -> RestoreSourceInfo`

Opens one database as a source. `databasePath` is a path in this computer's recent list or one `choose_import_database_file` returned, which is accepted once and put back if the open fails; any other path is `NOT_FOUND`. Tries the other database's saved passphrase first (only for a recent entry with `passphraseSaved` and a database id), then the native passphrase dialog, retrying until opened or canceled. Registered as the operation `OpenRestoreSource` with 031's progress event `restore_source:progress { phase: "copying" | "checking" | "upgrading", processed, total }`.

```ts
type RestoreSourceInfo = {
  sourceId: number;
  origin: "backup" | "other";
  name: string;               // the file name without its extension
  madeAt: string | null;      // the backup stamp or file-name time of a backup; null for an other database
  sizeBytes: number;
  upgraded: boolean;
  closedSourceIds: number[];  // least recently used, closed to make room (at most five open)
};
```

Refuses: the open database's own file or another name for it, a file already open as a source (`VALIDATION_ERROR`); missing; damaged; not a HoploDex database; newer version; in use; no room for the copy of an older layout. Accepts: a backup or copy of the open database, as any other (owner Q7).

## `list_import_records(sourceId, query, kind, hideHere, limit) -> ImportList`

```ts
type ImportList = {
  counts: { firearms: number; accessories: number; policies: number };  // ignore the query
  total: number;      // rows matching query and hideHere
  rows: ImportRow[];  // the first `limit`, by label
};
```

`kind`: `"firearm" | "accessory" | "policy"`. `query` is trimmed and may be empty. `limit` is required: the page sends 200 (the owner's answer, Clarifications P1, as Add to location draws), and the backend takes the page's value and applies no default or cap of its own. Reads only; reads no photo or document bytes; refused (`PENDING_CHANGES_UNRESOLVED`) while this database has unresolved pending changes, as every collection read is.

## `check_import(sourceId, choices) -> ImportCheck`

_Amended 2026-12-10: it runs as the operation `CheckImport`, which a lock, close, screen lock, sleep and shutdown stop, a screen lock or sleep that leaves the database open included (`OPERATION_STOPPED`); a lock or sleep that closes the database may also say so in the chooser. The idle clock is paused while it runs, so the idle time starts once it ends (032 FR-018; [commands and session](../../../docs/architecture/commands-and-session.md))._

_Amended by [spec 043](../../043-lock-per-computer/spec.md): a sleep always locks, so only a screen lock can leave the database open._

Plans the import without writing, for the confirmation and the policy questions. `choices: ImportChoice[]`. A choice naming a row the source does not hold, a `how` that does not fit its row, or the same row twice: `VALIDATION_ERROR`.

## `apply_import(sourceId, choices, answers, confirmed) -> ImportResult`

```ts
type ApplyImport = {
  sourceId: number;
  choices: ImportChoice[];
  answers: { insurance: Record<number, "withoutPolicy" | "alsoCopyPolicy"> };  // by the question's policy row in the source
  confirmed: boolean;
};
```

Recomputes the check; refuses unanswered policy questions (`VALIDATION_ERROR`), any refusal in the check (changing nothing, naming the record), and `confirmed: false` when something would be replaced (`CONFIRMATION_REQUIRED`). Runs as the operation `ImportRecords`, in one transaction through the save rules, stoppable between records; any refusal or stop saves nothing. Marks a backup due as any change does. Never writes the source.

The owner chose 1A ("Select all shown" ticks only the rows drawn), so `choices` stays a list of rows; there is no `matching` form.

## Frontend

`src/features/import-export/importDatabaseService.ts` wraps these with `invokeCommand`; the types above live in `types.ts` beside it. No identifier from a record other than `backupId` reaches the page.
