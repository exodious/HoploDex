import { describe, expect, it } from "vitest";
import type { Firearm } from "../firearms/types";
import { blanketAt, blanketOf, coverageShortfall, coverageStatus, expiryLabel } from "./coverage";
import type { CoveragePlace } from "./coverage";
import type { BlanketSummary, InsurancePolicy, PolicySummary, ValueSummary } from "./types";

const policy: InsurancePolicy = {
  coversEveryStorageLocation: null,
  storageLocationIds: [],
  id: 7,
  name: "Collectibles rider",
  policyNumber: "P-7",
  insuranceCompany: "Acme",
  companyContact: null,
  agentName: null,
  agentContact: null,
  notes: null,
  blanketCoverageLimit: null,
  limitPerRecord: null,
  mountedAccessoriesShareLimit: null,
  coversUnattachedAccessories: null,
  effectiveStartDate: "2025-01-01",
  effectiveEndDate: "2026-12-31",
  createdAt: "",
  updatedAt: "",
  isInForce: true,
  isExpired: false,
  isExpiringSoon: false,
  expiringWarning: false,
  expiredWarning: false,
};

const blanket: BlanketSummary = {
  coversEveryStorageLocation: true,
  storageLocationIds: [],
  policyId: 9,
  policyName: "Homeowner's blanket",
  limit: 1_000_000,
  total: 400_000,
  firearmCount: 3,
  accessoryCount: 0,
  underInsured: false,
  countedTotal: 400000,
  shortfall: 0,
  limitPerRecord: 1000000,
  mountedAccessoriesShareLimit: false,
  coversUnattachedAccessories: true,
  overLimitPerRecord: [],
};

const self = { record: { kind: "firearm" as const, id: 1 } };
const accessory = { record: { kind: "accessory" as const, id: 2 }, unattached: true };

function firearm(overrides: Partial<Firearm> = {}): Firearm {
  return {
    storageLocationId: null,
    id: 1,
    make: "Colt",
    model: "Python",
    nickname: null,
    serialNumber: "V1",
    noSerialAttested: false,
    caliber: ".357 Magnum",
    firearmTypeId: 1,
    cartridge: null,
    actionTypeId: null,
    notes: null,
    accessories: null,
    barrelLengthHundredths: null,
    overallLengthHundredths: null,
    weightTenthsOz: null,
    capacity: null,
    finish: null,
    condition: null,
    status: "active",
    estimatedValue: 4000,
    valueUpdatedOn: null,
    verifiedOn: null,
    acquisitionType: null,
    acquisitionSource: null,
    acquisitionDate: null,
    acquisitionPrice: null,
    dispositionType: null,
    dispositionRecipient: null,
    dispositionDate: null,
    dispositionPrice: null,
    thumbnailPhotoId: null,
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    origin: null,
    yearOfManufacture: null,
    countryOfManufacture: null,
    importerName: null,
    originalMake: null,
    originalModel: null,
    originalSerialNumber: null,
    registrationClassId: null,
    registrationForm: null,
    registrationApproved: null,
    registeredTo: null,
    mountedOn: null,
    createdAt: "",
    updatedAt: "",
    ...overrides,
  };
}

describe("expiryLabel", () => {
  const label = (overrides: Partial<InsurancePolicy>, today = "2026-06-15") =>
    expiryLabel({ ...policy, ...overrides }, today);

  it("says when an expired policy ended", () => {
    expect(label({ isExpired: true, effectiveEndDate: "2026-03-01" })).toBe("Expired Mar 1, 2026");
  });

  // 001 US3-7
  it("counts down an expiring policy, using the backend's flag rather than its own window", () => {
    expect(label({ isExpiringSoon: true, effectiveEndDate: "2026-06-27" })).toBe(
      "Expires in 12 days",
    );
    expect(label({ isExpiringSoon: true, effectiveEndDate: "2026-06-16" })).toBe(
      "Expires in 1 day",
    );
    expect(label({ isExpiringSoon: true, effectiveEndDate: "2026-06-15" })).toBe("Expires today");
  });

  it("names the end date of a policy in force", () => {
    expect(label({ effectiveEndDate: "2026-12-31" })).toBe("In force until Dec 31, 2026");
  });

  it("says when a policy has yet to start", () => {
    expect(label({ isInForce: false, effectiveStartDate: "2027-01-01" })).toBe(
      "Starts Jan 1, 2027",
    );
  });
});

