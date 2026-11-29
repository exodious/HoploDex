---

description: "Tasks for 020 unvalued items"
---

# Tasks: Unvalued Items

**Input**: Design documents from `specs/020-unvalued-items/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ui-insurance-overview.md, quickstart.md

**Tests**: The constitution's Testing Standards principle is NON-NEGOTIABLE. Every user story's test tasks come first and are expected to fail, then the implementation makes them pass. Each runs at the level plan.md's Test Levels gives it. 001 US3's tests stay as they are and must keep passing (SC-003).

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1, US2, US3)
- In this file, bare IDs (FR-001, US1, T012) mean 020's. In code, comments and test names, cite them as `020 FR-001`, `020 US1-2`, `020 research.md §3`; `npm test` fails on a bare one.

---

## Phase 1: Setup (the before shots)

**Purpose**: Take the before shots while the code is still `origin/main`'s.

- [x] T001 On Linux (the dev container), with the source as `origin/main` has it, run `npm run build && npm run screenshots` and keep `09-insurance-*` and `50-accessories-grouped-by-mounted-on-*` (light and dark) as the before shots, outside the repository.

---

## Phase 2: Foundational

**Purpose**: None. The stories share no new code: each changes its own lines of the files plan.md lists.

---

## Phase 3: User Story 1 - See that the totals leave out records with no value (Priority: P1) 🎯 MVP

**Goal**: The coverage overview's quiet line, and the "No estimated value" section (FR-002, FR-003, FR-005, FR-006, FR-009).

**Independent Test**: With valued and unvalued current firearms and accessories, a disposed unvalued firearm and a blanket policy covering everything valued, the overview's line gives the right counts, the section lists the right records with links, and the disposed one is in neither.

### Tests for User Story 1

- [x] T002 [P] [US1] Vitest in src/features/insurance/InsurancePage.test.tsx, `describe("InsurancePage: records with no estimated value (020 US1)")`, each test citing its scenario:
  - US1-1: with 2 firearms and 1 accessory unset, the region "Coverage of the collection's value" contains "2 firearms and 1 accessory have no estimated value, so these totals leave them out."; with 1 accessory only, "1 accessory has no estimated value, so these totals leave it out."; with 1 firearm only, "1 firearm has no estimated value, so these totals leave it out." The line has class `hd-overview__unvalued` and no warning class or badge.
  - US1-2: the region named by the "No estimated value" heading shows the count, the note "Coverage can't be checked until a value is set.", each record's name as a link and its serial; activating a link opens its record. "Not covered" lists only "Uninsured", and is absent when nothing is uninsured.
  - US1-3: a disposed unset firearm is neither counted nor listed.
  - US1-4: with every current record valued, no line and no section.
  - US1-5: with no current record valued, the note "Set estimated replacement values on your firearms and accessories to see how much of the collection is covered." and the section, and no line.
  - US3-4: the bar's segments and the legend's text are the same with the unvalued records as without them.
- [x] T003 [P] [US1] The E2E journey, `describe("020 US1 - See that the totals leave out records with no value")`, in e2e/specs/value-insurance.e2e.ts, after the file's other stories (whose records all have values):
  - The Insurance page has no `.hd-overview__unvalued` and no "No estimated value" section (US1-4).
  - Record an accessory with no value through `createAccessory` (e2e/support/accessories.ts), then add a firearm with no value through the Add firearm dialog (`addFirearm` without `valueDollars`), which reloads the collection.
  - The line reads "1 firearm and 1 accessory have no estimated value, so these totals leave them out." and the section lists both (US1-1, US1-2). Activating the accessory's link opens its record (US1-2).
  - Mark the firearm disposed. The line reads "1 accessory has no estimated value, so these totals leave it out." (US1-3, US1-6).
  - Edit the accessory's "Estimated replacement value" to 50. The line and the section are gone (US1-4, US1-6).

### Implementation for User Story 1

- [x] T004 [US1] In src/features/insurance/InsurancePage.tsx (contracts/ui-insurance-overview.md §1, §2):
  - count `active.filter((r) => r.estimatedValue == null)` (FR-001), and pass `kinds(unvalued)` to `CoverageOverview` as `unvalued: RecordCounts`;
  - after the legend, when the count is above zero, render `<p className="hd-overview__unvalued">{describeCounts(unvalued)} {has|have} no estimated value, so these totals leave {it|them} out.</p>`;
  - show "Not covered" only when there are uninsured records, with only the "Uninsured" list;
  - add a `section.hd-insurance-section` labelled by its `h2` "No estimated value", with the count in `hd-section-title__count`, holding `RecordLinkList` with the note "Coverage can't be checked until a value is set." and no title.

  In src/features/insurance/insurance.css, add `.hd-overview__unvalued`: no margin but `var(--space-4)` above, `padding-top: var(--space-3)`, `border-top: 1px dashed var(--rule-strong)`, `color: var(--ink-2)` (research.md §2). Update `RecordLinkList`'s doc comment in src/features/insurance/PolicyCard.tsx (it no longer serves only "Not covered").

**Checkpoint**: T002 and T003 pass.

---

## Phase 4: User Story 2 - A record valued at $0 on purpose (Priority: P2)

**Goal**: $0 is a deliberate value: not counted or listed, and shown as "Valued at $0" (FR-001, FR-007).

**Independent Test**: A current accessory valued at $0 and one unset: only the unset one is counted and listed, and the $0 one reads "Valued at $0" in the list, on a policy card and on its record.

### Tests for User Story 2

- [x] T005 [P] [US2] Vitest:
  - src/features/insurance/InsurancePage.test.tsx: US2-1 (a $0 accessory and an unset one: only the unset one counted and listed), US2-3 (every record without a positive value is $0: no line, no section).
  - src/features/browse/BrowseList.test.tsx: US2-2 and US3-1, the coverage cell reads "Valued at $0" for `0` and "No value set" for `null`.
  - src/features/insurance/PolicyCard.test.tsx: US2-2, a scheduled $0 record reads "Valued at $0", an unset one "No value set".
  - src/features/insurance/coverage.test.ts: US2-2, the detail for `0` is "Valued at $0, so there's nothing to check coverage against.", for `null` "Add an estimated value to check coverage.", the label and neutral tone the same (US3-1).
- [x] T006 [P] [US2] Rust in src-tauri/tests/valuation_test.rs, on a real database (US2-4, US3-1 to US3-3, FR-004): an unset and a $0 firearm and accessory, unscheduled, with no blanket policy in force: none is in `uninsured`, the totals and both subtotals are those of the valued records alone, and the browse summaries (`list_firearms`, `list_accessories` ops) give `insuranceWarning` "none" and `estimatedValue` `null` and `0`, kept apart. Then with a blanket policy in force: the blanket total is the valued records' alone, and none is warned about.
- [x] T007 [P] [US2] The E2E journey, `describe("020 US2 - A record valued at $0 on purpose")`, in e2e/specs/value-insurance.e2e.ts, after T003's: record a Sling valued at $0 through `createAccessory`, then add a valued firearm through the dialog to reload the collection. The Insurance page has no line and no section (US2-1, US2-3). On the Accessories page the sling's row says "Valued at $0" (US2-2). Its record's Coverage panel says "Valued at $0, so there's nothing to check coverage against." (US2-2).

### Implementation for User Story 2

- [x] T008 [P] [US2] In src/features/browse/CoverageCell.tsx, `null` → "No value set", `0` → "Valued at $0" in the same muted `hd-coverage-note` span.
- [x] T009 [P] [US2] In src/features/insurance/PolicyCard.tsx's scheduled table, the muted status reads "Valued at $0" for `0` and "No value set" otherwise.
- [x] T010 [P] [US2] In src/features/insurance/coverage.ts's `coverageStatus`, the no-value detail is "Add an estimated value to check coverage." for `null` and "Valued at $0, so there's nothing to check coverage against." for `0`.

**Checkpoint**: T005 to T007 pass.

---

## Phase 5: User Story 3 - The coverage checks and the totals don't change (Priority: P1)

**Goal**: Nothing about the warnings or totals moves (FR-004, FR-008, SC-003).

**Independent Test**: 001 US3's journey and its Rust and Vitest tests pass unchanged, and T006 and T002's US3-4 test pass.

- [x] T011 [US3] Run `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^valuation_test::/) | test(/^insurance_status_test::/) | test(/^list_accessories_test::/)'` and `npx vitest run src/features/insurance`. Every test that existed before this feature passes without a change to it.

