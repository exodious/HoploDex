import { describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import type { AccessorySummary } from "../accessories/types";
import type { FirearmSummary } from "../browse/types";
import { PolicyCard } from "./PolicyCard";
import { accessoryRecord, firearmRecord, type InsuranceRecord } from "./records";
import type { BlanketSummary, InsurancePolicy, PolicySummary } from "./types";
import { render } from "../../test/sessionScope";

const navigation = { open: vi.fn(), navigate: vi.fn() } as unknown as Navigation;

const base: InsurancePolicy = {
  coversEveryStorageLocation: true,
  storageLocationIds: [],
  id: 1,
  name: "Homeowner's blanket",
  policyNumber: "HB-1",
  insuranceCompany: "Acme",
  companyContact: null,
  agentName: null,
  agentContact: null,
  notes: null,
  blanketCoverageLimit: 10_000,
  limitPerRecord: 10_000,
  mountedAccessoriesShareLimit: false,
  coversUnattachedAccessories: true,
  effectiveStartDate: "2025-07-01",
  effectiveEndDate: "2099-06-30",
  createdAt: "",
  updatedAt: "",
  isInForce: true,
  isExpired: false,
  isExpiringSoon: false,
  expiringWarning: false,
  expiredWarning: false,
};

const blanketInForce: BlanketSummary = {
  coversEveryStorageLocation: true,
  storageLocationIds: [],
  policyId: 1,
  policyName: "Homeowner's blanket",
  limit: 10_000,
  total: 4_000,
  firearmCount: 3,
  accessoryCount: 2,
  underInsured: false,
  countedTotal: 4000,
  shortfall: 0,
  limitPerRecord: 2_500,
  mountedAccessoriesShareLimit: false,
  coversUnattachedAccessories: true,
  overLimitPerRecord: [],
};

// 006 FR-009: an accessory is scheduled on a policy as
// a firearm is, and is listed with the scheduled firearms by `RecordName`.
function accessorySummary(id: number, overrides: Partial<AccessorySummary> = {}): AccessorySummary {
  return {
    storageLocationId: null,
    id,
    accessoryKindId: 1,
    kindName: "Optic",
    genericThumbnailKey: "optic",
    make: "Leupold",
    model: "VX-5HD 3-15x44",
    serialNumber: null,
    caliber: null,
    cartridge: null,
    status: "active",
    thumbnailPhotoId: null,
    estimatedValue: 1_000,
    valueUpdatedOn: null,
    verifiedOn: null,
    valueOverdue: false,
    verificationDue: false,
    insuranceWarning: "none",
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    mountedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...overrides,
  };
}

function firearmSummary(id: number, overrides: Partial<FirearmSummary> = {}): FirearmSummary {
  return {
    storageLocationId: null,
    id,
    make: "Colt",
    model: `Model ${id}`,
    nickname: null,
    serialNumber: `SN${id}`,
    caliber: ".357",
    cartridge: null,
    firearmTypeName: "Handgun",
    actionTypeName: null,
    registeredAs: null,
    status: "active",
    thumbnailPhotoId: null,
    genericThumbnailKey: "handgun",
    estimatedValue: 2_000,
    valueUpdatedOn: null,
    verifiedOn: null,
    valueOverdue: false,
    verificationDue: false,
    insuranceWarning: "none",
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
    mountedOn: null,
    mountedCounts: { firearms: 0, accessories: 0 },
    ...overrides,
  };
}

function renderCard(
  policy: InsurancePolicy,
  options: {
    blanket?: BlanketSummary | null;
    summary?: PolicySummary;
    firearms?: FirearmSummary[];
    accessories?: AccessorySummary[];
    activeRecords?: InsuranceRecord[];
  } = {},
) {
  render(
    <NavigationContext.Provider value={navigation}>
      <PolicyCard
        policy={policy}
        blanket={options.blanket ?? null}
        summary={options.summary}
        firearms={options.firearms ?? []}
        accessories={options.accessories ?? []}
        activeRecords={options.activeRecords ?? []}
        onEdit={() => {}}
        onDelete={() => {}}
      />
    </NavigationContext.Provider>,
  );
}

describe("PolicyCard (001 FR-015, FR-027, FR-028, FR-036)", () => {
  // 001 US3-4 and US3-6, and the Edge Case: renewal (a policy in force shows no warning)
  it("shows the blanket policy in force with its total against its limit", () => {
    renderCard(base, { blanket: blanketInForce });

    expect(screen.getByText("In force")).toBeInTheDocument();
    expect(screen.getByText("Unscheduled coverage")).toBeInTheDocument();
    expect(screen.getByText("$4,000")).toBeInTheDocument();
    expect(screen.getByText(/\$10,000/)).toBeInTheDocument();
    expect(screen.getByText(/3 firearms/)).toBeInTheDocument();
    expect(
      screen.getByText(/every firearm and accessory not scheduled individually/i),
    ).toBeInTheDocument();
  });

  it("counts the accessories the blanket policy covers beside its firearms (006 FR-009)", () => {
    renderCard(base, { blanket: blanketInForce });

    expect(screen.getByText("3 firearms and 2 accessories")).toBeInTheDocument();
  });

  it("says 1 accessory, not 1 accessories", () => {
    renderCard(base, { blanket: { ...blanketInForce, firearmCount: 1, accessoryCount: 1 } });

    expect(screen.getByText("1 firearm and 1 accessory")).toBeInTheDocument();
  });

  it("lists scheduled accessories with the scheduled firearms, each by its name", async () => {
    const user = userEvent.setup();
    const firearm = firearmSummary(5, { insurancePolicyId: 1, scheduledCoverageAmount: 1_500 });
    const optic = accessorySummary(8, {
      insurancePolicyId: 1,
      scheduledCoverageAmount: 900,
      insuranceWarning: "under_insured",
    });
    const sling = accessorySummary(9, {
      accessoryKindId: 10,
      kindName: "Sling",
      genericThumbnailKey: "sling",
      make: "Magpul",
      model: "MS1",
      estimatedValue: 100,
      insurancePolicyId: 1,
      scheduledCoverageAmount: 100,
    });
    renderCard(
      { ...base, blanketCoverageLimit: null },
      {
        firearms: [firearm],
        accessories: [optic, sling],
        summary: {
          policyId: 1,
          policyName: base.name,
          isExpired: false,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 5 },
              estimatedValue: 2_000,
              scheduledAmount: 1_500,
              underInsured: false,
            },
            {
              record: { kind: "accessory", id: 8 },
              estimatedValue: 1_000,
              scheduledAmount: 900,
              underInsured: true,
            },
            {
              record: { kind: "accessory", id: 9 },
              estimatedValue: 100,
              scheduledAmount: 100,
              underInsured: false,
            },
          ],
        },
      },
    );

    const table = screen.getByRole("table");
    const rows = within(table).getAllByRole("row").slice(1);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent("Colt Model 5");
    expect(rows[1]).toHaveTextContent("Leupold VX-5HD 3-15x44 · Optic");
    // The scheduled amount and the shortfall are keyed by the record, not
    // by an id that a firearm and an accessory might share.
    expect(rows[1]).toHaveTextContent("$900");
    expect(rows[1]).toHaveTextContent("$100 short");
    expect(rows[2]).toHaveTextContent(/^Magpul MS1 · Sling/);

    await user.click(screen.getByRole("button", { name: "Leupold VX-5HD 3-15x44 · Optic" }));
    expect(navigation.open).toHaveBeenCalledWith({
      page: "accessory",
      id: 8,
      from: "insurance",
    });
  });

  it("does not mix up a firearm and an accessory that share an id", () => {
    const firearm = firearmSummary(5, { insurancePolicyId: 1, scheduledCoverageAmount: 1_500 });
    const optic = accessorySummary(5, { insurancePolicyId: 1, scheduledCoverageAmount: 900 });
    renderCard(
      { ...base, blanketCoverageLimit: null },
      {
        firearms: [firearm],
        accessories: [optic],
        summary: {
          policyId: 1,
          policyName: base.name,
          isExpired: false,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 5 },
              estimatedValue: 2_000,
              scheduledAmount: 1_500,
              underInsured: false,
            },
            {
              record: { kind: "accessory", id: 5 },
              estimatedValue: 1_000,
              scheduledAmount: 900,
              underInsured: false,
            },
          ],
        },
      },
    );

    const rows = within(screen.getByRole("table")).getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("$1,500");
    expect(rows[0]).not.toHaveTextContent("$900");
    expect(rows[1]).toHaveTextContent("$900");
  });

  // 001 US3-4
  it("flags a blanket total over its limit", () => {
    renderCard(base, {
      blanket: { ...blanketInForce, total: 12_500, countedTotal: 12_500, underInsured: true },
    });

    expect(screen.getByText("Over by $2,500")).toBeInTheDocument();
  });

  // 026 US1-8, FR-011
  it("folds what is over the limit per record behind one warning line that opens", async () => {
    const user = userEvent.setup();
    const rifle = { kind: "firearm" as const, id: 1 };
    const optic = { kind: "accessory" as const, id: 2 };
    const spare = { kind: "accessory" as const, id: 3 };
    renderCard(base, {
      blanket: {
        ...blanketInForce,
        total: 6_300,
        countedTotal: 4_900,
        shortfall: 1_400,
        limitPerRecord: 2_500,
        mountedAccessoriesShareLimit: true,
        overLimitPerRecord: [
          { record: rifle, members: [rifle, optic], value: 3_200, short: 700 },
          { record: spare, members: [spare], value: 3_100, short: 600 },
        ],
      },
      activeRecords: [
        firearmRecord(firearmSummary(1)),
        accessoryRecord(accessorySummary(3, { model: "Spare" })),
      ],
    });

    expect(screen.getByText(/paying at most/).textContent).toContain(
      "A firearm and its mounted accessories count together.",
    );
    expect(screen.getByText(/only \$4,900 counts/)).toBeInTheDocument();
    const line = screen.getByRole("button", {
      name: /Over the \$2,500 limit: 1 firearm and 2 accessories.*\$1,300 short/,
    });
    expect(line).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("columnheader", { name: "Short by" })).not.toBeInTheDocument();

    await user.click(line);

    expect(line).toHaveAttribute("aria-expanded", "true");
    const rows = within(screen.getByRole("table")).getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("Colt Model 1");
    expect(rows[0]).toHaveTextContent("with 1 accessory");
    expect(rows[0]).toHaveTextContent("$3,200$700");
    expect(rows[1]).toHaveTextContent("Leupold Spare");
    await user.click(within(rows[0]).getByRole("button", { name: /Colt Model 1/ }));
    expect(navigation.open).toHaveBeenCalledWith({ page: "firearm", id: 1, from: "insurance" });
  });

  // 026 FR-018, SC-005
  it("claims nothing to spare while the limit per record isn't recorded", () => {
    renderCard(
      { ...base, limitPerRecord: null, mountedAccessoriesShareLimit: null },
      { blanket: { ...blanketInForce, limitPerRecord: null } },
    );

    expect(screen.getByText("Limit not recorded")).toBeInTheDocument();
    expect(screen.getByText(/coverage can’t be confirmed/)).toBeInTheDocument();
    expect(screen.queryByText(/to spare/)).not.toBeInTheDocument();
    expect(screen.queryByText(/paying at most/)).not.toBeInTheDocument();
  });

  it("says unattached accessories aren't covered only when they aren't", () => {
    renderCard(
      { ...base, coversUnattachedAccessories: false },
      { blanket: { ...blanketInForce, coversUnattachedAccessories: false } },
    );

    expect(
      screen.getByText("Accessories not mounted on a firearm aren’t covered."),
    ).toBeInTheDocument();
  });

  it("notes a blanket limit that is not in force rather than showing a meter", () => {
    renderCard({
      ...base,
      isInForce: false,
      effectiveStartDate: "2099-07-01",
      effectiveEndDate: "2100-06-30",
    });

    expect(screen.queryByText("Unscheduled coverage")).not.toBeInTheDocument();
    expect(screen.getByText(/not in force/i)).toBeInTheDocument();
  });

  it("has no blanket section for a schedule-only policy", () => {
    renderCard({ ...base, blanketCoverageLimit: null });

    expect(screen.queryByText("Unscheduled coverage")).not.toBeInTheDocument();
    expect(screen.queryByText(/not in force/i)).not.toBeInTheDocument();
  });

  // 001 US3-2 and US3-6
  it("lists the firearms scheduled under the policy with their amounts", () => {
    const scheduled = firearmSummary(5, {
      insurancePolicyId: 1,
      scheduledCoverageAmount: 1_500,
      insuranceWarning: "under_insured",
    });
    renderCard(
      { ...base, blanketCoverageLimit: null },
      {
        firearms: [scheduled],
        summary: {
          policyId: 1,
          policyName: base.name,
          isExpired: false,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 5 },
              estimatedValue: 2_000,
              scheduledAmount: 1_500,
              underInsured: true,
            },
          ],
        },
      },
    );

    expect(screen.getByText("Scheduled individually")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Colt Model 5" })).toBeInTheDocument();
    expect(screen.getByText("$500 short")).toBeInTheDocument();
  });

  // 001 US3-7
  it("warns when the policy is about to expire", () => {
    renderCard({
      ...base,
      isExpiringSoon: true,
      expiringWarning: true,
      effectiveEndDate: "2099-01-01",
    });

    expect(screen.getByText(/Expires in/)).toBeInTheDocument();
  });

  // 001 US3-14
  it("stays quiet about an expiry that 001 FR-028 suppresses, since a successor takes over", () => {
    renderCard({ ...base, isExpiringSoon: true, expiringWarning: false });

    expect(screen.queryByText(/Expires in/)).not.toBeInTheDocument();
    expect(screen.queryByText(/expired/i)).not.toBeInTheDocument();
  });

  // 001 US3-8
  it("warns about an expired policy, and says its scheduled firearms are uninsured", () => {
    const scheduled = firearmSummary(5, { insurancePolicyId: 1, insuranceWarning: "uninsured" });
    renderCard(
      {
        ...base,
        blanketCoverageLimit: null,
        limitPerRecord: null,
        mountedAccessoriesShareLimit: null,
        coversUnattachedAccessories: null,
        isInForce: false,
        isExpired: true,
        expiredWarning: true,
        effectiveEndDate: "2026-03-01",
      },
      { firearms: [scheduled] },
    );

    expect(screen.getByText("Expired Mar 1, 2026")).toBeInTheDocument();
    expect(
      screen.getByText(
        /with an estimated value scheduled on an expired policy counts as uninsured/i,
      ),
    ).toBeInTheDocument();
  });

  it("shows an old blanket policy as ended, without a warning, once it has been replaced", () => {
    renderCard({
      ...base,
      isInForce: false,
      isExpired: true,
      expiredWarning: false,
      effectiveEndDate: "2026-03-01",
    });

    expect(screen.getByText("Ended Mar 1, 2026")).toBeInTheDocument();
    expect(screen.queryByText(/Expired/)).not.toBeInTheDocument();
  });

  // 001 US3-16
  it("shows the notes, keeping line breaks, when the policy has any", () => {
    renderCard({ ...base, notes: "Renews in January.\nAsk about the rider." });

    expect(screen.getByText("Notes")).toBeInTheDocument();
    const notes = screen.getByText(/Renews in January\./);
    // textContent, not toHaveTextContent, which collapses the line break.
    expect(notes.textContent).toBe("Renews in January.\nAsk about the rider.");
  });

  // 001 US3-16
  it("shows no notes row when the policy has none", () => {
    renderCard(base);

    expect(screen.queryByText("Notes")).not.toBeInTheDocument();
  });
});

