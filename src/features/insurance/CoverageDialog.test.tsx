import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ACCESSORY_KINDS } from "../../test/collectionFixtures";
import type { Accessory } from "../accessories/types";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import type { Firearm } from "../firearms/types";
import { currentDraft, getDirtyForm } from "../session/usePendingDraft";
import { CoverageDialog, FORM_VERSION } from "./CoverageDialog";
import type { BlanketSummary, InsurancePolicy } from "./types";
import { render, setResumedDraft } from "../../test/sessionScope";

const policy = {
  id: 7,
  name: "Collectibles rider",
  insuranceCompany: "Acme",
  blanketCoverageLimit: null,
  limitPerRecord: null,
  mountedAccessoriesShareLimit: null,
  coversUnattachedAccessories: null,
  effectiveEndDate: "2099-01-01",
  isExpired: false,
  isExpiringSoon: false,
  isInForce: true,
} as InsurancePolicy;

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

function collection(blanketInForce: BlanketSummary | null): CollectionState {
  return {
    firearms: [],
    firearmsById: new Map(),
    policies: [policy],
    policiesById: new Map([[policy.id, policy]]),
    summary: {
      collectionTotal: 0,
      unscheduled: blanketInForce ? [blanketInForce] : [],
      coveringByLocation: blanketInForce
        ? [{ storageLocationId: null, policyId: blanketInForce.policyId }]
        : [],
      byPolicy: [],
      uninsured: [],
    },
  } as unknown as CollectionState;
}

const firearm = {
  id: 1,
  make: "Colt",
  model: "Python",
  estimatedValue: 3800,
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
} as Firearm;

function renderDialog(
  onSave = vi.fn().mockResolvedValue(undefined),
  blanketInForce: BlanketSummary | null = blanket,
  subject: Firearm = firearm,
) {
  render(
    <CollectionContext.Provider value={collection(blanketInForce)}>
      <CoverageDialog open onOpenChange={vi.fn()} firearm={subject} onSave={onSave} />
    </CollectionContext.Provider>,
  );
  return onSave;
}

