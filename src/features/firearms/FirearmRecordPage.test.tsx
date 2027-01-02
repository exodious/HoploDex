import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { CommandFailure } from "../../services/tauriClient";
import { SessionScopeContext, createSessionScope } from "../session/sessionScope";
import type { SessionScope } from "../session/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import {
  observedTargets,
  scrollAnchorTo,
  stubIntersectionObserver,
} from "../../test/intersectionObserver";
import { FirearmRecordPage } from "./FirearmRecordPage";
import { ORIGIN_OPTIONS } from "./types";
import type { FirearmDetail, Origin } from "./types";
import type { RecordLabel } from "../mounts/types";
import {
  FIREARM_TYPES,
  REGISTRATION_CLASSES,
  ACCESSORY_KINDS,
} from "../../test/collectionFixtures";
import { render } from "../../test/sessionScope";
import type { InsurancePolicy } from "../insurance/types";

const getFirearm = vi.fn();

vi.mock("./firearmsService", () => ({
  getFirearm: (_scope: unknown, id: number) => getFirearm(id),
  // The accessory form (Mount > New accessory…) suggests and settles entries.
  suggestEntries: async () => [],
  settleEntry: async (_scope: unknown, _field: string, text: string) => ({
    value: text.trim(),
    changedBy: null,
    derivedCaliber: null,
  }),
}));
// 006 US2: the Mounted section's chooser and Mount
// commands.
vi.mock("../mounts/mountsService", () => ({
  listMountCandidates: async () => ({ candidates: [] }),
  mountRecord: async () => ({ item: null, host: null }),
}));
// The media panels and the thumbnail talk to Tauri; they aren't under test.
vi.mock("../media/PhotoGallery", () => ({ PhotoGallery: () => null }));
vi.mock("../media/DocumentList", () => ({ DocumentList: () => null }));
vi.mock("../browse/FirearmThumbnail", () => ({ FirearmThumbnail: () => null }));
// 023 FR-003, FR-006: Still current and Mark verified.
const confirmValue = vi.fn();
const markVerified = vi.fn();
vi.mock("../review/reviewService", () => ({
  confirmValue: (_scope: unknown, record: unknown) => confirmValue(record),
  markVerified: (_scope: unknown, records: unknown) => markVerified(records),
}));

const firearm: FirearmDetail = {
  storageLocationId: null,
  id: 1,
  make: "Colt",
  model: "Python",
  nickname: null,
  serialNumber: "V1",
  noSerialAttested: false,
  caliber: ".357",
  firearmTypeId: 1,
  cartridge: null,
  actionTypeId: null,
  notes: null,
  accessories: null,
  status: "active",
  estimatedValue: 1250,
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
  barrelLengthHundredths: null,
  overallLengthHundredths: null,
  weightTenthsOz: null,
  capacity: null,
  finish: null,
  condition: null,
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
  createdAt: "2025-01-01 00:00:00",
  updatedAt: "2025-01-01 00:00:00",
  dispositionHistory: [],
  // 006 US2: not mounted, nothing mounted on it.
  mountedOn: null,
  mount: { chain: [], mounted: [] },
};

const collection: CollectionState = {
  firearms: [],
  firearmsById: new Map(),
  accessories: [],
  accessoriesById: new Map(),
  summary: null,
  policies: [],
  policiesById: new Map(),
  actionTypes: {
    actions: [
      { id: 1, name: "Semi-automatic" },
      { id: 3, name: "Bolt action" },
    ],
    allowedByFirearmType: {},
  },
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

function renderPage() {
  render(
    <CollectionContext.Provider value={collection}>
      <FirearmRecordPage id={1} />
    </CollectionContext.Provider>,
  );
}

describe("FirearmRecordPage 'Add' links (001 FR-038, US1-15)", () => {
  beforeEach(() => {
    getFirearm.mockReset().mockResolvedValue(firearm);
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("opens the edit form on the notes field, focused and its section highlighted", async () => {
    const user = userEvent.setup();
    renderPage();

    const notesRow = (await screen.findByText("No notes recorded.")).closest("p")!;
    await user.click(notesRow.querySelector("button")!);

    const notes = await screen.findByLabelText("Notes");
    await waitFor(() => expect(notes).toHaveFocus());
    expect(notes.closest("[data-highlight]")).not.toBeNull();
    expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
  });

  it("opens the edit form on the accessories field when that Add link is followed", async () => {
    const user = userEvent.setup();
    renderPage();

    const row = (await screen.findByText("No accessories recorded.")).closest("p")!;
    await user.click(row.querySelector("button")!);

    const accessories = await screen.findByLabelText("Accessories");
    await waitFor(() => expect(accessories).toHaveFocus());
    expect(accessories.closest("[data-highlight]")).not.toBeNull();
  });

  it("opens the plain edit form, with no highlight, from the Edit button", async () => {
    const user = userEvent.setup();
    renderPage();

    await user.click(await screen.findByRole("button", { name: /^Edit/ }));

    const make = await screen.findByLabelText(/^Make/);
    await waitFor(() => expect(make).toHaveFocus());
    expect(document.querySelector("[data-highlight]")).toBeNull();
  });
});

// 001 US1-17
describe("FirearmRecordPage physical details (001 FR-039, US1-17)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  it("shows the recorded values in a Physical details panel", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      barrelLengthHundredths: 1625,
      overallLengthHundredths: 3600,
      weightTenthsOz: 405,
      capacity: 15,
      finish: "Cerakote flat dark earth",
      condition: "excellent",
    });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Physical details" });
    expect(within(panel).getByText("16.25 in")).toBeInTheDocument();
    expect(within(panel).getByText("36 in")).toBeInTheDocument();
    expect(within(panel).getByText("2 lb 8.5 oz")).toBeInTheDocument();
    expect(within(panel).getByText("15 rounds")).toBeInTheDocument();
    expect(within(panel).getByText("Cerakote flat dark earth")).toBeInTheDocument();
    expect(within(panel).getByText("Excellent")).toBeInTheDocument();
  });

  it("shows only the values that are recorded", async () => {
    getFirearm.mockResolvedValue({ ...firearm, capacity: 1, condition: "like_new" });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Physical details" });
    expect(within(panel).getByText("1 round")).toBeInTheDocument();
    expect(within(panel).getByText("Like new")).toBeInTheDocument();
    expect(within(panel).queryByText("Barrel length")).not.toBeInTheDocument();
    expect(within(panel).queryByText("Weight")).not.toBeInTheDocument();
    expect(within(panel).queryByText("Finish")).not.toBeInTheDocument();
  });

  it("omits the panel when none are recorded", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    await screen.findByText("No notes recorded.");
    expect(screen.queryByRole("region", { name: "Physical details" })).not.toBeInTheDocument();
  });
});

