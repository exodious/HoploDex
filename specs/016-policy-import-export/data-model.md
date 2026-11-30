# Data Model: Insurance Policies Through the Spreadsheet

There is no schema change (spec Assumptions). `insurance_policies` already has `uid` (009 FR-001), the unique name index (009 FR-007) and the date check. This file describes the spreadsheet table, the import's working state, and the changed wire shapes.

## Policy table (spreadsheet)

One row per policy; columns in contracts/spreadsheet-format.md. Each cell maps to a field:

_Amended by [spec 026](../026-blanket-item-limit/contracts/spreadsheet-format.md): the `blanket_coverage_limit` field's column is `unscheduled_coverage_limit`, followed by three columns for the policy's other unscheduled coverage settings._

| Column | `insurance_policies` field | Export | Import (into `InsurancePolicyInput`) |
|---|---|---|---|
| `record_id` | `uid` | always written | optional; matching (research.md §6) |
| `name` | `name` | as stored | required |
| `policy_number` | `policy_number` | as stored | required |
| `insurance_company` | `insurance_company` | as stored | required |
| `blanket_coverage_limit` | `blanket_coverage_limit` | whole dollars, blank when absent | `parse_whole_dollars`; blank = no blanket coverage |
| `effective_start_date` | `effective_start_date` | `YYYY-MM-DD` | required; `parse_import_date` (018 FR-001), then `YYYY-MM-DD` |
| `effective_end_date` | `effective_end_date` | `YYYY-MM-DD` | required; `parse_import_date` (018 FR-001), then after the start |
| `company_contact` | `company_contact` | blank when absent | optional |
| `agent_name` | `agent_name` | blank when absent | optional |
| `agent_contact` | `agent_contact` | blank when absent | optional |
| `notes` | `notes` | blank when absent | optional; stored trimmed (`normalized_notes`) |

Not in the table:
- `id`, `created_at` and `updated_at`;
- in-force status (worked out from the dates);
- the records scheduled under the policy (they name it in their own rows);
- documents (none exist, #118).
  _Amended by [spec 019](../019-policy-documents/data-model.md): policies can have documents now (`document_attachments.policy_id`); the table still holds none of them (019 FR-010)._

## Rust shapes (services/spreadsheet.rs)

- `POLICY_COLUMNS: &[&str]`: the 11 columns above, in order.
- `PolicyExportRow`: 11 `String` fields; `as_fields() -> [&str; 11]`.
- `RawPolicyRow`: 11 `Option<String>` fields, built by `from_cells` through `HeaderMap`, as `RawAccessoryRow` is.
- `TableKind::Policies`, `TableRows::Policies(Vec<RawPolicyRow>)`, and `Rows::Policies` in `TableReader`.
- `write_policy_csv(out, rows)`; `write_workbook(out, firearms, accessories, policies: Option<&[PolicyExportRow]>)`.

## Export state (commands/import_export.rs)

- `ExportRecords { firearm_ids, accessory_ids, policy_ids }`: `policy_ids` is every policy for `"all"`. For `"filtered"` it is the policies the exported firearms and accessories name, plus every blanket policy (research.md §3), in id order.
- `ExportFiles`: the sibling CSV files reserved together (`-accessories`, `-policies`), each removed if the export doesn't fill it.

## Import state (commands/import_export.rs)

- **`PolicyNames`**: `HashMap<String, PolicyOutcome>`, keyed by the row's name trimmed, with A–Z letters lowercased. It is built while the policy rows are imported and read by every firearm and accessory row.
  - `PolicyOutcome::Policy(i64)`: the policy the row created or matched.
  - `PolicyOutcome::Failed(usize)`: the row number of a policy row that failed.
  - The first row with a name that created or matched a policy decides its entry; `Failed` holds the first failing row only while no row with that name has landed.
- **`seen`**: identifier → `(ImportTable, row)`, now across three tables.
- **`Target`**: what a row became or, for a conflict, matched. `Record(RecordRef)` or `Policy(i64)`.
- **`PendingInput::Policy(Box<InsurancePolicyInput>)`**: a matching policy row as it would be saved. `disposition()` is `None` for it.
- **`PendingConflict.existing: Target`**, with `existing_uid` read from the matched record's table (`insurance_policies.uid` for a policy).
- **`RecordIdOwner`** (services/import_matching.rs): what `find_by_record_id` returns. `Record(RecordRef)` or `Policy(i64)`.

### A policy row's states

```text
row read ──► record_id malformed / reused / another kind's ──► Failed (row error)
        └──► matched (by record_id, else by name) ──► Conflict ─┬─ Keep: unchanged (skipped)
        │                                                      ├─ Replace: update_policy ─┬─ saved (updated)
        │                                                      │                          └─ refused: unresolved, stays open
        │                                                      └─ Add as new: refused, stays open
        └──► no match ──► create_policy_with_uid ─┬─ Created (added)
                                                  └─ refused by a rule ──► Failed (row error)
```

A firearm or accessory row naming the policy:
- **Created or Conflict:** the row is scheduled under that policy (a Conflict schedules it under the matched one).
- **Failed:** the row fails, naming the policy row.

## Wire shapes (contracts/tauri-commands.md)

| Shape | Change |
|---|---|
| `ImportTable` | adds `"policies"` |
| `ImportConflict` | `existingRecord: RecordRef \| null` (null for a policy row); new `policy: { name, insuranceCompany, policyNumber } \| null` |
| `ImportResult` | new `importedPolicyCount` |
| `ExportScope` | new `policyCount` |
| `ExportResult` | new `policySpreadsheetPath: string \| null`, `exportedPolicyCount` |
| `ImportCollectionInput.fileTokens` | up to three |

## Validation (unchanged rules, new source)

A policy row is checked by `validate_insurance_policy_input`, `check_name_unique` and `check_blanket_overlap` (001 FR-027, FR-036; 008 research.md §10; 009 FR-007), through `insurance::ops`. Row errors name the column (`sheet_column`); the messages are the form's.
