// The note under a record page's replacement value (023 FR-003, FR-011;
// 023 contracts/ui-review-dates.md §2). The actions and their reverts are
// `useReviewActions`'s (036 FR-013).

import type { ReactNode } from "react";
import { valueNote } from "../browse/reviewWords";

/** The note under the Replacement value: its date and, while the record is
 * active, Still current. */
export function ValueDateNote({
  valueUpdatedOn,
  stillCurrent,
}: {
  valueUpdatedOn: string | null;
  stillCurrent: ReactNode;
}) {
  return (
    <>
      {valueNote(valueUpdatedOn)}
      {stillCurrent && (
        <>
          {/* On a line of its own, as the Last verified cell's Mark verified is:
              a separator would dangle wherever the cell wraps the note. */}{" "}
          {stillCurrent}
        </>
      )}
    </>
  );
}