describe("CoverageDialog (001 FR-014, FR-036)", () => {
  it("requires a scheduled amount instead of saving $0", async () => {
    // Regression: a blank scheduled amount was saved as $0.
    const user = userEvent.setup();
    const onSave = renderDialog();

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));
    await user.click(screen.getByRole("button", { name: "Save coverage" }));

    expect(screen.getByText("Enter the amount scheduled on the policy.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("Scheduled amount"), "3,500");
    await user.click(screen.getByRole("button", { name: "Save coverage" }));
    expect(onSave).toHaveBeenCalledWith({ policyId: 7, scheduledCoverageAmount: 3500 });
  });

  it("refuses a scheduled amount above $99,999,999, and accepts exactly that (#67)", async () => {
    const user = userEvent.setup();
    const onSave = renderDialog();

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));
    await user.type(screen.getByLabelText("Scheduled amount"), "100000000");
    await user.click(screen.getByRole("button", { name: "Save coverage" }));

    expect(screen.getByText("Enter an amount of $99,999,999 or less.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();

    const amount = screen.getByLabelText("Scheduled amount");
    await user.clear(amount);
    await user.type(amount, "99999999");
    await user.click(screen.getByRole("button", { name: "Save coverage" }));
    expect(onSave).toHaveBeenCalledWith({ policyId: 7, scheduledCoverageAmount: 99_999_999 });
  });

  it("has no per-firearm unscheduled option: choosing not to schedule is that", async () => {
    const user = userEvent.setup();
    renderDialog();

    expect(screen.queryByRole("radio", { name: /Blanket/ })).not.toBeInTheDocument();
    // Unscheduled says where the firearm's coverage comes from.
    expect(screen.getByText(/unscheduled coverage of Homeowner's blanket,/i)).toBeInTheDocument();
    expect(screen.queryByLabelText("Scheduled amount")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Save coverage" }));
  });

  // 026 FR-012: what the unscheduled limits would mean for this record.
  it("says how the limit per record applies, and what it leaves uncovered", () => {
    renderDialog(undefined, { ...blanket, limitPerRecord: 1_000 });
    expect(screen.getByText(/pays at most \$1,000 for each firearm\./)).toHaveTextContent(
      "That leaves $2,800 of this firearm uncovered.",
    );
  });

  // 026 FR-012
  it("speaks of the pair when a firearm and its mounted accessories share the limit", () => {
    renderDialog(undefined, {
      ...blanket,
      limitPerRecord: 5_000,
      mountedAccessoriesShareLimit: true,
    });
    expect(
      screen.getByText(/pays at most \$5,000 for a firearm and its mounted accessories together\./),
    ).not.toHaveTextContent("That leaves");
  });

  // 026 FR-012: a $2,200 rifle with a $1,000 optic mounted, Together, $2,500
  // per firearm or accessory: the pair is worth $3,200, $700 short.
  it("names what the pair is worth, and how far short, when it is over the limit together", () => {
    const rifle = { ...firearm, estimatedValue: 2_200 };
    renderDialog(
      undefined,
      {
        ...blanket,
        limitPerRecord: 2_500,
        mountedAccessoriesShareLimit: true,
        overLimitPerRecord: [
          {
            record: { kind: "firearm", id: rifle.id },
            members: [
              { kind: "firearm", id: rifle.id },
              { kind: "accessory", id: 4 },
            ],
            value: 3_200,
            short: 700,
          },
        ],
      },
      rifle,
    );
    expect(
      screen.getByText(/pays at most \$2,500 for a firearm and its mounted accessories together\./),
    ).toHaveTextContent("Together these are worth $3,200, $700 short.");
  });

  // 026 FR-012: a scheduled $4,000 rifle has no group figure yet, but alone is
  // $1,500 over a $2,500 limit.
  it("gives the least left uncovered for a scheduled record over the shared limit", async () => {
    const user = userEvent.setup();
    renderDialog(
      undefined,
      { ...blanket, limitPerRecord: 2_500, mountedAccessoriesShareLimit: true },
      { ...firearm, estimatedValue: 4_000, insurancePolicyId: 7, scheduledCoverageAmount: 4_000 },
    );

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Not scheduled/ }));

    expect(screen.getByText(/pays at most \$2,500/)).toHaveTextContent(
      "That leaves at least $1,500 of this firearm uncovered.",
    );
  });

  // 026 FR-012: both reasons are said when the unscheduled limit is also
  // exceeded, but only for a record already counted in it.
  it("also says the unscheduled limit is exceeded, for a record already unscheduled", () => {
    const over = { ...blanket, limit: 5_000, limitPerRecord: 2_500, underInsured: true };
    renderDialog(undefined, over);
    expect(screen.getByText(/pays at most \$2,500 for each firearm\./)).toHaveTextContent(
      "That leaves $1,300 of this firearm uncovered. The firearms and accessories under Homeowner's blanket count for more than its unscheduled coverage limit.",
    );
  });

  // 026 Edge Cases: a $0 record is never flagged.
  it("leaves the unscheduled limit unsaid for a record valued at $0", () => {
    renderDialog(
      undefined,
      { ...blanket, limit: 5_000, limitPerRecord: 2_500, underInsured: true },
      { ...firearm, estimatedValue: 0 },
    );
    expect(screen.getByText(/pays at most \$2,500 for each firearm\./)).not.toHaveTextContent(
      "count for more than its unscheduled coverage limit",
    );
  });

  // 026 FR-018
  it("claims no coverage while the limit per record isn't recorded", () => {
    renderDialog(undefined, { ...blanket, limitPerRecord: null });
    expect(screen.getByText(/so coverage can't be confirmed/)).toBeInTheDocument();
  });

  it("unschedules a scheduled firearm with a null policy", async () => {
    const user = userEvent.setup();
    const scheduled = {
      ...firearm,
      insurancePolicyId: 7,
      scheduledCoverageAmount: 3000,
    } as Firearm;
    const onSave = renderDialog(undefined, blanket, scheduled);

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Not scheduled/ }));
    await user.click(screen.getByRole("button", { name: "Save coverage" }));

    expect(onSave).toHaveBeenCalledWith({ policyId: null });
  });

  it("warns that an unscheduled firearm is uninsured when no unscheduled coverage is in force", () => {
    renderDialog(undefined, null);

    expect(screen.getByText(/no unscheduled coverage is in force/i)).toBeInTheDocument();
    expect(screen.getByText(/uninsured/i)).toBeInTheDocument();
  });
});