describe("coverageStatus", () => {
  it("explains an unscheduled firearm with no unscheduled coverage in force as uninsured", () => {
    const status = coverageStatus(firearm(), "uninsured", undefined, null, self);
    expect(status).toMatchObject({ tone: "warn", label: "Uninsured" });
    expect(status.detail).toMatch(/no unscheduled coverage is in force/i);
  });

  // 001 US3-8
  it("blames an expired policy when the firearm is scheduled on one", () => {
    const expired = { ...policy, isExpired: true, effectiveEndDate: "2025-12-01" };
    const status = coverageStatus(
      firearm({ insurancePolicyId: 7, scheduledCoverageAmount: 5000 }),
      "uninsured",
      expired,
      blanket,
      self,
    );
    expect(status.label).toBe("Uninsured");
    expect(status.detail).toBe("Collectibles rider expired Dec 1, 2025.");
  });

  it("shows the shortfall for an under-scheduled firearm", () => {
    const status = coverageStatus(
      firearm({ insurancePolicyId: 7, scheduledCoverageAmount: 3000 }),
      "under_insured",
      policy,
      null,
      self,
    );
    expect(status).toMatchObject({ tone: "warn", label: "Under-insured" });
    expect(status.detail).toBe("Scheduled for $3,000 — $1,000 short of its value.");
  });

  // 001 US3-4
  it("blames the blanket limit when an unscheduled firearm is under-insured", () => {
    const status = coverageStatus(
      firearm(),
      "under_insured",
      undefined,
      {
        ...blanket,
        underInsured: true,
      },
      self,
    );
    expect(status).toMatchObject({ tone: "warn", label: "Under-insured" });
    expect(status.detail).toContain("Homeowner's blanket");
    expect(status.detail).toMatch(/limit/);
  });

  it("confirms a scheduled firearm is covered", () => {
    const status = coverageStatus(
      firearm({ insurancePolicyId: 7, scheduledCoverageAmount: 4000 }),
      "none",
      policy,
      blanket,
      self,
    );
    expect(status).toMatchObject({ tone: "ok", label: "Covered" });
    expect(status.detail).toBe("Scheduled for $4,000 on Collectibles rider.");
  });

  it("confirms an unscheduled firearm is covered by the unscheduled coverage in force", () => {
    const status = coverageStatus(firearm(), "none", undefined, blanket, self);
    expect(status).toMatchObject({ tone: "ok", label: "Covered" });
    expect(status.detail).toBe("Covered by Homeowner's blanket.");
  });

  it("stays neutral when there is no value to check", () => {
    const status = coverageStatus(
      firearm({ estimatedValue: null }),
      "none",
      undefined,
      blanket,
      self,
    );
    expect(status.tone).toBe("neutral");
    expect(status.detail).toBe("Add an estimated value to check coverage.");
  });

  // 020 US2-2, US3-1, FR-007: $0 is a value, with nothing to check coverage against.
  it("says a record valued at $0 has nothing to check, with the same label and tone", () => {
    const zero = coverageStatus(firearm({ estimatedValue: 0 }), "none", undefined, blanket, self);
    const unset = coverageStatus(
      firearm({ estimatedValue: null }),
      "none",
      undefined,
      blanket,
      self,
    );
    expect(zero.detail).toBe("Valued at $0, so there's nothing to check coverage against.");
    expect(zero).toMatchObject({ tone: unset.tone, label: unset.label });
  });

  // 026 FR-012
  it("names the limit per record, and the amount short, for a record over it", () => {
    const status = coverageStatus(
      firearm(),
      "under_insured",
      undefined,
      {
        ...blanket,
        limitPerRecord: 2_500,
        overLimitPerRecord: [
          { record: self.record, members: [self.record], value: 4_000, short: 1_500 },
        ],
      },
      self,
    );
    expect(status.detail).toBe(
      "Homeowner's blanket pays at most $2,500 for each firearm or accessory, so this one is $1,500 short. Schedule it to cover the rest.",
    );
  });

  // 026 FR-012
  it("gives both reasons for a group over the limit under coverage that is over too", () => {
    const status = coverageStatus(
      firearm(),
      "under_insured",
      undefined,
      {
        ...blanket,
        underInsured: true,
        limitPerRecord: 2_500,
        overLimitPerRecord: [
          {
            record: self.record,
            members: [self.record, accessory.record],
            value: 3_200,
            short: 700,
          },
        ],
      },
      self,
    );
    expect(status.detail).toBe(
      "Homeowner's blanket pays at most $2,500 for a firearm and its mounted accessories together. Together these are worth $3,200, $700 short. The firearms and accessories under Homeowner's blanket count for more than its unscheduled coverage limit.",
    );
  });

  // 026 FR-006, FR-012
  it("says why an unattached accessory is uninsured, and never calls an unvalued one covered", () => {
    const excluding = { ...blanket, coversUnattachedAccessories: false };
    expect(coverageStatus(firearm(), "uninsured", undefined, excluding, accessory).detail).toBe(
      "Homeowner's blanket doesn't cover accessories that aren't mounted on a firearm, and this one isn't scheduled on a policy.",
    );
    expect(
      coverageStatus(firearm({ estimatedValue: null }), "none", undefined, excluding, accessory)
        .label,
    ).toBe("Not insured");
  });

  // 026 FR-018
  it("never says covered while the limit per record isn't recorded", () => {
    const status = coverageStatus(
      firearm(),
      "limit_not_recorded",
      undefined,
      { ...blanket, limitPerRecord: null },
      self,
    );
    expect(status).toMatchObject({ tone: "warn", label: "Limit not recorded" });
    expect(status.detail).toBe(
      "Homeowner's blanket's limit per firearm or accessory isn't recorded, so coverage can't be confirmed. Edit the policy to enter it.",
    );
  });

  it("does not track disposed firearms", () => {
    const status = coverageStatus(
      firearm({ status: "disposed" }),
      "none",
      undefined,
      blanket,
      self,
    );
    expect(status).toMatchObject({ tone: "neutral", label: "Not tracked" });
  });
});

