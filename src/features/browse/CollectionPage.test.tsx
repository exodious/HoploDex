import { beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { CollectionContext } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { CollectionState } from "../app/collectionStore";
import {
  FIREARM_TYPES,
  REGISTRATION_CLASSES,
  ACCESSORY_KINDS,
} from "../../test/collectionFixtures";
import { CollectionPage } from "./CollectionPage";
import { AuditProvider } from "../audit/AuditProvider";
import { useAudit } from "../audit/auditContext";
import { DEFAULT_SORT } from "./types";
import type { BrowseState, FirearmSummary } from "./types";
import type { InsurancePolicy } from "../insurance/types";
import { toIso } from "../../lib/dates";
import type { AccessorySummary } from "../accessories/types";
import { render } from "../../test/sessionScope";

const listFirearms = vi.fn();

vi.mock("./browseService", () => ({
  listFirearms: (_scope: unknown, input: unknown) => listFirearms(input),
}));
// Each render of a row's thumbnail is counted: it renders once for each time
// its row does.
const thumbnailRendered = vi.hoisted(() => vi.fn());
vi.mock("./FirearmThumbnail", () => ({
  FirearmThumbnail: () => {
    thumbnailRendered();
    return null;
  },
}));

const summary = {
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
  status: "active" as const,
  thumbnailPhotoId: null,
  genericThumbnailKey: "handgun",
  estimatedValue: 1250,
  valueUpdatedOn: null,
  verifiedOn: null,
  valueOverdue: false,
  verificationDue: false,
  insuranceWarning: "none" as const,
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
  storageLocationId: null,
  mountedOn: null,
  mountedCounts: { firearms: 0, accessories: 0 },
};

const collection: CollectionState = {
  firearms: [summary],
  firearmsById: new Map([[summary.id, summary]]),
  accessories: [],
  accessoriesById: new Map(),
  summary: null,
  policies: [],
  policiesById: new Map(),
  actionTypes: { actions: [], allowedByFirearmType: {} },
  actionTypesFailed: false,
  firearmTypes: { types: FIREARM_TYPES },
  firearmTypesFailed: false,
  accessoryKinds: { kinds: ACCESSORY_KINDS },
  accessoryKindsFailed: false,
  registrationClasses: { classes: REGISTRATION_CLASSES },
  registrationClassesFailed: false,
  loaded: true,
  error: null,
  revision: 1,
  refresh: async () => {},
};

function renderPage(
  groupBy: BrowseState["groupBy"] = undefined,
  state: CollectionState = collection,
  more: Partial<BrowseState> = {},
) {
  const changes: BrowseState[] = [];
  const browse: BrowseState = {
    storageLocation: "any",
    query: "",
    groupBy,
    includeDisposed: false,
    photos: "any",
    documents: "any",
    valueUpdated: "any",
    lastVerified: "any",
    view: "list",
    sort: DEFAULT_SORT,
    ...more,
  };
  render(
    <CollectionContext.Provider value={state}>
      <CollectionPage browse={browse} onBrowseChange={(next) => changes.push(next)} />
    </CollectionContext.Provider>,
  );
  return changes;
}

describe("the Group by menu (specs/005 contracts/ui-registration.md §6, FR-016)", () => {
  beforeEach(() => {
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "All", firearms: [summary] }] });
  });

  it("reads Group by None when ungrouped and names the grouping when grouped", async () => {
    renderPage();
    const trigger = await screen.findByRole("button", { name: "Group by, None" });
    expect(trigger).toHaveAttribute("aria-haspopup", "menu");
    expect(trigger).toHaveTextContent("Group byNone");
  });

  // 004 US1-6, 005 US2-9: the trigger names the grouping
  it("shows the chosen grouping on the trigger", async () => {
    renderPage("caliber");
    const trigger = await screen.findByRole("button", { name: "Group by, Caliber" });
    expect(trigger).toHaveTextContent("Group byCaliber");
  });

  // 004 US1-6 (Cartridge), 005 US2-9 (Registered as)
  it("offers None, then four headed sections of radio items (027 US4-3)", async () => {
    const user = userEvent.setup();
    renderPage("caliber");
    await user.click(await screen.findByRole("button", { name: "Group by, Caliber" }));

    const menu = await screen.findByRole("menu");
    const labels = within(menu)
      .getAllByRole("menuitemradio")
      .map((item) => item.textContent);
    expect(labels).toEqual([
      "None",
      "Type",
      "Action",
      "Caliber",
      "Cartridge",
      "Make",
      "Origin",
      "Registered as",
      "Registered to",
      "How acquired",
      "Acquired from",
      "Storage location",
    ]);
    expect(within(menu).getByRole("group", { name: "Acquisition" })).toHaveTextContent(
      /How acquiredAcquired from/,
    );
    expect(within(menu).getByRole("group", { name: "The firearm" })).toHaveTextContent(
      /TypeActionCaliberCartridge/,
    );
    expect(within(menu).getByRole("group", { name: "Its maker" })).toHaveTextContent(/MakeOrigin/);
    expect(within(menu).getByRole("group", { name: "Registration" })).toHaveTextContent(
      /Registered asRegistered to/,
    );
    const checked = within(menu)
      .getAllByRole("menuitemradio")
      .filter((item) => item.getAttribute("aria-checked") === "true");
    expect(checked.map((item) => item.textContent)).toEqual(["Caliber"]);
  });

  // 001 US2-2: the page regroups by the chosen item, and None ungroups.
  // 004 US1-6, 005 US2-9: choosing Cartridge or Registered as regroups
  it("regroups by the chosen item", async () => {
    const user = userEvent.setup();
    const changes = renderPage("caliber");
    await user.click(await screen.findByRole("button", { name: "Group by, Caliber" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Registered as" }));

    expect(changes).toHaveLength(1);
    expect(changes[0].groupBy).toBe("registered_as");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
  });

  it("chooses None to ungroup", async () => {
    const user = userEvent.setup();
    const changes = renderPage("make");
    await user.click(await screen.findByRole("button", { name: "Group by, Make" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "None" }));
    expect(changes[0].groupBy).toBeUndefined();
  });

  it("changes nothing on Escape", async () => {
    const user = userEvent.setup();
    const changes = renderPage("caliber");
    const trigger = await screen.findByRole("button", { name: "Group by, Caliber" });
    await user.click(trigger);
    await screen.findByRole("menu");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(changes).toEqual([]);
    expect(trigger).toHaveFocus();
  });

  it("keeps List and Tiles as a segmented control", async () => {
    renderPage();
    const view = await screen.findByRole("radiogroup", { name: "View" });
    expect(within(view).getAllByRole("radio")).toHaveLength(2);
  });
});

describe("the Sort by menu (022 contracts/ui-sort.md §1)", () => {
  const glock = { ...summary, id: 2, make: "Glock", model: "19", estimatedValue: 550 };
  const sortedByDate = [
    { ...glock, sortValue: "2024-11-15" },
    { ...summary, sortValue: "2019-03-02" },
    { ...summary, id: 3, make: "Ruger", model: "10/22" },
  ];

  beforeEach(() => {
    listFirearms
      .mockReset()
      .mockResolvedValue({ groups: [{ key: "All", firearms: [summary, glock] }] });
  });

  it("follows Group by and starts at Make & model, A to Z", async () => {
    renderPage();
    const sortBy = await screen.findByRole("button", { name: "Sort by, Make & model, a to z" });
    const groupBy = screen.getByRole("button", { name: "Group by, None" });
    expect(groupBy.compareDocumentPosition(sortBy) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  // 022 US1-1: the page asks for the chosen order and keeps it in its state.
  it("sends the sort and changes the browse state when one is chosen", async () => {
    const user = userEvent.setup();
    const changes = renderPage(undefined, collection, {
      sort: { by: "estimated_value", direction: "asc" },
    });
    await waitFor(() =>
      expect(listFirearms).toHaveBeenCalledWith(
        expect.objectContaining({ sort: { by: "estimated_value", direction: "asc" } }),
      ),
    );
    await user.click(screen.getByRole("button", { name: "Sort by, Est. value, lowest first" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Date acquired" }));
    expect(changes.at(-1)?.sort).toEqual({ by: "acquisition_date", direction: "desc" });
  });

  // 022 US3-4, FR-010
  it("keeps the sort when the grouping, the view or the search changes", async () => {
    const user = userEvent.setup();
    const sort = { by: "estimated_value", direction: "desc" } as const;
    const changes = renderPage(undefined, collection, { sort });
    await user.click(await screen.findByRole("button", { name: "Group by, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Type" }));
    await user.click(screen.getByRole("radio", { name: "Tiles" }));
    await user.type(screen.getByRole("searchbox"), "c");
    expect(changes.length).toBeGreaterThanOrEqual(3);
    for (const change of changes) expect(change.sort).toEqual(sort);
  });

  // 022 US1-4, US2-7, FR-007, FR-011: both layouts show the same order and line.
  it("shows the fetched order and its line alike in the list and in tiles", async () => {
    listFirearms
      .mockReset()
      .mockResolvedValue({ groups: [{ key: "All", firearms: sortedByDate }] });
    const sort = { by: "acquisition_date", direction: "desc" } as const;
    for (const view of ["list", "tile"] as const) {
      const { unmount } = renderWith(view, sort);
      await screen.findByText("Acquired Nov 15, 2024");
      expect(screen.getByText("Acquired Mar 2, 2019")).toBeVisible();
      const names = screen
        .getAllByText(/^(Glock 19|Colt Python|Ruger 10\/22)$/)
        .map((name) => name.textContent);
      expect(names).toEqual(["Glock 19", "Colt Python", "Ruger 10/22"]);
      expect(screen.queryAllByText(/^Acquired/)).toHaveLength(2);
      unmount();
    }
  });

  // 023 FR-012: sorted by a date, each record shows that date, in both layouts,
  // after any other sort line, and the other date only while it's filtered.
  it("shows each record's date while sorted by it, in the list and in tiles", async () => {
    listFirearms.mockReset().mockResolvedValue({
      groups: [
        {
          key: "All",
          firearms: [
            { ...summary, id: 81, model: "Never", estimatedValue: 500, verifiedOn: null },
            { ...summary, id: 82, model: "Checked", estimatedValue: 500, verifiedOn: "2025-08-14" },
          ],
        },
      ],
    });
    const sort = { by: "verified_on", direction: "asc" } as const;
    for (const view of ["list", "tile"] as const) {
      const { unmount } = renderWith(view, sort);
      expect(await screen.findByText("Never verified")).toBeInTheDocument();
      expect(screen.getByText("Verified Aug 14, 2025")).toBeInTheDocument();
      expect(screen.queryByText(/^Value updated|^Value date/)).not.toBeInTheDocument();
      unmount();
    }
  });

  function renderWith(view: BrowseState["view"], sort: BrowseState["sort"]) {
    return render(
      <CollectionContext.Provider value={collection}>
        <CollectionPage
          browse={{
            storageLocation: "any",
            query: "",
            groupBy: undefined,
            includeDisposed: false,
            photos: "any",
            documents: "any",
            valueUpdated: "any",
            lastVerified: "any",
            view,
            sort,
          }}
          onBrowseChange={() => {}}
        />
      </CollectionContext.Provider>,
    );
  }
});

// 001 US3-7 and US3-14: the collection's coverage summary (039 FR-004) names a
// policy the backend flags as expiring, and leaves out one whose warning is
// suppressed because another blanket policy takes over.
describe("the coverage summary's expiring policies (001 FR-028)", () => {
  beforeEach(() => {
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "All", firearms: [summary] }] });
  });

  const policyEndingIn = (id: number, name: string, days: number): InsurancePolicy => {
    const end = new Date();
    end.setDate(end.getDate() + days);
    return {
      coversEveryStorageLocation: true,
      storageLocationIds: [],
      id,
      name,
      policyNumber: `P-${id}`,
      insuranceCompany: "Acme",
      companyContact: null,
      agentName: null,
      agentContact: null,
      notes: null,
      blanketCoverageLimit: 10_000,
      limitPerRecord: 10_000,
      mountedAccessoriesShareLimit: false,
      coversUnattachedAccessories: true,
      effectiveStartDate: "2020-01-01",
      effectiveEndDate: toIso(end.getFullYear(), end.getMonth() + 1, end.getDate()),
      createdAt: "",
      updatedAt: "",
      isInForce: true,
      isExpired: false,
      isExpiringSoon: true,
      expiringWarning: true,
      expiredWarning: false,
    };
  };

  it("names a policy expiring within 30 days and leaves out one a successor takes over from", async () => {
    const expiring = policyEndingIn(1, "Homeowner's blanket", 10);
    const renewed = { ...policyEndingIn(2, "Old floater", 12), expiringWarning: false };
    renderPage(undefined, { ...collection, policies: [expiring, renewed] });

    await screen.findByRole("button", { name: "Review insurance" });
    const summary = document.querySelector<HTMLElement>(".hd-summary")!;
    expect(summary).toHaveTextContent("“Homeowner's blanket” expires in 10 days");
    expect(summary).not.toHaveTextContent("Old floater");
  });

  it("shows no notice when the only expiring policy has a successor", async () => {
    const renewed = { ...policyEndingIn(2, "Old floater", 12), expiringWarning: false };
    renderPage(undefined, { ...collection, policies: [renewed] });

    await screen.findByRole("button", { name: "Group by, None" });
    expect(document.querySelector(".hd-summary__notice")).toBeNull();
  });

  // 039 FR-003: the summary counts accessories, so a collection with no
  // firearm still opens with it, over the "Start the record" block.
  describe("with no firearm (039 FR-003)", () => {
    const sling: AccessorySummary = {
      storageLocationId: null,
      id: 3,
      accessoryKindId: 10,
      kindName: "Sling",
      genericThumbnailKey: "sling",
      make: "Magpul",
      model: "MS1",
      serialNumber: null,
      caliber: null,
      cartridge: null,
      status: "active",
      thumbnailPhotoId: null,
      estimatedValue: 180,
      valueUpdatedOn: null,
      verifiedOn: null,
      valueOverdue: false,
      verificationDue: false,
      insuranceWarning: "uninsured",
      insurancePolicyId: null,
      scheduledCoverageAmount: null,
      mountedOn: null,
      mountedCounts: { firearms: 0, accessories: 0 },
    };
    const ended = {
      ...policyEndingIn(1, "Cabin Policy", -10),
      expiringWarning: false,
      expiredWarning: true,
    };

    const emptyOfFirearms = (state: Partial<CollectionState>) =>
      renderPage(undefined, { ...collection, firearms: [], firearmsById: new Map(), ...state });

    const expectTheStartBlock = () => {
      expect(screen.getByRole("heading", { name: "Start the record" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Add firearm" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Import a spreadsheet" })).toBeInTheDocument();
    };

    beforeEach(() => {
      listFirearms.mockReset().mockResolvedValue({ groups: [] });
    });

    it("shows a valued accessory in the summary", () => {
      emptyOfFirearms({ accessories: [sling] });

      expect(document.querySelector(".hd-summary__legend")).toHaveTextContent(
        "Uninsured$1801 accessory",
      );
      expectTheStartBlock();
    });

    it("shows an expired policy's notice with no valued record", () => {
      emptyOfFirearms({ policies: [ended] });

      expect(document.querySelector(".hd-summary__notice")).toHaveTextContent(
        "“Cabin Policy” has expired",
      );
      expectTheStartBlock();
    });

    it("shows no summary for an accessory with no value and no policy", () => {
      emptyOfFirearms({ accessories: [{ ...sling, estimatedValue: null }] });

      expectTheStartBlock();
      expect(document.querySelector(".hd-summary")).toBeNull();
    });

    it("shows no summary with nothing recorded", () => {
      emptyOfFirearms({});

      expectTheStartBlock();
      expect(document.querySelector(".hd-summary")).toBeNull();
    });
  });
});

// Issue #51, #109, constitution IV: with thousands of firearms only the rows
// near the viewport are drawn. Drawing them all made every batch, tick and
// regrouping cost seconds at 5,000 to 10,000 rows. (The window itself, under a
// scroll, is GroupedTable.window.test.tsx's.)
describe("with thousands of firearms", () => {
  const many = Array.from({ length: 400 }, (_, i) => ({
    ...summary,
    id: 100 + i,
    model: `Model ${i}`,
  }));
  // The rows drawn, less the heading row. Counted as elements: a role query on
  // hundreds of rows is most of these tests' time.
  const rowCount = () => document.querySelectorAll("tr.hd-row").length;
  const WINDOW = 90;

  function renderMany() {
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "All", firearms: many }] });
    let regroup: (groupBy: BrowseState["groupBy"]) => void = () => {};
    function Harness() {
      const [browse, setBrowse] = useState<BrowseState>({
        storageLocation: "any",
        query: "",
        groupBy: undefined,
        includeDisposed: false,
        photos: "any",
        documents: "any",
        sort: DEFAULT_SORT,
        valueUpdated: "any",
        lastVerified: "any",
        view: "list",
      });
      regroup = (groupBy) => setBrowse((current) => ({ ...current, groupBy }));
      return (
        <CollectionContext.Provider value={{ ...collection, firearms: many }}>
          <CollectionPage browse={browse} onBrowseChange={setBrowse} />
        </CollectionContext.Provider>
      );
    }
    render(<Harness />);
    return (groupBy: BrowseState["groupBy"]) => act(() => regroup(groupBy));
  }

  it("draws only the rows near the top, and a spacer for the rest", async () => {
    thumbnailRendered.mockClear();
    renderMany();
    await screen.findByText("Colt Model 0");

    expect(rowCount()).toBeLessThanOrEqual(WINDOW);
    expect(thumbnailRendered.mock.calls.length).toBeLessThanOrEqual(WINDOW);
    expect(document.querySelectorAll(".hd-spacer")).toHaveLength(1);
    expect(screen.getByRole("table")).toHaveAttribute("aria-rowcount", "401");
    expect(screen.queryByText("Colt Model 399")).not.toBeInTheDocument();
  });

  // 023 FR-007: ticking a box used to render every row already mounted.
  it("renders only the row whose box is ticked", async () => {
    renderMany();
    await screen.findByText("Colt Model 0");
    thumbnailRendered.mockClear();
    const box = document.querySelector("tr [role=checkbox]") as HTMLElement;

    fireEvent.click(box);

    expect(box).toHaveAttribute("aria-checked", "true");
    expect(thumbnailRendered).toHaveBeenCalledTimes(1);
  });

  it("draws no more than a window of rows when the grouping changes", async () => {
    const regroup = renderMany();
    await screen.findByText("Colt Model 0");
    // The new list is still being fetched.
    listFirearms.mockReturnValue(new Promise(() => {}));
    thumbnailRendered.mockClear();

    regroup("type");

    expect(rowCount()).toBeLessThanOrEqual(WINDOW);
    expect(thumbnailRendered.mock.calls.length).toBeLessThanOrEqual(WINDOW);
  });
});

