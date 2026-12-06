# Feature Specification: Import Links

**Feature Branch**: `fm/hoplodex-285-import-links`

**Created**: 2026-12-06

**Status**: Clarified

**Input**: GitHub issue #285, "Link a hand-entered accessory to a new firearm in an import spreadsheet without a made-up record ID": a way to mount an accessory on a firearm of the same import without typing a version 4 UUID twice. The issue and the owner's answers are reproduced under [Source Request](#source-request) and [Clarifications](#clarifications) so this spec stands on its own.

## Source Request

Filed as GitHub issue #285 (label `enhancement`, milestone 0.3.0, no comments). The owner asked for it on 2026-12-06 with "if there are available workers start some more hoplodex 0.3.0 work too". The issue, verbatim:

> ## Problem
>
> A spreadsheet can mount an accessory on a firearm only by identifier: the accessory's `mounted_on` must name the host's `record_id`, and a `record_id` must be a version 4 UUID (006 FR-019, FR-023). For records already in the database, an export supplies the identifiers. For new rows typed into a spreadsheet, such as the blank import spreadsheet (#58, spec 015), the user has to make up a UUID, type it into the firearm's `record_id` and type the same one into the accessory's `mounted_on`. Today the alternative is to leave `mounted_on` blank and mount each accessory in HoploDex after the import.
>
> The blank spreadsheet's notes explain both ways. Found while specifying #58, where the owner chose to keep the template to the format as it is and to file this separately.
>
> ## Wanted
>
> A way to link rows of the same import without making up identifiers, for example `mounted_on` naming a row of the same file (`Firearms, row 3`), or a short label column that rows can refer to. Which form is a decision for the spec.
>
> - An existing `mounted_on` that names a record ID keeps working, from either sheet or from the collection.
> - A reference that names no row, or a row that failed, is a warning and the row is saved unmounted, as today's unresolved `mounted_on` is.
> - Export is unchanged unless the spec decides otherwise.
>
> ## Done when
>
> - A spreadsheet of new firearms and accessories can mount each accessory on its firearm with no `record_id` typed.
> - The blank spreadsheet's `mounted_on` and `record_id` notes describe the new way.
> - 006's spreadsheet contract gets an `_Amended by_` note pointing to where the rule is recorded.
> - Tests cover a link by the new form, a reference to a missing or failed row, and the existing record ID form.

## Clarifications

### Session 2026-12-06

The owner was given two choices, each with options, what it means in the app and a recommendation, and answered "import, recommended". The recommendation put to them for choice 1 was the label column, so the answers are:

- Q: What form does the link take? → A: **A label column** (choice 1, "B"): "You type a short word like `ruger` in a new, optional `label` column on the firearm, and the same word in the accessory's `mounted_on`. It still works if you sort or insert rows." The reason: a row number silently mounts on the wrong firearm after a sort (FR-001 to FR-006).
- Q: Does export change? → A: No (choice 2, "A"): exports keep writing record IDs and gain no label column. A sheet without the column imports as it does today, so the round trip holds (FR-011, FR-012).
- Owner's build notes: the blank spreadsheet gets the column on both sheets, since an accessory can host another; a label is used only during the import and never saved; a value that is a record ID keeps meaning the record ID; a label that matches no row, a failed row, or more than one row is a warning and the record is saved unmounted; no new limit on a label's length (FR-003, FR-005, FR-007, FR-014).
- Q: A labelled row that matched an existing record is added as a duplicate. Which record does its label name? → A: **The newly added record** (the owner's "2A"). A record ID still names the existing record (FR-006, FR-009).
- Settled by the issue and earlier specs, so not asked: the existing record ID form keeps working from either sheet or from the collection (FR-005); a host row that matched an existing record counts as that record when the conflict is skipped or overwritten (FR-006); the 006 contract gets an `_Amended by_` note (FR-016).
- Chosen here, small enough to change by reading the contract: a label is matched with surrounding spaces and A to Z letter case ignored, as 016 matches a policy's name (research.md §3); `label` is the last column of the blank spreadsheet's two tables (research.md §5).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Mount a new accessory on a new firearm with a word (Priority: P1)

A collector fills in the blank spreadsheet with a rifle and its scope. On the Firearms sheet they type `ruger` in the rifle's `label` cell, and on the Accessories sheet they type `ruger` in the scope's `mounted_on` cell. They leave every `record_id` blank. After the import the scope is mounted on the rifle.

**Why this priority**: It is the request. Today the same link needs a made-up UUID typed twice, or a trip through the app after the import.

**Independent Test**: Import a firearm table with a labelled row and an accessory table whose `mounted_on` holds that label, with no `record_id` anywhere; the accessory is mounted on the firearm.

**Acceptance Scenarios**:

1. **Given** a firearm row with label `ruger` and an accessory row with `mounted_on` `ruger`, no `record_id` in either, **When** the user imports both, **Then** both are created and the accessory is mounted on the firearm, with no warning.
2. **Given** the same files with the rows in another order, or the firearm table sorted differently, **When** imported, **Then** the same link is made.
3. **Given** `mounted_on` holds `RUGER ` and the label is `ruger`, **When** imported, **Then** the link is made.
4. **Given** a firearm row whose `mounted_on` is the label of an accessory row (a firearm on an accessory), or an accessory row whose `mounted_on` is another accessory's label, **When** imported, **Then** it is mounted there, by the same rules as any mount (006 FR-010, FR-023).
5. **Given** one firearm labelled `ruger` and three accessories whose `mounted_on` is `ruger`, **When** imported, **Then** all three are mounted on it.
6. **Given** the import is run on a workbook, a CSV pair or one of each, **When** the label is on one file and the reference on the other, **Then** the link is made.
7. **Given** the imported records, **When** the user looks at them or exports the collection, **Then** the label appears nowhere: the records keep no trace of it.

---

### User Story 2 - A link that can't be made leaves the record unmounted with a warning (Priority: P1)

A label is mistyped, a labelled row has an error of its own, or two rows carry the same label. The accessory is still imported, unmounted, and the report says why.

**Why this priority**: The issue requires it, and a link that silently chose a row would put an accessory on the wrong firearm.

**Independent Test**: Import accessories whose `mounted_on` names no label, a failed row's label and a label two rows share; each is created unmounted with its own warning.

**Acceptance Scenarios**:

1. **Given** `mounted_on` `rifel` and no row labelled that, **When** imported, **Then** the accessory is created unmounted and a warning names its row and says the cell isn't a record ID and no row of the import has that label.
2. **Given** the firearm row labelled `ruger` fails (a row error), **When** its accessory is imported, **Then** the accessory is created unmounted and the warning names the failed row.
3. **Given** two rows, in either table, labelled `ruger`, **When** an accessory names `ruger`, **Then** it is created unmounted and the warning says more than one row has that label and names the first two.
4. **Given** the labelled firearm is disposed, or the accessory is, or the mount would loop or stack more than 16 levels, **When** imported, **Then** the same warnings as for an identifier are given, naming the cell as typed (006 FR-023).
5. **Given** a labelled row that matched a record already in the collection, **When** the conflict is skipped or overwritten, **Then** an accessory naming its label is mounted on the existing record; **When** the row is added as a duplicate, **Then** the accessory is mounted on the newly added record, and one whose `mounted_on` is the existing record's ID stays on the existing record (006 research.md §18).
6. **Given** a conflict row whose own `mounted_on` is a label, **When** the user resolves it as overwrite or duplicate, **Then** the label is read against the same import's rows and the mount is made or warned of as above.
7. **Given** a labelled row added as a duplicate, **When** the existing record couldn't host a record naming its label, **Then** that record is mounted on the new one; **When** the new one can't host a record naming the label, **Then** that record is left unmounted with the warning for the new one.
8. **Given** the user has moved or unmounted a record since the import mounted it by label, **When** the labelled row is added as a duplicate, **Then** the record stays where the user put it.

---

### User Story 3 - Record IDs and old sheets keep working (Priority: P1)

A collector re-imports an export, or a sheet with `record_id` and `mounted_on` made as before, or a sheet with no `label` column at all. Nothing about it changes.

**Why this priority**: 006's format is what every export holds.

**Independent Test**: The existing import tests of 006 pass unchanged but for the one warning's wording (FR-008); a round trip of an export reproduces every record and mount.

**Acceptance Scenarios**:

1. **Given** a `mounted_on` holding a version 4 UUID, **When** imported, **Then** it is read as a record ID, from either sheet or from the collection, as before (006 FR-023).
2. **Given** a row whose label looks like a record ID, **When** another row's `mounted_on` holds that text, **Then** it is read as the ID, never as the label (FR-005).
3. **Given** a sheet with no `label` column, **When** imported, **Then** every row has no label, as a missing column reads as blank.
4. **Given** an export of the collection, **When** it is read, **Then** it holds no `label` column and re-imports to the same collection.

---

### User Story 4 - The blank spreadsheet shows the way (Priority: P2)

A collector saves the blank spreadsheet. Both tables end with a `label` column, and the notes of `label`, of the firearm's `record_id` and of `mounted_on` explain linking by label and no longer ask for a made-up ID.

**Why this priority**: The column is only found if the template shows it.

**Independent Test**: Save the blank spreadsheet in each format; both tables' last column is `label`, with a note; the `record_id` and `mounted_on` notes name the label and don't mention a made-up ID.

**Acceptance Scenarios**:

1. **Given** the blank spreadsheet in either format, **When** opened, **Then** the Firearms and Accessories tables each end with `label`, and the Policies and Storage locations tables are as before.
2. **Given** the workbook, **When** the `label` header's note is read, **Then** it says what the column is for, that it is optional, that the same word goes in an accessory's `mounted_on`, and that it is used only for this import and not saved.
3. **Given** the workbook, **When** the Firearms `record_id` note and either `mounted_on` note are read, **Then** they describe linking by label, and a record ID from the collection or an export; no note asks the user to make up an ID.
4. **Given** the blank spreadsheet filled in with labels and imported, **When** it is read, **Then** every column of it, `label` included, reaches the import's row (015 SC-004).

---

### Edge Cases

- A blank `label` cell, or a label of only spaces, is no label.
- A `mounted_on` cell of only spaces is blank, as today (no mount; an overwrite unmounts, 006 FR-023).
- An accessory whose `mounted_on` is its own label is the loop warning, as an identifier naming itself is.
- A label on a policy or storage location sheet is not read: those tables have no `label` column and ignore unknown ones, as every table does.
- A label has no length limit of its own. The import's limits on a file's cells and rows (028) apply to it as to any cell.
- Two rows on one sheet with the same label are both labelled; only a reference to it is a warning. Nothing is said when no cell names it.
- A row skipped because it duplicates another in the file, or whose conflict is skipped, still answers to its label, as the record it matched.
- A conflict that is never resolved leaves the mounts as the import made them.
- A label two rows share names neither, so adding one of them as a duplicate moves nothing.
- The label of a row of a file never reaches the database: not in a column, a note, a log line or an export (013 FR-016).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The firearm and accessory tables of an import MAY have a column `label`, found by its header like every other column, in any position and in any letter case. A table without it reads as having no label in any row.
- **FR-002**: A row's label is its `label` cell with surrounding spaces removed; a blank cell is no label. Labels are one set across both tables: a firearm row and an accessory row can have the same one (FR-007).
- **FR-003**: A label has no length limit of its own and no other rule: any text is a label, a record ID's look included (FR-005).
- **FR-004**: A label is read to link rows of the same import and is then forgotten: it is never saved on a record, never shown, never exported and never logged.
- **FR-005**: A `mounted_on` cell that is a version 4 record ID (006 FR-019) is read as one and means the record with that ID, from this import's rows or the collection, exactly as before. Any other non-blank `mounted_on` cell is read as a label.
- **FR-006**: A label names the rows of this import, in either table, that have it. A row that created a record names that record; a row that matched an existing record names that record, except that once the row is added as a duplicate its label names the newly added record. A record ID always names the existing record (006 research.md §18). Rows are looked at once every row is settled, so the row naming the host may come before or after it.
- **FR-007**: A label that names exactly one row whose record was saved or matched mounts the record on that row's record, by 006 FR-010 and FR-023's rules. Otherwise the record is saved unmounted and a warning names its row: (a) no row has the label; (b) the one row with it failed (a row error) and so wasn't imported; (c) more than one row has it.
- **FR-008**: A mount by label that fails 006 FR-023's other checks (a disposed host or item, a loop, more than 16 levels) warns as an identifier does, with the cell as typed in place of the identifier. A cell that is neither a record ID nor the label of a row now warns as FR-007(a) in place of "not a record ID".
- **FR-009**: An overwrite takes the row's mount by the same rules, and a blank `mounted_on` unmounts (006 FR-023). A conflict resolved later (overwrite or duplicate) reads its `mounted_on` against the import's rows, a label naming a duplicate added with it or before it. When a labelled row is added as a duplicate, the mounts already made by its label are made again on the new record, by the same rules as any mount, the storage location included: each record still where the import left it is moved, and one moved since stays. A record the new one can't host is left unmounted with a warning.
- **FR-010**: A mount's resolution order and its stops are unchanged; the new warnings arrive in `warnings` as the others do. The report stays true of the records: when a mount is made again for a duplicate, its new outcome replaces that mount's earlier warning, a mount or `storage_location` one. One that no longer holds leaves the report and its count, one that still holds is shown once, and a new one is added; the row's other warnings stay. `ResolveResult.replacedWarnings` names the ones to drop (contracts/tauri-commands.md). The conflict rows' own mounts are made before the ones made again.
- **FR-011**: Export writes no `label` column and is otherwise unchanged. Whatever an export holds imports as before.
- **FR-012**: A sheet exported or made before this feature imports as before (006 FR-022): it has no `label` column.
- **FR-013**: No schema change and no migration: a label is held only while the import runs (data-model.md).
- **FR-014**: No new limit: no count, length or time limit is added (028's limits apply unchanged).
- **FR-015**: The blank spreadsheet (015) writes `label` as the last column of the Firearms and Accessories tables, in the workbook and the CSV files. It has a note in the workbook that says what it is for, that it is optional and used for this import only, and where its word goes. The Policies and Storage locations tables don't change.
- **FR-016**: The notes of the Firearms `record_id` and of both `mounted_on` columns describe the way by label and by an existing record's ID, and no longer ask for a made-up ID. 006's and 015's contracts and 015's spec get an `_Amended by_` note pointing here.
- **FR-017**: The human-testing seed has an import sample with labels on both tables, so a person trying File > Import sees the link and each warning of FR-007.

### Key Entities

- **Label**: text in a firearm or accessory row's `label` cell. It names that row for the rest of the same import. Not stored.
- **Mounted on cell**: a record ID (006) or a label (this spec).

## Success Criteria *(mandatory)*

- **SC-001**: A spreadsheet of new firearms and accessories, with no `record_id` in either table, mounts every accessory whose `mounted_on` is the label of a firearm.
- **SC-002**: Every mount that can't be made by label (no row, a failed row, several rows) is a warning naming the row, and the record is imported unmounted; none fails or stops the import.
- **SC-003**: 006's import tests pass unchanged but for the one warning's wording, and an export re-imports to the same collection.
- **SC-004**: The import's time at 25,000 rows a table stays as it is: a label costs a hash lookup per row, no query (research.md §4; 028's budgets).
- **SC-005**: Each of the blank spreadsheet's notes for `label`, the firearm `record_id` and `mounted_on` describes the new way, and the template has the `label` column in both tables.

## Assumptions

- A label's spelling is its own: letters other than A to Z are compared as typed, as a policy's name is (016 research.md §5).
- A label shorter than a word, or longer, is no different: the owner asked for no limit.
- The `label` column is last so that the first columns of the template, which people fill in first, stay as they are.
- Threat model (owner, 2026-11-23): imported spreadsheets are the user's own data; a crafted one must fail cleanly without harming the collection, which a label, being only text compared in memory, does.
