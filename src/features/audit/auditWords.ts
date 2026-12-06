// The audit's texts (036 contracts/ui-audit.md §2, §3), in one place so the bar,
// the summary and the tests say the same thing.

import { countKinds, describeCounts } from "../mounts/recordCounts";
import { recordKey } from "../mounts/recordKey";
import type { RecordKind } from "../mounts/types";
import type { AuditRun } from "./auditRun";

export function records(n: number): string {
  return `${n} ${n === 1 ? "record" : "records"}`;
}

/** The bar's name for a run. */
export function auditName(kind: RecordKind): string {
  return kind === "firearm" ? "Audit · Collection" : "Audit · Accessories";
}

/** The list a run came from, for Close and the back buttons. */
export function listName(kind: RecordKind): string {
  return kind === "firearm" ? "Collection" : "Accessories";
}

/** "12 of 49": the step's place among every step, those passed over included. */
export function positionText(run: AuditRun): string {
  return `${run.position + 1} of ${run.steps.length}`;
}

/** Before a press, what Mark verified & next will also mark (036 FR-009). */
export function mountedNote(mountedCount: number): string {
  return `Marking it verified also marks ${records(mountedCount)} mounted on it.`;
}

/** The summary's note when records were verified with those marked (036 FR-016). */
export function mountedSummary(run: AuditRun): string | null {
  const withMounted = [...run.marks]
    .map(([key, mark]) => mark.changes.map((c) => c.record).filter((r) => recordKey(r) !== key))
    .filter((others) => others.length > 0);
  const marked = withMounted.length;
  if (marked === 0) return null;
  const once = new Map(withMounted.flat().map((r) => [recordKey(r), r]));
  const mounted = countKinds([...once.values()]);
  const hosts = run.kind === "firearm" ? "firearms" : "accessories";
  return `Verifying ${marked} of the ${hosts} also verified the ${describeCounts(mounted)} mounted on them.`;
}
