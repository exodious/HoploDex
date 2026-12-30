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
import { resumedValues, useDirtyForm, useResumedDraftTaken } from "../session/usePendingDraft";
import type { DraftTarget } from "../session/usePendingDraft";

/** The version of this form's kept drafts (003 research.md §16). Raise it when
 * its values change shape, so older drafts are only discarded. */
export const FORM_VERSION = 1;

/** The most characters a kept draft's label may have (003 data-model.md). */
const MAX_LABEL_CHARS = 200;

function editLabel(name: string): string {
  const suffix = " (edit)";
  const chars = [...name];
  const room = MAX_LABEL_CHARS - suffix.length;
  return (chars.length > room ? `${chars.slice(0, room - 1).join("")}…` : name) + suffix;
}

/** What is typed in the dialog when it is opened on top of a form: that form
 * keeps it in its own draft (#491). */
export interface KeptLocationText {
  name: string;
  notes: string;
  onChange: (name: string, notes: string) => void;
}

export interface LocationFormDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The location being edited; none adds one. */
  location?: StorageLocation;
  /** After it is saved and the collection refreshed. */
  onSaved?: (location: StorageLocation) => void;
  /** Set by a form the dialog opens on top of. */
  kept?: KeptLocationText;
}

/** Adds or edits a storage location: a name and notes (029 FR-001). What is
 * typed is kept through a lock (#491): as its own draft, or in the draft of the
 * form beneath (`kept`). It asks before discarding typed input. It is opened
 * from forms and from the policy form, so it stops its own submit reaching the
 * form beneath it. */
export function LocationFormDialog({
  open,
  onOpenChange,
  location,
  onSaved,
  kept,
}: LocationFormDialogProps) {
  // Closed, whether saved or discarded: nothing typed is left to keep.
  const change = (next: boolean) => {
    if (!next) kept?.onChange("", "");
    onOpenChange(next);
  };
  return (
    <Dialog
      open={open}
      onOpenChange={change}
      title={location ? "Edit storage location" : "Add storage location"}
      description="A place where firearms and accessories are kept. Unscheduled insurance coverage can apply to chosen locations."
      bare
    >
      <LocationForm
        location={location}
        kept={kept}
        onSaved={(saved) => {
          change(false);
          onSaved?.(saved);
        }}
        onCancel={() => change(false)}
      />
    </Dialog>
  );
}

function LocationForm({
  location,
  kept,
  onSaved,
  onCancel,
}: {
  location?: StorageLocation;
  kept?: KeptLocationText;
  onSaved: (location: StorageLocation) => void;
  onCancel: () => void;
}) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const collection = useContext(CollectionContext);
  const target: DraftTarget = {
    formVersion: FORM_VERSION,
    kind: "location",
    mode: location ? "edit" : "add",
    targetId: location?.id ?? null,
  };
  // Pending changes the user resumed start as unsaved input (003 FR-039).
  const [initial] = useState(() => {
    const saved = { name: location?.name ?? "", notes: location?.notes ?? "" };
    if (kept) return { name: kept.name, notes: kept.notes };
    return resumedValues(scope, target, saved);
  });
  useResumedDraftTaken(target);
  const [name, setName] = useState(initial.name);
  const [notes, setNotes] = useState(initial.notes);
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

  // Closing or quitting asks about unsaved input first (003 FR-010), and a
  // lock keeps it (003 FR-039).
  useDirtyForm({
    label: location ? editLabel(location.name) : "New storage location",
    isDirty,
    submit: save,
    draft: { ...target, values: { name, notes } },
    onTop: kept != null,
  });

  function handleSubmit(event: FormEvent) {
    event.preventDefault();
    // The dialog can open from inside another form: its submit is not that form's.
    event.stopPropagation();
    void save();
  }

  /** Validates and saves; resolves whether it was saved. */
  async function save(): Promise<boolean> {
    setSubmitted(true);
    setFieldErrors({});
    setServerError(null);
    // Read from the values: at a submit from the close question, `nameError`
    // doesn't yet show what was never submitted.
    const nameRefused =
      name.trim() === "" || name.trim().length > MAX_SHORT_TEXT_CHARS || Boolean(nameError);
    if (nameRefused || notesError) {
      if (nameRefused) nameRef.current?.focus();
      return false;
    }
    setSubmitting(true);
    try {
      const input = { name, notes: notes.trim() === "" ? null : notes };
      const saved = location
        ? await updateStorageLocation(scope, location.id, input)
        : await createStorageLocation(scope, input);
      await collection?.refresh();
      onSaved(saved);
      return true;
    } catch (e) {
      if (e instanceof CommandFailure && e.fieldErrors) {
        setFieldErrors(e.fieldErrors);
        if (e.fieldErrors.name) nameRef.current?.focus();
      } else {
        setServerError(
          e instanceof CommandFailure ? e.message : "The storage location couldn't be saved.",
        );
      }
      return false;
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
          onChange={(event) => {
            setName(event.target.value);
            kept?.onChange(event.target.value, notes);
          }}
          error={nameError}
          autoComplete="off"
          autoFocus
        />
        <TextArea
          label="Notes"
          value={notes}
          onChange={(event) => {
            setNotes(event.target.value);
            kept?.onChange(name, event.target.value);
          }}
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
