# Tasks: Import Limits at the Supported Scale

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

**Tests**: required (constitution II), written to fail first.

No setup or foundational phase: no dependency, schema step or new module.

## Phase 1: User Story 1 - An over-limit file is refused with time to spare (P1)

**Independent test**: the 16-sheet workbook is refused for its cells, naming the file and sheet, well within 5 s.

- [X] T001 [US1] In `src-tauri/src/services/import_reader/limits.rs`'s tests, expect "25,000" in the rows message and "2,000,000" in the cells message (028 FR-001), and add the 028 FR-003 test (US2-2): `25,001 × (FIREARM_COLUMNS + ACCESSORY_COLUMNS) + 101 × POLICY_COLUMNS ≤ MAX_CELLS`, and `MAX_ROWS` ≥ 25,000
- [X] T002 [US1] In `src-tauri/tests/support/hostile_spreadsheets.rs`, rebuild the corpus as research.md §6 says: `cells-16-sheets` as 16 sheets of a header and 19,999 rows of 8 short cells (refused in "Sheet13"); the row cases as 25,001 data rows, renamed `rows-over-csv` and `rows-over-xlsx`; `two-files-cells-together` as two files of 5,000 rows of 250 cells; `large_valid_csv` at most `MAX_ROWS` rows of 64-character cells (about 70 MB); update the comments that give sizes
- [X] T003 [US1] In `src-tauri/tests/import_reader_test.rs`: use 25,000 rows where a large file is made; rename the cases' tests; update the refusal's expected message; add tests for 028 US1-2 (exactly 25,000 data rows are read), US1-3's edge (exactly 2,000,000 cells are read, one more refused) and US1-6 (a sheet whose `<dimension>` declares far more than it holds is read), and for 028 FR-004 (the cells of a sheet import skips count toward the cell limit)
- [X] T004 [US1] In `src-tauri/src/services/import_reader/limits.rs`, set `MAX_ROWS` to 25,000 and `MAX_CELLS` to 2,000,000 (data-model.md), citing 028, and update the doc comments' examples there and in `reader.rs`
- [X] T005 [US1] In `e2e/specs/export-import.e2e.ts`, keep the Stop reading journey's file about 180 MB with 25,000 valid rows (longer notes and accessories text)
- [X] T006 [US1] In the dev container, run `import_reader_test` on the `e2e` profile three times and record every case's slowest time and the memory rise in research.md §8 (SC-001, SC-003)

## Phase 2: User Story 2 - A collection's own export still imports (P1)

**Independent test**: `import_largest_test` imports every row of the largest export.

- [X] T007 [US2] In the dev container, run `import_largest_test` in release and record the reading and import times and the parent's memory in research.md §8 (028 US2-1, SC-002)

## Phase 3: Polish and cross-cutting

- [X] T008 Update `docs/development/testing.md` and any other current document that gives the old values or the old case's size or time
- [X] T009 Add one-line amendment notes in `specs/008-hardening-batch/`: `research.md` §9, `data-model.md` "Import limits", `contracts/spreadsheet-format.md`, `contracts/tauri-commands.md`, `contracts/ui.md` and `tasks.md` (T049)
- [X] T010 On Linux, in the dev container, run the format check, lint, all tests, the audit and the E2E export-import file
- [X] T011 On macOS, on the VM, run the Rust tests, `import_reader_test` on the `e2e` profile, `import_largest_test` and the E2E export-import file
- [X] T012 On Windows, on the VM, run the Rust tests, `import_reader_test` on the `e2e` profile, `import_largest_test` and the E2E export-import file
- [ ] T013 When the pull request opens, name the CI runs and their slowest refusal times against SC-001, and follow plan.md's Close-out

## Dependencies

T001–T003 before T004; T005–T007 after T004; T010–T012 after T009; T013 last. US2 depends on T004 only.
