# Research: Insurance Policies Through the Spreadsheet

The owner's answers are in [spec.md](spec.md) Clarifications, 2026-11-28. This file records how they are built. Each section gives the decision, the rationale, and the alternatives considered.

## §1 The policy table's columns

- **Decision**: `POLICY_COLUMNS`, in the policy form's order: `record_id, name, policy_number, insurance_company, blanket_coverage_limit, effective_start_date, effective_end_date, company_contact, agent_name, agent_contact, notes`.
  - Export writes the stored values: amounts as plain whole dollars (`dollars_to_string`), dates as stored (`YYYY-MM-DD`), and blank for an absent optional field.
  - Nothing derived is written: no in-force, expired or expiring flag, no count of what is scheduled.
  - `record_id` is first, as in the other two tables.
- **Rationale**:
  - The form's order is the order the user knows.
  - `record_id` first matches 006.
  - Derived values would be stale on import and are worked out from the dates anyway (spec Edge Cases).
- **Alternatives**: alphabetical order (no other table uses it); a `scheduled_count` column (derived, and wrong after any edit).

## §2 Recognizing the table, and three files

- **Decision**: `recognize` looks at three headers.
  - The table kinds:

    | `firearm_type` | `kind` | `policy_number` | Table |
    |---|---|---|---|
    | yes | no | no | Firearms |
    | no | yes | no | Accessories |
    | no | no | yes | Policies |
    | any other mix | | | not a table |

  - **The stop message** becomes "{source}: this isn't a HoploDex firearm, accessory or policy table. Its header needs a firearm_type, a kind or a policy_number column." when the header has none of the three, and names the ones it has when it has more than one: "{source} has both firearm_type and policy_number; a table has only one of them." ("{source} has firearm_type, kind and policy_number; …" with all three).
  - **Files:** `check_files` accepts up to three files ("Pick at most one firearm table, one accessory table and one policy table: at most three files.").
  - **Same table twice:** `collect_tables` returns the third table, and a second copy of a table is the same stop as today, with the new wording.
  - **The helper:** the `--import-helper` frames carry cells, not tables, so the helper doesn't change. `import_reader::client`'s `seen` list and `discard_rows` handle a third kind as they handle two.
- **Rationale**:
  - A policy table has no `firearm_type` and no `kind`, and the firearm and accessory tables have no `policy_number`, so the three are disjoint.
  - A sheet exported before this feature is recognized as before.
- **Alternatives**: recognizing by sheet name ("Policies"). That fails for CSV, and 006 chose headers.

## §3 Which policies an export takes

- **Decision**: `ExportRecords` gains `policy_ids`.
  - **The whole collection** (`scope = "all"`): every policy, by id.
  - **Filtered**: one query over the exported ids:

    ```sql
    SELECT id FROM insurance_policies
    WHERE blanket_coverage_limit IS NOT NULL
       OR id IN (SELECT insurance_policy_id FROM firearms WHERE id IN (SELECT value FROM json_each(:firearms)))
       OR id IN (SELECT insurance_policy_id FROM accessories WHERE id IN (SELECT value FROM json_each(:accessories)))
    ORDER BY id
    ```

  - **Counts:** `get_export_scope` returns `policy_count`.
  - **The network-export confirmation** (`confirm_export_folder`) counts `firearm_count + accessory_count + policy_count` records.
- **Rationale**:
  - D5 B.
  - A blanket policy covers every unscheduled item while it is in force, current or not, so every blanket policy goes, without working out in-force dates in the export.
  - The confirmation names how much the export writes, and policies are part of it.
- **Alternatives**: only the blanket policies in force today (that leaves out an expired policy that covered a disposed item, and drifts with the date); every policy (D5 C, rejected for disclosure).

## §4 Writing the files

- **Decision**:
  - **Workbook:** `write_workbook` takes `policies: Option<&[PolicyExportRow]>` and writes a "Policies" sheet after "Accessories" (or after "Firearms" when there is no accessory sheet).
  - **CSV:** `write_policy_csv` writes `{base}-policies.csv`.
  - **Reserving the files:** `ExportFiles::reserve` reserves each sibling CSV the export needs (`-accessories`, `-policies`) in one loop, exclusively, as it reserves the accessory file today. A name is free only if all of its files are.
  - **An unused file:** a reserved file the export doesn't fill (every id gone) is removed, as `discard_accessory_csv` does.
  - **Result:** `ExportResult` gains `policy_spreadsheet_path` and `exported_policy_count`. Policies have no photos, so the photos folder and count are unchanged.
