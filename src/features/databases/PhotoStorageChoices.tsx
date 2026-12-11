import { ChoiceCards } from "../../components";
import type { FieldChange } from "../../components";
import { PHOTO_DETAILS, PHOTO_SIZES } from "./photoStorageOptions";
import type { PhotoSettings } from "./types";

/** The two questions on how a database stores photos (040 FR-003, FR-004), as
 * asked before the first photo and as Database settings shows them. */
export function PhotoStorageChoices({
  value,
  onChange,
  disabled,
  changes,
  markUnchosen,
}: {
  value: PhotoSettings;
  onChange: (value: PhotoSettings) => void;
  disabled?: boolean;
  changes?: Partial<Record<keyof PhotoSettings, FieldChange>>;
  /** Whether a question not yet answered is marked as such (040 FR-007). */
  markUnchosen?: boolean;
}) {
  const unchosen = markUnchosen ? "Not chosen yet" : undefined;
  return (
    <>
      <ChoiceCards<NonNullable<PhotoSettings["size"]>>
        label="Photo size"
        value={value.size ?? ""}
        onChange={(size) => onChange({ ...value, size })}
        disabled={disabled}
        change={changes?.size}
        unchosen={unchosen}
        options={PHOTO_SIZES}
      />
      <ChoiceCards<NonNullable<PhotoSettings["details"]>>
        label="Details saved inside photos"
        intro="A photo can record where it was taken, which often reveals your home, and also when and with which camera."
        value={value.details ?? ""}
        onChange={(details) => onChange({ ...value, details })}
        disabled={disabled}
        change={changes?.details}
        unchosen={unchosen}
        options={PHOTO_DETAILS}
      />
    </>
  );
}
