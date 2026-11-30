---

description: "Tasks for 023 value and verification dates"
---

# Tasks: Value and Verification Dates

**Input**: Design documents from `specs/023-value-and-audit-dates/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/tauri-commands.md, contracts/spreadsheet-format.md, contracts/ui-review-dates.md, quickstart.md

**Tests**: The constitution's Testing Standards principle is NON-NEGOTIABLE.

- Every story's test tasks come first and are expected to fail; the implementation then makes them pass.
- Each test runs at the level plan.md's Test Levels gives it.
- Every test that existed before this feature keeps passing.

**Organization**:

- **Phase A** (Phases 1 to 8) is independent of specs 021 and 022.
- **Phase B** (Phase 9) is built after rebasing onto them (research.md §15).
- Within each, tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies).
- **[Story]**: which user story the task belongs to (US1 to US6).
- **Citations:** in this file, bare IDs (FR-001, US1, T012) mean 023's. In code, comments and test names, cite them as `023 FR-001`, `023 US1-2`, `023 research.md §3`. `npm test` fails on a bare one.

---

## Phase 1: Setup (the before shots)

- [x] T001 On Linux (the dev container), with the source as `origin/main` has it, run `npm run build && npm run screenshots` and keep these, light and dark, outside the repository, as the before shots:
  - the firearm record page;
  - the accessory record page;
  - the collection list;
  - the Accessories list;
  - Database settings;
  - Insurance.

---

## Phase 2: Foundational (the data and the save rule)

**Purpose**: the columns, the periods and the value-date rule that every story uses.

### Tests (write first, expect them to fail)

- [x] T002 [P] In src-tauri/tests/release_upgrade_test.rs, add the `declared_change` arm for `0005_review_dates`:
  - every `firearms` and `accessories` row gains `value_updated_on` and `verified_on`, both NULL;
  - the `collection_settings` row gains `value_review_months` 12 and `verification_review_months` 12;
  - nothing else changes.

  Cite 023 FR-019 and research.md §1.
- [x] T003 [P] Create src-tauri/tests/review_dates_test.rs (and its `mod` line in src-tauri/tests/integration.rs). Test, on a real database through `firearms::ops` and `accessories::ops`, every row of data-model.md's "How the value date changes" table, for both kinds:
  - create with no amount;
  - create with no amount and a date: refused at `valueUpdatedOn` with "Value updated needs an estimated value.";
  - create with an amount;
  - create with an amount and a date;
  - update clearing the amount;
  - update with the amount unchanged, with no date and with the stored date;
  - update with the amount changed, with no date and with the stored date;
  - update with a different date.

  Also test:
  - $0 is a value (US1-6);
  - a notes-only edit, disposing and restoring each leave both dates (US1-2, FR-002);
  - an update sending the stored `verifiedOn` keeps it, and one sending none clears it (research.md §2);
  - a future day and a malformed day are refused for each date, with the contract's messages (FR-010).

### Implementation

- [x] T004 Create src-tauri/src/db/migrations/0005_review_dates.sql (data-model.md, research.md §1) with `ALTER TABLE … ADD COLUMN`:
  - On `firearms` and `accessories`:
    - `value_updated_on TEXT CHECK (value_updated_on IS NULL OR (length(value_updated_on) = 10 AND value_updated_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')) CHECK (value_updated_on IS NULL OR estimated_value IS NOT NULL)`
    - `verified_on TEXT` with the same shape `CHECK`.
  - On `collection_settings`:
    - `value_review_months INTEGER NOT NULL DEFAULT 12 CHECK (value_review_months IN (3, 6, 12, 24, 36, 60))`
    - `verification_review_months` the same way.

  Then:
  - register it in `MIGRATIONS` (src-tauri/src/db/mod.rs);
  - run src-tauri/tests/upgrade_steps_test.rs.
- [x] T005 In src-tauri/src/models/firearm.rs and src-tauri/src/models/accessory.rs:
  - add `value_updated_on: Option<String>` and `verified_on: Option<String>` (serde camelCase) to `FirearmInput`/`AccessoryInput`, normalized (trimmed, blank = None);
  - add both to `Firearm`/`Accessory` and their `from_row`;
  - validate both with `rules::checked_date` ("Value updated", "Last verified");
  - refuse `valueUpdatedOn` without an amount ("Value updated needs an estimated value.").
- [x] T006 In src-tauri/src/commands/firearms.rs and src-tauri/src/commands/accessories.rs `ops::create_*` and `ops::update_*`, store the value date per research.md §2 and the verification date as sent. `today` is `chrono::Local::now().date_naive()`, and both columns are added to the INSERT and UPDATE statements. Make T003 pass.
- [x] T007 Create src-tauri/src/services/review_dates.rs (research.md §5), registered in src-tauri/src/services/mod.rs:
  - `ReviewPeriods { value_months, verification_months }`, read from `collection_settings`;
  - `cutoff(today, months)` with `NaiveDate::checked_sub_months`;
  - `value_overdue(estimated_value, value_updated_on, cutoff)` and `verification_due(verified_on, cutoff)`;
  - unit tests for every period, Feb 29 to Feb 28, and "exactly the cutoff day is not over".
- [x] T008 In `list_firearms` and `list_accessories` (src-tauri/src/commands/firearms.rs, src-tauri/src/commands/accessories.rs), add to each summary:
  - `valueUpdatedOn`, `verifiedOn`;
  - `valueOverdue`, `verificationDue`, computed with T007's cutoffs.

  Add `reviewPeriods` to the output (contracts/tauri-commands.md). Add tests to src-tauri/tests/list_firearms_test.rs and src-tauri/tests/list_accessories_test.rs: records at several ages, undated, no value, disposed.
- [x] T009 [P] Mirror the new fields in src/features/firearms/types.ts, src/features/accessories/types.ts and src/features/browse/types.ts (summaries, records, inputs, `reviewPeriods`).

**Checkpoint**: T002, T003 and T008's tests pass. The app saves and returns both dates.

---

## Phase 3: User Story 1 - See How Old a Value Is (Priority: P1) 🎯 MVP

**Goal**: The record page shows the value date and offers Still current. The forms fill it in.

**Independent Test**: quickstart.md M1, and the US1 rows of plan.md's Test Levels.

### Tests

- [x] T010 [P] [US1] In src-tauri/tests/review_dates_test.rs, test `confirm_value`:
  - an active valued record gets today;
  - a disposed record, or one with no value, is refused with `VALIDATION_ERROR`;
  - an unknown id gets `NOT_FOUND`;
  - the write marks a backup due (`app_state.changes_waiting`, FR-018).
- [x] T011 [P] [US1] In src/features/firearms/FirearmRecordPage.test.tsx and src/features/accessories/AccessoryRecordPage.test.tsx, test:
  - the Replacement value cell's note for each state of contracts/ui-review-dates.md §2;
  - Still current is a button named "Mark the value of <name> as still current", calls `confirm_value` and refreshes;
  - no note for a record with no value;
  - no actions on a disposed record (US3-9);
  - the note is inside the Replacement value `TitleCell`, and Last verified is its own cell after Coverage (US1-8).
- [x] T012 [P] [US1] In src/features/firearms/FirearmForm.fields.test.tsx and src/features/accessories/AccessoryForm.test.tsx, test the "Value and verification" section:
  - its three fields;
  - Value updated fills in with today on an amount change, goes back to the saved day when the amount goes back, and clears with the amount;
  - a date edited by the user is no longer filled in;
  - the future-day and no-amount errors;
  - both fields are sent (US1-7).
- [x] T013 [P] [US1] In e2e/specs/value-insurance.e2e.ts, add `describe("023 US1 - See How Old a Value Is")` per plan.md's Test Levels.

### Implementation

- [x] T014 [US1] Create src-tauri/src/commands/review.rs with `ops::confirm_value` and its `#[tauri::command]` (contracts/tauri-commands.md), registered in:
  - src-tauri/src/commands/mod.rs;
  - `generate_handler!` (src-tauri/src/main.rs);
  - `COMMANDS` (src-tauri/src/commands_list.rs);
  - src-tauri/capabilities/default.json.

  `build.rs` regenerates src-tauri/permissions/autogenerated/. `acl_manifest_test` must pass.
- [x] T015 [P] [US1] Create src/features/review/reviewService.ts with `confirmValue`, `markVerified` and `restoreVerified`, through the session scope as the other services are, with src/features/review/reviewService.test.ts.
- [x] T016 [P] [US1] Create src/features/browse/reviewWords.ts (contracts/ui-review-dates.md §1) with a test:
  - the period words ("a year", "6 months", …);
  - "Over <period> ago";
  - the note, line and Insurance texts.
- [x] T017 [US1] Add the `note` slot to `TitleCell`. Show the Replacement value note with Still current, and the Last verified cell with Mark verified (wired in T030), in:
  - src/features/firearms/FirearmRecordPage.tsx;
  - src/features/accessories/AccessoryRecordPage.tsx;
  - their CSS in src/features/firearms/record.css.

  The label and value must keep their positions (research.md §8). Make T011 pass.
- [x] T018 [US1] In src/features/firearms/FirearmForm.tsx and src/features/accessories/AccessoryForm.tsx:
  - add the "Value and verification" section (contracts/ui-review-dates.md §3, research.md §9);
  - raise `FORM_VERSION` to 6 and 3, with a line each in their comments;
  - send both fields.

  Make T012 pass.

**Checkpoint**: US1 works on its own: M1 in quickstart.md.

---

## Phase 4: User Story 3 - Record a Physical Check of the Collection (Priority: P1)

**Goal**: Mark verified from a record page and from a selection on the lists, with what is mounted, and Undo.

**Independent Test**: quickstart.md M2, and the US3 rows of plan.md's Test Levels.

### Tests

- [x] T019 [P] [US3] In src-tauri/tests/review_dates_test.rs, test `mark_verified` and `restore_verified`:
  - today for each chosen active record;
  - the previous days returned;
  - mounted records at depth 2 added, a record both chosen and mounted marked once;
  - disposed records left out and counted, and all-disposed refused;
  - an empty list and 50,001 entries refused;
  - an unknown id: `NOT_FOUND` with nothing changed;
  - Undo puts back every previous day including none, and refuses a future day;
  - the writes mark a backup due (`app_state.changes_waiting`).
- [x] T020 [P] [US3] Create src/features/browse/selection.test.ts and src/features/browse/SelectionBar.test.tsx, testing:
  - the count;
  - Mark verified opens the confirmation (contracts/ui-review-dates.md §4) and marks nothing on Cancel;
  - Mark verified disabled when only disposed records are selected;
  - Select all <N> selects every record the list holds, including undrawn rows;
  - a reload that no longer holds a record drops it;
  - the result texts with mounted and disposed counts;
  - Undo, and "Undone.";
  - the live region;
  - the region's name "Selection" (US3-2, US3-5, US3-6).
- [x] T021 [P] [US3] In src/features/browse/GroupedTable.test.tsx, src/features/browse/BrowseTiles.test.tsx and src/features/browse/CollectionPage.test.tsx, test:
  - the checkbox column and the tiles' checkboxes, named "Select <name>";
  - a click or Space selects without opening the record;
  - leaving the page clears the selection (US3-7);
  - changing the grouping or view keeps it (US3-8).
- [x] T022 [P] [US3] In e2e/specs/browse-search.e2e.ts, add `describe("023 US3 - Record a Physical Check of the Collection")` per plan.md's Test Levels, keyboard first.

### Implementation

- [x] T023 [US3] In src-tauri/src/commands/review.rs, add `ops::mark_verified` and `ops::restore_verified` and their commands (contracts/tauri-commands.md, research.md §3), registered as in T014:
  - each kind is updated with one statement over `json_each` of its ids, in one transaction;
  - lists are capped at 50,000;
  - every id is checked in the open database first.

  Make T019 pass.
- [x] T024 [US3] In src-tauri/tests/performance_test.rs, measure `mark_verified` and `restore_verified` on 10,000 firearms and 10,000 accessories against 1 s (FR-022). If over, narrow the full-text update triggers in 0005_review_dates.sql (research.md §4) and add a test that editing each indexed column still updates the search.
- [x] T025 [US3] Create src/features/browse/selection.ts (`useSelection`, research.md §7).
- [x] T026 [US3] Create src/features/browse/SelectionBar.tsx (contracts/ui-review-dates.md §4), with the `ConfirmDialog` before Mark verified, styled in src/features/browse/collection.css with the banner's layout and the shared buttons.
- [x] T027 [US3] Add the optional `selection` prop to src/features/browse/GroupedTable.tsx (a narrow first column of `Checkbox`es whose click doesn't reach the row) and the tile checkbox to src/features/browse/BrowseTiles.tsx.
- [x] T028 [US3] Wire the selection and the bar into src/features/browse/CollectionPage.tsx and src/features/browse/BrowseList.tsx. Make T020 and T021 pass.
- [x] T029 [US3] Wire the same into src/features/accessories/AccessoriesPage.tsx (list and `AccessoryTiles`).
- [x] T030 [US3] Wire the record pages' Mark verified (T017's link) to `mark_verified` with one record. Its toast names how many mounted records were marked with it (contracts/ui-review-dates.md §2).

**Checkpoint**: US3 works on its own: M2 in quickstart.md.

---

## Phase 5: User Story 4 - Choose How Old Is Too Old (Priority: P2)

**Goal**: The two periods in Database settings.

**Independent Test**: quickstart.md M3 steps 2 to 6.

### Tests

- [x] T031 [P] [US4] In src-tauri/tests/review_dates_test.rs, test `update_review_settings`:
  - saves both periods;
  - refuses a value outside the six;
  - `get_database_status`'s settings carry `review`;
  - 12 and 12 in a new database (US4-1);
  - the save marks a backup due.
- [x] T032 [P] [US4] In src/features/databases/DatabaseSettingsDialog.test.tsx, test the Reviews fieldset:
  - its two `Select`s and their six choices;
  - saved with Save;
  - the 014 markers and their revert.

### Implementation

- [x] T033 [US4] Make T031 pass:
  - add `review` to `CollectionSettings` and `ReviewSettingsInput` in src-tauri/src/models/database.rs;
  - read the columns in `collection_settings`, and add `ops::update_review_settings` and its command in src-tauri/src/commands/databases.rs, registered as in T014.
- [x] T034 [US4] Make T032 pass:
  - add the Reviews fieldset to src/features/databases/DatabaseSettingsDialog.tsx (contracts/ui-review-dates.md §7);
  - add the call to src/features/databases/databasesService.ts and the type to src/features/databases/types.ts;
  - reload the collection store after a save that changed a period (US4-3).
- [x] T035 [P] [US4] In e2e/specs/browse-search.e2e.ts, add `describe("023 US4 - Choose How Old Is Too Old")` per plan.md's Test Levels (the settings and the Insurance line's words; the Filter menu's words join in T052).

---

## Phase 6: User Story 2, part A - The Insurance page's line (Priority: P1)

**Goal**: The quiet line counting values older than the period (FR-017).

**Independent Test**: plan.md's Test Levels, US2-3.

- [x] T036 [P] [US2] In src/features/insurance/InsurancePage.test.tsx, test the line (contracts/ui-review-dates.md §8):
  - the kinds' counts;
  - singular and plural;
  - the period's words;
  - undated values counted;
  - records with no value and disposed ones left out;
  - hidden at zero;
  - under 020's line in the neutral style;
  - the bar, its legend and 020's line unchanged (FR-024).
- [x] T037 [P] [US2] In e2e/specs/value-insurance.e2e.ts, add `describe("023 US2 - Find the Values Most in Need of a Fresh Look")` with the Insurance line (US2-3). The filter and sort join in T051.
- [x] T038 [US2] Add the line to src/features/insurance/InsurancePage.tsx from the summaries' `valueOverdue` and `reviewPeriods`, and make T036 pass.

---

## Phase 7: User Story 5 - The Same on the Accessories Page (Priority: P2)

- [x] T039 [P] [US5] In e2e/specs/accessories-browse.e2e.ts, add `describe("023 US5 - The Same on the Accessories Page")` per plan.md's Test Levels (the filter joins in T053).
- [x] T040 [US5] Check every Phase 2 to 4 Rust and Vitest test covers accessories as firearms (src-tauri/tests/review_dates_test.rs, src/features/accessories/AccessoryRecordPage.test.tsx, src/features/accessories/AccessoryForm.test.tsx, src/features/accessories/AccessoriesPage.test.tsx; T003, T010 to T012, T019, T021). Add any missing case to those files.

---

## Phase 8: User Story 6 - Dates Travel With the Spreadsheet (Priority: P3)

### Tests

- [x] T041 [P] [US6] In src-tauri/tests/import_export_test.rs and src-tauri/tests/export_test.rs, test every row of contracts/spreadsheet-format.md's import table, for both tables:
  - a `last_verified` given, and blank on a new record and on a replaced one;
  - a future day and a non-date reported with the column;
  - a workbook date cell;
  - a spreadsheet without either column;
  - export writing both columns in their places;
  - a round trip that leaves the dates unchanged (SC-006).
- [x] T042 [P] [US6] In src-tauri/tests/import_template_test.rs, test that the blank spreadsheet has both columns and their notes.
- [x] T043 [P] [US6] In e2e/specs/export-import.e2e.ts, add `describe("023 US6 - Dates Travel With the Spreadsheet")` per plan.md's Test Levels.

### Implementation

- [x] T044 [US6] Make T041 and T042 pass:
  - add `value_updated` (after `estimated_value`) and `last_verified` (after `acquisition_price`) to `FIREARM_COLUMNS` and `ACCESSORY_COLUMNS` and the row structs in src-tauri/src/services/spreadsheet.rs;
  - write them in export, and read them in import in src-tauri/src/commands/import_export.rs with 018's date reading;
  - add their notes in src-tauri/src/services/import_template.rs.

**Checkpoint (end of Phase A)**: everything but the filter, the sort and the list lines works. Run the whole gate on Linux (T057) before Phase B.

---

## Phase 9 (Phase B): After rebasing onto 021 and 022

**Purpose**: the Filter and Sort entries and the lists' lines (research.md §6).

- [x] T045 Rebase onto `origin/main` once spec 021 (PR #294) and spec 022 have merged. If either hasn't, append `paused` to the status file naming it, and wait. Renumber the step if 019's `0004_policy_documents` merged first (research.md §1). Run the whole gate.
- [x] T046 [P] [US2] In src-tauri/tests/list_firearms_test.rs and src-tauri/tests/list_accessories_test.rs, test `valueUpdated: "over"` and `lastVerified: "over"`:
  - each period;
  - undated records included;
  - records with no value left out of the value filter;
  - disposed records only with `includeDisposed`;
  - combined with the photo filter and a search.
- [x] T047 [P] [US2] In src-tauri/tests/collection_sort_test.rs, test `value_updated_on` and `verified_on` in both directions:
  - undated first going up and last going down;
  - no value last both ways for the value date;
  - 022's ties.
- [x] T048 [US2] Add the filter inputs and conditions to `list_firearms` and `list_accessories`, and the two `SortBy` entries to src-tauri/src/commands/list_sort.rs (research.md §6). Make T046 and T047 pass. Extend src-tauri/tests/performance_test.rs to every new choice at 10,000 records against 500 ms.
- [x] T049 [US2] In src/features/browse/FilterMenu.tsx, src/features/browse/SortMenu.tsx, src/features/browse/types.ts and the two list pages:
  - add the Filter groups (contracts/ui-review-dates.md §6), worded with `reviewWords`;
  - add the Sort choices, oldest first;
  - extend `filtersOn` and Reset all.

  Test them in src/features/browse/FilterMenu.test.tsx, src/features/browse/SortMenu.test.tsx and src/features/browse/CollectionPage.test.tsx (US2-4).
- [x] T050 [US2] Add the dates' lines to src/features/browse/BrowseList.tsx, src/features/browse/BrowseTiles.tsx and the Accessories page's list and tiles (contracts/ui-review-dates.md §5), after 022's sort line, with Vitest tests.
- [x] T051 [US2] In e2e/specs/browse-search.e2e.ts, add the filter and sort steps of US2-1 and US2-2 to `describe("023 US2 - …")` there, per plan.md's Test Levels.
- [x] T052 [US4] Add the Filter menu's words to T035's journey (US4-2).
- [x] T053 [US5] Add the Accessories filter to T039's journey (US5-2).
- [x] T054 [US2] In src-tauri/tests/export_test.rs and src/features/import-export/ExportDialog.test.tsx, test that "Current results" carries the new filters (US2-5, FR-015). Wire them wherever 021 passes its photo filter.

---

## Phase 10: Polish & Cross-Cutting Concerns

- [x] T055 [P] In src-tauri/examples/support/main_collection.rs and src-tauri/examples/human_seed.rs, seed:
  - records with value dates of several ages, an undated value, and verification dates of several ages and none;
  - non-default periods in the Shared collection (24 and 6 months);
  - both new columns filled in the import samples.

  Then run `human_seed_coverage_test`.
- [x] T056 [P] Update the documents:
  - docs/attack-surface.md per research.md §14;
  - docs/architecture/ (the new commands, `review_dates`, the selection);
  - the `_Amended by [spec 023](../023-value-and-audit-dates/spec.md): …_` notes in specs/001 (record fields, spreadsheet format, value summary), specs/003 (collection settings), specs/006 (accessory fields and columns), specs/015 (the blank spreadsheet), specs/020 (the line under its own) and, after T045, specs/021 (the Filter menu's groups) and specs/022 (the two sort choices and their order).
- [ ] T057 On Linux (the dev container), run the whole gate:
  - `npm run lint`;
  - the Rust format check and clippy (docs/development/lint.md);
  - `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf`;
  - `npm test`;
  - `npm run build && npm run test:e2e`;
  - the dependency and license audit.
- [ ] T058 Add the selection bar and the Reviews section to the walk in e2e/screenshots/screens.e2e.ts. Then, on Linux (the dev container), run `npm run build && npm run screenshots` and keep the after shots. Check the record pages' title block alignment by eye (SC-007).
- [ ] T059 [P] On macOS (the VM, under its lock, in the task's folder), run quickstart.md's automated checks and the screenshots. Check the title block alignment by eye.
- [ ] T060 [P] On Windows (the VM, under its lock, in the task's folder), run quickstart.md's automated checks and the screenshots. Check the title block alignment by eye.
- [ ] T061 Push the before and after shots to an evidence branch (docs/development/screenshots.md). Write the PR description's `## Screenshots` section, with before and after for:
  - the record pages;
  - the lists with the selection bar;
  - the Filter and Sort menus;
  - Database settings;
  - Insurance.
- [ ] T062 At pull request time, do plan.md's Close-out:
  - put `Closes #243` and `Closes #244` in the description;
  - check #16 is open, and comment there as plan.md says;
  - check #45 and #57 and leave them without a comment.

---

## Dependencies & Execution Order

- **Setup (T001)**: first, while the code is `origin/main`'s.
- **Foundational (T002 to T009)**: before every story. T004 before T005 to T008.
- **US1 (T010 to T018)**: after Foundational.
- **US3 (T019 to T030)**: after Foundational. T030 needs T017.
- **US4 (T031 to T035)**: after Foundational.
- **US2 part A (T036 to T038)**: after T008 and T033 (the summaries and the periods).
- **US5 (T039, T040)**: after US1 and US3.
- **US6 (T041 to T044)**: after Foundational.
- **Phase B (T045 to T054)**: after Phase A and after 021 and 022 merge.
- **Polish (T055 to T062)**: T055 and T056 any time after Foundational (T056's 021/022 notes after T045). T057 to T061 after Phase B. T062 at the pull request.

## Parallel Example

```bash
# Foundational tests first (different files):
Task: "T002 release_upgrade_test declared_change"
Task: "T003 review_dates_test save rules"
# Then, after T004 to T009, each story's tests in parallel:
Task: "T010/T011/T012/T013 US1"   Task: "T019/T020/T021/T022 US3"   Task: "T031/T032 US4"   Task: "T041/T042/T043 US6"
```

## Implementation Strategy

1. Take the before shots (T001).
2. **Foundational:** the step, the save rule, the summaries.
3. **US1 is the MVP:** the value date on the record page, Still current and the form.
4. **US3:** the selection and Mark verified, the owner's choice for #244.
5. **US4 and US2 part A:** the periods and the Insurance line, which depends on them.
6. **US5 and US6:** accessories checked throughout, and the spreadsheet.
7. **Phase B** after 021 and 022 merge: the Filter and Sort entries and the lines.
8. **Polish:** the seed, the documents, the gate, and the screenshots on the three OSes.
