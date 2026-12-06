// The record pages' Still current and Mark verified (023 FR-003, FR-006,
// FR-008; 023 contracts/ui-review-dates.md §2), shared by the firearm and the
// accessory page so both say and do the same, and the revert each leaves
// behind while the page is showing (036 FR-013, FR-014; 036 contracts/ui-audit.md §4).

import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { ChangedMark, useToast } from "../../components";
import { placeFocus } from "../../components/placeFocus";
import { formatDate } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import { useAuditStep } from "../audit/AuditStepContext";
import { markedOneText, verifiedValue } from "../browse/reviewWords";
import type { RecordRef } from "../mounts/types";
import { useSessionScope } from "../session/sessionScope";
import { confirmValue, markVerified, restoreValueDate, restoreVerified } from "./reviewService";
import type { VerifiedChange } from "./types";

export interface ReviewActionsArgs {
  record: RecordRef;
  /** The record's name, for the buttons' accessible names and the messages. */
  name: string;
  /** Called after a date changed, to show it (the page reloads the record). */
  onChanged: () => Promise<void> | void;
  /** The dates as the page shows them now. */
  valueUpdatedOn: string | null;
  /** Both actions are offered only while the record is active. */
  active: boolean;
}

export interface ReviewActions {
  /** Under the Replacement value's date; null while its marker shows or the record is disposed. */
  stillCurrent: ReactNode;
  /** Under the Last verified date; null while its marker shows or the record is disposed. */
  markVerified: ReactNode;
  /** The Changed tag and revert beside each cell's label; null when there is nothing to revert. */
  valueMark: ReactNode;
  verifiedMark: ReactNode;
  /** Drops both markers: the new dates stand (036 FR-014, when Edit opens). */
  clear: () => void;
}

function failure(e: unknown, fallback: string): string {
  return e instanceof CommandFailure ? e.message : fallback;
}

/** Both one-click actions of a record page and what puts each back. A marker
 * lives in this state, so it goes when the page is left (036 FR-014). */
export function useReviewActions({
  record,
  name,
  onChanged,
  valueUpdatedOn,
  active,
}: ReviewActionsArgs): ReviewActions {
  const scope = useSessionScope();
  const notify = useToast();
  const step = useAuditStep();
  const markId = useId();
  const valueId = useId();
  const busy = useRef(false);
  const [verified, setVerified] = useState<{
    previous: string | null;
    changes: VerifiedChange[];
  } | null>(null);
  const [value, setValue] = useState<{ previous: string | null } | null>(null);
  const markButton = useRef<HTMLButtonElement>(null);
  const stillButton = useRef<HTMLButtonElement>(null);
  const refocus = useRef<"mark" | "still" | null>(null);

  // After a revert the action's button is back; focus goes to it (036 FR-013).
  useEffect(() => {
    if (refocus.current === "mark" && !verified) placeFocus(markButton.current);
    else if (refocus.current === "still" && !value) placeFocus(stillButton.current);
    else return;
    refocus.current = null;
  }, [verified, value]);

  async function run(work: () => Promise<void>, fallback: string) {
    if (busy.current) return;
    busy.current = true;
    try {
      await work();
    } catch (e) {
      notify(failure(e, fallback), "error");
    } finally {
      busy.current = false;
    }
  }

  const mark = () =>
    run(async () => {
      const out = await markVerified(scope, [record]);
      const mine = out.changes.find(
        (c) => c.record.kind === record.kind && c.record.id === record.id,
      );
      setVerified({ previous: mine?.previous ?? null, changes: out.changes });
      step?.noteMarked(record, out.changes);
      await onChanged();
      notify(markedOneText(name, out.mountedCount));
    }, `${name} couldn't be marked verified.`);

  const revertVerified = () =>
    run(async () => {
      if (!verified) return;
      await restoreVerified(scope, verified.changes);
      step?.noteUndone(record, verified.changes);
      refocus.current = "mark";
      setVerified(null);
      await onChanged();
      notify(`Put back Last verified for ${name}.`);
    }, `The date of ${name} couldn't be put back.`);

  const confirm = () =>
    run(async () => {
      setValue({ previous: valueUpdatedOn });
      try {
        await confirmValue(scope, record);
      } catch (e) {
        setValue(null);
        throw e;
      }
      await onChanged();
      notify(`Marked the value of ${name} as still current.`);
    }, `The value of ${name} couldn't be marked as current.`);

  const revertValue = () =>
    run(async () => {
      if (!value) return;
      await restoreValueDate(scope, record, value.previous);
      refocus.current = "still";
      setValue(null);
      await onChanged();
      notify(`Put back Value updated for ${name}.`);
    }, `The value date of ${name} couldn't be put back.`);

  return {
    stillCurrent:
      active && !value ? (
        <button
          ref={stillButton}
          type="button"
          className="hd-link hd-titleblock__action"
          aria-label={`Mark the value of ${name} as still current`}
          onClick={() => void confirm()}
        >
          Still current
        </button>
      ) : null,
    markVerified:
      active && !verified ? (
        <button
          ref={markButton}
          type="button"
          className="hd-link"
          aria-label={`Mark ${name} verified`}
          onClick={() => void mark()}
        >
          Mark verified
        </button>
      ) : null,
    verifiedMark: verified ? (
      <ChangedMark
        label="Last verified"
        id={markId}
        change={{ saved: verifiedValue(verified.previous), onRevert: () => void revertVerified() }}
        focusTarget={() => null}
      />
    ) : null,
    valueMark: value ? (
      <ChangedMark
        label="Value updated"
        id={valueId}
        change={{
          saved: value.previous ? formatDate(value.previous) : "Date not recorded",
          onRevert: () => void revertValue(),
        }}
        focusTarget={() => null}
      />
    ) : null,
    clear: () => {
      setVerified(null);
      setValue(null);
    },
  };
}
