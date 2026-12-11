# Research: Documents on an Insurance Policy

Spec: [spec.md](spec.md). Each section records a decision, why it was made, and what else was considered.

## §1 Who owns a document: a type of its own

**Decision**: A new `DocumentOwner` (`Firearm(id) | Accessory(id) | Policy(id)`, in `src-tauri/src/models/record.rs`) is what the document commands, `DocumentAttachment`, `DocumentInfo` and `DocumentSummary` take and give. `RecordRef` keeps its two kinds. `impl From<RecordRef> for DocumentOwner` means every call that passes a firearm or accessory today still compiles: the `ops` functions take `impl Into<DocumentOwner>`. On IPC, `DocumentOwner` is `{ kind: "firearm" | "accessory" | "policy", id }`, the same shape as `RecordRef` with one more kind. The frontend gets a matching `DocumentOwner` type in `src/features/media/types.ts`.

**Rationale**: `RecordRef` also names a record in mounts, record lists, links, labels, photos, disposition history and `RecordCounts`. Widening it would make every `match` there handle a policy that can't occur, and would let a `{kind: "policy"}` from the web view reach commands that must refuse it. Keeping it narrow lets the type system refuse that (issue #118's "Owner shape" question). The attachment helpers (`services::attachments::require_room`, `require_total_room`, `CommandError::attachment_limit_reached`) take a `DocumentOwner`, and photos pass `owner.into()`.

**Alternatives considered**: adding `Policy` to `RecordRef` (rejected for the reasons above); a separate `add_policy_document`/`list_policy_documents` command set (rejected: it would duplicate four commands and their ACL entries for no gain, and `DocumentList` would need two code paths).

## §2 Schema: one rebuild step

**Decision**: A new upgrade step, `src-tauri/src/db/migrations/0004_policy_documents.sql`, rebuilds `document_attachments` in the order `db/migrations/README.md` gives ("Changing a table: the rebuild"):

1. `CREATE TABLE new_document_attachments` with every column of 0001's table, plus `policy_id INTEGER REFERENCES insurance_policies (id) ON DELETE CASCADE`, and the owner check `CHECK ((firearm_id IS NOT NULL) + (accessory_id IS NOT NULL) + (policy_id IS NOT NULL) = 1)` in place of the two-way one;
2. `INSERT INTO new_document_attachments (id, uid, firearm_id, accessory_id, file_bytes, original_filename, mime_type, created_at) SELECT … FROM document_attachments` (`policy_id` NULL for every existing row);
3. `DROP TABLE document_attachments`;
4. `ALTER TABLE new_document_attachments RENAME TO document_attachments`;
5. 0001's two indexes again, a new `idx_document_attachments_policy ON document_attachments (policy_id) WHERE policy_id IS NOT NULL`, and every trigger on the table, word for word: `document_attachments_uid_fixed`, the three `document_attachments_marks_backup_due_after_*` (0001), and the three `document_names_fts_after_*` (0002).

