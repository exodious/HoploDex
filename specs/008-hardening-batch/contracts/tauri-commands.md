# Contract: Tauri IPC Commands (feature 008 deltas)

A delta against the IPC contract as features 001 to 007 left it (003's
`contracts/tauri-commands.md` for the session, 006's for import, 007's for
the preview). Unchanged commands keep their input, output and errors. They
gain the session header below.

## Every request names its session (FR-004; research.md §2)

- **Header**: every command not in the unscoped list below is sent with
  `HoploDex-Session: <sessionId>`, where `sessionId` is the open session's
  `DatabaseStatus.sessionId`, as a decimal integer. The frontend sends it
  only through `SessionScope.invoke` (research.md §3).
- **The check**: the backend compares the header with the open database's
  session id under the session's lock, before anything else the command
  does. For `close_database` and `lock_database` the check is made where the
  close takes the open database from the session, so a late close or lock
  can't end the session opened after it. On a missing or malformed header, nothing open, or another session
  open:
  - **Error**: `DATABASE_CLOSED`;
  - nothing is read, changed or returned, of any database.
- **Unscoped commands** (`commands_list.rs`'s `UNSCOPED_COMMANDS`):
  - `get_chooser_state`, `create_database`, `open_database`,
    `remove_recent_database`, `locate_database`;
  - `get_database_status`;
  - `quit_application`, `note_activity`, `set_idle_paused`;
    _Amended 2026-11-06: `quit_listener_ready` is unscoped too ([003's contract](../../003-database-protection-management/contracts/tauri-commands.md#quit_application))._
  - `skip_backup`, `cancel_import`;
  - `get_document_opening`, `set_document_opening`;
    _Amended 2026-11-23 (code scanning alert plaintext-lifetime/cwe-922): `set_appearance` is unscoped too. Input `{ appearance: { theme: "auto" | "light" | "dark", browseView: "list" | "tile" } }`, output `null`; it saves the page's color mode and layout in `machine.json` and touches no database. The page reads them at start from `window.__HOPLODEX_APPEARANCE__`, which Rust sets before its first script, not through a command._
    _Amended by [spec 030](../../030-photo-gallery/contracts/tauri-commands.md#set_appearance-amended): `appearance` also takes `slideshowSeconds` and `slideshowAccessories`._
  - `restore_backup`, which requires the header only when it restores the
    open database (no `databasePath`). The header must name the open
    session; anything else is `DATABASE_CLOSED`.
  - `list_backups` and `forget_saved_passphrase`, the same way: the header
    only without `databasePath`.
    _Amended 2026-10-11 (implementation): it was listed as scoped, but the
    chooser lists a damaged database's backups, and forgets a database's
    saved passphrase, with nothing open (003's `databasePath`)._
- **Scoped**: everything else, including `close_database`,
  `lock_database`, `stage_pending_changes`, `resolve_pending_changes`,
  `dismiss_note`, `update_backup_settings`, `update_lock_settings`,
  `save_passphrase`, `delete_all_backups`, `change_passphrase`, and every collection, media,
  preview, mount, entry, insurance, import and export command.

`tests/session_scope_test.rs` fails when a command takes `State<Session>`
but isn't unscoped, or is unscoped but takes `ScopedSession`.

## Shared types (amended)

```ts
type DatabaseStatus = {
  // …unchanged fields…
  sessionId: number;   // NEW: this open's session id (research.md §1); never 0
};

type PendingSummary = {
  formVersion: number;
  kind: "firearm" | "policy" | "accessory";
  mode: "add" | "edit" | "dispose" | "restore" | "coverage";
  targetId: number | null;
  label: string;
  savedAt: string;
  resumable: boolean;            // the target still exists (unchanged)
  savedByVersion: string | null; // NEW: app_state.last_saved_version (FR-015, FR-016)
  appVersion: string;            // NEW: this build's version, e.g. "1.3.0"
};
```

_Amended 2026-12-30: `PendingSummary.kind` and `Draft.kind` also take `"location"`, with mode `"add"` or `"edit"` ([#491](https://github.com/exodious/HoploDex/issues/491))._

## Commands (amended)

### `resolve_pending_changes` (amended: FR-003, research.md §6)

```ts
input:  { action: "resume" | "opened" | "notOpened" | "discard" }
output: { draft?: Draft; pending?: PendingSummary }
```

| Action | When | Effect | Output |
|---|---|---|---|
| `resume` | pending changes are unresolved | Moves to resuming; collection commands are served; **the row stays** | `{ draft }` |
| `opened` | resuming | The form has opened with the draft: deletes the row and keeps the draft as the session's staged draft, so a lock, sleep or shutdown before the form's first staging writes it back | `{}` |
| `notOpened` | resuming | The form couldn't open: collection commands are refused again (`PENDING_CHANGES_UNRESOLVED`) | `{ pending }`, for the dialog |
| `discard` | unresolved | Deletes the row (unchanged) | `{}` |

**Errors**:
- `VALIDATION_ERROR` for an action in the wrong state, with nothing
  changed;
- `DATABASE_CLOSED` as for every scoped command.

A session that ends while resuming leaves the row, and the next open reports
it in `pendingChanges`. Every action that deletes the row records the
last-saved version (FR-015).

### `close_database` (amended: FR-017)

Unchanged in shape. Served while pending changes are unresolved or
resuming: the normal close, with its automatic backup when due. Pending
changes are left exactly as they were, and no backup carries them.

### `import_collection` (amended: FR-006 to FR-009; research.md §8, §9, §11)

_Amended 2026-11-19: the input became `{ fileTokens: string[] }`; see [001's `import_collection`](../../001-firearms-inventory/contracts/tauri-commands.md#import_collection)._

Input and `ImportResult` are unchanged. The backend now:
1. registers the `Import` operation (as before);
2. **reads the file or files in the import helper, without holding the
   session's lock**, emitting progress with `phase: "reading"`;
3. only then saves rows under the session's lock, as before
   (`phase: "importing"`).

**New and changed errors**, all before any row is saved:

| Code | Details | When |
|---|---|---|
| `IMPORT_LIMIT_EXCEEDED` | `{ file: string; sheet?: string; limit: ImportLimit }` | A file passed one of the limits (data-model.md "Import limits"). The message names the file, the sheet of a workbook, and the limit, for example `inventory.xlsx, sheet "Sheet3": more than 100,000 rows. HoploDex imports at most 100,000 rows per table.` |
| `VALIDATION_ERROR` | — | As before: the file couldn't be read (`<file>: could not read the file.`), now also when the helper died, passed its time limit or sent a malformed frame, and when a workbook's declared sizes don't match its content. No parser detail is shown. |
| `OPERATION_STOPPED` | `{ operation: "import", importedCount: 0 }` | `cancel_import` stopped the reading, and only that. Nothing was imported. |
| `DATABASE_CLOSED` | — | The session ended, or began an immediate close, while the file was read (a lock, screen lock, close, switch, take-over, sleep, shutdown or quit). The helper was killed and nothing was imported. The frontend's scope has ended, so nothing is shown. |

_Amended by [spec 028](../../028-import-limits/contracts/spreadsheet-format.md): the row limit is 25,000, so the example reads "more than 25,000 rows"._

`ImportLimit` = `"fileSize" | "unpackedSize" | "zipEntries" | "sheets" |
"rows" | "columns" | "cells" | "cellText" | "totalText" | "sharedStrings"`.

_Amended 2026-11-22: `ImportLimit` gains `"mountedEntries"`, which `import_collection` meets after the rows are saved, when the conflicts would list more than 100,000 firearms and accessories mounted on the firearms and accessories they would replace, counting one's list again for each row that matches it; the rows imported before stay. Its message names the file of the conflict's table, as in `firearms.csv: its rows would list more than 100,000 mounted firearms and accessories in all, counting a firearm's or accessory's again for each row that matches it. HoploDex lists at most 100,000 for one import, and kept the rows already imported.` (code scanning alert 81)._

_Amended 2026-11-24 (PR 229's follow-ups, milestone 0.1.1): for a workbook whose table sheets are named, the `"mountedEntries"` error's `details.file` is the file alone and `details.sheet` the sheet, as for every other limit; the message is unchanged (`inventory.xlsx, sheet "Firearms": its rows would list …`). Any error once a row is saved, `OPERATION_STOPPED` from a sleep while rows are saved included, carries `details.importedCount`, the number of records saved, beside its own details; such an import uses its chosen files up rather than putting them back, since importing them again would add those rows twice. Only an error with no `importedCount`, or `importedCount: 0`, puts them back._

Row-level errors are unchanged (FR-009), except that the free-text field
maximums (below) now give row errors.

### `create_firearm`, `update_firearm`, `dispose_firearm`, `create_accessory`, `update_accessory`, `dispose_accessory`, `create_insurance_policy`, `update_insurance_policy` (amended: research.md §10)

`VALIDATION_ERROR` with `fieldErrors[<field>] = "<Label> can be at most <n>
characters."` for a free-text field over its maximum (data-model.md
"Validation: free-text field maximums"). The import's rows get the same
message as a row error.

## Commands (added)

### `cancel_import`

- **Input**: none → **Output**: `null`. Unscoped.
- Stops the running import if it is still reading its files. The reading
  ends within 1 s (SC-004), and `import_collection` then fails with
  `OPERATION_STOPPED` (`importedCount: 0`).
- Does nothing if no import is running, or once rows are being saved: that
  phase is stopped only by a sleep, as before.

_Amended 2026-11-24 (PR 229's follow-ups, milestone 0.1.1): `resolve_import_conflicts` now registers the `Import` operation too (`OPERATION_IN_PROGRESS` while another runs), so a sleep, lock or quit stops it between conflicts and between mounts, as it stops an import's saving. Each overwrite or duplicate is saved on its own; a stop keeps the ones saved and fails with `OPERATION_STOPPED` `{ operation: "import", importedCount }`, their number, and any other error after one is saved carries `importedCount` too. The import is closed either way. `cancel_import` doesn't stop it._

_Amended 2026-11-29 (issue #96): `import_collection` and `resolve_import_conflicts` no longer commit each row on its own: they commit rows in batches of 100, and then the mounts in batches of 100. Each row is still saved whole or not at all, and a stop commits the rows before it, so it keeps them as before. `details.importedCount` counts committed records. After an error that makes SQLite roll the batch back (a full disk can), that batch's rows are not saved or counted, or its mounts not made; a failed commit, a crash or a power loss part-way through loses the batch in progress._

_Amended 2026-11-27 (issue #249): only a sleep or the OS's shutdown stops a resolution (its immediate close stops the running operation); a lock, idle lock or quit waits for it to finish, since the idle clock is paused while it runs and a normal close waits for the session. Such a stop no longer stops the mounts. It ends the conflicts there, makes the mounts of every row saved before it, and then fails with `OPERATION_STOPPED` `{ operation: "import", importedCount, undecidedCount, unmountedCount }`, where `undecidedCount` counts the matching rows not decided: those it didn't reach and any whose decision couldn't be applied, and `unmountedCount` the saved rows whose "Mounted on" cell couldn't be applied, so were imported unmounted. The import is still closed, so the files are imported again to decide those rows; the chooser's notice after that sleep or shutdown, the surface the user sees, since the dialog is gone, carries `undecidedCount` and `unmountedCount` too (003 [tauri-commands.md](../../003-database-protection-management/contracts/tauri-commands.md))._

_Amended 2026-12-02 (issues #302, #303): `DATABASE_UNAVAILABLE` from a drive lost part-way through an import carries `details.importedCount` too, so the chosen files are used up. After any other error (a stop excepted) the rows that stayed saved still get their "Mounted on" cells applied as far as the database allows, so an overwritten record doesn't lose the mount it had; the error is unchanged, and the first error is the one reported. A lost drive is left alone._

Registered in `generate_handler!`, `COMMANDS` and
`capabilities/default.json` (`allow-cancel_import`, main web view only), so
`acl_manifest_test.rs` holds.

## Events (amended)

| Event | Payload | Change |
|---|---|---|
| `session:closing` | `{ reason: CloseReason; sessionId: number }` | `sessionId` added: the frontend ends only that session's scope. |
| `session:closed` | `{ reason; databasePath; outcome?; stoppedOperation?; sessionId: number }` | `sessionId` added, as above. |
| `import_collection:progress` | `{ phase: "reading" \| "importing"; file: string; processed: number; total: number }` | `phase` and `file` added. In `reading`, `file` is the base name of the file being read (the dialog's "Reading <file>…") and `processed`/`total` are bytes across the files. In `importing`, `file` is empty and the counts are rows (as before). |

## Process modes (amended)

`main.rs` checks, before anything else:
- `--render-helper` (TIFF, 007, unchanged);
- `--webkit-sandbox-probe` (007, unchanged);
- **`--import-helper`** (new): the import helper (research.md §8). It reads
  frames on stdin and writes them on stdout, confined, with a 512 MiB data
  limit where the OS enforces one. It is never started by anything but
  `import_collection`.
