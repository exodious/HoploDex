import { useEffect, useState } from "react";
import { Select } from "../../components";
import type { SelectProps } from "../../components";
import { useStorageLocations } from "../app/collectionStore";
import { LocationFormDialog } from "./LocationFormDialog";
import type { KeptLocationText } from "./LocationFormDialog";
import { NO_STORAGE_LOCATION } from "./types";

const NONE = "none";
const NEW = "new";

export type LocationSelectProps = Omit<
  SelectProps,
  "value" | "onValueChange" | "options" | "label"
> & {
  label?: string;
  /** The chosen location's id; `null` is no location, and `undefined` nothing
   * chosen yet, which shows the placeholder. */
  value: number | null | undefined;
  onChange: (id: number | null) => void;
  /** Left out of the choices, such as a location being deleted. */
  except?: number;
  /** Offer "New storage location…" (029 FR-002). On by default. */
  canAdd?: boolean;
  /** Set by a form that keeps what is typed in the new location dialog (#491). */
  newLocation?: KeptLocationText;
};

/** One storage location, or none, chosen from a list that can add a new one
 * (029 FR-002). The same control on the record forms, the location filter
 * dialogs and the delete dialog, so each says "No storage location" alike. */
export function LocationSelect({
  value,
  onChange,
  except,
  canAdd = true,
  label = "Storage location",
  newLocation,
  ...props
}: LocationSelectProps) {
  const { locations } = useStorageLocations();
  const [adding, setAdding] = useState(false);
  // A resumed form reopens the dialog on top of itself. After the mount, so that
  // the dialog beneath has taken its focus first.
  useEffect(() => {
    if (newLocation && (newLocation.name || newLocation.notes)) setAdding(true);
    // Only as the form opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const options = [
    { value: NONE, label: NO_STORAGE_LOCATION },
    ...locations
      .filter((location) => location.id !== except)
      .map((location) => ({ value: String(location.id), label: location.name })),
    ...(canAdd ? [{ value: NEW, label: "New storage location…" }] : []),
  ];
  return (
    <>
      <Select
        {...props}
        label={label}
        // "" is nothing chosen (the placeholder), and keeps the control controlled.
        value={value === undefined ? "" : value === null ? NONE : String(value)}
        onValueChange={(next) => {
          // In a form, Radix reports "" when the chosen option joins the list in
          // the same update (#491); nothing here chooses "".
          if (next === "") return;
          if (next === NEW) setAdding(true);
          else onChange(next === NONE ? null : Number(next));
        }}
        options={options}
      />
      {canAdd && (
        <LocationFormDialog
          open={adding}
          onOpenChange={setAdding}
          kept={newLocation}
          onSaved={(saved) => onChange(saved.id)}
        />
      )}
    </>
  );
}
