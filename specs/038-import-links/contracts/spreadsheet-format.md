# Contract: Import links (the `label` column)

Amends [006's spreadsheet contract](../../006-accessory-links/contracts/spreadsheet-format.md) ("Record ID", "Mounted on") and [015's](../../015-blank-import-spreadsheet/contracts/spreadsheet-format.md) (the blank spreadsheet). Export is unchanged.

## The `label` column (spec FR-001 to FR-004)

- Import only. Export never writes it, and the tables' column lists in 006 stay as they are.
- Optional, in the firearm table and the accessory table, found by header like the others (any position, any letter case); a table without it has no label in any row. The policy and storage location tables don't read it.
- The cell, trimmed; blank is none. Any text is a label, whatever its length or look. One set of labels for both tables.
- Used while the import runs and then forgotten: not saved, shown, exported or logged.

## Mounted on, by label (spec FR-005 to FR-009)

- A cell that is a version 4 record ID (006) is an ID: this import's rows are searched first, then the collection, as before.
- Any other non-blank cell is a label, matched with surrounding spaces and A to Z letter case ignored. It names the rows of this import (both tables) that have it:
  - a row that created a record names that record; a row that matched an existing record names that record, until it is added as a duplicate, when its label names the new record;
  - exactly one such row: the mount is made (and checked) as for an ID;
  - no row, one row that failed, or more than one row: the record is saved unmounted with a warning.
- The rows are looked at once all are settled, so a host row may come before or after the row that names it.
- Overwrite and a conflict resolved later take the row's mount by the same rules; a blank cell unmounts, as before.
- When a labelled row is added as a duplicate, the mounts already made by its label are made again on the new record (the storage location following the host), for each record still where the import left it. One the new record can't host is left unmounted with a warning. The new outcome replaces the mount's earlier warning (tauri-commands.md, `replacedWarnings`). Skip, overwrite and a conflict never resolved leave them as the import made them. A cell holding a record ID always means the existing record.

## Warnings (spec FR-007, FR-008)

Wording is in [tauri-commands.md](tauri-commands.md). The ID-form warnings are unchanged; a label's use the cell as typed.

## The blank spreadsheet (spec FR-015, FR-016)

- `label` is the last column of the Firearms and Accessories tables, in the workbook and in the CSV files. each table has one more column than 015 FR-003 counted: export's columns without the export-only ones, and then the import-only ones.
- Notes (the workbook; no author prefix):

| Column | Note |
|---|---|
| `label` (both) | Optional. A word of your own for this row, so that another row can name it in mounted_on without a record_id. Give each row you want to name a different word. HoploDex uses it for this import only and doesn't save it. |
| `record_id` (Firearms) | Optional. Leave blank for a new firearm; HoploDex gives it an ID. The ID of a firearm you already have matches that firearm. To mount an accessory on a firearm in this file, give the firearm a label and put the same word in the accessory's mounted_on. |
| `mounted_on` (Firearms) | Optional. To record this firearm as mounted on another item: that item's record_id, from either sheet or from your collection, or the label of a row in this file, from either sheet. |
| `mounted_on` (Accessories) | Optional. The record_id of the firearm or accessory it is mounted on, from either sheet or from your collection, or the label of a row in this file, from either sheet. To mount it on a firearm in this file, give that firearm a label and use the same word here. Or leave it blank and mount it in HoploDex after the import. |

The Accessories `record_id` note is unchanged.
