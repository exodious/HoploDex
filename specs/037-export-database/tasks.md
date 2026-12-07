# Tasks: Export Records to a New HoploDex Database

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/tauri-commands.md](contracts/tauri-commands.md), [contracts/ui.md](contracts/ui.md)

**Tests**: required (constitution II), at the level plan.md's Test Levels gives, against real SQLCipher databases made by the app's own code in throwaway folders.

**Format**: `[ID] [P?] [Story] Description`. Bare IDs are this feature's; in code, comments and test names cite them as `037 FR-001`, `037 US1-2`, `037 research.md §3`.

**No schema change** (data-model.md): no migration step, no `released.txt` change, no human-seed column.

**Out of scope** (spec): exporting into an existing database, "Open it now", a "Selected records" scope, moving records.

## Phase 1: Backend

- [X] T001 [US1] `RunMode::Export` in `src-tauri/src/services/import_db/apply.rs`: saves like `Apply`, snaps no spelling (research.md §1).
- [X] T002 [US1] `src-tauri/src/services/export_db.rs`: the scope's storage locations first, then the batch, with progress from the stop check (research.md §4, §5).
- [X] T003 [US1] `src-tauri/src/commands/export_database.rs`: `choose_export_database_folder` and `export_to_new_database` (`ops::export_to_new_database`); register in `commands/mod.rs`, `commands_list.rs`, `main.rs`; share `reachable_new_database`.
- [X] T004 [US1, US2, US3, US4] `src-tauri/tests/export_database_test.rs`: whole and byte for byte, the open database untouched and the new one listed and closed, current results, an item whose host is outside the scope, cancel, an existing file, an empty scope, a stop, a short passphrase, spellings as they were.

## Phase 2: Dialog

- [X] T005 [US1] `types.ts`, `importExportService.ts`: the two commands, their input and result.
- [X] T006 [US1, US2, US4] `ExportDialog.tsx`: "Export to", the name and folder, the note, progress, the confirmation and the errors (contracts/ui.md).
- [X] T007 [US1, US4] Vitest in `ExportDialog.test.tsx` and `importExportService.test.ts`.
- [X] T008 [US1] E2E journey in `e2e/specs/export-import.e2e.ts`; the screenshot in `e2e/screenshots/screens.e2e.ts`.

## Phase 3: Documentation and close-out

- [X] T009 `docs/attack-surface.md`, `docs/architecture/commands-and-session.md`, `docs/architecture/frontend.md`.
- [x] T010 Validate on the Linux dev container, the macOS VM and the Windows VM, and the pull request's CI; take the before and after screenshots. _Linux, macOS and Windows runs and the screenshots done; the PR's CI runs when it opens._
- [x] T011 At pull request time: `Closes #324` in the description, `needs spec` to `has spec` on the issue, and the close-out of plan.md. _Label swap done; the other related issues (#30, #31) are closed, so no comment._
