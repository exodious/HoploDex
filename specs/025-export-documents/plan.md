# Implementation Plan: Export Attached Documents

**Branch**: `fm/hoplodex-291-export-documents` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

Export writes every attached document into `{base}_documents`, beside the photos folder and by the photos' rules, lists each record's in a new `document_filenames` column of all three tables, marks each as from elsewhere where the folder can hold the mark, and says so in the dialog and its result. The import Replace confirmation gains "Their documents are kept." for policies alone.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added
**Storage**: the SQLCipher database, read only; no schema change, so no migration step
**Testing**: Rust integration tests on a real database, Vitest, WebdriverIO E2E
**Target Platform**: Linux (Flatpak, deb, rpm, AppImage), macOS, Windows
**Performance Goals**: constitution IV: export runs with progress; the export dialog's counts stay within 1s at 10,000 items (unchanged query)
**Constraints**: one document in memory at a time; offline
**Scale/Scope**: up to 50 documents of 30 MiB a record, 1 GiB a record

## Constitution Check

- **I. Code quality**: the photos' writer and name functions are generalized to attachments, not copied. Pass.
- **II. Testing**: real persistence; each scenario placed below. Pass.
- **III. UI consistency**: the dialog's existing note, outcome headline and path list gain documents; no new component. Pass.
- **IV. Performance**: one `SELECT DISTINCT` finds the records with documents, so a collection without documents costs one more query than before. Progress also moves for each policy row, and a stop is checked between documents. Pass.
- **V. Privacy**: decrypted documents now leave the database through an export the user chose, to a folder picked in the backend's chooser; the dialog says so; the network-folder confirmation still precedes any write. Pass.
- **Security & data handling**: nothing is written at rest by HoploDex beyond the user's chosen folder; no log line names a document (013 FR-016).

**Attack surface** (`docs/attack-surface.md`): `paths` and `import-export` gain **Ask** text for the documents folder: written names (page-supplied stored names stay inside the folder), exclusive creation, cleanup, and the from-elsewhere mark ([research.md §3](research.md)). No new command, capability or dependency.

## Test Levels

| Story | E2E journey | Other E2E | Scenarios tested in Rust or Vitest |
|-------|-------------|-----------|------------------------------------|
| US1 | `export-import.e2e.ts`: documents attached to a firearm, an accessory and a policy, exported through the dialog, files compared byte for byte and named by their rows | none: the writing is Rust's, and the IPC result is covered by the journey | US1-1 to US1-9 → Rust (`export_test.rs`); the mark (FR-011) → Rust, `cfg(macos)` and `cfg(windows)` |
| US2 | the same journey reads the note and the result view | none | US2-1 to US2-3 → Vitest (`ExportDialog.test.tsx`) |
| US3 | none: one sentence in an existing dialog | none | US3-1, US3-2 → Vitest (`ImportDialog.test.tsx`) |

## Project Structure

Changed:

- `src-tauri/src/commands/import_export.rs`: the documents folder in `ExportFiles`, one attachment name and write path for photos and documents, the result's two new fields
- `src-tauri/src/commands/documents.rs`: `mark_untrusted` visible to the export
- `src-tauri/src/services/spreadsheet.rs`: the `document_filenames` column
- `src/features/import-export/{ExportDialog,ImportDialog}.tsx`, `types.ts`
- tests beside each, `e2e/specs/export-import.e2e.ts`, `src-tauri/tests/human_seed_coverage_test.rs` (the new export-only column)
- `docs/attack-surface.md`, `docs/architecture/`, one-line amendment notes in specs 001, 006, 016 and 019

## Close-out (at pull request time)

Check each issue's state first, and comment only on an open one.

- **#291**: closed by the PR (`Closes #291`). No comment.
- **#118**, **#54**: this work changes nothing they asked for; no comment (and none at all if closed).
- No other open issue is settled in part: #290, #285, #31 and #30 are untouched.

## Complexity Tracking

No constitution violations.
