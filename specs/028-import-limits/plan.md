# Implementation Plan: Import Limits at the Supported Scale

**Branch**: `fm/hoplodex-sixteen-sheet-refusal-budget` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

Lower two constants in `services/import_reader/limits.rs`: rows a table to 25,000 and cells an import to 2,000,000. The messages are built from the constants, so their numbers follow. Rebuild the hostile corpus and the tests whose files were sized to the old values, and note the change on 008.

## Technical Context

**Language/Version**: Rust (edition 2024); TypeScript only in tests
**Primary Dependencies**: none added
**Storage**: none: no schema change
**Testing**: Rust unit and integration tests against the real import helper, WebdriverIO E2E
**Target Platform**: Linux, macOS, Windows
**Performance Goals**: 008 SC-002's 5 s refusal budget, with the slowest case at most 3.5 s on the CI runners (SC-001)
**Constraints**: the largest export at the supported scale must import (SC-002)
**Scale/Scope**: 10,000 firearms and 10,000 accessories (constitution IV)

## Constitution Check

- **I. Code quality**: two constants; no new mechanism. Pass.
- **II. Testing**: the real helper, real files and a real database; each scenario placed below. Pass.
- **III. UI consistency**: no component or wording changes; two numbers in two refusal messages. Pass.
- **IV. Performance**: no accepted file costs more to read; a refused one is read less far ([research.md §2, §7](research.md)). Pass.
- **V. Privacy**: unaffected. Pass.
- **Security & data handling**: the same checks in the same places; a smaller bound on the parent's memory ([research.md §7](research.md)). Pass.

**Attack surface** (`docs/attack-surface.md`): unchanged. The `import-export` entry names `limits.rs`'s maximums, not their values.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust |
|-------|-------------|-----------|--------------------------|
| US1 | none new: the refusal in the dialog is 008 US2's, in `export-import.e2e.ts` | none: that file's Stop reading journey gets a large file within the new limits | US1-1, US1-2 → reader unit tests and the corpus; US1-3 to US1-6 → `import_reader_test.rs` |
| US2 | none: the round trip is already in `export-import.e2e.ts` | none | US2-1 → `import_largest_test.rs` (release); US2-2 → a unit test beside the limits |

The screenshot walk is unchanged: no screen shows either number.

## Project Structure

Changed:

- `src-tauri/src/services/import_reader/limits.rs`: the two values, their tests, the FR-003 test
- `src-tauri/tests/support/hostile_spreadsheets.rs`, `src-tauri/tests/import_reader_test.rs`: the corpus and its cases ([research.md §6](research.md))
- `e2e/specs/export-import.e2e.ts`: the large file of the Stop reading journey
- `docs/development/testing.md`: where the old values or shape are described
- one-line amendment notes in `specs/008-hardening-batch/`

No data model change, so the human-testing seed needs no new record; its refused sample is over the sheet limit, which stays.

## Close-out (at pull request time)

Check each issue's state first, and comment only on an open one.

- **#310**: closed by the PR (`Closes #310`). No comment.
- **#304**, **#306** (open, both about import): this work settles no part of either. No comment.
- **#283**, **#96**, **#66**: nothing they asked for changes; no comment (and none at all if closed).

## Complexity Tracking

No constitution violations.
