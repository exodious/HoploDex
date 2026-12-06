# Tasks: Audit Mode, and Undo for Mark Verified and Still Current

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [contracts/ui-audit.md](contracts/ui-audit.md), [quickstart.md](quickstart.md)

**Tests**: required (constitution II), written first and expected to fail, each at the level plan.md's Test Levels gives. Rust tests use a real SQLCipher database; Vitest uses the real components with the IPC boundary stubbed as the neighbouring tests do.

**Format**: `[ID] [P?] [Story] Description`. In this file bare IDs (FR-001, US1, T012) are this feature's; in code, comments and test names cite them as `036 FR-001`, `036 US1-2`, `036 research.md §3`.

**No schema change** (data-model.md): no migration step, no `released.txt` change, no human-seed column. `tests/human_seed_coverage_test.rs` stays green untouched; T031 checks that.

## Phase 1: Setup

- [ ] T001 Create `src/features/audit/` with `audit.css` and `auditWords.ts` (empty, with doc comments citing 036), and add `import "./audit.css"` where the page will use it; add the texts of contracts/ui-audit.md §2 and §3 and 023's `markedOneText` reuse to `auditWords.ts` as functions (bar status lines, summary line, the mounted note, "Put back Last verified for <name>.")

## Phase 2: Foundational (blocks every story)

**Goal**: a run exists as pure state, the shell holds it, and the audit route can be opened.

