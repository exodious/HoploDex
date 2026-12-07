// 035 contracts/tauri-commands.md: the shapes of the bulk edit's three commands.

import type { RecordRef } from "../mounts/types";

/** The fields a bulk edit can set, as the backend names them (035 FR-003). */
export type FieldKey =
  | "make"
  | "model"
  | "firearmTypeId"
  | "actionTypeId"
  | "accessoryKindId"
  | "caliber"
  | "cartridge"
  | "barrelLengthHundredths"
  | "capacity"
  | "finish"
  | "condition"
  | "acquisitionType"
  | "acquisitionSource"
  | "acquisitionDate";

/** One field and its new value; `null` is "Not recorded". */
export interface FieldChange {
  field: FieldKey;
  value: string | number | null;
}

export interface BulkEditInput {
  records: RecordRef[];
  fields: FieldChange[];
}

export interface LeftOut {
  kind: "disposed" | "lacksFields" | "refused";
  /** The form's message, for `refused`. */
  reason: string | null;
  count: number;
}

export interface FieldCount {
  field: FieldKey;
  count: number;
}

export interface BulkEditCounts {
  changing: number;
  unchanged: number;
  leftOut: LeftOut[];
  /** Active records that lack a ticked field, per field. */
  notApplicable: FieldCount[];
  /** Changing records that have a value a clear removes, per field. */
  clearing: FieldCount[];
}

export interface BulkChange {
  record: RecordRef;
  previous: FieldChange[];
}

export interface BulkEditOutput extends BulkEditCounts {
  changes: BulkChange[];
}
