import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { ACCESSORY_KINDS } from "../../test/collectionFixtures";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import { AccessoriesPage } from "./AccessoriesPage";
import { AuditProvider } from "../audit/AuditProvider";
import { useAudit } from "../audit/auditContext";
import type { RecordLabel } from "../mounts/types";
import { DEFAULT_SORT } from "../browse/types";
import type { ListSort } from "../browse/types";
import type { StorageLocationFilter } from "../locations/types";
import type {
  AccessoryGroup,
  AccessoryGroupBy,
  AccessorySummary,
  ListAccessoriesInput,
} from "./types";
import { render } from "../../test/sessionScope";

// 006 US1, 006 contracts/ui-accessories.md §2.
// This is the plain list and tiles, then the Mounted on column and tile line
// (006 US2, 006 contracts/ui-accessories.md §2), then search and grouping
// (006 US4, 006 contracts/ui-accessories.md §2).

const listAccessories = vi.fn();

vi.mock("./accessoriesService", () => ({
  listAccessories: (_scope: unknown, input: ListAccessoriesInput) => listAccessories(input),
}));
// The thumbnail talks to Tauri; it isn't under test. A record with no photo
// shows its kind's drawing, as the real one does; one with a photo shows an
// image.
// Each render of one is counted: a row's renders once for each time it does.
const thumbnailRendered = vi.hoisted(() => vi.fn());
vi.mock("../browse/FirearmThumbnail", async () => {
  const { TypeDrawing } = await import("../browse/TypeDrawing");
  return {
    FirearmThumbnail: ({
      thumbnailPhotoId,
      genericThumbnailKey,
    }: {
      thumbnailPhotoId: number | null;
      genericThumbnailKey: string;
    }) => {
      thumbnailRendered();
      return thumbnailPhotoId == null ? (
        <TypeDrawing typeKey={genericThumbnailKey} />
      ) : (
        <img alt="" data-testid="photo-thumbnail" data-photo-id={thumbnailPhotoId} />
      );
    },
  };
});

