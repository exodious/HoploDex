// The words of the bulk edit (035 contracts/ui.md), in one place so the dialog's
// count line and the bar's result say the same thing.

import type { RecordKind } from "../mounts/types";
import type { BulkEditCounts, FieldKey, LeftOut } from "./types";

export const FIELD_LABELS: Record<FieldKey, string> = {
  make: "Make",
  model: "Model",
  firearmTypeId: "Type",
  actionTypeId: "Action",
  accessoryKindId: "Kind",
  caliber: "Caliber",
  cartridge: "Cartridge",
  barrelLengthHundredths: "Barrel length",
  capacity: "Capacity",
  finish: "Finish",
  condition: "Condition",
  acquisitionType: "How acquired",
  acquisitionSource: "Acquired from",
  acquisitionDate: "Date acquired",
};

/** The fields in the dialog's order (035 contracts/ui.md). */
export const FIELD_ORDER: FieldKey[] = [
  "make",
  "model",
  "firearmTypeId",
  "actionTypeId",
  "accessoryKindId",
  "caliber",
  "cartridge",
  "barrelLengthHundredths",
  "capacity",
  "finish",
  "condition",
  "acquisitionType",
  "acquisitionSource",
  "acquisitionDate",
];

const FIREARM_ONLY: FieldKey[] = [
  "firearmTypeId",
  "actionTypeId",
  "barrelLengthHundredths",
  "capacity",
  "finish",
  "condition",
];

/** Whether a record of `kind` has the field (035 FR-003). */
export function fieldApplies(field: FieldKey, kind: RecordKind): boolean {
  if (field === "accessoryKindId") return kind === "accessory";
  if (FIREARM_ONLY.includes(field)) return kind === "firearm";
  return true;
}

export function plural(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function records(n: number): string {
  return plural(n, "record", "records");
}

/** "3 firearms", "2 accessories", or "5 records" for both. */
export function chosenText(firearms: number, accessories: number): string {
  if (accessories === 0) return plural(firearms, "firearm", "firearms");
  if (firearms === 0) return plural(accessories, "accessory", "accessories");
  return records(firearms + accessories);
}

/** "Edit 3 firearms". */
export function dialogTitle(firearms: number, accessories: number): string {
  return `Edit ${chosenText(firearms, accessories)}`;
}

function leftOutPart(item: LeftOut): string {
  if (item.kind === "disposed") return `${item.count} disposed`;
  if (item.kind === "lacksFields") return `${item.count} with no field to change`;
  const why = item.reason?.replace(/\.$/, "");
  return why ? `${item.count} refused (${why})` : `${item.count} refused`;
}

/** "Left out: 1 disposed and 2 …", or "" when none. */
export function leftOutText(leftOut: readonly LeftOut[]): string {
  const parts = leftOut.map(leftOutPart);
  if (parts.length === 0) return "";
  const joined =
    parts.length === 1 ? parts[0] : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`;
  return `Left out: ${joined}.`;
}

/** The dialog's line under the fields (035 FR-008). */
export function countLine(counts: BulkEditCounts, selected: number): string[] {
  const lines: string[] = [];
  const first = `${counts.changing} of the ${plural(selected, "selected record", "selected records")} ${
    counts.changing === 1 ? "changes" : "change"
  }.`;
  const unchanged = counts.unchanged > 0 ? ` Unchanged: ${counts.unchanged}.` : "";
  const left = leftOutText(counts.leftOut);
  lines.push([first, unchanged.trim(), left].filter(Boolean).join(" "));
  for (const item of counts.notApplicable) {
    const has = fieldApplies(item.field, "firearm") ? "firearms" : "accessories";
    const lacking = has === "firearms" ? ["accessory", "accessories"] : ["firearm", "firearms"];
    lines.push(
      `${FIELD_LABELS[item.field]} applies to ${has} only; ${plural(item.count, lacking[0], lacking[1])} ${
        item.count === 1 ? "is" : "are"
      } left out.`,
    );
  }
  for (const item of counts.clearing) {
    lines.push(
      `Clears ${FIELD_LABELS[item.field]} on ${plural(item.count, "record", "records")} that ${
        item.count === 1 ? "has" : "have"
      } one.`,
    );
  }
  return lines;
}

/** The bar's result after an edit (035 FR-010). */
export function changedText(fields: readonly FieldKey[], counts: BulkEditCounts): string {
  const [first, ...rest] = fields;
  const which =
    rest.length === 0
      ? FIELD_LABELS[first]
      : `${FIELD_LABELS[first]} and ${plural(rest.length, "other field", "other fields")}`;
  const left = leftOutText(counts.leftOut);
  return [`Changed ${which} on ${records(counts.changing)}.`, left].filter(Boolean).join(" ");
}
