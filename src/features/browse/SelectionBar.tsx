import { useEffect, useRef, useState } from "react";
import { Button, ConfirmDialog, useToast } from "../../components";
import { placeFocus } from "../../components/placeFocus";
import { CommandFailure } from "../../services/tauriClient";
import type { BulkEditOutput, FieldKey } from "../bulkEdit/types";
import type { RecordRef } from "../mounts/types";
import { MoveToLocationDialog } from "../locations/MoveToLocationDialog";
import {
  moveToStorageLocation,
  restoreStorageLocations,
} from "../locations/storageLocationService";
import { movedText } from "../locations/words";
import { useStorageLocations } from "../app/collectionStore";
import { markVerified, restoreVerified } from "../review/reviewService";
import { useSessionScope } from "../session/sessionScope";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { BulkEditDialog } from "../bulkEdit/BulkEditDialog";
import { restoreBulkEdit } from "../bulkEdit/bulkEditService";
import { changedText } from "../bulkEdit/words";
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
  /** Puts back what the action changed; none once undone. */
  undo: (() => Promise<unknown>) | null;
  /** What to say when it can't be put back. */
  undoFailure: string;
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
  const { locations } = useStorageLocations();
  const [confirming, setConfirming] = useState<number | null>(null);
  useRecordFormOpen(scope, confirming !== null);
  const [moving, setMoving] = useState(false);
  const [editing, setEditing] = useState(false);
  const [result, setResult] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);
  // What a dialog works on, held while it is open: applying clears the selection before the list reloads.
  const [held, setHeld] = useState<RecordRef[]>([]);
  const undoRef = useRef<HTMLButtonElement>(null);
  const statusRef = useRef<HTMLParagraphElement>(null);
  const count = selection.selected.size;
  const chosen = selectedRecords(listed, selection.selected);
  const active = chosen.filter((record) => !isDisposed(record));

  // A new selection replaces the last result and its Undo.
  useEffect(() => {
    if (count > 0) setResult(null);
  }, [count]);

  /** The action is done by now; a failed reload mustn't say it wasn't. */
  async function reload() {
    try {
      await onChanged();
    } catch {
      notify("The list couldn't be refreshed. Reopen this page to see the changes.", "error");
    }
  }

  async function mark() {
    setBusy(true);
    try {
      const out = await markVerified(scope, chosen);
      selection.clear();
      setResult({
        text: markedText(out),
        undo: () => restoreVerified(scope, out.changes),
        undoFailure: "The dates couldn't be put back.",
      });
      await reload();
    } catch (e) {
      notify(
        e instanceof CommandFailure ? e.message : "The records couldn't be marked verified.",
        "error",
      );
    } finally {
      setBusy(false);
    }
  }

  /** 029 FR-005: the chosen records, and what is mounted on them, to a location. */
  async function move(storageLocationId: number | null) {
    setBusy(true);
    try {
      const out = await moveToStorageLocation(scope, chosen, storageLocationId);
      const place =
        locations.find((l) => l.id === storageLocationId)?.name ?? "no storage location";
      selection.clear();
      setResult({
        text: movedText(out, place),
        undo: () => restoreStorageLocations(scope, out.changes),
        undoFailure: "The records couldn't be put back.",
      });
      await reload();
      // Close only once Undo is enabled, so the dialog can hand focus to it (#315).
      setBusy(false);
      setMoving(false);
    } catch (e) {
      notify(e instanceof CommandFailure ? e.message : "The records couldn't be moved.", "error");
    } finally {
      setBusy(false);
    }
  }

  /** 035 FR-009: the dialog applied the edit; it closes once Undo is enabled (#315). */
  async function edited(out: BulkEditOutput, fields: FieldKey[]) {
    selection.clear();
    setResult({
      text: changedText(fields, out),
      undo: () => restoreBulkEdit(scope, out.changes),
      undoFailure: "The records couldn't be put back.",
    });
    await reload();
    setEditing(false);
  }

  async function undo(result: Result) {
    setBusy(true);
    try {
      await result.undo?.();
      setResult({ text: "Undone.", undo: null, undoFailure: "" });
      await reload();
      // Undo is gone now; the result text stays on the page (#315).
      placeFocus(statusRef.current);
    } catch (e) {
      notify(e instanceof CommandFailure ? e.message : result.undoFailure, "error");
    } finally {
      setBusy(false);
    }
  }

  // Marking or moving clears the selection, so the button that opened the dialog is gone (#315).
  const toUndo = () => undoRef.current;

  const shown = count > 0 || result !== null;
  return (
    <section
      className={shown ? "hd-selection-bar" : "hd-sr-only"}
      aria-label={shown ? "Selection" : undefined}
    >
      <p
        ref={statusRef}
        tabIndex={-1}
        className="hd-selection-bar__text"
        role="status"
        aria-live="polite"
      >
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
          <Button
            size="sm"
            variant="secondary"
            icon="folder"
            disabled={busy || active.length === 0}
            title={active.length === 0 ? "Only disposed records are selected" : undefined}
            onClick={() => {
              setHeld(chosen);
              setMoving(true);
            }}
          >
            Move to location…
          </Button>
          <Button
            size="sm"
            variant="secondary"
            icon="pencil"
            disabled={busy || active.length === 0}
            title={active.length === 0 ? "Only disposed records are selected" : undefined}
            onClick={() => {
              setHeld(chosen);
              setEditing(true);
            }}
          >
            Edit…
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
        result?.undo && (
          <Button
            ref={undoRef}
            size="sm"
            variant="secondary"
            icon="revert"
            disabled={busy}
            onClick={() => void undo(result)}
          >
            Undo
          </Button>
        )
      )}
      <MoveToLocationDialog
        open={moving}
        onOpenChange={(open) => !open && setMoving(false)}
        chosen={held}
        onMove={move}
        returnFocusTo={toUndo}
      />
      <BulkEditDialog
        open={editing}
        onOpenChange={(open) => !open && setEditing(false)}
        chosen={held}
        onApplied={edited}
        returnFocusTo={toUndo}
      />
      {shown && (
        <ConfirmDialog
          open={confirming !== null}
          onOpenChange={(open) => !open && setConfirming(null)}
          title={`Mark ${records(confirming ?? 0)} verified today?`}
          description="Their Last verified becomes today, and so does that of anything mounted on them. You can undo this right after."
          confirmLabel="Mark verified"
          destructive={false}
          onConfirm={mark}
          returnFocusTo={toUndo}
        />
      )}
    </section>
  );
}
