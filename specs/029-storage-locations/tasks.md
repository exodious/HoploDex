# Tasks: Storage Locations, with Unscheduled Coverage per Location

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

Tests are required (constitution II): write each story's tests first and see them fail. Run everything through `scripts/dev-container.sh` unless a task names another OS.

## Phase 1: Setup

- [x] T001 Once pull request #308 has merged, rebase onto `origin/main`, re-read research.md §2 to §4 against what merged (and #309 if it merged), and pick the migration number. Done: #308 and #309 merged; the insurance code is as planned against (`services/insurance_status.rs`, `valuation.rs`, `commands/insurance.rs` identical to `168d6e59`); the migration was `0009_storage_locations.sql` and is now `0010_storage_locations.sql`, after #325 took 0009 for `0009_document_indexes.sql`

## Phase 2: Foundational (blocks every story)

- [x] T002 Write `src-tauri/src/db/migrations/NNNN_storage_locations.sql` per data-model.md: `storage_locations` (name unique on `trim(name) COLLATE NOCASE`), `storage_location_id ... ON DELETE RESTRICT` on `firearms` and `accessories` with indexes, `covers_every_storage_location INTEGER CHECK (... IN (0, 1))` on `insurance_policies`, `insurance_policy_storage_locations` (policy cascades, location RESTRICT), the backup-due triggers for both new tables; no existing row changes. Register it in `src-tauri/src/db/mod.rs`
- [x] T003 [P] Cover the step: `declared_change` in `src-tauri/tests/release_upgrade_test.rs` and `src-tauri/tests/upgrade_steps_test.rs`; assert the upgrade creates no location, assigns none and leaves every policy's choice NULL (029 US2-8)
- [x] T004 Add `src-tauri/src/models/storage_location.rs` with the input rules (name: trimmed, 1 to `MAX_SHORT_TEXT_CHARS`, no line breaks or control characters, not "No storage location"; notes: at most `MAX_LONG_TEXT_CHARS`) and `storage_location_id` on the firearm and accessory models and inputs
- [x] T005 Add `src-tauri/src/services/storage_locations.rs` (`spread`: copy a record's location down its mounts, one indexed query per host; `settle`: a mounted record takes its host's, then spread) and call it from `services/mounts.rs::set_mount` and from every record save in `commands/{firearms,accessories}.rs`; an unknown id is a field error on `storageLocationId`; unmounting writes nothing

## Phase 3: US1 - Say where each firearm and accessory is kept (P1)

**Independent test**: add two locations, assign, move, and check pages, grouping, filtering and search.

