// Mirrors src-tauri/core/src/commands/firearms.rs's list_firearms wire shapes
// (camelCase, per 001 contracts/tauri-commands.md), 001 US2.

import type { FirearmStatus } from "../firearms/types";
import type { RecordCounts } from "../mounts/recordCounts";
import type { RecordLabel } from "../mounts/types";
import type { StorageLocationFilter } from "../locations/types";
import type { ReviewPeriods } from "../review/types";

export type GroupBy =
  | "type"
  | "action_type"
  | "caliber"
  | "cartridge"
  | "make"
  | "origin"
  | "registered_as"
  | "registered_to"
  | "acquisition_type"
  | "acquisition_source"
  | "storage_location";

export type InsuranceWarning =
  "none" | "uninsured" | "under_insured" | "limit_not_recorded" | "locations_not_recorded";

/** Which records a list keeps by their own photos (021 FR-001, FR-013). */
export type PhotoFilter = "any" | "with" | "without";

/** Which records a list keeps by whether a document is attached to their own
 * record (034 FR-001, FR-002): the photo filter's three choices. */
export type DocumentFilter = PhotoFilter;

/** 023 FR-014: every record, or those whose date is older than the
 * database's period (or none). */
export type ReviewFilter = "any" | "over";

/** What a list page's filters hold (021 data-model.md "Browse state"; 023
 * FR-014 adds the two dates). */
export interface Filters {
  includeDisposed: boolean;
  photos: PhotoFilter;
  documents: DocumentFilter;
  valueUpdated: ReviewFilter;
  lastVerified: ReviewFilter;
  /** 029 FR-006: by where the record is kept. */
  storageLocation: StorageLocationFilter;
}

/** The periods before the lists first load: a new database's (023 FR-013). */
export const DEFAULT_PERIODS = { valueMonths: 12, verificationMonths: 12 };

/** Every filter at its default: what Reset all puts back (021 FR-007). */
export const NO_FILTERS: Filters = {
  includeDisposed: false,
  photos: "any",
  documents: "any",
  valueUpdated: "any",
  lastVerified: "any",
  storageLocation: "any",
};

/** How many filters differ from their defaults (021 FR-006). */
export function filtersOn({
  includeDisposed,
  photos,
  documents,
  valueUpdated,
  lastVerified,
  storageLocation,
}: Filters): number {
  return [
    includeDisposed,
    photos !== "any",
    documents !== "any",
    valueUpdated !== "any",
    lastVerified !== "any",
    storageLocation !== "any",
  ].filter(Boolean).length;
}

/** Whether a search or a filter other than Disposed narrows the list, which
 * the heading's "N of M" follows (021 FR-009; 023 FR-015). */
export function narrows(query: string, filters: Filters): boolean {
  return (
    query !== "" ||
    filters.photos !== "any" ||
    filters.documents !== "any" ||
    filters.valueUpdated !== "any" ||
    filters.lastVerified !== "any" ||
    filters.storageLocation !== "any"
  );
}

/** Which dates' lines a list shows (023 FR-012). */
export interface ReviewLineFlags {
  value: boolean;
  verified: boolean;
}

/** The lines a list's date filters or date sort call for, or none. */
export function reviewLinesFor(
  filters: Pick<Filters, "valueUpdated" | "lastVerified">,
  sortBy: SortBy,
): ReviewLineFlags | undefined {
  const value = filters.valueUpdated !== "any" || sortBy === "value_updated_on";
  const verified = filters.lastVerified !== "any" || sortBy === "verified_on";
  return value || verified ? { value, verified } : undefined;
}

/** What a list is sorted by (022 contracts/tauri-commands.md): the columns'
 * names; the page's words are `SORT_OPTIONS`'. */
export type SortBy =
  | "make_model"
  | "estimated_value"
  | "acquisition_price"
  | "acquisition_date"
  | "year_of_manufacture"
  | "created_at"
  | "updated_at"
  | "value_updated_on"
  | "verified_on";

export type SortDirection = "asc" | "desc";

export interface ListSort {
  by: SortBy;
  direction: SortDirection;
}

/** Each open starts here, the order before 022 (022 FR-009). */
export const DEFAULT_SORT: ListSort = { by: "make_model", direction: "asc" };

export interface ListFirearmsInput {
  query?: string;
  groupBy?: GroupBy;
  includeDisposed?: boolean;
  photos?: PhotoFilter;
  documents?: DocumentFilter;
  valueUpdated?: ReviewFilter;
  lastVerified?: ReviewFilter;
  storageLocation?: StorageLocationFilter;
  view?: "list" | "tile";
  sort?: ListSort;
}

