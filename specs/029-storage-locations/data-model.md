# Data Model: Storage Locations

One new migration step, `0009_storage_locations.sql`, numbered after `0008_unscheduled_limits.sql`. It changes no existing row.

## `storage_locations` (new)

| Column | Type | Rule |
|---|---|---|
| `id` | INTEGER PK | |
| `uid` | TEXT NOT NULL UNIQUE | a permanent hidden identifier (version 4 UUID, the same `CHECK` as `firearms.uid`), made at creation, never changed (a trigger refuses an update), never sent to the page or a spreadsheet; a restore from a backup matches a location by it (FR-016) |
| `name` | TEXT NOT NULL | trimmed, 1 to the short-text maximum, no line breaks or control characters, not "No storage location"; unique on `trim(name) COLLATE NOCASE` |
| `notes` | TEXT | optional, long-text maximum |
| `created_at`, `updated_at` | TEXT NOT NULL | as other tables |

## `firearms`, `accessories` (new column)

`storage_location_id INTEGER REFERENCES storage_locations(id) ON DELETE RESTRICT`, nullable, indexed. Always the effective location: for a mounted record, its host's (research §1).

## `insurance_policies` (new column)

`covers_every_storage_location INTEGER CHECK (… IN (0, 1))`, nullable.

| `blanket_coverage_limit` | value | junction rows | meaning |
|---|---|---|---|
| NULL | NULL | none | no unscheduled coverage |
| set | NULL | none | **not recorded** (only from before the upgrade) |
| set | 1 | none | every location |
| set | 0 | one or more | only those |

## `insurance_policy_storage_locations` (new)

`policy_id` (cascades with the policy) and `storage_location_id` (RESTRICT), primary key on both, indexed by location.

Both new tables get the `…_marks_backup_due_after_{insert,update,delete}` triggers every table of collection data has.

## Validation

- **Policy input** gains `coversEveryStorageLocation: bool | null` and `storageLocationIds: number[]`. With unscheduled coverage the choice is required; `false` needs at least one existing location; `true` needs an empty list. Without it, both are absent. Field errors: `coversEveryStorageLocation`, `storageLocationIds`.
- **Record input** gains `storageLocationId: number | null`; an id that doesn't exist is a field error. It is ignored while the saved record is mounted.
- **Delete**: refused while the location is the only one a policy with `covers_every_storage_location = 0` lists. Otherwise, in one transaction: every record there (disposed ones too) goes to the chosen location or none, the policies' rows for it are removed, and the location is deleted.

## Derived, never stored

For `None` and each location: the covering unscheduled policy today (research §2). Everything on screen about unscheduled coverage follows from it.