// 001 US1-6: a firearm saved without a serial number says why.
describe("FirearmRecordPage serial number (001 US1)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  it("shows 'None — attested as not required' for a firearm attested as having no serial", async () => {
    getFirearm.mockResolvedValue({ ...firearm, serialNumber: null, noSerialAttested: true });
    renderPage();

    expect(await screen.findByText("None — attested as not required")).toBeInTheDocument();
    expect(screen.queryByText("V1")).not.toBeInTheDocument();
  });
});

// 001 US1-3 and US1-16: amounts are whole dollars, shown grouped.
describe("FirearmRecordPage amounts (001 FR-037, US1)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  it("shows the replacement value and the price paid as grouped whole dollars", async () => {
    getFirearm.mockResolvedValue({ ...firearm, estimatedValue: 1250, acquisitionPrice: 1450 });
    renderPage();

    const replacement = (await screen.findByText("Replacement value")).closest("div");
    expect(replacement).toHaveTextContent("$1,250");
    const price = screen.getByText("Price paid").closest("div");
    expect(price).toHaveTextContent("$1,450");
  });
});

// 004 FR-027, contracts/ui-entry.md §7.
describe("FirearmRecordPage cartridge, caliber and action", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  /** The title block's value for `label`. */
  const titleValue = (label: string) =>
    screen.getByText(label, { selector: "dt" }).nextElementSibling;

  it("shows Cartridge, Caliber and Action in that order, the action by name", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      cartridge: ".357 Magnum",
      actionTypeId: 3,
    });
    renderPage();

    await screen.findByText("No notes recorded.");
    const labels = [...document.querySelectorAll(".hd-titleblock dt")].map((dt) => dt.textContent);
    expect(labels.slice(0, 3)).toEqual(["Cartridge", "Caliber", "Action"]);
    expect(titleValue("Cartridge")).toHaveTextContent(".357 Magnum");
    expect(titleValue("Action")).toHaveTextContent("Bolt action");
  });

  it("shows an unrecorded cartridge and action as a dash", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    await screen.findByText("No notes recorded.");
    expect(titleValue("Cartridge")).toHaveTextContent("—");
    expect(titleValue("Action")).toHaveTextContent("—");
  });
});

// 002 contracts/ui-identification.md §5, FR-013, US1-3
describe("FirearmRecordPage identification (002 US1)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  it("shows Origin, Year of manufacture, Country of manufacture and Importer when recorded", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      origin: "imported",
      yearOfManufacture: 1943,
      countryOfManufacture: "Belgium",
      importerName: "Global Arms Import Co.",
    });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Identification" });
    expect(within(panel).getByText("Imported")).toBeInTheDocument();
    expect(within(panel).getByText("1943")).toBeInTheDocument();
    expect(within(panel).getByText("Belgium")).toBeInTheDocument();
    expect(within(panel).getByText("Global Arms Import Co.")).toBeInTheDocument();
  });

  it("shows United States as the country for a re-imported firearm", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      origin: "reimported",
      importerName: "Century International Arms",
    });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Identification" });
    expect(within(panel).getByText("United States")).toBeInTheDocument();
  });

  it("shows Origin: Unspecified and no importer or country row when there is no origin", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    const panel = await screen.findByRole("region", { name: "Identification" });
    expect(within(panel).getByText("Unspecified")).toBeInTheDocument();
    expect(within(panel).queryByText("Country of manufacture")).not.toBeInTheDocument();
    expect(within(panel).queryByText("Importer")).not.toBeInTheDocument();
  });

  // 002 research.md §6: the origin label must
  // agree across the SQL CASE (0002_fts5.sql), Origin::label() and
  // ORIGIN_OPTIONS — this is the TypeScript side of that guard, checking
  // ORIGIN_OPTIONS' labels are what the record page actually shows.
  it.each(ORIGIN_OPTIONS.filter((o) => o.value !== "").map((o) => [o.value, o.label]))(
    "shows %s as %s",
    async (origin, label) => {
      getFirearm.mockResolvedValue({ ...firearm, origin: origin as Origin });
      renderPage();

      const panel = await screen.findByRole("region", { name: "Identification" });
      expect(within(panel).getByText(label)).toBeInTheDocument();
    },
  );
});

