# Implementation Plan: Insurance Policies Through the Spreadsheet

**Branch**: `fm/hoplodex-054-policy-import-export` | **Date**: 2026-11-28 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/016-policy-import-export/spec.md`

## Summary

The spreadsheet gains a third table, built the way 006 built the accessory table:
- **Export:** a "Policies" sheet in the workbook, or a `{base}-policies.csv` file, written only when the export holds a policy.
- **Import:** the table is recognised by its `policy_number` header, and one import takes up to three files.
- **Order:** policy rows are imported first, through the policy form's own `ops` (validation, unique names, blanket overlap), so an import can't leave a state the form refuses.
- **Matching:** a policy row matches an existing policy by `record_id`, then by name. A match is a conflict the user can keep or replace, never add as new.
- **Firearm and accessory rows** find their policy among this import's policy rows first, then in the database. A row whose policy row failed fails too.
- **Filtered export:** takes the policies its rows name plus every blanket policy.
- **Export dialog:** counts the policies, and its note gains a sentence naming policy numbers and contacts.
- **Not changed:** the schema, the set of commands, and the paths.

The design is in research.md §1–§14.

## Technical Context

**Language/Version**: Rust 1.97, TypeScript with React 18 (Tauri 2)

**Primary Dependencies**: Existing only: `csv`, `rust_xlsxwriter`, the `--import-helper` reader (`services::import_reader`), `services::record_id`. No new crate or npm package.

**Storage**: SQLCipher database, existing `insurance_policies` table (`uid`, unique name index, date check). No migration. Export files are written beside the existing ones in the chosen folder.

**Testing**: `cargo nextest` integration tests on a real database (`src-tauri/tests/`), Vitest, WebdriverIO E2E. Persistence is never mocked.

**Target Platform**: Linux, Linux Flatpak, macOS, Windows.

**Project Type**: Desktop app.

**Performance Goals**: Export and import of 10,000 firearms, 10,000 accessories and 100 policies stay within today's budgets (SC-005). The export dialog's counts appear within 1 s. The filtered scope adds one query.

**Constraints**:
- Every policy row is checked by `validate_insurance_policy_input`, the name check and the blanket-overlap check.
- 008's limits hold (16 sheets, 100,000 rows a table).
- Log lines carry no policy text (013 FR-016).

**Scale/Scope**:
- **Backend:** about 4 files changed (`services/spreadsheet.rs`, `commands/import_export.rs`, `commands/insurance.rs`, `services/import_matching.rs`) plus `services/consent.rs`'s count.
- **Frontend:** 2 dialogs, `types.ts`.
- **Tests and seed:** one new Rust test file, E2E in `export-import.e2e.ts`, seed and import samples.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. Code Quality:** no new crate, layer or command.
  - The policy table follows the accessory table's shapes in `spreadsheet.rs`.
  - Two near-copies (the sibling CSV reservation, the policy-name lookup in `parse_row` and `parse_accessory_row`) become one helper each now that a third use or a change to both arrives (research.md §4, §5).
  - PASS.
- **II. Testing:** each story has tests at the levels below, on real persistence, red first.
  - The seed and the import samples gain a policy table, so `human_seed_coverage_test` covers the new columns.
  - PASS.
- **III. UX Consistency:**
  - The Export and Import dialogs keep their patterns: the counts note, the privacy note, the result paths, the conflicts table with its SegmentedControl, and decide-all.
  - A policy row offers two choices through the existing `duplicateAllowed: false` path.
  - No control is added, so labels, roles and keyboard use are unchanged (contracts/ui.md).
  - PASS.
- **IV. Performance:** research.md §13. PASS.
- **V. User Privacy:**
  - Policy numbers and contacts now leave the database in an export the user starts.
  - The dialog names them before anything is written (FR-005, SC-004).
  - The network-export confirmation counts policies among what it will write (research.md §10).
  - PASS.
- **Security gates:** persistence below; the per-PR AI review runs before the PR.

**Persistence and data handling**:
- No schema change.
- Every write goes through `insurance::ops`, with the session's write lock held as for any import.
- A failed policy row writes nothing.
- A replacement that the rules refuse is not applied.
- Plaintext leaves the database only in the export the user chose, as today.

**Attack surface** (`docs/attack-surface.md`):
- `import-export` changes:
  - A new **Ask**: can a policy row get past the policy form's rules (name uniqueness, blanket overlap, text and amount bounds)?
  - A new **Ask**: can a policy row's `record_id`, or a firearm or accessory row's, overwrite a record of another kind?
  - The export's disclosure **Ask** gains policy numbers and contacts.
  - **Code** adds `src-tauri/src/commands/insurance.rs` (`ops::create_policy_with_uid`, `ops::update_policy`, as import calls them).
  - **Since** gains "policies 016".
- `ipc-commands` is unchanged: no command is added or removed.

The list is updated in this feature's pull request, with the reasoning in research.md §14.

## Test Levels

| Story | E2E journey | Other E2E (error mechanism, real app, security) | Scenarios tested in Rust or Vitest |
|-------|-------------|-------------------------------------------------|------------------------------------|
| US1 | `export-import.e2e.ts` (its export and import setup): in one database, create a blanket and a schedule-only policy and a scheduled firearm and accessory, export as CSV, create a second database, import the three files, see every policy on the Insurance page and the firearm's coverage | None: the chooser queue and the files are the real app's | US1-1 to US1-6 → Rust `tests/policy_spreadsheet_test.rs` (both formats, round trip into an empty database, alone, no policies, an old export) and `tests/export_test.rs` (exact header row) |
| US2 | `export-import.e2e.ts`: import the export back into its source after editing a policy row's agent contact; the policy row is listed with two choices only; Replace it; the policy page shows the new contact | | US2-1 to US2-6 → Rust `tests/policy_spreadsheet_test.rs` (by ID, by name, keep, replace, refused replace stays open, scheduled rows stay under the matched policy, "duplicate" refused); the two-choice row and decide-all skipping it → Vitest `ImportDialog.test.tsx` |
| US3 | `export-import.e2e.ts`: with a filter active, the Export dialog counts policies on both cards, and its note names policy numbers and contacts; with no policy it doesn't | | US3-1 to US3-3 → Rust `tests/policy_spreadsheet_test.rs` (`get_export_scope` counts, filtered scope = named + blanket); the note's sentence and the counts → Vitest `ExportDialog.test.tsx`; US3-4 → spec only (no policy documents exist) |
| US4 | `export-import.e2e.ts`: import a policy CSV with a bad row and an overlapping blanket row, with a firearm CSV naming the failed policy; the report lists "Policies, row N" errors and the firearm's error naming the policy row | | US4-1 to US4-6 → Rust `tests/policy_spreadsheet_test.rs` (each rule, overlap in file order, record-ID errors across tables, the failed policy row's firearm and accessory rows, unknown name, mixed header); place names → Vitest `ImportDialog.test.tsx` |

- **Not E2E:**
  - The XLSX round trip and the error rules are Rust-level. They need no real app, and the E2E journey's CSV path shows the IPC wiring.
  - The network-export confirmation's count is a Rust unit test in `consent.rs`.
- **Screenshots:** the walk in `e2e/screenshots/screens.e2e.ts` already shows the Export dialog over a seeded collection that has policies, so its Export shots show the new count and sentence. It gains one shot: the import report for the seed's policy samples, with a policy conflict row, a failed policy row and the firearm row that named it (contracts/ui.md §4).

## Project Structure

### Documentation (this feature)

```text
specs/016-policy-import-export/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/spreadsheet-format.md
├── contracts/tauri-commands.md
├── contracts/ui.md
└── tasks.md
```

### Source Code

```text
src-tauri/src/services/spreadsheet.rs        # POLICY_COLUMNS, PolicyExportRow, RawPolicyRow, TableKind/TableRows::Policies, recognise, write_policy_csv, write_workbook's third sheet
src-tauri/src/services/import_matching.rs    # find_by_record_id also finds policies (RecordIdOwner)
src-tauri/src/services/consent.rs            # NetworkExport counts policies too (doc only; the caller adds them)
src-tauri/src/commands/insurance.rs          # ops::create_policy_with_uid
src-tauri/src/commands/import_export.rs      # ExportRecords/ExportScope/ExportResult, export_records' policies, ExportFiles' third file, export_rows' policy rows; ImportTable::Policies, policy rows first, the policy-name map, Target, PendingInput::Policy, resolve's policy arm, check_files' three
src-tauri/tests/policy_spreadsheet_test.rs   # new; mod line in tests/integration.rs
src-tauri/tests/export_test.rs, import_export_test.rs, import_matching_test.rs, accessory_spreadsheet_test.rs, import_reader_test.rs  # updated messages and shapes
src-tauri/examples/human_seed.rs, examples/support/main_collection.rs  # import samples with a policy table
src/features/import-export/types.ts, ExportDialog.tsx, ImportDialog.tsx, *.test.tsx
e2e/specs/export-import.e2e.ts, e2e/support/importExport.ts
docs/attack-surface.md, docs/architecture/models-and-services.md, docs/architecture/frontend.md (if the dialogs' description changes)
specs/001-firearms-inventory/, specs/006-accessory-links/, specs/009-upgrade-readiness/  # one-line _Amended by spec 016_ notes
```

**Structure Decision**: The existing Tauri layout. The policy table lives with the other two in `services/spreadsheet.rs` and `commands/import_export.rs`. A policy is saved through `commands/insurance.rs`'s `ops`, as a firearm is through `firearms::ops`.

## Close-out (at pull request time)

Check each issue's state first (`gh issue view <n> --json state`). Comment only on one that is still open.

- **#54**: closed by the pull request's `Closes #54`. Check that `closingIssuesReferences` lists it.
- **#58 / spec 015** (blank import spreadsheet, PR #284):
  - If #284 has merged before this PR, this PR rebases onto it and adds the Policies table to the template (contracts/spreadsheet-format.md "Blank spreadsheet"), so no comment is needed. #284 merged first, and this PR adds the table.
  - If this PR lands first, say in the PR that 015 must add it on its rebase. Comment on #58 only if it is still open after 015 merges without it.
- **#118** (documents on policies), if open: comment that 016 settles #54's side of its "Export and import" question: policies have no documents yet, so the export writes none for them (016 FR-004). What is left for #118 is whether policy documents are exported once they exist, decided with the rule that the export writes no documents for any record.
- **#282** (date cells and formats) and **#283** (skip unrecognised sheets): not settled, even in part, so no comment. The policy table reads dates and sheets the way the other tables do, so both apply to it unchanged (research.md §12).
- **#31** (import from other HoploDex databases): not settled, so no comment. A spreadsheet round trip now carries policies, but #31's own question (policies that exist in only one database, when copying between database files) is untouched.
- **#53** (record identifiers): closed by 009. Not commented on.

## Complexity Tracking

None.