// 020 US2-2, FR-007: a scheduled record valued at $0 reads "Valued at $0",
// one with no value "No value set".
describe("PolicyCard scheduled record with no value or $0 (020 US2-2)", () => {
  it("reads No value set when unset and Valued at $0 at $0", () => {
    const unset = firearmSummary(5, {
      estimatedValue: null,
      insurancePolicyId: 1,
      scheduledCoverageAmount: 100,
    });
    const zero = accessorySummary(9, {
      estimatedValue: 0,
      insurancePolicyId: 1,
      scheduledCoverageAmount: 100,
    });
    renderCard(
      { ...base, blanketCoverageLimit: null },
      {
        firearms: [unset],
        accessories: [zero],
        summary: {
          policyId: 1,
          policyName: base.name,
          isExpired: false,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: 5 },
              estimatedValue: 0,
              scheduledAmount: 100,
              underInsured: false,
            },
            {
              record: { kind: "accessory", id: 9 },
              estimatedValue: 0,
              scheduledAmount: 100,
              underInsured: false,
            },
          ],
        },
      },
    );

    const rows = within(screen.getByRole("table")).getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent("No value set");
    expect(rows[1]).toHaveTextContent("Valued at $0");
    expect(rows[1]).not.toHaveTextContent("No value set");
  });
});