// 006 FR-009, FR-027, contracts/ui-accessories.md §10:
// the dialog serves an accessory as it serves a firearm. Given one (in place
// of the firearm) it names it by `RecordName`, hands the same input to
// `onSave`, which the accessory's page sends as `assign_accessory_coverage`,
// and keeps its draft as `kind: "accessory"`.
describe("CoverageDialog for an accessory (006 FR-009)", () => {
  const accessory = {
    id: 3,
    accessoryKindId: 1,
    make: "Leupold",
    model: "VX-5HD 3-15x44",
    estimatedValue: 1000,
    insurancePolicyId: null,
    scheduledCoverageAmount: null,
  } as Accessory;
  const NAME = "Leupold VX-5HD 3-15x44 · Optic";

  function renderAccessoryDialog(
    onSave = vi.fn().mockResolvedValue(undefined),
    blanketInForce: BlanketSummary | null = blanket,
    subject: Accessory = accessory,
  ) {
    const state = {
      ...collection(blanketInForce),
      accessories: [],
      accessoriesById: new Map(),
      accessoryKinds: { kinds: ACCESSORY_KINDS },
      accessoryKindsFailed: false,
    } as unknown as CollectionState;
    render(
      <CollectionContext.Provider value={state}>
        <CoverageDialog open onOpenChange={vi.fn()} accessory={subject} onSave={onSave} />
      </CollectionContext.Provider>,
    );
    return onSave;
  }

  it("names the accessory, and speaks of it, not of a firearm", () => {
    renderAccessoryDialog();

    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent(NAME);
    expect(dialog).toHaveTextContent(/unscheduled coverage of Homeowner's blanket/i);
    expect(dialog).toHaveTextContent(/estimated replacement value is \$1,000/i);
    expect(dialog).not.toHaveTextContent(/firearm/i);
  });

  it("schedules the accessory on a policy with its own amount", async () => {
    const user = userEvent.setup();
    const onSave = renderAccessoryDialog();

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));
    await user.click(screen.getByRole("button", { name: "Save coverage" }));
    expect(screen.getByText("Enter the amount scheduled on the policy.")).toBeInTheDocument();
    expect(onSave).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("Scheduled amount"), "900");
    await user.click(screen.getByRole("button", { name: "Save coverage" }));
    expect(onSave).toHaveBeenCalledWith({ policyId: 7, scheduledCoverageAmount: 900 });
  });

  it("unschedules a scheduled accessory with a null policy", async () => {
    const user = userEvent.setup();
    const onSave = renderAccessoryDialog(undefined, blanket, {
      ...accessory,
      insurancePolicyId: 7,
      scheduledCoverageAmount: 800,
    });

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Not scheduled/ }));
    await user.click(screen.getByRole("button", { name: "Save coverage" }));

    expect(onSave).toHaveBeenCalledWith({ policyId: null });
  });

  it("warns that an unscheduled accessory is uninsured when no unscheduled coverage is in force", () => {
    renderAccessoryDialog(undefined, null);

    expect(screen.getByText(/no unscheduled coverage is in force/i)).toBeInTheDocument();
    expect(screen.getByText(/uninsured/i)).toBeInTheDocument();
  });

  it("keeps its unsaved input as a draft of the accessory (006 FR-027)", async () => {
    const user = userEvent.setup();
    renderAccessoryDialog();
    expect(getDirtyForm()).toBeNull();

    await user.click(screen.getByRole("combobox", { name: "Policy" }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));

    expect(getDirtyForm()?.label).toBe(`${NAME} (coverage)`);
    expect(currentDraft()).toMatchObject({
      formVersion: 1,
      kind: "accessory",
      mode: "coverage",
      targetId: 3,
      label: `${NAME} (coverage)`,
      values: { policyId: "7" },
    });
  });
});

