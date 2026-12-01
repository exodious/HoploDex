# Feature Specification: Import Dates and Sheets

**Feature Branch**: `fm/hoplodex-282-283-import-dates-sheets`

**Created**: 2026-11-28

**Status**: Clarified

**Input**: GitHub issues #282, "Import dates from workbook date cells and other unambiguous formats", and #283, "Skip workbook sheets import doesn't recognize instead of stopping the import". Import reads a workbook's date cells as the dates they hold and accepts common unambiguous written dates beyond `YYYY-MM-DD`, never guessing an ambiguous one silently; and a workbook sheet that is neither a firearm table nor an accessory table is skipped, with a notice, instead of stopping the import. The owner's words and both issues are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-11-28

The owner was given seven questions with a recommendation each (two from the issues, five from clarify) and answered: "For the date and sheet choices: I assume some built in or library code is already handling dates - I would prefer to stick with that rather than write custom handlers for dates. I agree about the prohibition on 2 digit years though because a firearms collection will potentially have firearms spanning different centuries. Otherwise all recommended."

- Q: Does an ambiguous written date such as `03/04/2024` fail its row, or import with a warning naming the reading used? → A: It fails the row, with a message naming the column, the value and both readings and saying how to write it instead. Nothing is imported with a guessed date (FR-006).
- Q: Which written date forms count as "within reason"? → A: The recommended set: year first with `-`, `/` or `.`; day, month name and year; month name, day and year, comma optional; and day and month as numbers before the year, under FR-006. A weekday in front, a date with a time, and ordinals (`1st`) are left out. Written dates are read with the date library the application already uses, trying a fixed list of its format patterns, not with date-reading code of its own; a form that library can't read through a pattern is dropped rather than hand-written. That drops "Sept", which the library doesn't know as an abbreviation of September (FR-005).
- Q: Is a two-digit year (`3/1/24`, `1-Mar-24` written as text) read? → A: No. It fails the row with its own message asking for the year in full, since a collection can hold firearms from more than one century (FR-006a).
- Q: Where does a skipped sheet's notice go? → A: In its own section of the import report, "Sheets that weren't imported", above the row errors, one line per sheet with the reason; the report's screen-reader summary says how many sheets were skipped, and no tally box is added. A chart sheet holds no cells, so it is skipped without a notice, as an empty sheet is (FR-009 to FR-011).
- Q: Does the report list rows whose date was read from a form other than `YYYY-MM-DD`? → A: No (FR-008).
- Q: Is a sheet that is a table but can't be used (a column named twice), or a second sheet holding the same table, skipped with a notice or does it stop the import? → A: It stops the import, as today (FR-014).
- Q: In a two-file import where one workbook holds no table, does the import stop or import the other file? → A: It stops, naming that file, as a CSV file with no table's header does (FR-013).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Dates Typed into a Spreadsheet Program Import as Dates (Priority: P1)

A collector keeps their records in a workbook made in Excel, Numbers or LibreOffice Calc. They typed each acquisition date into a cell, and the program stored it as a date and shows it as "3/1/2024" or "1-Mar-24", whatever its format is. They import the workbook, and every row arrives with the date the cell holds. Nothing is reported about it, since a date cell holds one date and there is nothing to check.

**Why this priority**: It is the most common way dates reach a workbook, and today every such row fails ("Acquisition date must be a date in YYYY-MM-DD format.") because import reads the day number the cell stores. Fixing it alone makes most real workbooks import.

**Independent Test**: Import workbooks whose date columns hold date cells in several display formats, from more than one spreadsheet program and in both date systems a workbook can use; confirm each row imports with the date shown in the program, with no warning.

**Acceptance Scenarios**:

