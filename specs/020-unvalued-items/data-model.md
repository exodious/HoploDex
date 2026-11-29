# Data Model: Unvalued Items

No stored data changes: no table, column, migration, setting or keyring entry, and no command or IPC type changes shape.

- **Record with no estimated value** (derived, frontend only): an active `FirearmSummary` or `AccessorySummary` whose `estimatedValue` is `null` (020 FR-001). It is computed on the Insurance page from the collection store's lists. A `0` is a value (research.md §3).
- **Counts**: `RecordCounts` (`{ firearms, accessories }`, `src/features/mounts/recordCounts.ts`) of those records, passed to the coverage overview and written by `describeCounts`.

`estimated_value` (on `firearms` and `accessories`) stays nullable whole dollars, read and written as before. The browse summaries already carry it as `estimatedValue: number | null`.
