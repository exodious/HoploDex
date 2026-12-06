# Implementation Plan: Bulk Edit the Selected Records

**Branch**: `fm/hoplodex-362-bulk-edit` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md) (GitHub issue #362)

**Answered by the owner**: FR-011 (what a Type change does to a recorded Action, Barrel length and Capacity), FR-012 (Caliber and Cartridge in one dialog) and FR-013 (Make and Model on accessories) were answered as choices 13 to 15 ("1 recommended"), and choice 16 (speed of an edit of a searchable field) as "2 recommended"; [research.md](research.md) §6 to §9 record how each is built.

## Summary

Add **Edit…** to the selection bar. It opens one dialog whose fields are each ticked to change; the backend applies the ticked values to every selected record by running each record through the same checks and the same write the edit form uses, so a bulk edit can't do what the form refuses. Records the form would refuse, disposed records and records that lack a field are left out and counted. A preview command gives the dialog its live counts with no write; the apply is one all-or-nothing step; Undo puts each changed record's ticked fields back from values the page holds, as Mark verified's and Move to location's do. No new storage, no migration, no dependency.

## Technical Context

**Language/Version**: Rust 2024 (`src-tauri/`), TypeScript with React 18 (`src/`)

**Primary Dependencies**: as today (Tauri 2, rusqlite with SQLCipher, Radix). None added.

**Storage**: the encrypted database, unchanged: no new column, table or migration. An edit writes the columns the edit form writes.

**Testing**: `cargo test` on real databases, Vitest, WebdriverIO E2E, the screenshot walk

**Target Platform**: Linux, macOS, Windows desktop

**Project Type**: desktop app

**Performance Goals**: with 10,000 firearms and 10,000 accessories, the dialog's counts and the apply each within 1 s for 10,000 selected records (SC-004); the budget test measures both

**Constraints**: a bulk edit never accepts what the form refuses (SC-001); the edit is atomic; no record value, name or count reaches a log

**Scale/Scope**: three commands, one dialog, one service file, one change to `SelectionBar`; the form's checks are split out of two update functions so they can run without the write

## Constitution Check

- **I. Code quality**: no new dependency or layer. The form's checks are extracted, not copied, so the form and the bulk edit share them. Pass.
- **II. Testing**: each scenario has a test on real persistence (Test Levels). Pass.
- **III. UI consistency**: the shared dialog, form grid, checkbox, select and entry fields; the one Enter rule; the dialog is the confirmation as Move to location's is, with a count line and Undo. Pass.
- **IV. Performance**: counts and apply are measured at 10,000 records (SC-004). The work is one pass over the records with the form's own queries; if it exceeds the budget the plan batches the per-record queries (research §9) before the PR. Pass: measured at 10,000 records (research.md §9), with the owner's choice 16 A for fields the search index holds.
- **V. Privacy and data handling**: nothing leaves the device and nothing new is stored; log lines hold no values or counts (FR-016). Pass.

Re-checked after design: unchanged.

**Attack surface** (`docs/attack-surface.md`): changed. Three new scoped commands in `commands/bulk_edit.rs`; each checks its arguments in Rust (a record count of 1 to `review::MAX_RECORDS`, every record present, a known set of fields each at most once, each value as the form checks it) and writes only the columns of the fields named. No new capability, no new Cargo feature. `scripts/attack-surface.mjs` checks it.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `browse-search.e2e.ts`: select firearms on the Collection page, Edit…, set Condition and Acquired from, Apply, check a record, Undo | none: the Accessories page's bar is the same component | US1-1 to US1-6 in `bulk_edit_test.rs` (firearms and accessories, set, clear, Undo) and `SelectionBar.test.tsx` / `BulkEditDialog.test.tsx` (ticking, Apply enabled, the result line) |
| US2 | covered by the journey above (counts line, disposed record left out) | none | US2-1 to US2-5 in `bulk_edit_test.rs` (counts equal what apply does; atomic on failure) and `BulkEditDialog.test.tsx` (the count line, disabled Apply) |
| US3 | one journey: set Type, Action and Cartridge on several firearms and see a Suppressor left out | none | US3-1 to US3-6 in `bulk_edit_test.rs` (every rule is the form's: SC-001's comparison test), `BulkEditDialog.test.tsx` (action choices follow the type, caliber hints) |

SC-001 is a Rust test that, for each field and a spread of records, runs the bulk edit and the form's update on a copy and compares the stored rows. The screenshot walk gains the Edit… dialog (empty, with fields ticked, and with left-out counts) and the bar's result line.

## Project Structure

### Documentation (this feature)

```text
specs/035-bulk-edit/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── checklists/requirements.md
└── contracts/  tauri-commands.md, ui.md
```

### Source Code

```text
src-tauri/src/
├── commands/bulk_edit.rs                         (new: preview, apply, restore)
├── commands/{firearms,accessories}.rs            (the form's checks split out of update_*_excusing)
├── commands/mod.rs, commands_list.rs, main.rs    (registration)
src-tauri/tests/bulk_edit_test.rs, integration.rs, performance_test.rs
src/features/bulkEdit/                            (new: dialog, service, types, words)
src/features/browse/SelectionBar.tsx              (Edit… and its result)
e2e/{specs/browse-search.e2e.ts, screenshots/screens.e2e.ts}
docs/architecture/, docs/attack-surface.md
```

**Structure Decision**: the existing layout, with one new feature folder and one new command file.

## Close-out (at pull request time)

- **#362**: the pull request says `Closes #362`. Swap `needs spec` for `has spec` when the spec is final.
- **#364** (spec 036, audit mode and Undo for Mark verified and Still current) and **#361** (spec 034, has-documents filter): nothing settled; no comment. Both touch the selection bar or the list filters, so reconcile on merge.
- Spec 023: add one-line `_Amended by [spec 035](…)_` beside FR-007's selection bar.

Check each issue's state before posting anything.

## Complexity Tracking

No violations.
