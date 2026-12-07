---

description: "Task list for feature 038, Import Links"
---

# Tasks: Import Links

**Input**: Design documents from `specs/038-import-links/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The project constitution's Testing Standards principle is NON-NEGOTIABLE: every user story includes its test tasks (written first, expected to fail, then implementation makes them pass), each at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them as `038 FR-001`, `038 US1-2`, `038 research.md §3`; `npm test` fails on a bare one
- Work that must be built, tested or run on a specific platform gets one task per platform

---

## Phase 1: Setup

No setup: no new dependency, file layout or test program (the tests join existing files).

---

## Phase 2: Foundational (Blocking Prerequisites)

- [x] T001 In `src-tauri/src/services/spreadsheet.rs`, add `pub const IMPORT_ONLY_COLUMNS: &[&str] = &["label"];` beside `EXPORT_ONLY_COLUMNS` (doc comment 038 FR-001, research.md §5); give `HeaderMap::new` a parameter for the extra names it reads and keep them after `columns` in its `columns` list (a `Vec`), used for the firearm and accessory tables only (the other two pass none); add `pub label: Option<String>` (038 FR-001) to `RawImportRow` and `RawAccessoryRow` and `label: take("label")` to both `from_cells`

---

## Phase 3: User Story 1 - Mount a new accessory on a new firearm with a word (Priority: P1) MVP

**Goal**: a firearm row's label and an accessory's `mounted_on` make the mount, with no `record_id`.

- [x] T002 [P] [US1] In `src-tauri/tests/accessory_spreadsheet_test.rs` (and its `sheets` helpers if they list columns), tests citing `038 US1-1` to `038 US1-7`: a labelled firearm and an accessory naming it import mounted with no warning; the rows in the other order and the firearm table in another order; `RUGER ` against `ruger`; a firearm mounted on an accessory's label and an accessory on another's; three accessories on one firearm; a workbook and a CSV file picked together with the label on one and the reference on the other; no `label` anywhere in `dump`, in the export's headers, or in the database
- [x] T003 In `src-tauri/src/commands/import_export.rs`, add the `Outcomes` struct (`by_uid: HashMap<String, RecordRef>` and `labels: HashMap<String, Vec<LabelRow>>`, research.md §4) in place of the bare `outcomes` map in `Run`, `ImportSession`, `resolve_mounts`, `mount_saved_rows` and `resolve_import_conflicts_stoppable`; add `LabelRow { table, row, record: Option<RecordRef> }`, `label_key` (trim, `to_ascii_lowercase`; research.md §3) and `Run::note_label(table, row, label, &result)` called before `land` for each firearm and accessory row (a failed row is `None`; a `Fatal` is ignored)
- [x] T004 In `resolve_mounts`, branch after `record_id::parse`: a cell that isn't an ID is looked up in `outcomes.labels`; one row with a record continues with that record as the host and `cell` in place of the identifier in later messages; no row, a failed row, or several rows is the warning of contracts/tauri-commands.md and the record stays unmounted (spec FR-005 to FR-008)

**Checkpoint**: T002's tests pass.

---

## Phase 4: User Story 2 - A link that can't be made warns (Priority: P1)

- [x] T005 [P] [US2] In `src-tauri/tests/accessory_spreadsheet_test.rs`, tests citing `038 US2-1` to `038 US2-6`: `rifel` names no row; the labelled firearm row fails (a missing model) so the accessory is unmounted and the warning names that row; two rows (one per table, then both firearms) with the label name the first two; a disposed host, a disposed accessory, a loop (an accessory naming its own label) and a 17-deep chain by label; a labelled row that matched an existing firearm with skip, overwrite and duplicate; a conflict row whose own `mounted_on` is a label, resolved as overwrite and as duplicate. Update the existing "not-a-uid" expectation to the new wording (contracts/tauri-commands.md)
- [x] T006 [US2] Make T005 pass: the messages of contracts/tauri-commands.md in `resolve_mounts`; the conflicts' labels travel in `ImportSession` (T003); the existing "not a record ID" text is removed

---

## Phase 5: User Story 3 - Record IDs and old sheets keep working (Priority: P1)

- [x] T007 [P] [US3] In `src-tauri/tests/accessory_spreadsheet_test.rs`, tests citing `038 US3-1` to `038 US3-4`: a `mounted_on` UUID from this import's rows and from the collection still mounts; a firearm labelled with an ID-shaped text is reached only by the ID reading (a label typed as that text finds nothing when no record has the ID, and the warning says no firearm or accessory has the ID); a sheet with no `label` column imports as before; an export has no `label` and round-trips (the existing round-trip tests pass unchanged)

---

## Phase 6: User Story 4 - The blank spreadsheet shows the way (Priority: P2)

- [x] T008 [P] [US4] In `src-tauri/src/services/import_template.rs`' tests, update `the_template_has_every_column_but_the_export_only_ones_in_order` for the import-only column last (038 FR-015), add a test that every table but the two has no `label`, and extend `the_notes_name_the_lists_they_are_given` or add one: the `label` note exists and says it isn't saved; the Firearms `record_id` note and both `mounted_on` notes name a label and none contains "made-up" (038 US4-2, US4-3); `import_reads_every_column_of_the_template` keeps passing with `label`
- [x] T009 [US4] In `import_template.rs`, `columns()` appends `IMPORT_ONLY_COLUMNS` for the firearm and accessory tables; the notes of contracts/spreadsheet-format.md ("label", Firearms `record_id`, both `mounted_on`)

---

## Phase 7: End-to-End Journey

- [x] T010 In `e2e/specs/export-import.e2e.ts`, `describe("038 US1 - Mount a new accessory on a new firearm with a word")` sharing `openDatabase` with 015 US2: save the CSV template, fill a firearm row with `label` and an accessory with `mounted_on` of the same word and no `record_id`, import, expect 2 added, 0 failed and "1 accessory mounted"; then an accessory naming a word no row has imports with a warning in the report. Read 015 US2's helpers (`templateLine`, `importBoth`) first and reuse them

---

## Phase 8: Polish & Cross-Cutting Concerns

- [x] T011 [P] In `src-tauri/examples/human_seed.rs`, an import sample with labels on both tables (a rifle and a case that hold two accessories each, one accessory naming a missing label, one a label two rows share), and in `src-tauri/tests/human_seed_coverage_test.rs` take `label` as a known header and require it filled (038 FR-017)
- [x] T012 [P] `_Amended by_ notes (CLAUDE.md, one italic line each, linking to `specs/038-import-links/`): 006's `contracts/spreadsheet-format.md` ("Record ID" and "Mounted on"), 006's `contracts/tauri-commands.md` ("Mount warnings"), 006's `research.md` §18, 015's `spec.md` (the Clarification about linking), 015's `contracts/spreadsheet-format.md` ("Columns" and the notes table)
- [x] T013 [P] Check `docs/architecture/` and `docs/development/human-testing.md` for the import description or sample list, and update what names the way an accessory is linked or lists the import samples
- [x] T014 Confirm `docs/attack-surface.md` is unchanged (research.md §7); `npm test` runs its check and the citation check
- [x] T015 On Linux, in the dev container: `npm test`, lint, format check, `cargo nextest` (lib and integration), the dependency and license audit, `npm run build` then the E2E file of T010
- [ ] T016 On macOS, on the macOS VM: the Rust tests and the E2E file of T010
- [ ] T017 On Windows, on the Windows VM: the Rust tests and the E2E file of T010
- [x] T018 Run quickstart.md's automated checks; record that its manual check M1 is for a release
- [ ] T019 Close-out at pull request time (plan.md "Close-out"): `Closes #285` in the description, checked in `closingIssuesReferences`; add the issue's `has spec` label

---

## Dependencies & Execution Order

- T001 first (the column is read); T003 before T004.
- US1 (T002 to T004) is the MVP; US2's T006 extends T004's branch.
- US3 (T007) passes with US1 and US2 done.
- US4 (T008, T009) needs T001 only and is independent of US1 to US3.
- E2E (T010) after US1 and US4 (it fills the template); polish last, T015 to T017 before the pull request.

## Implementation Strategy

1. US1 alone answers the issue's main need and is the MVP.
2. US2 and US3 pin the failure cases and the old forms; US4 makes the column findable.
