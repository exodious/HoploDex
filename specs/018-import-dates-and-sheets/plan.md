# Implementation Plan: Import Dates and Sheets

**Branch**: `fm/hoplodex-282-283-import-dates-sheets` | **Date**: 2026-11-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/018-import-dates-and-sheets/spec.md`

## Summary

Two changes to how import reads a spreadsheet, neither touching export, the blank template or any form:

- **Dates.** The import helper turns a workbook date cell into its day, written `YYYY-MM-DD`, with `calamine`'s own conversion (it already knows the workbook's 1900 or 1904 date system), instead of the day number it sends today. In the app, each date column's text is read by trying a fixed list of `chrono` format patterns (owner, 2026-11-28: library parsing, no date-reading code of our own): one real reading is the date; two different ones fail the row as ambiguous; readings whose year is below 1000 (a year of fewer than four digits) fail the row asking for the year in full; none leaves the text for the existing validation, whose message is unchanged.
- **Sheets.** A workbook sheet whose header makes no table is passed on as a skipped sheet instead of stopping the import, and the report lists it under "Sheets that weren't imported". A workbook with no table at all stops, naming the file. A CSV file, a sheet that is a table but can't be used, and two sheets of the same table stop as today.

_Amended 2026-12-02 (#197): the patterns are `jiff` 1.x strftime patterns, with a `%b` twin for each `%B` (research.md §3); the app no longer depends on `chrono`._

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`), TypeScript with React 18

**Primary Dependencies**: `calamine` 0.38 (`ExcelDateTime::to_ymd_hms_milli`, no new feature), `chrono` 0.4 (`NaiveDate::parse_from_str`, `parse_and_remainder`), both already dependencies; Tauri 2. No new dependency.