- [x] T006 [US1] Write `src-tauri/tests/storage_location_test.rs` for 029 US1-1 to US1-6: add, rename, duplicate and refused names; mount, move host, unmount, disposed and restored records; a mounted record's input ignored; bulk move leaving out mounted-without-host and disposed records, and Undo; delete with each destination; group, filter and search (one, two and more characters, any case) on both lists
- [x] T007 [US1] Add `src-tauri/src/commands/storage_locations.rs` with the seven commands of contracts/tauri-commands.md (`move_to_storage_location` takes 1 to 50,000 records; no location name in any log line), register them in `commands_list.rs`, `main.rs` and `capabilities/default.json`
- [x] T008 [US1] Add `storageLocationId` to both list summaries, `groupBy: "storage_location"` ("No storage location" last), the `storageLocation` filter (`"any"`, `"none"`, `{ "at": id }`, export's filtered scope included) and name search per research.md §9 in `commands/{firearms,accessories}.rs`
- [x] T009 [P] [US1] Add `src/features/locations/{types.ts,storageLocationService.ts}` and put `storageLocations` in `src/features/app/{collectionStore.ts,CollectionProvider.tsx}`
- [x] T010 [P] [US1] Add `src/components/MultiSelect.tsx` (Radix dropdown checkbox items that keep the menu open; label, hint, error, 014 change mark; one line closed; an action row) with `MultiSelect.test.tsx` covering keys (Enter only toggles, Escape closes, nothing submits)
- [x] T011 [US1] Add `src/features/locations/{LocationSelect,LocationFormDialog}.tsx` ("No storage location" and "New storage location…" rows; the nested dialog's submit stops at the dialog; `useCloseGuard`; no pending draft), with Vitest
- [x] T012 [US1] Add `src/features/locations/{StorageLocationsPage,DeleteLocationDialog,AddToLocationDialog}.tsx` per contracts/ui.md (200-row cap in the checklist), the `locations` route in `src/features/app/navigation.ts` and the "Locations" tab with its count in `AppShell.tsx`, with Vitest
- [x] T013 [US1] Add the field to `FirearmForm` and `AccessoryForm` (disabled with the host's location while mounted; `FORM_VERSION` raised; a resumed draft's missing location goes back to the saved one) and "Storage location" to both record pages, with Vitest
- [x] T014 [US1] Add the Group by option and the Filter menu's radio group (scrolling when long; counted, reset, in "N of M"; a deleted location goes back to "Any") in `src/features/browse/` and `src/features/accessories/`, with Vitest
- [x] T015 [US1] Add `MoveToLocationDialog.tsx` and the "Move to location…" button, result line and Undo to `src/features/browse/SelectionBar.tsx`, on both list pages, with Vitest
- [x] T016 [US1] Add `describe("029 US1 - Say Where Each Firearm and Accessory Is Kept")` to `e2e/specs/browse-search.e2e.ts` per plan.md's Test Levels, with the dialog's duplicate-name field error

## Phase 4: US2 - Insure each location with its own unscheduled coverage (P1)

**Independent test**: two locations with a policy each, records at both and at none.

- [x] T017 [US2] Write failing tests for 029 US2-1 to US2-8 in `src-tauri/tests/{insurance_status_test.rs,insurance_policy_test.rs,policy_deletion_test.rs}`: per-policy totals, limits and Together groups; boundary day per location; no-location and uncovered-location reasons; "Locations not recorded" and its order after "Limit not recorded"; renewal suppression per location (research.md §3); overlap messages; deletion impact `mixed`
- [x] T018 [US2] Add `coversEveryStorageLocation: bool | null` and `storageLocationIds` to `models/insurance_policy.rs` and `commands/insurance.rs` with data-model.md's rule ("With unscheduled coverage the choice is required; `false` needs at least one existing location; `true` needs an empty list. Without it, both are absent."), the location-aware overlap check, and `STORAGE_LOCATION_ONLY_FOR_POLICY` on delete
- [x] T019 [US2] Rework `services/insurance_status.rs` to `blankets` and `covering` (research.md §2), add `LocationsNotRecorded`, per-location renewal suppression, and pass each record's location to `record_warning`
- [x] T020 [US2] Update `services/valuation.rs` (`unscheduled`, `coveringByLocation`) and the deletion impact and confirmation text
- [x] T021 [US2] Policy form: "Where it applies" cards and the `MultiSelect` of locations with "New storage location…", nothing preselected, field errors, `FORM_VERSION` raised, in `src/features/insurance/InsurancePolicyForm.tsx`, with Vitest
- [x] T022 [US2] Update `src/features/insurance/{types.ts,coverage.ts,PolicyCard.tsx,PolicyPage.tsx,InsurancePage.tsx,CoverageDialog.tsx,PolicyDeleteDialog.tsx}`, `components/InsuranceWarningBadge.tsx` and both record pages for several policies, the reasons and "Locations not recorded" (contracts/ui.md), with Vitest
- [x] T023 [US2] Add `describe("029 US2 - Insure Each Location with Its Own Unscheduled Coverage")` to `e2e/specs/value-insurance.e2e.ts`, with the refused delete of a policy's only location; update its existing steps for the required choice

## Phase 5: US3 - Carry storage locations through the spreadsheet (P3)

**Independent test**: export, import into an empty database in both formats, compare.

- [x] T024 [US3] Write failing tests for 029 US3-1 to US3-4 and contracts/spreadsheet-format.md's row rules in `src-tauri/tests/{policy_spreadsheet_test.rs,storage_location_test.rs,export_test.rs}` (several names in one cell, both formats; existing location with other notes; location named only by a failed row; mounted row)
- [x] T025 [US3] Add the columns and the Storage locations table to `services/spreadsheet.rs`, `commands/import_export.rs` (export, name reservation, import order, report count, overlap, `includesStorageLocations`) and `services/import_reader/` (four tables, four files, messages)
- [x] T026 [US3] Add them to the blank spreadsheet with header notes in `services/import_template.rs`
- [x] T027 [US3] Update `src/features/import-export/` (the export's disclosure names storage locations and their notes, FR-013; four files; report count), with Vitest, and the location in `e2e/specs/export-import.e2e.ts`'s round trip

## Final Phase: Polish and close-out

- [x] T028 [P] Seed locations, assignments and limited policies in `src-tauri/examples/{human_seed.rs,support/*.rs}` and the import samples; keep `tests/human_seed_coverage_test.rs` green; update `docs/development/human-testing.md`
- [x] T029 [P] Add the 10,000 + 10,000 records, 20 locations cases to `src-tauri/tests/performance_test.rs` (lists with group, filter and search; value summary; a move of every record), SC-004
- [x] T030 [P] Add the new screens to `e2e/screenshots/screens.e2e.ts`
- [x] T031 [P] Update `docs/architecture/` (backend, frontend) and `docs/attack-surface.md`
- [x] T032 [P] Add the one-line `_Amended by [spec 029](…)_` notes to specs 001, 006, 016, 021, 023 and 026 beside what changed
- [x] T033 In the Linux dev container, run lint, the tests, the dependency audit, E2E and the screenshot walk
- [x] T034 On macOS, run the tests and E2E on the test VM
- [x] T035 On Windows, run the tests and E2E on the test VM
- [ ] T036 At pull request time, follow plan.md's "Close-out (at pull request time)"

## Dependencies

T001 → T002 to T005 → US1 → US2 → US3 (US2 needs US1's commands and `MultiSelect`; US3 needs US2's policy fields) → Final Phase. The MVP is US1 with US2: shipping either without the other leaves the issue open.

**Parallel**: T003 with T004; T009 with T010; T028 to T032.
- [x] T037 Give storage locations a permanent hidden uid (0010, unreleased) and have restore from a backup (031) match locations by it, with tests for a location still there, deleted and its integer id reused (029 FR-016)
