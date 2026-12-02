// Typed wrappers over `invoke` for storage locations (029 contracts/tauri-commands.md).

import type { RecordRef } from "../mounts/types";
import type { SessionScope } from "../session/sessionScope";
import type {
  ListStorageLocationsOutput,
  LocationChange,
  MoveToStorageLocationOutput,
  StorageLocation,
  StorageLocationDeletionImpact,
  StorageLocationInput,
} from "./types";

export function listStorageLocations(scope: SessionScope): Promise<ListStorageLocationsOutput> {
  return scope.invoke<ListStorageLocationsOutput>("list_storage_locations");
}

export function createStorageLocation(
  scope: SessionScope,
  input: StorageLocationInput,
): Promise<StorageLocation> {
  return scope.invoke<StorageLocation>("create_storage_location", { input });
}

export function updateStorageLocation(
  scope: SessionScope,
  id: number,
  input: StorageLocationInput,
): Promise<StorageLocation> {
  return scope.invoke<StorageLocation>("update_storage_location", { id, input });
}

export function getStorageLocationDeletionImpact(
  scope: SessionScope,
  id: number,
): Promise<StorageLocationDeletionImpact> {
  return scope.invoke<StorageLocationDeletionImpact>("get_storage_location_deletion_impact", {
    id,
  });
}

/** Moves its records to `moveRecordsTo` (or to none), then deletes it. */
export function deleteStorageLocation(
  scope: SessionScope,
  id: number,
  moveRecordsTo: number | null,
): Promise<{ movedCount: number }> {
  return scope.invoke<{ movedCount: number }>("delete_storage_location", { id, moveRecordsTo });
}

/** 029 FR-005: the records, and what is mounted below them, go to the location. */
export function moveToStorageLocation(
  scope: SessionScope,
  records: RecordRef[],
  storageLocationId: number | null,
): Promise<MoveToStorageLocationOutput> {
  return scope.invoke<MoveToStorageLocationOutput>("move_to_storage_location", {
    input: { records, storageLocationId },
  });
}

/** 029 FR-005's Undo: the locations `moveToStorageLocation` returned. */
export function restoreStorageLocations(
  scope: SessionScope,
  changes: LocationChange[],
): Promise<{ restoredCount: number }> {
  return scope.invoke<{ restoredCount: number }>("restore_storage_locations", {
    input: { changes },
  });
}
