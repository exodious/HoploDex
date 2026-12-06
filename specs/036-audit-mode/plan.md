# Implementation Plan: Audit Mode, and Undo for Mark Verified and Still Current

**Branch**: `fm/hoplodex-364-audit-mode` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/036-audit-mode/spec.md`

## Summary

Two things, both built on what 023 and 030 already have.

1. **Audit run** (`src/features/audit/`): a walk over the records of a list page, kept by the app shell as the slideshow's session is (030 research.md §7), shown as the record's own page under an **audit bar**. The run is plain state (steps, position, each step's outcome, one Undo) changed by pure functions; it calls the existing `mark_verified` and `restore_verified` and writes nothing else ([research.md §1 to §5](research.md), [data-model.md](data-model.md)).
2. **Undo on a record page** (`src/features/review/`): the page's one-click actions keep what they changed and show the edit form's `ChangedMark` beside the cell's label while the page is shown ([research.md §6](research.md)). Reverting Last verified reuses `restore_verified`. Reverting Value updated needs one new command, `restore_value_date` ([contracts/tauri-commands.md](contracts/tauri-commands.md)).

No schema change, no migration, no new limit, no new file or network use. The owner's thirteen decisions are in the spec's Clarifications; this plan builds exactly those.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18

**Primary Dependencies**: none added

**Storage**: the open database only; the one new write is `value_updated_on` put back to a checked day (or none) on one record. No new column, so no migration step, no `released.txt` change and no human-seed column. A run is never stored.

**Testing**: Rust integration tests on a real database for `restore_value_date` (`review_dates_test.rs`), Vitest for the run's pure functions, the bar, the summary and the markers, WebdriverIO E2E for the journeys ([Test Levels](#test-levels))

**Target Platform**: Linux, macOS, Windows

**Project Type**: desktop app (Tauri 2: Rust backend, React frontend)

**Performance Goals**: starting a run and moving between steps under 1 second at 10,000 records (constitution IV, spec FR-019). Starting builds the step list from the list the page already holds; moving loads one record page, as opening a record does ([research.md §7](research.md)).

**Constraints**: no limit is added or changed: the run has as many steps as the list has records, and `restore_value_date` names one record.

**Scale/Scope**: one new frontend folder, one new command, edits to the two record pages, `useReviewActions.tsx`, the two list pages and the shell.

## Constitution Check

*GATE: passes before Phase 0, and again after Phase 1.*

- **I. Code quality**: the run's rules are pure functions in one file with tests; the bar and summary use the shared `Button`, `ProgressBar`-style track and `ChangedMark`.
- **II. Testing**: every scenario has a test at the cheapest level that shows it ([Test Levels](#test-levels)). The new command has Rust tests on a real database, never a mock.
- **III. UX consistency**: the markers are the edit form's own component with its wording (014 FR-029); the bar's Undo is the selection bar's pattern (023 FR-007); a single-record action needs no confirmation, as the record page's has none (023 FR-006); no new confirmation pattern, no new terminology beyond "Audit".
- **IV. Performance**: budgets above; the step list is built from data already in memory, and a test at 10,000 records in `performance_test.rs` covers `restore_value_date` (one statement).
- **V. User privacy**: nothing leaves the machine; a log line holds no record's value, name or count (spec FR-020). No new log line is planned.

**Security and data handling**: `restore_value_date` is session-scoped, checks the record exists and the day as a form's date is checked (`YYYY-MM-DD`, not in the future), refuses a day for a record with no estimated value, and changes only `value_updated_on` ([research.md §6](research.md)). It adds no path, no file, no helper and no key use.

**Attack surface** (`docs/attack-surface.md`): the `ipc-commands` entry changes: one new scoped command, `restore_value_date`, joins the **Ask** that already covers `confirm_value`, `mark_verified` and `restore_verified` (its **Code** path is `src-tauri/src/commands/review.rs`, already listed). No other entry changes. The list is updated in this feature's pull request.

## Test Levels

Placed at the cheapest level that can show each scenario (the template's defaults). A run and its steps are page state, so Vitest shows nearly all of it with the real components and a mocked IPC boundary only where Vitest always has one; the E2E journeys prove the wiring and what only the real app shows.

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 audit one at a time | `describe("036 US1 - Audit the inventory one item at a time")` in `browse-search.e2e.ts` (joins 023 US3's setup: a seeded collection with dates): start, mark & next, Undo, Next, Close, Resume (the finish is US5's `describe` there) | one test in `large-collection.e2e.ts`: start and one move within 1 second over the large collection (SC-005, FR-019: the budget at the real list's size) | US1-1 to US1-6 → `auditRun.test.ts` (steps, order, passing over, mounted note) and `AuditPage.test.tsx` (bar, Finish label, keys) |
| US2 list's own filters | none (the filter and sort wiring are 021 to 023's, proved there); one step in US1's journey starts from a filtered list | none | US2-1 to US2-5 → `auditRun.test.ts` (`startRun`: active only, list order, disposed out, empty), `CollectionPage.test.tsx` and `AccessoriesPage.test.tsx` (Audit button, unavailable reason, which list) |
| US3 leave and come back | none | one test in `locking.e2e.ts`: a held run is forgotten after a lock and unlock (the shell's state across a real lock) | US3-1 to US3-3, US3-5, US3-6 → `auditRun.test.ts`, `AuditButton.test.tsx` (Resume, Start over), `AppShell.test.tsx` (Esc, Resume, back from a page opened from a step); US3-4 → the E2E test |
| US4 take back a mark | `describe("036 US4 - Take back a mistaken mark")` in `browse-search.e2e.ts`: record page mark and revert (the audit's Undo is in US1's journey) | none | US4-1 to US4-5, US4-7 → `ReviewActions.test.tsx` and `AppShell.test.tsx` (the revert gone after a restore from backup); US4-6 → `AuditPage.test.tsx`; `restore_value_date` → `review_dates_test.rs` |
| US5 summary | `describe("036 US5 - See what the audit found")` in `browse-search.e2e.ts`: finish a one-record run and read the summary's counts | the screenshot walk gains the bar and the summary (`e2e/screenshots/screens.e2e.ts`) | US5-1 to US5-5 → `AuditSummary.test.tsx`, `auditRun.test.ts` (counts) |

The accessories page's Audit button and run are the same code with another kind, so one Vitest test per kind's start covers it; no second E2E journey. Edge cases (deleted or disposed mid-run, one-record run, a refused mark, Undo failing) are Vitest. The budget check is in `performance_test.rs`.

## Project Structure

### Documentation (this feature)

```text
specs/036-audit-mode/
├── spec.md
├── plan.md              # this file
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md
│   └── ui-audit.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src-tauri/
├── src/commands/review.rs          # + restore_value_date (input, output, ops, command)
├── src/commands_list.rs            # + "restore_value_date"
├── src/main.rs                     # + the handler
└── tests/
    ├── review_dates_test.rs        # + tests for restore_value_date
    └── performance_test.rs         # + its budget line

