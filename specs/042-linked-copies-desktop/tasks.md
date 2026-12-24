# Tasks: Linked Copies on the Desktop

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [quickstart.md](quickstart.md)

Tests are written first and fail before their implementation (constitution II). They are committed and wait for the owner's approval; **nothing after Phase 1 starts until then**, and an approved test is never weakened. The owner's questions ([Clarifications](spec.md#clarifications), Q1 to Q11) are decided except Q7 (the whole-copy compare), which Phase 10 holds; tasks marked **(Qn)** follow the answer. In this file bare IDs mean this feature's; in code and tests cite them as `042 FR-001`, `042 US1-2`, `042 research.md §3`.

## Phase 1: Tests (written first, failing)

- [x] T001 [P] `src-tauri/tests/linked_copies_desktop_test.rs` (new, a module of `tests/integration.rs`, over the core's two-installation support): the cycle applies clean changes and deletes without a choice, a conflict applies nothing and still writes, settling, a refused save as a conflict (Q2), a notice stops the cycle, an open form defers the apply (Q8), a new copy is refused while changes wait, the folder is kept per computer in `machine.json`, the 5-minute quiet stretch, writes at close and lock, a cycle on open and on a new file, move here, unlink, remove, the summary memory-only, no changes file outliving its use, commands refusing without a link or session (US1 to US6)
- [x] T002 [P] `src-tauri/tests/log_contents_test.rs`: the new log lines hold only fixed text and codes (research §13)
- [x] T003 [P] `src/features/linked-copies/StatusStrip.test.tsx` (new): each state, most urgent first, its action, hidden for an unlinked collection (US2, US3, US4; Q4)
- [x] T004 [P] `src/features/linked-copies/SettleConflictsDialog.test.tsx` (new): no default choice, apply off until every row has one, per-kind choices, a refusal row (US3; Q1, Q2)
- [x] T005 [P] `src/features/linked-copies/ChangesSummaryDialog.test.tsx`, `NoticesDialog.test.tsx`, `LinkedCopiesDialog.test.tsx`, `MakeLinkedCopyForm.test.tsx`, `MoveHereDialog.test.tsx` (new; unlink is part of *Linked copies* and tested in `LinkedCopiesDialog.test.tsx` as 042 US6): each dialog's rules, the one Enter rule, focus on the safe button (US1, US2, US4, US5, US6)

**Checkpoint**: the owner has approved the tests.

## Phase 2: Foundational

- [x] T006 `src-tauri/core/src/services/machine_settings.rs`: `RecentEntry.exchange_folder` (serde default, skipped when none), carried by re-locate and forgotten with the entry (data-model)
- [x] T007 `src-tauri/core/src/models/database.rs`, `session/operations.rs`: `OperationKind::Exchange`, stopped with the session; `ChooserNotice::ChangesNotSent` (Q10)
- [x] T008 `src-tauri/core/src/session/exchange.rs` (new): the in-memory exchange state (data-model) with `record_form_open`, `saved_since_write` and the quiet clock, set from `Session::write`; dropped with the session
- [x] T009 `src-tauri/core/src/commands/linked_copies.rs` (new): `ops::state`, and the one `exchange` cycle (read, compare, apply or ask, summarise, write) as a tracked operation with the interrupt handle (research §1, §2); registered in `src-tauri/src/commands/linked_copies.rs`, `commands_list.rs`, `main.rs`, `permissions/`

## Phase 3: User Story 2 - Changes Flow Without Asking (P1)

- [x] T010 [US2] Triggers (research §3): on open, on a new name in the folder listing every *P* seconds (Q3), after the 5-minute quiet stretch, at close and at lock (`session/lifecycle.rs`: before the connection closes; a folder that can't be written never fails a close, Q10); sleep and shutdown per Q6
- [x] T011 [US2] The form-open report (`set_record_form_open`) and the apply wait (Q8); the page's hook in each dialog that saves records
- [x] T012 [US2] The summary: labels read before and after the apply (research §8), `take_changes_summary`, `dismiss_changes_summary`, `collection:changed`; persistence per Q5
- [x] T013 [US2] `src/features/linked-copies/StatusStrip.tsx` and its mount under the header in `src/features/app/AppShell.tsx` (Q4); `ChangesSummaryDialog.tsx`; `linkedCopiesService.ts`; `link:status` handling

**Checkpoint**: two installations over one folder exchange and apply with no prompt.

## Phase 4: User Story 3 - Settle Conflicts (P1)

- [x] T014 [US3] `list_conflicts` and `settle_conflicts` (trial, then apply, then write), the refusal-as-conflict path (research §6; Q2), the rows' values and labels (research §7; Q1)
- [x] T015 [US3] `SettleConflictsDialog.tsx` and the field groups' labels; the banner while a conflict is unsettled, and work continues (FR-005)
- [x] T016 [US3] The two small core changes the owner approved (Q1, Q2) in `src-tauri/core/src/services/link/` and `commands/error.rs`: `Change` gains a record label and, for a conflict, both values as text; a refused save's details gain the item's key. Tests first, in `src-tauri/tests/linked_copies_desktop_test.rs`, with 041's own tests still passing; it is the only change to the core

## Phase 5: User Story 1 - Link a Copy (P1)

- [x] T017 [US1] `choose_exchange_folder`, `set_exchange_folder` (grant token; research §4); `make_linked_copy` with the native passphrase dialog (research §11); `get_link_state`
- [x] T018 [US1] `LinkedCopiesDialog.tsx`, `MakeLinkedCopyForm.tsx` and the Database menu entry in `src/features/databases/DatabaseMenu.tsx`

## Phase 6: User Story 4 - Notices and Removal (P2)

- [x] T019 [US4] `answer_link_notice`, `remove_linked_copy`, `give_up_file`, with the passphrase-change offer after an accepted removal (041 decision 7); `NoticesDialog.tsx`
- [x] T032 [US4] E2E journey in `e2e/specs/linked-copies.e2e.ts` (`describe("042 US4 - …")`): a new copy's report, the accept, the removal and its confirmation, the accepted removal

## Phase 7: User Story 5 - Move a Copy (P2)

- [x] T020 [US5] `move_linked_copy_here` (session-less, research §10; Q11); `MoveHereDialog.tsx` and the chooser row's action in `src/features/databases/DatabaseChooser.tsx` and `RecentDatabaseRow.tsx`; `DATABASE_LINKED_ELSEWHERE` handled in the chooser
- [x] T033 [US5] E2E journey in `e2e/specs/linked-copies.e2e.ts` (`describe("042 US5 - …")`): the refusal, the ticked box, the move, the moved copy's strip waiting, the other copy's accept and the strip clearing (US5-1 to US5-3)

## Phase 8: User Story 6 - Unlink and Problems (P3)

- [x] T021 [US6] `unlink_collection` (optional write first; an unreachable folder refuses); unlink, its confirmation and the problems list in `LinkedCopiesDialog.tsx`
- [x] T034 [US6] E2E journey in `e2e/specs/linked-copies.e2e.ts` (`describe("042 US6 - …")`): unlink refused without the folder, unlink sending first, the last copy's unlink

## Phase 9: Polish and documentation

- [x] T022 `src-tauri/examples/human_seed.rs`, `examples/support/linked_collection.rs`: the seeded "Linked collection" is listed in the recent list with its exchange folder, a report of a new copy waiting and one conflict among the waiting changes (quickstart M1 to M3); the seeded copies under `Linked/other-computers/` are the ones that belong to another computer (quickstart M5), and one copy that no longer matches this one so *Linked copies* lists a problem (quickstart M6); `docs/development/human-testing.md`
- [x] T023 `e2e/specs/linked-copies.e2e.ts` (new): the journeys of plan.md's Test Levels, `describe("042 US1 - …")`; `e2e/screenshots/screens.e2e.ts`: the strip's states (a report waiting, a conflict, no folder, a move waiting, the folder unreachable), *Settle conflicts*, *What changed*, *Linked copies* (linked and unlinked) and *Move this copy here*; `npm run screenshots`
- [x] T024 `docs/attack-surface.md` (the five entries of research §13) and `scripts/attack-surface.mjs` clean; `docs/architecture/commands-and-session.md`, `models-and-services.md`, `frontend.md`, `docs/development/e2e.md` (how the linked-copies journeys run two installations)
- [x] T025 One-line `_Amended by [spec 042]_` notes on 041 beside what changes beside 041 FR-017 and FR-021 for the two core changes (Q1, Q2), and on `specs/003-database-protection-management/contracts/tauri-commands.md` for the close and lock write (already carries 041's note for `open_database`)
- [ ] T026 `npm test`, lint, the dependency and license audit, and `npm run test:e2e` through `scripts/dev-container.sh`; CI's Windows and macOS runs named in the PR; `/ai-security-review pr` uploaded for the final head
- [ ] T027 Close-out at pull request time (plan.md): #442 closes with the PR; no comment on #432; the PR carries the screenshots and the security review's three lines

## Phase 10: Compare with another copy (US7, Clarification 7 way B)

- [x] T028 [P] [US7] Tests, written first with Phase 1 and approved with it: in `src-tauri/tests/linked_copies_desktop_test.rs` picking, the passphrase, the own file refused, every difference listed with no default, nothing deleted, all or nothing, the scratch copy deleted on close, lock and stop (FR-022 to FR-025); in `src/features/linked-copies/CompareOtherCopyDialog.test.tsx` the five steps one at a time, no step over about 40 words of explanation, Next and Apply off until ready, Finish removing nothing (FR-026, SC-009)
- [x] T029 [US7] `compare_other_copy`, `apply_other_copy` and `discard_other_copy` in `src-tauri/core/src/commands/linked_copies.rs` and `src-tauri/src/commands/linked_copies.rs`, registered as in T009
- [x] T030 [US7] `CompareOtherCopyDialog.tsx`: five steps with a step indicator and short text per step (the mockups of issue #442), reusing the settle table with no default; *Compare with another copy…* on each problem row and in the footer of `LinkedCopiesDialog.tsx`
- [x] T031 [US7] E2E journey in `e2e/specs/linked-copies.e2e.ts` (`describe("042 US7 - …")`): two copies made to differ, compare, choose, apply, make a linked copy; the five steps join `e2e/screenshots/screens.e2e.ts`; the `docs/attack-surface.md` entry (research §17) and quickstart M6

## Phase 11: From the review (the owner, 2026-12-19)

- [x] T035 Exchange-folder I/O on its own thread with a deadline, so a lock, close or sleep never waits on a folder that hangs (FR-011; `linked_copies_hung_test.rs`)
- [x] T036 Removing a copy, unlinking and giving up on a file go ahead over the 1,000-file limit (FR-027; `linked_copies_over_limit_test.rs`)
- [x] T037 Core: the apply is asked again just before it commits, returns the keys it held back, and names a key on every refusal (FR-007, FR-009, FR-010; `linked_copies_apply_test.rs`)
- [x] T038 The removal confirmation says a copy that hasn't heard yet still sends to the removed one (FR-012)
- [x] T039 Core: `move_unconfirmed` says whether another copy has yet to accept this one's move, and the strip shows it (US5-3; `linked_copies_move_test.rs`)

## Phase 12: Full-size speed budget ([issue #451](https://github.com/exodious/HoploDex/issues/451))

- [ ] T040 Release-only tests of SC-007 at 10,000 firearms and 10,000 accessories (`src-tauri/tests/linked_copies_budget_test.rs`, `src-tauri/core/src/commands/linked_copies/summary_budget_test.rs`), how to run them in `docs/development/testing.md`, and the measured figures under SC-007, naming any over 1 second

## Dependencies

Phase 1 (T028 with it) → Phase 2 → Phases 3 to 8 (US2, US3 and US1 in that order within the P1 stories, since the cycle is the base of the others) → Phase 9. T010 to T013 need T006 to T009. T014 needs T012. T017 needs T006. T020 is independent of the cycle and may run alongside Phase 5.
