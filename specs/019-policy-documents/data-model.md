# Data Model: Documents on an Insurance Policy

## Entity: Document (`document_attachments`, changed)

The rebuilt table, from the upgrade step `0004_policy_documents` ([research.md §2](research.md)):

| Column | Type | Rule |
|---|---|---|
| `id` | INTEGER PRIMARY KEY | Unchanged; kept by the rebuild, so the names index's `rowid` still matches. |
| `uid` | TEXT NOT NULL UNIQUE | Unchanged (009 FR-001): the version 4 `CHECK`; never changes (`document_attachments_uid_fixed`). |
| `firearm_id` | INTEGER → `firearms(id)` ON DELETE CASCADE | Unchanged. |
| `accessory_id` | INTEGER → `accessories(id)` ON DELETE CASCADE | Unchanged. |
| `policy_id` | INTEGER → `insurance_policies(id)` ON DELETE CASCADE | **New.** NULL for every document that existed before the upgrade. |
| `file_bytes` | BLOB NOT NULL | Unchanged. |
| `original_filename` | TEXT NOT NULL | Unchanged. |
| `mime_type` | TEXT NOT NULL | Unchanged. |
| `created_at` | TEXT NOT NULL | Unchanged. |

**Owner check** (replaces `(firearm_id IS NULL) <> (accessory_id IS NULL)`): exactly one of the three is set:

```sql
CHECK ((firearm_id IS NOT NULL) + (accessory_id IS NOT NULL) + (policy_id IS NOT NULL) = 1)
```

**Indexes**: `idx_document_attachments_firearm (firearm_id)` and `idx_document_attachments_accessory (accessory_id) WHERE accessory_id IS NOT NULL`, both unchanged. **New:** `idx_document_attachments_policy (policy_id) WHERE policy_id IS NOT NULL`.

**Triggers** (recreated word for word): `document_attachments_uid_fixed`; `document_attachments_marks_backup_due_after_insert`, `_after_update`, `_after_delete`; `document_names_fts_after_insert`, `_after_delete`, `_after_update`.

**Lifecycle**:
- **Added**: to an existing firearm, accessory or policy, within that owner's limits (50 documents; 30 MiB each; 1 GiB of attachments in all).
- **Deleted**: one at a time, or with its owner (cascade).
- After any deletion, `reclaim_deleted_record` merges the names index and vacuums the file.

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): a delete no longer runs `VACUUM`; it returns the freed pages, and the next close or lock rewrites the file ([the database](../../docs/architecture/database.md))._

## Entity: Insurance policy (`insurance_policies`, unchanged)

No column changes. A policy now owns 0 to 50 documents. Its documents are deleted with it.

## Derived: `PolicyDeletionImpact.documentCount` (new)

`SELECT COUNT(*) FROM document_attachments WHERE policy_id = :id`. It is read for the delete dialog (FR-006), and it tells `delete_insurance_policy` whether to reclaim the file's space after the commit.

_Amended by [spec 024](../024-insurance-search/research.md): every policy delete now reclaims the file's space, so the count no longer decides it (§4)._

## Shape: `DocumentOwner` (new, Rust and TypeScript)

| Kind | Table | Owner column | Noun | Has photos |
|---|---|---|---|---|
| `firearm` | `firearms` | `firearm_id` | firearm | yes |
| `accessory` | `accessories` | `accessory_id` | accessory | yes |
| `policy` | `insurance_policies` | `policy_id` | policy | no |

`RecordRef` (firearm or accessory) converts into it. Nothing converts the other way, so a policy can't reach anything that takes a `RecordRef`.

## What the upgrade must keep

Every document row of a 0.1.x database keeps its `id`, `uid`, owner, `file_bytes`, `original_filename`, `mime_type` and `created_at`, and gains `policy_id` = NULL. The names index stays consistent with the table (`integrity-check`), so the collection and Accessories searches find the same records by document name. The step changes no other table. The `tests/release_upgrade_test.rs` `declared_change` for `0004_policy_documents` says exactly this.
