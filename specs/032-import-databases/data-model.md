# Data Model: Import Records from Other HoploDex Databases

No schema change: every table, column and `uid` this reads or writes exists since 0.1.0 (009 FR-001) or 0.2.0's own steps (031 reads the same). No migration step, no `released.txt` change, no human-seed column. Everything below is in memory, for the life of the session.

## The source

031's `RestoreSource`, in `OpenDatabase::restore_sources` (at most five, least recently used closed to make room). Added:

| Field | Type | Meaning |
|---|---|---|
| `origin` | `backup` \| `other` | `backup`: a backup of the open database (031); `other`: any other HoploDex database (this feature). Decides the id check on open and the words the page uses |
| `name` | text | The file name without its extension; shown to the user, never logged |

A source is never saved, never written, and dies with the session.

## `ImportRow` (what the list returns)

| Field | Type | Meaning |
|---|---|---|
| `backupId` | integer | The row in the source; what the page sends back |
| `kind` | `firearm` \| `accessory` \| `policy` | |
| `label` | text | `compare::describe`'s name for a record or a policy |
| `serialNumber` | text or null | |
| `photoCount`, `documentCount` | integer | Counts only, no bytes (a policy: documents) |
| `status` | `new` \| `here` \| `blocked` | Matched to a record here (§5 of research) or not; `blocked` is a row that cannot be imported at all, with `blockedReason` (for example its identifier is held by a record of another kind here), shown disabled with that reason |
| `blockedReason` | text or null | Set only for `blocked` |
| `matchedLabel` | text or null | For `here`: the name of the record it matches, with "(disposed)" when it is |
| `matchedBy` | `identifier` \| `serial` \| `name` or null | Why it matches |
| `addAsNew` | `allowed` \| `forbidden` | Forbidden where 001 FR-032 would be broken, for `here` rows; with `addAsNewReason` |
| `policyLabel` | text or null | The policy a record is scheduled on in the source, with whether it is here already and whether it has ended |
| `items` | `ImportRow[]` | Accessories mounted on a firearm in the source, each with its own `items` to any depth (their `status` as above); an accessory is not listed on its own (owner, P2) |

No hidden `uid` reaches the page; `backupId` is a row number valid only for that source.

## `ImportChoice` (what the page sends)

| Field | Type | Meaning |
|---|---|---|
| `kind`, `backupId` | | The record |
| `how` | `new` \| `replace` \| `addAsNew` | `new` only for a `new` row; `replace` and `addAsNew` only for a `here` row. The backend recomputes the match and refuses a choice that no longer fits (`VALIDATION_ERROR`) |

A mounted item the user unticked is simply not in the list. A matching record left unticked is not in the list either (Keep existing; owner, P3).

## `ImportCheck` (what `check_import` returns, and `apply_import` recomputes)

| Field | Meaning |
|---|---|
| `policyQuestions` | One per policy a chosen record is scheduled on that matches none here and has not ended: the policy's label, dates, the records it would cover, and whether "also copy it" is available (and why not). Same shape as 031's `InsuranceQuestion`. An ended policy is a `notes` line, not a question |
| `replaces` | The labels of the records Replace existing would change, for the confirmation |
| `unmounted` | Items that will arrive unmounted, and why |
| `refusals` | Choices the save rules refuse, each with its record and reason (a clash, a forbidden duplicate, a limit); any refusal means the batch is not applied |
| `notes` | Spelling changes made to match entry text here (004 FR-026), a nickname left empty because it is used here, an ended policy |

## `ImportResult`

`{ created: { firearms, accessories, policies }, replaced: { firearms, accessories, policies }, photos, documents, mounts, notes }`: counts of what was saved, for the toast. Counts are shown to the user, never logged.

## State rules

- A list or a check against a source that is gone (closed, locked, evicted): `RESTORE_SOURCE_CLOSED`.
- `apply_import` holds the operation `ImportRecords` for its whole run; a second one while it runs is `OPERATION_IN_PROGRESS`.
- Nothing the user chose is kept past the dialog; nothing resumes after an unlock (spec FR-016).
