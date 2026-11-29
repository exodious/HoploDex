# Implementation Plan: Unvalued Items

**Branch**: `fm/hoplodex-057-no-value-items` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/020-unvalued-items/spec.md`

## Summary

The Insurance page already lists the current records with no estimated value, under "Not covered", but nothing beside the coverage bar says that the totals leave them out. This feature adds a quiet line to the coverage overview, under the bar and its legend ("2 firearms and 1 accessory have no estimated value, so these totals leave them out."). It moves the list into a "No estimated value" section of its own, and treats a $0 value as a deliberate value. Only an unset value counts as missing, and a $0 record reads "Valued at $0" where an unset one reads "No value set" (spec.md Clarifications).

It is a frontend change. The backend already leaves a record with no value or $0 out of the warnings and adds it to no total (001 Edge Cases, `services::insurance_status::record_warning`, `services::valuation`). The page derives every count and list from the browse summaries it already holds, which keep an unset value (`null`) apart from $0 (research.md §1, §3). No backend, schema, command, IPC type or spreadsheet changes. A Rust test pins the backend behaviour the page relies on. The human-testing seed gains an active $0 accessory, and 001's spec gets "Amended by" notes.

## Technical Context

**Language/Version**: TypeScript 5 with React 18 (frontend); Rust 2024 (tests and the seed only)

**Primary Dependencies**: none new. The page uses the existing `RecordLinkList`, `describeCounts` and the Insurance page's CSS tokens.

**Storage**: unchanged. SQLCipher, the existing `estimated_value` columns (nullable whole dollars).

**Testing**: Vitest with Testing Library (the page, the lists' coverage cell, the policy card, `coverageStatus`); `cargo nextest` on a real SQLCipher database (the value summary and the browse summaries); WebdriverIO E2E against the built app.

**Target Platform**: the desktop app on Linux, macOS and Windows.

**Project Type**: desktop app (Tauri 2).

**Performance Goals**: the Insurance page opens within the ≤1s action budget at 10,000 records (020 SC-004). The count adds one pass over records the page already filters four times.

**Constraints**: the new line is never shown in the warning style (spec.md Clarifications). Its count is read with its kind (020 FR-009).

**Scale/Scope**: about five frontend files, one Rust test file, the seed, one E2E file and the screenshot walk's existing Insurance shot.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new dependency, component or layer. The line and the section reuse `describeCounts`, `RecordLinkList` and the page's section pattern. PASS.
- **II. Testing**: every scenario has a test at the levels below. The new Rust test runs on a real database, and the journeys run in the real app on its real database. The seed gains an active $0 record for human testing. PASS.
- **III. UX Consistency**: the line is muted text in the overview, as the overview's own empty-state note is. The new section has the same heading, count and list as "Policies" and "Not covered". "Valued at $0" goes in the same muted slot as "No value set" in the Collection and Accessories lists, a policy card and the record's coverage detail, so the three places stay alike. No form or dialog changes. PASS.
- **IV. Performance**: one more linear filter over the records in memory. No new IPC call or query. PASS.
- **V. Privacy**: nothing is stored, logged or sent. PASS.
- **Security gates**: the per-PR AI review runs before the pull request. No persistence change.

**Attack surface** (`docs/attack-surface.md`): unchanged (research.md §6). No command, capability, Cargo feature, file access or helper changes. The page shows values the web view already receives.

**Post-design re-check**: the contract ([contracts/ui-insurance-overview.md](contracts/ui-insurance-overview.md)) adds no component and no command. PASS.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `value-insurance.e2e.ts`, `describe("020 US1 - See that the totals leave out records with no value")`, continuing from the file's earlier stories, whose records all have values. The Insurance page shows no line or section (US1-4). An accessory with no value is recorded through the backend, and a firearm with no value through the Add firearm dialog. The overview's line reads "1 firearm and 1 accessory have no estimated value, so these totals leave them out.", and the section lists both. Activating the accessory's link opens its record (US1-2). The firearm is marked disposed, and the line reads "1 accessory has no estimated value, so these totals leave it out." (US1-3, US1-6). A value is then set on the accessory, and the line and section are gone (US1-4, US1-6). | — (no form, error mechanism or security property changes) | Vitest, `InsurancePage.test.tsx`: US1-1 (the line's text, plural, singular, one kind only; inside the overview region, not in the warning style), US1-2 (the section's heading, count, names, serials and links; "Not covered" holds only uninsured records and is absent without them), US1-3 (disposed records neither counted nor listed), US1-4 (nothing shown), US1-5 (the set-values note, the section listing them), US3-4 (the bar and legend are the same with or without unvalued records). |
| US2 | `value-insurance.e2e.ts`, `describe("020 US2 - A record valued at $0 on purpose")`. An accessory valued at $0 is recorded through the backend, then an unrelated firearm is added through the dialog so the page reloads. The Insurance page shows no line or section (US2-1, US2-3). The Accessories list's row says "Valued at $0" (US2-2), and its record's coverage says "Valued at $0, so there's nothing to check coverage against." (US2-2). | — | Vitest: US2-1, US2-3 (`InsurancePage.test.tsx`), US2-2 (`BrowseList.test.tsx` for the lists' coverage cell, which the Collection and Accessories lists share, `PolicyCard.test.tsx`, `coverage.test.ts`). Rust, `valuation_test.rs`: US2-4 (no warning, adds $0; the browse summaries return `0`, not `null`). |
| US3 | None new: its path is 001 US3's journey in the same file, which runs unchanged and passes (020 SC-003). | — | Rust, `valuation_test.rs`: US3-1 to US3-3 (no warning, not in `uninsured`, nothing added to the total, the subtotals or the blanket total, with and without a blanket policy in force, for unset and $0 records). Vitest: US3-1 (`coverage.test.ts`, the lists' "No value set"), US3-4 (`InsurancePage.test.tsx`). |

## Project Structure

### Documentation (this feature)

```text
specs/020-unvalued-items/
├── spec.md
├── plan.md                            # this file
├── research.md
├── data-model.md                      # no stored data changes
├── quickstart.md
├── contracts/
│   └── ui-insurance-overview.md       # the line, the section and "Valued at $0"
├── checklists/requirements.md
└── tasks.md                           # /speckit-tasks
```

### Source Code

```text
src/features/insurance/InsurancePage.tsx        # the line, the section, unset-only count
src/features/insurance/insurance.css            # .hd-overview__unvalued
src/features/insurance/coverage.ts              # the record's coverage detail for $0
src/features/insurance/PolicyCard.tsx           # "Valued at $0" on a policy card
src/features/browse/CoverageCell.tsx            # "Valued at $0" in both lists
src/features/insurance/InsurancePage.test.tsx
src/features/insurance/coverage.test.ts
src/features/insurance/PolicyCard.test.tsx
src/features/browse/BrowseList.test.tsx         # the lists' coverage cell
src-tauri/tests/valuation_test.rs               # 020 US2-4, US3-1 to US3-3
src-tauri/examples/support/main_collection.rs   # an active $0 accessory
e2e/specs/value-insurance.e2e.ts                # 020 US1, US2
specs/001-firearms-inventory/spec.md            # _Amended by_ notes
```

**Structure Decision**: the existing layout. The page keeps deriving its coverage picture from the collection store, where the redesign put it, and the backend stays as it is.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`), and comment only on an open one.

- **#57** (this feature): the pull request says `Closes #57`. No comment.
- **#56** (the review of feature 006 that raised it): closed. No comment.
- **#243** (when each value was last updated), **#244** (when each item was last physically verified) and **#45** (sort the collection by value), all open: spec 020 names them in "What this leaves out" and settles no part of them. No comment.

## Complexity Tracking

None.
