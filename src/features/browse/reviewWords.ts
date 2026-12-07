// The words for value and verification dates (023 contracts/ui-review-dates.md
// §1, §2, §4, §5, §8), in one place so the record pages, the lists, the
// selection bar and the Insurance page say the same thing.

import { formatDate } from "../../lib/dates";
import { describeCounts, type RecordCounts } from "../mounts/recordCounts";
import type { MarkVerifiedOutput } from "../review/types";

const PERIODS: Record<number, string> = {
  3: "3 months",
  6: "6 months",
  12: "a year",
  24: "2 years",
  36: "3 years",
  60: "5 years",
};

/** "a year", "6 months" (023 contracts/ui-review-dates.md §1). */
export function periodWords(months: number): string {
  return PERIODS[months] ?? `${months} months`;
}

/** The Filter menu's choice: "Over a year ago". */
export function overAgo(months: number): string {
  return `Over ${periodWords(months)} ago`;
}

/** The record page's note under the value (023 contracts/ui-review-dates.md §2). */
export function valueNote(valueUpdatedOn: string | null): string {
  return valueUpdatedOn ? `Updated ${formatDate(valueUpdatedOn)}` : "Date not recorded";
}

/** The lists' line for the value date (023 contracts/ui-review-dates.md §5). */
export function valueLine(valueUpdatedOn: string | null): string {
  return valueUpdatedOn ? `Value updated ${formatDate(valueUpdatedOn)}` : "Value date not recorded";
}

/** The lists' line for the verification date (023 contracts/ui-review-dates.md §5). */
export function verifiedLine(verifiedOn: string | null): string {
  return verifiedOn ? `Verified ${formatDate(verifiedOn)}` : "Never verified";
}

/** The record page's Last verified value (023 contracts/ui-review-dates.md §2). */
export function verifiedValue(verifiedOn: string | null): string {
  return verifiedOn ? formatDate(verifiedOn) : "Never";
}

export function records(n: number): string {
  return `${n} ${n === 1 ? "record" : "records"}`;
}

/** The record page's message after Mark verified (023 contracts/ui-review-dates.md §2). */
export function markedOneText(name: string, mountedCount: number): string {
  return mountedCount > 0
    ? `Marked ${name} verified, with ${records(mountedCount)} mounted on it.`
    : `Marked ${name} verified.`;
}

/** The selection bar's result after Mark verified (023 contracts/ui-review-dates.md §4). */
export function markedText({
  markedCount,
  mountedCount,
  disposedLeftOut,
}: MarkVerifiedOutput): string {
  const marked =
    mountedCount > 0
      ? `Marked ${markedCount} verified, with ${records(mountedCount)} mounted on ${markedCount === 1 ? "it" : "them"}.`
      : `Marked ${markedCount} verified.`;
  if (disposedLeftOut === 0) return marked;
  const left = `${disposedLeftOut} disposed ${disposedLeftOut === 1 ? "record was" : "records were"} left out.`;
  return `${marked} ${left}`;
}

/** The Insurance page's line (023 contracts/ui-review-dates.md §8; 023 FR-017). */
export function staleValuesText(counts: RecordCounts, valueMonths: number): string {
  const one = counts.firearms + counts.accessories === 1;
  return `${describeCounts(counts)} ${one ? "has a value" : "have values"} not updated in over ${periodWords(valueMonths)}, so these totals may be out of date.`;
}
