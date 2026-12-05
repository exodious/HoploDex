# Contract: Export/Import Spreadsheet Format

Defines the CSV/XLSX column contract shared by `export_collection` and
`import_collection` (see [tauri-commands.md](./tauri-commands.md)), so a
file produced by export is always re-importable, and a user-authored file
following this shape imports cleanly (FR-018, FR-019, FR-020).

One row = one Firearm. No photo or document data is included in the
spreadsheet (FR-019); photos are exported as separate files alongside the
spreadsheet, matched by a `photo_filenames` column referencing files in the
sibling photos folder.

## Columns

_Amended by [spec 023](../../023-value-and-audit-dates/contracts/spreadsheet-format.md): `value_updated` follows `estimated_value` and `last_verified` follows `acquisition_price`._
_Amended by [spec 006](../../006-accessory-links/contracts/spreadsheet-format.md): the firearm table gains `record_id` and `mounted_on`, and an accessory table is added ("Two tables")._

_Amended by [spec 005](../../005-regulated-item-types/spec.md): four registration columns follow `original_serial_number`; see 005's spreadsheet contract._


| Column | Required on import? | Maps to | Notes |
|---|---|---|---|
| `make` | yes | `Firearm.make` | |
| `model` | yes | `Firearm.model` | |
| `nickname` | no | `Firearm.nickname` | free text; blank → none; never used for matching; must be unique among active firearms, otherwise row error (FR-031) |
| `serial_number` | no | `Firearm.serial_number` | blank only with `no_serial_attested = TRUE`, and must be blank with it (FR-029): a row with both is a row error |
| `no_serial_attested` | no (default FALSE) | `Firearm.no_serial_attested` | `TRUE`/`FALSE` |
| `caliber` | yes | `Firearm.caliber` | |
| `firearm_type` | yes | `FirearmType.name` | matched case-insensitively; unknown type → row error |
| `notes` | no | `Firearm.notes` | free text |
| `accessories` | no | `Firearm.accessories` | semicolon-delimited list |
| `status` | no (default `active`) | `Firearm.status` | `active` / `disposed` |
| `estimated_value` | no | `Firearm.estimated_value` | whole dollars, e.g. `450` (see Amounts below) |
| `acquisition_source` | no | `Firearm.acquisition_source` | |
| `acquisition_date` | no | `Firearm.acquisition_date` | `YYYY-MM-DD`; a future date is a row error (FR-003) |
| `acquisition_price` | no | `Firearm.acquisition_price` | whole dollars |
| `disposition_type` | required if `status=disposed` | `Firearm.disposition_type` | `sold`/`traded`/`gifted`/`destroyed`/`lost_stolen` |
| `disposition_recipient` | required if `status=disposed` | `Firearm.disposition_recipient` | |
| `disposition_date` | required if `status=disposed` | `Firearm.disposition_date` | `YYYY-MM-DD`; a future date, or a date before `acquisition_date`, is a row error (FR-004) |
| `disposition_price` | no | `Firearm.disposition_price` | whole dollars |
| `insurance_policy_name` | no | `InsurancePolicy.name` (by lookup) | schedules the firearm under that policy; blank ⇒ unscheduled (covered by the blanket policy in force); unknown name on import → row error |
| `scheduled_coverage_amount` | required if `insurance_policy_name` set; must be blank otherwise | `Firearm.scheduled_coverage_amount` | whole dollars |
| `barrel_length_in` | no | `Firearm.barrel_length_hundredths` | decimal inches, up to two decimal places, `> 0` (FR-039), e.g. `16.25`; see Physical details below |
| `overall_length_in` | no | `Firearm.overall_length_hundredths` | as `barrel_length_in` |
| `weight_oz` | no | `Firearm.weight_tenths_oz` | decimal ounces, up to one decimal place, `> 0`, e.g. `40.5` |
| `capacity` | no | `Firearm.capacity` | whole number `>= 1` |
| `finish` | no | `Firearm.finish` | free text |
| `condition` | no | `Firearm.condition` | one of `New in box`, `Like new`, `Excellent`, `Good`, `Fair`, `Poor`; matched case-insensitively, and `new_in_box` style values are accepted; unknown value → row error (as `firearm_type`) |
| `photo_filenames` | no (export only; ignored on import per FR-019) | — | semicolon-delimited filenames in the sibling photos folder |

_Amended by [spec 027](../../027-acquisition-source/contracts/spreadsheet-format.md): `acquisition_type` comes before `acquisition_source`, which now takes the entry rules and snapping._

_Amended by [spec 002](../../002-firearm-identification/contracts/spreadsheet-format.md):
seven columns (`origin`, `year_of_manufacture`, `country_of_manufacture`,
`importer_name`, `original_make`, `original_model`,
`original_serial_number`) are inserted after `condition` and before
`photo_filenames`._