// ------------------------------------------------------------- 021 filters

const sold: FirearmSummary = {
  ...summary,
  id: 3,
  make: "Mossberg",
  model: "500",
  status: "disposed",
};
const photographed: FirearmSummary = {
  ...summary,
  id: 2,
  make: "Colt",
  model: "M1911A1",
  thumbnailPhotoId: 7,
  estimatedValue: 2_400,
};
const filtered: CollectionState = {
  ...collection,
  firearms: [summary, photographed, sold],
  firearmsById: new Map([summary, photographed, sold].map((f) => [f.id, f])),
  summary: { collectionTotal: 16_735 } as CollectionState["summary"],
};

/** The page over its own browse state, with `list_firearms` answered by
 * `respond`; returns every state it handed back. */
function renderFiltered(
  initial: Partial<BrowseState>,
  respond: (input: { query?: string; photos?: string; includeDisposed?: boolean }) => {
    groups: { key: string; firearms: FirearmSummary[] }[];
    shownValue: number;
  },
  state: CollectionState = filtered,
) {
  listFirearms.mockReset().mockImplementation(async (input) => respond(input));
  const changes: BrowseState[] = [];
  function Harness() {
    const [browse, setBrowse] = useState<BrowseState>({
      query: "",
      groupBy: undefined,
      includeDisposed: false,
      photos: "any",
      documents: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
      view: "list",
      sort: DEFAULT_SORT,
      ...initial,
    });
    return (
      <CollectionContext.Provider value={state}>
        <CollectionPage
          browse={browse}
          onBrowseChange={(next) => {
            changes.push(next);
            setBrowse(next);
          }}
        />
      </CollectionContext.Provider>
    );
  }
  render(<Harness />);
  return changes;
}

