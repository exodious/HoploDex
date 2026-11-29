# Implementation Plan: Value and Verification Dates

**Branch**: `fm/hoplodex-243-244-value-and-audit-dates` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/023-value-and-audit-dates/spec.md`

## Summary

Every firearm and accessory gains two days:

- when its estimated value was last updated (#243);
- when it was last physically verified (#244).

**The upgrade** adds them as nullable `YYYY-MM-DD` columns, so existing records start "not recorded" and "never verified". It also adds two per-database periods to the collection settings, both a year (research.md §1).

**The value date is set in the record's own save:**

- a set or changed amount makes it today, unless the form or the spreadsheet gives another day;
- an unchanged amount keeps it;
- a cleared amount clears it.

This covers the forms and both kinds of import with one rule (research.md §2).

**New commands:**

- **Still current** and **Mark verified** are their own commands (`confirm_value`, `mark_verified`). Mark verified includes everything mounted below each record.
- **Undo** (`restore_verified`) puts back the previous days `mark_verified` returned (research.md §3).

**Marking from the lists:** a general row selection with a bar above the list, on both list pages and in both views (research.md §7), built so later bulk actions can join it.

**Where the dates show:**

- **Record page:** the title block shows both dates, aligned with its other fields (research.md §8).
- **Forms:** they gain a "Value and verification" section (research.md §9).
- **Database settings:** it gains a "Reviews" section for the periods (research.md §10).
- **Insurance page:** it gains a quiet line counting values older than the period (research.md §11).
- **Spreadsheet:** it gains `value_updated` and `last_verified` (research.md §12).

**Out of date** is worked out once, in Rust, from the periods, and carried on each list summary (research.md §5).

**After rebasing onto 021 and 022:** the Filter menu gains "Value updated" and "Last verified" ("Any" or "Over <period> ago"), the Sort by menu gains both dates (oldest first, undated first), and the lists show the dates' lines (research.md §6). Everything else is built first (research.md §15).

## Technical Context

**Language/Version**: Rust 2024 (backend), TypeScript 5 with React 18 (frontend)

**Primary Dependencies**: none new. `chrono` (already a dependency) for the local day and month arithmetic; the existing `Checkbox`, `Select`, `DateField`, `Button`, `Menu` components.

**Storage**: SQLCipher. One new upgrade step adding four columns (data-model.md).

**Testing**: `cargo nextest` on real SQLCipher databases (ops, list, import/export, upgrade of the stored 0.1.0 and 0.1.1 databases, performance at 10,000 records); Vitest with Testing Library; WebdriverIO E2E against the built app; the screenshot walk on Linux, macOS and Windows.

**Target Platform**: the desktop app on Linux, macOS and Windows.

**Project Type**: desktop app (Tauri 2).

**Performance Goals**: each list, filter and sort within 500 ms at 10,000 records; Mark verified and Undo within 1 s for any selection up to 10,000; the Insurance page within 1 s (spec FR-022, SC-003).

**Constraints**:

- The step is new and never edits a released one (`released.txt`).
- Log lines carry no counts and no dates (`logging.rs`).
- Every argument is checked in Rust: list sizes, ids in the open database, days.
- The title block stays aligned on every OS (the owner's request, spec SC-007).

**Scale/Scope**:

- **Backend:** about 12 files, and 1 new service and 1 new command module.
- **Frontend:** about 15 files, and 2 new modules (selection, bar).
- **E2E:** 4 files.
- **Other:** the seed and the screenshot walk.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality:**
  - no new dependency;
  - one service module (`review_dates`) and one command module (`review`), each with one job;
  - the selection is general, not verification-specific, so later bulk actions reuse it rather than copy it.

  PASS.
- **II. Testing:**
  - every scenario has a test at the levels below;
  - persistence is tested on real databases, and the upgrade against the stored release databases;
  - the seed gains records with both dates and a non-default period (CLAUDE.md, `human_seed_coverage_test`).

  PASS.
- **III. UX Consistency:**
  - the new form fields use `DateField` in the forms' grid, as Date acquired does;
  - the settings use the Locking section's `Select` pattern;
  - the menus extend 021's and 022's;
  - the record page's note is the stamp's muted style;
  - the selection bar uses the banner's layout and the shared buttons;
  - the Insurance line copies 020's.

  The owner's "Mark verified" and "Still current" are `hd-link` buttons, as the record page's other in-panel actions ("Edit", "Add") are. Bulk edits confirm (constitution III): a selection's Mark verified asks first with `ConfirmDialog`, a non-destructive question since Undo restores (research.md §7). PASS.
- **IV. Performance:**
  - the list statement gains comparisons on rows it already reads (research.md §6);
  - bulk marking is one statement per kind in one transaction, measured at 10,000, with the trigger narrowing ready if needed (research.md §4).

  PASS.
- **V. Privacy:** the dates are collection data like the acquisition date. They stay in the encrypted database and the spreadsheet the user exports, and are never logged. PASS.
- **Security & data handling:**
  - the step keeps every row and value;
  - the upgrade's backup is unchanged;
  - new commands are scoped and bounded;
  - import reads the new cells through the helper as it reads the others.

  PASS.

**Attack surface** (`docs/attack-surface.md`):

- **ipc-commands:** the **Code** list gains `src-tauri/src/services/review_dates.rs`, and the entry gains an **Ask** on `mark_verified`/`restore_verified`'s bounds, session checks and date checks.
- **import-export:** its **Ask** on bounded dates names the two new columns.

Reasoning is in research.md §14.

**Post-design re-check**: the contracts ([tauri-commands](contracts/tauri-commands.md), [spreadsheet-format](contracts/spreadsheet-format.md), [ui-review-dates](contracts/ui-review-dates.md)) add no unscoped command, no capability and no Cargo feature. PASS.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `value-insurance.e2e.ts`, `describe("023 US1 - See How Old a Value Is")`. Add a firearm with a value through the dialog, and its record shows "Updated <today>" (US1-1). Choose Still current on a record seeded through the backend with an older date: today (US1-4). Edit the amount, and Value updated fills in with today; set it to an earlier day and save, and the record shows that day (US1-3, US1-7). | The forms' field-error mechanism already has its E2E test. "Value updated needs an estimated value." is also checked in the form, so it needs none (Vitest). | Rust, `review_dates_test.rs`: US1-1 to US1-6 (every row of data-model.md's table, $0, a notes-only edit, disposal and restore leave the date), FR-010 (future and malformed days refused). Vitest: US1-7 (`FirearmForm.fields.test.tsx`, `AccessoryForm.test.tsx`: fills in, reverts, clears), US1-8 (`FirearmRecordPage.test.tsx`: the note sits in the Replacement value cell; Last verified is its own cell). Screenshots: US1-8 on three OSes. |
| US2 | `value-insurance.e2e.ts`, `describe("023 US2 - Find the Values Most in Need of a Fresh Look")`. The Insurance page's line with records seeded through the backend at several ages (US2-3). After 021 and 022: in `browse-search.e2e.ts`, filter Value updated: Over a year ago and sort by Value updated (US2-1, US2-2). | — | Rust: US2-1 and US2-2 (`list_firearms_test.rs`: the flags, then the filter and every order), US2-5 (`export_test.rs`, "Current results"). Vitest: US2-3 (`InsurancePage.test.tsx`: wording, singular, kinds, hidden at zero, disposed left out), US2-4 (`CollectionPage.test.tsx`, Reset all). |
| US3 | `browse-search.e2e.ts`, `describe("023 US3 - Record a Physical Check of the Collection")`. Tick two rows by keyboard (Tab, Space), choose Mark verified, then Undo, and check the records' pages (US3-2, US3-3). Mark one verified from its record page; its mounted accessory's page shows the day too (US3-1, US3-4). | — | Rust, `review_dates_test.rs`: US3-3 (previous days returned and restored), US3-4 (mounted at depth 2, repeats marked once), US3-5 (disposed left out, all-disposed refused), the bounds and unknown ids (NOT_FOUND, nothing changed). Vitest: `SelectionBar.test.tsx` and `selection.test.ts` (US3-2, US3-5 the disabled state, US3-6 Select all over undrawn rows and dropping records no longer listed, US3-7 cleared on leaving), `BrowseTiles.test.tsx` (US3-8), `FirearmRecordPage.test.tsx` (US3-9 no actions on a disposed record). |
| US4 | `browse-search.e2e.ts`, `describe("023 US4 - Choose How Old Is Too Old")`. Set both periods in Database settings and save. The Insurance line's words follow (US4-1, US4-2 words), and after 021 the Filter menu's words follow too. | — | Rust, `review_dates_test.rs`: US4-1 (12 and 12 in new and upgraded databases), US4-2 (the cutoffs for every period, Feb 29), US4-4 (kept in the database), refused values. Vitest: `DatabaseSettingsDialog.test.tsx` (the section, saved with Save, the 014 markers), US4-3 (`CollectionPage.test.tsx`, reload after saving). |
| US5 | `accessories-browse.e2e.ts`, `describe("023 US5 - The Same on the Accessories Page")`. Tick an accessory, Mark verified; its record shows the day and Still current works (US5-1). After 021 and 022: its filter (US5-2). | — | Rust: the same tests run for accessories (`review_dates_test.rs`, `list_accessories_test.rs`). Vitest: `AccessoriesPage.test.tsx`, `AccessoryRecordPage.test.tsx`. |
| US6 | `export-import.e2e.ts`, `describe("023 US6 - Dates Travel With the Spreadsheet")`. Export, then import the file back replacing every record; the records' dates are unchanged (US6-1, SC-006). | — | Rust, `import_export_test.rs` and `export_test.rs`: US6-1 to US6-6 (every row of contracts/spreadsheet-format.md's table, an old spreadsheet without the columns, a workbook date cell); `import_template_test.rs` (the blank spreadsheet's columns and notes). |
| — | The screenshot walk (`e2e/screenshots/screens.e2e.ts`) gains: the collection with two rows ticked and the bar; Database settings scrolled to Reviews. The record page and Insurance shots already exist and show the rest. | — | The upgrade: `release_upgrade_test.rs` (`declared_change` for the step), `upgrade_steps_test.rs` (the step's rules). Performance: `performance_test.rs` (filters, sorts, Mark verified and Undo at 10,000). |

## Project Structure

### Documentation (this feature)

```text
specs/023-value-and-audit-dates/
├── spec.md
├── plan.md                         # this file
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── tauri-commands.md
│   ├── spreadsheet-format.md
│   └── ui-review-dates.md
├── checklists/requirements.md
└── tasks.md                        # /speckit-tasks
```

### Source Code

```text
src-tauri/src/db/migrations/0005_review_dates.sql   # the step (research.md §1 on its number)
src-tauri/src/db/migrations/README.md
src-tauri/src/db/mod.rs                             # MIGRATIONS
src-tauri/src/models/firearm.rs                     # input fields, validation, Firearm
src-tauri/src/models/accessory.rs
src-tauri/src/models/database.rs                    # CollectionSettings.review, ReviewSettingsInput
src-tauri/src/services/review_dates.rs              # periods, cutoffs, flags (new)
src-tauri/src/services/mod.rs
src-tauri/src/commands/review.rs                    # confirm_value, mark_verified, restore_verified (new)
src-tauri/src/commands/mod.rs
src-tauri/src/commands/firearms.rs                  # the save rule, get/list fields
src-tauri/src/commands/accessories.rs
src-tauri/src/commands/databases.rs                 # collection_settings, update_review_settings
src-tauri/src/commands/import_export.rs             # read and write the columns
src-tauri/src/services/spreadsheet.rs               # the columns
src-tauri/src/services/import_template.rs           # the blank spreadsheet's notes
src-tauri/src/main.rs, src-tauri/src/commands_list.rs, src-tauri/capabilities/default.json
src-tauri/permissions/autogenerated/*.toml          # generated by build.rs
src-tauri/examples/human_seed.rs, src-tauri/examples/support/main_collection.rs
src-tauri/tests/review_dates_test.rs (new), integration.rs, list_firearms_test.rs,
  list_accessories_test.rs, export_test.rs, import_export_test.rs, import_template_test.rs,
  release_upgrade_test.rs, performance_test.rs

src/features/firearms/FirearmRecordPage.tsx, record.css, FirearmForm.tsx, types.ts, firearmsService.ts
src/features/accessories/AccessoryRecordPage.tsx, AccessoryForm.tsx, AccessoriesPage.tsx, types.ts
src/features/browse/selection.ts (new), SelectionBar.tsx (new), GroupedTable.tsx, BrowseList.tsx,
  BrowseTiles.tsx, CollectionPage.tsx, collection.css, types.ts, reviewWords.ts (new)
src/features/review/reviewService.ts (new: the three commands' wrappers)
src/features/databases/DatabaseSettingsDialog.tsx, databasesService.ts, types.ts
src/features/insurance/InsurancePage.tsx
e2e/specs/value-insurance.e2e.ts, browse-search.e2e.ts, accessories-browse.e2e.ts, export-import.e2e.ts
e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/ (the commands, the selection)
specs/001-…, 003-…, 006-…, 015-…, 020-… (and 021, 022 once merged): _Amended by_ notes
```

**Structure Decision**: the existing layout. The rules live in the backend's `ops` and the new `review_dates` service. The selection lives in `browse/`, which both list pages already import from.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`), and comment only on an open one.

- **#243 and #244** (this feature): the pull request says `Closes #243` and `Closes #244`. No comment.
- **#16** (storage locations): open. Comment that 023 records when each item was last verified (`verified_on`, a day per record) and its row selection, which an audit by location can build on; nothing about locations is settled.
- **#45** (sort): closed by 022 if merged by then; no comment. If still open, no comment either (022 settles it, not this).
- **#57** (no estimated value): closed by 020. No comment.

## Complexity Tracking

None.
