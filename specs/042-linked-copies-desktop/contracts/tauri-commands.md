# Tauri Commands: Linked Copies on the Desktop

New commands, in `src-tauri/src/commands/linked_copies.rs` (thin) over `ops` in `src-tauri/core/src/commands/linked_copies.rs`. All take the open session through `ScopedSession` (`DATABASE_CLOSED` with nothing open; `PENDING_CHANGES_UNRESOLVED` while a lock's pending changes wait) except `move_linked_copy_here`. None takes or returns a passphrase, and none takes a path the page typed. Core types are [041's](../../041-copy-changes/data-model.md). `label`, `mine` and `theirs` are present for conflicts (Clarification 1) and a refusal row carries `refusal` and its `key` (Clarification 2); they are optional only for a row that has none.

## Reading state

### `get_link_state`

```ts
input: none
output: {
  linked: boolean;
  name?: string;                       // this copy's name
  exchangeFolder?: string;             // for display only
  status: "none" | "noticeWaiting" | "conflicts" | "noFolder" | "folderUnreachable"
        | "problem" | "moveWaiting" | "changed";
  conflictCount: number;
  copies: { id; name; madeBy?; madeAt; firstOpenedAt?; movedAt?; heardAt?; state: "linked"|"left"|"removed" }[];
  notices: { id; kind: "made"|"opened"|"moved"|"removed"|"left"|"tampering"; about; by; name?: string; at; receivedAt; needsAnswer }[];
  problems: ({ kind: "mismatch"|"numbering"|"tampering"; copy; copyId? } | { kind: "leftOut" } | { kind: "tooMany" })[];
  held: { copyId; copyName; number; reason: "predecessor"|"key" }[];
  refused: { file: string; reason: "damaged"|"signature"|"otherLink"|"newer" }[]; // the first 100
  refusedMore?: number; // refused files beyond those (FR-027)
  lastExchangeAt?: string;
  hasSummary: boolean;
}
```

_Amended 2026-12-19: problems carry `copyId`, and a held file is named by its copy and number._

Reads memory and the link tables; never the folder. Names are plain text. `linked: false` for an unlinked collection, with everything else absent.

