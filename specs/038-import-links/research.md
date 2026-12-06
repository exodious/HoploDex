# Research: Import Links

## 1. The form: a label column (owner's choice, 2026-12-06)

Options put to the owner: a row reference in `mounted_on` (`Firearms, row 3`), or a `label` column the rows share. They chose the label column because a row number silently mounts on the wrong firearm after a sort (spec Clarifications). Naming the host by nickname or serial number was not offered: only firearms have them and nothing makes them unique across accessories.

## 2. `mounted_on` reads an ID first, then a label

`record_id::parse` (trimmed, lowercased, version 4 only) already decides what an identifier is. A cell it accepts keeps today's path; any other non-blank cell is looked up as a label. A text that is both a label and an ID is therefore only reachable as an ID (spec FR-005), which the owner asked for. Nothing validates a label's shape, so no row fails for its label (spec FR-003).

## 3. How a label is matched

The key is the cell trimmed and lowercased with `to_ascii_lowercase`, as 016's `policy_key` is for a policy's name (016 research.md §5, `POLICY_LOOKUP_SQL`'s `trim` and `COLLATE NOCASE`). One rule for the import's two name lookups; an A to Z case difference never splits a label.

## 4. Where the labels are kept, and the cost

`Run` gets `labels: HashMap<String, Vec<LabelRow>>`, where `LabelRow` is the row (table, row number) and `Option<RecordRef>`: the record the row became or matched, `None` when the row failed. `Run::note_label` is called beside `land` for each firearm and accessory row, so a failed row is recorded too (the `PolicyNames` pattern of 016, which `note_policy` fills beside `land`). Mounts are resolved after every row is settled (006 research.md §18), so a label's rows are all known by then and the order of the rows doesn't matter.

`outcomes` (identifier to the existing record a conflict matched) and `labels` travel together in one `Outcomes` struct, to `resolve_mounts`, to `mount_saved_rows` and into `ImportSession`, so the later `resolve_import_conflicts` reads the same labels. A row that matched an existing record is a `LabelRow` of that record, and so is one whose conflict is skipped, as `outcomes` does for identifiers (spec FR-006).

A duplicate is the exception (owner, 2026-12-06): `rename_labels` points its `LabelRow` at the new record once the conflicts are saved. `Outcomes.label_mounts` holds each mount made by label with the host it was left on; those of a renamed label go back through `resolve_mounts`, which skips a record that is no longer on that host (or no longer the same record). One mounted on the record the label used to name is taken off it first, so a new host that refuses it leaves it unmounted. An overwritten record's held mount is dropped, since its conflict row's own cell replaces it.

The cost is a hash insert per labelled row and a hash lookup per `mounted_on` cell that isn't an ID: no query, no new statement. At the largest import (28's 25,000 rows a table) the map holds at most 50,000 short strings, dropped when the import ends or its conflicts are resolved. 028's limits are untouched (spec FR-014, SC-004).

## 5. The column's place and name

`label` is the owner's word. It is last in both templates, after `storage_location`: the first columns are the ones people fill in first, `mounted_on` and `storage_location` stay as 006 and 029 put them, and on the Accessories sheet it ends up beside `mounted_on`. A new `IMPORT_ONLY_COLUMNS` (`["label"]`) in `spreadsheet.rs` sits beside `EXPORT_ONLY_COLUMNS`: the template is the export columns, without the export-only ones, with the import-only ones added; export writes `FIREARM_COLUMNS` and `ACCESSORY_COLUMNS`, which don't change, so no export test, header constant or column count moves. `HeaderMap::new` takes the extra names for the two tables that read them.

## 6. Warnings

The wording of 006's mount warnings is kept, with the cell as typed in place of the identifier (spec FR-008). New:

- "Mounted on {cell}: it isn't a record ID, and no row of this import has this label." This replaces "not a record ID" for the same cells: a cell that isn't an ID is now a label to look up, and the old text is no longer the whole truth.
- "Mounted on {cell}: the row with this label wasn't imported ({Table}, row {n})." Like 016's "wasn't imported (Policies, row n)".
- "Mounted on {cell}: more than one row has this label ({Table}, row {n}, {Table}, row {m}[ and {k} more])."

Each ends with "Imported unmounted.", as the others do. The cell, the table's name and the row number are the report's own text; none is logged (013 FR-016).

## 7. No limit, no migration, no attack surface

No count, length or time limit is added (owner: no new limit on a label's length). A label is held in memory only, so there is no schema change and no migration, and `docs/attack-surface.md` is unchanged: the import reads a text cell as it reads every other (the cell is compared and never run, written or logged). The import reader helper's rows are the same cells it already returns.

## 8. The blank spreadsheet's notes

`label` (both tables): "Optional. A word of your own for this row, so that another row can name it in mounted_on, without a record_id. Use a different word on each row you want to name. HoploDex uses it for this import only and doesn't save it."

Firearms `record_id`: drops the made-up ID and keeps "The ID of a firearm you already have matches that firearm."

`mounted_on` (both): the record_id of the item it is mounted on, from your collection or an export, or the label of a row in this file (from either sheet). The firearm's note starts "Optional. To record this firearm as mounted on another item, …".

## 9. Human-testing seed and import samples

CLAUDE.md asks the seed to follow the data model. `label` is not a data model column but is a spreadsheet column, so `human_seed.rs` gets an import sample with labels and `human_seed_coverage_test.rs` takes the label column as a known header (spec FR-017). The sample also holds each warning case so a person trying File > Import sees them.
