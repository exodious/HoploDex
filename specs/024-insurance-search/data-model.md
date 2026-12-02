# Data Model: Search the Insurance Page

No table or column changes. Upgrade step `0005_policy_search` makes these changes:

## Virtual table: `insurance_policies_fts`

External-content FTS5 over `insurance_policies` (`content_rowid = 'id'`), `tokenize = 'trigram remove_diacritics 1'`.

Columns: `name`, `policy_number`, `insurance_company`, `company_contact`, `agent_name`, `agent_contact`, `notes`.

Triggers: `insurance_policies_fts_after_insert`, `_after_delete`, `_after_update`, as `accessories_fts`'s. The step ends with `'rebuild'`, which indexes the existing policies.

## Index: `idx_document_attachments_policy` (redefined)

From `(policy_id)` to `(policy_id, original_filename)`, still `WHERE policy_id IS NOT NULL` (research.md §6).

_Amended 2026-12-02: `0009_document_indexes` widens it again, to `(policy_id, original_filename, mime_type, created_at)`, so a policy's document list reads the index alone (see [001 FR-010](../001-firearms-inventory/spec.md))._

## Reused

- `document_names_fts` (007, 019): already holds every document's name, a policy's included.

The index is derived data: it is not exported or imported, needs no seed record, and does not by itself mark a backup due (its writes come with a policy's).
