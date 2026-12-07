# Implementation Plan: Import Links

**Branch**: `fm/hoplodex-285-import-links` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/038-import-links/spec.md`

## Summary

A firearm or accessory table of an import may have an optional `label` column. An accessory's (or a firearm's) `mounted_on` that isn't a record ID is looked up among the labels of this import's rows, and the record is mounted on the one row that has it; no row, a failed row, or several rows is a warning and the record is saved unmounted. The blank spreadsheet gets the column, last, in both tables, and its `record_id` and `mounted_on` notes describe linking by label. Export, the schema and every limit are unchanged.

- **Backend.** `spreadsheet.rs` reads `label` into `RawImportRow` and `RawAccessoryRow` (`IMPORT_ONLY_COLUMNS`, research.md §5). `import_export.rs` records each firearm and accessory row's label beside `land` (`Run::note_label`), keeps the labels with `outcomes` in one `Outcomes` struct that `resolve_mounts` and the stored `ImportSession` take, and `resolve_mounts` looks a non-ID `mounted_on` up there (research.md §2, §4, §6). `import_template.rs` adds the column and the notes.
- **Frontend.** `ResolveResult.replacedWarnings` (`types.ts`) names the warnings a mount made again replaces, and `ImportDialog.tsx` drops them before it appends the new ones (FR-010). The label warnings themselves are text in the report the dialog already shows. `.hd-tally` stops shrinking so a long report doesn't squeeze the counts (`importExport.css`).
- **Docs.** 006's and 015's contracts and 015's spec get `_Amended by_` notes; `docs/architecture` is checked for the import description.

## Technical Context

**Language/Version**: Rust (stable, edition per `src-tauri/Cargo.toml`); TypeScript only for `replacedWarnings` in the import dialog (see Frontend)

**Primary Dependencies**: none new (`std::collections::HashMap`)

**Storage**: none; no schema change, no migration (data-model.md)

**Testing**: `cargo nextest` integration tests on real SQLCipher databases (`accessory_spreadsheet_test.rs`, `human_seed_coverage_test.rs`) and the unit tests of `import_template.rs` and `spreadsheet.rs`; WebdriverIO E2E (`export-import.e2e.ts`)

**Target Platform**: Linux (incl. Flatpak), macOS, Windows desktop

**Project Type**: desktop app (Tauri)

**Performance Goals**: the import's time at 25,000 rows a table is unchanged (spec SC-004; research.md §4): a hash insert per labelled row and a lookup per label reference, no statement.

**Constraints**: no new limit (owner); nothing a row holds logged (013 FR-016); export unchanged.

**Scale/Scope**: two raw row structs, one map in the import run, one lookup branch in `resolve_mounts`, the template's two tables and four notes.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality**: no new module or crate. The labels join the run beside `outcomes`; `IMPORT_ONLY_COLUMNS` mirrors `EXPORT_ONLY_COLUMNS`. PASS.
- **II. Testing**: every scenario is placed below; tests run on real databases and real files. PASS.
- **III. UX Consistency**: the user-facing text is the blank spreadsheet's notes and the report's warnings, worded as the existing ones. No form or dialog in CLAUDE.md's list changes. PASS.
- **IV. Performance**: research.md §4: no query added. PASS.
- **V. User Privacy**: a label is held in memory only and never written or logged (spec FR-004). PASS.
- **Security gates**: attack surface below; the per-PR AI review runs before the PR. Persistence: nothing is written that wasn't.

**Attack surface** (`docs/attack-surface.md`): unchanged (research.md §7). One more text cell is read by the import reader and compared in memory.

## Test Levels

| Story | E2E journey | Scenarios tested in Rust |
|-------|-------------|--------------------------|
| US1 | `export-import.e2e.ts`: a blank CSV template filled with a firearm labelled and an accessory naming it, no `record_id`, imports 2 added and the accessory shows mounted | US1-1 to US1-7 → `accessory_spreadsheet_test.rs` (both orders, letter case and spaces, a firearm on an accessory, three accessories on one, a workbook and CSV pair, the label not stored or exported) |
| US2 | — | US2-1 to US2-8 → `accessory_spreadsheet_test.rs` (no row, a failed row, two rows, disposed host and loop with a label, a matched conflict row skipped, overwritten and duplicated, a conflict row's own label, a host only the duplicate can or can't be, a record moved since) |
| US3 | the existing 015 US2 journey, which uses an ID, passes unchanged | US3-1 to US3-4 → the 006 tests in `accessory_spreadsheet_test.rs` (the "not a record ID" case changes wording), an ID-shaped label, a sheet without the column, and the round trip |
| US4 | — | US4-1 → `import_template.rs` unit tests (the columns, order, no change to the other tables); US4-2, US4-3 → its note tests (the three notes name the label and none asks for a made-up ID); US4-4 → its "import reads every column" test, with `label` |

`human_seed_coverage_test.rs` takes `label` as a known header and requires an import sample that fills it (spec FR-017). No screen is added; the screenshot walk gains the import report with the label warnings (shots 134 and 135), long enough to show the counts keeping their height.

## Project Structure

### Documentation (this feature)

```text
specs/038-import-links/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── checklists/requirements.md
├── contracts/
│   ├── spreadsheet-format.md   # the label column, mounted_on by label, the template's notes
│   └── tauri-commands.md       # the new mount warnings
└── tasks.md
```

### Source Code (repository root)

```text
src-tauri/
├── src/services/spreadsheet.rs       # IMPORT_ONLY_COLUMNS; HeaderMap takes them; label on both raw rows
├── src/services/import_template.rs   # columns() adds them; the label note; record_id and mounted_on notes
├── src/commands/import_export.rs     # Run.labels, note_label, Outcomes, resolve_mounts' label branch
├── examples/human_seed.rs            # an import sample with labels
└── tests/
    ├── accessory_spreadsheet_test.rs # 038 US1 to US3
    └── human_seed_coverage_test.rs   # the label header is known and filled
src/features/import-export/           # ImportDialog.tsx and types.ts (replacedWarnings); importExport.css (.hd-tally)
e2e/specs/export-import.e2e.ts        # 038 US1 journey
specs/006-accessory-links/            # _Amended by_ notes (contracts, research §18)
specs/015-blank-import-spreadsheet/   # _Amended by_ notes (spec, contract)
```

**Structure Decision**: the existing layout; the import's own file holds the lookup, the reader's file the column.

## Close-out (at pull request time)

- #285 is closed by the pull request's `Closes #285` line; check `closingIssuesReferences` lists it. Add its `has spec` label when the spec is final.
- #58 (blank spreadsheet) and #282 are closed or unaffected; check each state before commenting, and don't comment on a closed one.

## Complexity Tracking

None.
