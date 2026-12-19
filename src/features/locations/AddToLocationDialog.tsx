import { useMemo, useState } from "react";
import type { FormEvent } from "react";
import { Button, Checkbox, Dialog, TextField, useToast } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { useCollection } from "../app/collectionStore";
import { selectionKey } from "../browse/selection";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { useSessionScope } from "../session/sessionScope";
import { moveToStorageLocation } from "./storageLocationService";
import { movedText } from "./words";
import { activeRecordRows } from "./recordRows";
import type { StorageLocation } from "./types";
import "../firearms/forms.css";
import "./locations.css";

/** At most this many rows are drawn; a search narrows to the rest (029 FR-005). */
export const MAX_ROWS = 200;

export interface AddToLocationDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  location: StorageLocation;
}

/** "Add firearms and accessories…": a searchable checklist of active records
 * that moves the chosen ones to the location (029 FR-005). Records already
 * there, and mounted ones, which go where what they are mounted on goes, are
 * shown but can't be chosen. */
export function AddToLocationDialog({ open, onOpenChange, location }: AddToLocationDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Add firearms and accessories to ${location.name}`}
      description="Choose what is kept here. Anything mounted on a record you choose goes with it."
      bare
    >
      <AddForm location={location} onDone={() => onOpenChange(false)} />
    </Dialog>
  );
}

function AddForm({ location, onDone }: { location: StorageLocation; onDone: () => void }) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const notify = useToast();
  const collection = useCollection();
  const [search, setSearch] = useState("");
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const rows = useMemo(() => activeRecordRows(collection), [collection]);
  const query = search.trim().toLowerCase();
  const found = rows.filter(
    (row) =>
      query === "" ||
      row.name.toLowerCase().includes(query) ||
      (row.serialNumber ?? "").toLowerCase().includes(query),
  );
  // Records with no storage location first, so the 200 drawn are the ones most
  // likely to be wanted (029 FR-005); the rest keep their order.
  const matching = [
    ...found.filter((row) => row.storageLocationId === null),
    ...found.filter((row) => row.storageLocationId !== null),
  ];
  const shown = matching.slice(0, MAX_ROWS);
  const hint = (row: (typeof rows)[number]): string | undefined =>
    row.storageLocationId === location.id
      ? "Already here"
      : row.mountedOn
        ? `Mounted on ${row.mountedOn}`
        : undefined;
  const choosable = shown.filter((row) => hint(row) === undefined);
  const allShownChosen =
    choosable.length > 0 && choosable.every((row) => chosen.has(selectionKey(row.record)));

  function toggle(key: string, on: boolean) {
    setChosen((prev) => {
      const next = new Set(prev);
      if (on) next.add(key);
      else next.delete(key);
      return next;
    });
  }

  function toggleAllShown(on: boolean) {
    setChosen((prev) => {
      const next = new Set(prev);
      for (const row of choosable) {
        if (on) next.add(selectionKey(row.record));
        else next.delete(selectionKey(row.record));
      }
      return next;
    });
  }

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    if (chosen.size === 0 || busy) return;
    setBusy(true);
    setError(null);
    try {
      const out = await moveToStorageLocation(
        scope,
        rows.filter((row) => chosen.has(selectionKey(row.record))).map((row) => row.record),
        location.id,
      );
      await collection.refresh();
      notify(movedText(out, location.name));
      onDone();
    } catch (e) {
      setError(e instanceof CommandFailure ? e.message : "The records couldn't be moved.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {error && (
          <p className="hd-banner hd-banner--error" role="alert">
            {error}
          </p>
        )}
        <TextField
          label="Search"
          type="search"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder="Make, model or serial number"
          autoComplete="off"
        />
        {rows.length === 0 ? (
          <p className="hd-form-note">There are no firearms or accessories to add yet.</p>
        ) : shown.length === 0 ? (
          <p className="hd-form-note">Nothing matches “{search.trim()}”.</p>
        ) : (
          <>
            <Checkbox
              label="Select all shown"
              checked={allShownChosen}
              disabled={choosable.length === 0}
              onCheckedChange={toggleAllShown}
            />
            <ul className="hd-checklist" aria-label="Firearms and accessories">
              {shown.map((row) => {
                const key = selectionKey(row.record);
                const note = hint(row);
                return (
                  <li key={key}>
                    <Checkbox
                      label={row.name}
                      hint={
                        [row.serialNumber && `Serial ${row.serialNumber}`, note]
                          .filter(Boolean)
                          .join(" · ") || undefined
                      }
                      checked={note === undefined && chosen.has(key)}
                      disabled={note !== undefined}
                      onCheckedChange={(on) => toggle(key, on)}
                    />
                  </li>
                );
              })}
            </ul>
            {matching.length > shown.length && (
              <p className="hd-form-note">
                Showing the first {MAX_ROWS} of {matching.length}. Search to find the rest.
              </p>
            )}
          </>
        )}
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={onDone}>
          Cancel
        </Button>
        <Button variant="primary" type="submit" disabled={chosen.size === 0 || busy}>
          {chosen.size === 0
            ? "Move here"
            : `Move ${chosen.size} ${chosen.size === 1 ? "item" : "items"} to ${location.name}`}
        </Button>
      </footer>
    </form>
  );
}
