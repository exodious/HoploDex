# Data Model: Documents Filter

No schema change, no migration, no import or export column, and no seed column. The human-testing seed is checked for an accessory with a document (research.md §10).

## Filter choice (not stored)

| Name | Values | Default | Where kept |
|------|--------|---------|------------|
| `documents` | `any`, `with`, `without` | `any` | collection `BrowseState`; Accessories `AccessoryBrowseState`; `AppShell`'s `policyDocuments` for the Insurance page |

Kept while the user moves between pages and records; reset when a database is opened (the shell's state is rebuilt). Never written to the database or the machine's settings (spec FR-011).

## Read from existing tables

`document_attachments` (007, 019): `firearm_id`, `accessory_id` or `policy_id` (exactly one is set). A record "has documents" when a row names it (spec FR-002, FR-014). Documents of a mounted record name that record, never its mount.
