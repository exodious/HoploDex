# Contract: Spreadsheet Format (delta)

This is a **delta** against [the 006 spreadsheet contract](../../006-accessory-links/contracts/spreadsheet-format.md), as amended by 008, 009 and the later dated notes. It adds a third table, the policy table.

Every rule not named here is unchanged:
- columns are read by header, trimmed and in any letter case;
- unknown headers are ignored;
- a duplicate known header stops the import, naming the file and sheet;
- amounts are whole dollars, at most $99,999,999;
- dates are `YYYY-MM-DD`;
- CSV cells are protected against formula injection, and XLSX cells are typed strings;
- 008's limits apply to every table.

## Three tables

| Format | Firearm table | Accessory table (only with an accessory) | Policy table (only with a policy) |
|---|---|---|---|
| XLSX | sheet **"Firearms"** of `{base}.xlsx` | sheet **"Accessories"** | sheet **"Policies"**, after the others |
| CSV | `{base}.csv` | `{base}-accessories.csv` | `{base}-policies.csv`, beside them |

- `{base}` and the reservation are as before (#68, #74): an export reserves every file it writes as new, and a name is free only if all of them are.
- Policies have no photos and no documents (FR-004), so `{base}_photos/` holds none of theirs.
  _Amended by [spec 019](../../019-policy-documents/spec.md): policies can have documents now; the export writes none of them, as for every record (019 FR-010)._
  _Amended by [spec 025](../../025-export-documents/contracts/spreadsheet-format.md): the export writes them, with every record's, into `{base}_documents/`, and the policy table ends in `document_filenames`._

**Which policies** (FR-003):
- **Whole collection**: every policy (current, expired, future, and one no record names).
- **Filtered**:
  - the policies the exported firearms and accessories name in `insurance_policy_name`;
  - plus every blanket policy (one with a `blanket_coverage_limit`), whatever its dates;
  - no other policy.

## Recognising a table on import (FR-007)

Import takes one workbook, one CSV file, or **up to three** files picked together. Every non-blank sheet is recognised by its header row:

| Header row has | It is |
|---|---|
| `firearm_type`, no `kind`, no `policy_number` | the firearm table |
| `kind`, no `firearm_type`, no `policy_number` | the accessory table |
| `policy_number`, no `firearm_type`, no `kind` | the policy table |
| any other mix, or none of them | not a table: **the import stops** |

_Amended by [spec 018](../../018-import-dates-and-sheets/contracts/spreadsheet-format.md): a workbook's sheet that is not a table is skipped and named in the import report ("Its header has no firearm_type, kind or policy_number column.", or "Its header has both firearm_type and policy_number; a table has only one of them." naming the columns it has); only a CSV file, or a workbook with no table at all ("{file}: no sheet is a HoploDex firearm, accessory or policy table. A table's header needs a firearm_type, a kind or a policy_number column."), stops the import._

**The stop messages:**
- None of them: "{file}: this isn't a HoploDex firearm, accessory or policy table. Its header needs a firearm_type, a kind or a policy_number column."
- More than one, named in the order firearm_type, kind, policy_number: "{file} has both firearm_type and policy_number; a table has only one of them.", or with all three "{file} has firearm_type, kind and policy_number; a table has only one of them."
- "{file} and {other file} both hold {firearms \| accessories \| insurance policies}. Pick at most one firearm table, one accessory table and one policy table."
- More than three files: "Pick at most one firearm table, one accessory table and one policy table: at most three files."

**Which tables an import needs:** any one may be imported alone. With no policy table, no policy is added or changed. A firearm or accessory table exported before this feature imports as before.

## Policy table: columns

In export order (`POLICY_COLUMNS`):

_Amended by [spec 026](../../026-blanket-item-limit/contracts/spreadsheet-format.md): `blanket_coverage_limit` is named `unscheduled_coverage_limit`, and three columns follow it: `limit_per_firearm_or_accessory`, `mounted_accessories_share_limit` and `covers_unattached_accessories`, which a row with an unscheduled coverage limit requires._

| # | Column | Export | Import rule |
|---|---|---|---|
| 1 | `record_id` | the policy's identifier (a lowercase UUID) | optional; see "Record ID" |
| 2 | `name` | text | **required**; at most the form's short-text maximum; no other policy's (ignoring A–Z case and surrounding spaces) |
| 3 | `policy_number` | text | **required**; short-text maximum |
| 4 | `insurance_company` | text | **required**; short-text maximum |
| 5 | `blanket_coverage_limit` | whole dollars; blank for a schedule-only policy | optional; whole dollars, zero or more; blank = no blanket coverage |
| 6 | `effective_start_date` | `YYYY-MM-DD` | **required**; read by 018's rules (018 FR-001), then `YYYY-MM-DD` |
| 7 | `effective_end_date` | `YYYY-MM-DD` | **required**; read by 018's rules (018 FR-001), then `YYYY-MM-DD`, after the start |
| 8 | `company_contact` | text | optional; short-text maximum |
| 9 | `agent_name` | text | optional; short-text maximum |
| 10 | `agent_contact` | text | optional; short-text maximum |
| 11 | `notes` | text | optional; long-text maximum; trimmed |

**Rules across rows:**
- **Blanket overlap:** at most one blanket policy is in force on any day (001 FR-036). Rows are checked in file order against the database as it stands. Of two blanket rows whose dates overlap, the first is imported and the second is a row error at `effective_start_date` naming the first, in the form's words ("These dates overlap the blanket policy {name} ({start} to {end}). …").
- **Order:** the policy table is imported before the other two, whatever the order of the files or sheets.

## Record ID (`record_id`)

As 006's "Record ID", across three tables:

- **Malformed:** "record_id: "{value}" is not a record ID".
- **Used by an earlier row of any table**, in import order (the policy table first, then firearms, then accessories): "record_id: {value} is also used by {Firearms | Accessories | Policies}, row {n}".
- **Another kind's:**
  - on a policy row: "record_id: {value} belongs to a firearm" (or "an accessory");
  - on a firearm or accessory row: "record_id: {value} belongs to an insurance policy".
- **Matching a policy row:** by its identifier first. When it has none, or the identifier matches no policy, by its `name`, with 009 FR-007's comparison.
- **A policy created from a row** keeps the row's identifier, or gets a new one when the row has none. **Replace** keeps the existing policy's identifier.

## `insurance_policy_name` (firearm and accessory tables)

The column is unchanged. What it resolves to (FR-011, FR-012):

1. **A policy row in this import with that name** (009 FR-007's comparison):
   - **created or matched:** the row is scheduled under that policy, the matched one for a conflict, whatever is decided for it;
   - **failed:** the row is a row error: "insurance_policy_name: {name} wasn't imported (Policies, row {n}), so this firearm wasn't either." ("this accessory" in the accessory table).
2. **Otherwise, a policy in the database with that name.**
3. **Otherwise** a row error: "Unknown insurance policy: {name}", as today.

## The import report

- **Table names:** policy rows are "Policies, row {n}" in every row error, warning and conflict.
- **Counts:** policy rows count in imported, updated and skipped. `importedPolicyCount` gives the policies on their own.
- **Conflicts:** a matching policy row is named by the row's policy name, with its insurance company and policy number under it. It offers keep or replace only (FR-010).

## Blank spreadsheet (spec 015)

Spec 015 landed first, so this feature adds the policy table to the blank spreadsheet (`services::import_template`):
- a "Policies" sheet after "Accessories" in the workbook, or `hoplodex-import-template-policies.csv`;
- with all of `POLICY_COLUMNS` (none is export-only);
- with these header notes:

_Amended by [spec 026](../../026-blanket-item-limit/contracts/spreadsheet-format.md): the coverage limit's column is `unscheduled_coverage_limit`, its note says "The unscheduled coverage limit.", and the three columns that follow it have notes of their own._

| Column | Note |
|---|---|
| `record_id` | Optional. Leave blank for a new policy; HoploDex gives it an ID. The ID of a policy you already have matches that policy. |
| `name` | Required. A name of your own for the policy, different from every other policy's. Firearms and accessories name it in insurance_policy_name. |
| `policy_number` | Required. As on the policy. |
| `insurance_company` | Required. The insurer. |
| `blanket_coverage_limit` | Optional. Leave blank for a policy that covers only what is scheduled under it. Whole dollars, for example 450. A $ sign and commas are fine; cents are not. |
| `effective_start_date` | Required. The date coverage starts, as YYYY-MM-DD, for example 2024-03-01. |
| `effective_end_date` | Required. The date coverage ends, as YYYY-MM-DD, after the start date. |
| `company_contact` | Optional. The insurer's phone number, email or address. |
| `agent_name` | Optional. The agent's name. |
| `agent_contact` | Optional. The agent's phone number or email. |
| `notes` | Optional. Any text. |

The firearm and accessory tables' `insurance_policy_name` note becomes "Optional. The name of an insurance policy in this database or on the Policies sheet, to schedule it under that policy."

## Column layout check

- `export_test.rs` holds the exact header row of each of the three tables.
- `human_seed_coverage_test.rs` checks that the import samples fill every column of all three.