src/features/
├── audit/                          # new
│   ├── auditRun.ts                 # pure: the run, steps, moves, marking, undo, counts
│   ├── auditRun.test.ts
│   ├── auditContext.ts             # the context of the shell's runs and a pending start
│   ├── AuditProvider.tsx           # holds them, for the list pages
│   ├── AuditStepContext.tsx        # what the record page in a step tells the run
│   ├── AuditButton.tsx             # Audit, or Resume audit and Start over
│   ├── AuditButton.test.tsx
│   ├── usePendingAuditStart.ts     # the summary's Audit accessories
│   ├── AuditStarter.tsx            # test support: begins a run
│   ├── auditTestSupport.tsx        # test support
│   ├── AuditPage.tsx               # the route: bar + the record page (or the summary)
│   ├── AuditPage.test.tsx
│   ├── AuditBar.tsx
│   ├── AuditSummary.tsx
│   ├── AuditSummary.test.tsx
│   ├── auditWords.ts               # the texts
│   ├── useAuditKeys.ts
│   └── audit.css
├── review/
│   ├── useReviewActions.tsx        # markers: one hook for both actions and their reverts
│   ├── ReviewActions.test.tsx      # new
│   ├── reviewService.ts            # + restoreValueDate
│   └── reviewService.test.ts
├── app/
│   ├── AppShell.tsx                # the audit route, the held runs, the back target, the section
│   ├── navigation.ts               # Route gains { page: "audit"; kind }
│   └── AppShell.test.tsx
├── browse/CollectionPage.tsx       # places AuditButton, with the list's records
├── accessories/AccessoriesPage.tsx # the same
├── firearms/FirearmRecordPage.tsx  # TitleCell's `mark`, the review hook, clearing on Edit
└── accessories/AccessoryRecordPage.tsx

e2e/specs/browse-search.e2e.ts      # + 036 US1, US4, US5
e2e/specs/large-collection.e2e.ts   # + the 1 second check
e2e/specs/locking.e2e.ts            # + 036 US3-4
e2e/screenshots/screens.e2e.ts      # + the bar and the summary
docs/architecture/frontend.md       # + features/audit/
docs/architecture/models-and-services.md  # + restore_value_date beside confirm_value
docs/attack-surface.md              # the command in the ipc-commands Ask
specs/023-value-and-audit-dates/contracts/ui-review-dates.md  # _Amended by spec 036_ notes (§2)
```

**Structure Decision**: a new `features/audit/` beside `slideshow/` (the same kind of shell-held, route-shown session), and the markers in `features/review/`, which already owns the two actions.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`); comment only on an open one.

- **#364**: closed by the pull request (`Closes #364` on its own line near the top). No comment; confirm with `gh pr view <n> --json closingIssuesReferences`. Swap its `needs spec` label for `has spec` when the spec is final.
- **#314** (open, the unused `verificationDue` flag): this work settles nothing. Comment once the pull request is open: "Spec 036 (audit mode, #364) does not read `verificationDue`: the audit follows the list and its *Last verified: Over <period> ago* filter. The flag is still unused." If #314 is closed by then, no comment.
- **#362** (bulk edit, spec 035, another worker): no part settled. No comment.

## Complexity Tracking

No constitution violations.
