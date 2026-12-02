import { daysUntil, formatDate, todayIso } from "../../lib/dates";
import { formatDollars } from "../../lib/money";
import type { InsuranceWarning } from "../browse/types";
import type { RecordRef } from "../mounts/types";
import type { Firearm } from "../firearms/types";
import type { BlanketSummary, InsurancePolicy, OverLimit, ValueSummary } from "./types";

/** "Expired Mar 1, 2026", "Expires today", "Expires in 12 days", "Starts
 * Jan 1, 2027", or "In force until …". Which of these applies comes from the
 * backend's flags (the 30-day rule lives there, once); only the day count
 * is worked out here. */
export function expiryLabel(
  policy: Pick<
    InsurancePolicy,
    "effectiveStartDate" | "effectiveEndDate" | "isInForce" | "isExpired" | "isExpiringSoon"
  >,
  today: string = todayIso(),
): string {
  if (policy.isExpired) return `Expired ${formatDate(policy.effectiveEndDate)}`;
  if (!policy.isInForce) return `Starts ${formatDate(policy.effectiveStartDate)}`;
  if (policy.isExpiringSoon) {
    const daysLeft = daysUntil(policy.effectiveEndDate, today);
    if (daysLeft === 0) return "Expires today";
    return `Expires in ${daysLeft} ${daysLeft === 1 ? "day" : "days"}`;
  }
  return `In force until ${formatDate(policy.effectiveEndDate)}`;
}

/** 029 FR-009: the unscheduled policy covering records at `location` (null: none)
 * today, if any. */
export function blanketAt(
  summary: ValueSummary | null,
  location: number | null | undefined,
): BlanketSummary | null {
  const covering = summary?.coveringByLocation.find(
    (c) => c.storageLocationId === (location ?? null),
  );
  return summary?.unscheduled.find((b) => b.policyId === covering?.policyId) ?? null;
}

/** The unscheduled policy with this id, when it covers anything today. */
export function blanketOf(summary: ValueSummary | null, policyId: number): BlanketSummary | null {
  return summary?.unscheduled.find((b) => b.policyId === policyId) ?? null;
}

/** Where a record is, for the reasons it can be uninsured (029 FR-009). */
export interface CoveragePlace {
  /** The storage location's name; null when it has none. */
  name: string | null;
  /** Whether any unscheduled coverage is in force today, anywhere. */
  anyUnscheduled: boolean;
}

/** What `coverageStatus` reads of a record: the fields a firearm and an
 * accessory share (006 FR-009). */
export type CoverageRecord = Pick<
  Firearm,
  "status" | "insurancePolicyId" | "scheduledCoverageAmount" | "estimatedValue"
>;

export type CoverageTone = "ok" | "warn" | "neutral";

export interface CoverageStatus {
  tone: CoverageTone;
  label: string;
  detail: string;
}

/** Which record this is, and, for an accessory, whether it is on no firearm,
 * directly or through other accessories (026 FR-007). */
export interface CoverageSubject {
  record: RecordRef;
  unattached?: boolean;
}

/** An accessory is attached when its chain of mounts holds a firearm (026
 * FR-007). */
export const isUnattached = (chain: { record: RecordRef }[]) =>
  !chain.some((host) => host.record.kind === "firearm");

/** Whether the unscheduled coverage in force leaves this record out (026
 * FR-006): an unattached accessory, when it doesn't cover those. */
export function isExcluded(subject: CoverageSubject, blanket: BlanketSummary | null): boolean {
  return (
    blanket != null &&
    !blanket.coversUnattachedAccessories &&
    subject.record.kind === "accessory" &&
    subject.unattached === true
  );
}

/** The record, or the firearm and mounted accessories, over the limit per
 * record that holds this record (026 FR-004, FR-012). */
export function overLimitUnit(record: RecordRef, blanket: BlanketSummary | null) {
  return blanket?.overLimitPerRecord.find((over) =>
    over.members.some((member) => member.kind === record.kind && member.id === record.id),
  );
}

/** Whether it is a firearm with its mounted accessories, not one record alone. */
export const isGroup = (unit: OverLimit) =>
  unit.members.length > 1 ||
  unit.members[0].kind !== unit.record.kind ||
  unit.members[0].id !== unit.record.id;

/** What a firearm and its mounted accessories are worth together, and how far
 * short (026 FR-012). */
export const groupShortfall = (unit: OverLimit) =>
  `Together these are worth ${formatDollars(unit.value)}, ${formatDollars(unit.short)} short.`;

/** What a policy's unscheduled coverage limit being exceeded means (026 FR-012). */
export const overCoverageLimit = (policyName: string) =>
  `The firearms and accessories under ${policyName} count for more than its unscheduled coverage limit.`;

/** Why an unscheduled record is under-insured: over the limit per record, over
 * the coverage's own limit, or both (026 FR-012). */
