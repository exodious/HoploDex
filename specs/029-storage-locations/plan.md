# Implementation Plan: Storage Locations, with Unscheduled Coverage per Location

**Branch**: `fm/hoplodex-016-storage-locations` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md) (GitHub issue #16)

**Waits on**: pull request #308 (spec 026). No implementation starts until it has merged and this branch is rebased onto it. Spec 023 (#298) has merged. If #309 (spec 027) merges first, rebase and re-check the record forms, the spreadsheet columns and the migration number.

## Summary

Add storage locations, give each firearm and accessory one or none, and let each policy's unscheduled coverage apply everywhere or at chosen locations. The backend stores each record's effective location (research §1), works out on every read which in-force policy covers each location, and runs 026's coverage rules once per policy over that policy's records (§2). A new Storage locations page, a bulk move shared with 023's selection bar, location grouping, filtering and search, and the spreadsheet's new columns and fourth table complete it.

## Technical Context

**Language/Version**: Rust 2024 (`src-tauri/`), TypeScript with React 18 (`src/`)

**Primary Dependencies**: as today (Tauri 2, rusqlite with SQLCipher, Radix). None added.

**Storage**: the encrypted database; one new migration step ([data-model.md](data-model.md))

**Testing**: `cargo test` on real databases, Vitest, WebdriverIO E2E, the screenshot walk

**Target Platform**: Linux, macOS, Windows desktop

**Project Type**: desktop app

**Performance Goals**: search and filter within 500 ms and actions within 1 s with 10,000 firearms, 10,000 accessories and 20 locations (SC-004), a move of every selected record included

**Constraints**: no coverage stored per record (001 FR-036); released migration steps never change

**Scale/Scope**: one new page, four new dialogs, one new shared control, seven new commands

## Constitution Check

- **I. Code quality**: no new dependency or layer. One shared control (`MultiSelect`) and one location picker, each used more than once or required by the owner's D4 answer. Pass.
- **II. Testing**: every scenario below has a test on real persistence. Pass.
- **III. UI consistency**: shared dialog, table, choice-card, select, confirm-and-Undo patterns; the one Enter rule; `MultiSelect` joins the shared components. Pass.
- **IV. Performance**: coverage still loads once per read, with one grouping step by location; location names are matched outside SQL; new foreign keys are indexed. Covered by `performance_test.rs`. Pass.
- **V. Privacy and data handling**: location names and notes stay in the encrypted database, are never logged, and the export dialog discloses them (FR-013). Deleting a location removes it. Pass.

Re-checked after design: unchanged.

**Attack surface** (`docs/attack-surface.md`): changed. The new command file is added under the entry that covers the IPC commands, and the import entry covers the fourth table and file. No new capability beyond the seven app commands, no new Cargo feature. `scripts/attack-surface.mjs` checks it.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `browse-search.e2e.ts`: add two locations, set one on a firearm's form (keyboard, the dropdown included), group and filter, move from the selection bar and Undo, delete a location moving its records | Location dialog: duplicate name lands on Name (field error, new form) | US1-3, US1-4, US1-5, US1-6 in `storage_location_test.rs`; forms, dialogs, filter menu in Vitest |
| US2 | `value-insurance.e2e.ts`: two policies limited to two locations, each card's totals, move a firearm, an uninsured reason | Delete refused for a policy's only location (new refusal) | US2-1 to US2-8 in `insurance_status_test.rs` and `insurance_policy_test.rs`; upgrade in `release_upgrade_test.rs`; card, overview, status text and `MultiSelect` in Vitest |
| US3 | `export-import.e2e.ts`: the existing round trip also carries a location | none: import's mechanisms have tests | US3-1 to US3-4 in `policy_spreadsheet_test.rs` and `storage_location_test.rs`, both formats |

The policy form's overlap refusal is an existing field-error mechanism with a test. The screenshot walk gains the Locations page, its dialogs, the open location dropdown and the move dialog.

## Project Structure

### Documentation (this feature)

```text
specs/029-storage-locations/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
├── checklists/requirements.md
└── contracts/  tauri-commands.md, spreadsheet-format.md, ui.md
```

### Source Code

```text
src-tauri/src/
├── db/migrations/NNNN_storage_locations.sql      (new)
├── models/storage_location.rs                    (new)
├── models/{firearm,accessory,insurance_policy}.rs
├── services/storage_locations.rs                 (new: settle, spread, resolve by name)
├── services/{mounts,insurance_status,valuation,spreadsheet,import_template}.rs, import_reader/
├── commands/storage_locations.rs                 (new)
└── commands/{firearms,accessories,insurance,import_export}.rs
src-tauri/{tests,examples}/                       (tests; human seed and import samples)
src/components/MultiSelect.tsx                    (new)
src/features/locations/                           (new: page, dialogs, LocationSelect, service)
src/features/{app,browse,accessories,firearms,insurance,import-export}/
e2e/{specs,screenshots}/
docs/architecture/, docs/attack-surface.md, docs/development/human-testing.md
```

**Structure Decision**: the existing layout, with one new feature folder.

## Close-out (at pull request time)

- **#16**: the pull request says `Closes #16`. Nothing else to post.
- **#315** (selection bar focus): not settled. No comment; list in the pull request's Follow-ups that the new "Move to location…" action shares the behaviour.
- **#31** (import records from other databases), **#30** (restore records from backups), **#285**: nothing settled; no comment.
- Spec 026, 023, 021, 016, 006 and 001: add one-line `_Amended by [spec 029](…)_` notes beside what changed (spec, "Relationship to Other Features").

Check each issue's state before posting anything.

## Complexity Tracking

No violations.
