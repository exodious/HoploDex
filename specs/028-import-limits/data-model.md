# Data Model: Import Limits at the Supported Scale

Nothing stored changes: no table, column or migration step.

## Import limits (`services/import_reader/limits.rs`)

A delta against 008 data-model.md "Import limits". Two values change; every other name, value, `ImportLimit` and message wording stays.

| Name | Was | Now | Unit |
|---|---|---|---|
| `MAX_ROWS` | 100,000 | 25,000 | data rows per table |
| `MAX_CELLS` | 5,000,000 | 2,000,000 | cells in all the rows sent to the parent, per import, empty ones included |

Spec.md FR-002 gives each limit's margin and reason. The parent's memory bound beside the text is about 32 bytes a cell: about 64 MB at 2,000,000.