- **Rationale**:
  - The accessory file's code and a copy of it would be two near-identical blocks, so the sibling-CSV reservation becomes one loop over the suffixes.
  - The guarantee of 006 and #74 (nothing existing is overwritten or reused) holds for the third file.
- **Alternatives**: always writing an empty policy CSV (it adds a file to every export of a collection without policies, and US1-4 says no table is written).

## §5 Import order, and the names firearm and accessory rows use

- **Decision**: `import_collection_stoppable` imports the policy rows first, then the firearm rows, then the accessory rows (progress counts all three).
  - **The name map:** while the policy rows are imported it builds a `PolicyNames` map, keyed by the row's name trimmed and with A–Z letters lowercased (the same comparison as `POLICY_LOOKUP_SQL`'s `COLLATE NOCASE`). Each entry holds one of:
    - `Policy(id)`: the policy the row created or matched;
    - `Failed(row)`: the row's error, by row number.
  - **One lookup helper** (`policy_for_row`) replaces the two copies of the policy lookup in `parse_row` and `parse_accessory_row`. It looks the row's `insurance_policy_name` up in `PolicyNames` first:
    - `Policy(id)` schedules the row under that policy;
    - `Failed(n)` is the row error `insurance_policy_name: {name} wasn't imported (Policies, row {n}), so this firearm wasn't either.` (or `this accessory`);
    - a name not in the map goes to `POLICY_LOOKUP_SQL`, and a miss is `Unknown insurance policy: {name}`, as today.
  - **A blank name** fails its row on the policy form's own "Name is required." and puts nothing in the map.
  - **Two rows with one name:** the first row that created or matched a policy decides the entry. A `Failed` entry stays only when no row with that name landed. A failed row followed by one that lands is not a failure for the firearms naming it.
  - **Snapping:** 004's spelling snapping is not applied to policy rows. It covers make, model, cartridge, caliber and the registration fields, none of which a policy has.
- **Rationale**:
  - FR-011 and FR-012 (D4 A).
  - The map is what makes a renamed policy (matched by ID under a new name) reachable by its new name before any decision is made (US2-5, Edge Cases).
  - A failed row's name must not fall through to the database: a same-named older policy would schedule the firearm by a guess (009 FR-006).
