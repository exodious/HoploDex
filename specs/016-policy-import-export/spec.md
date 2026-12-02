# Feature Specification: Insurance Policies Through the Spreadsheet

**Feature Branch**: `fm/hoplodex-054-policy-import-export`

**Created**: 2026-11-28

**Status**: Draft

**Input**: User description: GitHub issue #54, "Import and export insurance policies through the spreadsheet". The export writes firearms and accessories, each naming its insurance policy by name, but never the policies themselves, so an export imported into an empty database loses every policy and every scheduled coverage amount with it (006 SC-002 had to require that the target database already have the same policies). The issue asks for a policy table beside the firearm and accessory tables, and lists the questions it raises: format, how an imported policy row is matched to an existing policy, conflicts, the order of tables and what a firearm row whose policy row failed becomes, blanket coverage, documents, the export dialog's disclosure, and which policies a filtered export takes. The request and its recorded decisions are reproduced under [Source Request](#source-request) so this spec stands on its own.

## Clarifications

### Session 2026-11-28

The owner took the recommendation on each question, asked together in one decision round.

- Q: What format does the policy table use? → A: A third table built like the accessory table: a "Policies" sheet after "Accessories" in a workbook, and a `{base}-policies.csv` file beside the other two in CSV, written only when the export includes a policy. Import recognises it by a `policy_number` header with neither `firearm_type` nor `kind`, and takes up to three files picked together. Its columns follow the policy form's order, and a blank blanket limit means no blanket coverage (FR-001, FR-002, FR-007).
- Q: How is an imported policy row matched to an existing policy? → A: By its `record_id` first; when it has none, or its ID matches no policy, by its name, compared as 009 FR-007 compares names (FR-009).
- Q: When a policy row matches an existing policy, what can the user choose? → A: Keep existing or Replace existing. A policy row never offers "Add as new", so "Add as new" applied to every remaining row leaves the policy rows undecided, as it does a firearm row whose serial number forbids a duplicate (FR-010).
- Q: What happens to a firearm or accessory row whose policy row failed? → A: It fails too, with a row error at `insurance_policy_name` that names the policy and its row, as an unknown policy name does today (009 FR-006) (FR-012).
- Q: Which policies does a filtered export ("Current results") include? → A: The policies its rows name, plus every blanket policy, since a blanket policy covers every unscheduled item while it is in force. The whole-collection export takes every policy (FR-003).
- Q: What does the Export dialog say about policies? → A: Its counts include policies, and when the chosen scope holds a policy, the note on what leaves the database gains its own sentence: "Insurance policies go too, with their policy numbers and the company's and agent's contacts." The success line counts policies and the CSV result names the policy file (FR-005, FR-006).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Move a Collection With Its Policies (Priority: P1)

A collector moves their collection into a new database (a fresh start on a new computer, or a database they made to try something). They export the whole collection from the old one and import the export into the new one. Their homeowners rider, their dedicated firearms policy and last year's expired rider all arrive with their insurer, policy number, contacts, blanket limit, dates and notes, and every firearm and accessory that was scheduled is scheduled under the same policy for the same amount. Before this feature they had to type every policy in by hand first, with exactly the same names.

**Why this priority**: It is what the issue exists for: an export that can be imported into an empty database and reproduce the whole collection, coverage included. Without it, the export is not a complete copy of what the user recorded.

**Independent Test**: Export a collection with blanket and schedule-only policies (current, expired and future, one named by no item) and firearms and accessories scheduled under them, import it into an empty database in each format, and compare every policy, field, identifier and scheduled amount.

**Acceptance Scenarios**:

1. **Given** a collection with three policies, **When** the user exports the whole collection as a workbook, **Then** the workbook has a "Policies" sheet beside "Firearms" and "Accessories", one row per policy, each with its record ID, name, policy number, insurance company, blanket coverage limit (blank for a schedule-only policy), effective start and end dates, company contact, agent name, agent contact and notes.
2. **Given** the same collection, **When** the user exports it as CSV, **Then** the policies are a third file, `{base}-policies.csv`, beside `{base}.csv` and `{base}-accessories.csv`, and the export's result names it.
3. **Given** that export, **When** the user imports it into an empty database (the workbook alone, or the three CSV files picked together), **Then** every policy is reproduced with every field and its record ID, and every firearm and accessory that was scheduled is scheduled under the same policy for the same amount.
4. **Given** a collection with no policy, **When** the user exports it, **Then** no policy table is written, as no accessory table is written for a collection with no accessory.
5. **Given** a policy table imported on its own (the "Policies" sheet saved as its own workbook, or the policy CSV alone), **When** it is imported, **Then** the policies are added and no firearm or accessory is added or changed.
6. **Given** a spreadsheet exported before this feature (no policy table), **When** it is imported into a database that has its policies, **Then** it imports exactly as it does today.

