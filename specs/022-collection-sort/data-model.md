# Data Model: Sort the Collection

No table, column, index, migration, seed record or spreadsheet column changes. Every sortable value is already stored (spec Assumptions).

## Sortable values (existing)

| Field (menu label) | Firearms column | Accessories column | Type as stored | Missing when |
|---|---|---|---|---|
| Make & model | `make`, `model` | `make`, `model` (ties: `accessory_kinds.sort_order`) | text, required | never |
| Est. value / Value | `estimated_value` | `estimated_value` | integer whole dollars, `>= 0` | `NULL` |
| Price paid | `acquisition_price` | `acquisition_price` | integer whole dollars, `>= 0` | `NULL` |
| Date acquired | `acquisition_date` | `acquisition_date` | text `YYYY-MM-DD` | `NULL` or blank |
| Year of manufacture | `year_of_manufacture` | — | integer | `NULL` |
| Date added | `created_at` | `created_at` | text `YYYY-MM-DD HH:MM:SS` (UTC, `datetime('now')`) | never |
| Last changed | `updated_at` | `updated_at` | text `YYYY-MM-DD HH:MM:SS` (UTC, `datetime('now')`) | never |

The order these give is research.md §2.

## Sort choice (new, not stored)

Part of each list page's browse state, beside the search, the grouping, the disposed choice and the view (`BrowseState`, `AccessoryBrowseState`), and of the list commands' input:

- `by`: one of the fields above (`make_model`, `estimated_value`, `acquisition_price`, `acquisition_date`, `year_of_manufacture` for firearms only, `created_at`, `updated_at`).
- `direction`: `asc` or `desc`.

It starts at `{ by: "make_model", direction: "asc" }` each time a database is opened (the browse states are made afresh for each open) and is never written to the database or `machine.json` (spec FR-009).

## Summary value (new, computed)

`sortValue` on `FirearmSummary` and `AccessorySummary`: the value of the field the list is sorted by, for Price paid, Date acquired, Year of manufacture, Date added and Last changed; absent for Make & model and Est. value, and for a record with nothing recorded (research.md §3).
