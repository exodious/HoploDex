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
  records: RecordRef[];        // 1 to review::MAX_RECORDS; a record named twice counts once
  fields: FieldChange[];       // 1 or more; each field at most once
}
```

A `null` value clears a clearable field. An unknown field, or `null` for `make`, `model`, `firearmTypeId` or `accessoryKindId`, is rejected when the request is read. A repeated field, an empty list, or a list of records outside 1 to `MAX_RECORDS` is a `VALIDATION_ERROR` for the edit. A `null` `caliber` refuses only the firearms it would leave without one (`leftOut` kind `refused`). Values are checked as the form checks them (limits, dates, lists).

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
  changes: { record: RecordRef; previous: FieldChange[] }[];
}
```

`previous` holds each field the edit set on the record, and each dependent a Type change cleared (FR-011), with the value the record had (`null` for none). `changing` is 0 → `VALIDATION_ERROR` "None of the selected records can be changed." (nothing is written).

## `restore_bulk_edit(input: { changes: {record, previous}[] }) -> { restoredCount: number }`

Writes each change's `previous` values, for exactly those records, in one step. The records must be within 1 to `MAX_RECORDS`; each record is checked to exist before any is changed (`NOT_FOUND`). A value for a field the record's kind lacks is ignored. Each record is checked as the form would save it with those values put back (its own stored values excused), a record or a field named twice is a `VALIDATION_ERROR`, and any refusal changes nothing.