describe("014 US3 - Save Only When There Is Something to Save (the coverage dialog)", () => {
  it("enables Save while the amount differs, marks it, and is disabled again once typed back (014 US3-7)", async () => {
    const user = userEvent.setup();
    const scheduled = {
      ...firearm,
      insurancePolicyId: 7,
      scheduledCoverageAmount: 2000,
    } as Firearm;
    const onSave = renderDialog(undefined, blanket, scheduled);
    const save = screen.getByRole("button", { name: "Save coverage" });
    expect(save).toHaveAttribute("aria-disabled", "true");

    const amount = screen.getByLabelText(/^Scheduled amount/);
    await user.clear(amount);
    await user.type(amount, "2500");
    expect(save).not.toHaveAttribute("aria-disabled");
    expect(
      screen.getByRole("button", { name: /^Revert Scheduled amount to “\$2,000/ }),
    ).toBeInTheDocument();

    await user.clear(amount);
    await user.type(amount, "2000");
    expect(save).toHaveAttribute("aria-disabled", "true");
    await user.click(save);
    expect(onSave).not.toHaveBeenCalled();
  });
});

describe("014 US2 - Put One Field Back to Its Saved Value (the coverage dialog)", () => {
  it("reverting Policy to Not scheduled empties the amount it showed, leaving nothing to save (014 FR-012)", async () => {
    const user = userEvent.setup();
    const onSave = renderDialog();
    await user.click(screen.getByRole("combobox", { name: /^Policy/ }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));
    await user.type(screen.getByLabelText(/^Scheduled amount/), "900");
    await user.click(screen.getByRole("button", { name: /^Revert Policy to “Not scheduled”/ }));
    const save = screen.getByRole("button", { name: "Save coverage" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    await user.click(screen.getByRole("combobox", { name: /^Policy/ }));
    await user.click(await screen.findByRole("option", { name: /Collectibles rider/ }));
    expect(screen.getByLabelText(/^Scheduled amount/)).toHaveValue("");
    expect(onSave).not.toHaveBeenCalled();
  });
});

describe("014 US4 - Unsaved Means the Same Thing Everywhere (the coverage dialog)", () => {
  it("resumes a policy that no longer exists as the saved coverage, with nothing to save (014 FR-020)", () => {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "firearm",
      mode: "coverage",
      targetId: firearm.id,
      label: "Colt Python (coverage)",
      values: { policyId: "99", amount: "900" },
    });
    render(
      <CollectionContext.Provider value={{ ...collection(blanket), loaded: true }}>
        <CoverageDialog open onOpenChange={vi.fn()} firearm={firearm} onSave={vi.fn()} />
      </CollectionContext.Provider>,
    );
    expect(screen.queryByLabelText(/^Scheduled amount/)).not.toBeInTheDocument();
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save coverage" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(getDirtyForm()).toBeNull();
  });

  it("keeps a resumed policy when the collection couldn't be loaded (014 FR-020)", () => {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "firearm",
      mode: "coverage",
      targetId: firearm.id,
      label: "Colt Python (coverage)",
      values: { policyId: "7", amount: "900" },
    });
    const failed = {
      ...collection(blanket),
      policies: [],
      policiesById: new Map(),
      loaded: true,
      error: "The collection couldn't be loaded.",
    } as unknown as CollectionState;
    render(
      <CollectionContext.Provider value={failed}>
        <CoverageDialog open onOpenChange={vi.fn()} firearm={firearm} onSave={vi.fn()} />
      </CollectionContext.Provider>,
    );
    expect(currentDraft()).toMatchObject({ values: { policyId: "7", amount: "900" } });
  });
});