// 002 contracts/ui-identification.md §5, US2-1, US2-2
describe("FirearmRecordPage original maker's marks (002 US2)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  it("shows a labeled block with the recorded maker, model and serial number", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      origin: "imported",
      originalMake: "Fabrique Nationale",
      originalModel: "High Power",
      originalSerialNumber: "FN-99001",
    });
    renderPage();

    const block = await screen.findByRole("region", { name: "Original maker's marks" });
    expect(within(block).getByText("Fabrique Nationale")).toBeInTheDocument();
    expect(within(block).getByText("High Power")).toBeInTheDocument();
    expect(within(block).getByText("FN-99001")).toBeInTheDocument();
  });

  it("renders when only one of the three values is recorded", async () => {
    getFirearm.mockResolvedValue({ ...firearm, origin: "imported", originalMake: "Inland" });
    renderPage();

    const block = await screen.findByRole("region", { name: "Original maker's marks" });
    expect(within(block).getByText("Inland")).toBeInTheDocument();
  });

  it("is absent when no original marks are recorded", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    await screen.findByRole("region", { name: "Identification" });
    expect(
      screen.queryByRole("region", { name: "Original maker's marks" }),
    ).not.toBeInTheDocument();
  });
});

describe("FirearmRecordPage pinned strip (001 FR-041, US1-18)", () => {
  const navigation: Navigation = {
    route: { page: "firearm", id: 1, from: "collection" },
    navigate: () => {},
    open: () => {},
    back: { label: "Collection", go: vi.fn() },
    openDialog: () => {},
  };

  function renderWithBack() {
    render(
      <CollectionContext.Provider value={collection}>
        <NavigationContext.Provider value={navigation}>
          <FirearmRecordPage id={1} />
        </NavigationContext.Provider>
      </CollectionContext.Provider>,
    );
  }

  const strip = () => document.querySelector<HTMLElement>(".hd-runhead");
  const headingActions = () => document.querySelector<HTMLElement>(".hd-record__actions")!;
  const stripActions = () => strip()!.querySelector<HTMLElement>(".hd-runhead__actions")!;
  const labels = (container: HTMLElement) =>
    within(container)
      .getAllByRole("button")
      .map((b) => b.textContent?.trim());

  /** The title of whichever dialog is open. */
  function openDialogTitle() {
    const dialog = screen.queryByRole("dialog") ?? screen.queryByRole("alertdialog");
    const titleId = dialog?.getAttribute("aria-labelledby");
    return titleId ? document.getElementById(titleId)?.textContent : undefined;
  }

  async function scrolledPastPlate(detail: FirearmDetail = firearm) {
    getFirearm.mockResolvedValue(detail);
    renderWithBack();
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(strip()).toBeNull();
    scrollAnchorTo(-400);
    expect(strip()).not.toBeNull();
  }

  beforeEach(() => {
    getFirearm.mockReset();
    stubIntersectionObserver();
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("waits for the action bar, not the whole plate, to scroll away (#47)", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderWithBack();
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });

    const bar = document.querySelector(".hd-record__bar");
    expect(observedTargets()).toEqual([bar]);
    expect(bar).toContainElement(headingActions());
    // The plate follows the bar, so it is still on screen when the bar is not.
    expect(bar?.compareDocumentPosition(document.querySelector(".hd-plate")!)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(strip()).toBeNull();
    scrollAnchorTo(-10);
    expect(strip()).not.toBeNull();
  });

  it("keeps the way back, the name and the heading's actions in reach", async () => {
    await scrolledPastPlate();

    const back = within(strip()!).getByRole("button", { name: /Collection/ });
    expect(back).toHaveAttribute("aria-keyshortcuts", "Escape");
    expect(
      within(strip()!).getByRole("button", { name: /Colt Python.*V1.*back to top/ }),
    ).toBeInTheDocument();
    expect(labels(stripActions())).toEqual([
      "Edit",
      "Mark disposed",
      "Restore from backup…",
      "Delete",
    ]);
    expect(labels(stripActions())).toEqual(labels(headingActions()));
  });

  it("offers Restore to collection, not Mark disposed, on a disposed firearm", async () => {
    await scrolledPastPlate({ ...firearm, status: "disposed", dispositionType: "sold" });

    expect(labels(stripActions())).toEqual([
      "Edit",
      "Restore to collection",
      "Restore from backup…",
      "Delete",
    ]);
    expect(labels(stripActions())).toEqual(labels(headingActions()));
  });

  it.each([
    ["Edit", firearm],
    ["Mark disposed", firearm],
    ["Restore to collection", { ...firearm, status: "disposed", dispositionType: "sold" }],
    ["Delete", firearm],
  ] as [string, FirearmDetail][])(
    "the strip's %s opens the same dialog as the heading's",
    async (action, detail) => {
      const user = userEvent.setup();
      await scrolledPastPlate(detail);

      await user.click(within(headingActions()).getByRole("button", { name: action }));
      const fromHeading = openDialogTitle();
      expect(fromHeading).toBeTruthy();
      await user.keyboard("{Escape}");
      await waitFor(() => expect(openDialogTitle()).toBeUndefined());

      await user.click(within(stripActions()).getByRole("button", { name: action }));
      expect(openDialogTitle()).toBe(fromHeading);
    },
  );
});