/** Answers as the backend would for the fixtures above. */
function backend(input: { query?: string; photos?: string; includeDisposed?: boolean }) {
  const firearms = ([summary, photographed, sold] as FirearmSummary[]).filter(
    (f) =>
      (input.includeDisposed || f.status === "active") &&
      (!input.photos ||
        input.photos === "any" ||
        (input.photos === "with") === (f.thumbnailPhotoId !== null)) &&
      (!input.query || `${f.make} ${f.model}`.toLowerCase().includes(input.query.toLowerCase())),
  );
  const shownValue = firearms
    .filter((f) => f.status === "active")
    .reduce((n, f) => n + (f.estimatedValue ?? 0), 0);
  return { groups: firearms.length ? [{ key: "All", firearms }] : [], shownValue };
}

const heading = () =>
  (document.querySelector(".hd-page-sub")?.textContent ?? "").replace(/\s+/g, " ").trim();

describe("the Filter menu (021 FR-001, contracts/ui-filters.md §1, §2)", () => {
  it("takes the place of the Show disposed box, after Group by", async () => {
    renderFiltered({}, backend);
    const filter = await screen.findByRole("button", { name: "Filter, None" });
    expect(screen.queryByRole("checkbox", { name: "Show disposed" })).not.toBeInTheDocument();
    const groupBy = screen.getByRole("button", { name: "Group by, None" });
    expect(groupBy.compareDocumentPosition(filter) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  // 021 US1-1, US1-2
  it("asks for the firearms without photos and shows them in list and tile views", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({}, backend);
    await user.click(await screen.findByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Without photos" }));

    expect(changes.at(-1)?.photos).toBe("without");
    await waitFor(() =>
      expect(listFirearms).toHaveBeenLastCalledWith(expect.objectContaining({ photos: "without" })),
    );
    expect(await screen.findByRole("button", { name: "Filter, 1 on" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Colt M1911A1")).not.toBeInTheDocument());
    expect(screen.getByText("Colt Python")).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Tiles" }));
    expect(await screen.findByText("Colt Python")).toBeInTheDocument();
    expect(screen.queryByText("Colt M1911A1")).not.toBeInTheDocument();
  });
});

describe("Reset all (021 FR-007, US3-5, US3-6)", () => {
  it("is absent while there is no search and every filter is at its default", async () => {
    renderFiltered({ includeDisposed: false, photos: "any" }, backend);
    await screen.findByText("Colt Python");
    expect(screen.queryByRole("button", { name: "Reset all" })).not.toBeInTheDocument();
  });

  it.each([
    ["a search alone", { query: "colt" }],
    ["a photo filter alone", { photos: "without" as const }],
    ["shown disposed firearms alone", { includeDisposed: true }],
    ["a search and filters", { query: "colt", photos: "with" as const, includeDisposed: true }],
  ])("clears %s in one click, keeping the grouping and view", async (_, initial) => {
    const user = userEvent.setup();
    const changes = renderFiltered({ ...initial, groupBy: "make", view: "tile" }, backend);
    await user.click(await screen.findByRole("button", { name: "Reset all" }));

    expect(changes.at(-1)).toEqual({
      query: "",
      groupBy: "make",
      includeDisposed: false,
      photos: "any",
      documents: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
      view: "tile",
      sort: DEFAULT_SORT,
    });
    expect(screen.queryByRole("button", { name: "Reset all" })).not.toBeInTheDocument();
  });

  // 022 FR-010: Reset all clears the search and the filters, never the sort.
  it("leaves the sort as it is", async () => {
    const user = userEvent.setup();
    const sort = { by: "estimated_value", direction: "desc" } as const;
    const changes = renderFiltered({ query: "colt", photos: "with", sort }, backend);
    await user.click(await screen.findByRole("button", { name: "Reset all" }));

    expect(changes.at(-1)).toMatchObject({ query: "", photos: "any", sort });
    expect(
      screen.getByRole("button", { name: "Sort by, Est. value, highest first" }),
    ).toBeVisible();
  });

  it("leaves the filters on when only the search is cleared", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({ query: "colt", photos: "with" }, backend);
    await user.click(await screen.findByRole("button", { name: "Clear search" }));
    expect(changes.at(-1)).toMatchObject({ query: "", photos: "with" });
  });
});

describe("an empty filtered list (021 FR-007, US3-7, contracts/ui-filters.md §5)", () => {
  it("says no firearms match the filters and offers to reset them and to include disposed ones", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({ photos: "with" }, () => ({ groups: [], shownValue: 0 }));

    expect(await screen.findByText("No firearms match the filters.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Include 1 disposed firearm" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(changes.at(-1)).toMatchObject({ query: "", includeDisposed: false, photos: "any" });
  });

  it("adds Reset filters under a search's own text while a filter is on", async () => {
    renderFiltered({ query: "zzz", photos: "with" }, () => ({ groups: [], shownValue: 0 }));
    expect(await screen.findByText(/Search looks through every field/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reset filters" })).toBeInTheDocument();
  });
});

describe("the heading follows a narrowed list (021 FR-009, US4)", () => {
  // 021 US4-1
  it("counts the active firearms shown and their value, of the collection's", async () => {
    renderFiltered({ photos: "with" }, backend);
    await waitFor(() =>
      expect(heading()).toBe(
        "1 of 2 firearms · $2,400 of $16,735 estimated replacement value · 1 disposed",
      ),
    );
  });

  // 021 US4-2
  it("follows a search the same way", async () => {
    renderFiltered({ query: "Python" }, backend);
    await waitFor(() =>
      expect(heading()).toBe(
        "1 of 2 firearms · $1,250 of $16,735 estimated replacement value · 1 disposed",
      ),
    );
  });

  // 021 US4-3, US4-4
  it("reads as today with no search and Photos: Any, disposed firearms shown or not", async () => {
    renderFiltered({ includeDisposed: true }, backend);
    await screen.findByText("Mossberg 500");
    expect(heading()).toBe("2 firearms · $16,735 estimated replacement value · 1 disposed");
  });

  // 021 US4-4
  it("counts no disposed firearm shown in the shown count", async () => {
    renderFiltered({ includeDisposed: true, photos: "without" }, backend);
    await screen.findByText("Mossberg 500");
    expect(heading()).toBe(
      "1 of 2 firearms · $1,250 of $16,735 estimated replacement value · 1 disposed",
    );
  });

  // 021 US4-5, FR-011
  it("keeps the coverage summary's count of the whole collection", async () => {
    const uninsured = { ...summary, insuranceWarning: "uninsured" as const };
    renderFiltered({ photos: "with" }, backend, {
      ...filtered,
      firearms: [uninsured, photographed, sold],
    });
    await waitFor(() => expect(heading()).toMatch(/^1 of 2 firearms/));
    expect(document.querySelector(".hd-summary__legend")).toHaveTextContent(
      "Uninsured$1,2501 firearm",
    );
  });
});

// 023 FR-007 (023 contracts/ui-review-dates.md §4).
describe("CollectionPage row selection (023 US3-2, US3-7, US3-8)", () => {
  const python = { ...summary, id: 1 };
  const anaconda = { ...summary, id: 2, model: "Anaconda", serialNumber: "V2" };
  beforeEach(() => {
    listFirearms
      .mockReset()
      .mockResolvedValue({ groups: [{ key: "All", firearms: [python, anaconda] }] });
  });

  function Harness({ open }: { open: (route: unknown) => void }) {
    const [browse, setBrowse] = useState<BrowseState>({
      storageLocation: "any",
      query: "",
      groupBy: undefined,
      includeDisposed: false,
      photos: "any",
      documents: "any",
      valueUpdated: "any",
      lastVerified: "any",
      sort: DEFAULT_SORT,
      view: "list",
    });
    return (
      <CollectionContext.Provider value={collection}>
        <NavigationContext.Provider
          value={{
            route: { page: "collection" },
            navigate: () => {},
            open,
            back: null,
            openDialog: () => {},
          }}
        >
          <CollectionPage browse={browse} onBrowseChange={setBrowse} />
        </NavigationContext.Provider>
      </CollectionContext.Provider>
    );
  }

  it("selects a row from its box, by mouse or Space, without opening the record", async () => {
    const user = userEvent.setup();
    const open = vi.fn();
    render(<Harness open={open} />);

    await user.click(await screen.findByRole("checkbox", { name: "Select Colt Python" }));
    expect(open).not.toHaveBeenCalled();
    expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent("1 selected");

    screen.getByRole("checkbox", { name: "Select Colt Anaconda" }).focus();
    await user.keyboard(" ");
    expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent("2 selected");
    expect(open).not.toHaveBeenCalled();
  });

  it("keeps the selection when the view changes, with a box on each tile (023 US3-8)", async () => {
    const user = userEvent.setup();
    render(<Harness open={vi.fn()} />);

    await user.click(await screen.findByRole("checkbox", { name: "Select Colt Python" }));
    await user.click(screen.getByRole("radio", { name: "Tiles" }));
    expect(await screen.findByRole("checkbox", { name: "Select Colt Python" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Select Colt Anaconda" })).not.toBeChecked();
    expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent("1 selected");
  });
});

// 023 FR-012, FR-014, FR-015 (023 contracts/ui-review-dates.md §5, §6).
describe("CollectionPage date filters (023 US2-1, US2-4)", () => {
  const old = {
    ...summary,
    estimatedValue: 900,
    valueUpdatedOn: "2024-02-02",
    verifiedOn: null,
    valueOverdue: true,
    verificationDue: false,
  };

  it("lists by the date filter, shows each record's date, and Reset all clears it", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({ valueUpdated: "over" }, () => ({
      groups: [{ key: "All", firearms: [old] }],
      shownValue: 900,
    }));
    await waitFor(() =>
      expect(listFirearms).toHaveBeenCalledWith(
        expect.objectContaining({ valueUpdated: "over", lastVerified: "any" }),
      ),
    );
    expect(await screen.findByText("Value updated Feb 2, 2024")).toBeInTheDocument();
    expect(screen.queryByText("Never verified")).not.toBeInTheDocument();
    // 021 FR-009: the heading follows the narrowed list.
    expect(document.querySelector(".hd-page-sub")).toHaveTextContent(/1 of \d+ firearms?/);

    await user.click(screen.getByRole("button", { name: "Reset all" }));
    expect(changes.at(-1)).toMatchObject({ valueUpdated: "any", lastVerified: "any", query: "" });
  });

  it("shows the verification line while filtered by Last verified", async () => {
    renderFiltered({ lastVerified: "over" }, () => ({
      groups: [{ key: "All", firearms: [old] }],
      shownValue: 900,
    }));
    expect(await screen.findByText("Never verified")).toBeInTheDocument();
    expect(screen.queryByText(/^Value updated/)).not.toBeInTheDocument();
  });
});

// 039 FR-009 to FR-011: a date past the database's period is marked on its
// row and tile with a clock and the overdue ground, while the list is sorted
// or filtered by that date; a date within it, and every other list, stay quiet.
describe("CollectionPage overdue dates (039 US3)", () => {
  const records = [
    {
      ...summary,
      id: 91,
      model: "Stale",
      estimatedValue: 500,
      valueUpdatedOn: "2020-01-01",
      valueOverdue: true,
      verifiedOn: null,
      verificationDue: true,
    },
    {
      ...summary,
      id: 92,
      model: "Fresh",
      estimatedValue: 500,
      valueUpdatedOn: "2026-12-01",
      valueOverdue: false,
      verifiedOn: "2026-12-01",
      verificationDue: false,
    },
    {
      ...summary,
      id: 93,
      model: "Unvalued",
      estimatedValue: null,
      valueOverdue: false,
      verifiedOn: "2026-12-01",
      verificationDue: false,
    },
  ];
  const showWith = (view: BrowseState["view"], sort: BrowseState["sort"]) =>
    renderPage(undefined, collection, { view, sort });
  const overdue = () => [...document.querySelectorAll(".hd-mountline--overdue")];

  beforeEach(() => {
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "All", firearms: records }] });
  });

  it.each(["list", "tile"] as const)(
    "marks only the verification dates past the period when sorted by Last verified, in a %s",
    async (view) => {
      showWith(view, { by: "verified_on", direction: "asc" });
      expect(await screen.findByText("Never verified")).toBeInTheDocument();
      expect(overdue()).toHaveLength(1);
      expect(overdue()[0]).toHaveTextContent("Never verified, due for a check");
      expect(overdue()[0].querySelector("svg")).not.toBeNull();
      expect(screen.getAllByText("Verified Dec 1, 2026")[0]).not.toHaveClass(
        "hd-mountline--overdue",
      );
    },
  );

  it.each(["list", "tile"] as const)(
    "marks only the value dates past the period when sorted by Value updated, in a %s",
    async (view) => {
      showWith(view, { by: "value_updated_on", direction: "asc" });
      expect(await screen.findByText("Value updated Jan 1, 2020")).toBeInTheDocument();
      expect(overdue()).toHaveLength(1);
      expect(overdue()[0]).toHaveTextContent("Value updated Jan 1, 2020, out of date");
      // 023 FR-012: a record with no value shows no value line, so nothing to mark.
      expect(screen.getAllByText(/^Value updated [A-Z]|^Value date/)).toHaveLength(2);
    },
  );

  it("marks a date while filtered by it, and nothing when the list is not sorted or filtered by one", async () => {
    renderFiltered({ lastVerified: "over" }, () => ({
      groups: [{ key: "All", firearms: records }],
      shownValue: 1000,
    }));
    expect(await screen.findByText("Never verified")).toBeInTheDocument();
    expect(overdue()).toHaveLength(1);
    cleanup();

    renderPage(undefined, collection, { view: "list", sort: DEFAULT_SORT });
    await screen.findByRole("checkbox", { name: "Select Colt Stale" });
    expect(overdue()).toHaveLength(0);
    expect(screen.queryByText("Never verified")).not.toBeInTheDocument();
  });
});

// ------------------------------------------------------------- 034 documents

/** Answers as the backend would when only M1911A1 (id 2) has documents. */
function documentsBackend(input: {
  query?: string;
  documents?: string;
  includeDisposed?: boolean;
}) {
  const firearms = ([summary, photographed, sold] as FirearmSummary[]).filter(
    (f) =>
      (input.includeDisposed || f.status === "active") &&
      (!input.documents ||
        input.documents === "any" ||
        (input.documents === "with") === (f.id === 2)),
  );
  const shownValue = firearms
    .filter((f) => f.status === "active")
    .reduce((n, f) => n + (f.estimatedValue ?? 0), 0);
  return { groups: firearms.length ? [{ key: "All", firearms }] : [], shownValue };
}

describe("the Documents filter (034 FR-001, FR-006 to FR-009)", () => {
  // 034 US1-1, US1-2
  it("asks for the firearms without documents and shows them in list and tile views", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({}, documentsBackend);
    await user.click(await screen.findByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Without documents" }));

    expect(changes.at(-1)?.documents).toBe("without");
    await waitFor(() =>
      expect(listFirearms).toHaveBeenLastCalledWith(
        expect.objectContaining({ documents: "without" }),
      ),
    );
    expect(await screen.findByRole("button", { name: "Filter, 1 on" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Colt M1911A1")).not.toBeInTheDocument());
    expect(screen.getByText("Colt Python")).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: "Tiles" }));
    expect(await screen.findByText("Colt Python")).toBeInTheDocument();
    expect(screen.queryByText("Colt M1911A1")).not.toBeInTheDocument();
  });

  // 034 US3-4
  it("is put back to Any by Reset all with the other filters, leaving the grouping, sort and view", async () => {
    const user = userEvent.setup();
    const sort = { by: "estimated_value", direction: "desc" } as const;
    const changes = renderFiltered(
      {
        documents: "with",
        photos: "with",
        includeDisposed: true,
        groupBy: "make",
        view: "tile",
        sort,
      },
      documentsBackend,
    );
    await user.click(await screen.findByRole("button", { name: "Reset all" }));

    expect(changes.at(-1)).toEqual({
      query: "",
      groupBy: "make",
      includeDisposed: false,
      photos: "any",
      documents: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
      view: "tile",
      sort,
    });
  });

  // 034 US3-5
  it("stays on when only the search is cleared", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({ query: "colt", documents: "with" }, documentsBackend);
    await user.click(await screen.findByRole("button", { name: "Clear search" }));
    expect(changes.at(-1)).toMatchObject({ query: "", documents: "with" });
  });

  // 034 US3-6
  it("says no firearms match the filters and offers Reset filters", async () => {
    const user = userEvent.setup();
    const changes = renderFiltered({ documents: "with" }, () => ({ groups: [], shownValue: 0 }));

    expect(await screen.findByText("No firearms match the filters.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(changes.at(-1)).toMatchObject({ documents: "any" });
  });

  // 034 US4-1, US4-2
  it("narrows the heading to the shown count and value, and leaves it as today at Any", async () => {
    renderFiltered({ documents: "with" }, documentsBackend);
    await waitFor(() =>
      expect(heading()).toBe(
        "1 of 2 firearms · $2,400 of $16,735 estimated replacement value · 1 disposed",
      ),
    );
    cleanup();

    renderFiltered({}, documentsBackend);
    await waitFor(() =>
      expect(heading()).toBe("2 firearms · $16,735 estimated replacement value · 1 disposed"),
    );
  });
});

// 036 US1-1, US2-1, US2-2, US2-4, FR-001, FR-002: the run is the list's records.
describe("the Audit button over the list", () => {
  function Steps() {
    const run = useAudit().run("firearm");
    return <output>{run?.steps.map((s) => s.id).join(",")}</output>;
  }

  it("walks the narrowed list's active firearms in its order, before Slideshow", async () => {
    const user = userEvent.setup();
    const open = vi.fn();
    listFirearms.mockReset().mockResolvedValue({
      groups: [
        { key: "Ruger", firearms: [{ ...summary, id: 3 }] },
        {
          key: "Colt",
          firearms: [{ ...summary, id: 4, status: "disposed" }, summary],
        },
      ],
      shownValue: 0,
    });
    render(
      <CollectionContext.Provider value={collection}>
        <NavigationContext.Provider
          value={{
            route: { page: "collection" },
            navigate: () => {},
            open,
            back: null,
            openDialog: () => {},
          }}
        >
          <AuditProvider>
            <CollectionPage
              browse={{
                storageLocation: "any",
                query: "ru",
                groupBy: "make",
                includeDisposed: true,
                photos: "any",
                documents: "any",
                valueUpdated: "any",
                lastVerified: "any",
                view: "list",
                sort: DEFAULT_SORT,
              }}
              onBrowseChange={() => {}}
            />
            <Steps />
          </AuditProvider>
        </NavigationContext.Provider>
      </CollectionContext.Provider>,
    );
    await waitFor(() => expect(listFirearms).toHaveBeenCalled());
    const audit = screen.getByRole("button", { name: "Audit" });
    expect(
      audit.compareDocumentPosition(screen.getByRole("button", { name: "Slideshow" })) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    // Until the list arrives there is nothing to walk.
    await waitFor(async () => {
      await user.click(screen.getByRole("button", { name: /^(Audit|Start over)$/ }));
      expect(open).toHaveBeenCalledWith({ page: "audit", kind: "firearm" });
    });
    expect(document.querySelector("output")).toHaveTextContent(/^3,1$/);
  });
});
