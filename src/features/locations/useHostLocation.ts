import { useContext } from "react";
import { CollectionContext, useStorageLocations } from "../app/collectionStore";
import type { RecordRef } from "../mounts/types";
import { NO_STORAGE_LOCATION } from "./types";

/** A mounted record is wherever its host is (029 FR-004), so a form shows the
 * host's location, read from the collection, while "Mounted on" is set. `null`
 * is a host with no location; `undefined` is a host the collection doesn't hold. */
export function useHostLocation(host: RecordRef | null): number | null | undefined {
  const collection = useContext(CollectionContext);
  if (!host) return undefined;
  const found =
    host.kind === "firearm"
      ? collection?.firearmsById?.get(host.id)
      : collection?.accessoriesById?.get(host.id);
  return found ? found.storageLocationId : undefined;
}

/** A location's name as a form and a revert say it. */
export function useLocationName(): (id: number | null) => string {
  const { locations } = useStorageLocations();
  return (id) =>
    id == null
      ? NO_STORAGE_LOCATION
      : (locations.find((l) => l.id === id)?.name ?? NO_STORAGE_LOCATION);
}
