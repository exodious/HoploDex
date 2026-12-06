# Tasks: Bulk Edit the Selected Records

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

Tests are required (constitution II): write each story's tests first and see them fail. Run everything through `scripts/dev-container.sh` unless a task names another OS. FR-011 to FR-013 wait on the owner's answer: T022, T023 and T024 are their tasks, and the rest don't depend on them.

## Phase 1: Setup

- [ ] T001 Before the PR, merge `origin/main` if it moved (never rebase) and re-read research.md §1 against `commands/firearms.rs` and `commands/accessories.rs` as merged, since specs 033, 034 and 036 are in flight.

## Phase 2: Foundational (blocks every story)

- [ ] T002 Split the checks out of `update_firearm_excusing` into `check_firearm_save` in `src-tauri/src/commands/firearms.rs` (input validation against the stored record, type-applies, action allowed, registration class, identity uniqueness, storage location), and out of `update_accessory_excusing` into `check_accessory_save` in `commands/accessories.rs`; each update calls it first, unchanged in behavior. The existing firearm, accessory and identity tests are the regression.
- [ ] T003 Add `src-tauri/src/commands/bulk_edit.rs` with the input, preview, output and restore types of contracts/tauri-commands.md and `ops::{classify, preview_bulk_edit, apply_bulk_edit, restore_bulk_edit}` per research.md §1 to §5 (a closed `FieldChange` enum; 1 to `review::MAX_RECORDS` records; each field at most once; every record checked to exist; no value in any log line); register the three commands in `commands/mod.rs`, `commands_list.rs` and `main.rs`.

## Phase 3: US1 - Set the same details on many records at once (P1)

**Independent test**: select several firearms, set Condition and Acquired from, apply, check a record, Undo.

- [ ] T004 [US1] Write `src-tauri/tests/bulk_edit_test.rs` (and list it in `tests/integration.rs`) for 035 US1-1 to US1-6 on real databases: every field of FR-003 set on firearms and on accessories, a clear with "Not recorded", a required field refused, nothing outside the ticked fields changed, `updated_at` set only on changed records, Undo restoring set and cleared values, a missing record `NOT_FOUND` with nothing changed, 0 and 50,001 records refused.
- [ ] T005 [P] [US1] Add `src/features/bulkEdit/{types.ts,bulkEditService.ts,words.ts}` (the three commands through `scope.invoke`, the result and count wording of contracts/ui.md) with `bulkEditService.test.ts`.
- [ ] T006 [US1] Add `src/features/bulkEdit/BulkEditDialog.tsx` per contracts/ui.md with its field table (one row per field, keyed by kind; the form's controls, lists and snapping), the debounced preview of research.md §10, and `BulkEditDialog.test.tsx` for US1-1, US1-2 and US1-6: starts unticked, ticking enables a control, Apply names the count and stays disabled until valid, Enter applies, a required field has no "Not recorded".
- [ ] T007 [US1] Add **Edit…**, its result line and Undo to `src/features/browse/SelectionBar.tsx` (focus to Undo after, #315) with the additions to `SelectionBar.test.tsx` and `CollectionPage.test.tsx` for US1-3 to US1-5 on both pages.
- [ ] T008 [US1] Add `describe("035 US1 - Set the Same Details on Many Records at Once")` to `e2e/specs/browse-search.e2e.ts` per plan.md's Test Levels.

## Phase 4: US2 - Know what an edit will do before it does it (P1)

**Independent test**: select active, disposed and already-matching records, tick a field, and check the counts and the result.

- [ ] T009 [US2] Extend `bulk_edit_test.rs` for US2-1 to US2-5: disposed left out, already-matching unchanged, clears counted, the preview's counts equal the apply's, nothing written by the preview, no changing record is a `VALIDATION_ERROR` with nothing written, and an injected failure partway rolls every record back.
- [ ] T010 [US2] Show the count line, "Counting…", the per-field not-applicable and clearing lines and a disabled Apply when nothing changes in `BulkEditDialog.tsx`, with its tests for US2-1 to US2-4.
- [ ] T011 [US2] Extend the T008 journey with a disposed record and an unchanged one, and check the counts line and the result line.

## Phase 5: US3 - Correct what a group of records are (P2)

**Independent test**: select several firearms, set Type, Action, Barrel length, Capacity, Cartridge and Caliber, and check each record and what is left out.

- [ ] T012 [US3] Extend `bulk_edit_test.rs` for US3-1 to US3-6 and SC-001: for each field and a spread of records (every type, accessories, a Suppressor, a disposed record, a duplicate make/model/serial) the bulk edit and the form's update leave the same stored row, and a record the form refuses is left out with the form's message.
- [ ] T013 [US3] In `BulkEditDialog.tsx` make Action's choices follow a ticked Type (`actionsForType`), and show the form's hints for Caliber and Cartridge (a Suppressor's bore), with tests for US3-1 and US3-6.
- [ ] T014 [US3] Add a journey to the T008 describe for US3-1 to US3-3: set Type, Action and Cartridge on several firearms and see a Suppressor left out.

## Phase 6: The three open points (wait for the owner)

- [ ] T022 [US3] FR-011: apply the owner's answer on a Type change (research.md §6) in `bulk_edit.rs` and the dialog's counts, with the tests it changes.
- [ ] T023 [US3] FR-012: apply the owner's answer on Caliber and Cartridge (research.md §7): the dialog reuses `caliberReducer` as the form does, with tests for US3-4.
- [ ] T024 [US3] FR-013: apply the owner's answer on Make and Model for accessories (research.md §8), and replace the spec's three [NEEDS CLARIFICATION] markers with the answers and `checklists/requirements.md`'s first item.

## Phase 7: Polish and release

- [ ] T015 [P] Add the performance test to `src-tauri/tests/budget_test.rs`: with 10,000 firearms and 10,000 accessories, preview and apply of 10,000 records each within 1 s (SC-004); apply research.md §9 if not.
- [ ] T016 [P] Update `docs/attack-surface.md` (the three commands, scoped, argument checks, column-only writes, no log), `docs/architecture/` (the IPC command list and `models-and-services.md` where commands are described), `src-tauri/src/commands_list.rs` if it carries a doc, and `specs/023-value-and-audit-dates/` with `_Amended by [spec 035](../035-bulk-edit/spec.md): …_` beside FR-007.
- [ ] T017 [P] Add the Edit… dialog (empty, ticked, with left-out counts) and the bar's result line to the walk in `e2e/screenshots/screens.e2e.ts`, and take before and after screenshots for the PR on an evidence branch.
- [ ] T018 Run lint, the full tests, E2E and the dependency and license audit in the Linux dev container; the macOS and Windows VMs for the E2E journeys and the screenshot walk; and rely on the PR's CI runs for both.
- [ ] T019 Run the manual checks of quickstart.md best effort.
- [ ] T020 When the spec is final, swap #362's `needs spec` label for `has spec`; run `/ai-security-review pr`; write the PR title and description with `Closes #362` and a `## Screenshots` section.
- [ ] T021 Before opening the PR: run no-mistakes with `--skip pr,ci`, report `paused:`, and wait for release.