// 004 FR-027, contracts/ui-entry.md §7.
describe("FirearmRecordPage cartridge", () => {
  beforeEach(() => {
    getFirearm.mockReset();
  });

  /** The title block's cells, as label and value pairs, in order. */
  async function titleCells(): Promise<[string, string][]> {
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    const block = document.querySelector(".hd-titleblock")!;
    return Array.from(block.querySelectorAll(".hd-titleblock__cell")).map((cell) => [
      cell.querySelector("dt")!.textContent ?? "",
      cell.querySelector("dd")!.textContent ?? "",
    ]);
  }

  it("shows the cartridge before the caliber in the title block", async () => {
    getFirearm.mockResolvedValue({ ...firearm, cartridge: ".357 Magnum", caliber: ".357" });
    renderPage();

    const cells = await titleCells();
    const labels = cells.map(([label]) => label);
    expect(labels.indexOf("Cartridge")).toBe(labels.indexOf("Caliber") - 1);
    expect(cells).toContainEqual(["Cartridge", ".357 Magnum"]);
    expect(cells).toContainEqual(["Caliber", ".357"]);
  });

  it("shows an unrecorded cartridge the way it shows an unrecorded acquisition date", async () => {
    getFirearm.mockResolvedValue({ ...firearm, cartridge: null, acquisitionDate: null });
    renderPage();

    const cells = await titleCells();
    const acquired = cells.find(([label]) => label === "Acquired")![1];
    expect(cells).toContainEqual(["Cartridge", acquired]);
  });
});

// 005 US1-3, contracts/ui-registration.md §4: a
// Suppressor's cartridge is its rating and its caliber its bore, and it has no
// action.
describe("FirearmRecordPage title block by type", () => {
  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("labels a Suppressor's cartridge 'Rated cartridge', keeps 'Caliber', and lists no Action, Barrel length or Capacity", async () => {
    getFirearm.mockReset().mockResolvedValue({
      ...firearm,
      make: "SilencerCo",
      model: "Omega 300",
      caliber: ".30",
      cartridge: ".300 Winchester Magnum",
      firearmTypeId: 5,
    });
    renderPage();

    const rating = await screen.findByText("Rated cartridge");
    expect(rating.closest("div")).toHaveTextContent(".300 Winchester Magnum");
    expect(screen.getByText("Caliber").closest("div")).toHaveTextContent(".30");
    expect(screen.queryByText("Cartridge")).not.toBeInTheDocument();
    expect(screen.queryByText("Caliber rating")).not.toBeInTheDocument();
    expect(screen.queryByText("Action")).not.toBeInTheDocument();
    expect(screen.queryByText("Barrel length")).not.toBeInTheDocument();
    expect(screen.queryByText("Capacity")).not.toBeInTheDocument();
  });

  it("leaves a Rifle as it was", async () => {
    getFirearm.mockReset().mockResolvedValue({ ...firearm, firearmTypeId: 2 });
    renderPage();

    expect(await screen.findByText("Caliber")).toBeInTheDocument();
    expect(screen.getByText("Cartridge")).toBeInTheDocument();
    expect(screen.getByText("Action")).toBeInTheDocument();
    expect(screen.queryByText("Rated cartridge")).not.toBeInTheDocument();
  });
});

