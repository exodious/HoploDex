# Contract: Spreadsheet Format (feature 028 delta)

A delta against 008's `contracts/spreadsheet-format.md` "Import limits". Columns, recognition, formula protection, the report and the export are unchanged.

| Limit | Value | Applies to |
|---|---|---|
| Rows | 25,000 data rows per table | each sheet or CSV |
| Cells | 2,000,000 in all, empty ones included (a row counts up to its last cell), those of a skipped sheet too | all rows read in one import |

The refusal is `IMPORT_LIMIT_EXCEEDED` as before. Only the numbers in two messages change:

- `<file>, sheet "<sheet>": more than 25,000 rows. HoploDex imports at most 25,000 rows per table.`
- `<file>: more than 2,000,000 cells. HoploDex imports at most 2,000,000 cells per import, empty ones included.`

The largest export at the supported scale is 10,000 data rows a table, 43 columns, 3 sheets and 651,277 cells ([research.md §1](../research.md)).
