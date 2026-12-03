# Contract: Spreadsheet Format (delta)

A delta against [016's contract](../../016-policy-import-export/contracts/spreadsheet-format.md) as amended by 018, 025 and 026. Rules not named here are unchanged.

## Record tables

New column `storage_location`, immediately after `mounted_on` in both: the location's name, blank for none. A name no location has is created, with no notes, when the row is saved. A name over the short-text maximum, with a line break, or "No storage location" is a row error. A mounted row gets its host's location; when its own cell is filled and differs, the row gets a warning: "storage_location: this record is mounted, so it is where its host is."

## Policy table

Two columns after `covers_unattached_accessories`:

| Column | Export | Import rule |
|---|---|---|
| `covers_every_storage_location` | `TRUE` or `FALSE`; blank without unscheduled coverage, or when not recorded | **required** with unscheduled coverage; must be blank without it. Read as 026 reads its booleans. |
| `covered_storage_locations` | the chosen names, one per line, by name; otherwise blank | **required** with `FALSE`; must be blank otherwise. Blank lines and repeats are ignored; each name follows `storage_location`'s rules. |

The overlap row error uses the form's words (FR-008). "Replace existing" takes every field from the row, as before.

## Storage locations table (new, fourth)

| Format | Where |
|---|---|
| XLSX | sheet **"Storage locations"**, after "Policies" |
| CSV | `{base}-storage-locations.csv` |

Written only when there is a location to write: all of them for the whole collection; for a filtered export, those its records and policies name. The export's name reservation includes the CSV file.

| Column | Import rule |
|---|---|
| `storage_location_name` | **required**; `storage_location`'s rules; an earlier row with the same name makes this one a row error |
| `storage_location_notes` | optional; long-text maximum; trimmed |

A table is recognized by `storage_location_name` with no `firearm_type`, `kind` or `policy_number`; a header with it and one of those stops the import as other mixes do. The messages that list the recognizing columns name `storage_location_name` too, and an import takes up to **four** files. Names match ignoring A to Z case and surrounding spaces.

A row naming an existing location changes nothing. When its notes are filled and differ, the report warns: "{name} already exists, so its notes weren't changed."

**Order**: storage locations, then policies, then firearms, then accessories. Rows are "Storage locations, row {n}" and have no `record_id`.

## Blank spreadsheet

Gains the sheet (or `hoplodex-import-template-storage-locations.csv`) and all the new columns, each with a header note.