The step is added to `db::MIGRATIONS`. `released.txt` gets its line when a release candidate ships it, not in this PR (#19).

**Rationale**: SQLite can't change a `CHECK` with `ALTER TABLE`. The runner owns the transaction, turns foreign keys off around it, runs `PRAGMA foreign_key_check` after the last step, and makes the backup in the older layout first (009 FR-013, FR-020). So the step is pure SQL, as `db/upgrade.rs`'s rules require. With foreign keys off, `DROP TABLE` does no implicit `DELETE`, and its triggers are dropped before anything could fire them, so the full-text index sees no deletes. The index is external-content (`content = 'document_attachments'`), names its table by name, and keys on `rowid` = `id`, which the copy keeps. So after the rename it reads the same rows, and nothing needs rebuilding. The upgrade tests run the index's `integrity-check` to show this.

**Alternatives considered**: a separate `policy_documents` table (rejected: preview, open, delete, the size and count checks, the names index and the wipe all read `document_attachments` by id, and each would need a second path); a nullable `owner_kind`/`owner_id` pair (rejected: it loses the foreign keys and the cascade, so deleting a policy couldn't take its documents with it inside the database).

**The step's number**: `0004` is the first step after 0.1.0. If another branch merges a `0004` first, this one is renumbered when rebased; the step's text doesn't depend on its number.

## §3 Limits and checks for a policy's documents

**Decision**: Unchanged constants: `MAX_DOCUMENT_BYTES` (30 MiB), `MAX_DOCUMENTS_PER_RECORD` (50), `MAX_ATTACHMENT_BYTES_PER_RECORD` (1 GiB). `require_total_room` sums the owner's photos and documents. For a policy, which has no photos column, it sums only its documents. `admit_document` checks that the owner exists in its own table (`insurance_policies` for a policy), so a policy id that doesn't exist is `NOT_FOUND` ("No policy was found with that id."). Messages that name the owner use `DocumentOwner::noun()`, which is "policy" for a policy (FR-003).

**Rationale**: 007 unchanged, as the issue and the owner asked. The content check (`classify_header`, `classify`), the refusal at open (007 FR-017), the copy for another app, consent and the wipe all work by document id and don't depend on who owns the document.

## §4 Deleting a policy

**Decision**: `ON DELETE CASCADE` on `policy_id` removes the documents in the same transaction as the policy (foreign keys are on for every connection). After the commit, `delete_insurance_policy` calls `db::reclaim_deleted_record` when the policy had documents. That merges `document_names_fts` (so no deleted file name stays in its segments) and runs `VACUUM`, as deleting a firearm does. `PolicyDeletionImpact` gains `documentCount`, which `PolicyDeleteDialog` reads to show the FR-006 line. A policy with no documents is deleted as today, with no `VACUUM`.

**Rationale**: FR-005 and the constitution's data-handling rules: `secure_delete` zeroes the blobs' pages, and the merge removes the name from the full-text index's segments (004 SC-005, 007 research.md §19). `deletion_wipe_test.rs` already scans the raw file for a marker after a firearm's deletion. The same test is added for a policy's.

**Alternatives considered**: always `VACUUM` on a policy delete (rejected: no deleted text is left behind when the policy had no documents, and `VACUUM` costs time on a large file).

_Amended by [spec 024](../024-insurance-search/research.md): the policy's own words are now in a search index, so every policy delete reclaims, with or without documents (§4)._

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): a delete no longer runs `VACUUM`; it returns the freed pages, and the next close or lock rewrites the file ([the database](../../docs/architecture/database.md))._

## §5 Search (owner's D3 A)

**Decision**: No change. `list_firearms` and `list_accessories` map a matched document back through `firearm_id` / `accessory_id`. A policy's document has both NULL, so it can't bring up any record (FR-009). The work is a test in `fts_search_test.rs`: a policy document named with a word no record has finds nothing, in both searches, at both query lengths (FTS and the short-query `LIKE` path). The names index still takes a policy's document's name, because its triggers are table-wide, so a later search on the Insurance page (#290) can map it through `policy_id` with no schema change.

**Alternatives considered**: a search box on the Insurance page that finds policies by their documents' names (filed as #290, milestone 0.2.0); the record searches also finding records scheduled under a policy whose document matched (rejected: it brings up records whose own details don't match).

## §6 Export and import (owner's D4 A)

**Decision**: No change. Export writes no document for any owner, and import never touches documents: updating a policy's details by import (spec 016) keeps its documents, as it keeps a firearm's. The work is a test that an export of a database with a policy document writes none of its name or content (`export_test.rs`). Exporting documents, a policy's with every other record's, is #291. When spec 016 has merged, where it says policies have no documents it gets a one-line `_Amended by [spec 019]…_` note: they now can, and, like every record's documents, they aren't exported yet (#291).

**Alternatives considered**: exporting only a policy's documents (rejected by the owner: export of documents is one decision for every owner, #291).

## §7 The frontend

**Decision**:
- `DocumentList`'s `owner` becomes a `DocumentOwner`. What changes with the owner's kind:
  - **Empty-state wording.** A firearm or accessory keeps today's text. A policy suggests "the policy, declarations pages, riders, schedules or letters from the insurer" (FR-004).
  - **Drops.** A record's page leaves photos to `PhotoGallery`. A policy's page has no `PhotoGallery`, so its `useFileDrop` takes every path and refuses a photo with "{name} wasn't attached. A policy has no photos; documents can be PDF, TIFF, text, CSV, RTF, Word, spreadsheet or OpenDocument files." (FR-007). The same applies when the backend refuses a photo picked in the chooser, in place of "Add it under Photos instead".
  - **The full note** (`fullNote`) reads "This policy has 50 documents, …".
- `PolicyPage` lays the card and `DocumentList` out in `record.css`'s `hd-record__grid`: the card in `hd-record__main`, the documents in `hd-record__side`. A modifier drops the grid's top margin, because the page starts with the card. Below 1000px it is one column, as the record pages are (FR-002, owner's D1 B). The pinned `RunningHead` is unchanged.
- `PolicyDeleteDialog` shows "Its N documents are deleted with it, and can't be recovered." ("Its document is …" for one) as a note below the description, when `documentCount > 0` (FR-006, owner's D2 A). It uses the dialog's existing `hd-form-note` style and the `file` icon.
- `PolicyCard` and the Insurance page are unchanged (FR-014, owner's D5 A).

**Rationale**: UI consistency (constitution III): the same list, rows, menu, viewer and dialogs as a record's (017 contracts/ui-document-opening.md §1). Accessibility: the controls are `DocumentList`'s, already reachable by keyboard and named per document. The new dialog line is plain text inside the dialog, read with its content.

## §8 Pending changes, locking, backups

**Decision**: Nothing changes. Documents aren't part of the policy form's draft (003 FR-039), so they're saved at once. The `document_attachments_marks_backup_due_*` triggers are recreated (§2), so adding or removing a policy's document marks a backup due (FR-011). On a lock the page unmounts and the opened copies are deleted (007 FR-011, unchanged).

## §9 Seed, screenshots, logs

**Decision**: `examples/support/main_collection.rs` attaches two documents (a PDF declarations page and a text letter) to its current policy, so `human_seed_coverage_test.rs` sees `document_attachments.policy_id` filled (FR-013). The screenshot walk's policy page shot (`10-policy-*`) then shows the Documents column, and a delete dialog shot for that policy shows the documents line. No new log line names a document or a policy. The existing document command lines are fixed text (FR-012, 013 FR-016).

## §10 Attack surface

**Decision**: No new command, file outside the existing globs, or Cargo feature. Three entries are reworded in `docs/attack-surface.md`:
- `ipc-commands`: the document commands' `owner` now takes a `policy` kind, checked in Rust (enum and an existing row of its table).
- `plaintext-lifetime`: its "deleted record's text" question names a deleted policy's documents.
- `database-files`: the first upgrade step after 0.1.0 is a table rebuild.

Every **Since** line notes 019.
