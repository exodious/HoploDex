import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import type { AccessorySummary } from "../accessories/types";
import type { InsurancePolicy, ValueSummary } from "../insurance/types";
import { render } from "../../test/sessionScope";
import { CoverageSummary } from "./CoverageSummary";
import type { FirearmSummary } from "./types";

// 039 FR-003 to FR-005, FR-008: the Collection page's coverage summary, the
// whole collection's value in one bar, firearms and accessories together.

const firearm = (id: number, overrides: Partial<FirearmSummary> = {}): FirearmSummary =>
  ({
    id,
    status: "active",
    estimatedValue: 1_000,
    insuranceWarning: "none",
    ...overrides,
  }) as FirearmSummary;

const accessory = (id: number, overrides: Partial<AccessorySummary> = {}): AccessorySummary =>
  ({
    id,
    status: "active",
    estimatedValue: 500,
    insuranceWarning: "none",
    ...overrides,
  }) as AccessorySummary;

const policy = (overrides: Partial<InsurancePolicy>): InsurancePolicy =>
  ({
    id: 1,
    name: "Cabin Policy",
    effectiveEndDate: "2099-01-01",
    expiringWarning: false,
    expiredWarning: false,
    ...overrides,
  }) as InsurancePolicy;

const open = vi.fn();

function renderSummary(
  state: {
    firearms?: FirearmSummary[];
    accessories?: AccessorySummary[];
    policies?: InsurancePolicy[];
    summary?: ValueSummary | null;
  } = {},
) {
  const collection = {
    firearms: state.firearms ?? [],
    accessories: state.accessories ?? [],
    policies: state.policies ?? [],
    summary: state.summary ?? null,
  } as unknown as CollectionState;
  const navigation = { open } as unknown as Navigation;
  render(
    <CollectionContext.Provider value={collection}>
      <NavigationContext.Provider value={navigation}>
        <CoverageSummary />
      </NavigationContext.Provider>
    </CollectionContext.Provider>,
  );
}

const legend = () => document.querySelector<HTMLElement>(".hd-summary__legend");

afterEach(() => {
  cleanup();
  open.mockReset();
});

describe("CoverageSummary", () => {
  it("shows nothing for a collection with no value and no lapsing policy", () => {
    renderSummary({ firearms: [firearm(1, { estimatedValue: null })] });
    expect(document.querySelector(".hd-summary")).toBeNull();
  });

  it("counts accessories as well as firearms, with their value and counts", () => {
    renderSummary({
      firearms: [firearm(1), firearm(2, { insuranceWarning: "uninsured", estimatedValue: 700 })],
      accessories: [
        accessory(1),
        accessory(2, { insuranceWarning: "uninsured", estimatedValue: 300 }),
      ],
    });
    expect(legend()).toHaveTextContent("Covered$1,5001 firearm and 1 accessory");
    expect(legend()).toHaveTextContent("Uninsured$1,0001 firearm and 1 accessory");
  });

  it("leaves out disposed records and records with no value", () => {
    renderSummary({
      firearms: [firearm(1, { status: "disposed", insuranceWarning: "uninsured" }), firearm(2)],
      accessories: [accessory(1, { estimatedValue: null }), accessory(2, { estimatedValue: 0 })],
    });
    expect(legend()).toHaveTextContent("Covered$1,0001 firearm");
    expect(legend()).not.toHaveTextContent("Uninsured");
  });

  it("gives each state its own shape and its word, so color is never the only signal", () => {
    renderSummary({
      firearms: [
        firearm(1),
        firearm(2, { insuranceWarning: "under_insured" }),
        firearm(3, { insuranceWarning: "uninsured" }),
        firearm(4, { insuranceWarning: "limit_not_recorded" }),
        firearm(5, { insuranceWarning: "locations_not_recorded" }),
      ],
    });
    const shapes = [...document.querySelectorAll(".hd-summary__bar .hd-summary__seg")].map(
      (seg) => seg.className,
    );
    expect(shapes).toEqual([
      "hd-summary__seg hd-summary__seg--covered",
      "hd-summary__seg hd-summary__seg--under",
      "hd-summary__seg hd-summary__seg--uninsured",
      "hd-summary__seg hd-summary__seg--unconfirmed",
    ]);
    for (const word of ["Covered", "Under-insured", "Uninsured", "Can’t be confirmed"]) {
      expect(legend()).toHaveTextContent(word);
    }
    // 026 FR-018, 029 FR-014: the two unconfirmed kinds are one segment.
    expect(legend()).toHaveTextContent("Can’t be confirmed$2,0002 firearms");
  });

  it("names a policy ending soon or ended, and opens the Insurance page", async () => {
    renderSummary({
      firearms: [firearm(1)],
      policies: [
        policy({
          id: 1,
          name: "Cabin Policy",
          expiringWarning: true,
          effectiveEndDate: "2000-01-01",
        }),
        policy({ id: 2, name: "Range Bag Rider", expiredWarning: true }),
        policy({ id: 3, name: "Fine Policy" }),
      ],
    });
    const notices = document.querySelector<HTMLElement>(".hd-summary__notices")!;
    expect(notices).toHaveTextContent("“Range Bag Rider” has expired");
    expect(notices).toHaveTextContent("“Cabin Policy” expires in");
    expect(notices).not.toHaveTextContent("Fine Policy");
    await userEvent.click(screen.getByRole("button", { name: "Review insurance" }));
    expect(open).toHaveBeenCalledWith({ page: "insurance" });
  });

  it("shows a lapsing policy even when no record has a value", () => {
    renderSummary({
      firearms: [firearm(1, { estimatedValue: null })],
      policies: [policy({ expiredWarning: true })],
    });
    expect(document.querySelector(".hd-summary__bar")).toBeNull();
    expect(screen.getByText("“Cabin Policy” has expired")).toBeInTheDocument();
  });

  it("makes no mention of records due for a check (039 FR-005)", () => {
    renderSummary({ firearms: [firearm(1, { verificationDue: true, valueOverdue: true })] });
    expect(document.querySelector(".hd-summary")).not.toHaveTextContent(/due|check|out of date/i);
  });
});
