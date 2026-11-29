# Data Model: Photo Filter

No schema change, no migration, no import or export column, and no human-testing seed change: whether a record has photos is read from the existing `photos` table (research.md §1).

## Photo filter choice

| Value | Meaning | Default |
|---|---|---|
| `any` | every record, whatever its photos | yes |
| `with` | records with at least one photo of their own | |
| `without` | records with no photo of their own | |

A record's own photos are the rows of `photos` whose `firearm_id` (or `accessory_id`) is the record's id. Photos of records mounted on it, and attached documents, don't count (spec FR-002, FR-013).

## Browse state (per list page, not stored)

`BrowseState` (collection page) and `AccessoryBrowseState` (Accessories page) each gain:

| Field | Type | Default | Reset all |
|---|---|---|---|
| `photos` | `"any" \| "with" \| "without"` | `any` | `any` |

Reset all also sets `query` to `""` and `includeDisposed` to `false`, and leaves `groupBy` and `view` (spec FR-007). The state lives in `AppShell`, made afresh for each open of a database (spec FR-008).

A page's **filters on** count is `(photos ≠ any) + (includeDisposed)`, shown on the Filter button (spec FR-006). Its list is **narrowed** while its search is non-empty or `photos ≠ any` (spec FR-009).

## Shown totals (collection page)

| Figure | Source |
|---|---|
| N, active firearms shown | the active firearms in `list_firearms`'s groups |
| M, active firearms | the page's existing active count |
| X, shown value | `list_firearms`'s `shownValue`: the active firearms shown and the active records mounted on them, each once (research.md §3) |
| Y, the "of" value | `get_value_summary`'s `collectionTotal` (every active firearm and accessory) |

The Accessories page shows N of M accessories only.
