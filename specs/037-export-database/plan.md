# Implementation Plan: Export Records to a New HoploDex Database

**Branch**: `fm/hoplodex-324-export-database` | **Date**: 2026-12-06 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/037-export-database/spec.md`

## Summary

The Export dialog gains "Export to: Spreadsheet files / A new HoploDex database". For a new database it asks for a name and folder, the new passphrase in the native dialog, then copies the scope's records into a database made for them, and says what was copied and where. The open database is only read: it stays open, unchanged. Nothing is added to the schema.

Everything is reused ([research.md](research.md)):

1. **Scope** (`commands/import_export.rs::ops::export_records`): the spreadsheet export's Entire collection / Current results, with the mounts, policies and locations it already works out. [§7]
2. **Copy** (`services/import_db/apply.rs::run`, 032): the new database is the one written and the open database the one read, in a new `RunMode::Export` that snaps no spelling, keeps every nickname and can stop while planning and between a record's attachments. [§1]
3. **Creating** (`db::create_database`, and Create's dialog shape in `commands/databases.rs`): made without becoming the open database. [§2, §3]
4. **Dialog** (`src/features/import-export/ExportDialog.tsx`): the destination choice in the pattern of the Import dialog's. [§6]

New: `services/export_db.rs` (locations, then the batch), `commands/export_database.rs` (two scoped commands), the dialog's second destination.

## Technical Context

**Language/Version**: Rust (edition 2024), TypeScript with React 18
**Primary Dependencies**: none added
**Storage**: the open database is read; one new database file is written in the folder the user picked, and removed if the copy doesn't finish. No schema change, so no migration step, no `released.txt` change and no human-seed column.
**Testing**: Rust integration tests against real SQLCipher databases (`src-tauri/tests/export_database_test.rs`), Vitest for the dialog, one WebdriverIO journey
**Target Platform**: Linux, macOS, Windows (the tests run on all three: Linux in the dev container, macOS and Windows on the VMs, and the PR's CI)
**Project Type**: desktop app (Tauri 2)
**Performance Goals**: constitution IV and the spec's SC-004: progress within 1 s, the window never blocked, at 10,000 firearms and 10,000 accessories
**Constraints**: the open database is only read; the new passphrase is chosen only in the native dialog; nothing is left behind by a failure; no limit of its own (spec FR-017)
**Scale/Scope**: 10,000 firearms and 10,000 accessories (constitution IV)

## Constitution Check

- **I. Code quality**: no new dependency; the copy, the scope and the creating are reused, with one new run mode. Pass.
- **II. Testing**: every acceptance scenario has a test at the cheapest level (Test Levels), against real persistence; no mocked database. Pass.
- **III. UI consistency**: the destination choice is the Import dialog's `SegmentedControl`; the name field is Create's (`TextField`, "This is also the file name."), the folder is `ChosenPathField`; the confirmation uses the spreadsheet export's `hd-outcome` and `hd-paths`. The new view joins the screenshot walk. Pass.
- **IV. Performance**: the copy is 032's (budget-tested); the scope and the location rows are a pass over ids. Pass.
- **V. User Privacy**: **no amendment**. The records leave the open database only into a new encrypted database whose passphrase only the user knows; nothing unencrypted is written, unlike the spreadsheet export, and the dialog says so. No network, no analytics. Pass.
- **Security & data handling**: encryption at rest unchanged; the passphrase is typed only in the native dialog, never shown to the page, logged or kept; logs hold fixed text and shapes only. Pass.
- **Development workflow gates**: the pull request carries before and after screenshots, the security note, the performance note, and updates `docs/attack-surface.md`.

**Attack surface** (`docs/attack-surface.md`): changed, updated in this pull request:

- **`ipc-commands`**: two new scoped commands, `choose_export_database_folder` and `export_to_new_database` (none in `UNSCOPED_COMMANDS`); a question about what they may write and remove.
- **`paths`**: one more chooser (`PickKind::DatabaseFolder` under a session), and a new file written at a path the web view cannot name.
- **`database-files`**: the new file, made whole and closed; `services/export_db.rs`.
- **`logging`**: unchanged, fixed text and shapes only (`logging::place`).

## Test Levels

| Story | E2E journey | Scenarios tested in Rust or Vitest |
|-------|-------------|------------------------------------|
| US1 Export the collection to a new database | From the toolbar's Export: choose "A new HoploDex database", name, folder, the passphrase in the native dialog, see what was copied, then open the new file from Import → Another HoploDex database (`export-import.e2e.ts`) | US1-1, US1-2 → `ExportDialog.test.tsx` (the choice, the name and folder, the call, the confirmation); US1-3 → `export_database_test.rs` (`the_entire_collection_arrives_whole_and_byte_for_byte`); US1-4, US1-5 → `the_open_database_is_untouched_and_the_new_one_is_listed_and_closed` |
| US2 Current results | none beyond US1's | US2-1 → Vitest (the scope cards are shared); US2-2 → `current_results_export_only_what_the_scope_holds` |
| US3 What comes along | none | US3-1, US3-3 → `the_entire_collection_arrives_whole…` (policy, location, mount); US3-2 → `an_item_whose_host_is_not_exported_arrives_unmounted`, Vitest (the note) |
| US4 A failed export leaves nothing | none | US4-1 → `canceling_the_passphrase_makes_nothing_and_keeps_the_pick`, Vitest; US4-2 → `DatabaseFolder` reach is Create's (`databases` tests), the disk-full check is `disk_space`'s; US4-3 → `a_stop_leaves_no_file`, `a_lock_close_quit_or_sleep_stops_the_copy_and_leaves_no_file`, `a_stop_is_honored_between_a_records_attachments`, `a_stop_after_the_last_record_leaves_no_file`, `a_stop_is_honored_while_the_records_are_planned`, `an_exit_cuts_the_overwrite_short_and_waits_for_the_removal`; US4-4 → `an_existing_file_is_refused_untouched_and_before_the_passphrase` |

**Edge cases**: an empty scope, `a_scope_with_nothing_in_it_is_refused`; a passphrase the rules refuse, `a_short_passphrase_is_asked_again`; spellings copied as they were, `spellings_are_not_snapped`. A lock now, screen lock, close, quit or sleep during the copy stops the operation (`a_lock_close_quit_or_sleep_stops_the_copy_and_leaves_no_file`, through `stop_with_session`); the idle clock is paused while it runs.

`docs/attack-surface.md` is checked by `scripts/attack-surface.mjs` (`npm test`); the commands by `acl_manifest_test.rs` and `session_scope_test.rs`; citations by `scripts/citations.mjs`. The screenshot walk gets the new view (`134-export-database`).

## Project Structure

```text
specs/037-export-database/   plan.md, research.md, data-model.md, quickstart.md, contracts/, checklists/, tasks.md
src-tauri/src/
├── commands/export_database.rs      # new: the two commands, `ops::export_to_new_database`
├── services/export_db.rs            # new: locations, then the batch, in `RunMode::Export`
├── services/import_db/apply.rs      # RunMode::Export (no snapping, nicknames kept, stops while planning and between attachments)
└── commands/databases.rs            # reachable_new_database is shared
src-tauri/tests/export_database_test.rs
src/features/import-export/          # ExportDialog (destination choice), importExportService, types
e2e/specs/export-import.e2e.ts, e2e/screenshots/screens.e2e.ts
docs/attack-surface.md, docs/architecture/commands-and-session.md, frontend.md
```

**Structure Decision**: the existing layering (thin commands over `pub mod ops`, services) is kept; the dialog grows inside the Export dialog the spreadsheet export lives in.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`); comment only on an open one.

- **#324** (open): closed by the pull request (`Closes #324` on its own line near the top of the description; confirm with `gh pr view <n> --json closingIssuesReferences`). The issue's label `needs spec` becomes `has spec` when the spec is final.
- **#31** (import from another database, closed by its own pull request) and **#30**: no comment.
- Exporting into an existing database, "Open it now", a "Selected records" scope and moving records are out of scope (spec); each is offered to the owner as its own issue, not opened.

## Complexity Tracking

No constitution violations. No limit is added (spec FR-017).
