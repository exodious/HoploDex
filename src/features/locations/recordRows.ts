import { firearmName } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { accessoryNameText, recordNameText } from "../mounts/recordNames";
import type { RecordRef } from "../mounts/types";
import type { MoveSubject } from "./moveCounts";

/** One active record, as a checklist row names it. */
export interface RecordRow {
  record: RecordRef;
  name: string;
  serialNumber: string | null;
  storageLocationId: number | null;
  /** The name of what it is mounted on directly, when it is mounted. */
  mountedOn: string | null;
}

/** Every active firearm and accessory the collection holds, firearms first. */
export function activeRecordRows(
  collection: Pick<CollectionState, "firearms" | "accessories">,
): RecordRow[] {
  return [
    ...collection.firearms
      .filter((f) => f.status === "active")
      .map((f) => ({
        record: { kind: "firearm" as const, id: f.id },
        name: firearmName(f),
        serialNumber: f.serialNumber,
        storageLocationId: f.storageLocationId,
        mountedOn: f.mountedOn ? recordNameText(f.mountedOn) : null,
      })),
    ...collection.accessories
      .filter((a) => a.status === "active")
      .map((a) => ({
        record: { kind: "accessory" as const, id: a.id },
        name: accessoryNameText(a.make, a.model, a.kindName),
        serialNumber: a.serialNumber,
        storageLocationId: a.storageLocationId,
        mountedOn: a.mountedOn ? recordNameText(a.mountedOn) : null,
      })),
  ];
}

/** What a move needs to know of a record, from the store. */
export function moveSubjectFrom(
  collection: Pick<CollectionState, "firearmsById" | "accessoriesById">,
): (record: RecordRef) => MoveSubject | undefined {
  return (record) => {
    const found =
      record.kind === "firearm"
        ? collection.firearmsById.get(record.id)
        : collection.accessoriesById.get(record.id);
    return (
      found && { disposed: found.status === "disposed", host: found.mountedOn?.record ?? null }
    );
  };
}
