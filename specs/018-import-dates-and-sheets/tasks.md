---

description: "Task list for feature 018, Import Dates and Sheets"
---

# Tasks: Import Dates and Sheets

**Input**: Design documents from `specs/018-import-dates-and-sheets/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The project constitution's Testing Standards principle is NON-NEGOTIABLE — every user story includes its test tasks (written first, expected to fail, then implementation makes them pass), each at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `018 FR-001`, `018 US1-2`, `018 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup

- [X] T001 Create `src-tauri/tests/import_dates_sheets_test.rs` and declare it in `src-tauri/tests/integration.rs` (`mod import_dates_sheets_test;`), with helpers that use `tests/sheets` (`firearm_row`, `accessory_row`, the two-file import) and one that writes a workbook archive by hand with the `zip` crate from given parts (for what `rust_xlsxwriter` can't write: `date1904="1"`, a `t="d"` cell, a sheet whose cells are inline strings) (research.md §2)

---

## Phase 2: Foundational

None: each story touches its own code. US1 (the helper), US2 (recognition and the report) and US3/US4 (the written-date reader) can proceed in any order.

---

## Phase 3: User Story 1 - Dates Typed into a Spreadsheet Program Import as Dates (Priority: P1) 🎯 MVP

**Goal**: a workbook date cell imports as the day it holds, whatever its format and date system.

**Independent Test**: import workbooks with date cells in every date column of both tables, in several formats and both date systems; every row imports with the shown date and no warning.

### Tests for User Story 1

- [X] T002 [P] [US1] Unit tests in `src-tauri/src/services/import_reader/reader.rs` for the date-cell conversion (018 FR-002, FR-003): a 1900 serial (45352 → `2024-03-01`), the same day in the 1904 system (43890 → `2024-03-01`), a date and time (45352.6 → `2024-03-01`), a time alone (0.5), a duration, serial 60 (Excel's 29 February 1900), NaN, and a value past 9999-12-31 (→ `9999-12-31`); the first five as `ExcelDateTime::new(value, type, is_1904)`; and an ISO cell text (`2024-03-01T00:00:00` → `2024-03-01`, `2024-03-01` → itself, `T10:00:00` and `soon` unchanged)
- [X] T003 [P] [US1] Integration tests in `src-tauri/tests/import_dates_sheets_test.rs` (018 US1-1 to US1-6, FR-004): a `rust_xlsxwriter` workbook whose firearm sheet holds date cells in `acquisition_date`, `disposition_date` (a disposed row) and `registration_approved` (a registered row), and whose accessory sheet holds them in `acquisition_date` and `disposition_date`, each shown with a different format (`m/d/yyyy`, `d-mmm-yy`, `dddd, mmmm d, yyyy`, `yyyy-mm-dd`, `m/d/yyyy h:mm` with a time), imports every row with the dates the cells hold and no row error or warning; a hand-built 1904 workbook with a date cell and a `t="d"` cell imports both dates; a time-only cell and a duration cell in `acquisition_date` fail the row with "Acquisition date must be a date in YYYY-MM-DD format."; a date cell in `notes` imports as `2024-03-01` text and one in `estimated_value` fails the row; a future date cell is still refused (001 FR-003)

### Implementation for User Story 1

- [X] T004 [US1] In `src-tauri/src/services/import_reader/reader.rs` `read_sheet`, send a `DataRef::DateTime` cell that `is_datetime()` with a value of at least 1.0 (NaN is not) as `YYYY-MM-DD` from `to_ymd_hms_milli()` through `chrono::NaiveDate::from_ymd_opt` (refusing 29 February 1900), and any other as today's number text; send a `DataRef::DateTimeIso` cell as its date when `NaiveDate::parse_and_remainder(text, "%Y-%m-%d")` leaves nothing or `T…`, else its text (018 FR-002 to FR-004, research.md §1); update the module's doc comment where it says how cells become text

**Checkpoint**: date cells import (T002, T003 pass)

---

## Phase 4: User Story 2 - A Workbook with Other Sheets Still Imports (Priority: P2)

**Goal**: a workbook sheet that is no table is skipped and named in the report; a workbook with no table stops.

**Independent Test**: import a workbook with firearm, accessory, "Notes" and empty sheets; both tables import and the report names "Notes" only. A workbook with no table stops.

### Tests for User Story 2

- [X] T005 [P] [US2] Unit tests in `src-tauri/src/services/spreadsheet.rs` for `TableReader`: a header with neither `firearm_type` nor `kind` is not a table (`NotATable::NeitherColumn`), both is `NotATable::BothColumns`, a known table whose header names a column twice is still an error from `finish`, a blank header is `None` (018 FR-009, FR-010, FR-014)
- [X] T006 [P] [US2] Integration tests in `src-tauri/tests/import_dates_sheets_test.rs` (018 US2-1 to US2-6, FR-009 to FR-015): a workbook with "Firearms", "Accessories", "Notes" (text, no table column), "Both" (`firearm_type` and `kind`), an empty sheet and a chart sheet (`add_chartsheet`, with a minimal chart if it won't save without one, or a chart sheet part written by T001's archive helper) imports both tables, and `skipped_sheets` is exactly `[{file, "Notes", "Its header has neither a firearm_type nor a kind column."}, {file, "Both", "Its header has both a firearm_type and a kind column."}]`; a workbook with only "Notes" stops with `VALIDATION_ERROR` "{file}: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column." and saves nothing; a workbook of empty sheets stops the same way; a two-file import of a firearm CSV and a no-table workbook stops naming the workbook; a CSV with neither column stops with today's message; a workbook "Notes" sheet beside a firearm sheet whose header names `make` twice stops; two firearm sheets beside "Notes" stop naming both; a skipped sheet's rows are not imported even when they look like records
- [X] T007 [P] [US2] Vitest in `src/features/import-export/ImportDialog.test.tsx` (018 US2-7, FR-011, FR-012): with `skippedSheets`, the report shows the heading "Sheets that weren’t imported", the note, and one list item per sheet (`inventory.xlsx, sheet “Notes”` and its message), before "Rows that couldn’t be imported"; the screen-reader summary says "1 sheet wasn’t imported." / "2 sheets weren’t imported."; with none, no section and no such sentence; the section is still there after conflicts are applied; no tally box is added

### Implementation for User Story 2

- [X] T008 [US2] In `src-tauri/src/services/spreadsheet.rs`: add `pub enum NotATable { NeitherColumn, BothColumns }` with `notice()` giving the two messages; make `recognize` return it, with the CSV stop message made from it unchanged ("{source}: this isn't a HoploDex firearm or accessory table. Its header needs a firearm_type or a kind column."); split `Rows::Failed` into `Rows::NotATable(NotATable)` and `Rows::Failed` (a column twice); add `TableRows::Skipped(NotATable)` and a `TableReader::not_a_table()` accessor; keep `finish`'s behavior for a CSV (018 FR-009, FR-014, FR-015, research.md §6)
- [X] T009 [US2] In `src-tauri/src/services/import_reader/client.rs` `Sheets::tables`: pass each named (workbook) sheet that is not a table on as `ReadTable { sheet: Some(name), rows: TableRows::Skipped(reason) }`, leaving a CSV's to `finish`; stop a workbook with no firearm or accessory table with `VALIDATION_ERROR` "{file}: no sheet is a HoploDex firearm or accessory table. A table's header needs a firearm_type or a kind column." (018 FR-013); update `read_files`'s doc comment
- [X] T010 [US2] In `src-tauri/src/commands/import_export.rs`: add `SkippedSheet { file, sheet, message }` (camelCase) and `ImportResult::skipped_sheets`; `collect_tables` collects `TableRows::Skipped` entries into it in order; update the `debug_assert` on table kinds; fix the `TableRows` match in `src-tauri/tests/import_reader_test.rs` (`makes`) (018 FR-011, contracts/tauri-commands.md)
- [X] T011 [US2] In `src/features/import-export/types.ts` add `SkippedSheet` and `ImportResult.skippedSheets`; in `src/features/import-export/ImportDialog.tsx` add the "Sheets that weren’t imported" section as contracts/ui.md gives it, before the row errors, and the summary sentence; update any test fixture building an `ImportResult` (018 FR-011, FR-012)

**Checkpoint**: extra sheets are skipped and reported (T005 to T007 pass)

---

## Phase 5: User Story 3 - Dates Written Out in Other Ways Import (Priority: P3)

**Goal**: every accepted written form imports in every date column.

**Independent Test**: import a CSV and a workbook of text cells using each form in every date column of both tables; each row imports with the date.

### Tests for User Story 3

- [X] T012 [P] [US3] Unit tests in `src-tauri/src/services/spreadsheet.rs` for `read_written_date` (018 US3-1 to US3-3, FR-005, FR-007): each form of contracts/spreadsheet-format.md reads 2024-03-01 (`2024-03-01`, `2024-3-1`, `2024/03/01`, `2024.3.1`, `1 March 2024`, `1 Mar 2024`, `1-Mar-2024`, `1 Mar. 2024`, `March 1, 2024`, `Mar 1, 2024`, `Mar 1 2024`, `Mar. 1, 2024`, `01/03/2024`-style only when unambiguous, e.g. `13/04/2024` → 2024-04-13 and `04/13/2024` → 2024-04-13), any letter case (`MARCH`, `mar`), surrounding spaces; not a date: `2024-02-30`, `31 April 2024`, `Marchember 1, 2024`, `March 2024`, `45352`, `20240301`, `1 Sept 2024`, `Friday, March 1, 2024`, `2024-03-01 14:30`, `1st March 2024`, `soon`
- [X] T013 [P] [US3] Integration tests in `src-tauri/tests/import_dates_sheets_test.rs` (018 US3-1, US3-4, FR-001): a firearm CSV and an accessory CSV with each accepted form spread over every date column of both tables import every row with the right dates; the same forms in a workbook's text cells (`write_string`) import the same; a value that isn't a date fails its row with today's message naming the column; no accepted form adds a warning or a snapped value to the report (018 FR-008)

### Implementation for User Story 3

- [X] T014 [US3] In `src-tauri/src/services/spreadsheet.rs` add `pub enum WrittenDate { Date(NaiveDate), Ambiguous(NaiveDate, NaiveDate), ShortYear(usize), NotADate }` and `pub fn read_written_date(text: &str) -> WrittenDate`, trying research.md §3's 16 `chrono` patterns in its order (day first before month first) with `NaiveDate::parse_from_str` on the trimmed text: no reading is `NotADate`; all readings below year 1000, with no run of digits over three long, is `ShortYear(digits of the year)`; else drop those below 1000 and one distinct date is `Date`, two `Ambiguous(day_first, month_first)`. No date-reading code of its own (owner, 2026-11-28)
- [X] T015 [US3] In `src-tauri/src/services/spreadsheet.rs` add `pub fn parse_import_date(column: &str, value: &Option<String>) -> Result<Option<String>, String>` (blank → as is; `Date` → `YYYY-MM-DD`; `NotADate` → the text unchanged, for the existing validation's message) and, in `src-tauri/src/commands/import_export.rs`, read `acquisition_date`, `disposition_date` and `registration_approved` in `parse_row`, and `acquisition_date` and `disposition_date` in `parse_accessory_row`, through it (018 FR-001, FR-005, FR-007)

**Checkpoint**: written dates import (T012, T013 pass)

---

## Phase 6: User Story 4 - An Ambiguous Written Date Is Never Guessed Silently (Priority: P3)

**Goal**: ambiguous dates and years of fewer than four digits fail their row with a message saying what to write.

**Independent Test**: import a CSV with an ambiguous date, the same date both ways, a date only one way can read, and a two-digit year in each date column; the messages are as contracts/tauri-commands.md gives them.

### Tests for User Story 4

- [X] T016 [P] [US4] Unit tests in `src-tauri/src/services/spreadsheet.rs` (018 US4-1 to US4-3, FR-006, FR-006a): `03/04/2024`, `03-04-2024`, `03.04.2024` are `Ambiguous(2024-04-03, 2024-03-04)`; `04/04/2024` is `Date(2024-04-04)`; `13/04/2024` and `04/13/2024` are `Date(2024-04-13)`; `3/1/24`, `1-Mar-24`, `24-03-01`, `Mar 1, 24` are `ShortYear(2)`, `13/04/202` `ShortYear(3)` and `13/04/2` `ShortYear(1)`
- [X] T017 [P] [US4] Integration tests in `src-tauri/tests/import_dates_sheets_test.rs` (018 US4-1, FR-006, FR-006a): in every date column of both tables, `03/04/2024` fails the row with "{column}: 03/04/2024 could be 3 April 2024 or March 4, 2024. Write it as 2024-04-03 or 2024-03-04." and `3/1/24` with "{column}: 3/1/24 has a two-digit year. Write the year in full, as in 2024-03-01."; `04/04/2024` and `13/04/2024` import

### Implementation for User Story 4

- [X] T018 [US4] With T015 (its `match` is exhaustive), in `parse_import_date` (`src-tauri/src/services/spreadsheet.rs`), `Ambiguous(a, b)` → `Err("{column}: {text} could be {a:%-d %B %Y} or {b:%B %-d, %Y}. Write it as {a:%Y-%m-%d} or {b:%Y-%m-%d}.")` and `ShortYear(digits)` → `Err("{column}: {text} has a {one, two or three}-digit year. Write the year in full, as in 2024-03-01.")`, `{text}` trimmed (018 FR-006, FR-006a, contracts/tauri-commands.md)

**Checkpoint**: ambiguous dates fail clearly (T016, T017 pass)

---

## Phase 7: E2E journeys

- [X] T019 [US1] [US2] In `e2e/support/spreadsheets.ts`, let the hand-built workbook writer take date cells (a number with a date style: add `xl/styles.xml` with `numFmtId="14"` and a custom `d-mmm-yy`, and its relationship and content type) and empty sheets; in `e2e/specs/export-import.e2e.ts`, a `describe("018 US1 - Dates Typed into a Spreadsheet Program Import as Dates")` and `describe("018 US2 - A Workbook with Other Sheets Still Imports")` journey: import a workbook whose firearm and accessory sheets hold date cells in every date column beside a "Notes" sheet and an empty sheet; the tally shows every row added and 0 failed; "Sheets that weren’t imported" names "Notes" and not the empty sheet; export to CSV and read the file: every date is `YYYY-MM-DD` as the cells held
- [X] T020 [US3] [US4] In `e2e/specs/export-import.e2e.ts`, `describe("018 US3 - Dates Written Out in Other Ways Import")` and `describe("018 US4 - An Ambiguous Written Date Is Never Guessed Silently")`: import a firearm CSV and an accessory CSV whose date columns use the accepted forms, plus one row with `03/04/2024` and one with `3/1/24`; the tally shows the rows added and 2 failed; the failed rows' messages name both readings and ask for the year in full; the export holds the imported dates

---

## Phase 8: Polish & Cross-Cutting Concerns

- [X] T021 [P] In `src-tauri/examples/human_seed.rs`, write `import-samples/import-dates-and-sheets.xlsx` (date cells in every firearm date column and the accessory's acquisition date, a firearm "Dates Cell" acquired 2024-03-01 shown as `3/1/2024`, a "Dates Ambiguous" row whose text date `03/04/2024` fails, a "Notes" sheet, an empty sheet), `import-samples/import-written-dates.csv` (each written form, one `03/04/2024`, one `3/1/24`) and `import-samples/import-no-table.xlsx` (one "Notes" sheet), as quickstart.md M1 to M3 use them; keep `tests/human_seed_coverage_test.rs` passing
- [X] T022 [P] In `e2e/screenshots/screens.e2e.ts`, make the walk's import show the report with a skipped sheet, so the new section is captured
- [X] T023 [P] `_Amended by_` notes (CLAUDE.md, one italic line each): `specs/006-accessory-links/spec.md` FR-022 (sheets) and FR-024 (dates); `specs/006-accessory-links/contracts/spreadsheet-format.md` ("dates are `YYYY-MM-DD`" and "Recognizing a table on import"); `specs/001-firearms-inventory/contracts/spreadsheet-format.md` (`acquisition_date`, `disposition_date`); `specs/005-regulated-item-types/contracts/spreadsheet-format.md` (`registration_approved`); each linking to `specs/018-import-dates-and-sheets/`
- [X] T024 [P] Update `docs/architecture/models-and-services.md` and `docs/architecture/frontend.md` where they describe how import reads cells, recognizes sheets and reports
- [X] T025 Confirm `docs/attack-surface.md` is unchanged (plan.md Constitution Check, research.md §8); `npm test` runs its check and the citation check
- [X] T026 On Linux, in the dev container: `npm test`, lint, format check, `cargo nextest` (lib and integration), the dependency and license audit, `npm run build` then the E2E file and the screenshot walk; and `import_largest_test` in release (SC-005); the existing export, form and `log_contents_test` tests stay green, as export, form entry and the log are unchanged (018 FR-016 to FR-018)
- [X] T027 On macOS, on the macOS VM: the Rust tests and `e2e/specs/export-import.e2e.ts`; screenshots of the report capture the app window only
- [X] T028 On Windows, on the Windows VM: the Rust tests and `e2e/specs/export-import.e2e.ts`; screenshots of the report capture the app window only
- [X] T029 Run quickstart.md's automated checks; record that its manual checks M1 to M4 are for a release
- [ ] T030 Close-out at pull request time (plan.md "Close-out"): `Closes #282` and `Closes #283` in the description and checked in `closingIssuesReferences`; the #54 comment if it is still open

---

## Dependencies & Execution Order

- T001 before the integration tests (T003, T006, T013, T017).
- US1 (T002 to T004), US2 (T005 to T011) and US3 (T012 to T015) are independent of each other. US4 (T016 to T018) builds on T014 and T015.
- T019 needs US1 and US2; T020 needs US3 and US4.
- Polish after the stories; T026 to T028 last, before the pull request.

## Parallel Example: User Story 2

```bash
Task: "Unit tests for TableReader in src-tauri/src/services/spreadsheet.rs"         # T005
Task: "Integration tests in src-tauri/tests/import_dates_sheets_test.rs"            # T006
Task: "Vitest in src/features/import-export/ImportDialog.test.tsx"                  # T007
```

## Implementation Strategy

1. US1 alone fixes the most common failure (date cells) and is the MVP.
2. US2 removes the stray-sheet stop.
3. US3 and US4 share `read_written_date` and `import_date`, so they ship together: written dates are never read without the ambiguity check.