describe("coverageShortfall", () => {
  const policySummary = (overrides: Partial<PolicySummary>): PolicySummary => ({
    policyId: 1,
    policyName: "Rider",
    isExpired: false,
    isExpiringSoon: false,
    individuallyScheduled: [],
    ...overrides,
  });
  const summaryOf = (
    byPolicy: PolicySummary[],
    blanketSummary: BlanketSummary | null = null,
  ): ValueSummary => ({
    collectionTotal: 0,
    firearmsTotal: 0,
    accessoriesTotal: 0,
    unscheduled: blanketSummary ? [blanketSummary] : [],
    coveringByLocation: blanketSummary
      ? [{ storageLocationId: null, policyId: blanketSummary.policyId }]
      : [],
    byPolicy,
    uninsured: [],
  });

  it("is zero without a summary or when nothing is short", () => {
    expect(coverageShortfall(null)).toBe(0);
    expect(coverageShortfall(summaryOf([], { ...blanket, total: 90, limit: 100 }))).toBe(0);
  });

  it("takes what the unscheduled coverage leaves missing as the backend works it out", () => {
    const summary = summaryOf([], { ...blanket, total: 1500, limit: 1000, shortfall: 500 });
    expect(coverageShortfall(summary)).toBe(500);
  });

  it("counts how far each scheduled amount is below its firearm's value", () => {
    const summary = summaryOf([
      policySummary({
        individuallyScheduled: [
          {
            record: { kind: "firearm", id: 1 },
            estimatedValue: 4000,
            scheduledAmount: 3000,
            underInsured: true,
          },
          {
            record: { kind: "firearm", id: 2 },
            estimatedValue: 2000,
            scheduledAmount: 2500,
            underInsured: false,
          },
          {
            record: { kind: "firearm", id: 3 },
            estimatedValue: 1000,
            scheduledAmount: 0,
            underInsured: true,
          },
        ],
      }),
    ]);
    expect(coverageShortfall(summary)).toBe(2000);
  });

  it("leaves expired policies out, since their firearms count as uninsured", () => {
    const summary = summaryOf(
      [
        policySummary({
          isExpired: true,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 1 },
              estimatedValue: 5000,
              scheduledAmount: 1,
              underInsured: true,
            },
          ],
        }),
        policySummary({
          policyId: 2,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 2 },
              estimatedValue: 1200,
              scheduledAmount: 1000,
              underInsured: true,
            },
          ],
        }),
      ],
      null,
    );
    expect(coverageShortfall(summary)).toBe(200);
  });
});