// 005 contracts/ui-registration.md §4, FR-018, US2-3, US2-4
describe("FirearmRecordPage registration (005 US2)", () => {
  beforeEach(() => {
    getFirearm.mockReset();
    Element.prototype.scrollIntoView = vi.fn();
  });

  const registered = {
    ...firearm,
    firearmTypeId: 5,
    registrationClassId: 1,
    registrationForm: "Form 4",
    registrationApproved: "2026-02-10",
    registeredTo: "Smith Family Trust",
  };

  it("lists the registration in a panel after the original marks and before the physical details", async () => {
    getFirearm.mockResolvedValue({
      ...registered,
      originalMake: "FN",
      origin: "imported",
      finish: "Blued",
    });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Registration" });
    const rows = Array.from(panel.querySelectorAll(".hd-facts__row")).map((row) => [
      row.querySelector("dt")?.textContent,
      row.querySelector("dd")?.textContent,
    ]);
    expect(rows).toEqual([
      ["Registered as", "Suppressor"],
      ["Form", "Form 4"],
      ["Approved", "Feb 10, 2026"],
      ["Registered to", "Smith Family Trust"],
    ]);

    const titles = screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);
    const at = (title: string) => titles.indexOf(title);
    expect(at("Original maker's marks")).toBeLessThan(at("Registration"));
    expect(at("Registration")).toBeLessThan(at("Physical details"));
  });

  it("omits the rows that have no value and shows no status row", async () => {
    getFirearm.mockResolvedValue({
      ...registered,
      registrationForm: null,
      registrationApproved: null,
    });
    renderPage();

    const panel = await screen.findByRole("region", { name: "Registration" });
    expect(within(panel).getByText("Registered as")).toBeInTheDocument();
    expect(within(panel).getByText("Registered to")).toBeInTheDocument();
    expect(within(panel).queryByText("Form")).not.toBeInTheDocument();
    expect(within(panel).queryByText("Approved")).not.toBeInTheDocument();
    expect(within(panel).queryByText(/status/i)).not.toBeInTheDocument();
  });

  it("shows no panel when no classification is recorded", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(screen.queryByRole("region", { name: "Registration" })).not.toBeInTheDocument();
  });

  it("opens the form on the Registration section from the panel's Edit link", async () => {
    const user = userEvent.setup();
    getFirearm.mockResolvedValue(registered);
    renderPage();

    const panel = await screen.findByRole("region", { name: "Registration" });
    await user.click(within(panel).getByRole("button", { name: "Edit" }));

    const select = await screen.findByRole("combobox", { name: "Registered as" });
    await waitFor(() => expect(select).toHaveFocus());
    expect(screen.getByRole("button", { name: /^Registration/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  // 005 FR-014, SC-002, US2-8: nothing on the page judges legal status.
  it.each([
    [
      "a Rifle with a 10.5 in barrel and no classification",
      { ...firearm, firearmTypeId: 2, barrelLengthHundredths: 1050 },
    ],
    ["a Suppressor with no classification", { ...firearm, firearmTypeId: 5 }],
    [
      "a Rifle registered as Machine gun with a Semi-automatic action",
      { ...firearm, firearmTypeId: 2, actionTypeId: 1, registrationClassId: 5 },
    ],
  ])("shows no regulatory text for %s", async (_name, record) => {
    getFirearm.mockResolvedValue(record);
    const { container } = render(
      <CollectionContext.Provider value={collection}>
        <FirearmRecordPage id={1} />
      </CollectionContext.Provider>,
    );
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });

    const text = (container.textContent ?? "")
      .replace("Registered as", "")
      .replace("Registered to", "");
    expect(text).not.toMatch(/regulat|\bNFA\b|pending|unregistered|compliant|required/i);
    expect(text).not.toMatch(/register/i);
  });
});

// 006 US2, contracts/ui-accessories.md §5, §6, US2-10: the "Mounted on" chain in
// the header facts and the Mounted section.
describe("FirearmRecordPage mounts (006 US2)", () => {
  const upper: RecordLabel = {
    record: { kind: "accessory", id: 11 },
    make: "BCM",
    model: "upper",
    nickname: null,
    typeName: "Upper receiver",
    serialNumber: null,
    status: "active",
  };
  const rifle: RecordLabel = {
    record: { kind: "firearm", id: 9 },
    make: "LaRue",
    model: "PredatAR",
    nickname: null,
    typeName: "Rifle",
    serialNumber: null,
    status: "active",
  };
  const optic: RecordLabel = {
    record: { kind: "accessory", id: 12 },
    make: "Leupold",
    model: "Mark 5HD",
    nickname: null,
    typeName: "Optic",
    serialNumber: null,
    status: "active",
  };

  const open = vi.fn();

  function renderWithNavigation() {
    const navigation: Navigation = {
      route: { page: "firearm", id: 1, from: "collection" },
      navigate: () => {},
      open,
      back: { label: "Collection", go: vi.fn() },
      openDialog: () => {},
    };
    render(
      <CollectionContext.Provider value={collection}>
        <NavigationContext.Provider value={navigation}>
          <FirearmRecordPage id={1} />
        </NavigationContext.Provider>
      </CollectionContext.Provider>,
    );
  }

  /** A mounted firearm: on the upper, which is on the rifle. */
  const mountedFirearm = {
    ...firearm,
    mountedOn: upper.record,
    mount: {
      chain: [upper, rifle],
      mounted: [{ label: optic, host: { kind: "firearm", id: 1 }, depth: 1 }],
    },
  } as FirearmDetail;

  const plate = () => document.querySelector<HTMLElement>(".hd-plate")!;
  /** A link to a record, whether rendered as a button or an anchor. */
  const link = (name: string, scope: HTMLElement = document.body) =>
    within(scope).queryByRole("link", { name }) ?? within(scope).queryByRole("button", { name });
  const before = (a: Element, b: Element) =>
    Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

  beforeEach(() => {
    getFirearm.mockReset().mockResolvedValue(mountedFirearm);
    open.mockReset();
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("shows 'Mounted on {host}, on {its host}' in the header facts, each a link (006 contracts/ui-accessories.md §6, US2-12)", async () => {
    const user = userEvent.setup();
    renderWithNavigation();

    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(plate().textContent).toMatch(
      /Mounted on\s*BCM upper · Upper receiver, on LaRue PredatAR · Rifle/,
    );
    const hostLink = link("BCM upper · Upper receiver", plate())!;
    expect(hostLink).not.toBeNull();
    expect(link("LaRue PredatAR · Rifle", plate())).not.toBeNull();

    await user.click(hostLink);
    expect(open).toHaveBeenLastCalledWith(expect.objectContaining({ page: "accessory", id: 11 }));
    await user.click(link("LaRue PredatAR · Rifle", plate())!);
    expect(open).toHaveBeenLastCalledWith(expect.objectContaining({ page: "firearm", id: 9 }));
  });

  it("shows one host alone as 'Mounted on {host}'", async () => {
    getFirearm.mockResolvedValue({
      ...mountedFirearm,
      mount: { ...mountedFirearm.mount, chain: [upper] },
    });
    renderWithNavigation();

    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(plate().textContent).toMatch(/Mounted on\s*BCM upper · Upper receiver(?!,)/);
  });

  it("shows nothing about a host when the firearm is not mounted", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderWithNavigation();

    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(plate().textContent).not.toMatch(/Mounted on/);
  });

  it("has a Mounted section listing what is mounted on the firearm", async () => {
    renderWithNavigation();

    const section = await screen.findByRole("region", { name: "Mounted" });
    expect(within(section).getByRole("list")).toHaveTextContent("Leupold Mark 5HD · Optic");
    // 014 FR-028: read-only; what is mounted changes in the edit form.
    expect(
      within(section).getByRole("button", { name: "Change what's mounted…" }),
    ).toBeInTheDocument();
  });

  it("says 'Nothing mounted.' in the Mounted section when nothing is (006 US2-10)", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderWithNavigation();

    const section = await screen.findByRole("region", { name: "Mounted" });
    expect(within(section).getByText("Nothing mounted.")).toBeInTheDocument();
    expect(within(section).getByRole("button", { name: /^Mount/ })).toBeInTheDocument();
  });

  it("puts the Mounted section after Notes and before the free-text Accessories subsection, which is unchanged (006 US2-10)", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderWithNavigation();

    const section = await screen.findByRole("region", { name: "Mounted" });
    const notes = screen.getByText("No notes recorded.");
    const accessories = screen.getByText("No accessories recorded.");
    expect(before(notes, section)).toBe(true);
    expect(before(section, accessories)).toBe(true);
    // The subsection is still there with its Add link.
    expect(screen.getByRole("heading", { name: "Accessories" })).toBeInTheDocument();
    expect(accessories.closest("p")!.querySelector("button")).not.toBeNull();
  });

  it("has no Mounted section on a disposed firearm", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      status: "disposed",
      dispositionType: "sold",
      dispositionDate: "2025-06-01",
    });
    renderWithNavigation();

    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(screen.queryByRole("region", { name: "Mounted" })).not.toBeInTheDocument();
    expect(screen.queryByText("Nothing mounted.")).not.toBeInTheDocument();
  });

  it("opens the accessory form with Mounted on preset to this firearm from Mount > New accessory…", async () => {
    const user = userEvent.setup();
    getFirearm.mockResolvedValue(firearm);
    renderWithNavigation();

    const section = await screen.findByRole("region", { name: "Mounted" });
    await user.click(within(section).getByRole("button", { name: /^Mount/ }));
    await user.click(await screen.findByRole("menuitem", { name: "New accessory…" }));

    const dialog = await screen.findByRole("dialog", { name: "Add accessory" });
    expect(within(dialog).getByRole("combobox", { name: /^Mounted on/ })).toHaveDisplayValue(
      /Colt Python/,
    );
  });
});

