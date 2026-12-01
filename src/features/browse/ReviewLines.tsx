// The lists' quiet lines for the two dates while a list is filtered (and,
// with 022's Sort by, sorted) by them (023 FR-012; 023
// contracts/ui-review-dates.md §5).

import { valueLine, verifiedLine } from "./reviewWords";
import type { ReviewLineFlags } from "./types";

/** A record's lines, value date first: paragraphs in a list row, spans in a
 * tile, whose button holds only phrasing content. A record with no value
 * has no value line. */
export function ReviewLines({
  show,
  record,
  inline = false,
}: {
  show: ReviewLineFlags | undefined;
  record: {
    estimatedValue: number | null;
    valueUpdatedOn: string | null;
    verifiedOn: string | null;
  };
  inline?: boolean;
}) {
  if (!show) return null;
  const Line = inline ? "span" : "p";
  const lineClass = inline ? "hd-mountline hd-tile__line" : "hd-mountline";
  return (
    <>
      {show.value && record.estimatedValue != null && (
        <Line className={lineClass}>{valueLine(record.valueUpdatedOn)}</Line>
      )}
      {show.verified && <Line className={lineClass}>{verifiedLine(record.verifiedOn)}</Line>}
    </>
  );
}
