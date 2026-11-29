---

description: "Task list for spec 016, insurance policies through the spreadsheet"
---

# Tasks: Insurance Policies Through the Spreadsheet

**Input**: Design documents from `/specs/016-policy-import-export/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (spreadsheet-format.md, tauri-commands.md, ui.md), quickstart.md

**Tests**: The constitution's Testing Standards principle is NON-NEGOTIABLE. Every user story includes its test tasks, written first and expected to fail, then made to pass by the implementation. Each test sits at the level plan.md's Test Levels gives it: its scenarios in Rust integration tests or Vitest, and in E2E only the story's journey.

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested on its own.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to (US1 to US4)
- **Citations:** in this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `016 FR-001`, `016 US1-2`, `016 T012`, `016 research.md §3`; `npm test` fails on a bare one.
- **Platforms:** work that must be built, tested or run on a specific platform gets one task per platform.
- **Commands:** every command runs in the Linux dev container through `scripts/dev-container.sh` unless the task names a VM.

---

## Phase 1: Setup

**Purpose**: Start from the current state of the code this feature shares with spec 015.

- [X] T001 Check the state of PR #284 (spec 015, the blank import spreadsheet) with `gh-axi pr view 284`. If it has merged, rebase `fm/hoplodex-054-policy-import-export` onto `origin/main` before any code change, and add T047 to this phase's work. If it hasn't, carry on, and recheck at T053.
- [X] T002 Run the baseline in the Linux dev container, in the background with a log: `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^(import_|export_|accessory_spreadsheet_|insurance_policy_|human_seed_coverage_)/)'` and `npx vitest run src/features/import-export/`. Record any failure before changing code.

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The policy table's shapes, recognition, writers and wire types that every story uses.

**⚠️ CRITICAL**: No user story work begins until this phase is complete.

- [X] T003 In src-tauri/src/services/spreadsheet.rs, add the policy table's shapes (data-model.md "Rust shapes"):
  - `POLICY_COLUMNS` = `record_id, name, policy_number, insurance_company, blanket_coverage_limit, effective_start_date, effective_end_date, company_contact, agent_name, agent_contact, notes`;
  - `PolicyExportRow` with `as_fields() -> [&str; 11]`;
  - `RawPolicyRow` with `from_cells`;
  - `TableKind::Policies` and `TableRows::Policies`;
  - `Rows::Policies` in `TableReader`, handled in `push_row`, `kind`, `finish` and `Rows::Discarded`.
- [X] T004 In src-tauri/src/services/spreadsheet.rs, make `recognise` follow the three-header table in contracts/spreadsheet-format.md "Recognising a table on import". The stop message becomes "{source}: this isn't a HoploDex firearm, accessory or policy table. Its header needs a firearm_type, a kind or a policy_number column." Add unit tests in the file's `tests` module for each row of that table (016 FR-007, US4-6).
- [X] T005 In src-tauri/src/services/spreadsheet.rs, add `write_policy_csv(out, rows)` (through `write_csv_table`, so cells are protected), and give `write_workbook` a fourth parameter `policies: Option<&[PolicyExportRow]>` that writes a "Policies" sheet after the others (016 FR-001, FR-014). Update every caller, including src-tauri/src/commands/import_export.rs.
- [X] T006 [P] In src-tauri/src/commands/insurance.rs, add `ops::create_policy_with_uid(conn, input, uid: Option<&str>)`. It runs the same `validate_insurance_policy_input`, `check_name_unique` and `check_blanket_overlap` and stores `uid` (or `record_id::generate()` when `None`). `create_policy` calls it with `None` (research.md §7). Add a test in src-tauri/tests/insurance_policy_test.rs that a policy created with a uid keeps it, and that the rules still refuse a duplicate name and an overlapping blanket policy.
- [X] T007 [P] In src-tauri/src/services/import_matching.rs, make `find_by_record_id` search `insurance_policies` too and return `RecordIdOwner { Record(RecordRef), Policy(i64) }` (research.md §6). Update its caller `matched_by_record_id` in src-tauri/src/commands/import_export.rs:
  - a policy's identifier on a firearm or accessory row is the row error "record_id: {uid} belongs to an insurance policy";
  - on a policy row, a firearm's or accessory's identifier is "record_id: {uid} belongs to a firearm" or "… an accessory".
