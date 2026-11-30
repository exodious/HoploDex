// The record pages' Still current and Mark verified (023 FR-003, FR-006,
// FR-008; 023 contracts/ui-review-dates.md §2), shared by the firearm and the
// accessory page so both say and do the same.

import { useState } from "react";
import { useToast } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { markedOneText, valueNote } from "../browse/reviewWords";
import type { RecordRef } from "../mounts/types";
import { useSessionScope } from "../session/sessionScope";
import { confirmValue, markVerified } from "./reviewService";

interface ActionProps {
  record: RecordRef;
  /** The record's name, for the button's accessible name and the message. */
  name: string;
  /** Called after the date changed, to show it (the page reloads the record). */
  onChanged: () => Promise<void> | void;
}

function failure(e: unknown, fallback: string): string {
  return e instanceof CommandFailure ? e.message : fallback;
}

/** The note under the Replacement value: its date and, while the record is
 * active, Still current. */
export function ValueDateNote({
  valueUpdatedOn,
  active,
  ...action
}: ActionProps & { valueUpdatedOn: string | null; active: boolean }) {
  const { record, name, onChanged } = action;
  const scope = useSessionScope();
  const notify = useToast();
  const [busy, setBusy] = useState(false);

  async function confirm() {
    setBusy(true);
    try {
      await confirmValue(scope, record);
      await onChanged();
      notify(`Marked the value of ${name} as still current.`);
    } catch (e) {
      notify(failure(e, `The value of ${name} couldn't be marked as current.`), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      {valueNote(valueUpdatedOn)}
      {active && (
        <>
          {/* On a line of its own, as the Last verified cell's Mark verified is:
              a separator would dangle wherever the cell wraps the note. */}{" "}
          <button
            type="button"
            className="hd-link hd-titleblock__action"
            aria-label={`Mark the value of ${name} as still current`}
            disabled={busy}
            onClick={() => void confirm()}
          >
            Still current
          </button>
        </>
      )}
    </>
  );
}

/** Mark verified, under the Last verified date. */
export function MarkVerifiedButton({ record, name, onChanged }: ActionProps) {
  const scope = useSessionScope();
  const notify = useToast();
  const [busy, setBusy] = useState(false);

  async function mark() {
    setBusy(true);
    try {
      const out = await markVerified(scope, [record]);
      await onChanged();
      notify(markedOneText(name, out.mountedCount));
    } catch (e) {
      notify(failure(e, `${name} couldn't be marked verified.`), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <button
      type="button"
      className="hd-link"
      aria-label={`Mark ${name} verified`}
      disabled={busy}
      onClick={() => void mark()}
    >
      Mark verified
    </button>
  );
}