function unscheduledShortfall(subject: CoverageSubject, blanket: BlanketSummary | null): string {
  const name = blanket?.policyName ?? "the policy";
  const reasons: string[] = [];
  const unit = overLimitUnit(subject.record, blanket);
  if (unit && blanket) {
    const each = formatDollars(blanket.limitPerRecord);
    reasons.push(
      isGroup(unit)
        ? `${name} pays at most ${each} for a firearm and its mounted accessories together. ${groupShortfall(unit)}`
        : `${name} pays at most ${each} for each firearm or accessory, so this one is ${formatDollars(unit.short)} short. Schedule it to cover the rest.`,
    );
  }
  if (!unit || blanket?.underInsured) {
    reasons.push(overCoverageLimit(name));
  }
  return reasons.join(" ");
}

/** Plain-language coverage status for one firearm or accessory. The warning itself
 * always comes from the backend (`insuranceWarning` on its browse summary,
 * the single source of truth shared with the value summary); this only
 * explains it. `policy` is the policy the firearm is scheduled on, if any;
 * `blanket` is the unscheduled coverage in force, which takes it in otherwise. */
export function coverageStatus(
  firearm: CoverageRecord,
  warning: InsuranceWarning,
  policy: InsurancePolicy | undefined,
  blanket: BlanketSummary | null,
  subject: CoverageSubject,
  place: CoveragePlace = { name: null, anyUnscheduled: blanket != null },
): CoverageStatus {
  if (firearm.status === "disposed") {
    return {
      tone: "neutral",
      label: "Not tracked",
      detail: "Disposed firearms are left out of totals and coverage checks.",
    };
  }

  const scheduled = firearm.insurancePolicyId != null;
  const excluded = !scheduled && isExcluded(subject, blanket);

  if (warning === "uninsured") {
    if (scheduled && policy?.isExpired) {
      return {
        tone: "warn",
        label: "Uninsured",
        detail: `${policy.name} expired ${formatDate(policy.effectiveEndDate)}.`,
      };
    }
    return {
      tone: "warn",
      label: "Uninsured",
      detail:
        excluded && blanket
          ? `${blanket.policyName} doesn't cover accessories that aren't mounted on a firearm, and this one isn't scheduled on a policy.`
          : !place.anyUnscheduled
            ? "No unscheduled coverage is in force, and it isn't scheduled on a policy."
            : place.name == null
              ? "It has no storage location, and the unscheduled coverage in force applies only at chosen locations."
              : `No unscheduled coverage in force applies at ${place.name}.`,
    };
  }

  if (warning === "under_insured") {
    if (scheduled) {
      const amount = firearm.scheduledCoverageAmount ?? 0;
      const shortfall = (firearm.estimatedValue ?? 0) - amount;
      return {
        tone: "warn",
        label: "Under-insured",
        detail: `Scheduled for ${formatDollars(amount)} — ${formatDollars(shortfall)} short of its value.`,
      };
    }
    return { tone: "warn", label: "Under-insured", detail: unscheduledShortfall(subject, blanket) };
  }

  if (warning === "limit_not_recorded") {
    return {
      tone: "warn",
      label: "Limit not recorded",
      detail: `${blanket?.policyName ?? "The policy"}'s limit per firearm or accessory isn't recorded, so coverage can't be confirmed. Edit the policy to enter it.`,
    };
  }

  if (warning === "locations_not_recorded") {
    return {
      tone: "warn",
      label: "Locations not recorded",
      detail: `${blanket?.policyName ?? "The policy"} doesn't say where its unscheduled coverage applies, so coverage can't be confirmed. Edit the policy to choose.`,
    };
  }

  if (!firearm.estimatedValue) {
    return {
      tone: "neutral",
      label: scheduled
        ? `On ${policy?.name ?? "a policy"}`
        : blanket && !excluded
          ? "Unscheduled coverage"
          : "Not insured",
      // 020 FR-001: $0 is a value, with nothing to cover.
      detail:
        firearm.estimatedValue == null
          ? "Add an estimated value to check coverage."
          : "Valued at $0, so there's nothing to check coverage against.",
    };
  }
  return {
    tone: "ok",
    label: "Covered",
    detail: scheduled
      ? `Scheduled for ${formatDollars(firearm.scheduledCoverageAmount)} on ${policy?.name ?? "a policy"}.`
      : `Covered by ${blanket?.policyName ?? "the policy"}.`,
  };
}

/** How much coverage is missing on firearms flagged under-insured, in
 * dollars: what the unscheduled coverage leaves missing (026 FR-005), plus,
 * for each individually scheduled firearm, how far its scheduled amount is
 * below its value. Expired policies contribute nothing here — their firearms
 * count as uninsured instead, with their whole value missing. Mirrors the
 * rules in `services::insurance_status::record_warning`. */
export function coverageShortfall(summary: ValueSummary | null): number {
  if (!summary) return 0;
  let missing = summary.unscheduled.reduce((total, b) => total + b.shortfall, 0);
  for (const policy of summary.byPolicy) {
    if (policy.isExpired) continue;
    for (const entry of policy.individuallyScheduled) {
      if (entry.estimatedValue > 0) {
        missing += Math.max(0, entry.estimatedValue - entry.scheduledAmount);
      }
    }
  }
  return missing;
}