_Amended by [spec 004](../../004-cartridges-action-types/contracts/spreadsheet-format.md):
`cartridge` and `action_type` are inserted directly after `caliber`, and import
reads columns by header._

_Amended by [spec 018](../../018-import-dates-and-sheets/contracts/spreadsheet-format.md):
on import, `acquisition_date` and `disposition_date` are also read from a
workbook date cell, as the day it holds, and from text in other written forms
(`2024/03/01`, `1 March 2024`, `Mar 1, 2024`); an ambiguous written date or a
year of fewer than four digits is a row error. Export still writes `YYYY-MM-DD`._

## Amounts (FR-037)

`estimated_value`, `acquisition_price`, `disposition_price` and
`scheduled_coverage_amount` are whole U.S. dollars. Export writes plain
digits (`1250`, no `$`, no thousands separator, no decimals). Import accepts
a whole number, a numeric cell with a whole value, or text with a zero
fraction (`450.00`), and drops a leading `$`, thousands commas, and
surrounding whitespace; a value with non-zero cents (`450.50`), a negative
value, or any other text is a row error naming the column (FR-020). Values
are never rounded.

_Amended 2026-10-09 (#67): every amount is also capped at $99,999,999 (`MAX_AMOUNT_DOLLARS` in `src-tauri/src/models/rules.rs`, `MAX_DOLLARS` in `src/lib/money.ts`; the two must agree). A larger one is refused with a field error ("Estimated value can't be more than $99,999,999."); on import it is a row error naming the column, as for cents, and the other rows still import. Totals are summed overflow-safe and saturate at 2^53 - 1 rather than fail, since a row from before the cap may be larger._

## Physical details (FR-039)

The six physical-detail columns follow the same rules as Amounts: blank is
allowed; export writes plain numbers with no unit text and no trailing zeros
(`16.25`, `18`, `40.5`); import accepts a number with at most the allowed
decimal places and a numeric cell; a measurement with more places is rounded
half up to the nearest storable unit (`16.255` → `16.26`, `40.54` → `40.5`;
lengths keep hundredths of an inch, weight tenths of an ounce). A value `<= 0`
(including one that rounds to 0), a non-numeric value, a fractional or `< 1`
capacity, or an unknown `condition` is a row error naming the column
(FR-020). Amounts and capacity are never rounded. The
columns sit after `scheduled_coverage_amount` and before `photo_filenames`.

## Export behavior

- Retained `DispositionHistory` rows (FR-033) are not represented in the
  spreadsheet (one row = one firearm, current state only); only the
  firearm's current disposition columns are exported.

_Amended 2026-10-09 (#74, #68): an export's names are reserved fresh and a photo's file name is a basename; see [spec 006's "Two tables"](../../006-accessory-links/contracts/spreadsheet-format.md#two-tables)._

- One spreadsheet file (`.csv` or `.xlsx`, per user's chosen format) plus
  one sibling folder (`<export-name>_photos/`) containing every stored
  photo in its original format and filename, deduplicated per firearm.
  _Amended by [spec 025](../../025-export-documents/contracts/spreadsheet-format.md): a second sibling folder, `<export-name>_documents/`, holds every attached document, listed in a `document_filenames` column._
- `scope` (all vs. currently-filtered) is resolved by the frontend passing
  the active filter explicitly to `export_collection` — see
  tauri-commands.md.

## Import behavior

_Amended by [spec 006](../../006-accessory-links/contracts/spreadsheet-format.md): a row is matched by its `record_id` ahead of make, model and serial number, and `mounted_on` is resolved against the rows and records on file ("Record ID", "Mounted on"); a disposed row's price may be blank ("Disposition price")._

_Amended by [spec 008](../../008-hardening-batch/contracts/spreadsheet-format.md): a file is read within limits (size, parts, sheets, rows, columns, cells, text) and refused whole with `IMPORT_LIMIT_EXCEEDED` when it passes one; a cell over a free-text field's maximum is a row error._

- Each row is validated independently; a failing row is recorded in
  `rowErrors` with a 1-based row number and human-readable reason, and
  does **not** block other rows from importing (FR-020).

  _Amended 2026-12-04: the row number is the row's number in its sheet, as a spreadsheet tool shows it, the header's row and any blank rows counted, so the first data row under a header in row 1 is row 2 ([#360](https://github.com/exodious/HoploDex/issues/360))._
- Matching key for update-vs-create: `(make, model, serial_number)` when
  `no_serial_attested = FALSE`. Rows with `no_serial_attested = TRUE` are
  always inserted as new records (FR-030) — they can never match an
  existing row, even if `make`/`model` coincide.
- A row whose key matches an existing record produces an `ImportConflict`
  (see `resolve_import_conflicts` in tauri-commands.md) rather than a
  silent overwrite.
- Every row is also checked against FR-032: a row that would be blocked
  (serial matching an *active* record) is not offered the
  "duplicate" resolution. A disposed-only match is not a conflict for
  blocking purposes.
