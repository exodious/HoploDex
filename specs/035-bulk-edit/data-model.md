# Data Model: Bulk Edit the Selected Records

No new storage. No migration, column, table or index; the human-testing seed and the import samples are unchanged because no column is added. An edit writes the columns the edit form writes, for the fields FR-003 lists, and sets `updated_at` on the records it changes.

_Amended 2027-01-02: a lock keeps an open bulk edit in `pending_changes` (`kind` `'bulkEdit'`, migration `0019_pending_changes_bulk_edit`; see [003 data-model](../003-database-protection-management/data-model.md), [#496](https://github.com/exodious/HoploDex/issues/496))._

## Fields and their columns

| Field (`field` on the wire) | Column | Firearm | Accessory | Clearable | Value |
|---|---|---|---|---|---|
| `make` | `make` | yes | yes (FR-013) | no | text, entry rules |
| `model` | `model` | yes | yes (FR-013) | no | text, entry rules |
| `firearmTypeId` | `firearm_type_id` | yes | no | no | a `firearm_types` id |
| `actionTypeId` | `action_type_id` | yes | no | yes | an `action_types` id the type allows |
| `caliber` | `caliber` | yes (required) | yes | accessory only | text, entry rules |
| `cartridge` | `cartridge` | yes | yes | yes | text, entry rules |
| `barrelLengthHundredths` | `barrel_length_hundredths` | yes | no | yes | whole hundredths of an inch, as the form |
| `capacity` | `capacity` | yes | no | yes | whole number, at least 1 |
| `finish` | `finish` | yes | no | yes | short text |
| `condition` | `condition` | yes | no | yes | `Condition` |
| `accessoryKindId` | `accessory_kind_id` | no | yes | no | an `accessory_kinds` id |
| `acquisitionType` | `acquisition_type` | yes | yes | yes | `AcquisitionType` |
| `acquisitionSource` | `acquisition_source` | yes | yes | yes | short text, entry rules |
| `acquisitionDate` | `acquisition_date` | yes | yes | yes | `YYYY-MM-DD`, not in the future |

A required field's `value` is never null.

## Per-record outcome

A selected record (after removing repeats) is one of:

- **changing**: at least one ticked field applies to it and its new value differs from the stored one, and the form's checks accept the record with the new values;
- **unchanged**: every ticked field that applies already holds the new value;
- **left out**: `disposed`; `lacksFields` (no ticked field applies to its kind); or `refused`, with the check's message.

A record that lacks some ticked fields and has others is changing (or unchanged) for the ones it has; the preview's per-field `notApplicable` count says how many records lack each field.

## What the page holds for Undo

The apply's `changes`: for each changing record, its reference and `previous`, a list of `FieldChange` holding the prior value of each field the edit set on it, a Type change's cleared fields included. Held in the page's state until a new selection or leaving the page (023 FR-007); never stored.
