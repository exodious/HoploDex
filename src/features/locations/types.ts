// Mirrors src-tauri/core/src/commands/storage_locations.rs and
// src-tauri/core/src/models/storage_location.rs
// (029 contracts/tauri-commands.md), camelCase over IPC.

import type { RecordRef } from "../mounts/types";

/** What the lists call records with no location (029 FR-001); no location may be named it. */
export const NO_STORAGE_LOCATION = "No storage location";

export interface StorageLocation {
  id: number;
  name: string;
  notes: string | null;
}

export interface StorageLocationInput {
  name: string;
  notes: string | null;
}

/** What is kept at a place: its active records and their value. */
export interface LocationTotals {
  firearmCount: number;
  accessoryCount: number;
  value: number;
}

export interface LocationSummary extends StorageLocation, LocationTotals {
  /** Disposed records still kept there; they are in no count or value. */
  disposedCount: number;
}

export interface ListStorageLocationsOutput {
  locations: LocationSummary[];
  /** Active records with no location. */
  unassigned: LocationTotals;
}

export interface RecordCounts {
  firearms: number;
  accessories: number;
}

export interface PolicyName {
  id: number;
  name: string;
}

export interface StorageLocationDeletionImpact {
  counts: RecordCounts;
  disposedCounts: RecordCounts;
  /** Policies limited to chosen locations that list it. */
  policies: PolicyName[];
  /** Those for which it is the only one listed: the delete is refused. */
  onlyLocationOf: PolicyName[];
}

/** A record's location before a move, for the Undo. */
export interface LocationChange {
  record: RecordRef;
  previous: number | null;
}

export interface MoveToStorageLocationOutput {
  changes: LocationChange[];
  /** The chosen records that moved. */
  movedCount: number;
  /** Records that went along because they are mounted below a moved one. */
  mountedCount: number;
  /** Chosen records left out because they are mounted on something not moving. */
  mountedLeftOut: number;
  disposedLeftOut: number;
}

/** A list page's choice in its Filter menu (029 FR-006). */
export type StorageLocationFilter = "any" | "none" | { at: number };
