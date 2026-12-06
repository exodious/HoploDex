import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ACCESSORY_KINDS, FIREARM_TYPES } from "../../test/collectionFixtures";
import type { AccessorySummary } from "../accessories/types";
import type { DocumentFilter, FirearmSummary } from "../browse/types";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import * as insuranceService from "./insuranceService";
import { InsurancePage } from "./InsurancePage";
import type { InsurancePolicy, ValueSummary } from "./types";
import { render } from "../../test/sessionScope";

// 006 US1, FR-008, FR-009, contracts/ui-accessories.md §10: active accessories
// count in the value summary as their own subtotal, in the blanket policy's
// count and in the records no policy covers, and a policy lists the
// accessories scheduled on it with its firearms.

vi.mock("./insuranceService");

const blanketPolicy: InsurancePolicy = {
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

const rider: InsurancePolicy = {
  ...blanketPolicy,
  id: 2,
  name: "Optics rider",
  policyNumber: "OR-2",
  blanketCoverageLimit: null,
  limitPerRecord: null,
  mountedAccessoriesShareLimit: null,
  coversUnattachedAccessories: null,
};

const colt: FirearmSummary = {
  storageLocationId: null,
  id: 1,
  make: "Colt",
  model: "Python",
  nickname: null,
  serialNumber: "V1",
  caliber: ".357",
  cartridge: null,
  firearmTypeName: "Handgun",
  actionTypeName: null,
  registeredAs: null,
  status: "active",
  thumbnailPhotoId: null,
  genericThumbnailKey: "handgun",
  estimatedValue: 4_000,
  valueUpdatedOn: null,
  verifiedOn: null,
  valueOverdue: false,
  verificationDue: false,
  insuranceWarning: "none",
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
  mountedOn: null,
  mountedCounts: { firearms: 0, accessories: 0 },
};

function accessory(id: number, overrides: Partial<AccessorySummary>): AccessorySummary {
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

// An optic scheduled on the rider, a magazine under the blanket, and a sling
// that was disposed of and so counts nowhere.
const optic = accessory(8, {
  insurancePolicyId: rider.id,
  scheduledCoverageAmount: 1_000,
});
const magazine = accessory(9, {
  accessoryKindId: 3,
  kindName: "Magazine",
  genericThumbnailKey: "magazine",
  make: "Walther",
  model: "P38 magazines, pair",
  estimatedValue: 180,
});
const disposed = accessory(10, {
  accessoryKindId: 10,
  kindName: "Sling",
  genericThumbnailKey: "sling",
  make: "Magpul",
  model: "MS1",
  estimatedValue: 50,
  status: "disposed",
});

function summaryWith(overrides: Partial<ValueSummary> = {}): ValueSummary {
  return {
    collectionTotal: 5_180,
    firearmsTotal: 4_000,
    accessoriesTotal: 1_180,
    coveringByLocation: [{ storageLocationId: null, policyId: blanketPolicy.id }],
    unscheduled: [
      {
        policyId: blanketPolicy.id,
        policyName: blanketPolicy.name,
        limit: 10_000,
        total: 4_180,
        underInsured: false,
        firearmCount: 1,
        accessoryCount: 1,
        countedTotal: 4180,
        shortfall: 0,
        limitPerRecord: 10000,
        mountedAccessoriesShareLimit: false,
        coversUnattachedAccessories: true,
        overLimitPerRecord: [],
        coversEveryStorageLocation: true,
        storageLocationIds: [],
      },
    ],
    byPolicy: [
      {
        policyId: rider.id,
        policyName: rider.name,
        isExpired: false,
        isExpiringSoon: false,
        individuallyScheduled: [
          {
            record: { kind: "accessory", id: optic.id },
            estimatedValue: 1_000,
            scheduledAmount: 1_000,
            underInsured: false,
          },
        ],
      },
    ],
    uninsured: [],
    ...overrides,
  } as ValueSummary;
}

function collectionWith(
  summary: ValueSummary,
  accessories: AccessorySummary[] = [optic, magazine, disposed],
): CollectionState {
  return {
    firearms: [colt],
    firearmsById: new Map([[colt.id, colt]]),
    accessories,
    accessoriesById: new Map(accessories.map((a) => [a.id, a])),
    summary,
    policies: [blanketPolicy, rider],
    policiesById: new Map([
      [blanketPolicy.id, blanketPolicy],
      [rider.id, rider],
    ]),
    actionTypes: { actions: [], allowedByFirearmType: {} },
    actionTypesFailed: false,
    firearmTypes: { types: FIREARM_TYPES },
    firearmTypesFailed: false,
    accessoryKinds: { kinds: ACCESSORY_KINDS },
    accessoryKindsFailed: false,
    registrationClasses: { classes: [] },
    registrationClassesFailed: false,
    loaded: true,
    error: null,
    revision: 1,
    refresh: async () => {},
  } as unknown as CollectionState;
}

const open = vi.fn();

/** The page with its search held as the app shell holds it. */
function Page({ initialSearch }: { initialSearch: string }) {
  const [search, setSearch] = useState(initialSearch);
  const [documents, setDocuments] = useState<DocumentFilter>("any");
  return (
    <InsurancePage
      search={search}
      onSearchChange={setSearch}
      documents={documents}
      onDocumentsChange={setDocuments}
    />
  );
}

function renderPage(collection: CollectionState, initialSearch = "") {
  const navigation: Navigation = {
    route: { page: "insurance" },
    navigate: () => {},
    open,
    back: null,
    openDialog: () => {},
  };
  const tree = (state: CollectionState) => (
    <CollectionContext.Provider value={state}>
      <NavigationContext.Provider value={navigation}>
        <Page initialSearch={initialSearch} />
      </NavigationContext.Provider>
    </CollectionContext.Provider>
  );
  const view = render(tree(collection));
  return { update: (state: CollectionState) => view.rerender(tree(state)) };
}

const head = () => document.querySelector<HTMLElement>(".hd-page-head")!;

beforeEach(() => {
  open.mockReset();
  vi.mocked(insuranceService.getPolicyDeletionImpact).mockResolvedValue({
    isExpired: false,
    isBlanketInForce: false,
    scheduledCounts: { firearms: 0, accessories: 0 },
    scheduledRecords: [],
    blanketCounts: { firearms: 0, accessories: 0 },
    unscheduleOutcome: "uninsured",
    otherPolicies: [],
    documentCount: 0,
  });
});

// 001 US3-6
describe("InsurancePage value summary (006 FR-008, contracts/ui-accessories.md §10)", () => {
  it("shows the collection total with the firearms and accessories subtotals beside it", () => {
    renderPage(collectionWith(summaryWith()));

    expect(head()).toHaveTextContent("$5,180");
    expect(head()).toHaveTextContent("Firearms $4,000");
    expect(head()).toHaveTextContent("Accessories $1,180");
  });

  it("shows the accessories line even when it is $0", () => {
    renderPage(collectionWith(summaryWith({ collectionTotal: 4_000, accessoriesTotal: 0 }), []));

    expect(head()).toHaveTextContent("Accessories $0");
  });

  it("puts the accessories line under the collection total", () => {
    renderPage(collectionWith(summaryWith()));

    const line = within(head()).getByText(/Accessories/);
    const total = within(head()).getByText("$5,180");
    expect(Boolean(total.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING)).toBe(
      true,
    );
  });
});

describe("InsurancePage policies (006 FR-009)", () => {
  it("counts the firearms and the accessories the blanket policy covers", () => {
    renderPage(collectionWith(summaryWith()));

    const card = screen.getByRole("heading", { name: "Homeowner's blanket" }).closest("article")!;
    expect(within(card).getByText("1 firearm and 1 accessory")).toBeInTheDocument();
  });

  it("lists the accessories scheduled on a policy by their names, and opens them", async () => {
    const user = userEvent.setup();
    renderPage(collectionWith(summaryWith()));

    const card = screen.getByRole("heading", { name: "Optics rider" }).closest("article")!;
    expect(within(card).getByText("Scheduled individually")).toBeInTheDocument();
    await user.click(within(card).getByRole("button", { name: "Leupold VX-5HD 3-15x44 · Optic" }));

    expect(open).toHaveBeenCalledWith({ page: "accessory", id: 8, from: "insurance" });
  });

  it("words the empty state for firearms and accessories alike", () => {
    renderPage({ ...collectionWith(summaryWith()), policies: [], policiesById: new Map() });

    expect(
      screen.getByText(/Add each policy that covers your firearms and accessories\./),
    ).toHaveTextContent(
      "Add each policy that covers your firearms and accessories. A policy with unscheduled coverage takes in every firearm and accessory you haven't scheduled, up to its limits, with nothing to assign. A policy without it covers only the firearms and accessories you schedule on it from their records.",
    );
  });

  it("heads a scheduled table by the kinds in it, not 'Record' (issue #56)", () => {
    renderPage(collectionWith(summaryWith()));

    const card = screen.getByRole("heading", { name: "Optics rider" }).closest("article")!;
    expect(within(card).getByRole("columnheader", { name: "Accessory" })).toBeInTheDocument();
  });

  it("counts each part of the coverage overview by kind (issue #56)", () => {
    renderPage(collectionWith(summaryWith()));

    const legend = document.querySelector<HTMLElement>(".hd-overview__legend")!;
    expect(legend).toHaveTextContent(/\d (firearms?|accessor(y|ies))/);
    expect(legend).not.toHaveTextContent(/\brecords?\b/);
  });

  it("does not list a disposed accessory", () => {
    renderPage(collectionWith(summaryWith()));

    expect(screen.queryByRole("button", { name: "Magpul MS1 · Sling" })).not.toBeInTheDocument();
  });
});

describe("InsurancePage records no policy covers (006 FR-008)", () => {
  it("lists an uninsured accessory with the uninsured firearms, by its name", async () => {
    const user = userEvent.setup();
    const bare = { ...magazine, insuranceWarning: "uninsured" as const };
    renderPage(
      collectionWith(
        summaryWith({
          unscheduled: [],
          coveringByLocation: [],
          uninsured: [{ record: { kind: "accessory", id: bare.id }, estimatedValue: 180 }],
        }),
        [bare],
      ),
    );

    const list = screen.getByRole("heading", { name: /Uninsured/ }).closest("div")!;
    await user.click(
      within(list).getByRole("button", { name: "Walther P38 magazines, pair · Magazine" }),
    );

    expect(open).toHaveBeenCalledWith({ page: "accessory", id: 9, from: "insurance" });
  });
});

// 001 ui-review (PR #1 regression): the legend's Under-insured figure is how
// much coverage is missing, not the firearms' value, and Uninsured includes a
// firearm scheduled on an expired policy (001 US3-8).
describe("InsurancePage coverage overview legend", () => {
  const firearm = (id: number, overrides: Partial<FirearmSummary>): FirearmSummary => ({
    ...colt,
    id,
    make: "InsE2EReview",
    serialNumber: `REV-${id}`,
    ...overrides,
  });
  const scheduledPolicy: InsurancePolicy = { ...rider, id: 3, name: "Review Policy" };
  const expiredPolicy: InsurancePolicy = {
    ...rider,
    id: 4,
    name: "Review Rider (expired)",
    isInForce: false,
    isExpired: true,
    expiredWarning: true,
  };
  // Unscheduled, so under the blanket policy and $4,000 over its limit.
  const rifle = firearm(1, {
    model: "Rifle",
    estimatedValue: 5_000,
    insuranceWarning: "under_insured",
  });
  // Scheduled for $1,500 of a $2,000 value: $500 short.
  const pistol = firearm(2, {
    model: "Pistol",
    estimatedValue: 2_000,
    insuranceWarning: "under_insured",
    insurancePolicyId: scheduledPolicy.id,
    scheduledCoverageAmount: 1_500,
  });
  // Scheduled on a policy that has expired (for far less than its value):
  // uninsured, its whole value, and nothing toward the shortfall.
  const pump = firearm(3, {
    model: "Pump",
    estimatedValue: 600,
    insuranceWarning: "uninsured",
    insurancePolicyId: expiredPolicy.id,
    scheduledCoverageAmount: 100,
  });

  it("reads Under-insured $4,500 short and Uninsured $600", () => {
    const summary = {
      collectionTotal: 7_600,
      firearmsTotal: 7_600,
      accessoriesTotal: 0,
      coveringByLocation: [{ storageLocationId: null, policyId: blanketPolicy.id }],
      unscheduled: [
        {
          coversEveryStorageLocation: true,
          storageLocationIds: [],
          policyId: blanketPolicy.id,
          policyName: blanketPolicy.name,
          limit: 1_000,
          total: 5_000,
          underInsured: true,
          firearmCount: 1,
          accessoryCount: 0,
          countedTotal: 5000,
          shortfall: 4000,
          limitPerRecord: 1000,
          mountedAccessoriesShareLimit: false,
          coversUnattachedAccessories: true,
          overLimitPerRecord: [],
        },
      ],
      byPolicy: [
        {
          policyId: scheduledPolicy.id,
          policyName: scheduledPolicy.name,
          isExpired: false,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: pistol.id },
              estimatedValue: 2_000,
              scheduledAmount: 1_500,
              underInsured: true,
            },
          ],
        },
        {
          policyId: expiredPolicy.id,
          policyName: expiredPolicy.name,
          isExpired: true,
          isExpiringSoon: false,
          individuallyScheduled: [
            {
              record: { kind: "firearm", id: pump.id },
              estimatedValue: 600,
              scheduledAmount: 100,
              underInsured: false,
            },
          ],
        },
      ],
      uninsured: [{ record: { kind: "firearm", id: pump.id }, estimatedValue: 600 }],
    } as ValueSummary;
    const firearms = [rifle, pistol, pump];
    renderPage({
      ...collectionWith(summary, []),
      firearms,
      firearmsById: new Map(firearms.map((f) => [f.id, f])),
      policies: [blanketPolicy, scheduledPolicy, expiredPolicy],
      policiesById: new Map([blanketPolicy, scheduledPolicy, expiredPolicy].map((p) => [p.id, p])),
    });

    // The legend's parts are separate elements, so their text runs together.
    const legend = document
      .querySelector<HTMLElement>(".hd-overview__legend")!
      .textContent!.replace(/\s+/g, "");
    expect(legend).toContain("Under-insured$4,500short");
    expect(legend).toContain("Uninsured$600");
  });
});