function summary(overrides: Partial<AccessorySummary>): AccessorySummary {
  return {
    storageLocationId: null,
    id: 1,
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
    estimatedValue: 1000,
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

const optic = summary({ id: 1 });
const magazine = summary({
  id: 2,
  accessoryKindId: 3,
  kindName: "Magazine",
  genericThumbnailKey: "magazine",
  make: "Walther",
  model: "P38",
  estimatedValue: 180,
});
const sling = summary({
  id: 3,
  accessoryKindId: 10,
  kindName: "Sling",
  genericThumbnailKey: "sling",
  make: "Magpul",
  model: "MS1",
  estimatedValue: null,
  insuranceWarning: "under_insured",
});
const disposedLight = summary({
  id: 4,
  accessoryKindId: 2,
  kindName: "Light or laser",
  genericThumbnailKey: "light",
  make: "SureFire",
  model: "M600",
  status: "disposed",
  estimatedValue: 250,
});

const ALL = [optic, magazine, sling, disposedLight];

function groupOf(accessories: AccessorySummary[]): { groups: AccessoryGroup[] } {
  return { groups: accessories.length ? [{ key: "All", host: null, accessories }] : [] };
}

function collectionWith(accessories: AccessorySummary[]): CollectionState {
  return {
    firearms: [],
    firearmsById: new Map(),
    accessories,
    accessoriesById: new Map(accessories.map((a) => [a.id, a])),
    summary: null,
    policies: [],
    policiesById: new Map(),
    accessoryKinds: { kinds: ACCESSORY_KINDS },
    accessoryKindsFailed: false,
    loaded: true,
    error: null,
    revision: 1,
    refresh: async () => {},
  } as unknown as CollectionState;
}

type Browse = {
  query: string;
  groupBy: AccessoryGroupBy | undefined;
  includeDisposed: boolean;
  photos: "any" | "with" | "without";
  documents: "any" | "with" | "without";
  valueUpdated: "any" | "over";
  lastVerified: "any" | "over";
  storageLocation: StorageLocationFilter;
  view: "list" | "tile";
  sort: ListSort;
};

const open = vi.fn();
const openDialog = vi.fn();

/** Renders the page with its remembered state held here, as the shell holds
 * it, so a change to it shows. */
function renderPage(
  initial: Partial<Browse> = {},
  {
    all = ALL,
    active = ALL.filter((a) => a.status === "active"),
    respond,
  }: {
    all?: AccessorySummary[];
    active?: AccessorySummary[];
    /** Answers `list_accessories` itself, for a test of search or grouping. */
    respond?: (input: ListAccessoriesInput) => { groups: AccessoryGroup[] };
  } = {},
) {
  listAccessories.mockImplementation(async (input: ListAccessoriesInput) =>
    respond ? respond(input) : groupOf(input.includeDisposed ? all : active),
  );
  const changes: Browse[] = [];
  function Harness() {
    const [browse, setBrowse] = useState<Browse>({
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
    const navigation: Navigation = {
      route: { page: "accessories" },
      navigate: () => {},
      open,
      back: null,
      openDialog,
    };
    return (
      <CollectionContext.Provider value={collectionWith(active)}>
        <NavigationContext.Provider value={navigation}>
          <AuditProvider>
            <AccessoriesPage
              browse={browse}
              onBrowseChange={(next: Browse) => {
                changes.push(next);
                setBrowse(next);
              }}
            />
            <AuditSteps />
          </AuditProvider>
        </NavigationContext.Provider>
      </CollectionContext.Provider>
    );
  }
  render(<Harness />);
  return changes;
}

/** The records of the runs held, to see what a page's Audit started. */
function AuditSteps() {
  const audit = useAudit();
  const ids = (kind: "firearm" | "accessory") =>
    audit
      .run(kind)
      ?.steps.map((s) => s.id)
      .join(",");
  return (
    <>
      <output data-testid="accessory-steps">{ids("accessory")}</output>
      <output data-testid="firearm-steps">{ids("firearm")}</output>
    </>
  );
}

const NAMES = {
  optic: "Leupold VX-5HD 3-15x44 · Optic",
  magazine: "Walther P38 · Magazine",
  sling: "Magpul MS1 · Sling",
  light: "SureFire M600 · Light or laser",
};

beforeEach(() => {
  listAccessories.mockReset();
  open.mockReset();
  openDialog.mockReset();
});

describe("AccessoriesPage controls (006 contracts/ui-accessories.md §2)", () => {
  // 021 FR-013: the disposed toggle is the Filter menu's, as on the collection page.
  it("has the collection page's List | Tiles switch, Filter menu and an Add accessory button", async () => {
    renderPage();

    await screen.findByText(NAMES.optic);
    const view = screen.getByRole("radiogroup", { name: "View" });
    expect(
      within(view)
        .getAllByRole("radio")
        // A radio input has no text of its own; its label does.
        .map((r) => r.closest("label")?.textContent),
    ).toEqual(["List", "Tiles"]);
    expect(within(view).getByRole("radio", { name: "List" })).toBeChecked();
    expect(screen.queryByRole("checkbox", { name: "Show disposed" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filter, None" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add accessory" })).toBeInTheDocument();
  });

  it("is titled Accessories", async () => {
    renderPage();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Accessories" }),
    ).toBeInTheDocument();
  });

  it("opens the add-accessory dialog from the Add accessory button", async () => {
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByRole("button", { name: "Add accessory" }));

    expect(openDialog).toHaveBeenCalledWith("addAccessory");
  });

  it("switches to tiles through the shared state", async () => {
    const user = userEvent.setup();
    const changes = renderPage();

    await screen.findByText(NAMES.optic);
    await user.click(screen.getByRole("radio", { name: "Tiles" }));

    expect(changes.at(-1)?.view).toBe("tile");
  });

  it("asks for disposed accessories only with Disposed accessories: Show", async () => {
    const user = userEvent.setup();
    const changes = renderPage();

    await screen.findByText(NAMES.optic);
    expect(listAccessories).toHaveBeenLastCalledWith(
      expect.objectContaining({ includeDisposed: false }),
    );
    expect(screen.queryByText(NAMES.light)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    const disposed = await screen.findByRole("group", { name: "Disposed accessories" });
    await user.click(within(disposed).getByRole("menuitemradio", { name: "Show" }));

    expect(changes.at(-1)?.includeDisposed).toBe(true);
    expect(await screen.findByText(NAMES.light)).toBeInTheDocument();
    expect(listAccessories).toHaveBeenLastCalledWith(
      expect.objectContaining({ includeDisposed: true }),
    );
  });

  it("marks a disposed accessory as the collection page does", async () => {
    renderPage({ includeDisposed: true });

    const row = (await screen.findByText(NAMES.light)).closest("tr")!;
    expect(row).toHaveClass("hd-row--disposed");
    expect(within(row).getByText("Disposed")).toBeInTheDocument();
  });
});

// 022 US5-2, FR-013, contracts/ui-sort.md §3, §4.
describe("AccessoriesPage Sort by menu (022 FR-013)", () => {
  it("follows Group by and offers the collection's fields less Year of manufacture", async () => {
    const user = userEvent.setup();
    renderPage();
    const sortBy = await screen.findByRole("button", { name: "Sort by, Make & model, a to z" });
    const groupBy = screen.getByRole("button", { name: /^Group by/ });
    expect(groupBy.compareDocumentPosition(sortBy) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    await user.click(sortBy);
    const fields = within(await screen.findByRole("group", { name: "Sort by" }))
      .getAllByRole("menuitemradio")
      .map((item) => item.textContent);
    expect(fields).toEqual([
      "Make & model",
      "Value",
      "Price paid",
      "Date acquired",
      "Date added",
      "Last changed",
      "Value updated",
      "Last verified",
    ]);
  });

  it("asks for the chosen sort and keeps it in the page's state", async () => {
    const user = userEvent.setup();
    const changes = renderPage();
    await user.click(await screen.findByRole("button", { name: /^Sort by/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Value" }));

    expect(changes.at(-1)?.sort).toEqual({ by: "estimated_value", direction: "desc" });
    await waitFor(() =>
      expect(listAccessories).toHaveBeenLastCalledWith(
        expect.objectContaining({ sort: { by: "estimated_value", direction: "desc" } }),
      ),
    );
  });

  it("shows the sorted value's line in the list and on the tile", async () => {
    const sort = { by: "acquisition_date", direction: "desc" } as const;
    const dated = { ...optic, sortValue: "2024-11-15" };
    for (const view of ["list", "tile"] as const) {
      const { unmount } = renderAccessories(view, sort, [dated, magazine]);
      expect(await screen.findByText("Acquired Nov 15, 2024")).toBeVisible();
      expect(screen.getAllByText(/^Acquired/)).toHaveLength(1);
      unmount();
    }
  });

  function renderAccessories(
    view: Browse["view"],
    sort: Browse["sort"],
    accessories: AccessorySummary[],
  ) {
    listAccessories.mockResolvedValue(groupOf(accessories));
    return render(
      <CollectionContext.Provider value={collectionWith(accessories)}>
        <AccessoriesPage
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

describe("AccessoriesPage list (006 contracts/ui-accessories.md §2)", () => {
  it("has the columns Accessory, Value and Coverage", async () => {
    renderPage();

    await screen.findByText(NAMES.optic);
    const headers = screen.getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(expect.arrayContaining(["Accessory", "Value", "Coverage"]));
    expect(headers.indexOf("Accessory")).toBeLessThan(headers.indexOf("Value"));
    expect(headers.indexOf("Value")).toBeLessThan(headers.indexOf("Coverage"));
  });

  // Issue #51: Coverage is the column a narrow window drops, as the collection
  // drops Type, whatever the grouping.
  it.each([undefined, "kind", "mounted_on"] as const)(
    "drops only Coverage in a narrow window, grouped by %s",
    async (groupBy) => {
      renderPage({ groupBy });

      await screen.findByText(NAMES.optic);
      const narrowHidden = screen
        .getAllByRole("columnheader")
        .filter((header) => header.classList.contains("hd-col--narrow-hidden"))
        .map((header) => header.textContent);
      expect(narrowHidden).toEqual(["Coverage"]);
    },
  );

  it("names each accessory by RecordName, as a link to its record", async () => {
    renderPage();

    expect(await screen.findByText(NAMES.optic)).toBeInTheDocument();
    expect(screen.getByText(NAMES.magazine)).toBeInTheDocument();
    expect(screen.getByText(NAMES.sling)).toBeInTheDocument();
    for (const name of [NAMES.optic, NAMES.magazine, NAMES.sling]) {
      expect(screen.getByText(name).closest("button, a")).not.toBeNull();
    }
  });

  it("opens an accessory's record through navigation.open, so Back returns here", async () => {
    const user = userEvent.setup();
    renderPage();

    await user.click((await screen.findByText(NAMES.magazine)).closest("button, a")!);

    expect(open).toHaveBeenCalledWith({ page: "accessory", id: 2, from: "accessories" });
  });

  it("shows each value in whole dollars", async () => {
    renderPage();

    const opticRow = (await screen.findByText(NAMES.optic)).closest("tr")!;
    expect(within(opticRow).getByText("$1,000")).toBeInTheDocument();
    const magazineRow = screen.getByText(NAMES.magazine).closest("tr")!;
    expect(within(magazineRow).getByText("$180")).toBeInTheDocument();
  });

  it("flags an under-insured accessory with the shared InsuranceWarningBadge", async () => {
    renderPage();

    const row = (await screen.findByText(NAMES.sling)).closest("tr")!;
    expect(within(row).getByText("Under-insured")).toBeInTheDocument();
    const quiet = screen.getByText(NAMES.optic).closest("tr")!;
    expect(within(quiet).queryByText("Under-insured")).not.toBeInTheDocument();
    expect(within(quiet).queryByText("Uninsured")).not.toBeInTheDocument();
  });

  it("flags an uninsured accessory", async () => {
    renderPage({}, { active: [summary({ id: 9, insuranceWarning: "uninsured" })] });

    const row = (await screen.findByText(NAMES.optic)).closest("tr")!;
    expect(within(row).getByText("Uninsured")).toBeInTheDocument();
  });

  it("shows a thumbnail beside each name: the photo, or the kind's drawing", async () => {
    renderPage(
      {},
      {
        active: [optic, summary({ id: 7, thumbnailPhotoId: 41, make: "Aimpoint", model: "T-2" })],
      },
    );

    const plain = (await screen.findByText(NAMES.optic)).closest("tr")!;
    expect(plain.querySelector('[data-drawing="optic"]')).not.toBeNull();
    const photo = screen.getByText("Aimpoint T-2 · Optic").closest("tr")!;
    expect(within(photo).getByTestId("photo-thumbnail")).toHaveAttribute("data-photo-id", "41");
    expect(photo.querySelector("[data-drawing]")).toBeNull();
  });
});

describe("AccessoriesPage tiles (006 contracts/ui-accessories.md §2, FR-007a)", () => {
  it("shows a tile with the kind's drawing when there is no photo, then the name and value", async () => {
    renderPage({ view: "tile" });

    const tile = (await screen.findByText(NAMES.magazine)).closest("button")!;
    expect(tile.querySelector('[data-drawing="magazine"]')).not.toBeNull();
    expect(within(tile).getByText("$180")).toBeInTheDocument();
  });

  it("shows the thumbnail photo when there is one", async () => {
    renderPage(
      { view: "tile" },
      { active: [summary({ id: 7, thumbnailPhotoId: 41, make: "Aimpoint", model: "T-2" })] },
    );

    const tile = (await screen.findByText("Aimpoint T-2 · Optic")).closest("button")!;
    expect(within(tile).getByTestId("photo-thumbnail")).toHaveAttribute("data-photo-id", "41");
    expect(tile.querySelector("[data-drawing]")).toBeNull();
  });

  it("falls back to the generic drawing for a kind without its own", async () => {
    renderPage(
      { view: "tile" },
      {
        active: [
          summary({
            id: 8,
            accessoryKindId: 12,
            kindName: "Other",
            genericThumbnailKey: "accessory",
            make: "Odd",
            model: "Thing",
          }),
        ],
      },
    );

    const tile = (await screen.findByText("Odd Thing · Other")).closest("button")!;
    expect(tile.querySelector('[data-drawing="accessory"]')).not.toBeNull();
  });

  it("opens an accessory's record from its tile through navigation.open", async () => {
    const user = userEvent.setup();
    renderPage({ view: "tile" });

    await user.click((await screen.findByText(NAMES.sling)).closest("button")!);

    expect(open).toHaveBeenCalledWith({ page: "accessory", id: 3, from: "accessories" });
  });

  it("flags an under-insured accessory on its tile", async () => {
    renderPage({ view: "tile" });

    const tile = (await screen.findByText(NAMES.sling)).closest("button")!;
    expect(within(tile).getByText("Under-insured")).toBeInTheDocument();
  });

  it("shows disposed accessories on tiles only with Disposed accessories: Show", async () => {
    renderPage({ view: "tile" });
    await screen.findByText(NAMES.optic);
    expect(screen.queryByText(NAMES.light)).not.toBeInTheDocument();
  });
});

// 039 US3: the date lines of a list sorted or filtered by a date, marked when
// the date is past its period or missing. A screen reader also hears which.
describe("AccessoriesPage date highlight (039 US3)", () => {
  const dated = [
    summary({
      id: 11,
      model: "Old",
      valueUpdatedOn: "2020-01-01",
      verifiedOn: "2020-02-02",
      valueOverdue: true,
      verificationDue: true,
    }),
    summary({ id: 12, model: "Never", valueOverdue: true, verificationDue: true }),
    summary({ id: 13, model: "Recent", valueUpdatedOn: "2025-08-14", verifiedOn: "2025-09-15" }),
  ];
  const VALUE = {
    marked: ["Value updated Jan 1, 2020, out of date", "Value date not recorded, out of date"],
    quiet: "Value updated Aug 14, 2025",
  };
  const VERIFIED = {
    marked: ["Verified Feb 2, 2020, due for a check", "Never verified, due for a check"],
    quiet: "Verified Sep 15, 2025",
  };

  const marked = () =>
    [...document.querySelectorAll(".hd-mountline--overdue")].map((line) => line.textContent);

  const cases: [string, Partial<Browse>, typeof VALUE][] = [
    ["sorted by Last verified", { sort: { by: "verified_on", direction: "asc" } }, VERIFIED],
    ["sorted by Value updated", { sort: { by: "value_updated_on", direction: "asc" } }, VALUE],
    ["filtered by Last verified", { lastVerified: "over" }, VERIFIED],
    ["filtered by Value updated", { valueUpdated: "over" }, VALUE],
  ];

  describe.each(["list", "tile"] as const)("in the %s view", (view) => {
    it.each(cases)("marks only the old and missing dates %s", async (_, browse, lines) => {
      renderPage({ view, ...browse }, { all: dated, active: dated });

      await waitFor(() => expect(marked()).toEqual(lines.marked));
      const recent = screen.getByText(lines.quiet);
      expect(recent).not.toHaveClass("hd-mountline--overdue");
    });

    it("marks nothing sorted by Make & model", async () => {
      renderPage({ view }, { all: dated, active: dated });

      await screen.findByText("Leupold Recent · Optic");
      expect(marked()).toEqual([]);
      expect(screen.queryByText(/verified|^Value /i)).not.toBeInTheDocument();
    });
  });
});

describe("AccessoriesPage empty state (006 contracts/ui-accessories.md §2)", () => {
  it("says 'No accessories recorded yet.' with the Add accessory button", async () => {
    renderPage({}, { all: [], active: [] });

    expect(await screen.findByText("No accessories recorded yet.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add accessory" })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("opens the add-accessory dialog from the empty state", async () => {
    const user = userEvent.setup();
    renderPage({}, { all: [], active: [] });

    await user.click(await screen.findByRole("button", { name: "Add accessory" }));

    expect(openDialog).toHaveBeenCalledWith("addAccessory");
  });

  it("does not say so while accessories exist", async () => {
    renderPage();

    await screen.findByText(NAMES.optic);
    expect(screen.queryByText("No accessories recorded yet.")).not.toBeInTheDocument();
  });
});

// 006 US2 (006 contracts/ui-accessories.md §2,
// FR-013, FR-016): the direct host, as a link, in the list's Mounted on
// column and under the tile's name.
describe("AccessoriesPage mounted on (006 US2)", () => {
  const upper: RecordLabel = {
    record: { kind: "accessory", id: 11 },
    make: "BCM",
    model: "upper",
    nickname: null,
    typeName: "Upper receiver",
    serialNumber: null,
    status: "active",
  };
  const deerRifle: RecordLabel = {
    record: { kind: "firearm", id: 7 },
    make: "Winchester",
    model: "Model 70",
    nickname: "Deer rifle",
    typeName: "Rifle",
    serialNumber: null,
    status: "active",
  };

  const onRifle = summary({ id: 1, mountedOn: deerRifle });
  const onUpper = summary({
    id: 5,
    make: "Aimpoint",
    model: "T-2",
    estimatedValue: 850,
    mountedOn: upper,
  });
  const loose = summary({
    id: 2,
    accessoryKindId: 3,
    kindName: "Magazine",
    genericThumbnailKey: "magazine",
    make: "Walther",
    model: "P38",
    estimatedValue: 180,
  });
  const mountedAndLoose = [onRifle, onUpper, loose];

  /** A link to a record, whether rendered as a button or an anchor. */
  const link = (name: string, scope: HTMLElement) =>
    within(scope).queryByRole("link", { name }) ?? within(scope).queryByRole("button", { name });

  it("has a Mounted on column between Accessory and Value", async () => {
    renderPage({}, { active: mountedAndLoose });

    await screen.findByText(NAMES.optic);
    const headers = screen.getAllByRole("columnheader").map((h) => h.textContent);
    expect(headers).toEqual(expect.arrayContaining(["Accessory", "Mounted on", "Value"]));
    expect(headers.indexOf("Accessory")).toBeLessThan(headers.indexOf("Mounted on"));
    expect(headers.indexOf("Mounted on")).toBeLessThan(headers.indexOf("Value"));
  });

  it("shows the direct host's name as a link, and '—' when not mounted", async () => {
    const user = userEvent.setup();
    renderPage({}, { active: mountedAndLoose });

    const headers = (await screen.findAllByRole("columnheader")).map((h) => h.textContent);
    const column = headers.indexOf("Mounted on");
    const cellOf = (name: string) =>
      within(screen.getByText(name).closest("tr")!).getAllByRole("cell")[column];

    expect(cellOf(NAMES.optic)).toHaveTextContent("Winchester Model 70 “Deer rifle”");
    expect(cellOf("Aimpoint T-2 · Optic")).toHaveTextContent("BCM upper · Upper receiver");
    expect(cellOf(NAMES.magazine)).toHaveTextContent("—");
    expect(link("BCM upper · Upper receiver", cellOf("Aimpoint T-2 · Optic"))).not.toBeNull();
    expect(within(cellOf(NAMES.magazine)).queryByRole("button")).not.toBeInTheDocument();
    expect(within(cellOf(NAMES.magazine)).queryByRole("link")).not.toBeInTheDocument();

    await user.click(link("Winchester Model 70 “Deer rifle”", cellOf(NAMES.optic))!);
    expect(open).toHaveBeenLastCalledWith({ page: "firearm", id: 7, from: "accessories" });
    await user.click(link("BCM upper · Upper receiver", cellOf("Aimpoint T-2 · Optic"))!);
    expect(open).toHaveBeenLastCalledWith({ page: "accessory", id: 11, from: "accessories" });
  });

  it("shows the tile's 'Mounted on {host}' as a link under the name, and nothing for an unmounted one", async () => {
    const user = userEvent.setup();
    renderPage({ view: "tile" }, { active: mountedAndLoose });

    const tile = (await screen.findByText(NAMES.optic)).closest("li")!;
    expect(tile).toHaveTextContent(/Mounted on\s*Winchester Model 70 “Deer rifle”/);
    const hostLink = link("Winchester Model 70 “Deer rifle”", tile)!;
    expect(hostLink).not.toBeNull();
    expect(screen.getByText(NAMES.magazine).closest("li")).not.toHaveTextContent(/Mounted on/);

    await user.click(hostLink);

    expect(open).toHaveBeenLastCalledWith({ page: "firearm", id: 7, from: "accessories" });
    // Following the host's link does not also open this accessory.
    expect(open).not.toHaveBeenCalledWith(expect.objectContaining({ page: "accessory", id: 1 }));
  });

  // 006 FR-016, as the collection page's 006 FR-016a: what is mounted on an accessory,
  // at any depth, counted by kind and not named.
  const carrying = summary({
    id: 11,
    accessoryKindId: 5,
    kindName: "Upper receiver",
    genericThumbnailKey: "upper",
    make: "BCM",
    model: "upper",
    mountedOn: deerRifle,
    mountedCounts: { firearms: 1, accessories: 2 },
  });

  it("counts what is mounted on an accessory under its name in the list, and nothing when none is", async () => {
    renderPage({}, { active: [carrying, loose] });

    const row = (await screen.findByText("BCM upper · Upper receiver")).closest("tr")!;
    expect(row).toHaveTextContent("1 firearm and 2 accessories mounted");
    // Its Mounted on cell says "Not mounted"; the count line is absent.
    expect(screen.getByText(NAMES.magazine).closest("tr")).not.toHaveTextContent(/\d+ \w+ mounted/);
  });

  it("counts it on the tile too, below 'Mounted on {host}'", async () => {
    renderPage({ view: "tile" }, { active: [carrying, loose] });

    const tile = (await screen.findByText("BCM upper · Upper receiver")).closest("li")!;
    expect(tile).toHaveTextContent(
      /Mounted on\s*Winchester Model 70 “Deer rifle”\s*1 firearm and 2 accessories mounted/,
    );
    expect(screen.getByText(NAMES.magazine).closest("li")).not.toHaveTextContent(/mounted/i);
  });
});

// 006 US4 (006 contracts/ui-accessories.md §2,
// FR-016 to FR-018): the collection page's search bar and "Group by" menu.
describe("AccessoriesPage search and grouping (006 US4)", () => {
  const deerRifle: RecordLabel = {
    record: { kind: "firearm", id: 7 },
    make: "Winchester",
    model: "Model 70",
    nickname: "Deer rifle",
    typeName: "Rifle",
    serialNumber: "W-70",
    status: "active",
  };
  const upper: RecordLabel = {
    record: { kind: "accessory", id: 11 },
    make: "BCM",
    model: "upper",
    nickname: null,
    typeName: "Upper receiver",
    serialNumber: "U-1",
    status: "active",
  };
  const sameNameA: RecordLabel = {
    record: { kind: "firearm", id: 21 },
    make: "Colt",
    model: "Python",
    nickname: null,
    typeName: "Revolver",
    serialNumber: "P-1",
    status: "active",
  };
  const sameNameB: RecordLabel = {
    ...sameNameA,
    record: { kind: "firearm", id: 22 },
    serialNumber: "P-2",
  };

  const hostGroups: AccessoryGroup[] = [
    {
      key: "Winchester Model 70 “Deer rifle”",
      host: deerRifle,
      accessories: [summary({ id: 1, mountedOn: deerRifle })],
    },
    { key: "Not mounted", host: null, accessories: [magazine, sling] },
  ];

  /** The menu's items, once opened. */
  async function openMenu(user: ReturnType<typeof userEvent.setup>, current = "None") {
    await user.click(await screen.findByRole("button", { name: `Group by, ${current}` }));
    return within(await screen.findByRole("menu"));
  }

  it("has a search bar named 'Search accessories' with the 'Search accessories…' placeholder", async () => {
    renderPage();

    const box = await screen.findByRole("searchbox", { name: "Search accessories" });
    expect(box).toHaveAttribute("placeholder", "Search accessories…");
  });

  it("sends the typed text to list_accessories, once typing pauses, and remembers it", async () => {
    const user = userEvent.setup();
    const changes = renderPage();
    await screen.findByText(NAMES.optic);

    await user.type(screen.getByRole("searchbox", { name: "Search accessories" }), "vx");

    expect(changes.at(-1)?.query).toBe("vx");
    await waitFor(() =>
      expect(listAccessories).toHaveBeenLastCalledWith(expect.objectContaining({ query: "vx" })),
    );
  });

  it("sends no query when the box is blank", async () => {
    renderPage();

    await screen.findByText(NAMES.optic);
    const input = listAccessories.mock.calls.at(-1)![0] as ListAccessoriesInput;
    expect(input.query).toBeUndefined();
    expect(input.groupBy).toBeUndefined();
  });

  it("clears the search with Escape", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ query: "vx" });
    await screen.findByText(NAMES.optic);

    await user.type(screen.getByRole("searchbox", { name: "Search accessories" }), "{Escape}");

    expect(changes.at(-1)?.query).toBe("");
  });

  it('reads No accessories match "{query}". when nothing is found, with a way to clear it', async () => {
    const user = userEvent.setup();
    const changes = renderPage({ query: "zzz" }, { respond: () => ({ groups: [] }) });

    const note = await screen.findByText(/No accessories match/);
    expect(note.closest("p")).toHaveTextContent("No accessories match “zzz”.");
    expect(screen.queryByText("No accessories recorded yet.")).not.toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();

    // The search box has an icon button of that name too; this is the note's link.
    await user.click(screen.getByText("Clear search"));
    expect(changes.at(-1)?.query).toBe("");
  });

  it("counts the matches while a search is on", async () => {
    renderPage({ query: "vx" }, { respond: () => groupOf([optic, magazine]) });

    expect(await screen.findByText(/2 accessories match/)).toHaveTextContent(
      "2 accessories match “vx”.",
    );
  });

  it("reads Group by None when ungrouped and names the grouping when grouped", async () => {
    renderPage();
    const trigger = await screen.findByRole("button", { name: "Group by, None" });
    expect(trigger).toHaveAttribute("aria-haspopup", "menu");
    expect(trigger).toHaveTextContent("Group byNone");
  });

  it("offers No grouping, Kind, Make, Caliber, Cartridge, How acquired, Acquired from and Mounted on as radio items (027 US4-3)", async () => {
    const user = userEvent.setup();
    renderPage({ groupBy: "make" });

    const menu = await openMenu(user, "Make");

    const items = menu.getAllByRole("menuitemradio");
    expect(items.map((item) => item.textContent)).toEqual([
      "No grouping",
      "Kind",
      "Make",
      "Caliber",
      "Cartridge",
      "How acquired",
      "Acquired from",
      "Mounted on",
      "Storage location",
    ]);
    expect(
      items
        .filter((item) => item.getAttribute("aria-checked") === "true")
        .map((i) => i.textContent),
    ).toEqual(["Make"]);
  });

  it.each([
    ["Kind", "kind"],
    ["Make", "make"],
    ["Caliber", "caliber"],
    ["Cartridge", "cartridge"],
    ["Mounted on", "mounted_on"],
  ])("regroups by %s and asks list_accessories for %s", async (label, groupBy) => {
    const user = userEvent.setup();
    const changes = renderPage();
    await screen.findByText(NAMES.optic);

    await user.click(await screen.findByRole("button", { name: "Group by, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: label }));

    expect(changes.at(-1)?.groupBy).toBe(groupBy);
    await waitFor(() =>
      expect(listAccessories).toHaveBeenLastCalledWith(expect.objectContaining({ groupBy })),
    );
  });

  it("chooses No grouping to ungroup", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ groupBy: "kind" });
    await screen.findByText(NAMES.optic);

    await user.click(await screen.findByRole("button", { name: "Group by, Kind" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "No grouping" }));

    expect(changes.at(-1)?.groupBy).toBeUndefined();
  });

  it("shows a heading with a count for each group when grouped, and none when not", async () => {
    renderPage(
      { groupBy: "kind" },
      {
        respond: () => ({
          groups: [
            { key: "Optic", host: null, accessories: [optic] },
            { key: "Magazine", host: null, accessories: [magazine] },
            { key: "Sling", host: null, accessories: [sling, sling] },
          ],
        }),
      },
    );

    const headings = await screen.findAllByRole("heading", { level: 2 });
    expect(headings.map((h) => h.textContent)).toEqual(["Optic1", "Magazine1", "Sling2"]);
  });

  it("shows no group heading when ungrouped", async () => {
    renderPage();

    await screen.findByText(NAMES.optic);
    expect(screen.queryByRole("heading", { level: 2 })).not.toBeInTheDocument();
  });

  it("keeps every column when grouped by kind, make, caliber or cartridge", async () => {
    renderPage(
      { groupBy: "kind" },
      { respond: () => ({ groups: [{ key: "Optic", host: null, accessories: [optic] }] }) },
    );

    await screen.findByText(NAMES.optic);
    // 023 FR-007: the selection column comes first.
    expect(screen.getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
      "Select",
      "Accessory",
      "Mounted on",
      "Value",
      "Coverage",
    ]);
  });

  describe("grouped by Mounted on", () => {
    it("heads each host's group with its name as a link to the host", async () => {
      const user = userEvent.setup();
      renderPage({ groupBy: "mounted_on" }, { respond: () => ({ groups: hostGroups }) });

      const headings = await screen.findAllByRole("heading", { level: 2 });
      expect(headings[0]).toHaveTextContent("Winchester Model 70 “Deer rifle”");
      expect(headings[1]).toHaveTextContent("Not mounted");
      const hostLink = within(headings[0]).getByRole("button", {
        name: "Winchester Model 70 “Deer rifle”",
      });

      await user.click(hostLink);

      expect(open).toHaveBeenLastCalledWith({ page: "firearm", id: 7, from: "accessories" });
    });

    it("heads an accessory host's group with its RecordName, and follows it to the accessory", async () => {
      const user = userEvent.setup();
      renderPage(
        { groupBy: "mounted_on" },
        {
          respond: () => ({
            groups: [
              {
                key: "BCM upper · Upper receiver",
                host: upper,
                accessories: [summary({ id: 5, make: "Aimpoint", model: "T-2", mountedOn: upper })],
              },
            ],
          }),
        },
      );

      const heading = await screen.findByRole("heading", { level: 2 });
      await user.click(within(heading).getByRole("button", { name: "BCM upper · Upper receiver" }));

      expect(open).toHaveBeenLastCalledWith({ page: "accessory", id: 11, from: "accessories" });
    });

    it("does not make 'Not mounted' a link", async () => {
      renderPage({ groupBy: "mounted_on" }, { respond: () => ({ groups: hostGroups }) });

      const headings = await screen.findAllByRole("heading", { level: 2 });
      expect(within(headings[1]).queryByRole("button")).not.toBeInTheDocument();
    });

    it("follows the host's name with its serial number only when two hosts share the name", async () => {
      renderPage(
        { groupBy: "mounted_on" },
        {
          respond: () => ({
            groups: [
              {
                key: "Colt Python",
                host: sameNameA,
                accessories: [summary({ id: 31, mountedOn: sameNameA })],
              },
              {
                key: "Colt Python",
                host: sameNameB,
                accessories: [summary({ id: 32, mountedOn: sameNameB })],
              },
              {
                key: "Winchester Model 70 “Deer rifle”",
                host: deerRifle,
                accessories: [summary({ id: 33, mountedOn: deerRifle })],
              },
              { key: "Not mounted", host: null, accessories: [sling] },
            ],
          }),
        },
      );

      const headings = await screen.findAllByRole("heading", { level: 2 });
      expect(headings.map((h) => h.textContent)).toEqual([
        "Colt PythonP-11",
        "Colt PythonP-21",
        "Winchester Model 70 “Deer rifle”1",
        "Not mounted1",
      ]);
      // Muted: its own element, not part of the link.
      expect(within(headings[0]).getByText("P-1")).not.toHaveRole("button");
      expect(within(headings[0]).getByRole("button", { name: "Colt Python" })).toBeInTheDocument();
    });

    it("leaves out the Mounted on column, which the heading already says", async () => {
      renderPage({ groupBy: "mounted_on" }, { respond: () => ({ groups: [hostGroups[1]] }) });

      await screen.findByText(NAMES.magazine);
      expect(screen.getAllByRole("columnheader").map((h) => h.textContent)).toEqual([
        "Select",
        "Accessory",
        "Value",
        "Coverage",
      ]);
    });

    // Issue #51: one table, so the columns line up; each group is a row group
    // named by its title, which opens with its title row.
    it("shows every group in one table, each its own row group named by its title", async () => {
      renderPage({ groupBy: "mounted_on" }, { respond: () => ({ groups: hostGroups }) });

      await screen.findByText(NAMES.magazine);
      expect(screen.getAllByRole("table")).toHaveLength(1);
      // The three columns, after the selection column (023 FR-007).
      expect(screen.getAllByRole("columnheader")).toHaveLength(4);
      const notMounted = screen.getByRole("rowgroup", { name: "Not mounted" });
      expect(within(notMounted).getAllByRole("row")[0]).toHaveTextContent("Not mounted2");
      expect(
        screen.getByRole("rowgroup", { name: "Winchester Model 70 “Deer rifle”" }),
      ).toBeInTheDocument();
    });

    it("groups the tiles the same way", async () => {
      renderPage(
        { groupBy: "mounted_on", view: "tile" },
        { respond: () => ({ groups: hostGroups }) },
      );

      const headings = await screen.findAllByRole("heading", { level: 2 });
      expect(headings.map((h) => h.textContent)).toEqual([
        "Winchester Model 70 “Deer rifle”1",
        "Not mounted2",
      ]);
    });
  });

  it("remembers the search and the grouping for the session (they are the shell's state)", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ query: "vx", groupBy: "caliber" });
    await screen.findByText(NAMES.optic);

    expect(screen.getByRole("searchbox", { name: "Search accessories" })).toHaveValue("vx");
    expect(screen.getByRole("button", { name: "Group by, Caliber" })).toHaveTextContent("Caliber");
    // A change keeps the rest of the remembered state.
    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Show" }));
    expect(changes.at(-1)).toMatchObject({
      query: "vx",
      groupBy: "caliber",
      includeDisposed: true,
    });
  });
  // constitution IV, 006 research.md §22, issue #109: as the collection page,
  // only the rows near the viewport are drawn.
  describe("with thousands of accessories", () => {
    const many = Array.from({ length: 400 }, (_, i) =>
      summary({ id: 100 + i, make: "Make", model: `Model ${i}` }),
    );
    // The rows and tiles counted as elements: a role query on hundreds of
    // rows is most of these tests' time.
    const tableRows = () => document.querySelectorAll("tr.hd-row").length;
    const WINDOW = 90;

    it.each(["list", "tile"] as const)(
      "draws a window of the rows in the %s view, and the count is still the whole group",
      async (view) => {
        renderPage({ view, groupBy: "kind" }, { all: many, active: many });
        await screen.findByText("Make Model 0 · Optic");

        const drawn = () =>
          view === "list" ? tableRows() : document.querySelectorAll("li[data-slot]").length;
        expect(drawn()).toBeGreaterThan(0);
        expect(drawn()).toBeLessThanOrEqual(WINDOW);
        expect(
          document.querySelectorAll(view === "list" ? ".hd-spacer" : ".hd-tiles__spacer"),
        ).toHaveLength(1);
        expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("All400");
        expect(screen.queryByText("Make Model 399 · Optic")).not.toBeInTheDocument();
      },
    );

    // 023 FR-007: ticking a box used to render every row already mounted.
    it("renders only the row whose box is ticked", async () => {
      renderPage({ view: "list", groupBy: "kind" }, { all: many, active: many });
      await screen.findByText("Make Model 0 · Optic");
      thumbnailRendered.mockClear();
      const box = document.querySelector("tr [role=checkbox]") as HTMLElement;

      fireEvent.click(box);

      expect(box).toHaveAttribute("aria-checked", "true");
      expect(thumbnailRendered).toHaveBeenCalledTimes(1);
    });

    it("draws no more than a window of rows when the grouping changes", async () => {
      const user = userEvent.setup();
      renderPage({ view: "list", groupBy: "kind" }, { all: many, active: many });
      await screen.findByText("Make Model 0 · Optic");
      // The new list is still being fetched.
      listAccessories.mockReturnValue(new Promise(() => {}));
      thumbnailRendered.mockClear();

      await user.click(screen.getByRole("button", { name: /^Group by/ }));
      await user.click(screen.getByRole("menuitemradio", { name: "Make" }));

      expect(tableRows()).toBeLessThanOrEqual(WINDOW);
      expect(thumbnailRendered.mock.calls.length).toBeLessThanOrEqual(WINDOW);
    });
  });
});

// ------------------------------------------------------------- 021 filters

describe("AccessoriesPage filters (021 FR-013, contracts/ui-filters.md)", () => {
  const photographedOptic = { ...optic, thumbnailPhotoId: 9 };
  const answer = (input: ListAccessoriesInput) =>
    groupOf(
      [photographedOptic, magazine, sling, disposedLight].filter(
        (a) =>
          (input.includeDisposed || a.status === "active") &&
          (!input.photos ||
            input.photos === "any" ||
            (input.photos === "with") === (a.thumbnailPhotoId !== null)),
      ),
    );
  const heading = () =>
    (document.querySelector(".hd-page-sub")?.textContent ?? "").replace(/\s+/g, " ").trim();

  // 021 US5-1
  it("asks for the accessories without photos and counts them in the heading", async () => {
    const user = userEvent.setup();
    const changes = renderPage({}, { respond: answer });
    await screen.findByText(NAMES.optic);
    expect(heading()).toBe("3 accessories");

    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    const photos = await screen.findByRole("group", { name: "Photos" });
    await user.click(within(photos).getByRole("menuitemradio", { name: "Without photos" }));

    expect(changes.at(-1)?.photos).toBe("without");
    expect(listAccessories).toHaveBeenLastCalledWith(
      expect.objectContaining({ photos: "without" }),
    );
    await waitFor(() => expect(heading()).toBe("2 of 3 accessories"));
    expect(screen.queryByText(NAMES.optic)).not.toBeInTheDocument();
  });

  it("clears its search and filters with Reset all, keeping the grouping", async () => {
    const user = userEvent.setup();
    const changes = renderPage(
      { query: "vx", photos: "with", includeDisposed: true, groupBy: "kind" },
      { respond: answer },
    );
    await user.click(await screen.findByRole("button", { name: "Reset all" }));
    expect(changes.at(-1)).toEqual({
      query: "",
      groupBy: "kind",
      includeDisposed: false,
      photos: "any",
      documents: "any",
      valueUpdated: "any",
      lastVerified: "any",
      storageLocation: "any",
      view: "list",
      sort: DEFAULT_SORT,
    });
  });

  it("says no accessories match the filters, with Reset filters", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ photos: "with" }, { respond: () => groupOf([]) });
    expect(await screen.findByText("No accessories match the filters.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(changes.at(-1)).toMatchObject({ includeDisposed: false, photos: "any" });
  });
});

// ------------------------------------------------------------- 034 documents

describe("AccessoriesPage Documents filter (034 FR-001, FR-008)", () => {
  // Only the optic has documents.
  const answer = (input: ListAccessoriesInput) =>
    groupOf(
      [optic, magazine, sling, disposedLight].filter(
        (a) =>
          (input.includeDisposed || a.status === "active") &&
          (!input.documents ||
            input.documents === "any" ||
            (input.documents === "with") === (a.id === optic.id)),
      ),
    );
  const heading = () =>
    (document.querySelector(".hd-page-sub")?.textContent ?? "").replace(/\s+/g, " ").trim();

  // 034 US5-1
  it("asks for the accessories with documents and counts them in the heading", async () => {
    const user = userEvent.setup();
    const changes = renderPage({}, { respond: answer });
    await screen.findByText(NAMES.optic);
    expect(heading()).toBe("3 accessories");

    await user.click(screen.getByRole("button", { name: "Filter, None" }));
    const documents = await screen.findByRole("group", { name: "Documents" });
    await user.click(within(documents).getByRole("menuitemradio", { name: "With documents" }));

    expect(changes.at(-1)?.documents).toBe("with");
    expect(listAccessories).toHaveBeenLastCalledWith(
      expect.objectContaining({ documents: "with" }),
    );
    await waitFor(() => expect(heading()).toBe("1 of 3 accessories"));
    expect(screen.getByText(NAMES.optic)).toBeInTheDocument();
    expect(screen.queryByText(NAMES.magazine)).not.toBeInTheDocument();
  });

  it("is put back to Any by Reset all, with the search and the other filters", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ documents: "without", photos: "with" }, { respond: answer });
    await user.click(await screen.findByRole("button", { name: "Reset all" }));
    expect(changes.at(-1)).toMatchObject({ query: "", documents: "any", photos: "any" });
  });

  it("says no accessories match the filters, with Reset filters", async () => {
    const user = userEvent.setup();
    const changes = renderPage({ documents: "with" }, { respond: () => groupOf([]) });
    expect(await screen.findByText("No accessories match the filters.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(changes.at(-1)).toMatchObject({ documents: "any" });
  });
});

// 036 US2-1 to US2-3, FR-001, FR-002: the run is the list's accessories.
describe("the Audit button over the list", () => {
  it("walks the grouped list's active accessories in order, each once", async () => {
    const user = userEvent.setup();
    renderPage(
      { groupBy: "mounted_on", includeDisposed: true },
      {
        respond: () => ({
          groups: [
            { key: "A", host: null, accessories: [sling, disposedLight] },
            { key: "B", host: null, accessories: [optic, sling] },
          ],
        }),
      },
    );
    await screen.findAllByText(NAMES.optic);
    await user.click(screen.getByRole("button", { name: "Audit" }));

    expect(open).toHaveBeenCalledWith({ page: "audit", kind: "accessory" });
    expect(screen.getByTestId("accessory-steps")).toHaveTextContent(/^3,1$/);
    expect(screen.getByTestId("firearm-steps")).toBeEmptyDOMElement();
  });
});
