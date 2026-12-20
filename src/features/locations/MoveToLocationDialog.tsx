import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog } from "../../components";
import { useCollection } from "../app/collectionStore";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { useSessionScope } from "../session/sessionScope";
import type { RecordRef } from "../mounts/types";
import { countMove } from "./moveCounts";
import { LocationSelect } from "./LocationSelect";
import { moveSubjectFrom } from "./recordRows";
import "../firearms/forms.css";

export interface MoveToLocationDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The selected records. */
  chosen: readonly RecordRef[];
  /** Runs the move to the chosen place; the dialog closes when it settles. */
  onMove: (storageLocationId: number | null) => Promise<void>;
  /** Where focus goes once it closes, when the opening button is gone (#315). */
  returnFocusTo?: () => HTMLElement | null | undefined;
}

/** "Move to location…" from the selection bar (029 FR-005): a location, and
 * how many records will move and how many are left out, since a disposed
 * record can't be moved and a mounted one goes where what it is mounted on
 * goes. */
export function MoveToLocationDialog({
  open,
  onOpenChange,
  chosen,
  onMove,
  returnFocusTo,
}: MoveToLocationDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title="Move to a storage location"
      description="Anything mounted on a record you move goes with it. You can undo this right after."
      bare
      returnFocusTo={returnFocusTo}
    >
      <MoveForm chosen={chosen} onMove={onMove} onCancel={() => onOpenChange(false)} />
    </Dialog>
  );
}

function MoveForm({
  chosen,
  onMove,
  onCancel,
}: Pick<MoveToLocationDialogProps, "chosen" | "onMove"> & { onCancel: () => void }) {
  useRecordFormOpen(useSessionScope());
  const collection = useCollection();
  const [place, setPlace] = useState<number | null | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  const counts = countMove(chosen, moveSubjectFrom(collection));

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (place === undefined || busy || counts.moving === 0) return;
    setBusy(true);
    try {
      await onMove(place);
    } finally {
      setBusy(false);
    }
  }

  const left = [
    counts.disposedLeftOut > 0 && `${counts.disposedLeftOut} disposed`,
    counts.mountedLeftOut > 0 &&
      `${counts.mountedLeftOut} mounted on something that isn't being moved`,
  ].filter(Boolean);

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        <LocationSelect
          label="Move to"
          required
          value={place}
          onChange={setPlace}
          placeholder="Choose a location…"
        />
        <p className="hd-form-note" role="status">
          {counts.moving === 0
            ? "None of the selected records can be moved."
            : `${counts.moving} selected ${counts.moving === 1 ? "record moves" : "records move"}.`}
          {left.length > 0 && ` Left out: ${left.join(" and ")}.`}
        </p>
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          variant="primary"
          type="submit"
          disabled={place === undefined || busy || counts.moving === 0}
        >
          Move
        </Button>
      </footer>
    </form>
  );
}