- **Alternatives**: looking only in the database after the policy rows (it misses a renamed matched policy and lets a failed row's name match a stale policy); a second pass for firearm rows (no benefit over ordering the tables).

## §6 Matching a policy row

- **Decision**: in order:
  - **The ID:** `row_record_id` parses the row's `record_id` and checks `seen`, which now holds the identifiers of all three tables, so an ID used by an earlier row of any table is a row error.
  - **Whose ID it is:** `import_matching::find_by_record_id` now searches policies too and returns `RecordIdOwner { Record(RecordRef), Policy(i64) }`.
    - On a policy row, an ID that belongs to a firearm or accessory is a row error ("record_id: {uid} belongs to a firearm").
    - On a firearm or accessory row, a policy's ID is "record_id: {uid} belongs to an insurance policy".
  - **The name:** when the ID matches no policy, or the row has none, the row's name is looked up with `POLICY_LOOKUP_SQL`.
  - **No match:** the row creates a policy with the row's ID, or a new one when it has none.
- **Rationale**:
  - D2 A, FR-009.
  - The identifier is unique across firearms, accessories and policies only if the import checks all three. Without the cross-kind check, a firearm row could take a policy's identifier.
- **Alternatives**: matching by insurer and policy number. The issue listed it, but the owner chose ID then name. A policy number is not unique and is often reused at renewal.

## §7 Saving a policy row

- **Decision**:
  - **The cells:** a policy row is parsed into `InsurancePolicyInput`.
    - Text cells are as read, blank meaning absent.
    - The required text is `""` when blank, so the form's "is required" message names it.
    - `blanket_coverage_limit` goes through `parse_whole_dollars`, so a `$` and commas are accepted and cents or a sign are an error naming the column.
    - Dates go through `parse_import_date`, as the other tables' do (018 FR-001), blank being `""` so the form's "is required" message names it.
  - **Creating:** a new policy is created by a new `insurance::ops::create_policy_with_uid(conn, input, uid)`, with `create_policy` calling it with `None`. Both run `validate_insurance_policy_input`, `check_name_unique` and `check_blanket_overlap`.
  - **Errors:** a `VALIDATION_ERROR` becomes the row's error through `row_message`, whose `sheet_column` turns `policyNumber`, `insuranceCompany`, `blanketCoverageLimit`, `effectiveStartDate` and the rest into their column names.
  - **Overlapping blanket rows** are judged against the database as it stands, so of two overlapping rows the first in file order lands and the second fails, naming the first.
- **Rationale**:
  - FR-008: one set of rules, the form's, so nothing an import does can leave a state the form wouldn't allow.
  - A wrapper keeps the 131 existing `create_policy` calls unchanged. The firearm and accessory ops already take the uid as a parameter, but they have far fewer callers.
- **Alternatives**: a separate import validator (two copies of the rules, which drift).

## §8 Conflicts on policy rows

- **Decision**:
  - **The matched record:** `PendingConflict.existing` becomes `Target { Record(RecordRef), Policy(i64) }` (what a row became or matched, also used by `Landed::Created`), and `PendingInput` gains `Policy(Box<InsurancePolicyInput>)`. A policy conflict has `duplicate_allowed: false`.
  - **Mounts:** `outcomes` (which serves mounts) never holds a policy, and `list_mounted` skips policy conflicts (`disposition()` is `None` for them).
  - **`overwrite`:** calls `insurance::ops::update_policy` on the matched id, keeping its `uid`. A `VALIDATION_ERROR` (name taken, blanket overlap) goes to `unresolved`, and the conflict stays open.
  - **`duplicate`:** whether chosen or applied to the remaining rows, it is refused for a policy conflict. It goes to `unresolved` with "A policy is kept or replaced, never added as new." and stays open.
  - **`skip`:** the default, leaves the policy untouched.
  - **The ID check:** `record_uid` reads `insurance_policies.uid` for a policy, so the existing check ("The record this row matched has changed since the file was read") covers policies too.
  - **Scheduled rows:** firearm and accessory rows naming a matched policy were already scheduled under its id during the import (§5), whatever is decided.
- **Rationale**:
  - D3 A, FR-010.
  - The frontend already hides "Add as new" for `duplicateAllowed: false` and skips such rows in decide-all. The backend refusal is the boundary check.
- **Alternatives**: a separate list of policy conflicts (a second resolve loop, a second stop path and a second table in the dialog).

## §9 Wire shapes

- **Decision**:
  - **`ImportTable`** gains `Policies` (`"policies"`; heading "Policies").
  - **`ImportConflict`:**
    - `existing_record` becomes `Option<RecordRef>`: `None` for a policy row.
    - A new `policy: Option<PolicyConflictLabel { name, insurance_company, policy_number }>` holds the row's values for the report.
    - `make` and `model` are empty for a policy row.
  - **`ImportResult`** gains `imported_policy_count` (among `imported_count`).
  - **`ExportScope`** gains `policy_count`.
  - **`ExportResult`** gains `policy_spreadsheet_path` and `exported_policy_count`.
  - The frontend's `existingRecord` is read only by tests.
- **Rationale**:
  - One conflicts list keeps decide-all, the stop counts and the dialog's table as they are.
  - A policy is not a `RecordRef`. That type means a firearm or accessory to mounts, photos and documents, so it gains no variant.
- **Alternatives**: adding `Policy` to `RecordRef`/`RecordKind` (every match over them in mounts, photos, documents and pending changes would have to handle a kind that can't be mounted or photographed).

## §10 What the dialogs say

- **Decision**: contracts/ui.md, with the texts the owner approved in the mockups (D6 A).
  - **Export counts:** "49 firearms, 24 accessories and 5 insurance policies".
  - **The privacy note** gains "Insurance policies go too, with their policy numbers and the company's and agent's contacts." when the chosen scope holds a policy, or the scope couldn't be read.
  - **"Entire collection"** reads "Every firearm, accessory and insurance policy, including disposed ones."
  - **The filtered note** is "Includes everything mounted on these firearms, the insurance policies they're scheduled under, and the blanket policies."
  - **The result** lists a "Policies" path for CSV and counts policies.
  - **Import:** the description and the hint name policies, three files are the most, and conflicts and errors name "Policies, row N".
- **Rationale**: FR-005, FR-006, FR-013; constitution III keeps the existing patterns.

## §11 The blank spreadsheet (spec 015, PR #284)

- **Decision**: whichever of 015 and 016 lands second adds a "Policies" table to the template. 015 landed first (PR #284), so 016 adds it. Its notes are listed in contracts/spreadsheet-format.md "Blank spreadsheet".
  - **Where:** `import_template::columns`, `TABLES` and `note` take `TableKind::Policies`.
  - **One note changes:** `insurance_policy_name`'s note becomes "Optional. The name of an insurance policy in this database or on the Policies sheet, to schedule it under that policy."
- **Rationale**: 015 FR-002 gives the template every table import reads. The brief asks for coordination through the spec and a rebase onto whichever lands first.

## §12 Issues #282 and #283

- **Decision**: no change for them here. The policy table's date cells go through the same reading as the other tables' (`parse_import_date`), so #282's fix (018 FR-001) covers them: a date cell or a written date that names one day is read as that day, and one that could be two is a row error naming both, before the form's rules. #283 skips sheets that are no table. A Policies sheet is now a table, so it is read, not skipped.
- **Rationale**: the brief keeps them separate and asks for compatibility.

## §13 Performance

- **Decision**:
  - **Export:** one query for the filtered policies, one `SELECT *` by ids, one row per policy.
  - **Import:** a `HashMap` lookup per firearm or accessory row before the indexed `POLICY_LOOKUP_SQL`. Each policy row costs the form's three indexed checks.
  - With 100 policies this is negligible next to 20,000 records.
  - **Tests:** both gained policies (016 SC-005): `performance_test` times `get_export_scope` with 100 policies, and `import_largest_test` carries 100 policies and imports three CSV files.
- **Rationale**: SC-005; constitution IV.
- **Measured** (2026-11-28, the Linux dev container, release build, load average 2 to 6):
  - **`get_export_scope`** at 10,000 firearms, 10,000 accessories and 100 policies, half the firearms scheduled: 21 ms for the whole collection, and 98 ms filtered to every active firearm with what is mounted on them, against the 1 s action budget (`performance_test`'s `the_export_scope_with_policies_completes_within_the_action_budget_at_10k_plus_10k_records`). The other 25 performance tests pass unchanged.
  - **`import_largest_test`**, now with 100 policies at their maximum text, imported into an empty database:

    | Run | Workbook import | CSV import | Reading | Memory rise |
    |---|---|---|---|---|
    | `main`, before this feature (two CSV files, the policy made beforehand) | 199.1 s | 200.7 s | 1.3 s / 0.84 s | 35 MB / 34 MB |
    | This feature (three CSV files) | 208.5 s | 217.0 s | 1.4 s / 0.93 s | 35 MB / 2 MB |
    | This feature, an earlier run (load average falling from 9) | 257.9 s | 198.3 s | 1.9 s / 0.86 s | 34 MB / 3 MB |

    The runs vary by about 10% from one to the next, and the change shows no difference beyond that. The import has no budget (008 research.md); it runs in the background with progress, as before.

## §14 Attack surface and logging

- **Decision**: no new command, path, file read or helper.
  - **What reaches the database:** the import writes policies only through `insurance::ops`, so a policy row has the bounds a policy form submission has (008 research.md §10's text maxima, `checked_amount`'s cap, the date check, unique names, at most one blanket policy in force on any day).
  - **What leaves it:** the export writes policy text through the same writers, so CSV formula-injection protection and XLSX string cells apply.
  - **Logging:** the new debug lines name only phases ("import: policy rows"), never a name, number or count.
  - **`docs/attack-surface.md`:** the `import-export` entry gains the Asks in the plan's Constitution Check, and `src-tauri/src/commands/insurance.rs`'s two `ops` in **Code**.
- **Rationale**:
  - The threat model scopes out a crafted spreadsheet.
  - Integrity (malformed rows fail cleanly) stays in.
  - The reviewers' question is whether a row can get past a rule the form enforces.
