# Tauri Commands: Bulk Edit

All three are scoped (they act in the session the request names) and registered in `commands_list.rs`. Errors use the shared `CommandError` (`VALIDATION_ERROR`, `NOT_FOUND`, `INTERNAL_ERROR`).

## Shared input

```ts
type FieldChange =
  | { field: "make" | "model"; value: string }
  | { field: "firearmTypeId" | "accessoryKindId"; value: number }
  | { field: "actionTypeId" | "barrelLengthHundredths" | "capacity"; value: number | null }
  | { field: "caliber" | "cartridge" | "finish" | "acquisitionSource" | "acquisitionDate"; value: string | null }
  | { field: "condition"; value: Condition | null }
  | { field: "acquisitionType"; value: AcquisitionType | null };

interface BulkEditInput {
  records: RecordRef[];        // 1 to review::MAX_RECORDS; repeats counted once
  fields: FieldChange[];       // 1 or more; each field at most once
}
```

A `null` value clears a clearable field; a required field (`make`, `model`, `firearmTypeId`, `accessoryKindId`, and `caliber` on a firearm) with `null` is a `VALIDATION_ERROR` for the edit, as is an unknown or repeated field, an empty list, or a list of records outside 1 to `MAX_RECORDS`. Values are checked as the form checks them (limits, dates, lists).

## `preview_bulk_edit(input: BulkEditInput) -> BulkEditPreview`

Changes nothing. Reads each record and classifies it (data-model.md). An unknown record is `NOT_FOUND`.

```ts
interface BulkEditPreview {
  changing: number;
  unchanged: number;
  leftOut: { kind: "disposed" | "lacksFields" | "refused"; reason: string | null; count: number }[];
  notApplicable: { field: string; count: number }[];   // records lacking a ticked field
  clearing: { field: string; count: number }[];        // changing records that have a value a clear removes
}
```

`reason` is the form's message for `refused` (grouped by message) and null otherwise.

## `apply_bulk_edit(input: BulkEditInput) -> BulkEditOutput`

Classifies as the preview does and writes every changing record, all or none. Any error other than a record's refusal leaves every record as it was.

```ts
interface BulkEditOutput extends BulkEditPreview {
  fields: string[];            // the fields written (what Undo restores)
  changes: { record: RecordRef; previous: BulkValues }[];
}
```

`BulkValues` is an object with the prior value of each field in `fields`, under the field's name (null for none). `changing` is 0 → `VALIDATION_ERROR` "None of the selected records can be changed." (nothing is written).

## `restore_bulk_edit(input: { fields: string[]; changes: {record, previous}[] }) -> { restoredCount: number }`

Writes each change's `previous` values for the named fields, for exactly those records, in one step. The fields must be known and the records within 1 to `MAX_RECORDS`; each record is checked to exist before any is changed (`NOT_FOUND`). A field a record's kind lacks is ignored. No form rule is re-checked.
