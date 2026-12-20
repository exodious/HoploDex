import { useContext, useRef, useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog, TextArea, TextField, useCloseGuard } from "../../components";
import { MAX_LONG_TEXT_CHARS, MAX_SHORT_TEXT_CHARS } from "../../lib/textLimits";
import { CommandFailure } from "../../services/tauriClient";
import { CollectionContext } from "../app/collectionStore";
import { useSessionScope } from "../session/sessionScope";
import { createStorageLocation, updateStorageLocation } from "./storageLocationService";
import type { StorageLocation } from "./types";
import "../firearms/forms.css";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";

export interface LocationFormDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The location being edited; none adds one. */
  location?: StorageLocation;
  /** After it is saved and the collection refreshed. */
  onSaved?: (location: StorageLocation) => void;
}

/** Adds or edits a storage location: a name and notes (029 FR-001). It keeps
 * no draft through a lock, since it is two short fields (029 research.md §7),
 * but asks before discarding typed input. It is opened from forms and from
 * the policy form, so it stops its own submit reaching the form beneath it. */
export function LocationFormDialog({
  open,
  onOpenChange,
  location,
  onSaved,
}: LocationFormDialogProps) {
  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      title={location ? "Edit storage location" : "Add storage location"}
      description="A place where firearms and accessories are kept. Unscheduled insurance coverage can apply to chosen locations."
      bare
    >
      <LocationForm
        location={location}
        onSaved={(saved) => {
          onOpenChange(false);
          onSaved?.(saved);
        }}
        onCancel={() => onOpenChange(false)}
      />
    </Dialog>
  );
}

function LocationForm({
  location,
  onSaved,
  onCancel,
}: {
  location?: StorageLocation;
  onSaved: (location: StorageLocation) => void;
  onCancel: () => void;
}) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const collection = useContext(CollectionContext);
  const [name, setName] = useState(location?.name ?? "");
  const [notes, setNotes] = useState(location?.notes ?? "");
  const [submitted, setSubmitted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [serverError, setServerError] = useState<string | null>(null);
  const nameRef = useRef<HTMLInputElement>(null);

  const isDirty = name !== (location?.name ?? "") || notes !== (location?.notes ?? "");
  const requestClose = useCloseGuard(isDirty, onCancel);

  const nameError =
    fieldErrors.name ??
    (!submitted
      ? undefined
      : name.trim() === ""
        ? "Name is required."
        : name.trim().length > MAX_SHORT_TEXT_CHARS
          ? `Name can be at most ${MAX_SHORT_TEXT_CHARS} characters.`
          : undefined);
  const notesError =
    fieldErrors.notes ??
    (notes.trim().length > MAX_LONG_TEXT_CHARS
      ? `Notes can be at most ${MAX_LONG_TEXT_CHARS.toLocaleString("en-US")} characters.`
      : undefined);

  async function handleSubmit(event: FormEvent) {
    event.preventDefault();
    // The dialog can open from inside another form: its submit is not that form's.
    event.stopPropagation();
    setSubmitted(true);
    setFieldErrors({});
    setServerError(null);
    if (name.trim() === "" || nameError || notesError) {
      if (name.trim() === "" || nameError) nameRef.current?.focus();
      return;
    }
    setSubmitting(true);
    try {
      const input = { name, notes: notes.trim() === "" ? null : notes };
      const saved = location
        ? await updateStorageLocation(scope, location.id, input)
        : await createStorageLocation(scope, input);
      await collection?.refresh();
      onSaved(saved);
    } catch (e) {
      if (e instanceof CommandFailure && e.fieldErrors) {
        setFieldErrors(e.fieldErrors);
        if (e.fieldErrors.name) nameRef.current?.focus();
      } else {
        setServerError(
          e instanceof CommandFailure ? e.message : "The storage location couldn't be saved.",
        );
      }
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <form className="hd-dialog__form" onSubmit={handleSubmit} noValidate>
      <div className="hd-dialog__body hd-form-section">
        {serverError && (
          <p className="hd-banner hd-banner--error" role="alert">
            {serverError}
          </p>
        )}
        <TextField
          ref={nameRef}
          label="Name"
          required
          value={name}
          onChange={(event) => setName(event.target.value)}
          error={nameError}
          autoComplete="off"
          autoFocus
        />
        <TextArea
          label="Notes"
          value={notes}
          onChange={(event) => setNotes(event.target.value)}
          error={notesError}
          limit={MAX_LONG_TEXT_CHARS}
          hint="An address, which room, how it is secured."
        />
      </div>
      <footer className="hd-dialog__footer">
        <Button variant="secondary" onClick={requestClose}>
          Cancel
        </Button>
        <Button variant="primary" type="submit" disabled={submitting}>
          {location ? "Save changes" : "Add storage location"}
        </Button>
      </footer>
    </form>
  );
}
