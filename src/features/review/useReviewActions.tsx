// The record pages' Still current and Mark verified (023 FR-003, FR-006,
// FR-008; 023 contracts/ui-review-dates.md §2), shared by the firearm and the
// accessory page so both say and do the same, and the revert each leaves
// behind while the page is showing (036 FR-013, FR-014; 036 contracts/ui-audit.md §4).

import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { ChangedMark, useToast } from "../../components";
import { placeFocus } from "../../components/placeFocus";
import { formatDate } from "../../lib/dates";
import { CommandFailure } from "../../services/tauriClient";
import { useCollection } from "../app/collectionStore";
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
  estimatedValue: number | null;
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
  /** Drops both markers: the dates as they now are stand (036 FR-014). */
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
  estimatedValue,
  active,
}: ReviewActionsArgs): ReviewActions {
  const scope = useSessionScope();
  const notify = useToast();
  const step = useAuditStep();
  const { firearmsById, accessoriesById } = useCollection();
  const markId = useId();
  const valueId = useId();
  const busy = useRef(false);
  const [verified, setVerified] = useState<{
    previous: string | null;
    changes: VerifiedChange[];
    verifiedOn: string;
  } | null>(null);
  const [value, setValue] = useState<{
    previous: string | null;
    updatedOn: string;
    amount: number | null;
  } | null>(null);
  const shownVerified = verified?.changes.every(
    ({ record: r }) =>
      (r.kind === "firearm" ? firearmsById : accessoriesById).get(r.id)?.verifiedOn ===
      verified.verifiedOn,
  )
    ? verified
    : null;
  // The amount too: a new amount set the same day keeps the same date.
  const shownValue =
    value?.updatedOn === valueUpdatedOn && value.amount === estimatedValue ? value : null;
  const markButton = useRef<HTMLButtonElement>(null);
  const stillButton = useRef<HTMLButtonElement>(null);
  const verifiedRevert = useRef<HTMLButtonElement>(null);
  const valueRevert = useRef<HTMLButtonElement>(null);
  const refocus = useRef<RefObject<HTMLButtonElement | null> | null>(null);

  // An action's button and its revert replace each other; focus follows to the
  // one now showing (036 FR-013).
  useEffect(() => {
    const target = refocus.current?.current;
    if (!target) return;
    refocus.current = null;
    placeFocus(target);
  }, [shownVerified, shownValue]);

  // The audit bar's Undo already put the verification dates back (036 FR-014).
  const undos = step?.undos;
  useEffect(() => setVerified(null), [undos]);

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
      refocus.current = verifiedRevert;
      setVerified({
        previous: mine?.previous ?? null,
        changes: out.changes,
        verifiedOn: out.verifiedOn,
      });
      step?.noteMarked(record, out.changes, out.verifiedOn);
      await onChanged();
      notify(markedOneText(name, out.mountedCount));
    }, `${name} couldn't be marked verified.`);

  const revertVerified = () =>
    run(async () => {
      if (!verified) return;
      await restoreVerified(scope, verified.changes);
      step?.noteUndone(record, verified.changes);
      refocus.current = markButton;
      setVerified(null);
      await onChanged();
      notify(`Put back Last verified for ${name}.`);
    }, `The date of ${name} couldn't be put back.`);

  const confirm = () =>
    run(async () => {
      const out = await confirmValue(scope, record);
      refocus.current = valueRevert;
      setValue({
        previous: valueUpdatedOn,
        updatedOn: out.valueUpdatedOn,
        amount: estimatedValue,
      });
      await onChanged();
      notify(`Marked the value of ${name} as still current.`);
    }, `The value of ${name} couldn't be marked as current.`);

  const revertValue = () =>
    run(async () => {
      if (!value) return;
      await restoreValueDate(scope, record, value.previous);
      refocus.current = stillButton;
      setValue(null);
      await onChanged();
      notify(`Put back Value updated for ${name}.`);
    }, `The value date of ${name} couldn't be put back.`);

  return {
    stillCurrent:
      active && !shownValue ? (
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
      active && !shownVerified ? (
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
    verifiedMark: shownVerified ? (
      <ChangedMark
        label="Last verified"
        id={markId}
        revertRef={verifiedRevert}
        change={{
          saved: verifiedValue(shownVerified.previous),
          onRevert: () => void revertVerified(),
        }}
        focusTarget={() => null}
      />
    ) : null,
    valueMark: shownValue ? (
      <ChangedMark
        label="Value updated"
        id={valueId}
        revertRef={valueRevert}
        change={{
          saved: shownValue.previous ? formatDate(shownValue.previous) : "Date not recorded",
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
