# Tauri commands: Import Dates and Sheets

No command is added, removed or renamed. `import_collection` keeps its input and errors; its result gains one field, and some of its messages change.

## `import_collection` result: `ImportResult.skippedSheets`

```ts
interface SkippedSheet {
  /** The file's name, as `rowErrors` and the stop messages name it. */
  file: string;
  /** The sheet's name, as the workbook holds it. */
  sheet: string;
  /** Why it was skipped (018 FR-011). */
  message: string;
}

interface ImportResult {
  // …every field as before…
  /** 018 FR-009, FR-011: each workbook sheet whose header made no table, in
   * file and sheet order. Empty for a CSV file and for an import whose every
   * non-empty sheet is a table. */
  skippedSheets: SkippedSheet[];
}
```

`message` is one of:

- `Its header has neither a firearm_type nor a kind column.`
- `Its header has both a firearm_type and a kind column.`

_Amended by [spec 016](../../016-policy-import-export/contracts/spreadsheet-format.md): `policy_number` makes a third table, so the messages are `Its header has no firearm_type, kind or policy_number column.` and, naming the clashing columns it has, `Its header has both firearm_type and policy_number; a table has only one of them.` (or `firearm_type, kind and policy_number` when it has all three)_

`resolve_import_conflicts` is unchanged: its result has no `skippedSheets`, and the dialog keeps the import's (018 FR-012).

## New stop

`VALIDATION_ERROR`, before any row of any file is saved, when a workbook has no firearm or accessory table among its sheets (018 FR-013):

> `{file}: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column.`

_Amended by [spec 016](../../016-policy-import-export/contracts/spreadsheet-format.md): with the policy table, the stop reads "{file}: no sheet is a HoploDex firearm, accessory or policy table. A table's header needs a firearm_type, a kind or a policy_number column.", and a CSV file's "{file}: this isn't a HoploDex firearm, accessory or policy table. Its header needs a firearm_type, a kind or a policy_number column." or, for a header with more than one of those columns, "{file} has both firearm_type and policy_number; a table has only one of them."_

Unchanged stops: a CSV file whose header is neither table ("{file}: this isn't a HoploDex firearm or accessory table. Its header needs a firearm_type or a kind column."), a column named twice, two sheets or files holding the same table (006 FR-022), and every 008 limit.

## New row messages (`rowErrors[].message`)

- Ambiguous written date (018 FR-006): `{column}: {text} could be {d MMMM yyyy} or {MMMM d, yyyy}. Write it as {yyyy-mm-dd} or {yyyy-mm-dd}.`, for example `acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04.`
- A year of fewer than four digits (018 FR-006a): `{column}: {text} has a {one, two or three}-digit year. Write the year in full, as in 2024-03-01.`, the count being the digits of the year as written (the last run of digits, or the first when only a year-first form reads it), for example `disposition_date: 3/1/24 has a two-digit year. …` or `acquisition_date: 13/04/202 has a three-digit year. …`

`{column}` is the column's header as the spreadsheet format names it; `{text}` the cell as written, without surrounding spaces. A value that isn't a date keeps today's message, for example `acquisition_date: Acquisition date must be a date in YYYY-MM-DD format.`
