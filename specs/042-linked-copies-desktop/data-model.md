# Data Model: Linked Copies on the Desktop

No database table is added and no migration (spec Assumptions). What is added is one setting in the computer's own settings file, and state that lives in memory for one open session. The collection's link tables are [041's](../041-copy-changes/data-model.md).

_Amended 2026-12-30: the core now has one more table and step, `0018_content_digests`, for saved content hashes ([issue #451](https://github.com/exodious/HoploDex/issues/451)); see [database](../../docs/architecture/database.md)._

## Persisted: the exchange folder

`machine.json` (the app's per-computer settings, never in the collection or a changes file). `RecentEntry` gains one optional field:

| Field | Type | Meaning |
|---|---|---|
| `exchangeFolder` | path, optional | the folder this computer's copy of that database exchanges changes through |

`#[serde(default, skip_serializing_if = "Option::is_none")]`: an older file loads, an entry without one writes none, and a version that doesn't know the field ignores it. It is keyed by the entry, like `backupFolder`, and moves with the entry when a database is re-located. It is set only from a picked folder (a grant token), never from a path the page types. Removing an entry from the recent list forgets it.

## In memory: the exchange state of one open session

Kept in the session beside the idle clock; dropped when the session ends (lock, close, restore, take-over). Nothing here is written anywhere, and no value in it reaches the log.

| Field | Type | Meaning |
|---|---|---|
| `linked` | bool | read when the collection is installed; false for an unlinked collection, which keeps none of the rest |
| `record_form_open` | session id | the page's report (spec FR-007), kept outside the session's mutex; ends with the session, kept through an unlink |
| `apply_waiting` | bool | the last cycle deferred its apply, so closing the form or comparison runs one |
| `saved_since_write` | bool | set by any saving command, cleared by the cycle's write |
| `last_saved_at` | time | the last such save, for the 5-minute quiet stretch |
| `folder_names` | sorted set of finished file names | what the last folder listing saw, to tell a new arrival; none after a cycle that was deferred or could not read the folder, so the next listing tries again |
| `last_cycle` | outcome and time | what the last cycle did: nothing, applied, waiting on conflicts, waiting on a notice, folder unreachable |
| `conflicts` | list of Conflict | what the last comparison found that needs a choice (below) |
| `summary` | Summary, optional | what the last apply changed, until dismissed |
| `problems`, `held`, `refused` | lists | the last comparison's, for the Linked copies dialog |

_Amended 2026-12-22: the state also holds what applies with a settle, with each change's incoming value, both as last found and as last listed to the page ([contract](contracts/tauri-commands.md#list_conflicts))._

### Conflict

One row of *Settle conflicts*, built from a core `Change` with `status = conflict`, or from a refused save (research §6).

| Field | Meaning |
|---|---|
| `key` | the core's change key, what a choice names |
| `kind`, `uid`, `fieldGroup` | as the core's |
| `groupLabel` | the words for `fieldGroup` (restore's, 031 FR-010, plus the extra groups of 041), which the page shows |
| `from` | the copy that sent it (its name, plain text) |
| `label` | the record's name; present for a conflict (Clarification 1, approved) |
| `mine`, `theirs` | what each side holds as text; present for a conflict (Clarification 1, approved) |
| `refusal` | the save rule's message, when the row is a refused save instead of a conflict |
| `choices` | `delete`/`keep` for a record changed here and deleted there; `bring back`/`stay deleted` for the reverse; `mine`/`theirs` otherwise (041 FR-018, FR-019) |

A row has no choice until the person makes one; nothing applies until every row has one.

### Comparison with another copy (way B)

Held in the session while the compare dialog is open: the scratch copy's path (deleted on close, lock and stop), the rows (a `Conflict` as above, every one with `mine`, `theirs` and `label`, no default choice) and the step the page is on. Nothing is written to the collection until `apply_other_copy`, and no cycle applies while it is held (FR-007); nothing here reaches the log.

### Summary

| Field | Meaning |
|---|---|
| `at` | when the apply happened |
| `new`, `changed`, `deleted` | lists of `{ label, groups[], from }`; a photo or document is listed under its record |

Labels are read from the local collection (research §8): for a deletion before the apply, otherwise after it.
_Amended 2026-12-21: a firearm's or accessory's label ends with its serial number, and each record has one line, two with the same label included ([issue #453](https://github.com/exodious/HoploDex/issues/453))._
_Amended 2026-12-22: one line per record however many copies or applies changed it, the others named in `alsoFrom` ([contract](contracts/tauri-commands.md#take_changes_summary-and-dismiss_changes_summary))._

### Status (what the strip shows)

Derived, never stored: the most urgent of the states below, from the exchange state and the core's lists.

| Priority | State | From |
|---|---|---|
| 1 | `noticeWaiting` | `link::notices` with `needs_answer` |
| 2 | `conflicts` | `conflicts` not empty |
| 3 | `noFolder` | linked, no `exchangeFolder` |
| 4 | `folderUnreachable` | the last cycle couldn't read the folder, or write to it (`LINK_FOLDER_UNAVAILABLE`, or no room) |
| 5 | `problem` | `Problem::{Mismatch, Numbering, Tampering, LeftOut}` |
| 6 | `moveWaiting` | `held` for `WaitReason::Key`, or a move of this copy that another has yet to confirm |
| 7 | `changed` | `summary` present |
| none | an unlinked collection, or nothing to say | |

## State transitions of the cycle

```text
idle --trigger--> running --stop (lock, close, sleep)--> idle      (nothing saved)
running --notice waits--> idle  (strip: noticeWaiting; nothing applied or written)
running --form open--> read, write; apply deferred until the form closes (its conflict list is kept as it was)
running --files changed while applying--> read, write; nothing applied; a minute later it runs again
running --conflict or refusal--> write only (strip: conflicts)
running --clean--> apply -> summary -> write -> idle
running --folder unreachable--> idle (strip: folderUnreachable)
```

## What the desktop deletes

Nothing of 041's: applied and replaced changes files are deleted only by the core's secure delete (spec FR-018). The summary and conflict lists are memory; when the session drops they go with it.