- [X] T008 In src-tauri/src/commands/import_export.rs, change the wire shapes per contracts/tauri-commands.md:
  - `ImportTable::Policies` (heading "Policies"; `table_label` "policies");
  - `ImportConflict.existing_record: Option<RecordRef>` and a new `policy: Option<PolicyConflictLabel { name, insurance_company, policy_number }>`;
  - `ImportResult.imported_policy_count`;
  - `ExportScope.policy_count`;
  - `ExportResult.policy_spreadsheet_path: Option<PathBuf>` and `exported_policy_count`;
  - `ExportRecords.policy_ids`.

  Fill the new fields with `None`, empty or 0 for now, so the build passes. Update the tests that compare `existing_record` (src-tauri/tests/import_matching_test.rs, src-tauri/tests/nickname_test.rs) to `Some(…)`.
- [X] T009 [P] Mirror T008 in src/features/import-export/types.ts:
  - `ImportTable` adds `"policies"`;
  - `ImportConflict.existingRecord: RecordRef | null` and `policy`;
  - `ImportResult.importedPolicyCount`, `ExportScope.policyCount`, `ExportResult.policySpreadsheetPath` and `exportedPolicyCount`;
  - `ImportCollectionInput`'s comment says one to three files.

  Fix the TypeScript fixtures in src/features/import-export/*.test.tsx that build these shapes.
- [X] T010 Run `cargo clippy --all-targets`, `npm run lint` and the T002 test subsets, and fix what the shape changes break (the recognise message is asserted in src-tauri/tests/accessory_spreadsheet_test.rs and src-tauri/tests/import_reader_test.rs).

**Checkpoint**: The policy table can be written and recognised, and every shape exists. The user stories can begin.

---

## Phase 3: User Story 1 - Move a Collection With Its Policies (Priority: P1) 🎯 MVP

**Goal**: A whole-collection export holds every policy, and importing it into an empty database reproduces every policy and the coverage scheduled under it, in both formats.

**Independent Test**: Export a collection with blanket and schedule-only policies (current, expired, future, one named by nothing) and scheduled firearms and accessories. Import it into an empty database in each format and compare every policy, field, identifier and scheduled amount.

### Tests for User Story 1 (mandatory per constitution)

> Write these tests first, and make sure they fail before implementing.

- [X] T011 [P] [US1] Create src-tauri/tests/policy_spreadsheet_test.rs, with its `mod` line in src-tauri/tests/integration.rs, using src-tauri/tests/sheets/ and support/ as accessory_spreadsheet_test.rs does. It covers:
  - **016 US1-1:** a "Policies" sheet with one row per policy, every field, blank limit for schedule-only;
  - **016 US1-2:** `{base}-policies.csv`, named in `ExportResult.policy_spreadsheet_path`;
  - **016 US1-3 and SC-001:** a round trip into an empty database in XLSX and in CSV (three files) reproduces every policy field and `uid`, and every firearm's and accessory's policy and `scheduled_coverage_amount`, with mounts and disposed records included;
  - **016 US1-4:** no policy table and no policy file when there is no policy, and no leftover reserved file;
  - **016 US1-5:** a policy table alone adds policies and no firearm or accessory;
  - **016 US1-6:** a spreadsheet without a policy table imports as before into a database that has its policies;
  - **016 FR-014:** a policy cell starting with `=` round-trips through CSV exactly.
- [X] T012 [P] [US1] In src-tauri/tests/export_test.rs, assert the exact header row of the policy table (`POLICY_COLUMNS`) beside the other two (contracts/spreadsheet-format.md "Column layout check").
- [X] T013 [P] [US1] In src/features/import-export/ImportDialog.test.tsx, test:
  - a third file can be chosen and a fourth is refused with "An import takes at most three files: one of firearms, one of accessories and one of insurance policies. Nothing was added.";
  - the hints and description of contracts/ui.md §2;
  - the screen-reader summary counts policies.

  In src/features/import-export/ExportDialog.test.tsx, test the result's headline with policies and the "Policies" path (contracts/ui.md §1, 016 FR-006).
- [X] T014 [P] [US1] Add `describe("016 US1 - Move a Collection With Its Policies")` to e2e/specs/export-import.e2e.ts:
  1. In a new database, create a blanket and a schedule-only policy, and a firearm scheduled under the schedule-only one.
  2. Export as CSV.
  3. Create a second database and import the files.
  4. Check the Insurance page lists both policies, and the firearm's record page shows its coverage.

  Extend e2e/support/importExport.ts only if a helper is missing.

### Implementation for User Story 1

- [X] T015 [US1] In src-tauri/src/commands/import_export.rs, `ops::export_records` sets `policy_ids` to every policy for `"all"`. In `export_rows`, load the policies by id and build a `PolicyExportRow` for each (amounts with `dollars_to_string`, blank for absent optional fields). Write them with `write_policy_csv` or as the workbook's "Policies" sheet, only when there is at least one. Set `exported_policy_count` and `policy_spreadsheet_path` (016 FR-001, FR-002).
- [X] T016 [US1] In src-tauri/src/commands/import_export.rs, make `ExportFiles::reserve` reserve each sibling CSV file the export needs (`-accessories` when it has an accessory, `-policies` when it has a policy) in one loop, exclusively. A name is free only when all of its files are, and an unused reserved file is removed afterwards (research.md §4). Remove `discard_accessory_csv`'s special case in favour of the loop's.
- [X] T017 [US1] In src-tauri/src/commands/import_export.rs:
  - `check_files` accepts up to three files ("Pick at most one firearm table, one accessory table and one policy table: at most three files.");
  - `collect_tables` returns the policy table too, with the same-table message "{a} and {b} both hold insurance policies. Pick at most one firearm table, one accessory table and one policy table." (and that wording for the other two).
- [X] T018 [US1] In src-tauri/src/commands/import_export.rs, add `import_policy_row(conn, raw: &RawPolicyRow, seen)`. It:
  - parses the row into `InsurancePolicyInput`: required text `""` when blank, `blanket_coverage_limit` through `parse_whole_dollars`, dates through `parse_import_date` (018 FR-001);
  - creates the policy with `insurance::ops::create_policy_with_uid`, mapping `VALIDATION_ERROR` to a row error through `row_message`.

  In `import_collection_stoppable`, import the policy rows before the firearm and accessory rows, counting them in progress and in `imported_count` and `imported_policy_count` (`Run::land` with `ImportTable::Policies`). Each row's outcome goes into `PolicyNames` (research.md §5).
- [X] T019 [US1] In src-tauri/src/commands/import_export.rs, replace the two `POLICY_LOOKUP_SQL` lookups in `parse_row` and `parse_accessory_row` with one `policy_for_row(conn, names: &PolicyNames, name, noun)`. It looks in `PolicyNames` first, then the database, and a miss is "Unknown insurance policy: {name}" as today (016 FR-011). Pass `PolicyNames` through `import_firearm_row` and `import_accessory_row`.
- [X] T020 [P] [US1] In src/features/import-export/ImportDialog.tsx:
  - `MAX_IMPORT_FILES = 3`, with `TOO_MANY_FILES`, the description and the two hints from contracts/ui.md §2;
  - `TABLE_NAMES.policies = "Policies"`;
  - the screen-reader summary names policies ("Imported 2 firearms and 3 insurance policies.").
- [X] T021 [P] [US1] In src/features/import-export/ExportDialog.tsx, the result's headline counts policies when `exportedPolicyCount > 0`, and the paths list adds "Policies" for `policySpreadsheetPath`, labelling the first file "Firearms" whenever another file is listed (contracts/ui.md §1).

**Checkpoint**: A whole collection round-trips with its policies, in both formats.

---

## Phase 4: User Story 2 - Bring Edited Policies Back (Priority: P2)

**Goal**: A policy row that matches an existing policy, by record ID and then by name, is a decision to keep or replace it. The firearms that name it are scheduled under it.

**Independent Test**: Re-import an export into its source database with each choice for its policy rows, with and without record IDs, and with names changed. Check the policies and their scheduled records after each.

### Tests for User Story 2 (mandatory per constitution)

- [X] T022 [P] [US2] In src-tauri/tests/policy_spreadsheet_test.rs, test:
  - **016 US2-1, US2-2:** a match by `record_id`, and by name in other case and spaces when the row has no ID or an unknown one, with the conflict's `table`, `policy` label, `existing_record: None` and `duplicate_allowed: false`;
  - **016 US2-3:** keep leaves the policy unchanged; replace changes every field, keeps `uid`, and keeps its scheduled records under it;
  - **016 US2-4:** a replace that takes another policy's name, or overlaps another blanket policy, is unresolved with the form's message and stays open;
  - **016 US2-5 and the renamed-policy Edge Case:** firearm and accessory rows naming the row's (new) name are scheduled under the matched policy, whatever is decided;
  - **016 US2-6:** `duplicate`, given explicitly or as `apply_to_remaining`, is refused with "A policy is kept or replaced, never added as new." and stays open;
  - the record ID and name-match Edge Cases;
  - **016 SC-002:** re-importing an export with keep for every row changes nothing;
  - a policy changed since the file was read is refused, as for firearms.
- [X] T023 [P] [US2] In src/features/import-export/ImportDialog.test.tsx (contracts/ui.md §3), test:
  - a policy conflict shows its name with "{insurer} · {policy number}" under it, and only "Keep existing" and "Replace existing";
  - decide-all "Add as new" leaves it undecided;
  - the heading's nouns, the column heading, and the conflicts note's policy sentence;
  - the Replace confirmation's title counts policies, and it drops "Their photos and documents are kept." when only policies are replaced.
- [X] T024 [P] [US2] Add `describe("016 US2 - Bring Edited Policies Back")` to e2e/specs/export-import.e2e.ts:
  1. Export a database with a policy.
  2. Edit the policy row's `agent_contact` in the CSV.
  3. Import it back.
  4. Check the policy row offers two choices.
  5. Replace it and check the Insurance page shows the new contact.

### Implementation for User Story 2

- [X] T025 [US2] In src-tauri/src/commands/import_export.rs, add the conflict shapes (research.md §8):
  - `Target { Record(RecordRef), Policy(i64) }` for `PendingConflict.existing`, `Landed::Created` and `Landed::Conflict`;
  - `PendingInput::Policy(Box<InsurancePolicyInput>)`, with `disposition()` returning `None` for it;
  - `record_uid` reading `insurance_policies.uid` for `Target::Policy`.

  `Run::land` puts only `Target::Record` in `outcomes` and fills `ImportConflict.existing_record` and `policy`. `list_mounted` skips policy conflicts.
- [X] T026 [US2] In src-tauri/src/commands/import_export.rs, make `import_policy_row` match before creating (016 FR-009):
  - by `matched_by_record_id` for a policy, else by `POLICY_LOOKUP_SQL` on the row's name;
  - a match lands as a conflict with `duplicate_allowed: false`, and the matched id goes into `PolicyNames`.
- [X] T027 [US2] In `resolve_import_conflicts_stoppable` in src-tauri/src/commands/import_export.rs, add the policy arm (016 FR-010):
  - `overwrite` calls `insurance::ops::update_policy`, and a `VALIDATION_ERROR` goes to `unresolved` and stays open;
  - `duplicate` is refused into `unresolved` with "A policy is kept or replaced, never added as new." and stays open;
  - `withMounted` is ignored.
- [X] T028 [US2] In src/features/import-export/ImportDialog.tsx (contracts/ui.md §3):
  - `conflictName` and the line under it for a policy row: its `policy.name`, then "{insuranceCompany} · {policyNumber}";
  - the conflicts heading's nouns and column heading, with policies counted beside `rowCounts` without changing the shared `RecordCounts` in src/features/mounts/recordCounts.ts;
  - the conflicts note's policy sentences, only when a policy row is a conflict;
  - the Replace confirmation's title and description.

**Checkpoint**: An export brought back into its source database asks about its policies and applies each choice.

---

## Phase 5: User Story 3 - Know What Leaves the Database (Priority: P3)

**Goal**: The Export dialog counts the policies the chosen scope exports, and names policy numbers and contacts when it exports any. A filtered export takes the policies its rows name plus the blanket policies.

**Independent Test**: Open the Export dialog for collections with and without policies, for the whole collection and a filtered result, and check the counts and the note.

### Tests for User Story 3 (mandatory per constitution)

- [X] T029 [P] [US3] In src-tauri/tests/policy_spreadsheet_test.rs, test:
  - **016 US3-2:** `get_export_scope` counts every policy for `"all"`;
  - **016 US3-3, FR-003:** for `"filtered"`, it counts the policies the matched firearms and their mounted records name, plus every blanket policy (expired and future ones included), and no schedule-only policy that none of them names;
  - the filtered export writes exactly those policies.

  In src-tauri/src/services/consent.rs's tests, check that `NetworkExport`'s record count, as `confirm_export_folder` builds it, includes policies.
- [X] T030 [P] [US3] In src/features/import-export/ExportDialog.test.tsx, test (016 FR-005):
  - **016 US3-1, SC-004:** the note's sentence "Insurance policies go too, with their policy numbers and the company's and agent's contacts." appears when the chosen scope's `policyCount > 0` or the scope couldn't be read, and not otherwise;
  - the counts "49 firearms, 24 accessories and 5 insurance policies" ("1 insurance policy");
  - "Entire collection"'s description, and the filtered note (contracts/ui.md §1).
- [X] T031 [P] [US3] Add `describe("016 US3 - Know What Leaves the Database")` to e2e/specs/export-import.e2e.ts:
  1. In a database with a blanket policy, a schedule-only policy and firearms, open Export with a search active.
  2. Check both cards' counts include policies, and the note names policy numbers and contacts.
  3. In a database with no policy, check the note doesn't.

### Implementation for User Story 3

- [X] T032 [US3] In src-tauri/src/commands/import_export.rs:
  - `ops::export_records` for `"filtered"` sets `policy_ids` with research.md §3's query (named by the exported firearms and accessories, or blanket);
  - `get_export_scope` sets `policy_count`;
  - `confirm_export_folder` counts `firearm_count + accessory_count + policy_count`.

  Update the comment on `NetworkExport.records` in src-tauri/src/services/consent.rs.
- [X] T033 [US3] In src/features/import-export/ExportDialog.tsx (016 FR-005; contracts/ui.md §1):
  - `scopeCounts` names three counts;
  - "Entire collection"'s description: "Every firearm, accessory and insurance policy, including disposed ones.";
  - the filtered note: "Includes everything mounted on these firearms, the insurance policies they're scheduled under, and the blanket policies.";
  - the privacy note's own sentence, gated as T030 says.

**Checkpoint**: The Export dialog tells the user what leaves the database, policies included.

---

## Phase 6: User Story 4 - Bad Policy Rows Fail Cleanly (Priority: P4)

**Goal**: Every bad policy row is a row error naming its table, row, column and reason, nothing else is harmed, and the firearm and accessory rows that named a failed policy fail too.

**Independent Test**: Import policy tables with each row error, alone and with firearm and accessory rows that name the failed policies, and check the report and the database.

### Tests for User Story 4 (mandatory per constitution)

- [X] T034 [P] [US4] In src-tauri/tests/policy_spreadsheet_test.rs, test (016 FR-008):
  - **016 US4-1:** each rule, one row each, with its column-prefixed message and no policy created: blank `name`, `policy_number`, `insurance_company`; end date not after start; a date that is no date or could be two (018 FR-001); a limit that is negative, has cents or isn't an amount; text over the form's maxima;
  - **016 US4-2:** two overlapping blanket rows (the first lands, the second's error names it) and a blanket row overlapping a database policy;
  - **016 US4-3:** a malformed `record_id`, one reused across tables, and one belonging to a firearm or accessory;
  - **016 US4-4, FR-012:** a firearm row and an accessory row naming a failed policy row fail with "insurance_policy_name: {name} wasn't imported (Policies, row {n}), so this firearm wasn't either." ("this accessory"), even when an older database policy has that name;
  - **016 US4-5:** an unknown name is "Unknown insurance policy: {name}";
  - **016 US4-6:** a header with `policy_number` and `firearm_type` (or `kind`) stops the import;
  - a failed row followed by a row with the same name that lands: the firearm naming it is scheduled under the policy that landed;
  - **016 SC-003:** the database's policies are unchanged after an import of only failing policy rows.
- [X] T035 [P] [US4] In src/features/import-export/ImportDialog.test.tsx, test that row errors and unresolved decisions on policy rows read "Policies, row N" (016 FR-013).
- [X] T036 [P] [US4] Add `describe("016 US4 - Bad Policy Rows Fail Cleanly")` to e2e/specs/export-import.e2e.ts:
  1. Import a policy CSV with a row missing its policy number and a blanket row overlapping the first, together with a firearm CSV naming the failed policy.
  2. Check the report lists both "Policies, row N" errors and the firearm row's error naming the policy row.
  3. Check the Insurance page holds only the policy that landed.

### Implementation for User Story 4

- [X] T037 [US4] In src-tauri/src/commands/import_export.rs:
  - a failed policy row records `PolicyOutcome::Failed(row)` under its name in `PolicyNames` (a blank name records nothing; a `Policy(id)` entry is never replaced, and a `Failed` entry is replaced by a later row with that name that lands);
  - `policy_for_row` turns `Failed(n)` into "insurance_policy_name: {name} wasn't imported (Policies, row {n}), so this firearm wasn't either." with `noun` "firearm" or "accessory" (016 FR-012).
- [X] T038 [US4] Check that every `InsurancePolicyInput` field error from `validate_insurance_policy_input`, `check_name_unique` and `check_blanket_overlap` reaches the row as its spreadsheet column. `sheet_column` turns camel case into snake case, so no new mapping should be needed. Add one to `sheet_column` in src-tauri/src/commands/import_export.rs only if a test in T034 shows a field named otherwise.

**Checkpoint**: All four stories work on their own.

---

## Phase 7: Seed, samples and screenshots

**Purpose**: Keep the human-testing seed in step with the spreadsheet (CLAUDE.md), and show the new states in the screenshot walk.

- [X] T039 In src-tauri/examples/human_seed.rs, `write_import_samples` writes:
  - `import-policies.csv`, a policy table that fills every `POLICY_COLUMNS` column across its rows: a new blanket policy, a schedule-only one, a row matching the seeded "Collector Schedule" by name, and a row missing its policy number;
  - `import-policies-firearms.csv`, a firearm table with one row scheduled under the new schedule-only policy and one naming the failed row's policy.

  Comment each row with what the report shows for it, as the accessory samples do.
- [X] T040 In src-tauri/tests/human_seed_coverage_test.rs, include `POLICY_COLUMNS` in `the_import_samples_use_every_spreadsheet_column`. Add a test that the policy samples do what their comments say: one conflict on "Collector Schedule", one "Policies" row error, and the firearm row naming it failing.
- [X] T041 In e2e/screenshots/screens.e2e.ts, add one shot of the import report for `import-policies.csv` with `import-policies-firearms.csv`, in both themes, as the walk's other import reports are shot (contracts/ui.md §4). Check the existing `13-export` and `63-export-accessories-disclosure` shots show the policy count and sentence.

---

## Phase 8: Docs and surface

- [X] T042 Update docs/attack-surface.md's `import-export` entry per plan.md's Constitution Check (016 FR-015: no new path, command or network access):
  - **Code** gains `src-tauri/src/commands/insurance.rs` (`ops::create_policy_with_uid`, `ops::update_policy`);
  - **Ask** gains: can a policy row get past the policy form's rules (name uniqueness, blanket overlap, text and amount bounds), and can a `record_id` overwrite a record of another kind (policies included);
  - the export **Ask** names policy numbers and contacts among what leaves the database;
  - **Since** gains "policies 016".

  `npm test` runs its check.
- [X] T043 [P] Update docs/architecture/models-and-services.md's spreadsheet paragraph: three tables, recognised by `firearm_type`, `kind` or `policy_number`; up to three files; policies imported first through `insurance::ops`.
- [X] T044 [P] Add one-line `_Amended by [spec 016](../016-policy-import-export/…)_` notes, saying what is true now, beside:
  - specs/001-firearms-inventory/spec.md FR-018, FR-019, FR-020 and FR-026;
  - specs/006-accessory-links/spec.md FR-020, FR-021, FR-022 and SC-002;
  - specs/006-accessory-links/contracts/spreadsheet-format.md "Two tables" and "Recognising a table on import";
  - specs/006-accessory-links/contracts/ui-accessories.md §11;
  - specs/009-upgrade-readiness/spec.md FR-003.
- [X] T045 [P] Check README.md, docs/architecture/frontend.md, docs/development/ and CLAUDE.md for statements that export or import has two tables or two files, or that policies must be entered before an import, and correct them in place (they are current docs, not records).
- [X] T046 Run `npm test` (citations, attack surface), and check that every new code comment and test name cites `016 …` correctly, and that each cited text says what the code does.
- [X] T047 Only if PR #284 (spec 015) has merged (T001, T053): add the policy table to the blank spreadsheet in src-tauri/src/services/import_template.rs (`columns`, `TABLES`, `note`), with the notes and the changed `insurance_policy_name` note in contracts/spreadsheet-format.md "Blank spreadsheet". Add its tests in src-tauri/tests/import_template_test.rs, and an `_Amended by spec 016_` note in specs/015-blank-import-spreadsheet/.

---

## Phase 9: Validation on every environment

- [X] T048 In the Linux dev container, in the background with logs: format check, `cargo clippy --all-targets -- -D warnings`, `npm run lint`, `npm test`, the Rust tests (`--features test-kdf`), and `npm run audit`.
- [X] T049 In the Linux dev container: `npm run build`, then the E2E suite (all specs), then `npm run screenshots`. Capture window-only before and after screenshots of the Export dialog, the import report with a policy conflict, and the Import dialog's hint.
- [X] T050 On the macOS VM (take the VM lock, work in the task's folder on the external volume, release the lock after): the Rust tests and `npm run build` with the E2E suite. Take window-only screenshots of the Export dialog and the policy import report. Remove the app's settings folder before releasing the lock if the app was launched outside the sandbox.
- [X] T051 On the Windows VM (take the VM lock, work in the task's folder, release the lock after): the Rust tests and `npm run build` with the E2E suite. Take window-only screenshots of the Export dialog and the policy import report. Remove the app's settings folder before releasing the lock if the app was launched outside the sandbox.
- [X] T052 Check SC-005 with `performance_test` and `import_largest_test` in release (docs/development/testing.md), with 100 policies added to the largest import's fixture if it has none. Report every test that failed and then passed on a rerun, with its environment, the observed error and the number of runs, and every skip, as they happen.

---

## Phase 10: Close-out (at pull request time)

- [X] T053 Recheck PR #284. If it has merged since T001, rebase onto `origin/main`, do T047, and rerun T048 and T049. If it is still open, note in the report that 015 must add the policy table on its rebase (contracts/spreadsheet-format.md "Blank spreadsheet").
- [ ] T054 Run `/ai-security-review pr` on the final head and upload its findings. Its three lines are the PR's `## Security review` section.
- [X] T055 Push the before and after screenshots to an evidence branch and add a `## Screenshots` section linking them.
- [ ] T056 Write the PR title and description by hand. Include:
  - `Closes #54` on its own line near the top;
  - what changed for the user;
  - the persistence note (no schema change; every policy write through `insurance::ops`);
  - the performance note (SC-005);
  - the environments run and anything not run.

  Check the text for private information. After the PR opens, check that `gh pr view <n> --json closingIssuesReferences` lists #54.
- [ ] T057 For each issue in plan.md's "Close-out (at pull request time)", check its state with `gh issue view <n> --json state`. Post the planned comment on #118 only if it is still open; never on a closed issue.

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: after Setup. It blocks every story.
- **US1 (Phase 3)**: after Foundational. It builds `import_policy_row`, `PolicyNames` and `policy_for_row`, which US2 and US4 extend.
- **US2 (Phase 4)**: after US1's T018 and T019. Its matching goes inside `import_policy_row`.
- **US3 (Phase 5)**: after Foundational. It doesn't depend on US1's import side, only on T015 for the export rows.
- **US4 (Phase 6)**: after US1's T018 and T019.
- **Seed and screenshots (Phase 7)**: after US1, US2 and US4 (the samples show conflicts and failures).
- **Docs (Phase 8)**: after the stories. T047 depends on T001 or T053.
- **Validation (Phase 9)** and **Close-out (Phase 10)**: last.

### Within Each User Story

- Tests are written first and fail.
- Rust before the dialogs that show it.
- `import_export.rs` tasks touch one file, so they run in order, never in parallel with each other.

### Parallel Opportunities

- T006, T007 and T009 (different files) can run beside T003 to T005.
- In each story, its Rust test file task, its Vitest task and its E2E task can be written in parallel.
- The frontend tasks (T020, T021, T028, T033) run beside the `import_export.rs` tasks of the same story.
- T043, T044 and T045 run in parallel.

---

## Parallel Example: User Story 1

```bash
Task: "T011 policy_spreadsheet_test.rs US1-1 to US1-6"
Task: "T012 export_test.rs policy header row"
Task: "T013 ImportDialog/ExportDialog Vitest for three files and the result"
Task: "T014 E2E 016 US1 in export-import.e2e.ts"
# then
Task: "T020 ImportDialog.tsx three files"   # beside T015–T019 in import_export.rs
Task: "T021 ExportDialog.tsx result"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 and Phase 2.
2. Phase 3 (US1): a whole collection round-trips with its policies.
3. Stop and validate: T011's round trip passes in both formats.

### Incremental Delivery

US1 (round trip), then US2 (re-import decisions), then US3 (disclosure for filtered scopes), then US4 (failures). Each story keeps the earlier ones' tests passing. All four ship in one pull request, since the spec ships with its implementation.

---

## Notes

- `import_export.rs` is shared with spec 015 (PR #284). Keep changes inside the functions named, so a rebase stays mechanical.
- Commit after each phase or logical group, on `fm/hoplodex-054-policy-import-export`.
- Policies get no documents (FR-004): no task touches documents.
