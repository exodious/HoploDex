// Mirrors "Accessories (new)" in specs/006-accessory-links/contracts/tauri-commands.md
// (camelCase over IPC); screens: 006 contracts/ui-accessories.md.

import type {
  DocumentFilter,
  InsuranceWarning,
  ListSort,
  PhotoFilter,
  ReviewFilter,
} from "../browse/types";
import type { StorageLocationFilter } from "../locations/types";
import type { AcquisitionType, DispositionHistoryEntry, DispositionType } from "../firearms/types";
import type { MountDetail, RecordLabel, RecordRef } from "../mounts/types";
import type { RecordCounts } from "../mounts/recordCounts";
import type { ReviewPeriods } from "../review/types";

export type AccessoryKind = {
  id: number;
  name: string;
  genericThumbnailKey: string;
  sortOrder: number;
  /** false: still shown on records that hold it, not offered for new choices. */
  offered: boolean;
};

export type AccessoryInput = {
  /** Required; any kind that exists. */
  accessoryKindId: number;
  /** Required, as a firearm's (006 FR-001); 004 entry rules. */
  make: string;
  model: string;
  /** Free text; no uniqueness (006 FR-004). */
  serialNumber: string | null;
  /** 004 entry rules; derived from the cartridge on the form. */
  caliber: string | null;
  cartridge: string | null;
  notes: string | null;
  status: "active" | "disposed";
  /** Whole dollars. */
  estimatedValue: number | null;
  /** 023 FR-001: "YYYY-MM-DD", the day the value was last set, changed or
   * confirmed; `null` = not recorded (and always with no value). */
  valueUpdatedOn: string | null;
  /** 023 FR-005: "YYYY-MM-DD"; `null` = never verified. */
  verifiedOn: string | null;
  acquisitionType: AcquisitionType | null;
  acquisitionSource: string | null;
  /** YYYY-MM-DD, not in the future. */
  acquisitionDate: string | null;
  acquisitionPrice: number | null;
  dispositionType: DispositionType | null;
  dispositionRecipient: string | null;
  dispositionDate: string | null;
  dispositionPrice: number | null;
  insurancePolicyId: number | null;
  scheduledCoverageAmount: number | null;
  /** 029 FR-004: where it is kept; `null` = no location. Ignored on save while it is mounted. */
  storageLocationId: number | null;
  /** 006 FR-010; same errors as FirearmInput's. */
  mountedOn: RecordRef | null;
};

export type Accessory = AccessoryInput & {
  id: number;
  thumbnailPhotoId: number | null;
  createdAt: string;
  updatedAt: string;
};

export type AccessoryDetail = Accessory & {
  /** As FirearmDetail's. */
  dispositionHistory: DispositionHistoryEntry[];
  mount: MountDetail;
};

/** How the Accessories page groups (006 FR-017). */
export type AccessoryGroupBy =
  | "kind"
  | "make"
  | "caliber"
  | "cartridge"
  | "acquisition_type"
  | "acquisition_source"
  | "mounted_on"
  | "storage_location";

export type ListAccessoriesInput = {
  /** 006 FR-018: every text field; 1-2 chars use LIKE. */
  query?: string | null;
  groupBy?: AccessoryGroupBy | null;
  /** Default false (001 FR-025). */
  includeDisposed?: boolean;
  /** 021 FR-013: default "any". */
  photos?: PhotoFilter;
  /** 034 FR-001: default "any". */
  documents?: DocumentFilter;
  /** 022 FR-013: no year of manufacture. */
  sort?: ListSort;
  /** 023 FR-014. */
  valueUpdated?: ReviewFilter;
  lastVerified?: ReviewFilter;
  /** 029 FR-006. */
  storageLocation?: StorageLocationFilter;
};

export type AccessorySummary = {
  id: number;
  accessoryKindId: number;
  kindName: string;
  genericThumbnailKey: string;
  make: string;
  model: string;
  serialNumber: string | null;
  caliber: string | null;
  cartridge: string | null;
  status: "active" | "disposed";
  thumbnailPhotoId: number | null;
  estimatedValue: number | null;
  /** 023 FR-001, FR-005, FR-014: as `FirearmSummary`'s. */
  valueUpdatedOn: string | null;
  verifiedOn: string | null;
  valueOverdue: boolean;
  verificationDue: boolean;
  insuranceWarning: InsuranceWarning;
  insurancePolicyId: number | null;
  scheduledCoverageAmount: number | null;
  /** 029 FR-004: where it is kept; `null` = no location. */
  storageLocationId: number | null;
  /** Direct host only (006 FR-013). */
  mountedOn: RecordLabel | null;
  /** 006 FR-016: everything below it, at any depth, by kind. */
  mountedCounts: RecordCounts;
  /** 022 FR-011: the value the list is sorted by, when the list doesn't
   * show it and the accessory has one. */
  sortValue?: number | string;
};

export type AccessoryGroup = {
  /** The group's heading: a kind, make, caliber, cartridge, "Unspecified"
   * (caliber or cartridge), "Not mounted", or "All". */
  key: string;
  /** Set only when grouped by mounted_on, for a host's group. */
  host: RecordLabel | null;
  accessories: AccessorySummary[];
};

/** `list_accessory_kinds`'s output: every kind, offered or not, in `sortOrder`. */
export type AccessoryKindsOutput = { kinds: AccessoryKind[] };

/** `list_accessories`'s output. */
export type ListAccessoriesOutput = {
  groups: AccessoryGroup[];
  /** 023 FR-013: the periods the summaries' flags use. */
  reviewPeriods: ReviewPeriods;
};

/** `reverse_accessory_disposition`'s input (006 FR-006): no nickname or identity
 * re-check, so only what to do with the disposition being reversed. */
export type ReverseAccessoryInput = { history: "keep" | "discard" };
