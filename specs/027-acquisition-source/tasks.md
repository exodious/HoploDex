# Tasks: Acquisition Details

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

Tests come first in each phase and fail before the code (constitution II).

## Phase 1: Foundational (the data layout)

- [x] T001 In `src-tauri/tests/release_upgrade_test.rs`, declare `0007_acquisition_type`'s change (`acquisition_type` NULL on every record row; the two rebuilt indexes' shadow tables) and check each upgraded database's search finds every Acquired from value (FR-007, FR-012, SC-001; US2-1, US2-2)
- [x] T002 Write `src-tauri/src/db/migrations/0007_acquisition_type.sql` (data-model.md) and register it in `src-tauri/src/db/mod.rs`
- [x] T003 `AcquisitionType` and `acquisition_type` on the firearm and accessory models, inputs, inserts and updates (`src-tauri/src/models/`, `commands/{firearms,accessories}.rs`); update every place that builds an input (tests, examples)

## Phase 2: User Story 1 and 2 (record it; keep what was recorded)

- [x] T004 [US1] Rust tests in `src-tauri/tests/acquisition_test.rs`: both kinds save, reload and clear each value (US1-2, 4, 6)
- [x] T005 [US1] Vitest: both forms (layout, hint per choice, nothing cleared, Changed and revert, saved input) and both record pages; a kept draft without the key resumes (US1-1 to US1-5, US2-3)
- [x] T006 [US1] `AcquisitionType` types and options; the `Select`, layout and hints in `FirearmForm.tsx` and `AccessoryForm.tsx`; the record pages' row

## Phase 3: User Story 3 (suggestions, snapping, rules)

- [x] T007 [US3] Rust tests: suggestions over both tables, snapping, the 200 maximum, control characters refused when new and allowed unchanged (US3-1 to US3-5)
- [x] T008 [US3] `EntryField::AcquisitionSource` with `max_chars()` in `services/{entry_text,suggestions}.rs`; the validation of both inputs
- [x] T009 [US3] Vitest then code: both forms' Acquired from is the entry combobox and settles as the other entry fields do

## Phase 4: User Story 4 (search and grouping)

- [x] T010 [US4] Rust tests: long and short searches by source and label on both pages; both groupings' keys and order (US4-1 to US4-5)
- [x] T011 [US4] The `LIKE` lists and grouping keys in `commands/{firearms,accessories}.rs`
- [x] T012 [US4] Vitest then code: the two group menus (`src/features/browse/types.ts`, `CollectionPage.tsx`, `AccessoriesPage.tsx`, accessory types)

## Phase 5: User Story 5 (spreadsheet) and the import wording

- [x] T013 [US5] Rust tests: round trip of every value, a sheet without the column, case, a bad value, snapping and its report, the template (US5-1 to US5-5)
- [x] T014 [US5] The column in `services/{spreadsheet,import_template}.rs` and `commands/import_export.rs`; the report's field label in `src/features/import-export/`
- [x] T015 [US5] Vitest then code: the import dialog says photos and documents aren't imported (US5-6, FR-018); amend `specs/016-policy-import-export/contracts/ui.md` with a note

## Phase 6: Polish

- [x] T016 Seed every How acquired value on both kinds and use the column in the import samples (`src-tauri/examples/`); `human_seed_coverage_test.rs` passes
- [x] T017 E2E: the journey in `e2e/specs/record-firearm.e2e.ts` (US1, US3, US4) and the column list in `export-import.e2e.ts`; the screenshot walk shows the forms and a group menu
- [x] T018 Performance: Acquired from in `performance_test.rs`'s search, grouping and suggestion budgets (SC-002)
- [x] T019 `docs/architecture/database.md`; `_Amended by_` notes in specs 001 (FR-003, spreadsheet contract), 004 (FR-009, FR-015) and 006 (FR-001, FR-003); check `docs/attack-surface.md`
- [ ] T020 Lint, all tests, E2E and audit in the dev container; E2E and tests on the macOS and Windows VMs; screenshots before and after
- [ ] T021 At pull request time: plan.md's "Close-out"
