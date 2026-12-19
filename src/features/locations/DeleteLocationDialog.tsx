import { useEffect, useState } from "react";
import { ChoiceCards, ConfirmDialog, Select, useShownOnceLoaded } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { useStorageLocations } from "../app/collectionStore";
import { useRecordFormOpen } from "../linked-copies/useRecordFormOpen";
import { describeCounts } from "../mounts/recordCounts";
import { useSessionScope } from "../session/sessionScope";
import { deleteStorageLocation, getStorageLocationDeletionImpact } from "./storageLocationService";
import type { StorageLocation, StorageLocationDeletionImpact } from "./types";
import "../firearms/forms.css";

export interface DeleteLocationDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  location: StorageLocation;
  /** After it is deleted. */
  onDeleted: () => void | Promise<void>;
}

type Choice = "move" | "none";

/** Deletes a storage location after asking where its records go: another
 * location, or none (029 FR-003). It is refused, naming the policy, while the
 * location is the only one a policy's unscheduled coverage is limited to. Built
 * on the shared `ConfirmDialog` (constitution III). */
export function DeleteLocationDialog(props: DeleteLocationDialogProps) {
  // Mounted only while open, so every opening loads a fresh impact.
  return props.open ? <DeleteBody {...props} /> : null;
}

function DeleteBody({ onOpenChange, location, onDeleted }: DeleteLocationDialogProps) {
  const scope = useSessionScope();
  useRecordFormOpen(scope);
  const { locations } = useStorageLocations();
  const [impact, setImpact] = useState<StorageLocationDeletionImpact | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [choice, setChoice] = useState<Choice | "">("");
  const [targetId, setTargetId] = useState("");
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    let canceled = false;
    getStorageLocationDeletionImpact(scope, location.id)
      .then((loaded) => !canceled && setImpact(loaded))
      .catch(
        (e) =>
          !canceled &&
          setLoadError(
            e instanceof CommandFailure ? e.message : "This storage location couldn't be checked.",
          ),
      );
    return () => {
      canceled = true;
    };
  }, [scope, location.id]);

  const shown = useShownOnceLoaded(true, impact != null || loadError != null);
  const others = locations.filter((l) => l.id !== location.id);
  const counts = impact?.counts ?? { firearms: 0, accessories: 0 };
  const disposed = impact?.disposedCounts ?? { firearms: 0, accessories: 0 };
  const kept = counts.firearms + counts.accessories + disposed.firearms + disposed.accessories;
  const blockedBy = impact?.onlyLocationOf ?? [];
  const blocked = blockedBy.length > 0;
  const ready =
    impact != null &&
    !blocked &&
    (kept === 0 || choice === "none" || (choice === "move" && targetId !== ""));

  async function confirm() {
    setFailure(null);
    try {
      await deleteStorageLocation(
        scope,
        location.id,
        kept > 0 && choice === "move" ? Number(targetId) : null,
      );
    } catch (e) {
      setFailure(e instanceof CommandFailure ? e.message : `${location.name} couldn't be deleted.`);
      throw e; // keeps the dialog open
    }
    await onDeleted();
  }

  const heldText = [
    counts.firearms + counts.accessories > 0 && describeCounts(counts),
    disposed.firearms + disposed.accessories > 0 && `${describeCounts(disposed)} you disposed of`,
  ]
    .filter(Boolean)
    .join(", and ");

  return (
    <ConfirmDialog
      open={shown}
      onOpenChange={onOpenChange}
      title={`Delete ${location.name}?`}
      description={
        kept > 0
          ? `${heldText.charAt(0).toUpperCase()}${heldText.slice(1)} ${kept === 1 ? "is" : "are"} kept here. Choose where ${kept === 1 ? "it goes" : "they go"}; none is deleted.`
          : "The storage location will be removed."
      }
      confirmLabel="Delete storage location"
      confirmDisabled={!ready}
      onConfirm={confirm}
    >
      <div className="hd-form-section">
        {(loadError || failure) && (
          <p className="hd-banner hd-banner--error" role="alert">
            {loadError ?? failure}
          </p>
        )}
        {!impact && !loadError && (
          <p className="hd-form-note">Checking what is kept at this storage location…</p>
        )}
        {blocked && (
          <p className="hd-banner" role="note">
            <span className="hd-banner__text">
              {blockedBy.map((p) => p.name).join(", ")}{" "}
              {blockedBy.length === 1 ? "applies" : "apply"} only at this storage location. Edit{" "}
              {blockedBy.length === 1 ? "that policy" : "those policies"} to choose another location
              or every location, then delete this one.
            </span>
          </p>
        )}
        {impact && !blocked && impact.policies.length > 0 && (
          <p className="hd-form-note">
            It is also taken off {impact.policies.map((p) => p.name).join(", ")}, which still{" "}
            {impact.policies.length === 1 ? "applies" : "apply"} at{" "}
            {impact.policies.length === 1 ? "its" : "their"} other locations.
          </p>
        )}
        {impact && !blocked && kept > 0 && (
          <>
            <ChoiceCards<Choice>
              label="Where should they go?"
              required
              value={choice}
              onChange={setChoice}
              minCardWidth={200}
              options={[
                ...(others.length > 0
                  ? [
                      {
                        value: "move" as const,
                        label: "Move to another location",
                        description: "Everything kept here goes there.",
                      },
                    ]
                  : []),
                {
                  value: "none" as const,
                  label: "Leave with no location",
                  description: "They show as having no storage location.",
                },
              ]}
            />
            {choice === "move" && (
              <Select
                label="Move to"
                required
                value={targetId || undefined}
                onValueChange={setTargetId}
                options={others.map((l) => ({ value: String(l.id), label: l.name }))}
              />
            )}
          </>
        )}
      </div>
    </ConfirmDialog>
  );
}
