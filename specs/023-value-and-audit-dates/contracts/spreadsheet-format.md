# Contract: Spreadsheet Columns for Value and Verification Dates

This extends 001 and 006 contracts/spreadsheet-format.md. Import still finds columns by their header, so the positions below are the export's order only.

## Firearm table and accessory table: new columns

| Column | After | Holds | Export | Import |
|---|---|---|---|---|
| `value_updated` | `estimated_value` | the value date | `YYYY-MM-DD`, blank when none | read like the other date columns (018: a workbook date cell or a written date). Blank follows spec FR-021. |
| `last_verified` | `acquisition_price` | the verification date | `YYYY-MM-DD`, blank when none | the same reading. Blank means never verified. |

## Import rules (spec FR-021)

| Row | `value_updated` cell | Result |
|---|---|---|
| new record, with a value | blank | the import's day |
| new record, with a value | a date | that date |
| new record, no value | a date | the row is reported: "Value updated needs an estimated value." |
| replaces a record, same amount | blank | the record's stored date |
| replaces a record, changed amount | blank | the import's day |
| replaces a record | a date | that date |

A `last_verified` cell gives its date. A blank one means never verified, for a new record and for a replaced one.

A date in the future, or a cell that isn't a date, reports the row with its column and saves nothing from it, as for `acquisition_date`.

A spreadsheet without either column imports as one whose cells are all blank.

## The blank import spreadsheet (015)

It includes both columns, with these notes:

- `value_updated`: "The day the estimated value was set or last checked. Leave blank to use the import's day."
- `last_verified`: "The day you last saw the item in person. Leave blank if never."
