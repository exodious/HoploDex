// The lists' quiet lines for the two dates while a list is filtered (and,
// with 022's Sort by, sorted) by them (023 FR-012; 023
// contracts/ui-review-dates.md §5). A date past the database's period gets a
// clock and a teal ground (039 FR-009); inside it the line stays quiet.

import { Icon } from "../../components";
import { valueLine, verifiedLine } from "./reviewWords";
import type { ReviewLineFlags } from "./types";

function Line({
  inline,
  overdue,
  note,
  text,
}: {
  inline: boolean;
  overdue: boolean;
  note: string;
  text: string;
}) {
  const Tag = inline ? "span" : "p";
  const base = inline ? "hd-mountline hd-tile__line" : "hd-mountline";
  return (
    <Tag className={overdue ? `${base} hd-mountline--overdue` : base}>
      {overdue && <Icon name="clock" size={14} strokeWidth={2} />}
      {text}
      {overdue && <span className="hd-sr-only">, {note}</span>}
    </Tag>
  );
}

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
    valueOverdue: boolean;
    verificationDue: boolean;
  };
  inline?: boolean;
}) {
  if (!show) return null;
  const line = { inline };
  return (
    <>
      {show.value && record.estimatedValue != null && (
        <Line
          {...line}
          overdue={record.valueOverdue}
          note="out of date"
          text={valueLine(record.valueUpdatedOn)}
        />
      )}
      {show.verified && (
        <Line
          {...line}
          overdue={record.verificationDue}
          note="due for a check"
          text={verifiedLine(record.verifiedOn)}
        />
      )}
    </>
  );
}