---

## Phase 6: Polish & Cross-Cutting Concerns

- [x] T012 [P] Add one-line `_Amended by [spec 020](../020-unvalued-items/spec.md): …_` notes in specs/001-firearms-inventory/spec.md beside:
  - the Edge Case "How does the system treat a firearm with an estimated replacement value of zero or unset…" (settled by 020 FR-001 and FR-004);
  - FR-024 (a record with no value or $0 is not treated as uninsured or under-insured, including when no blanket policy is in force);
  - FR-015 (the value summary says how many current records have no estimated value, and lists them in their own section).
- [x] T013 [P] In src-tauri/examples/support/main_collection.rs's `seed_mounts`, add an active Sling "Aero Precision" "Factory sling" with `estimated_value: Some(0)`, mounted on the "Range carbine" (research.md §5), with a comment citing 020 US2. Then run `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf -E 'test(/^human_seed_coverage_test::/)'`.
- [x] T014 Confirm docs/attack-surface.md is unchanged (research.md §6) and docs/architecture/ needs no change: `npm test` runs `scripts/attack-surface.mjs` and `scripts/citations.mjs`, and must pass with no edit to them.
- [x] T015 On Linux (the dev container), run the whole gate: `npm run lint`, the Rust format check and clippy as docs/development/lint.md says, `cargo nextest run --manifest-path src-tauri/Cargo.toml --features test-kdf`, `npm test`, `npm run build && npm run test:e2e`, and the dependency and license audit.
- [x] T016 On Linux (the dev container), run `npm run build && npm run screenshots` and keep `09-insurance-*` and `50-accessories-grouped-by-mounted-on-*` as the after shots.
- [x] T017 [P] On macOS (the VM, under its lock, in the task's folder), run quickstart.md's automated checks: the `valuation_test` and `human_seed_coverage_test` Rust tests, the four Vitest files, and `e2e/specs/value-insurance.e2e.ts` after a build.
- [x] T018 [P] On Windows (the VM, under its lock, in the task's folder), do the same as T017.
- [x] T019 Push the before and after shots to an evidence branch (docs/development/screenshots.md), and write the PR description's `## Screenshots` section: the Insurance page and the Accessories page, before and after.
- [ ] T020 At pull request time, do plan.md's Close-out: `Closes #57` in the description. Check #243, #244 and #45 are still open, and leave them without a comment.

---

## Dependencies & Execution Order

- **Setup (T001)**: first, while the code is `origin/main`'s.
- **US1 (T002 to T004)**: T002 and T003 first, then T004.
- **US2 (T005 to T010)**: independent of US1 except that T005's and T007's InsurancePage and E2E parts expect US1's line and section to exist (they check them absent). T008 to T010 are different files.
- **US3 (T011)**: after US1 and US2.
- **Polish (T012 to T020)**: T012 and T013 any time. T015 to T018 need the implementation done. T019 needs T001 and T016.

## Parallel Example

```bash
# Tests first, in parallel (different files):
Task: "T002 Vitest in src/features/insurance/InsurancePage.test.tsx"
Task: "T006 Rust in src-tauri/tests/valuation_test.rs"
Task: "T003 and T007 E2E in e2e/specs/value-insurance.e2e.ts"
# Then T004 and T008 to T010 in parallel (different files).
```

## Implementation Strategy

1. Take the before shots (T001) while the code is `origin/main`'s.
2. US1 is the MVP: the line and the section.
3. US2 is a few lines in three display places, plus the count's `== null`.
4. US3 adds no code: it is the check that nothing else moved.
5. Polish: the 001 notes, the seed, the whole gate, the after shots, and the runs on the macOS VM and the Windows VM.