1. **Given** a workbook whose `acquisition_date` cell is a date cell holding 1 March 2024, shown as "3/1/2024", **When** it is imported, **Then** the firearm's acquisition date is 2024-03-01 and the report lists no warning for the row.
2. **Given** the same date shown as "1-Mar-24", "Friday, March 1, 2024" or "2024-03-01", **When** it is imported, **Then** the date is 2024-03-01 each time.
3. **Given** a workbook that counts days from 1904 rather than 1900 (as older Mac workbooks do), **When** a date cell showing 1 March 2024 is imported, **Then** the date is 2024-03-01.
4. **Given** a date cell that also holds a time of day (1 March 2024 14:30), **When** it is imported, **Then** the date is 2024-03-01.
5. **Given** date cells in every date column of the firearm table (`acquisition_date`, `disposition_date`, `registration_approved`) and of the accessory table (`acquisition_date`, `disposition_date`), **When** they are imported, **Then** each reads as its date, and the rules that apply to a date today still do (a future acquisition date, a disposition before the acquisition, are row errors).
6. **Given** a cell formatted as a time of day only, or as a duration, in a date column, **When** it is imported, **Then** the row fails as a value that isn't a date.

---

### User Story 2 - A Workbook with Other Sheets Still Imports (Priority: P2)

The collector's workbook has a "Notes" sheet, a summary sheet with a chart, and an empty "Sheet3" beside the Firearms and Accessories sheets. They import it. The firearms and accessories import, and the report names the sheets that weren't imported and why, so the collector knows nothing on them was read. The empty sheet goes unmentioned.

**Why this priority**: Today one stray sheet stops the whole import, and the only fix is to delete sheets from the user's own workbook. It is independent of the date stories.

**Independent Test**: Import a workbook with a firearm sheet, an accessory sheet, an unrelated sheet and an empty sheet; confirm both tables import and the report names the unrelated sheet only. Import a workbook with no table at all and confirm the import stops with a clear message.

**Acceptance Scenarios**:

1. **Given** a workbook with "Firearms", "Accessories" and "Notes" sheets, where "Notes" has no `firearm_type` or `kind` column, **When** it is imported, **Then** the firearm and accessory rows import and the report says the "Notes" sheet was skipped because it isn't a firearm or accessory table.
2. **Given** a workbook with a firearm sheet and an empty sheet, **When** it is imported, **Then** the firearms import and the report doesn't mention the empty sheet.
3. **Given** a workbook with a sheet whose header has both a `firearm_type` and a `kind` column, **When** it is imported beside a firearm sheet, **Then** that sheet is skipped with a notice saying why, and the firearm sheet imports.
4. **Given** a workbook in which no sheet is a firearm or accessory table (only notes, or only empty sheets), **When** it is imported, **Then** the import stops before anything is saved, with a message naming the file and saying what a table's header needs.
5. **Given** a CSV file whose header has neither a `firearm_type` nor a `kind` column, **When** it is imported, **Then** the import stops as it does today.
6. **Given** a workbook with two sheets that are both firearm tables, **When** it is imported, **Then** the import stops as it does today, naming both.
7. **Given** a skipped sheet, **When** a screen-reader user reaches the report, **Then** they hear that a sheet was skipped and can read its name and the reason.

---

### User Story 3 - Dates Written Out in Other Ways Import (Priority: P3)

The collector's CSV file came from another program, or their workbook's date column was formatted as text, so the dates are written words and numbers: "2024/03/01", "1 March 2024", "Mar 1, 2024". Each one names a single date, and import reads it.

**Why this priority**: It widens what imports without changing what the user writes, but text dates are less common in workbooks than date cells (User Story 1), and the `YYYY-MM-DD` form already works.

**Independent Test**: Import a CSV file and a workbook of text cells with each accepted format in every date column; confirm each row imports with the date it names, and that values that aren't dates fail with a message saying what to write.

**Acceptance Scenarios**:

1. **Given** a CSV `acquisition_date` of `2024/03/01`, `2024.3.1`, `2024-3-1`, `1 March 2024`, `1 Mar 2024`, `1-Mar-2024`, `March 1, 2024`, `Mar 1, 2024` or `Mar 1 2024`, **When** it is imported, **Then** the acquisition date is 2024-03-01 each time, with no warning.
2. **Given** a month name in any letter case ("MARCH", "mar"), or a full stop after it ("Mar."), **When** it is imported, **Then** it reads as the same month.
3. **Given** a value that names no real date (`2024-02-30`, `31 April 2024`, `Marchember 1, 2024`, `45352`, `soon`), **When** it is imported, **Then** the row fails with a message naming the column and saying how to write the date.
4. **Given** the same formats in a workbook cell formatted as text, **When** it is imported, **Then** they read exactly as in a CSV file.
5. **Given** a written date with a two-digit year (`3/1/24`, `1-Mar-24`), **When** it is imported, **Then** the row fails with a message asking for the year in full.

