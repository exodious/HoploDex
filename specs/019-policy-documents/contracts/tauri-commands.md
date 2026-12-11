# Contract: Tauri commands (spec 019)

These are changes to [007 contracts/tauri-commands.md](../../007-document-preview/contracts/tauri-commands.md) and to 001's insurance commands. No command is added or removed, and the ACL manifest is unchanged. Arguments are camelCase over IPC, and every command is session-scoped as before.

## Shapes

### `DocumentOwner` (new)

```ts
type DocumentOwner = { kind: "firearm" | "accessory" | "policy"; id: number };
```

What owns a document. `RecordRef` (`{ kind: "firearm" | "accessory", id }`) is unchanged and is not accepted where `DocumentOwner` is required, or the other way round, beyond the firearm and accessory kinds they share. Any other `kind` fails deserialization, and the command is refused before it runs.

### `DocumentSummary` (amended)

`owner` is now a `DocumentOwner`. All other fields are unchanged (007).

## Document commands (amended: `owner`)

### `list_documents({ owner: DocumentOwner }) → DocumentSummary[]`

The owner's documents in the order they were added. An owner with no documents, or one that doesn't exist, gives `[]`, as today.

### `add_document({ owner: DocumentOwner, fileBytes, originalFilename }) → DocumentSummary`

### `add_document_from_path({ owner: DocumentOwner, path }) → DocumentSummary`

Everything 007 says still applies: the size check, the content check, the type allowlist, the drop grant and reach. Two additions:

- `NOT_FOUND`, "No policy was found with that id.", when `owner` is a policy that doesn't exist (as for a firearm or an accessory).
- `ATTACHMENT_LIMIT_REACHED`, "This policy has 50 documents, the most it can have.", and `ATTACHMENT_TOO_LARGE`, "This policy's documents can total at most 1 GiB.", worded for a policy. The second counts only documents, because a policy has no photos.

### `delete_document`, `open_document`, `open_preview` and the other preview commands

Unchanged. They take a document id, and they behave the same whoever owns the document.

## Insurance commands

### `get_policy_deletion_impact({ id }) → PolicyDeletionImpact` (amended)

```ts
type PolicyDeletionImpact = {
  // … every field as today …
  /** 019 FR-006: how many documents are deleted with the policy. */
  documentCount: number;
};
```

### `delete_insurance_policy({ id, confirmed, scheduledFirearms? }) → DeletePolicyResult` (amended behavior)

The policy's documents are deleted in the same transaction (cascade). When there were any, the file's freed space is reclaimed after the commit: the document-names index is merged and the file is vacuumed, as `delete_firearm` does (019 FR-005). The result shape is unchanged. Moving or unscheduling the scheduled records is unchanged (001 FR-034, 006 FR-009).

_Amended by [spec 024](../../024-insurance-search/contracts/tauri-commands.md#delete_insurance_policy-amended-behavior): the space is reclaimed after every policy delete, with or without documents, since the policy's own words are in a search index too._

_Amended 2026-12-10 ([issue 417](https://github.com/exodious/HoploDex/issues/417)): a delete no longer runs `VACUUM`; it returns the freed pages, and the next close or lock rewrites the file ([the database](../../../docs/architecture/database.md))._

## Search and export

`list_firearms`, `list_accessories` and `export_collection` are unchanged (019 FR-009, FR-010). A policy's document never makes a firearm or an accessory match, and export writes no documents yet (#291).