export interface FirearmSummary {
  id: number;
  /** 029 FR-004: where it is kept; `null` = no location. */
  storageLocationId: number | null;
  make: string;
  model: string;
  nickname: string | null;
  serialNumber: string | null;
  caliber: string;
  /** 004 FR-001: `null` = none recorded. */
  cartridge: string | null;
  firearmTypeName: string;
  /** 004 FR-020: the action's name; `null` =
   * none recorded. */
  actionTypeName: string | null;
  /** 005 FR-016: the classification's name;
   * `null` = none. */
  registeredAs: string | null;
  status: FirearmStatus;
  thumbnailPhotoId: number | null;
  genericThumbnailKey: string;
  estimatedValue: number | null;
  /** 023 FR-001, FR-005, FR-014: `null` dates are not recorded and never verified; the flags use the database's periods (023 research.md §5). */
  valueUpdatedOn: string | null;
  verifiedOn: string | null;
  valueOverdue: boolean;
  /** 039 FR-006: no verification date, or one before the database's period. */
  verificationDue: boolean;
  insuranceWarning: InsuranceWarning;
  insurancePolicyId: number | null;
  scheduledCoverageAmount: number | null;
  /** 006 FR-013: the direct host only. */
  mountedOn: RecordLabel | null;
  /** Everything mounted below, at any depth, by kind
   * (006 contracts/ui-accessories.md §9). */
  mountedCounts: RecordCounts;
  /** 022 FR-011: the value the list is sorted by, when the list doesn't
   * show it and the firearm has one. */
  sortValue?: number | string;
}

export interface FirearmGroup {
  key: string;
  firearms: FirearmSummary[];
}

export interface ListFirearmsOutput {
  groups: FirearmGroup[];
  /** 021 FR-010: the value of the active firearms listed and of the active
   * records mounted on them, each once. */
  shownValue: number;
  /** 023 FR-013: the periods `valueOverdue` and the date filters use. */
  reviewPeriods: ReviewPeriods;
}

/** Which heading the grouping menu puts an option under (specs/005
 * contracts/ui-registration.md §6). */
export type GroupBySection = "firearm" | "maker" | "registration" | "acquisition" | "location";

export const GROUP_BY_OPTIONS: { value: GroupBy; label: string; section: GroupBySection }[] = [
  { value: "type", label: "Type", section: "firearm" },
  { value: "action_type", label: "Action", section: "firearm" },
  { value: "caliber", label: "Caliber", section: "firearm" },
  { value: "cartridge", label: "Cartridge", section: "firearm" },
  { value: "make", label: "Make", section: "maker" },
  { value: "origin", label: "Origin", section: "maker" },
  { value: "registered_as", label: "Registered as", section: "registration" },
  { value: "registered_to", label: "Registered to", section: "registration" },
  { value: "acquisition_type", label: "How acquired", section: "acquisition" },
  { value: "acquisition_source", label: "Acquired from", section: "acquisition" },
  { value: "storage_location", label: "Storage location", section: "location" },
];

/** The fixed headings of the grouping menu, in order. */
export const GROUP_BY_SECTIONS: { section: GroupBySection; heading: string }[] = [
  { section: "firearm", heading: "The firearm" },
  { section: "maker", heading: "Its maker" },
  { section: "registration", heading: "Registration" },
  { section: "acquisition", heading: "Acquisition" },
  { section: "location", heading: "Where it is kept" },
];

/** 004 FR-027: where browsing shows the
 * caliber, "9x19mm Parabellum (9mm)" with a cartridge, else the caliber. */
export function caliberText(firearm: { cartridge: string | null; caliber: string }): string {
  return firearm.cartridge ? `${firearm.cartridge} (${firearm.caliber})` : firearm.caliber;
}

/** One choice of the Sort by menu (022 contracts/ui-sort.md §3): its
 * label, its usual order, and the words for each order. */
export interface SortOption {
  value: SortBy;
  label: string;
  usual: SortDirection;
  /** The words for "asc" and "desc". */
  asc: string;
  desc: string;
}

const NEWEST = { usual: "desc", asc: "Oldest first", desc: "Newest first" } as const;
const HIGHEST = { usual: "desc", asc: "Lowest first", desc: "Highest first" } as const;
/** 023 FR-016: the dates to look at are the oldest. */
const OLDEST = { usual: "asc", asc: "Oldest first", desc: "Newest first" } as const;

/** The collection page's choices, in the menu's order (022 FR-001, FR-002). */
export const SORT_OPTIONS: SortOption[] = [
  { value: "make_model", label: "Make & model", usual: "asc", asc: "A to Z", desc: "Z to A" },
  { value: "estimated_value", label: "Est. value", ...HIGHEST },
  { value: "acquisition_price", label: "Price paid", ...HIGHEST },
  { value: "acquisition_date", label: "Date acquired", ...NEWEST },
  { value: "year_of_manufacture", label: "Year of manufacture", ...NEWEST },
  { value: "created_at", label: "Date added", ...NEWEST },
  { value: "updated_at", label: "Last changed", ...NEWEST },
  { value: "value_updated_on", label: "Value updated", ...OLDEST },
  { value: "verified_on", label: "Last verified", ...OLDEST },
];

/** The Accessories page's: no year of manufacture, and its value is
 * "Value", as its column is (022 FR-013). */
export const ACCESSORY_SORT_OPTIONS: SortOption[] = SORT_OPTIONS.filter(
  (option) => option.value !== "year_of_manufacture",
).map((option) => (option.value === "estimated_value" ? { ...option, label: "Value" } : option));

/** Browse controls that persist while the user moves between pages. */
export interface BrowseState {
  query: string;
  groupBy: GroupBy | undefined;
  includeDisposed: boolean;
  photos: PhotoFilter;
  documents: DocumentFilter;
  /** 023 FR-014. */
  valueUpdated: ReviewFilter;
  lastVerified: ReviewFilter;
  storageLocation: StorageLocationFilter;
  view: "list" | "tile";
  sort: ListSort;
}