---

### User Story 4 - An Ambiguous Written Date Is Never Guessed Silently (Priority: P3)

A CSV field reads `03/04/2024`. In the United States that is March 4; in most other places it is 3 April. Import doesn't pick one without saying so (FR-006).

**Why this priority**: It is what makes User Story 3 safe: a wrong date imported without a word is worse than a row that fails.

**Independent Test**: Import a CSV file with an ambiguous date, an unambiguous day-month-year date and an unambiguous month-day-year date in each date column; confirm the ambiguous one is handled as settled, with a message that names the column, the value and both readings.

**Acceptance Scenarios**:

1. **Given** a CSV `acquisition_date` of `03/04/2024`, **When** it is imported, **Then** the row fails, and the report names the row, the column, the value and both readings (3 April 2024 or March 4, 2024), and says how to write the date so only one reading is possible (`2024-04-03` or `2024-03-04`).
2. **Given** `13/04/2024` or `04/13/2024`, which only one reading makes a real date, **When** it is imported, **Then** it reads as 13 April 2024, with no warning.
3. **Given** `04/04/2024`, whose two readings are the same date, **When** it is imported, **Then** it reads as 4 April 2024, with no warning.

---

### Edge Cases

- **A date cell in a column that isn't a date** (a serial number or a price the spreadsheet program turned into a date): the cell reads as its date written `YYYY-MM-DD`, so a text column keeps something close to what the program showed, and a number column fails the row as a value that isn't an amount rather than taking the day number as one.
- **A number in a date column that isn't formatted as a date** (`45352` shown as a plain number): it isn't a date cell, so it reads as the text `45352` and fails the row as a value that isn't a date.
- **A date cell showing the day Excel counts as 29 February 1900**, which never existed: the row fails as a value that isn't a date.
- **A two-digit year** (`3/1/24`, `1-Mar-24` written as text): refused with a message asking for the year in full (FR-006a). A date cell shown as `1-Mar-24` holds its full year and is read under FR-002.
- **"Sept"** for September, and other abbreviations than the three-letter ones (`Sep`): not read, since the date library doesn't know them; the row fails as a value that isn't a date (FR-005).
- **Leading or trailing spaces** around a text date are ignored, as they are today.
- **A written date with a weekday** (`Friday, March 1, 2024`, as a CSV saved from a long-date column holds), **a date and time written as text** (`2024-03-01 14:30`), or **an ordinal** (`1st March 2024`): not among the accepted forms (FR-005); the row fails as a value that isn't a date.
- **A chart sheet**: it holds no cells, so it is skipped without a notice, as an empty sheet is (FR-010).
- **A hidden sheet**: read as any other sheet is, as today. A hidden firearm or accessory table imports; a hidden sheet that isn't one is skipped with a notice.
- **A sheet recognized as a table whose header names a column twice**: the import still stops, as today, since the sheet is meant to be imported (FR-014).
- **A two-file import in which one workbook holds no table**: the import stops naming that file, as a CSV file with no table's header does, even when the other file holds one (FR-013).
- **A sheet name with characters a message could mistake for its own text** (quotes, a very long name): the report shows the name as it is in the file, as plain text, within the workbook's own limit on a sheet name's length.
- **A sheet skipped from an import that then asks about conflicts**: the notice stays in the report while the conflicts are resolved.

## Requirements *(mandatory)*

### Functional Requirements

**Which columns are dates**

