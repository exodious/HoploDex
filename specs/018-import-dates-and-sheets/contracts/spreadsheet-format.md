# Spreadsheet format: Import Dates and Sheets

Export is unchanged and still writes every date as `YYYY-MM-DD` text. The blank import spreadsheet (spec 015) is unchanged. This contract amends how import reads a file (001, 005 and 006 contracts/spreadsheet-format.md).

## Dates on import

Every date column (`acquisition_date`, `disposition_date`, `registration_approved` in the firearm table; `acquisition_date`, `disposition_date` in the accessory table; and any date column a later table adds) is read the same way.

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/spreadsheet-format.md): the firearm and accessory tables also have the date columns `value_updated` and `last_verified`, read the same way._

**A workbook date cell** (a number the workbook formats as a date or a date and time) reads as the day it holds, in the workbook's date system (1900 or 1904), whatever it is shown as. A time of day it also holds is ignored. A cell formatted as a time of day only, or as a duration, is not a date. An ISO date cell (`t="d"`) reads as its date. A date cell in any other column reads as `YYYY-MM-DD` text.

**Written dates** (a text cell, a general cell holding text, a CSV field), surrounding spaces ignored:

| Written as | Examples |
|---|---|
| Year, month, day as numbers, with `-`, `/` or `.` | `2024-03-01`, `2024/03/01`, `2024.3.1` |
| Day, month name, year, with spaces or `-` | `1 March 2024`, `1 Mar 2024`, `1-Mar-2024`, `1 Mar. 2024` |
| Month name, day, year, comma optional | `March 1, 2024`, `Mar 1 2024`, `Mar. 1, 2024` |
| Day and month as numbers in either order, then year, with `/`, `-` or `.` | `13/04/2024`, `04/13/2024`, `04/04/2024` |

- A month name is English, its full name or three-letter abbreviation, in any letter case. `Sept` is not read.
- **Ambiguous**: when day first and month first both give real, different dates (`03/04/2024`), the row fails, naming both readings (contracts/tauri-commands.md).
- **A year of fewer than four digits**: `3/1/24`, `1-Mar-24`, `24-03-01`, `13/04/202` written as text fail the row, asking for the year in full.
- **Not read**: a weekday (`Friday, March 1, 2024`), a time (`2024-03-01 14:30`), an ordinal (`1st March 2024`), a month and year alone, other languages' month names, a day number (`45352`), a day that doesn't exist (`2024-02-30`). Each fails the row with the column's usual message.

A date once read is checked as before: no future acquisition or disposition date, no disposition before the acquisition.

## Sheets a workbook may hold

Every sheet is read, within 008's limits, and recognized by its header row (006 "Recognizing a table on import"):

| Sheet | On import |
|---|---|
| A firearm table or an accessory table | imported |
| No cell at all (an empty sheet, a chart sheet) | skipped, not mentioned |
| A header with neither `firearm_type` nor `kind`, or with both | **skipped**, and named in the report with its reason |
| A table whose header names a column twice | **the import stops**, as before |
| A second sheet of a table another sheet or file already holds | **the import stops**, as before |

If no sheet of a workbook is a firearm or accessory table, **the import stops** before anything is saved, naming the file: "{file}: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column." This holds for each file of a two-file import.
_Amended by [spec 016](../../016-policy-import-export/contracts/spreadsheet-format.md): a header with exactly one of `firearm_type`, `kind` and `policy_number` is a table; none, or more than one, is skipped; the stop names the policy table too, and an import takes up to three files._

A CSV file is one table: a header that is neither table stops the import, as before.