// 020 FR-004, FR-007: a record with no value or valued at $0 is never flagged
// uninsured, on an expired policy's card too; a valued one still is.
describe("PolicyCard expired policy with unvalued records (020 FR-004, FR-007)", () => {
  it("shows No value set and Valued at $0 without an Uninsured badge, beside a valued record that is uninsured", () => {
    const valued = firearmSummary(4, { insurancePolicyId: 1, insuranceWarning: "uninsured" });
    const unset = firearmSummary(5, { estimatedValue: null, insurancePolicyId: 1 });
    const zero = accessorySummary(9, { estimatedValue: 0, insurancePolicyId: 1 });
    renderCard(
      {
        ...base,
        blanketCoverageLimit: null,
        limitPerRecord: null,
        mountedAccessoriesShareLimit: null,
        coversUnattachedAccessories: null,
        isInForce: false,
        isExpired: true,
        expiredWarning: true,
        effectiveEndDate: "2026-03-01",
      },
      { firearms: [valued, unset], accessories: [zero] },
    );

    const rows = within(screen.getByRole("table")).getAllByRole("row").slice(1);
    const row = (text: string) => rows.find((r) => r.textContent?.includes(text))!;
    expect(row("Model 4")).toHaveTextContent("Uninsured");
    expect(row("Model 5")).toHaveTextContent("No value set");
    expect(row("Model 5")).not.toHaveTextContent("Uninsured");
    expect(row("VX-5HD")).toHaveTextContent("Valued at $0");
    expect(row("VX-5HD")).not.toHaveTextContent("Uninsured");
  });
});