_Amended 2026-12-02 (#197): `jiff` 1.x replaces `chrono`: `civil::Date::new`, `BrokenDownTime::parse_prefix` and `Date::strptime` (research.md §1, §3)._

**Storage**: none new; no schema change, no migration. Dates are stored as today, `YYYY-MM-DD` text.

**Testing**: `cargo nextest` unit tests (the helper's date-cell conversion, the written-date reader, table recognition) and integration tests on real SQLCipher databases through the real import helper (`tests/import_dates_sheets_test.rs`, joining `integration.rs`); Vitest for the report; WebdriverIO E2E in `e2e/specs/export-import.e2e.ts`

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: an import of 10,000 rows stays within the 1 s action budget for its own work (SC-005): trying every pattern costs under 1 µs a value in a release build (research.md §7), about 50 ms for 10,000 rows of five dates

**Constraints**: no new dependency; no change to the helper's frames or limits; export, the blank template (spec 015) and form date entry unchanged; nothing a sheet or cell holds logged (013 FR-016)

**Scale/Scope**: one helper function, one reader function, one recognition change, one report section

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new crate, module or layer. The date-cell conversion sits in `import_reader/reader.rs` where cells become text; the written-date reader in `services/spreadsheet.rs` beside the other import conventions; recognition stays in `TableReader`. PASS.
- **II. Testing**: every scenario is placed below; integration tests import real files through the real helper into a real database; every date column of both tables is covered in a workbook and a CSV file. PASS.
- **III. UX Consistency**: the new report section is built like "Rows that couldn't be imported" (an `hd-io-section` with an `h3`, a note and an `hd-row-errors` list); no new pattern, so the other forms and dialogs are unaffected. The report is already in the screenshot walk; a workbook with a skipped sheet is added to the walk's import so the section is captured. PASS.
- **IV. Performance**: research.md §7. No list, search or record path changes. PASS.
- **V. User Privacy**: nothing new is stored or logged; a skipped sheet's name and a written date appear only in the report the user is looking at, as text. PASS.
- **Security gates**: attack surface below; the per-PR AI review runs before the PR. Persistence: no schema or migration change; rows are saved through the same validation as before, so a date the new reader accepts still passes 001 FR-003/FR-004's checks.

**Attack surface** (`docs/attack-surface.md`): unchanged. The helper still parses the file and sends text; what changes is the text it sends for a date cell. The app reads a short cell value with `chrono`, as it already reads amounts and dates from cell text, which is not parsing a file. No command, path, capability or **Accepted** risk changes. The reasoning is in research.md §8. The per-PR AI review confirms this.

_Amended 2026-12-02 (#197): the app reads a cell value with `jiff`, not `chrono`; the attack surface is unchanged._

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `export-import.e2e.ts` (its database and work folder): import a workbook, written by `e2e/support/spreadsheets.ts`, whose firearm and accessory sheets hold date cells in every date column, shown in several formats, beside a "Notes" sheet and an empty sheet; the tally shows every row added and none failed; an export to CSV holds each date as `YYYY-MM-DD` | — | US1-1 to US1-6 → Rust: the helper's conversion (unit, `reader.rs`: 1900 and 1904, a time, a time-only cell, a duration, 29 February 1900) and `tests/import_dates_sheets_test.rs` (every date column of both tables from a `rust_xlsxwriter` workbook in several formats, and from a hand-built 1904 workbook with an ISO date cell) |
| US2 | Same journey: the report's "Sheets that weren't imported" names "Notes" with its reason and doesn't name the empty sheet | — (the "no table" stop is a `VALIDATION_ERROR` banner the dialog already shows for other stops) | US2-1 to US2-6 → Rust `tests/import_dates_sheets_test.rs` and unit tests in `spreadsheet.rs`; US2-7 (heading, list, summary announcement) and the notice kept while conflicts are resolved (FR-012) → Vitest `ImportDialog.test.tsx` |
| US3 | Same file: import a firearm CSV and an accessory CSV whose date columns use each accepted written form; the rows are added, and the export holds the dates | — | US3-1 to US3-5 → Rust unit tests (`spreadsheet.rs`: each form, letter case, full stop, `Sept`, a weekday, a time, ordinals, `2024-02-30`, `45352`) and `tests/import_dates_sheets_test.rs` (each form in every date column, CSV and workbook text cells) |
| US4 | Same journey: the CSVs also hold an ambiguous date and a two-digit year; the report's failed rows name both readings and ask for the year in full | — | US4-1 to US4-3 → Rust unit and integration tests |

## Project Structure

### Documentation (this feature)

```text
specs/018-import-dates-and-sheets/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md      # ImportResult.skippedSheets; the new stop and row messages
│   ├── spreadsheet-format.md  # dates on import; sheets a workbook may hold
│   └── ui.md                  # the report's new section
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/
│   ├── services/import_reader/reader.rs   # a date cell sent as YYYY-MM-DD
│   ├── services/import_reader/client.rs   # a workbook's sheets that are no table passed on; FR-013's stop
│   ├── services/spreadsheet.rs            # read_written_date; NotATable and TableRows::Skipped
│   └── commands/import_export.rs          # date columns read through it; collect_tables; ImportResult.skipped_sheets
├── examples/human_seed.rs                 # import samples for human testing
└── tests/
    ├── import_dates_sheets_test.rs        # new
    ├── integration.rs                     # mod import_dates_sheets_test
    └── import_reader_test.rs              # its TableRows match
src/features/import-export/
├── ImportDialog.tsx                       # "Sheets that weren't imported"
├── ImportDialog.test.tsx
└── types.ts                               # SkippedSheet, ImportResult.skippedSheets
e2e/specs/export-import.e2e.ts             # 018 US1 to US4
e2e/support/spreadsheets.ts                # date cells, an empty sheet
e2e/screenshots/screens.e2e.ts             # the report with a skipped sheet
docs/architecture/models-and-services.md, docs/architecture/frontend.md (as they describe import)
specs/001-firearms-inventory/contracts/spreadsheet-format.md, specs/005-regulated-item-types/contracts/spreadsheet-format.md,
specs/006-accessory-links/spec.md (FR-022, FR-024), specs/006-accessory-links/contracts/spreadsheet-format.md   # _Amended by_ notes
```

**Structure Decision**: the existing Tauri layout. Date cells are converted where cells become text, in the helper; written dates are read in the app beside the other cell conventions; the report section joins the existing ones.

## Close-out (at pull request time)

- #282 and #283 are closed by the pull request's `Closes #282` and `Closes #283` lines; check `closingIssuesReferences` lists both.
- #54 (insurance policy table, spec 016) is related: if it is still open, comment that its date columns can use `read_written_date` through the same per-column call the firearm and accessory rows make, that a workbook sheet whose header its recognition doesn't know is skipped with a notice, and that the "neither a firearm_type nor a kind column" notice will need its column named. Check its state first.
- #58 (spec 015) is cited but not changed: no comment.

## Complexity Tracking

None.