// 029 FR-009, FR-014: coverage follows where a record is kept.
describe("coverage by storage location (029)", () => {
  const policyAt = (policyId: number, policyName: string): BlanketSummary => ({
    policyId,
    policyName,
    limit: 10_000,
    total: 0,
    countedTotal: 0,
    shortfall: 0,
    firearmCount: 0,
    accessoryCount: 0,
    underInsured: false,
    limitPerRecord: 1_000,
    mountedAccessoriesShareLimit: false,
    coversUnattachedAccessories: true,
    overLimitPerRecord: [],
    coversEveryStorageLocation: false,
    storageLocationIds: [],
  });
  const home = policyAt(1, "Home cover");
  const cabin = policyAt(2, "Cabin cover");
  const summary = {
    collectionTotal: 0,
    firearmsTotal: 0,
    accessoriesTotal: 0,
    unscheduled: [home, cabin],
    coveringByLocation: [
      { storageLocationId: 10, policyId: 1 },
      { storageLocationId: 20, policyId: 2 },
    ],
    byPolicy: [],
    uninsured: [],
  } as ValueSummary;
  const record = {
    status: "active" as const,
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    estimatedValue: 500,
  };
  const subject = { record: { kind: "firearm" as const, id: 1 } };

  it("finds the policy covering a location, and none for a place nothing covers or no location", () => {
    expect(blanketAt(summary, 10)).toBe(home);
    expect(blanketAt(summary, 20)).toBe(cabin);
    expect(blanketAt(summary, 30)).toBeNull();
    expect(blanketAt(summary, null)).toBeNull();
    expect(blanketAt(summary, undefined)).toBeNull();
    expect(blanketAt(null, 10)).toBeNull();
    expect(blanketOf(summary, 2)).toBe(cabin);
  });

  it("gives the reason a record is uninsured: no policy at all, no location, or none at its location", () => {
    const uninsured = (place: CoveragePlace) =>
      coverageStatus(record, "uninsured", undefined, null, subject, place).detail;
    expect(uninsured({ name: null, anyUnscheduled: false })).toBe(
      "No unscheduled coverage is in force, and it isn't scheduled on a policy.",
    );
    expect(uninsured({ name: null, anyUnscheduled: true })).toBe(
      "It has no storage location, and the unscheduled coverage in force applies only at chosen locations.",
    );
    expect(uninsured({ name: "Storage unit", anyUnscheduled: true })).toBe(
      "No unscheduled coverage in force applies at Storage unit.",
    );
  });

  it("says Locations not recorded, naming the policy and what to do", () => {
    const status = coverageStatus(record, "locations_not_recorded", undefined, home, subject);
    expect(status.tone).toBe("warn");
    expect(status.label).toBe("Locations not recorded");
    expect(status.detail).toBe(
      "Home cover doesn't say where its unscheduled coverage applies, so coverage can't be confirmed. Edit the policy to choose.",
    );
  });

  it("adds up what every unscheduled policy leaves missing", () => {
    const short = {
      ...summary,
      unscheduled: [
        { ...home, shortfall: 300 },
        { ...cabin, shortfall: 50 },
      ],
    };
    expect(coverageShortfall(short)).toBe(350);
  });
});
