import { useEffect, useState } from "react";
import { Button, ConfirmDialog, useToast } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import type { RecordRef } from "../mounts/types";
import { markVerified, restoreVerified } from "../review/reviewService";
import type { VerifiedChange } from "../review/types";
import { useSessionScope } from "../session/sessionScope";
import { markedText } from "./reviewWords";
import { selectedRecords, type Selection } from "./selection";

export interface SelectionBarProps {
  selection: Selection;
  /** Every record the list holds, in its order. */
  listed: readonly RecordRef[];
  /** Whether a record is disposed, which Mark verified leaves out. */
  isDisposed: (record: RecordRef) => boolean;
  /** Reloads the list after the dates changed. */
  onChanged: () => Promise<void> | void;
}

interface Result {
  text: string;
  /** What Undo puts back; none once undone. */
  changes: VerifiedChange[] | null;
}

function records(n: number): string {
  return `${n} ${n === 1 ? "record" : "records"}`;
}

/** The bar over a list while records are selected; its status region stays
 * mounted without them, so its first text is announced (023 FR-007; 023
 * contracts/ui-review-dates.md §4): how many, Mark verified after a
 * confirmation (a bulk edit, constitution III), Select all and Clear
 * selection, then the result with Undo. Later bulk actions join its buttons. */
export function SelectionBar({ selection, listed, isDisposed, onChanged }: SelectionBarProps) {
  const scope = useSessionScope();
  const notify = useToast();
  const [confirming, setConfirming] = useState<number | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  const count = selection.selected.size;
  const chosen = selectedRecords(listed, selection.selected);
  const active = chosen.filter((record) => !isDisposed(record));

  // A new selection replaces the last result and its Undo.
  useEffect(() => {
    if (count > 0) setResult(null);
  }, [count]);

  async function mark() {
    setBusy(true);
    try {
      const out = await markVerified(scope, chosen);
      selection.clear();
      setResult({ text: markedText(out), changes: out.changes });
      await onChanged();
    } catch (e) {
      notify(
        e instanceof CommandFailure ? e.message : "The records couldn't be marked verified.",
        "error",
      );
    } finally {
      setBusy(false);
    }
  }

  async function undo(changes: VerifiedChange[]) {
    setBusy(true);
    try {
      await restoreVerified(scope, changes);
      setResult({ text: "Undone.", changes: null });
      await onChanged();
    } catch (e) {
      notify(e instanceof CommandFailure ? e.message : "The dates couldn't be put back.", "error");
    } finally {
      setBusy(false);
    }
  }

  const shown = count > 0 || result !== null;
  return (
    <section
      className={shown ? "hd-selection-bar" : "hd-sr-only"}
      aria-label={shown ? "Selection" : undefined}
    >
      <p className="hd-selection-bar__text" role="status" aria-live="polite">
        {count > 0 ? (
          <>
            <strong className="hd-num">{count}</strong> selected
          </>
        ) : (
          result?.text
        )}
      </p>
      {count > 0 ? (
        <>
          <Button
            size="sm"
            variant="primary"
            icon="check"
            disabled={busy || active.length === 0}
            title={active.length === 0 ? "Only disposed records are selected" : undefined}
            onClick={() => setConfirming(active.length)}
          >
            Mark verified
          </Button>
          {count < listed.length && (
            <Button size="sm" variant="secondary" onClick={selection.selectAll}>
              Select all {listed.length}
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={selection.clear}>
            Clear selection
          </Button>
        </>
      ) : (
        result?.changes && (
          <Button
            size="sm"
            variant="secondary"
            icon="revert"
            disabled={busy}
            onClick={() => void undo(result.changes!)}
          >
            Undo
          </Button>
        )
      )}
      {shown && (
        <ConfirmDialog
          open={confirming !== null}
          onOpenChange={(open) => !open && setConfirming(null)}
          title={`Mark ${records(confirming ?? 0)} verified today?`}
          description="Their Last verified becomes today, and so does that of anything mounted on them. You can undo this right after."
          confirmLabel="Mark verified"
          destructive={false}
          onConfirm={mark}
        />
      )}
    </section>
  );
}
