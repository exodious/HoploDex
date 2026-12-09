// Mirrors src-tauri/core/src/commands/insurance.rs, src-tauri/core/src/models/
// insurance_policy.rs and src-tauri/core/src/services/{insurance_status,
// valuation}.rs's wire shapes (camelCase, per 001 contracts/tauri-commands.md),
// 001 US3.

import type { RecordCounts } from "../mounts/recordCounts";
import type { RecordLabel, RecordRef } from "../mounts/types";

export interface InsurancePolicy {
  id: number;
  name: string;
  policyNumber: string;
  insuranceCompany: string;
  companyContact: string | null;
  agentName: string | null;
  agentContact: string | null;
  /** Free-form notes (001 FR-027); null when there are none. */
  notes: string | null;
  /** The unscheduled coverage limit: set for a blanket policy (001 FR-036),
   * null for a schedule-only one. */
  blanketCoverageLimit: number | null;
  /** 026 FR-001: the most unscheduled coverage pays for each firearm or
   * accessory; null without that coverage, or when not recorded. */
  limitPerRecord: number | null;
  /** 026 FR-002: true when a firearm and its mounted accessories share it. */
  mountedAccessoriesShareLimit: boolean | null;
  coversUnattachedAccessories: boolean | null;
  /** 029 FR-007: true when unscheduled coverage applies at every location, false
   * when only at `storageLocationIds`; null without that coverage, or when it
   * isn't recorded (a policy from before storage locations). */
  coversEveryStorageLocation: boolean | null;
  /** The locations it is limited to; empty unless the choice above is false. */
  storageLocationIds: number[];
  effectiveStartDate: string;
  effectiveEndDate: string;
  createdAt: string;
  updatedAt: string;
  /** Derived by the backend as of today. `isExpired`/`isExpiringSoon` are
   * facts about the dates; the `*Warning` flags are what to warn about,
   * which 001 FR-028 suppresses for a blanket policy that has been renewed or
   * replaced. */
  isInForce: boolean;
  isExpired: boolean;
  isExpiringSoon: boolean;
  expiringWarning: boolean;
  expiredWarning: boolean;
}

/** What is sent to create or edit a policy: the stored fields only. */
export type InsurancePolicyInput = Omit<
  InsurancePolicy,
  | "id"
  | "createdAt"
  | "updatedAt"
  | "isInForce"
  | "isExpired"
  | "isExpiringSoon"
  | "expiringWarning"
  | "expiredWarning"
>;

/** `policyId: null` leaves the firearm unscheduled, i.e. covered by the
 * blanket policy in force (001 FR-036); a policy needs its own amount. */
export interface AssignCoverageInput {
  policyId: number | null;
  scheduledCoverageAmount?: number;
}

export interface IndividualCoverage {
  /** specs/006-accessory-links: a firearm or an accessory. */
  record: RecordRef;
  estimatedValue: number;
  scheduledAmount: number;
  underInsured: boolean;
}

/** A policy that has firearms scheduled under it. */
export interface PolicySummary {
  policyId: number;
  policyName: string;
  isExpired: boolean;
  isExpiringSoon: boolean;
  individuallyScheduled: IndividualCoverage[];
}

/** An unscheduled policy in force today, against the combined value of every
 * active firearm and accessory at the places it covers that isn't individually
 * scheduled (029 FR-010). */
export interface BlanketSummary {
  policyId: number;
  policyName: string;
  limit: number;
  /** The combined value of the records it covers. */
  total: number;
  /** 026 FR-005: each record or group counted up to the limit per record. */
  countedTotal: number;
  /** What it leaves missing, no dollar counted twice (026 FR-005). */
  shortfall: number;
  firearmCount: number;
  accessoryCount: number;
  underInsured: boolean;
  /** null when it isn't recorded (026 FR-018). */
  limitPerRecord: number | null;
  mountedAccessoriesShareLimit: boolean;
  coversUnattachedAccessories: boolean;
  /** Largest shortfall first. */
  overLimitPerRecord: OverLimit[];
  /** 029 FR-007: as `InsurancePolicy`'s. */
  coversEveryStorageLocation: boolean | null;
  storageLocationIds: number[];
}

/** A place an unscheduled policy covers today (029 FR-009): a storage
 * location's id, or null for records with none. */
export interface CoveringPlace {
  storageLocationId: number | null;
  policyId: number;
}

/** A record, or a firearm with the accessories mounted on it, worth more than
 * the limit per record (026 FR-004). */
export interface OverLimit {
  /** The group's firearm, or the record itself. */
  record: RecordRef;
  /** Every record in it with a value above 0. */
  members: RecordRef[];
  value: number;
  short: number;
}

/** An unscheduled firearm or accessory with no blanket policy in force to
 * cover it, or an unattached accessory the one in force doesn't (026 FR-006). */
export interface UninsuredRecord {
  record: RecordRef;
  estimatedValue: number;
}

export interface ValueSummary {
  /** `firearmsTotal + accessoriesTotal` (006 SC-005). */
  collectionTotal: number;
  firearmsTotal: number;
  /** 006 FR-008: the active accessories' subtotal. */
  accessoriesTotal: number;
  /** 029 FR-010: each unscheduled policy covering something today, by name. */
  unscheduled: BlanketSummary[];
  /** 029 FR-011: which of them covers each place. */
  coveringByLocation: CoveringPlace[];
  byPolicy: PolicySummary[];
  uninsured: UninsuredRecord[];
}

/** `get_policy_deletion_impact`'s output: what deleting a policy would do,
 * for the 001 FR-034 dialog to explain before anything changes. */
export interface PolicyDeletionImpact {
  isExpired: boolean;
  isBlanketInForce: boolean;
  /** Firearms and accessories (006 FR-009), counted by kind (issue #56). */
  scheduledCounts: RecordCounts;
  scheduledRecords: RecordLabel[];
  /** Unscheduled firearms and accessories that lose blanket coverage if this
   * is the blanket policy in force (none otherwise). */
  blanketCounts: RecordCounts;
  /** What becomes of firearms left unscheduled. */
  unscheduleOutcome: "blanket" | "uninsured" | "mixed";
  otherPolicies: { id: number; name: string; isExpired: boolean }[];
  /** The policy's documents, deleted with it (019 FR-006). */
  documentCount: number;
}

/** How the firearms and accessories scheduled under a deleted policy are resolved (001 FR-034). */
export type ScheduledFirearmsAction =
  { action: "move"; targetPolicyId: number } | { action: "unschedule"; confirmUnschedule?: true };

export interface DeletePolicyResult {
  deleted: boolean;
  movedCount: number;
  unscheduledCount: number;
}