_Amended 2026-12-22: the state also has `applied?: { from?: string; new: number; changed: number; deleted: number }` (the summary's counts, and its sender when there is one) and `otherChanges?: { new: Line[]; changed: Line[]; deleted: Line[] }` (what applies with a settle). Each notice also has `aboutId`, the id of the copy it is about._

### `take_changes_summary` and `dismiss_changes_summary`

`take_changes_summary` returns `{ at; new: Line[]; changed: Line[]; deleted: Line[] }` with `Line = { label; groups: string[]; from }` (the summary stays until dismissed); `dismiss_changes_summary` drops it. Memory only.

_Amended 2026-12-22: one `Line` per record, with `alsoFrom?: string[]` naming the other copies that changed it._

### `list_conflicts`

Returns `Conflict[]` (data-model): `{ key; kind; uid; fieldGroup; groupLabel; from; label?; mine?; theirs?; refusal?; choices }`. Reads the last comparison; no folder read. A row for a refused save stands for every change it was for; those keys stay in the backend. `settle_conflicts` answers the rows this returned: one that is new or has other values by then comes back as `conflicts`, with nothing applied.

_Amended 2026-12-22: `settle_conflicts` also comes back as `conflicts`, with nothing applied, when any change, asked about or not, is new since the rows were listed or has a newer value (an added record's later fields, photos and documents are part of its value); a refused save with such a value is tried again. The outcome's `arrived` says so, apart from a refused choice; with no row left to ask, the page closes *Settle* and runs an exchange._

## Setting the folder

### `choose_exchange_folder` and `set_exchange_folder`

`choose_exchange_folder` opens the folder chooser and returns a grant token, like `choose_backup_folder`; `set_exchange_folder({ token })` takes the pick once, checks it can be listed and written in (by making and deleting a probe file, since Windows marks writable folders read-only), stores it on the recent entry and runs a cycle. Refused: `LINK_FOLDER_UNAVAILABLE` (not usable).

_Amended 2026-12-19: the probe, and the code's name._

## Acting

| Command | Input | Does |
|---|---|---|
| `make_linked_copy` | `{ thisName?, newName, destinationToken }` | native passphrase dialog, checked against the open database; `link::make_copy`. Returns `{ copyId }`. Errors: `LINK_CHANGES_WAITING`, `LINK_COPY_EXISTS`, `LINK_FOLDER_UNAVAILABLE`, `VALIDATION_ERROR` (a name over the database-name rule), `PASSPHRASE_INCORRECT`. |
| `exchange_now` | none | one whole cycle; returns the outcome (below) |
| `settle_conflicts` | `{ choices: { [key]: "mine"|"theirs" } }` | `link::trial`, then `link::apply`, then a write; `LINK_CHOICE_NEEDED` if a row lacks a choice; `OPERATION_IN_PROGRESS` (nothing applied or lost) while a record form or saving dialog is open, since FR-007 has no override, one opened while applying included, or when a changes file arrives or goes while it runs (try again); a refusal comes back as `conflicts` again |
| `answer_link_notice` | `{ id, answer: "accept"|"remove"|"removeWithMaker" }` | `link::answer`, then a cycle. Returns `{ offerPassphraseChange: boolean }` after an accepted removal (041 decision 7) |
| `remove_linked_copy` | `{ copyId }` | `link::remove_copy`, then a cycle |
| `give_up_file` | `{ copyId, number }` | `link::give_up`, then a cycle |
| `unlink_collection` | `{ sendFirst: boolean }` | `link::write_before_unlink` when `sendFirst`, then `link::unlink`; `LINK_FOLDER_UNAVAILABLE` refuses and changes nothing; a folder over the scan limit doesn't |
| `set_record_form_open` | `{ open: boolean }` | the page's report (spec FR-007); a change from true to false runs a cycle _Amended 2026-12-19: only when an apply was deferred meanwhile._ |

_Amended 2026-12-23: `settle_conflicts` calls `link::apply` first and `link::trial` only if that is refused, or when a change is new or newer than listed, before listing again ([issue #448](https://github.com/exodious/HoploDex/issues/448))._

_Amended 2026-12-19: neither `make_linked_copy` nor `unlink_collection` takes a `folderToken`; the folder is chosen with `set_exchange_folder` first._

### Outcome of a cycle

```ts
{ result: "nothing" | "applied" | "conflicts" | "noticeWaiting" | "noFolder"
        | "folderUnreachable" | "deferred" | "busy";
  written: number; }
```

`deferred`: a record form is open, or a changes file arrived while applying. `busy`: another operation was running; it is tried at the next trigger. Never an error for what needs no decision.

## Without an open session

### `move_linked_copy_here`

```ts
input: { path: string }   // a picked file or one on the recent list, like open_database's
output: null
```

Asks for the passphrase in the native dialog (`ops::move_here_typed` on a blocking thread, as `open_database`'s), then `link::move_here` with this installation's `MachineIdentity`. Errors: `DATABASE_NOT_FOUND`, `PASSPHRASE_INCORRECT`, `LINK_NOT_LINKED`.

_Amended 2026-12-30: also `OPERATION_STOPPED`, when a sleep or a screen lock that locks stops the move before the copy's keys change; `OperationKind` gains `moveLinkedCopy` ([commands and the session](../../../docs/architecture/commands-and-session.md#a-lock-during-a-restore-a-move-here-an-exchange-or-a-comparison))._

## Events

| Event | Payload | Sent |
|---|---|---|
| `link:status` | `{ status; conflictCount }` | whenever the derived status changes |
| `collection:changed` | `{}` | after an apply, so lists and open records refresh |

## Amended

- **Close and lock** (003's `close_database` and `lock_database` contract): before the connection closes, a linked collection's unsent changes are written, after `session:closing`; a folder that can't be written, or doesn't answer (FR-011), doesn't fail the close and leaves a chooser notice, `ChooserNotice::ChangesNotSent { databasePath }` (Clarification 10).
- **`OperationKind`** gains `exchange`; `OPERATION_IN_PROGRESS` can come from a cycle while another operation runs, and is never shown for a cycle.
- **Error codes** are 041's (`LINK_*`, `DATABASE_LINKED_ELSEWHERE`) and add nothing new. Two exceptions (FR-027): `LINK_CANCELED`, which a scan stopped by a lock or a close returns (the cycle treats it as nothing to report; a settle shows its message), and `LINK_TOO_MANY_FILES`, which a write returns when the folder holds more than a scan reads (the cycle and a settle show the *too many files* problem instead; removing a copy, unlinking and giving up on a file go ahead, FR-027).

## The core changes the owner approved (Clarifications 1 and 2)

041's `Change` gains `label` and, for a conflict, `mine` and `theirs`; a refused save's `CommandError.details` gains `{ key }`. Both are additive, recorded as one-line amendments beside 041 FR-017 and FR-021, and the fields above are always present for conflicts.

## Comparing with another copy (Clarification 7, way B)

### `compare_other_copy` and `apply_other_copy`

The page is one dialog of five steps (spec FR-026); the commands serve steps 2 to 4: `choose_other_copy_file`'s grant picks the file (step 2), `compare_other_copy` asks for the passphrase in the app's window (step 3) and returns the rows (step 4), `apply_other_copy` applies them, and step 5 reuses `make_linked_copy`.

_Amended 2026-12-19: the picker is `choose_other_copy_file`._

- `compare_other_copy({ token })`: `token` from the file chooser (`choose_other_copy_file`'s grant); the native passphrase dialog asks for the other copy's passphrase; returns `Conflict[]` where every row has `mine`, `theirs` and `label` (the core's `compare_copy` lists differences with no clean/conflict split, so every row needs a choice). Errors: `LINK_COPY_UNREADABLE`, `PASSPHRASE_INCORRECT`, `PASSPHRASE_CANCELED`, `VALIDATION_ERROR` (the open collection's own file).

  _Amended 2026-12-22: `choose_other_copy_file` and `compare_other_copy` both check the file first (`check_other_copy`), so the wrong ones are refused before the passphrase dialog._
- `apply_other_copy({ choices: { [key]: "mine"|"theirs" } })`: `link::apply_open`; all or nothing; `LINK_CHOICE_NEEDED` if a row lacks a choice, `OPERATION_IN_PROGRESS` while a record form or saving dialog is open (FR-007; the comparison stays held), `LINK_ROWS_CHANGED` with `details.rows: Conflict[]` when a difference is new or has other values since it was listed (nothing is taken; choose on these rows), and the scratch copy is securely deleted when the dialog closes, on lock and when the app stops, whichever way (`discard_other_copy` closes it early on Cancel or Finish). No cycle applies while the comparison is held; one runs when it is discarded or applied. Output `{ applied: number }`.