---

### User Story 2 - Bring Edited Policies Back (Priority: P2)

The collector exports, corrects an agent's phone number and a policy's end date in the spreadsheet, and imports it back into the same database. Each policy row is recognised as the policy it came from, and the import asks what to do with it, as it does for a firearm or accessory row that matches one already in the collection.

**Why this priority**: Importing an export back is the other everyday use of the spreadsheet, and policies must not be duplicated, or silently changed, by it.

**Independent Test**: Re-import an export into its source database with each choice for its policy rows, with and without record IDs, and with names changed; check the policies and their scheduled records after each.

**Acceptance Scenarios**:

1. **Given** an export imported back into its source database, **When** a policy row's record ID is a policy's, **Then** the row is listed with the rows that match a record already in the collection, named by its policy name, insurer and policy number, for the user to decide on.
2. **Given** a policy row with no record ID whose name matches a policy's (ignoring A-Z letter case and surrounding spaces, as 009 FR-007 compares names), **When** it is imported, **Then** it matches that policy in the same way.
3. **Given** a matching policy row, **When** the user chooses to keep the existing policy, **Then** the policy is unchanged; **and When** they choose to replace it, **Then** every field takes the row's value, the policy keeps its record ID, and its scheduled firearms and accessories stay scheduled under it.
4. **Given** a replacement that the policy form would refuse (it overlaps another blanket policy, or takes another policy's name), **When** the user applies it, **Then** it is not applied, the reason is shown as a decision that couldn't be applied, and the row stays open to be decided again.
5. **Given** firearm and accessory rows that name a policy whose row matched an existing policy, **When** they are imported, **Then** they are scheduled under that existing policy, whatever is later decided for the policy row.
6. **Given** a matching policy row, **When** the user looks at the choices, **Then** they are "Keep existing" and "Replace existing" only; "Add as new" is never offered for a policy row, and choosing it for every remaining row leaves the policy rows undecided. (A renewal goes in as a row without the old policy's record ID and under a new name, so it adds a policy.)

---

### User Story 3 - Know What Leaves the Database (Priority: P3)

Before exporting, the collector reads what the export dialog says will be written outside the encrypted database. When the export includes a policy, it names insurance policies, with their policy numbers and the insurer's and agent's contacts. When they export only the current results of a search, the dialog counts the policies that go with them.

**Why this priority**: Constitution V requires the export to make clear what leaves the device. Policy numbers and agent contacts are new to the export.

**Independent Test**: Open the export dialog for collections with and without policies, and for the whole collection and a filtered result, and check the counts and the note.

**Acceptance Scenarios**:

1. **Given** an export that includes a policy, **When** the user opens the export dialog, **Then** its note on what leaves the encrypted database names insurance policies, with their policy numbers and company and agent contacts; **and Given** one that includes none, **Then** it doesn't.
2. **Given** a collection of 49 firearms, 24 accessories and 6 policies, **When** the user opens the export dialog with no filter active, **Then** it says what it exports with the policy count ("Exports 49 firearms, 24 accessories and 6 insurance policies.").
3. **Given** a filtered collection page, **When** the user chooses "Current results", **Then** the export holds the policies its firearm and accessory rows name plus every blanket policy (a blanket policy covers every unscheduled item while it is in force, so the exported unscheduled items keep their coverage in another database), and the dialog counts them.
4. **Given** a policy with documents, **When** documents on policies exist (issue #118), **Then** this feature exports none: policies have no documents yet, and the export writes no documents for any record.
   _Amended by [spec 019](../019-policy-documents/spec.md): policies can have documents now; the export still writes none of them, as for every record (019 FR-010), and #291 tracks exporting them._
   _Superseded by [spec 025](../025-export-documents/spec.md): the export writes a policy's documents, with every record's._

---

### User Story 4 - Bad Policy Rows Fail Cleanly (Priority: P4)

The collector fills in a blank spreadsheet by hand and makes mistakes: a policy without a policy number, a blanket policy whose dates overlap another blanket policy, a limit with cents. Each bad row is reported with its table, row and reason, nothing else is harmed, and the firearms that named a failed policy are reported too.

**Why this priority**: Malformed rows must fail cleanly without harming the collection (constitution II, 001 FR-020), and the policy rules must hold whatever the spreadsheet says.

**Independent Test**: Import policy tables with each row error below, alone and with firearm and accessory rows that name the failed policies, and check the report and the database.

**Acceptance Scenarios**:

1. **Given** a policy row with a blank name, policy number or insurance company, an end date not after its start date, a date that is no date or could be two (read by 018 FR-001's rules), a blanket limit that is negative, has cents or is not an amount, or text over the form's limits, **When** it is imported, **Then** the row is a row error naming the column and the reason, as the policy form would refuse it, and no policy is created from it.
2. **Given** two blanket policy rows whose dates overlap, or a blanket row overlapping a blanket policy already in the database, **When** they are imported, **Then** the first in file order is imported and the other is a row error naming the policy it overlaps; at most one blanket policy is in force on any day (001 FR-036).
3. **Given** a policy row whose record ID is malformed, belongs to a firearm or accessory, or is used by an earlier row of the import in any table, **When** it is imported, **Then** the row is a row error, as for a firearm or accessory row (006 FR-022).
4. **Given** a firearm or accessory row that names a policy whose row failed, **When** it is imported, **Then** the row fails too, with a row error at `insurance_policy_name` naming the policy and its row ("Gun Show Rider wasn't imported (Policies, row 4), so this firearm wasn't either."); it is never imported unscheduled in its place. Once the policy row is fixed, importing the file again adds the firearm, and the rows that landed the first time come back as matches to decide on.
5. **Given** a firearm row naming a policy that is neither in the import nor in the database, **When** it is imported, **Then** it is a row error naming the policy, as today (009 FR-006).
6. **Given** a CSV file whose header has `policy_number` and also `firearm_type` or `kind`, **When** it is imported, **Then** the import stops before any row is saved, naming the file and the columns that clash, as for any CSV header that is no table (018 FR-015); a workbook sheet with such a header is skipped and named in the report under "Sheets that weren't imported", and the workbook's other sheets are imported (018 FR-009, FR-011).

---

### Edge Cases

- **A renamed policy**: a row whose record ID matches a policy but whose name is different matches by its record ID; replacing it renames the policy. Firearm and accessory rows that name the new name are scheduled under that policy, since the row said that policy is the one they name (US2-5).
- **A record ID that matches one policy and a name that matches another**: the record ID wins, as for firearms (006 Edge Cases). Replacing the matched policy would take the other one's name, so it is refused and stays open (US2-4).
- **Two rows of one import with the same policy name**: the second matches the policy the first created, as a second identical firearm row matches the firearm the first created. When the first fails and the second lands, the firearm and accessory rows naming it are scheduled under the policy that landed.
- **Replacing a policy changes coverage**: new dates or a new blanket limit change which records are insured and how far, exactly as the same edit in the policy form would; the import doesn't warn beyond the form's own rules.
- **Policy rows that match, then firearm rows that name them**: the firearm rows are scheduled under the matched policy (US2-5); the decision on the policy row changes only the policy's own fields.
- **A blanket policy row that overlaps a blanket policy whose own row in the same import is waiting for a decision**: it is checked against the database as it stands, so it fails while the other is in force; deciding the other row first and importing again imports it.
- **An expired or future policy**: exported and imported like any other; whether it is in force is worked out from its dates, not stored.
- **A policy named by no firearm or accessory**: exported with the whole collection, and imported like any other.
- **Dates in a policy row**: read as the firearm and accessory tables read dates, by 018's rules (018 FR-001): a date cell, `YYYY-MM-DD` or a written date that names one day is that day; one that could be two days is a row error naming both; anything else then gets the policy form's date rule.
- **A workbook sheet that is no table**: skipped, and named in the report under "Sheets that weren't imported", as 018 skips any such sheet (018 FR-009, FR-011); the workbook's other sheets, the policy sheet included, are imported. A workbook with no table on any sheet, or a CSV file whose header makes no table, still stops the import (018 FR-013, FR-015).
- **The blank spreadsheet (issue #58, spec 015)**: whichever lands second adds the policy table to the blank spreadsheet, so it has every table import reads.

## Requirements *(mandatory)*

### Functional Requirements

**Export**

- **FR-001**: The spreadsheet export MUST write insurance policies as a third table, beside the firearm and accessory tables (006 FR-020): a "Policies" sheet in the workbook, or a policy CSV file beside the firearm and accessory files. The policy table is written only when the export includes a policy.
  _Amended by [spec 029](../029-storage-locations/spec.md): a fourth table, Storage locations, travels with the others (029 FR-012)._
- **FR-002**: The policy table MUST hold every field of a policy (001 FR-027): its record identifier (009 FR-001), name, policy number, insurance company, blanket coverage limit (blank for a policy with none), effective start and end dates, company contact, agent name, agent contact and notes. Nothing worked out from the dates (in force, expired, expiring) is written. Column names and positions are set in the spreadsheet contract.
  _Amended by [spec 026](../026-blanket-item-limit/spec.md): the blanket coverage limit's column is `unscheduled_coverage_limit`, and the three settings of unscheduled coverage follow it (026 FR-016)._
  _Amended by [spec 029](../029-storage-locations/spec.md): the policy table also says where unscheduled coverage applies (029 FR-012)._
- **FR-003**: An export of the whole collection MUST include every policy: current, expired and future, whether or not any record names it. An export of the collection page's filtered results MUST include the policies its firearm and accessory rows name plus every blanket policy, and no other (US3-3).
- **FR-004**: Policies have no documents yet (issue #118), so the export writes no policy documents; when #118 adds them, whether they are exported is decided with the rule that the export writes no documents for any record.
  _Amended by [spec 019](../019-policy-documents/spec.md): policies can have documents now; the export still writes none of them, as for every record, and an import that changes a policy's details keeps them (019 FR-010). Exporting them is #291._
  _Superseded by [spec 025](../025-export-documents/spec.md): the export writes a policy's documents, with every record's._
- **FR-005**: When the export includes a policy, the export dialog's statement of what leaves the encrypted database MUST name insurance policies, with their policy numbers and the company's and agent's contacts (constitution V; as 005 FR-020 and 006 FR-021). The statement MUST be its own sentence: "Insurance policies go too, with their policy numbers and the company's and agent's contacts." The dialog's counts MUST include the number of policies the chosen scope exports, and the export's success message MUST count the policies it wrote.
  _Amended by [spec 025](../025-export-documents/spec.md): the sentence ends "…, the company's and agent's contacts and their documents."_
- **FR-006**: The CSV export's result MUST name the policy file when one is written, as it names the accessory file.

**Import**

- **FR-007**: Import MUST recognise the policy table by its header, as 006 FR-022 recognises the other two: a header with `policy_number` and neither `firearm_type` nor `kind` is the policy table. One import MUST accept a workbook holding any of the three tables, or up to three single-table files picked together (single-sheet workbooks or CSV files), and produce one report. Any table MAY be imported alone; without a policy table no policy is added or changed. Two sheets or files holding the same table, a CSV file whose header is no table (018 FR-015), or a workbook with no table on any sheet (018 FR-013), MUST stop the import before any row is saved, naming the file (and the sheet of a workbook). A workbook sheet whose header is no table MUST be skipped and named in the report, and the workbook's other sheets imported (018 FR-009, FR-011).
- **FR-008**: A policy row MUST be validated by the policy form's rules (001 FR-027, FR-036; 009 FR-007): a name, a policy number and an insurance company; the form's text maxima; a blanket coverage limit in whole dollars, zero or more, blank meaning no blanket coverage; effective dates read by 018's rules (018 FR-001) and then in `YYYY-MM-DD` form with the end after the start; a name no other policy has; and at most one blanket policy in force on any day. A row that breaks a rule MUST be a row error naming the column and the reason (001 FR-020), and creates no policy.
- **FR-009**: A policy row MUST be matched to an existing policy by its record identifier first and, when it has none or its identifier matches no policy, by its name (009 FR-007's comparison). A malformed identifier, one used by an earlier row of the same import in any table, or one that belongs to a firearm or accessory, MUST be a row error (as 006 FR-022). A row that matches nothing creates a policy, which keeps the row's identifier or gets a new one when the row has none.
- **FR-010**: A matching policy row MUST be a conflict decided as firearm and accessory rows are (001 FR-026), individually or for every remaining row: keep the existing policy unchanged, or replace its fields with the row's, keeping its identifier. A policy row MUST NOT offer "Add as new" (US2-6). A replacement the policy form's rules refuse MUST NOT be applied; it MUST be reported with its reason and stay open to be decided again.
- **FR-011**: The policy table's rows MUST be imported before the firearm and accessory tables' rows. A firearm or accessory row's policy name MUST be looked up first among this import's policy rows (the policy each created or matched) and then among the database's policies, with 009 FR-006's comparison. A name matching neither is a row error naming it, as today (009 FR-006).
- **FR-012**: A firearm or accessory row that names a policy whose own row in the same import failed MUST be a row error at `insurance_policy_name` naming the policy and the failed row's table and row number, and MUST NOT be imported unscheduled (US4-4; as 009 FR-006).
- **FR-013**: The import report MUST name the policy table ("Policies, row 3") wherever it names a table and row (006 FR-022), MUST count policy rows in what it adds, and MUST name a matching policy row by its policy name, insurance company and policy number.
- **FR-014**: The policy table MUST be protected against formula injection in CSV, and read back exactly, as the other tables are (006 contracts/spreadsheet-format.md), and MUST be read within 008's limits on files, sheets and rows.

**Storage and privacy**

- **FR-015**: Policies leave the encrypted database only in the user's spreadsheet export (FR-005) and the encrypted backups of feature 003. This feature adds no network access and no new place where policies are kept.

### Key Entities

- **Policy table**: one row per insurance policy, holding the policy's record identifier and fields; written beside the firearm and accessory tables, and recognised by its header on import.
- **Insurance policy** (001 FR-027, 009 FR-001, FR-007): unchanged. Its record identifier, kept since 009 but shown nowhere, now appears in the spreadsheet as `record_id`.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Exporting a collection with blanket and schedule-only policies (current, expired, future, and one named by no record), firearms and accessories scheduled and unscheduled, active and disposed, and mounts, and importing it into an empty database, reproduces every policy, firearm, accessory, field, identifier, scheduled amount and mount exactly, in both the workbook and the CSV form. (This replaces 006 SC-002's requirement that the target database already have the same policies.)
- **SC-002**: Importing a collection's own export back into it with "keep" chosen for every matching row creates and changes nothing, policies included.
- **SC-003**: An import with any number of failed policy rows leaves every policy in the database unchanged and creates no policy from a failed row, and the report names every failed row with its table, row and reason.
- **SC-004**: The export dialog names policy numbers and agent contacts whenever, and only when, the chosen scope exports a policy.
- **SC-005**: With 10,000 firearms, 10,000 accessories and 100 policies, export and import stay within the budgets they meet today: they run in the background with progress, and the export dialog's counts appear within 1 s.

## Assumptions

- **No schema change**: policies already carry a record identifier (009 FR-001) and unique names (009 FR-007), so the policy table needs only spreadsheet and import logic.
- **The policy form's rules are the import's rules**: a policy row is saved through the same checks as the form, so no import can leave the collection in a state the form wouldn't allow, including overlapping blanket policies (001 FR-036).
- **Policies have no photos or documents** (issue #118), so the export's photos folder holds none of theirs.
  _Amended by [spec 019](../019-policy-documents/spec.md): policies can have documents now, still no photos; the export writes no documents for any record (019 FR-010)._
- **Policy names stay the link**: firearm and accessory rows keep naming their policy by name (009 FR-006); this feature doesn't add a policy identifier column to them.
- **Few policies**: a collection has a handful of policies, so the policy table adds little to an export's or import's time.

## Relationship to Other Features

This feature extends `specs/001-firearms-inventory/` as amended by 006 and 009. It **amends**:

- **001 FR-018, FR-019, FR-020, FR-026** (export, import, row errors, conflicts): the policy table and its rows, matching and conflicts (FR-001 to FR-013).
- **006 FR-020, FR-021, FR-022** (two tables, the dialog's disclosure, recognising tables): a third table, policies named in the disclosure, and up to three files in one import (FR-001, FR-005, FR-007).
- **006 SC-002**: the round trip no longer needs the target database to have the same policies (SC-001).
- **009 FR-003** (the identifier shown nowhere and in no export): a policy's identifier is now in the spreadsheet's policy table, as a firearm's and an accessory's are (FR-002).
- **Spec 015** (blank import spreadsheet, issue #58): the blank spreadsheet gains the policy table.

## Source Request

This feature was filed as GitHub issue #54, "Import and export insurance policies through the spreadsheet" (labels: new feature, needs spec; milestone 0.2.0).

**The issue, verbatim:**

> ## Origin (2026-10-01)
>
> Raised while clarifying spec 006 (accessory records and mounting, #50). Its round-trip criterion said that importing an export into an empty database reproduces every record. That isn't true today for anything scheduled under an insurance policy, because policies aren't exported. 006's SC-002 now says the target database must already have the same policies, by name.
>
> ## Today
>
> - Export writes one row per firearm. A scheduled firearm's row names its policy in `insurance_policy_name`, with its `scheduled_coverage_amount`. The policy itself (insurer, policy number, contacts, notes, blanket limit, effective dates) never leaves the database.
> - Import looks the name up among the policies already in the database, ignoring letter case (`src-tauri/src/commands/import_export.rs`, the `insurance_policy_name` lookup). An unknown name is a row error ("Unknown insurance policy: …"). Moving a collection into a new database therefore means re-entering every policy by hand first, with exactly the same names.
> - **Policy names aren't unique.** Nothing in the schema or in validation stops two policies having the same name (e.g. one per year, both "Homeowners rider"). Import's lookup takes whichever row comes first, so a firearm can be scheduled under the wrong policy without any warning. This is a bug today, separate from this feature, but import/export of policies has to settle how a policy is identified anyway.
>
> ## Questions for the spec
>
> - **Format:** a policy table alongside the firearm table (and 006's accessory table): another sheet in a workbook, another CSV file. 006 settled that tables are separate and optional, and that import tells them apart by header. Policies should follow the same pattern.
> - **Identity and matching:** _Updated 2026-10-18 by spec 009 (PR #125): policy names are now unique among policies (A–Z case and surrounding spaces ignored), firearm and accessory rows keep naming their policy by name, and every policy carries a `uid` (#53) that isn't in the spreadsheet yet._ Open: match an imported policy row to an existing one by name, or by a `uid` column the export would add (as `record_id` does for firearms and accessories)?
> - **Conflicts:** when a policy row matches an existing policy, offer skip, overwrite or create a duplicate, as firearm rows do (001 FR-026)?
> - **Order and validation:** firearm and accessory rows that name a policy imported in the same run must resolve to it. Apply policy rules (end date after start date, blanket limit ≥ 0, whole dollars) as row errors. Decide what happens to a firearm row whose policy row failed.
> - **Blanket coverage:** a blanket policy's limit is shared by every unscheduled item while the policy is in force (001 FR-036). Make sure importing overlapping blanket policies can't leave the collection in a state the app wouldn't allow.
> - **Documents:** policies can have attached documents (`document_attachments.kind = 'policy'`). Export photos already go in a sibling folder. Do policy documents get exported too, or stay out, as firearm documents do today (export writes no documents)?
> - **Export dialog disclosure:** policy numbers and agent contacts leave the encrypted database, so the dialog's statement of what's exported has to name them (constitution V; as 005 FR-020, 006 FR-021).
> - **Scope:** a filtered export (006 decided it includes the accessories mounted on the filtered firearms). Does it include only the policies its rows name, or every policy?
>
> ## Schema note
>
> Matching by identifier needs #53's `uid` on `insurance_policies` (#53 already lists that table). Making policy names unique would be a schema change, which is cheaper before 0.1.0 (#24). Everything else here is spreadsheet and import logic, with no schema change.
>
> Related: #50 / spec 006 (separate tables, optional accessory table), #53 (record identifiers), #31 (import from other HoploDex databases), #24 (migration policy).

**Recorded decisions on the issue, verbatim:**

Issue comment, 2026-10-16:

> Correction to the **Documents** question above: policies can't have attached documents today. `document_attachments` has only `firearm_id` and `accessory_id`, with a check that exactly one is set. The `kind IN ('firearm', 'policy', 'accessory')` column is on `pending_changes` (a form's unsaved input kept at a lock), not on documents.
>
> Attaching documents to a policy is now #118. Whether policy documents are exported depends on it, and should be settled together with the existing rule that export writes no documents for any record.

Issue comment, 2026-10-16:

> The policy-name part of the **Identity and matching** question is answered in spec 009 (stable record identifiers, unique policy names, upgradable databases), on branch [`009-upgrade-readiness`](https://github.com/exodious/hoplodex/tree/009-upgrade-readiness). See [`specs/009-upgrade-readiness/spec.md`](https://github.com/exodious/hoplodex/blob/009-upgrade-readiness/specs/009-upgrade-readiness/spec.md), User Story 2 and FR-006 to FR-008. The spec isn't planned or built yet.
>
> **Settled (Clarifications, 2026-10-16):**
> - **Policy names become unique** among all of a database's policies (current, expired and future), compared ignoring letter case and surrounding spaces, the way import already matches names. The database enforces this as well as the policy form (FR-007). A save that breaks the rule is refused with a field error at the policy name that names the conflicting policy (FR-008).
> - **Firearm and accessory rows keep naming their policy by name**, not by identifier. Import looks the name up with the same comparison, so a name identifies at most one policy. A name that matches none is a row error naming it, and the item is never scheduled under a policy by a guess (FR-006).
> - That fixes the bug under **Today**, where import silently picked whichever same-named policy it found first. A database made under 009's layout can't hold two policies named alike.
>
> 009 also gives `insurance_policies` #53's record identifier (FR-001), so matching across files has something to use when this issue gets to it. 009 doesn't show the identifier anywhere or add it to any export (FR-003).
>
> **Still open here, for 0.2.0:** the policy sheet's format, how an imported policy row is matched to an existing policy (by identifier, by name, or by insurer and policy number), conflicts, order and validation, blanket coverage, the export dialog's disclosure, a filtered export's scope, and whether policies get documents (#118).

Issue comment, 2026-10-18:

> Spec 009 (PR #125) settled part of the identity question:
>
> - **Policy names are now unique**, ignoring A–Z letter case and surrounding spaces. The policy form refuses a duplicate at the Name field, and a unique index backs it up.
> - **Firearm and accessory rows keep naming their policy by name.** Import looks the name up by the same comparison, so a name is now enough to find one policy.
> - **Every policy also carries a `uid`** (#53). It isn't in the spreadsheet yet.
>
> I've updated "Identity and matching" in the description: what's still open is how an imported policy row matches an existing policy (by name, or by a `uid` column the export would add, as `record_id` does for firearms and accessories), and what conflicts look like.

**Where this spec answers each question** (Clarifications, 2026-11-28):

- *Format* → a "Policies" sheet and a `{base}-policies.csv` file, recognised by `policy_number`, up to three files in one import (FR-001, FR-002, FR-007).
- *Identity and matching* → by `record_id` first, then by name (FR-009).
- *Conflicts* → keep or replace; never a duplicate (FR-010).
- *Order and validation* → policy rows first, through the policy form's rules; a firearm or accessory row whose policy row failed fails too (FR-008, FR-011, FR-012).
- *Blanket coverage* → the form's rule, at most one blanket policy in force on any day, applied in file order (FR-008, Assumptions).
- *Documents* → none: policies have none yet (FR-004).
  _Amended by [spec 019](../019-policy-documents/spec.md): policies can have documents now; the export still writes none of them, as for every record (019 FR-010), and #291 tracks exporting them._
  _Superseded by [spec 025](../025-export-documents/spec.md): the export writes a policy's documents, with every record's._
- *Export dialog disclosure* → its own sentence naming policy numbers and contacts, and policy counts (FR-005).
- *Scope* → a filtered export takes the policies its rows name plus the blanket policies (FR-003).