// 020 US1, US2-1, US2-3, US3-4: the records with no estimated value, counted in
// a quiet line under the coverage bar and listed in a section of their own
// (020 FR-001 to FR-003, FR-005, FR-009, contracts/ui-insurance-overview.md).
describe("InsurancePage records with no estimated value (020 US1)", () => {
  const firearm = (id: number, overrides: Partial<FirearmSummary> = {}): FirearmSummary => ({
    ...colt,
    id,
    make: "Unvalued",
    model: `Firearm ${id}`,
    serialNumber: `UV-${id}`,
    estimatedValue: null,
    ...overrides,
  });
  const unvaluedAccessory = (id: number, overrides: Partial<AccessorySummary> = {}) =>
    accessory(id, {
      make: "Unvalued",
      model: `Accessory ${id}`,
      estimatedValue: null,
      ...overrides,
    });

  function renderWith(firearms: FirearmSummary[], accessories: AccessorySummary[]) {
    renderPage({
      ...collectionWith(summaryWith(), accessories),
      firearms,
      firearmsById: new Map(firearms.map((f) => [f.id, f])),
    });
  }
  const overview = () => screen.getByRole("region", { name: "Coverage of the collection's value" });
  const line = () => document.querySelector<HTMLElement>(".hd-overview__unvalued");
  const section = () => screen.queryByRole("region", { name: /^No estimated value/ });

  it("counts them by kind under the bar, in the neutral style (020 US1-1)", () => {
    renderWith([colt, firearm(2), firearm(3)], [optic, magazine, unvaluedAccessory(11)]);

    const text =
      "2 firearms and 1 accessory have no estimated value, so these totals leave them out.";
    expect(within(overview()).getByText(text)).toBe(line());
    expect(line()!.className).toBe("hd-overview__unvalued");
    expect(line()!.previousElementSibling).toHaveClass("hd-overview__legend");
  });

  it("names only the kind that has any, in the singular for one (020 US1-1)", () => {
    renderWith([colt], [optic, unvaluedAccessory(11)]);
    expect(line()).toHaveTextContent(
      /^1 accessory has no estimated value, so these totals leave it out\.$/,
    );
    cleanup();

    renderWith([colt, firearm(2)], [optic]);
    expect(line()).toHaveTextContent(
      /^1 firearm has no estimated value, so these totals leave it out\.$/,
    );
  });

  it("lists them in their own section, by name and serial, each opening its record (020 US1-2)", async () => {
    const user = userEvent.setup();
    renderWith(
      [colt, firearm(2)],
      [optic, unvaluedAccessory(11, { serialNumber: "UA-11", insurancePolicyId: rider.id })],
    );

    const list = section()!;
    expect(within(list).getByRole("heading", { name: /No estimated value/ })).toHaveTextContent(
      "No estimated value2",
    );
    expect(list).toHaveTextContent("Coverage can't be checked until a value is set.");
    expect(list).toHaveTextContent("UV-2");
    expect(list).toHaveTextContent("UA-11");
    await user.click(within(list).getByRole("button", { name: "Unvalued Accessory 11 · Optic" }));
    expect(open).toHaveBeenCalledWith({ page: "accessory", id: 11, from: "insurance" });
    await user.click(within(list).getByRole("button", { name: /Unvalued Firearm 2/ }));
    expect(open).toHaveBeenCalledWith({ page: "firearm", id: 2, from: "insurance" });
    // Nothing is uninsured, so there is no "Not covered" section.
    expect(screen.queryByRole("heading", { name: "Not covered" })).not.toBeInTheDocument();
  });

  it("keeps only the uninsured records under Not covered (020 FR-003)", () => {
    const bare = { ...magazine, insuranceWarning: "uninsured" as const };
    renderWith([colt, firearm(2)], [bare]);

    const notCovered = screen.getByRole("region", { name: "Not covered" });
    expect(within(notCovered).getByRole("heading", { name: /Uninsured/ })).toBeInTheDocument();
    expect(notCovered).not.toHaveTextContent("Unvalued Firearm 2");
    expect(within(section()!).getByRole("button", { name: /Unvalued Firearm 2/ })).toBeVisible();
  });

  it("neither counts nor lists a disposed record (020 US1-3)", () => {
    renderWith([colt, firearm(2), firearm(3, { status: "disposed" })], [optic]);

    expect(line()).toHaveTextContent(/^1 firearm has/);
    expect(within(section()!).queryByRole("button", { name: /Unvalued Firearm 3/ })).toBeNull();
  });

  it("shows nothing about missing values when every record has one (020 US1-4)", () => {
    renderWith([colt], [optic, magazine, disposed]);

    expect(line()).toBeNull();
    expect(section()).toBeNull();
  });

  it("asks for values, and lists the records, when none has a value (020 US1-5)", () => {
    renderWith([firearm(2)], [unvaluedAccessory(11)]);

    expect(
      screen.getByText(
        "Set estimated replacement values on your firearms and accessories to see how much of the collection is covered.",
      ),
    ).toBeInTheDocument();
    expect(line()).toBeNull();
    expect(within(section()!).getAllByRole("button")).toHaveLength(2);
  });

  it("treats $0 as a value: neither counted nor listed (020 US2-1, US2-3)", () => {
    const zero = accessory(12, { make: "Henry", model: "Factory sling", estimatedValue: 0 });
    renderWith([colt], [optic, zero, unvaluedAccessory(11)]);

    expect(line()).toHaveTextContent(/^1 accessory has/);
    expect(within(section()!).queryByRole("button", { name: /Factory sling/ })).toBeNull();
    cleanup();

    renderWith([colt], [optic, zero]);
    expect(line()).toBeNull();
    expect(section()).toBeNull();
  });

  it("leaves the bar and its legend as they are (020 US3-4)", () => {
    const shape = () => ({
      bar: [...document.querySelectorAll<HTMLElement>(".hd-overview__seg")].map(
        (s) => `${s.className} ${s.style.width}`,
      ),
      legend: document.querySelector(".hd-overview__legend")!.textContent,
    });
    const bare = { ...magazine, insuranceWarning: "uninsured" as const };
    renderWith([colt], [optic, bare]);
    const without = shape();
    cleanup();

    renderWith([colt, firearm(2)], [optic, bare, unvaluedAccessory(11)]);
    expect(shape()).toEqual(without);
  });
});