// 006 US3, contracts/ui-accessories.md §8, US3-5, US3-9: the delete confirmation
// names what stays behind, unmounted.
describe("FirearmRecordPage delete confirmation with mounted records (006 US3)", () => {
  const label = (id: number, make: string, model: string, typeName: string): RecordLabel => ({
    record: { kind: "accessory", id },
    make,
    model,
    nickname: null,
    typeName,
    serialNumber: null,
    status: "active",
  });
  const optic = label(12, "Leupold", "Mark 5HD", "Optic");
  const light = label(14, "SureFire", "M600", "Light or laser");
  const cap = label(15, "Leupold", "Flip cap", "Other");

  async function openDelete() {
    const user = userEvent.setup();
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    const bar = document.querySelector<HTMLElement>(".hd-record__actions")!;
    await user.click(within(bar).getByRole("button", { name: "Delete" }));
    return await screen.findByRole("alertdialog");
  }

  beforeEach(() => {
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("lists the records mounted directly on it, and not those further down", async () => {
    getFirearm.mockReset().mockResolvedValue({
      ...firearm,
      mount: {
        chain: [],
        mounted: [
          { label: optic, host: { kind: "firearm", id: 1 }, depth: 1 },
          { label: cap, host: optic.record, depth: 2 },
          { label: light, host: { kind: "firearm", id: 1 }, depth: 1 },
        ],
      },
    });
    renderPage();

    const dialog = await openDelete();

    expect(dialog).toHaveTextContent(
      "2 accessories mounted on it will stay in the collection, unmounted:",
    );
    const items = within(within(dialog).getByRole("list")).getAllByRole("listitem");
    expect(items.map((i) => i.textContent)).toEqual([
      "Leupold Mark 5HD · Optic",
      "SureFire M600 · Light or laser",
    ]);
    expect(dialog).not.toHaveTextContent("Flip cap");
    // The record's own wording is unchanged.
    expect(dialog).toHaveTextContent("This erases the record entirely");
  });

  it("says '1 accessory' for one, naming the kind (issue #56)", async () => {
    getFirearm.mockReset().mockResolvedValue({
      ...firearm,
      mount: { chain: [], mounted: [{ label: optic, host: { kind: "firearm", id: 1 }, depth: 1 }] },
    });
    renderPage();

    expect(await openDelete()).toHaveTextContent(
      "1 accessory mounted on it will stay in the collection, unmounted:",
    );
  });

  it("leaves the wording unchanged when nothing is mounted on it", async () => {
    getFirearm.mockReset().mockResolvedValue(firearm);
    renderPage();

    const dialog = await openDelete();

    expect(dialog).not.toHaveTextContent(/stay in the collection/);
    expect(within(dialog).queryByRole("list")).not.toBeInTheDocument();
  });
});

// 008 tasks.md T032, US1-4, research.md §6: when a
// resumed draft for this firearm is waiting for its form and the firearm
// can't be loaded, the page tells the scope (`scope.resumeFailed`), so the
// pending changes dialog comes back. It tells it for nothing else.

describe("FirearmRecordPage: a resumed draft whose form can't open (008 US1-4)", () => {
  const draft = (targetId: number | null) => ({
    formVersion: 4,
    kind: "firearm" as const,
    mode: "edit" as const,
    targetId,
    label: "Colt Python (edit)",
    values: {},
  });

  /** A scope with `resumed` set (or not), and its two reports spied on. */
  function scopeResuming(resumedDraft: ReturnType<typeof draft> | null) {
    const scope = createSessionScope(1);
    scope.resumed = resumedDraft ? { draft: resumedDraft, state: "opening" } : null;
    scope.resumeFailed = vi.fn().mockResolvedValue(undefined);
    scope.resumeOpened = vi.fn().mockResolvedValue(undefined);
    return scope;
  }

  function renderIn(scope: SessionScope) {
    render(
      <SessionScopeContext.Provider value={scope}>
        <CollectionContext.Provider value={collection}>
          <FirearmRecordPage id={1} />
        </CollectionContext.Provider>
      </SessionScopeContext.Provider>,
    );
  }

  const notFound = () => new CommandFailure({ code: "NOT_FOUND", message: "No such firearm." });

  beforeEach(() => {
    getFirearm.mockReset();
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("reports notOpened when the firearm fails to load while its draft is opening", async () => {
    getFirearm.mockRejectedValue(notFound());
    const scope = scopeResuming(draft(1));

    renderIn(scope);

    expect(await screen.findByRole("alert")).toHaveTextContent("No such firearm.");
    await waitFor(() => expect(scope.resumeFailed).toHaveBeenCalledTimes(1));
  });

  it("reports nothing when the firearm fails to load and no draft is resuming", async () => {
    getFirearm.mockRejectedValue(notFound());
    const scope = scopeResuming(null);

    renderIn(scope);

    expect(await screen.findByRole("alert")).toHaveTextContent("No such firearm.");
    await act(async () => {});
    expect(scope.resumeFailed).not.toHaveBeenCalled();
  });

  it("reports nothing when the draft being resumed is for another record", async () => {
    getFirearm.mockRejectedValue(notFound());
    const scope = scopeResuming(draft(99));

    renderIn(scope);

    await screen.findByRole("alert");
    await act(async () => {});
    expect(scope.resumeFailed).not.toHaveBeenCalled();
  });

  it("reports nothing when the firearm loads", async () => {
    getFirearm.mockResolvedValue(firearm);
    const scope = scopeResuming(draft(1));

    renderIn(scope);

    await screen.findByRole("heading", { level: 1 });
    await act(async () => {});
    expect(scope.resumeFailed).not.toHaveBeenCalled();
  });
});

// 023 FR-011 (023 contracts/ui-review-dates.md §2).
describe("FirearmRecordPage value and verification dates (023 US1, US3)", () => {
  // The messages the actions confirm with are toasts.
  function renderWithToasts() {
    render(
      <ToastProvider>
        <CollectionContext.Provider value={collection}>
          <FirearmRecordPage id={1} />
        </CollectionContext.Provider>
      </ToastProvider>,
    );
  }

  beforeEach(() => {
    getFirearm.mockReset();
    confirmValue.mockReset().mockResolvedValue({ valueUpdatedOn: "2026-11-29" });
    markVerified.mockReset().mockResolvedValue({
      verifiedOn: "2026-11-29",
      changes: [],
      markedCount: 1,
      mountedCount: 2,
      disposedLeftOut: 0,
    });
  });

  it("shows the value's date under it in the same cell, and Last verified as a cell of its own (023 US1-8)", async () => {
    getFirearm.mockResolvedValue({ ...firearm, valueUpdatedOn: "2025-03-03", verifiedOn: null });
    renderPage();

    const value = (await screen.findByText("Replacement value")).closest(".hd-titleblock__cell")!;
    const [amount, note] = value.querySelectorAll("dd");
    expect(amount).toHaveTextContent("$1,250");
    expect(note).toHaveClass("hd-titleblock__note");
    expect(note).toHaveTextContent("Updated Mar 3, 2025 Still current");
    const cells = [...document.querySelectorAll(".hd-titleblock__cell dt")].map(
      (dt) => dt.textContent,
    );
    expect(cells.slice(-2)).toEqual(["Coverage", "Last verified"]);
    const verified = screen.getByText("Last verified").closest(".hd-titleblock__cell")!;
    expect(verified.querySelector("dd")).toHaveTextContent("Never");
  });

  it("says a value's date wasn't recorded, and shows no date for a record with no value", async () => {
    getFirearm.mockResolvedValue({ ...firearm, valueUpdatedOn: null });
    renderPage();
    expect(await screen.findByText(/Date not recorded/)).toBeInTheDocument();
  });

  it("shows no value date without a value", async () => {
    getFirearm.mockResolvedValue({ ...firearm, estimatedValue: null, valueUpdatedOn: null });
    renderPage();
    const value = (await screen.findByText("Replacement value")).closest(".hd-titleblock__cell")!;
    expect(value.querySelectorAll("dd")).toHaveLength(1);
  });

  it("marks the value as still current and the record verified, naming the record (023 US1-4, US3-1, US3-4)", async () => {
    const user = userEvent.setup();
    getFirearm.mockResolvedValue({ ...firearm, valueUpdatedOn: "2024-01-01", verifiedOn: null });
    renderWithToasts();

    await user.click(
      await screen.findByRole("button", { name: /^Mark the value of .* as still current$/ }),
    );
    expect(confirmValue).toHaveBeenCalledWith({ kind: "firearm", id: 1 });
    expect(await screen.findByText(/as still current\.$/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Mark .* verified$/ }));
    expect(markVerified).toHaveBeenCalledWith([{ kind: "firearm", id: 1 }]);
    expect(
      await screen.findByText(/verified, with 2 records mounted on it\.$/),
    ).toBeInTheDocument();
  });

  it("offers neither action on a disposed record, and still shows its dates (023 US3-9)", async () => {
    getFirearm.mockResolvedValue({
      ...firearm,
      status: "disposed",
      dispositionType: "sold",
      dispositionRecipient: "Jane",
      dispositionDate: "2025-01-01",
      valueUpdatedOn: "2024-02-02",
      verifiedOn: "2024-05-05",
    });
    renderPage();

    expect(await screen.findByText("Updated Feb 2, 2024")).toBeInTheDocument();
    expect(screen.getByText("May 5, 2024")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /still current/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Mark .* verified$/ })).not.toBeInTheDocument();
  });
});

describe("FirearmRecordPage acquisition (027 US1-4, FR-006)", () => {
  it("shows How acquired as Not recorded above Acquired from", async () => {
    getFirearm.mockReset().mockResolvedValue({ ...firearm, acquisitionSource: "Gun show" });
    renderPage();

    const how = await screen.findByText("How acquired", { selector: "dt" });
    expect(how.nextElementSibling).toHaveTextContent("Not recorded");
    expect(how.parentElement!.nextElementSibling).toHaveTextContent("Acquired fromGun show");
  });
});

// 029 FR-004, FR-006: the page says where the firearm is kept.
describe("FirearmRecordPage storage location (029 FR-004)", () => {
  const withLocations = {
    ...collection,
    storageLocations: {
      locations: [{ id: 2, name: "Cabin", notes: null }],
      unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
    },
  } as unknown as CollectionState;

  function renderWith(record: FirearmDetail) {
    getFirearm.mockResolvedValue(record);
    render(
      <CollectionContext.Provider value={withLocations}>
        <FirearmRecordPage id={1} />
      </CollectionContext.Provider>,
    );
  }

  it("names the location, or says there is none", async () => {
    renderWith({ ...firearm, storageLocationId: 2 });
    const cell = (await screen.findByText("Storage location")).closest(".hd-titleblock__cell")!;
    expect(cell).toHaveTextContent("Cabin");
  });

  it("reads No storage location when it has none", async () => {
    renderWith({ ...firearm, storageLocationId: null });
    const cell = (await screen.findByText("Storage location")).closest(".hd-titleblock__cell")!;
    expect(cell).toHaveTextContent("No storage location");
  });
});

// #495
describe("FirearmRecordPage coverage button", () => {
  const policy = {
    id: 7,
    name: "Vault Schedule",
    insuranceCompany: "Acme Mutual",
    effectiveStartDate: "2025-01-01",
    effectiveEndDate: "2099-01-01",
  } as InsurancePolicy;

  beforeEach(() => {
    getFirearm.mockReset();
    Element.prototype.scrollIntoView = vi.fn();
  });

  it("reads Edit coverage on a scheduled firearm and opens the coverage dialog", async () => {
    const user = userEvent.setup();
    getFirearm.mockResolvedValue({
      ...firearm,
      insurancePolicyId: 7,
      scheduledCoverageAmount: 1250,
    });
    render(
      <CollectionContext.Provider
        value={{ ...collection, policies: [policy], policiesById: new Map([[7, policy]]) }}
      >
        <FirearmRecordPage id={1} />
      </CollectionContext.Provider>,
    );

    await user.click(await screen.findByRole("button", { name: "Edit coverage" }));

    expect(await screen.findByRole("dialog", { name: "Insurance coverage" })).toBeInTheDocument();
  });

  it("reads Assign on an unscheduled firearm", async () => {
    getFirearm.mockResolvedValue(firearm);
    renderPage();

    expect(await screen.findByRole("button", { name: "Assign" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Edit coverage" })).toBeNull();
  });
});
