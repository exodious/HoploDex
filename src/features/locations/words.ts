import { describeCounts } from "../mounts/recordCounts";
import type { RecordCounts } from "../mounts/recordCounts";
import type { MoveToStorageLocationOutput } from "./types";

function records(n: number): string {
  return `${n} ${n === 1 ? "record" : "records"}`;
}

/** What a move did, said under the bar (029 FR-005). */
export function movedText(out: MoveToStorageLocationOutput, place: string): string {
  const parts = [`Moved ${records(out.movedCount)} to ${place}.`];
  if (out.mountedCount > 0) {
    parts.push(
      `${records(out.mountedCount)} mounted on ${out.mountedCount === 1 ? "it" : "them"} went too.`,
    );
  }
  const left = [
    out.disposedLeftOut > 0 && `${out.disposedLeftOut} disposed`,
    out.mountedLeftOut > 0 && `${out.mountedLeftOut} mounted on something that stayed`,
  ].filter(Boolean);
  if (left.length > 0) parts.push(`Left out: ${left.join(" and ")}.`);
  return parts.join(" ");
}

/** What a location holds, as its row and its delete question say it. */
export function keptText(counts: RecordCounts): string {
  return counts.firearms + counts.accessories === 0 ? "Nothing kept here" : describeCounts(counts);
}
