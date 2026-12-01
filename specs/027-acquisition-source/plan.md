# Implementation Plan: Acquisition Details

**Branch**: `fm/hoplodex-055-acquisition-source` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

Add an optional `acquisition_type` column to firearms and accessories (upgrade step `0007_acquisition_type`), and make Acquired from (`acquisition_source`) the seventh entry field: `EntryField::AcquisitionSource`, with suggestions, snapping and the control-character rule, capped at 200 characters rather than 100. The same step rebuilds the firearms' and accessories' full-text indexes to hold both values and adds the two indexes the suggestion query reads. Forms, record pages, grouping, export, import, the blank spreadsheet and the seed follow. The import dialog says documents aren't imported either.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added
**Storage**: SQLCipher; one new migration step ([data-model.md](data-model.md))
**Testing**: Rust integration tests on a real database, the release-upgrade test over both stored databases, Vitest, WebdriverIO E2E, the screenshot walk
**Target Platform**: Linux (Flatpak, deb, rpm, AppImage), macOS, Windows
**Performance Goals**: constitution IV at 10,000 + 10,000 records: search and grouping 500 ms, saving 1 s; suggestions 50 ms (004 research.md §5)
**Constraints**: offline; released steps never change
**Scale/Scope**: two columns, two indexes, two full-text indexes rebuilt

## Constitution Check

- **I. Code quality**: reuses 004's entry-field machinery, `text_enum!`, the `Select` and `EntryField` components and the grouping code; the one generalization is a per-field maximum. Pass.
- **II. Testing**: real persistence; placement below. Pass.
- **III. UI consistency**: the same drop-down, combobox, record-page rows and group menu on both kinds of record; the search mismatch between the two pages ends. Pass.
- **IV. Performance**: the suggestion query reads a covering index per table, as the other fields' do; two more grouping keys come from two more selected columns; the full-text rebuild runs once, inside the upgrade. The release `performance_test` covers search, grouping and suggestions. Pass.
- **V. Privacy**: nothing leaves the device that didn't before; export gains one column. Suggestions show recorded names on screen, which the owner accepted (spec Edge Cases). Deleting a record removes its values from suggestions and from the indexes. Pass.
- **Security & data handling**: both values are stored in the encrypted database; no new file, log line or setting holds them (013 FR-016). Pass.

**Attack surface** (`docs/attack-surface.md`): expected unchanged. No new command, capability, dependency or file: `suggest_entries` and `settle_entry` take one more value of the field enum they already take, the two list commands one more grouping value, and import reads one more fixed-list column. `scripts/attack-surface.mjs` (in `npm test`) and the per-PR review confirm it.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `record-firearm.e2e.ts`: choose How acquired and type Acquired from on a firearm, read the record page; the same on an accessory | none: validation has no new error mechanism | US1-1, 3, 5 → Vitest (both forms); US1-2, 4, 6 → Rust (`acquisition_test.rs`) and Vitest (record pages) |
| US2 | none: the upgrade's journey already has its E2E (009), which now runs this step | none | US2-1 → `release_upgrade_test.rs`; US2-2 → same file; US2-3 → Vitest (resumed draft without the new key) |
| US3 | in the US1 journey, the accessory form's source snaps to the firearm's spelling | none | US3-1 to US3-5 → Rust (`entry_suggestions_test.rs`, `acquisition_test.rs`) and Vitest (both forms' settle) |
| US4 | the same journey searches and groups both pages | none | US4-1 to US4-5 → Rust (`acquisition_test.rs`), Vitest (group menus) |
| US5 | none new: `export-import.e2e.ts`'s export-then-import test carries the new column, and its hand-made files name it | none | US5-1 to US5-5 → Rust (`acquisition_test.rs`); US5-6 → Vitest (`ImportDialog.test.tsx`) |

## Project Structure

Changed:

- `src-tauri/src/db/migrations/0007_acquisition_type.sql` (new), `db/mod.rs`
- `src-tauri/src/models/{firearm,accessory}.rs` (the enum, in `firearm.rs`, and the field), `models/mod.rs`
- `src-tauri/src/services/{entry_text,suggestions,spreadsheet,import_template}.rs`
- `src-tauri/src/commands/{firearms,accessories,import_export}.rs`
- `src-tauri/examples/` (seed, showcase, fixtures that build inputs), tests
- `src/features/firearms/`, `src/features/accessories/`, `src/features/browse/types.ts`, `src/features/import-export/`
- `e2e/specs/{record-firearm,export-import}.e2e.ts`
- `docs/architecture/database.md`; one-line amendment notes in specs 001, 004, 006 and 016

Spec 023 merged first with `0006_review_dates`, so this step is `0007`, and it keeps that step's column-limited update triggers (data-model.md).

## Close-out (at pull request time)

- #55: closed by the pull request (`Closes #55`); no comment needed beyond that.
- No other open issue is settled in part by this feature. #24 is related history only; check its state and post nothing unless it is open and this settles part of it (it doesn't).
