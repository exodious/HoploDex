import { useState } from "react";
import type { FormEvent } from "react";
import { Button, Dialog } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { PhotoStorageChoices } from "../databases/PhotoStorageChoices";
import type { PhotoSettings } from "../databases/types";

/** What `PHOTO_STORAGE_UNDECIDED` carries: the answers saved so far, and
 * whether the database has photos. */
export interface PhotoStorageRefusal extends PhotoSettings {
  hasPhotos: boolean;
}

/** Asked before the first photo of a database whose answers aren't both set
 * (040 FR-001 to FR-006). Cancel saves nothing. */
export function PhotoStorageQuestion({
  refusal,
  onSave,
  onCancel,
}: {
  refusal: PhotoStorageRefusal;
  onSave: (settings: PhotoSettings) => Promise<void>;
  onCancel: () => void;
}) {
  const [photos, setPhotos] = useState<PhotoSettings>({
    size: refusal.size,
    details: refusal.details,
  });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!photos.size || !photos.details) return;
    setSaving(true);
    setError(null);
    try {
      await onSave(photos);
    } catch (e) {
      setError(e instanceof CommandFailure ? e.message : "The choice couldn't be saved.");
      setSaving(false);
    }
  }

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onCancel()}
      title="How should this database store photos?"
      description={`This applies to every photo you add from now on.${
        refusal.hasPhotos ? " Photos already in this database are not changed." : ""
      }`}
      dismissible={!saving}
      bare
    >
      <form className="hd-dialog__form" onSubmit={(event) => void submit(event)}>
        <div className="hd-dialog__body hd-form-section">
          {error && (
            <p className="hd-banner hd-banner--error" role="alert">
              {error}
            </p>
          )}
          <PhotoStorageChoices value={photos} onChange={setPhotos} disabled={saving} />
          <p className="hd-field__hint">
            You can change both later in Database settings. Your own files aren’t changed.
          </p>
        </div>
        <footer className="hd-dialog__footer">
          <Button variant="secondary" onClick={onCancel} disabled={saving}>
            Cancel
          </Button>
          <Button
            type="submit"
            variant="primary"
            pending={saving}
            disabled={!photos.size || !photos.details}
          >
            Add photo
          </Button>
        </footer>
      </form>
    </Dialog>
  );
}