- [ ] T002 [P] Write `src/features/audit/auditRun.test.ts` (036 US1-1 to US1-6, US2-1 to US2-5, US3-1 to US3-5, US5-1, US5-3, data-model.md's transitions and counts, research.md §3, §4), failing first: `stepsOf` keeps the active records of the list in its order and none disposed, marks those verified today as passed, and a list with no active record has no steps; `start` positions at the first step not passed, and finishes at once when none; `next` skips passed, deleted and disposed steps, marks the step skipped unless marked or passed, and finishes when none is left; `previous` mirrors it and stays when none; `markedWith` marks the record, passes the other `changes` records unless marked, and counts `withMounted`; `unmark` clears the record, clears the passed ones except those in `passedAtStart`, and reduces `withMounted`; `counts` gives verified, skipped (none counts as skipped) and already verified today; and a timing check that `stepsOf` over 10,000 summaries and 10 `next` moves over 10,000 steps each take well under 1 second (036 SC-005, FR-019)
- [ ] T003 Implement `src/features/audit/auditRun.ts` (data-model.md): the `AuditRun` type and the pure functions of T002, no React and no `invoke`, each exported with a one-line doc citing its scenario
- [ ] T004 Add `{ page: "audit"; kind: RecordKind }` to `Route` in `src/features/app/navigation.ts`; in `src/features/app/AppShell.tsx` add the shell's two held runs (`useRef`, plus a counter state to repaint, as the slideshow's session is held, research.md §1), the `section` for it ("collection" for firearm, "accessories" for accessory), its `back` label ("Collection" or "Accessories", with `go` returning to the list as `back` does for the other pages), and render `<AuditPage />` for the route inside `<main>`; add `src/features/audit/AuditContext.tsx` (`AuditProvider` over the shell's runs, `useAudit()` returning `get(kind)`, `start(kind, steps)`, `replace(kind, run)`, `noteMarked(record, output)` and `noteUndone(record, changes)`, all no-ops without a run for that kind) and wrap the shell's content in it, with `pendingStart` and `requestStart(kind)` for research.md §8; update `src/features/app/AppShell.test.tsx` for the route's back label and section

**Checkpoint**: a run can be started and held; nothing shows it yet.

## Phase 3: User Story 1 - Audit the inventory one item at a time (P1) MVP

**Goal**: from the Collection page, press Audit, mark each firearm with one press, skip one, and reach the summary's place.

**Independent test**: with firearms with and without verification dates, start an audit, mark some, skip some, check each record's Last verified, the bar's position and the end.

- [ ] T005 [P] [US1] Write `src/features/audit/AuditPage.test.tsx` (036 US1-1 to US1-6, FR-006 to FR-011, FR-018, Edge Cases), failing first: the bar shows the run name, "1 of 3", a track named "Audit progress", **Previous** unavailable on the first step, **Next** reading **Finish** on the last; **Mark verified & next** calls `mark_verified` for the one record, shows the next step and "Marked <name> verified." with **Undo**; **Next** changes nothing and moves on; the bar says "Marking it verified also marks 2 records mounted on it." for a record with mounted records; a disposed current record makes **Mark verified & next** unavailable with its title and **Next** go on; a refused mark keeps the step and shows an error toast; ← and → move, Esc is not handled by the page, and neither arrow acts while a dialog, a menu or a text field has the keyboard, or with Ctrl, ⌘ or Alt; focus lands on the page's wrapper after each move; the position and results are in a polite status region
- [ ] T006 [P] [US1] Write the Audit button's Vitest in `src/features/browse/CollectionPage.test.tsx` (036 US1-1, FR-001): **Audit** sits before **Slideshow**, pressing it starts a run over the listed active firearms and opens the audit route
- [ ] T007 [US1] Implement `src/features/audit/AuditBar.tsx` (contracts/ui-audit.md §2: shared `Button`s, the neutral sheet look of `hd-selection-bar`, sticky below the top bar, wraps at 900 px) and `useAuditKeys.ts` (← and →, with the shell's Escape guards plus the photo viewer's dialog, research.md §5), styled in `audit.css`
- [ ] T008 [US1] Implement `src/features/audit/AuditPage.tsx`: the bar over `FirearmRecordPage` or `AccessoryRecordPage` with `key={id}` for the current step, focus to its wrapper after a move, the live region, **Mark verified & next** through `markVerified` then `markedWith` and `next`, **Next**, **Previous**, **Close** through `useNavigation().back`, the mounted note from the summary's `mountedCounts`, and the next step's record requested ahead (research.md §5, §7); its `onChanged` after a mark calls the store's `refresh`
- [ ] T009 [US1] Add **Audit** to `src/features/browse/CollectionPage.tsx`'s toolbar before **Slideshow** (contracts/ui-audit.md §1): it starts `stepsOf(listed, summaries)` through `useAudit().start` and `open({ page: "audit", kind: "firearm" })`
- [ ] T010 [US1] E2E: in `e2e/specs/browse-search.e2e.ts` add `describe("036 US1 - Audit the inventory one item at a time")` beside 023 US3's: start from a filtered, sorted Collection list, mark two with **Mark verified & next**, skip one with **Next**, go **Previous**, and check each record's Last verified on its page and the bar's position; add the needed helpers to `e2e/support/review.ts`
- [ ] T010a [US1] E2E (036 SC-005, FR-019): in `e2e/specs/large-collection.e2e.ts` add a test that presses **Audit** over the large collection and checks the first step shows, then **Next**, each within 1 second of the press as the other budget checks there measure

**Checkpoint**: a collector can audit the firearms one press at a time. This is the MVP.

## Phase 4: User Story 2 - Choose what is audited with the list's own filters (P1)

**Goal**: the Accessories page audits its own list too, and the list's narrowing decides the steps.

**Independent test**: set a search, filters and a sort, start, and check the steps are the list's active records in its order.

- [ ] T011 [P] [US2] Write the Vitest in `src/features/browse/CollectionPage.test.tsx` and `src/features/accessories/AccessoriesPage.test.tsx` (036 US2-1 to US2-5, FR-001 to FR-003): a narrowed and sorted list starts a run of exactly its active records in its order; a list showing disposed records leaves them out; the Accessories page's **Audit** starts an accessory run and the Collection page's run is untouched; a list with no active record shows **Audit** unavailable with "No active records to audit" as its title and description; a list where every active record was verified today opens the summary at once
- [ ] T012 [US2] Add **Audit** to `src/features/accessories/AccessoriesPage.tsx` (same button, kind `accessory`, before the view control) and the unavailable reason in both pages; make `AuditPage` choose the accessory page for an accessory run and the "Audit · Accessories" name and "Accessories" back label

**Checkpoint**: both pages audit their own lists, filtered as the user set them.

## Phase 5: User Story 4 - Take back a mistaken mark (P1)

**Goal**: a record page's Mark verified and Still current can be reverted while the page is showing, and the audit's Undo works.

**Independent test**: on a record page mark verified and revert; confirm the value and revert; check dates, mounted records and when the markers go away. In an audit, mark and press Undo.

- [ ] T013 [P] [US4] Write the `restore_value_date` tests in `src-tauri/tests/review_dates_test.rs` (036 US4-4, contracts/tauri-commands.md), failing first: it sets `value_updated_on` to a day and to none and changes no other column; a record that doesn't exist is `NOT_FOUND`; a future day, a malformed day and a day for a record with no estimated value are `VALIDATION_ERROR` with `fieldErrors.valueUpdatedOn`, and change nothing; a blank is none; a disposed record's date can be put back
- [ ] T014 [P] [US4] Write `src/features/review/ReviewActions.test.tsx` and extend `reviewService.test.ts` (036 US4-1 to US4-5, US4-7, FR-013, FR-014), failing first: after **Mark verified** the Last verified label has the "Changed" tag and a revert named "Revert Last verified to “Oct 14, 2026”" (and “Never”), the value shows the new date and **Mark verified** is hidden; the revert calls `restore_verified` with the returned changes, shows **Mark verified** again, focuses it and says "Put back Last verified for <name>."; **Still current** does the same with "Revert Value updated to “Aug 31, 2026”" (and “Date not recorded”) through `restore_value_date`; the two markers are independent; `clear()` (Edit pressed) removes both; unmounting removes both; a failed revert shows the error and keeps the marker; a disposed record shows none; the page's Mark verified and its revert call `noteMarked` and `noteUndone` of the audit step context when one is provided, and a page opened outside an audit step never changes a held run
- [ ] T015 [US4] Add `restore_value_date` to `src-tauri/src/commands/review.rs` (`RestoreValueDateInput`/`Output`, `ops::restore_value_date`: the record must exist, the day checked by `checked_review_day("valueUpdatedOn", "Value updated", …)`, a day refused for a record with no `estimated_value`, one `UPDATE value_updated_on`; the `#[tauri::command]`), register it in `src-tauri/src/commands_list.rs` and `src-tauri/src/main.rs`'s handler, and make `tests/acl_manifest_test.rs` pass
- [ ] T016 [US4] Add `restoreValueDate` to `src/features/review/reviewService.ts` (contracts/tauri-commands.md) and rewrite `src/features/review/ReviewActions.tsx` as `useReviewActions({ record, name, onChanged, valueUpdatedOn, verifiedOn, active })` returning the two buttons (none while their marker shows or the record is disposed), the two `ChangedMark`s, and `clear()`; the audit hooks of `useAuditStep()` (the nested `AuditStepContext` that only `AuditPage` provides, research.md §3) are called after a mark and a revert, and are absent outside an audit step (research.md §6)
- [ ] T017 [US4] Give `TitleCell` in `src/features/firearms/FirearmRecordPage.tsx` a `mark` prop rendered after the label in its `dt`, and use `useReviewActions` in it and in `src/features/accessories/AccessoryRecordPage.tsx`; call `clear()` where **Edit** opens the form on both pages; keep the cells aligned in a narrow window (`record.css`)
- [ ] T018 [US4] Add the bar's **Undo** to `AuditBar`/`AuditPage` (FR-010): it calls `restoreVerified` with the stored changes, then `unmark`, shows that record's step again and says "Undone."; one Undo at a time, cleared by the next mark; a failed Undo shows its error and keeps the state; test it in `AuditPage.test.tsx` (036 US4-6)
- [ ] T019 [US4] Add the `restore_value_date` budget line to `src-tauri/tests/performance_test.rs` beside the 023 ones (036 FR-019; one row at 10,000 records, under 1 second)
- [ ] T020 [US4] E2E: in `e2e/specs/browse-search.e2e.ts` add `describe("036 US4 - Take back a mistaken mark")`: on a firearm's page mark verified, see "Changed" and the revert, press it and see the old date and **Mark verified**; do the same for **Still current**; mark verified and press **Edit**, and see the marker gone with the date kept; in an audit mark one and press **Undo**

**Checkpoint**: both one-click actions and the audit's marks can be taken back.

## Phase 6: User Story 3 - Leave part way and come back (P2)

**Goal**: a run is held until the database closes or locks, and resumed.

**Independent test**: mark some, leave, return and Resume; lock, unlock and start again.

- [ ] T021 [P] [US3] Write the Vitest in `src/features/audit/AuditPage.test.tsx`, `CollectionPage.test.tsx` and `AppShell.test.tsx` (036 US3-1 to US3-3, US3-5, US3-6, FR-004, FR-008), failing first: after **Close** or another page the button reads **Resume audit** with **Start over**; Resume shows the same step with the same marks; Start over replaces the run from the current list; a record opened from a step and returned from shows the same step; the record page's own back link and Esc return to the list with its scroll; records verified today are passed over on a new run
- [ ] T022 [US3] Implement the button's held state in `CollectionPage.tsx` and `AccessoriesPage.tsx` (**Resume audit** and ghost **Start over**, contracts/ui-audit.md §1) and make the shell's `open` keep the audit route's trail entry so back from a record lands on the step; check `Close`, Esc and the back link share `back.go`
- [ ] T023 [US3] E2E: in `e2e/specs/locking.e2e.ts` add one test under a `describe("036 US3 - Leave part way and come back")`: start an audit, mark two, lock and unlock, and see **Audit** (not **Resume audit**) with the two marked firearms passed over on a new run (036 US3-4, FR-004)

**Checkpoint**: an audit survives leaving a page and is forgotten on a lock.

## Phase 7: User Story 5 - See what the audit found (P2)

**Goal**: the end of a run is a summary that lists what was skipped and offers the next step.

**Independent test**: finish a firearm run with marks, skips and mounted accessories; check the numbers, the links and each button.

- [ ] T024 [P] [US5] Write `src/features/audit/AuditSummary.test.tsx` (036 US5-1 to US5-5, FR-016), failing first: the heading and the line "44 verified · 3 skipped · 2 already verified today"; the note about mounted records, worded for a firearm and an accessory run; each skipped record a link that opens its page and back returns to the summary; **Audit the skipped** starts a run over exactly those; **Audit accessories** only after a firearm run and starting the accessory run; **Back to Collection**/**Back to Accessories** return to the list with its button reading **Audit**; a finished run is not held
- [ ] T025 [US5] Implement `src/features/audit/AuditSummary.tsx` (contracts/ui-audit.md §3) and show it from `AuditPage` when the run is finished; wire **Audit the skipped** (`stepsOf` over the skipped records), **Audit accessories** (`requestStart("accessory")`, research.md §8: the Accessories page, once loaded, starts the run from its current list, in `AccessoriesPage.tsx`; test it in `AccessoriesPage.test.tsx`) and the back buttons; drop a finished run from the held runs when it is left

**Checkpoint**: all five stories work.

## Phase 8: Polish and cross-cutting

- [ ] T026 Add the audit bar and the summary to the walk in `e2e/screenshots/screens.e2e.ts` (an audit step with the bar after a mark, and the summary), and a record page showing a marker; produce before and after screenshots for the pull request with `docs/development/screenshots.md`'s tooling, in light and dark
- [ ] T027 Update `docs/attack-surface.md` as plan.md's "Attack surface" says: add `restore_value_date` to the `ipc-commands` Ask that names `confirm_value`, `mark_verified` and `restore_verified` (a refusal of a bad day and of a day on a record with no value, one column changed); `node scripts/attack-surface.mjs` must pass
- [ ] T028 Update `docs/architecture/frontend.md` (`features/audit/`: the run in the shell, the route, the bar, the summary, the markers in `features/review/`) and `docs/architecture/models-and-services.md` (`restore_value_date` beside `confirm_value`)
- [ ] T029 Add the italic amendment notes where this changes a past spec: `specs/023-value-and-audit-dates/contracts/ui-review-dates.md` §2 (_Amended by [spec 036](../../036-audit-mode/spec.md): a Changed tag and revert after each action_) and `specs/023-value-and-audit-dates/contracts/tauri-commands.md` (the new command, _Amended by spec 036_); the Source Requests stay untouched
- [ ] T030 Run `node scripts/citations.mjs` and fix every bare or wrong citation in the new code, tests and docs
- [ ] T031 Confirm `tests/human_seed_coverage_test.rs` is green without a seed change (no column was added), that no file under `src-tauri/src/db/migrations/` changed, and that the log tests (`log_contents_test.rs`, `log_lines_test.rs`) are untouched and green because the feature adds no log line (036 FR-020)
- [ ] T032 On Linux, in the dev container (`scripts/dev-container.sh`), run the format check, lint, all Rust and Vitest tests, the dependency audit, and the E2E files `browse-search`, `accessories-browse`, `record-firearm` and `locking`; report a failure the branch did not cause as `blocked:` with its evidence
- [ ] T033 [P] On macOS, on the macOS VM (docs/development/macos.md, with the VM lock taken first and released after), run the Rust tests of `review_dates`, the Vitest files of `src/features/audit` and `src/features/review`, and the E2E files `browse-search` and `locking`; if live testing there can't run, say so in a status line at once
- [ ] T034 [P] On Windows, on the Windows VM (docs/development/windows.md, with the VM lock taken first and released after), run the same set as T033; if it can't run, say so in a status line at once
- [ ] T035 Run the manual checks of quickstart.md (M1 to M4) best effort in the dev container's human-testing setup and note the results for the pull request
- [ ] T036 Run `/ai-security-review pr` and keep its three-line summary for the pull request's `## Security review` section
- [ ] T037 Hold before the pull request (the brief): run `no-mistakes axi run` with `--skip pr,ci` and the captain's intent, answer its gates (ask-user findings go to firstmate), append `paused:` saying the branch is ready to open with its head and the files it touches (no migration), and wait for firstmate's release; then merge `origin/main` if it moved, never rebase, and open the pull request with a title and body written to the project's rules: `Closes #364` on its own line near the top, `## Validation`, `## Security review`, `## Screenshots` from an evidence branch (before and after), per plan.md's Close-out; confirm `gh pr view <n> --json closingIssuesReferences`; swap #364's `needs spec` label for `has spec`; name the PR's CI runs for Windows and macOS

## Dependencies and order

- Phase 1 before Phase 2. T002 before T003. T004 after T003.
- Phase 2 blocks every story. US1 (T005 to T010) is the MVP: T005 and T006 first, then T007 → T008 → T009 → T010.
- US2 depends on US1's page and button (T012 after T009). US4 depends on US1's bar (T018 after T008) and is otherwise independent: T013 before T015, T014 before T016 and T017, T016 before T017. US3 depends on US1 and US2's buttons (T022). US5 depends on US1 (T025 after T008).
- Phase 8 after the stories; T032 to T034 may run in parallel as separate runs on separate machines; T035 and T036 after them; T037 last.

## Parallel examples

- Tests T002, T005, T006, T011, T013, T014, T021 and T024 touch different files and can be written together.
- The Rust command (T013, T015, T019) and the audit's UI (T005 to T009) are independent until T016.
- T033 and T034 are independent runs on two machines.

## Implementation strategy

MVP is US1 on top of Phase 2: a firearm audit one press at a time. Then US2 (accessories and the filters), US4 (undo, which also makes the audit safe), then US3's resume and US5's summary. The pull request carries all five stories, since the issue asks for all three of its asks.