describe("The Insurance page's search (024)", () => {
  const box = () => screen.getByRole("searchbox", { name: "Search policies" });
  const cards = () =>
    [...document.querySelectorAll(".hd-policy__name")].map((name) => name.textContent);
  const heading = () => screen.getByRole("heading", { name: /^Policies/ });
  const matching = (...policies: InsurancePolicy[]) =>
    vi.mocked(insuranceService.listInsurancePolicies).mockResolvedValue(policies);

  beforeEach(() => {
    vi.mocked(insuranceService.listInsurancePolicies).mockReset();
    matching(rider);
  });

  it("has no search box without policies (024 FR-001, US3-4)", () => {
    renderPage({ ...collectionWith(summaryWith()), policies: [], policiesById: new Map() });

    expect(screen.queryByRole("searchbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("search")).not.toBeInTheDocument();
  });

  it("filters only the policy cards, and says how many match (024 US1-3, FR-006, FR-007, SC-004)", async () => {
    const user = userEvent.setup();
    renderPage(collectionWith(summaryWith()));
    const overview = () =>
      screen.getByRole("region", { name: "Coverage of the collection's value" }).textContent;
    const before = overview();
    expect(heading()).toHaveTextContent("Policies2");

    await user.type(box(), " optics ");

    const note = await screen.findByText(/1 policy matches “optics”\./);
    expect(note).toHaveAttribute("aria-live", "polite");
    expect(insuranceService.listInsurancePolicies).toHaveBeenLastCalledWith(
      expect.anything(),
      "optics",
      "any",
    );
    expect(cards()).toEqual(["Optics rider"]);
    expect(heading()).toHaveTextContent("1 of 2");
    expect(overview()).toBe(before);
    expect(head()).toHaveTextContent("$5,180");
  });

  it("says when no policy matches, and what the search looks through (024 US1-4)", async () => {
    const user = userEvent.setup();
    matching();
    renderPage(collectionWith(summaryWith()));

    await user.type(box(), "zzz");

    expect(await screen.findByText(/No policies match “zzz”\./)).toBeInTheDocument();
    expect(
      screen.getByText(/every policy detail and the names of its documents/),
    ).toBeInTheDocument();
    expect(cards()).toEqual([]);
    expect(heading()).toHaveTextContent("0 of 2");
  });

  it("shows why a search failed", async () => {
    const user = userEvent.setup();
    vi.mocked(insuranceService.listInsurancePolicies).mockRejectedValue(new Error("nope"));
    renderPage(collectionWith(summaryWith()));

    await user.type(box(), "zzz");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The policies couldn't be searched.",
    );
  });

  it("asks again when the collection changes (024 US2-2, US2-3, FR-008)", async () => {
    const user = userEvent.setup();
    matching();
    const collection = collectionWith(summaryWith());
    const { update } = renderPage(collection);
    await user.type(box(), "appraisal");
    await screen.findByText(/No policies match/);

    matching(rider);
    update({ ...collection, revision: 2 });
    expect(await screen.findByText(/1 policy matches/)).toBeInTheDocument();
    expect(cards()).toEqual(["Optics rider"]);

    matching();
    update({ ...collection, revision: 3 });
    expect(await screen.findByText(/No policies match/)).toBeInTheDocument();
  });

  it('is focused by "/", and emptied by Escape, the clear button and Clear search (024 US3-1, US3-2, FR-009)', async () => {
    const user = userEvent.setup();
    renderPage(collectionWith(summaryWith()));

    await user.keyboard("/");
    expect(box()).toHaveFocus();

    for (const clear of [
      () => user.keyboard("{Escape}"),
      // The box's own clear button, which comes before the results line's.
      () => user.click(screen.getAllByRole("button", { name: "Clear search" })[0]),
    ]) {
      await user.type(box(), "optics");
      await screen.findByText(/1 policy matches/);
      await clear();
      await vi.waitFor(() => expect(cards()).toHaveLength(2));
      expect(box()).toHaveValue("");
      expect(heading()).toHaveTextContent("Policies2");
    }

    await user.type(box(), "optics");
    await screen.findByText(/1 policy matches/);
    await user.click(
      within(screen.getByText(/1 policy matches/)).getByRole("button", { name: "Clear search" }),
    );
    await vi.waitFor(() => expect(cards()).toHaveLength(2));
    expect(box()).toHaveValue("");
  });

  it("never lists every card when opened with a search on (024 US3-3)", async () => {
    renderPage(collectionWith(summaryWith()), "optics");

    expect(cards()).toEqual([]);
    expect(await screen.findByText(/1 policy matches/)).toBeInTheDocument();
    expect(cards()).toEqual(["Optics rider"]);
    expect(box()).toHaveValue("optics");
  });
});

// 023 FR-017 (023 contracts/ui-review-dates.md §8).
describe("InsurancePage values not updated within the period (023 US2-3)", () => {
  const dated = (id: number, overrides: Partial<FirearmSummary> = {}): FirearmSummary => ({
    ...colt,
    id,
    serialNumber: `OD-${id}`,
    ...overrides,
  });
  function renderWith(
    firearms: FirearmSummary[],
    accessories: AccessorySummary[],
    valueMonths = 12,
  ) {
    renderPage({
      ...collectionWith(summaryWith(), accessories),
      firearms,
      firearmsById: new Map(firearms.map((f) => [f.id, f])),
      reviewPeriods: { valueMonths, verificationMonths: 12 },
    });
  }
  const line = () => document.querySelector<HTMLElement>(".hd-overview__stale");

  it("counts the out-of-date values by kind, worded with the period, in the neutral style", () => {
    renderWith(
      [dated(1, { valueOverdue: true }), dated(2, { valueOverdue: true }), dated(3)],
      [accessory(11, { valueOverdue: true })],
    );
    expect(line()).toHaveTextContent(
      "2 firearms and 1 accessory have values not updated in over a year, so these totals may be out of date.",
    );
    expect(line()!.className).toBe("hd-overview__stale");
    expect(
      within(screen.getByRole("region", { name: "Coverage of the collection's value" })).getByText(
        /not updated in over a year/,
      ),
    ).toBe(line());
  });

  it("says it in the singular, with the database's period", () => {
    renderWith([dated(1, { valueOverdue: true })], [], 24);
    expect(line()).toHaveTextContent(
      "1 firearm has a value not updated in over 2 years, so these totals may be out of date.",
    );
  });

  it("leaves out disposed records, and shows nothing when no value is out of date", () => {
    renderWith([dated(1, { status: "disposed", valueOverdue: true }), dated(2)], []);
    expect(line()).toBeNull();
  });
});

describe("The Insurance page's documents filter (034)", () => {
  const cards = () =>
    [...document.querySelectorAll(".hd-policy__name")].map((name) => name.textContent);
  const heading = () => screen.getByRole("heading", { name: /^Policies/ });
  const matching = (...policies: InsurancePolicy[]) =>
    vi.mocked(insuranceService.listInsurancePolicies).mockResolvedValue(policies);
  const choose = async (user: ReturnType<typeof userEvent.setup>, name: string) => {
    await user.click(screen.getByRole("button", { name: /^Filter,/ }));
    await user.click(await screen.findByRole("menuitemradio", { name }));
  };

  beforeEach(() => {
    vi.mocked(insuranceService.listInsurancePolicies).mockReset();
    matching(rider);
  });

  it("has a Filter button beside the search, only while there are policies (034 FR-014)", () => {
    renderPage(collectionWith(summaryWith()));
    expect(screen.getByRole("button", { name: "Filter, None" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reset all" })).not.toBeInTheDocument();
    cleanup();

    renderPage({ ...collectionWith(summaryWith()), policies: [], policiesById: new Map() });
    expect(screen.queryByRole("button", { name: /^Filter/ })).not.toBeInTheDocument();
  });

  it("narrows the cards, counts them and offers Reset all (034 US6-1, FR-015, FR-016)", async () => {
    const user = userEvent.setup();
    renderPage(collectionWith(summaryWith()));
    const overview = () =>
      screen.getByRole("region", { name: "Coverage of the collection's value" }).textContent;
    const before = overview();

    await choose(user, "With documents");

    expect(await screen.findByRole("button", { name: "Filter, 1 on" })).toBeInTheDocument();
    expect(insuranceService.listInsurancePolicies).toHaveBeenLastCalledWith(
      expect.anything(),
      undefined,
      "with",
    );
    expect(cards()).toEqual(["Optics rider"]);
    expect(heading()).toHaveTextContent("1 of 2");
    expect(screen.getByRole("button", { name: "Reset all" })).toBeInTheDocument();
    expect(overview()).toBe(before);
  });

  it("says when no policy meets the filter and resets it (034 US6-3, US6-4, FR-016)", async () => {
    const user = userEvent.setup();
    matching();
    renderPage(collectionWith(summaryWith()));

    await choose(user, "Without documents");

    expect(await screen.findByText("No policies match the filter.")).toBeInTheDocument();
    expect(cards()).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Reset filters" }));

    expect(await screen.findByRole("button", { name: "Filter, None" })).toBeInTheDocument();
    expect(cards()).toHaveLength(2);
    expect(heading()).toHaveTextContent("Policies2");
  });

  it("clears the search and the filter together with Reset all (034 US6-4, FR-015)", async () => {
    const user = userEvent.setup();
    renderPage(collectionWith(summaryWith()));
    await choose(user, "With documents");
    await user.type(screen.getByRole("searchbox", { name: "Search policies" }), "optics");
    await screen.findByText(/1 policy matches “optics”\./);

    await user.click(screen.getByRole("button", { name: "Reset all" }));

    expect(screen.getByRole("searchbox", { name: "Search policies" })).toHaveValue("");
    expect(await screen.findByRole("button", { name: "Filter, None" })).toBeInTheDocument();
    await vi.waitFor(() => expect(cards()).toHaveLength(2));
    expect(screen.queryByRole("button", { name: "Reset all" })).not.toBeInTheDocument();
  });
});
