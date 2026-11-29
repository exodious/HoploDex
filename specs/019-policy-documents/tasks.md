---

description: "Task list for spec 019, documents on an insurance policy"
---

# Tasks: Documents on an Insurance Policy

**Input**: Design documents from `specs/019-policy-documents/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/, quickstart.md

**Tests**: The constitution's Testing Standards principle is NON-NEGOTIABLE. Every user story includes its test tasks, written first and expected to fail, then implementation makes them pass. Each test sits at the level plan.md's Test Levels gives it.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story (US1 to US4)
- In this file, bare IDs (FR-001, US1, T012) mean this feature's. In code, comments and test names, cite them with the feature's number: `019 FR-001`, `019 US1-2`, `019 research.md §3`.
- Work that must be built, tested or run on a specific platform gets one task per platform.

---

## Phase 1: Setup

- [x] T001 Read the parts of `docs/architecture/` that cover documents, the database and migrations, and `src-tauri/src/db/migrations/README.md` ("Changing a table: the rebuild"), before changing them (CLAUDE.md)

---

## Phase 2: Foundational (blocks every story)

**Purpose**: the new owner type and the schema step. Every story needs both.

- [x] T002 Add `src-tauri/src/db/migrations/0004_policy_documents.sql`. It rebuilds `document_attachments` as research.md §2 and data-model.md give it: every 0001 column, plus `policy_id INTEGER REFERENCES insurance_policies (id) ON DELETE CASCADE`. The owner check `CHECK ((firearm_id IS NOT NULL) + (accessory_id IS NOT NULL) + (policy_id IS NOT NULL) = 1)` replaces the two-way one. Use `CREATE TABLE new_…`, `INSERT … SELECT`, `DROP`, `ALTER … RENAME`, then create these again: `idx_document_attachments_firearm`, `idx_document_attachments_accessory`, the new `idx_document_attachments_policy (policy_id) WHERE policy_id IS NOT NULL`, `document_attachments_uid_fixed`, the three `document_attachments_marks_backup_due_after_*`, and the three `document_names_fts_after_*` (word for word from 0001 and 0002). Add the step to `MIGRATIONS` in `src-tauri/src/db/mod.rs`.
- [x] T003 Add `DocumentOwner` (`Firearm(i64) | Accessory(i64) | Policy(i64)`) to `src-tauri/src/models/record.rs`. Give it `kind`, `id`, `noun` ("policy"), `table` (`insurance_policies`), `owner_column` (`policy_id`), `owner_columns() -> (Option<i64>, Option<i64>, Option<i64>)`, `from_owner_row` (reads all three columns; anything but exactly one set is an error) and `has_photos`. Add `impl From<RecordRef>`, and serde as `{ kind: "firearm" | "accessory" | "policy", id }` (research.md §1).
- [x] T004 In `src-tauri/src/models/document_attachment.rs`, make `owner: DocumentOwner` in `DocumentAttachment`, `DocumentInfo` and `DocumentSummary`, and add `policy_id` to `DocumentInfo::COLUMNS` (depends on T003).
- [x] T005 Make `require_room` and `require_total_room` take a `DocumentOwner` in `src-tauri/src/services/attachments.rs`. For an owner with no photos, the total sums only its documents. Make `CommandError::attachment_limit_reached` in `src-tauri/src/commands/error.rs` take one too. The helpers take `impl Into<DocumentOwner>`, so `src-tauri/src/commands/photos.rs` keeps passing its `RecordRef` unchanged (depends on T003).
- [x] T006 In `src-tauri/src/commands/documents.rs`, make the `ops` functions (`list_documents`, `add_document`, `add_document_from_path`, `add_dropped_document`, `admit_document`) take `impl Into<DocumentOwner>`, and the IPC commands `owner: DocumentOwner`. The `INSERT` writes `policy_id`. A policy that doesn't exist is `NOT_FOUND` "No policy was found with that id." (depends on T004, T005).
- [x] T007 [P] Add `DocumentOwner` to `src/features/media/types.ts` and use it for `DocumentSummary.owner`, `src/features/media/mediaService.ts`'s document calls and `attachmentLimits.ts`'s `fullNote`.

**Checkpoint**: `cargo test` and `npm test` pass unchanged with the firearm and accessory owners.

---

## Phase 3: User Story 1 - Keep a policy's paperwork with the policy (P1) 🎯 MVP

**Goal**: a policy's page lists its documents, and takes, previews, opens elsewhere and deletes them, beside the policy card.

**Independent Test**: quickstart.md M1.

### Tests for User Story 1

- [x] T008 [P] [US1] Add Rust tests in `src-tauri/tests/document_test.rs`. Cite them `019 US1-2`, `US1-3`, `US1-6`, `US1-7`, `US1-8` and `019 FR-001`. They cover:
  - add, list and delete a policy's documents;
  - a non-document type refused, with nothing stored;
  - a policy that doesn't exist is `NOT_FOUND`;
  - the 51st document is `ATTACHMENT_LIMIT_REACHED` "This policy has 50 documents, the most it can have.";
  - the 1 GiB total, counting only documents, worded for a policy;
  - the database refuses a row with no owner or two (raw `INSERT`);
  - adding marks a backup due;
  - no debug or info line from these commands names the document or the policy (`019 FR-012`; extend `src-tauri/tests/log_contents_test.rs`).
- [x] T009 [P] [US1] Add Vitest tests for `US1-1`, `US1-4`, `US1-7` (the note) and `US1-9`:
  - in `src/features/media/DocumentList.test.tsx`: the policy empty-state wording, a dropped photo refused with the policy message and no command, a chooser photo's backend refusal shown with the same message, and the full note saying "policy";
  - in `src/features/insurance/PolicyPage.test.tsx`: the card and the Documents section in `hd-record__grid`'s main and side columns.
- [x] T010 [P] [US1] Add the E2E journey as `describe("019 US1 - Keep a policy's paperwork with the policy")` in `e2e/specs/photos-documents.e2e.ts`. Add a policy through the Insurance page, open its page, attach a PDF by the chooser and a text file by a native drop, check both rows, drop a photo and see the refusal, preview the text file, open the PDF in another app (checking its copy), and delete one document.
- [x] T011 [P] [US1] Cover `019 US1-5` (preview and open in another app) in T010's journey rather than in `document-preview.e2e.ts` and `document-open-elsewhere.e2e.ts`: the viewer and consent seam are a record's, and a separate test would only add start-up time (plan.md Test Levels).

### Implementation for User Story 1

- [x] T012 [US1] In `src/features/media/DocumentList.tsx`, make `owner` a `DocumentOwner`. For `kind === "policy"`:
  - the empty state reads "Drop the policy, declarations pages, riders, schedules or letters from the insurer here (PDF, TIFF, text, Word or spreadsheet), or choose files";
  - `useFileDrop` takes every path, and `routeDrop` refuses photos with "{name} wasn't attached. A policy has no photos; documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files.";
  - a backend `DOCUMENT_TYPE_NOT_ALLOWED` for a photo shows the same message (contracts/ui-policy-documents.md §2).
- [x] T013 [US1] In `src/features/insurance/PolicyPage.tsx`, put `PolicyCard` in `hd-record__main` and `<DocumentList owner={{ kind: "policy", id }} />` in `hd-record__side`, inside `hd-record__grid`. Import `../firearms/record.css`, and add a modifier in `src/features/insurance/insurance.css` that drops the grid's top margin (contracts/ui-policy-documents.md §1).
- [x] T014 [US1] In `src-tauri/examples/support/main_collection.rs`, attach two documents to the Collector Schedule policy: a PDF declarations page (`simple_pdf`) and a plain-text letter. `src-tauri/tests/human_seed_coverage_test.rs` then sees `document_attachments.policy_id` filled (FR-013).

**Checkpoint**: US1 works on its own (quickstart.md M1).

---

## Phase 4: User Story 2 - Delete a policy and its documents together (P1)

**Goal**: deleting a policy deletes and wipes its documents, and the dialog says how many go.

**Independent Test**: quickstart.md M2, plus `deletion_wipe_test.rs`.

### Tests for User Story 2

- [x] T015 [P] [US2] Add Rust tests:
  - in `src-tauri/tests/policy_deletion_test.rs` (`019 US2-2`): `documentCount` in the impact, deleting the policy deletes its documents, moving or unscheduling works as before, and another owner's documents are untouched;
  - in `src-tauri/tests/deletion_wipe_test.rs` (`019 US2-3`, security, on the raw file): no byte of a deleted policy's document's content or name is left after the delete.
- [x] T016 [P] [US2] Add Vitest tests in `src/features/insurance/PolicyDeleteDialog.test.tsx` (`019 US2-1`, `US2-4`): "Its 2 documents are deleted with it, and can't be recovered.", "Its document is deleted with it, …" for one, no line at 0, and the line shown alongside the scheduling choices.
- [x] T017 [P] [US2] Add the E2E journey as `describe("019 US2 - Delete a policy and its documents together")` in `e2e/specs/photos-documents.e2e.ts`. Delete the US1 policy from its page, see the documents line, confirm, and check the Insurance page no longer lists it.

### Implementation for User Story 2

- [x] T018 [US2] In `src-tauri/src/commands/insurance.rs`, add `document_count` to `PolicyDeletionImpact`. In `delete_insurance_policy`, call `crate::db::reclaim_deleted_record(conn)` after the commit when the policy had documents (research.md §4).
- [x] T019 [US2] Add `documentCount` to `PolicyDeletionImpact` in `src/features/insurance/types.ts`. In `src/features/insurance/PolicyDeleteDialog.tsx`, show the note with the `file` icon below the description when `documentCount > 0` (contracts/ui-policy-documents.md §3).

**Checkpoint**: US1 and US2 work.

---

## Phase 5: User Story 3 - An older database keeps every document when it is upgraded (P1)

**Goal**: 0.1.x databases upgrade with every document intact.

**Independent Test**: `cargo test --test release_upgrade_test --test upgrade_steps_test`.

### Tests for User Story 3

- [x] T020 [P] [US3] In `src-tauri/tests/release_upgrade_test.rs`, add `declared_change` for `0004_policy_documents`: every `document_attachments` row gains `policy_id` NULL, and nothing else changes (`019 US3-1`). After the upgrade, assert that `document_names_fts`'s `integrity-check` passes, and that a word from a stored document's name still finds the same firearm (`019 US3-2`).
- [x] T021 [P] [US3] In `src-tauri/tests/upgrade_steps_test.rs`, confirm the new step passes the step rules (pure SQL, rebuild order). On a fresh database, the table rejects two owners and accepts a policy owner.

### Implementation for User Story 3

- [x] T022 [US3] Fix whatever T020 and T021 show in `src-tauri/src/db/migrations/0004_policy_documents.sql`. Do not add its line to `released.txt`: that happens at the release candidate (#19).

**Checkpoint**: US1 to US3 work.

---

## Phase 6: User Story 4 - A policy's documents stay out of search and export, for now (P3)

**Goal**: no search or export picks up a policy's documents (FR-009, FR-010).

### Tests for User Story 4

- [x] T023 [P] [US4] In `src-tauri/tests/fts_search_test.rs` (`019 US4-1`), a policy document whose name holds a word no record has finds nothing in `list_firearms` or `list_accessories`, at a short and a long query.
- [x] T024 [P] [US4] In `src-tauri/tests/export_test.rs` (`019 US4-2`), export a database with a policy document, and check that neither its name nor its content is in anything the export wrote.

### Implementation for User Story 4

- [x] T025 [US4] None expected: the existing queries and export already behave so. Fix anything T023 or T024 shows.

---

## Phase 7: Polish and cross-cutting

- [x] T026 In `e2e/screenshots/screens.e2e.ts`, check that the policy shot (`10-policy-*`) shows the Documents column, and add a shot of Collector Schedule's delete dialog with its documents line.
- [x] T027 [P] Update `docs/attack-surface.md`: `ipc-commands` (the `owner` argument's `policy` kind), `plaintext-lifetime` (a deleted policy's documents) and `database-files` (the first step after 0.1.0 is a table rebuild), each with 019 on its **Since** line (research.md §10). Run `npm test` for its check.
- [x] T028 [P] Update `docs/architecture/` where it describes documents' owners, the migrations and the policy page.
- [x] T029 [P] If spec 016 has merged by then: add a one-line `_Amended by [spec 019](../019-policy-documents/spec.md): …_` note in `specs/016-*/` wherever it says policies have no documents (they now can, and, like every record's documents, they aren't exported yet, #291); and add a test that importing over a policy's details keeps its documents (`019 FR-010`), in the test file 016 added for policy import.
- [x] T034 [P] In `src-tauri/tests/performance_test.rs`, add `019 SC-004` checks at 10,000 items: list a policy's 50 documents (≤1 s), and delete a policy with documents, vacuum included (≤1 s).
- [x] T030 Run format, lint, `cargo test`, `npm test`, the dependency audit and `npm run build`, then E2E and screenshots, on Linux in the dev container (`scripts/dev-container.sh`).
- [x] T031 On macOS, on the VM, run `cargo test`, the Vitest suite, the E2E specs T010, T011 and T017 touch, and the policy screenshots, in the task's work folder.
- [x] T032 On Windows, on the VM, run `cargo test`, the Vitest suite, the E2E specs T010, T011 and T017 touch, and the policy screenshots, in the task's work folder.
- [ ] T033 Push the before and after screenshots of the policy page and its delete dialog to an evidence branch for the PR's `## Screenshots`. Run `/ai-security-review pr` and upload it. At PR time, post the plan's "Close-out" notes, checking each issue's state first.

---

## Dependencies & Execution Order

- Phase 2 (T002 to T007) blocks every story. T004 and T005 need T003. T006 needs T004 and T005.
- US1 (T008 to T014) and US2 (T015 to T019) both need Phase 2. US2's E2E (T017) follows US1's (T010) in the same file.
- US3 (T020 to T022) needs only T002.
- US4 (T023 to T025) needs Phase 2.
- Phase 7 comes after the stories. T031 and T032 come after T030.

## Parallel Example: User Story 1

```text
T008 Rust tests (document_test.rs)
T009 Vitest (DocumentList, PolicyPage)
T010 E2E journey (photos-documents.e2e.ts)
T011 E2E preview and open elsewhere
```

## Implementation Strategy

1. Phase 2 → US1 (the MVP: a policy's documents on its page)
2. → US2 (deleting a policy safely) → US3 (the upgrade, already working once T002 lands) → US4 (tests only)
3. Polish, then all three OSes before the PR.
