# Contract: Tauri IPC Commands (delta)

This is a **delta** against [006's export and import commands](../../006-accessory-links/contracts/tauri-commands.md#export-and-import-amended), as amended since. No command is added or removed. Each command keeps its name, its session scoping and its errors, except as below.

## `get_export_scope`

```ts
output: {
  firearmCount: number;
  accessoryCount: number;
  policyCount: number;            // new (016 FR-005)
  includesRegistration: boolean;
  includesAccessories: boolean;
}
```

- **All**: every policy.
- **Filtered**: the policies the exported firearms and accessories name, plus every blanket policy (FR-003; research.md §3).

The dialog names policies in its note when `policyCount > 0`.

## `export_collection`

- **Input**: unchanged.
- **`ExportResult`** gains:
  - `policySpreadsheetPath: string | null`: the policy CSV file; `null` for a workbook (its "Policies" sheet is in `spreadsheetPath`) and when no policy is exported;
  - `exportedPolicyCount: number`.
- **The network-export confirmation** (`confirm_export_folder`, `ConsentRequest::NetworkExport`) counts policies among the records it says will be written.

## `import_collection`

- **`fileTokens`**: one to **three** tokens.
- **Before any row is saved**, `VALIDATION_ERROR` with the messages in contracts/spreadsheet-format.md when:
  - two tables of one kind are given;
  - a CSV file's header is none of the three tables', or has more than one of `firearm_type`, `kind` and `policy_number` (018 FR-015);
  - no sheet of a workbook is one of the three tables (018 FR-013);
  - more than three files are given.
- **`skippedSheets`**: a workbook sheet whose header is no table (none of the three columns, or more than one) is skipped and named here, and the workbook's other sheets are imported (018 FR-009, FR-011).
- **`ImportTable`** gains `"policies"`, on every `RowError`, warning and `ImportConflict`.
- **`ImportConflict`**:
  - `existingRecord: RecordRef | null`: `null` for a policy row (a policy is not a firearm or accessory).
  - `policy: { name: string; insuranceCompany: string; policyNumber: string } | null` (new): the row's values, for a policy row; `null` otherwise.
  - For a policy row:
    - `duplicateAllowed` is always `false`;
    - `make` and `model` are `""`;
    - `serialNumber` and `kindName` are `null`;
    - `mounted` is `[]`.
  - The conflict's id is `{session}-policies-row-{n}`.
- **`ImportResult`** gains `importedPolicyCount: number` (the policy rows among `importedCount`). `importedCount`, `updatedCount` and `skippedCount` count all three tables.
- **Row errors** new to this feature:
  - the policy form's messages, each prefixed with its column (`policy_number: Policy number is required.`);
  - the record-ID messages across three tables;
  - "insurance_policy_name: {name} wasn't imported (Policies, row {n}), so this firearm wasn't either." (or "this accessory").
- **Progress** (`import_collection:progress`, `importing`): `total` counts the rows of all three tables.

## `resolve_import_conflicts`

For a policy conflict:
- **`skip`**: the policy is unchanged.
- **`overwrite`**: replaces every field with the row's, keeping the policy's identifier, through the policy form's checks. A refusal (the name is another policy's, the dates overlap another blanket policy, the policy changed since the file was read) leaves the conflict open in `unresolved` with the form's message, prefixed with its column.
- **`duplicate`**: chosen or given as `applyToRemaining`, it is never applied to a policy conflict. The conflict stays open in `unresolved` with "A policy is kept or replaced, never added as new."
- **`withMounted`**: ignored.
- **Counts:** a saved policy counts in `resolvedCount`, and in the stop's `importedCount` as a saved row.
