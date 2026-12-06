# Data Model: Audit Mode

No table, column or migration changes. The only stored values this feature changes are the existing `verified_on` and `value_updated_on` of records the user marked or put back (spec FR-005). A run lives in the shell's memory.

## AuditRun (memory, per kind: firearm, accessory)

| Field | Meaning |
|---|---|
| `kind` | `"firearm"` or `"accessory"`: the page it was started from |
| `steps` | `RecordRef[]`: the active records the list held when it started, in the list's order (spec FR-002) |
| `passedAtStart` | the steps whose `verifiedOn` was today when it started |
| `outcome` | per step: `"marked"`, `"skipped"`, `"passed"` or none yet |
| `position` | index of the step on screen |
| `finished` | the summary is showing |
| `undo` | `null`, or `{ record, name, changes: VerifiedChange[] }` for the last mark (the bar's one Undo) |
| `marks` | per marked record, the `VerifiedChange[]` its marks replaced, kept from the first one (Undo, and the summary's mounted note) |

`passed` is set at the start for `passedAtStart`, and later for a record verified with another one marked in this run.

## Transitions

| Event | Effect |
|---|---|
| start | `outcome[r] = "passed"` for `passedAtStart`; `position` = first step not passed; `finished` if none |
| Mark verified & next | `outcome[record] = "marked"`; each other `changes` record that isn't marked becomes `"passed"`; `marks[record]` keeps its earlier dates and adds any new record; `undo` = those; then `next` |
| page's own Mark verified (same record, or a step's record) | as above without the move |
| Next | `outcome[record] = "skipped"` unless marked or passed; `position` moves to the next step not passed and still active; `finished` when none |
| Previous | `position` moves to the nearest earlier step not passed and still active; none: no move |
| Undo / revert | `unmark`: `outcome[record]` none; each other `changes` record `"passed"` → none unless in `passedAtStart`; `marks[record]` removed; `undo` cleared; Undo also moves `position` to that record's step. A revert of a second mark, which only goes back to the first one's date, changes nothing |
| Start over | a new run from the list as it is now replaces it |
| the step's record deleted | as Next |
| close, another page, a record opened | no change |
| lock, database closed | the shell is gone; so is the run |

## Counts (the summary)

- **verified**: steps with outcome `marked`
- **already verified today**: steps with outcome `passed`
- **skipped**: steps with outcome `skipped`, or none at the end
- a deleted or disposed record is in none

## Review marker (memory, per record page)

| Field | Meaning |
|---|---|
| `verified` | `null`, or `{ previous: string \| null; changes: VerifiedChange[] }` after Mark verified |
| `value` | `null`, or `{ previous: string \| null }` after Still current |

Cleared when the page unmounts, when **Edit** opens, when the record is disposed or restored from a backup, or when its own revert completes; the audit bar's **Undo** clears `verified`.
