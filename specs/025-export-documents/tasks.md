# Tasks: Export Attached Documents

**Input**: [plan.md](plan.md), [spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/)

**Tests**: required (constitution II), written to fail first.

No setup or foundational phase: no dependency, schema step or new module.

## Phase 1: User Story 1 - An export is a complete copy of the collection (P1)

**Independent test**: export a collection with documents on a firearm, an accessory and a policy; compare bytes and rows.

- [X] T001 [US1] In `src-tauri/tests/export_test.rs`, replace `an_export_writes_nothing_of_a_policys_document` and add tests for 025 US1-1 to US1-9 (FR-001 to FR-005, FR-007; SC-001): documents on a firearm, an accessory and a policy in CSV and XLSX, byte for byte and named by their own rows only; a record with none; a 30 MiB document; two of one name; `;` in a stored name (a photo's too); a stored name with a path; the filtered export; no documents at all; a stop between two documents and a failure leave nothing; the count; a document too large to read; the folder taken by an earlier export; and, `cfg(macos)`/`cfg(windows)`, the from-elsewhere mark (025 FR-011)
- [X] T002 [US1] In `src-tauri/tests/export_test.rs`, `src-tauri/tests/policy_spreadsheet_test.rs` and `src-tauri/tests/import_template_test.rs` (and `import_template.rs`'s own tests), expect the `document_filenames` column (SC-002): last in all three tables, ignored on import, absent from the blank import spreadsheet (025 FR-006); add it to `NOT_IMPORTED` in `src-tauri/tests/human_seed_coverage_test.rs` as export-only, and confirm `src-tauri/examples/human_seed.rs` seeds a document on each owner kind
- [X] T003 [US1] In `src-tauri/src/services/spreadsheet.rs`, add `document_filenames` to `FIREARM_COLUMNS`, `ACCESSORY_COLUMNS` (after `photo_filenames`), `POLICY_COLUMNS` (after `notes`), the three export rows and `EXPORT_ONLY_COLUMNS`
- [X] T004 [US1] In `src-tauri/src/commands/documents.rs`, make `mark_untrusted` `pub(crate)` and its comment say exports use it too
- [X] T005 [US1] In `src-tauri/src/commands/import_export.rs`: reserve, unreserve and discard `{base}_documents` in `ExportFiles`; share `photo_file_name`/`write_new_file` between photos and documents with `;` replaced; write each record's and policy's documents one at a time, checking `is_cancelled` before each, marking each and ignoring a failure to mark; reword `ATTACHMENT_TOO_LARGE` with the document and record; step progress per policy; add `documents_folder_path` and `exported_document_count` to `ExportResult`; add no log line naming a document, record or folder (FR-013); keep one query to find the records with documents (SC-003, FR-010) and one document in memory

## Phase 2: User Story 2 - The export dialog says documents go too (P1)

- [X] T006 [US2] In `src/features/import-export/ExportDialog.test.tsx`, expect contracts/ui.md's note, headline and "Documents" path (025 US2-1 to US2-3, FR-008, FR-009; SC-004), and update `ExportResult` fixtures wherever they are
- [X] T007 [US2] In `src/features/import-export/ExportDialog.tsx` and `src/features/import-export/types.ts`, make them pass

## Phase 3: User Story 3 - The import Replace confirmation says a policy's documents are kept (P3)

- [X] T008 [US3] In `src/features/import-export/ImportDialog.test.tsx`, expect "Their documents are kept." for policies only and the unchanged sentence otherwise (025 US3-1, US3-2, FR-012)
- [X] T009 [US3] In `src/features/import-export/ImportDialog.tsx`, make it pass

## Phase 4: Polish and cross-cutting

- [X] T010 In `e2e/specs/export-import.e2e.ts`, update the column lists and add the `025 US1` journey: a document on a firearm, an accessory and a policy, the note read, the export run through the dialog, the result view read, and each file compared byte for byte with its row's name (025 US1, US2); confirm `e2e/screenshots/screens.e2e.ts` already shoots the export dialog
- [X] T011 Update `docs/attack-surface.md` (`paths`, `import-export`), `docs/architecture/models-and-services.md` and `docs/architecture/database.md`, and any other current document that says what an export holds
- [X] T012 Add one-line amendment notes in `specs/001-firearms-inventory/spec.md` (FR-018) and its spreadsheet contract, `specs/006-accessory-links/contracts/spreadsheet-format.md`, `specs/016-policy-import-export/contracts/spreadsheet-format.md` and `contracts/ui.md` (Replace wording and the export note), and `specs/019-policy-documents/spec.md` (FR-010, US4)
- [ ] T013 On Linux, in the dev container, run format check, lint, all tests, the audit, E2E and before/after screenshots
- [ ] T014 On macOS, on the VM, run the test suite and the E2E export file
- [ ] T015 On Windows, on the VM, run the test suite and the E2E export file
- [ ] T016 When the pull request opens, follow plan.md's Close-out

## Dependencies

T001–T002 before T003–T005; T006 before T007 (needs T005's result fields); T008 before T009. US3 is independent of US1 and US2. T010 after T007; T013–T015 after T012; T016 last.