- **FR-001**: The rules below MUST apply to every column the import reads as a date: the firearm table's `acquisition_date`, `disposition_date` and `registration_approved`, the accessory table's `acquisition_date` and `disposition_date`, and any date column of a table a later feature adds to import (such as an insurance policy table, #54), without that feature restating them. A date read under them is then checked against the rules each column already has (001 FR-003, FR-004; 005 FR-010; 006 FR-024).

  _Amended by [spec 023](../023-value-and-audit-dates/spec.md): the firearm and accessory tables also have the date columns `value_updated` and `last_verified` (023 FR-020)._

**Date cells**

- **FR-002**: A workbook cell stored as a date MUST be read as the calendar date it holds, whatever format it is shown in, counting days from the date system the workbook declares (from 1900, or from 1904), with no warning or notice. A time of day the cell also holds MUST be ignored.
- **FR-003**: A cell stored as a time of day with no date (a value below one day), as a duration, or as the day 29 February 1900 that the 1900 date system counts but that never existed, MUST NOT be read as a date: in a date column the row fails as a value that isn't a date.
- **FR-004**: A date cell in a column that isn't a date MUST be read as its date written `YYYY-MM-DD`, and then checked as that column checks any text.

**Written dates**

- **FR-005**: Text in a date column (a workbook cell formatted as text, a general cell holding text, or a CSV field) MUST be read as a date when, after surrounding spaces are removed, it is written in one of these forms, each naming one date:
  - the year first, then the month and day as numbers of one or two digits, with `-`, `/` or `.` between them (`2024-03-01`, `2024/03/01`, `2024.3.1`);
  - the day, the month's English name or three-letter abbreviation, and the year, with spaces or `-` between them (`1 March 2024`, `1 Mar 2024`, `1-Mar-2024`);
  - the month's name or abbreviation, the day and the year, with or without a comma after the day (`March 1, 2024`, `Mar 1 2024`);
  - the day and the month as numbers, in either order, then the year, with `/`, `-` or `.` between them (`13/04/2024`, `04/13/2024`), under FR-006.

  A month name MAY be in any letter case and MAY be followed by a full stop. Forms are read with the date library the application already uses, by trying a fixed list of its format patterns; a form it can't read through a pattern is not accepted (clarification of 2026-11-28).
- **FR-006**: A written date whose parts could be read as more than one real date (`03/04/2024`: 3 April or March 4) MUST fail its row, with a message naming the column, the value and both readings and saying how to write it instead: "acquisition_date: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04." One whose readings are the same date (`04/04/2024`), or whose only real reading is one of them (`13/04/2024`), MUST be read as that date with no warning.
- **FR-006a**: A written date's year MUST be written with four digits. One whose year has one, two or three digits MUST fail its row with a message asking for the year in full: "disposition_date: 3/1/24 has a two-digit year. Write the year in full, as in 2024-03-01." (and "a three-digit year" for `13/04/202`). 
- **FR-007**: Text that is in none of FR-005's forms, or names a day that doesn't exist (`2024-02-30`), MUST fail the row with the message the column gives today for a value that isn't a date ("Acquisition date must be a date in YYYY-MM-DD format."), which names the one form that is always read the same way.
- **FR-008**: The import report MUST NOT list rows whose date was read from a date cell or from a written form other than `YYYY-MM-DD`: each such date names one day, so there is nothing for the user to check.

**Sheets**

- **FR-009**: In a workbook, a sheet whose header row makes it neither a firearm table nor an accessory table (006 FR-022: neither a `firearm_type` nor a `kind` column, or both) MUST be skipped: none of its rows is read as records, and the import goes on with the workbook's other sheets.
- **FR-010**: A sheet with no cell holding anything, including a chart sheet, MUST be skipped without a notice, as today.
- **FR-011**: The import report MUST name each sheet FR-009 skipped, with its file, in a section of its own headed "Sheets that weren't imported", above the rows that couldn't be imported, with the reason: "Its header has neither a firearm_type nor a kind column." or "Its header has both a firearm_type and a kind column." The section MUST be text a screen reader reads with the report, under its own heading, and the report's summary announcement MUST say how many sheets weren't imported. No tally box is added for sheets.
- **FR-012**: A skipped sheet's notice MUST stay in the report while the import's conflicts are resolved, and MUST NOT change any count of rows added, updated, skipped or failed.
- **FR-013**: A file in which no sheet is a firearm or accessory table (every sheet skipped, or every sheet empty) MUST stop the import before any row of any file is saved, naming the file and saying what a table's header needs. This applies to each file of a two-file import.
- **FR-014**: A sheet recognized as a table still MUST stop the import as today when its header names a column twice, or when another sheet or file holds the same table (006 FR-022). A table a later feature adds to import is recognized by its own header and is never skipped as "not a table".
- **FR-015**: A CSV file MUST keep today's behavior: a header that makes it neither table stops the import (006 FR-022).

**What doesn't change**

- **FR-016**: Export MUST be unchanged: it still writes every date as `YYYY-MM-DD` text. The blank import spreadsheet (spec 015) MUST be unchanged.
- **FR-017**: Entering a date in a form MUST be unchanged: the new forms are read by import only.
- **FR-018**: Nothing a sheet or cell holds (a sheet's name, a date as written, a skipped sheet's header) MUST be written to the troubleshooting log (013 FR-016).

### Key Entities

- **Date column**: a column of an imported table whose value is a calendar date; FR-001 lists today's.
- **Date cell**: a workbook cell that stores a day number and is formatted as a date, a date and time, or a time; the workbook says whether its days count from 1900 or from 1904.
- **Written date**: the text of a text cell, a general cell holding text, or a CSV field, in a date column.
- **Skipped sheet**: a sheet of a workbook that the import read and left out, with the reason; shown in the import report, never saved.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A workbook whose date columns hold date cells, written by at least two different workbook writers and in both date systems, imports every row with the date its cells show, with no row error, warning or notice about its dates.
- **SC-002**: Every accepted written form (FR-005) imports in every date column of both tables, from a CSV file and from a workbook's text cells, and every value that isn't a date fails its row with a message naming the column.
- **SC-003**: No ambiguous written date is imported without the report naming it and both its readings.
- **SC-004**: A workbook with one or more extra sheets imports all of its firearm and accessory rows, and its report names every skipped sheet that holds anything; a workbook with no table stops before anything is saved.
- **SC-005**: Reading dates and sheets this way adds no noticeable time to an import of 10,000 rows (within the 1-second action budget for the reading the import already does).

## Assumptions

- The import already reads every workbook cell; what changes is how a date cell's value is turned into text and how a date column's text is read, so nothing new is asked of the confined import helper's limits (008 FR-006 to FR-008).
- Month names are English, as the application's text is. Other languages' month names fail as values that aren't dates.
- A date cell is known by its format: a number formatted as a date in the workbook is a date cell, whatever the program called the format. A number formatted as plain is not, even in a date column.
- Workbooks are `.xlsx`, the only workbook format import reads; this feature adds no other.
- The issue's out-of-scope item stands: leading zeros a number cell already dropped (`00123` stored as 123) can't be recovered by import.
- The insurance policy table (#54, spec 016) is in progress. If it reaches import first, its date columns and its sheet follow these rules (FR-001, FR-014); if not, these rules are written so it gets them without restating them.

## Relationship to Other Features

- **001, 005, 006**: their import date rule ("`YYYY-MM-DD`; a value that isn't is a row error") is widened by FR-002 to FR-007. Their checks on a date once read (not in the future, not before the acquisition) are unchanged. Each gets an `_Amended by_` note where the rule is recorded.
- **006 FR-022**: its "both, or neither, is not a table and stops the import" is narrowed to CSV files and to workbooks with no table at all (FR-009 to FR-015). It gets an `_Amended by_` note.
- **008**: the import helper's limits are unchanged, and a refused file still stops before any sheet is recognized.
- **015**: the blank template formats its cells as text, so dates typed into it arrive as written and are read under FR-005 and FR-006. The template itself is unchanged (FR-016).
- **016 (#54)**: see Assumptions.

## Source Request

This feature was filed as two GitHub issues, #282 and #283 (milestone 0.2.0), found while specifying the blank import spreadsheet (#58, spec 015). They are specified together because both change how import reads a workbook, and a merged spec gets only one-line `_Amended by_` notes (CLAUDE.md).

**The owner's words, 2026-11-28, when the issues were filed:**

> create an issue for date import (it should be flexible, within reason, on date cells for formats specified other than how it is presented, probably warning or failing when the format is ambiguous in the case of text format cells or csv). On the leading zero, I'm not sure we can do much about that for spreadsheets where the cell is not formatted as text. Also make an issue for the blank sheet issue - we should just ignore (maybe issue warning notices) about any sheets that we don't support or understand

> Tentatively put the new issues in 0.2.0

Asked whether to start them now: "Yes start them".

### #282: "Import dates from workbook date cells and other unambiguous formats"

> ## Problem
>
> Import reads every date as text in `YYYY-MM-DD` form. That breaks two common cases:
>
> - **Date cells in a workbook.** A date typed into Excel, Numbers or LibreOffice Calc is stored as a date, whatever format it is shown in. Import reads the stored value, a day number, so `2024-03-01` arrives as `45352` and the row fails with "Acquisition date must be a date in YYYY-MM-DD format."
> - **Other written formats.** A text cell or a CSV field written as `3/1/2024`, `1 March 2024` or `2024/03/01` fails the same way.
>
> Found while specifying the blank import spreadsheet (#58). That template formats its cells as text, so dates typed into it arrive as typed. Workbooks made any other way are still affected.
>
> ## Wanted
>
> - **Date cells** import as the date they hold, whatever format the cell is shown in. A date cell is unambiguous, so it needs no warning.
> - **Text cells and CSV fields** accept common unambiguous formats, within reason, beyond `YYYY-MM-DD`, for example `2024/03/01`, `1 March 2024`, `Mar 1, 2024`.
> - **Ambiguous text**, such as `03/04/2024` (March 4 or 3 April), is not guessed silently. It either fails the row with a message that says why and what to write instead, or imports with a warning that names the reading used. Which of the two is for the spec to settle.
> - Export is unchanged and still writes `YYYY-MM-DD`.
>
> ## Out of scope
>
> Leading zeros lost from a number cell that isn't formatted as text (a serial typed as `00123` and stored as the number 123). The workbook has already dropped them before import reads the file, so import can't get them back. The blank template avoids this by formatting its cells as text.
>
> ## Done when
>
> - Import reads workbook date cells as dates, and reads the agreed text formats, in every date column of both tables.
> - Ambiguous text dates are handled as the spec settles, with a clear message.
> - Tests cover a date cell, each accepted text format, an ambiguous value, and a value that isn't a date.

### #283: "Skip workbook sheets import doesn't recognize instead of stopping the import"

> ## Problem
>
> When a workbook has a sheet that isn't a firearm or accessory table, the whole import stops: "this isn't a HoploDex firearm or accessory table. Its header needs a firearm_type or a kind column." A notes sheet, a summary or pivot sheet, or an empty sheet left over in someone's workbook is enough to block importing the sheets that are fine.
>
> That is the rule recorded in 006 FR-022, which treats a header with both `firearm_type` and `kind`, or neither, as "not a table" that stops the import. Found while specifying the blank import spreadsheet (#58), where it ruled out adding a "Read me" sheet to the template.
>
> ## Wanted
>
> - Import skips any sheet it doesn't recognize or support and imports the firearm and accessory sheets it does recognize.
> - Each skipped sheet is named in a notice, for example `Sheet "Notes" was skipped: it isn't a firearm or accessory table.` An empty sheet may be skipped without a notice.
> - If no sheet in the file is a firearm or accessory table, import still stops and says so.
> - A CSV file is one table, so it keeps today's behavior: one it can't recognize stops the import.
>
> ## Done when
>
> - A workbook with an extra, unrelated sheet imports its firearm and accessory sheets, and the notice names the skipped sheet.
> - A workbook with no recognizable sheet still stops with a clear message.
> - 006 FR-022 gets an `_Amended by_` note pointing to where the new rule is recorded.
> - Tests cover an extra sheet, an empty sheet, and a workbook with no recognizable sheet.
