import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { AccessoryDetail, AccessorySummary } from "../accessories/types";
import type { FirearmSummary } from "../browse/types";
import type { FirearmDetail } from "../firearms/types";
import type { InsurancePolicy } from "../insurance/types";
import { SessionContext } from "../session/sessionStore";
import type { SessionState } from "../session/sessionStore";
import type { DatabaseStatus, Draft } from "../databases/types";
import { FORM_VERSION as FIREARM_FORM_VERSION } from "../firearms/FirearmForm";
import { FORM_VERSION as DISPOSE_FORM_VERSION } from "../firearms/DisposeDialog";
import { FORM_VERSION as ACCESSORY_FORM_VERSION } from "../accessories/AccessoryForm";
import { AppShell } from "./AppShell";
import { saveAppearance } from "./appearance";
import { CollectionContext } from "./collectionStore";
import type { CollectionState } from "./collectionStore";
import { ACCESSORY_KINDS, FIREARM_TYPES } from "../../test/collectionFixtures";
import { peekResumedDraft, render, setResumedDraft } from "../../test/sessionScope";

const getFirearm = vi.fn();
const deleteFirearm = vi.fn();
const listFirearms = vi.fn();
const getAccessory = vi.fn();
const listAccessories = vi.fn();

// The accessory form's make, model, cartridge and caliber use the shared
// entry commands (006 FR-003).
vi.mock("../firearms/firearmsService", () => ({
  getFirearm: (_scope: unknown, id: number) => getFirearm(id),
  deleteFirearm: (_scope: unknown, id: number, confirmed: boolean) => deleteFirearm(id, confirmed),
  settleEntry: async (_scope: unknown, _field: string, text: string) => ({
    value: text.trim(),
    changedBy: null,
    derivedCaliber: null,
  }),
  suggestEntries: async () => [],
}));
vi.mock("../bulkEdit/bulkEditService", () => ({
  previewBulkEdit: async () => ({
    changing: 1,
    unchanged: 0,
    leftOut: [],
    notApplicable: [],
    clearing: [],
  }),
}));
vi.mock("../accessories/accessoriesService", () => ({
  getAccessory: (_scope: unknown, id: number) => getAccessory(id),
  listAccessories: (_scope: unknown, input: unknown) => listAccessories(input),
}));
vi.mock("../browse/browseService", () => ({
  listFirearms: (_scope: unknown, input: unknown) => listFirearms(input),
}));
const markVerified = vi.fn();
vi.mock("../review/reviewService", () => ({
  markVerified: (_scope: unknown, records: unknown) => markVerified(records),
}));
// The dialog's own tests cover it; here it only says that it restored something.
vi.mock("../restore/RestoreFromBackupDialog", () => ({
  RestoreFromBackupDialog: ({ onRestored }: { onRestored?: () => void }) => (
    <button type="button" onClick={onRestored}>
      Restored from backup
    </button>
  ),
}));
// The media panels and thumbnails talk to Tauri; they aren't under test.
vi.mock("../media/PhotoGallery", () => ({ PhotoGallery: () => null }));
// Stands in for a text field and a menu on the page itself, outside any
// dialog, so the shell's own guards are what keep Escape from going back.
vi.mock("../media/DocumentList", async () => {
  const { DateField } = await import("../../components");
  return {
    DocumentList: () => (
      <>
        <input aria-label="Page field" />
        <textarea aria-label="Page note" />
        <DateField label="Page date" value="" onValueChange={() => {}} />
      </>
    ),
  };
});
vi.mock("../browse/FirearmThumbnail", () => ({ FirearmThumbnail: () => null }));
// 030: the slideshow's one photo, of the Colt.
vi.mock("../media/mediaService", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../media/mediaService")>()),
  listPhotoRefs: async () => [
    { id: 51, owner: { kind: "firearm", id: 1 } },
    { id: 52, owner: { kind: "firearm", id: 1 } },
  ],
  getPhotoOriginal: async () => new ArrayBuffer(4),
}));
// The Insurance page's search (024); the shell's tests care only that it is kept.
vi.mock("../insurance/insuranceService", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../insurance/insuranceService")>()),
  listInsurancePolicies: async () => [],
}));

const policy: InsurancePolicy = {
  coversEveryStorageLocation: null,
  storageLocationIds: [],
  id: 7,
  name: "Collector Floater",
  policyNumber: "CF-100",
  insuranceCompany: "Acme Mutual",
  companyContact: null,
  agentName: null,
  agentContact: null,
  notes: null,
  blanketCoverageLimit: null,
  limitPerRecord: null,
  mountedAccessoriesShareLimit: null,
  coversUnattachedAccessories: null,
  effectiveStartDate: "2026-01-01",
  effectiveEndDate: "2027-01-01",
  createdAt: "2026-01-01 00:00:00",
  updatedAt: "2026-01-01 00:00:00",
  isInForce: true,
  isExpired: false,
  isExpiringSoon: false,
  expiringWarning: false,
  expiredWarning: false,
};

const summary: FirearmSummary = {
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
  estimatedValue: 1250,
  valueUpdatedOn: null,
  verifiedOn: null,
  valueOverdue: false,
  verificationDue: false,
  insuranceWarning: "none",
  insurancePolicyId: policy.id,
  scheduledCoverageAmount: 1250,
  mountedOn: null,
  mountedCounts: { firearms: 0, accessories: 0 },
};

// An uninsured one, so the collection offers "Review insurance".
const uninsured: FirearmSummary = {
  ...summary,
  id: 2,
  make: "Ruger",
  model: "10/22",
  serialNumber: "R2",
  insuranceWarning: "uninsured",
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
};

const detail: FirearmDetail = {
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
  insurancePolicyId: policy.id,
  scheduledCoverageAmount: 1250,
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
  mountedOn: null,
  mount: { chain: [], mounted: [] },
  dispositionHistory: [],
};

const opticSummary: AccessorySummary = {
  storageLocationId: null,
  id: 3,
  accessoryKindId: 1,
  kindName: "Optic",
  genericThumbnailKey: "optic",
  make: "Leupold",
  model: "VX-5HD 3-15x44",
  serialNumber: "L-5521",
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
};

const opticDetail: AccessoryDetail = {
  storageLocationId: null,
  id: 3,
  accessoryKindId: 1,
  make: "Leupold",
  model: "VX-5HD 3-15x44",
  serialNumber: "L-5521",
  caliber: null,
  cartridge: null,
  notes: null,
  status: "active",
  estimatedValue: 1000,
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
  insurancePolicyId: null,
  scheduledCoverageAmount: null,
  mountedOn: null,
  thumbnailPhotoId: null,
  createdAt: "2025-01-01 00:00:00",
  updatedAt: "2025-01-01 00:00:00",
  dispositionHistory: [],
  mount: { chain: [], mounted: [] },
};

const OPTIC = "Leupold VX-5HD 3-15x44 · Optic";

const collection: CollectionState = {
  firearms: [summary, uninsured],
  firearmsById: new Map([
    [summary.id, summary],
    [uninsured.id, uninsured],
  ]),
  accessories: [opticSummary],
  accessoriesById: new Map([[opticSummary.id, opticSummary]]),
  accessoryKinds: { kinds: ACCESSORY_KINDS },
  accessoryKindsFailed: false,
  summary: null,
  policies: [policy],
  policiesById: new Map([[policy.id, policy]]),
  actionTypes: { actions: [], allowedByFirearmType: {} },
  actionTypesFailed: false,
  firearmTypes: { types: FIREARM_TYPES },
  firearmTypesFailed: false,
  registrationClasses: { classes: [] },
  registrationClassesFailed: false,
  loaded: true,
  error: null,
  revision: 1,
  refresh: async () => {},
};

// An open database whose notes were all dismissed.
const session = {
  status: {
    name: "Main collection",
    notes: { diskEncryption: false },
    screenLockSupported: true,
    flatpak: false,
    settings: {
      backups: {
        enabled: true,
        keepCount: 5,
        location: { kind: "default", path: "/tmp/HoploDex backups", available: true },
      },
      lock: { idleMinutes: 10, onScreenLock: false },
      review: { valueMonths: 12, verificationMonths: 12 },
    },
  },
} as unknown as SessionState;

function renderShell(state: CollectionState = collection) {
  return render(
    <SessionContext.Provider value={session}>
      <CollectionContext.Provider value={state}>
        <AppShell />
      </CollectionContext.Provider>
    </SessionContext.Provider>,
  );
}

async function openColt(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Colt Python" }));
  await screen.findByRole("heading", { level: 1, name: "Colt Python" });
}

const backLink = () => document.querySelector(".hd-backlink");

const onCollection = () =>
  expect(screen.getByRole("heading", { level: 1, name: "Collection" })).toBeInTheDocument();

// 001 US1-18
describe("Escape goes back wherever a back link shows", () => {
  beforeEach(() => {
    // jsdom has no scrolling; the shell scrolls on every page change.
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  it("returns from a firearm to the collection, and does nothing on the collection", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    expect(backLink()).toHaveTextContent("Collection");
    expect(backLink()).toHaveAttribute("aria-keyshortcuts", "Escape");
    // The shortcut is shown on the control, not only announced (001 FR-040).
    expect(backLink()?.querySelector("kbd")).toHaveTextContent("Esc");

    await user.keyboard("{Escape}");
    onCollection();

    await user.keyboard("{Escape}");
    onCollection();
  });

  // 001 US3-17
  it("retraces firearm → policy one step at a time", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    await user.click(screen.getByRole("button", { name: policy.name }));
    await screen.findByRole("heading", { name: policy.name });
    expect(backLink()).toHaveTextContent("Colt Python");

    await user.keyboard("{Escape}");
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });

    await user.keyboard("{Escape}");
    onCollection();
  });

  // 001 US3-17
  it("returns from the Insurance page when a link led there", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(await screen.findByRole("button", { name: "Review insurance" }));
    expect(screen.getByRole("heading", { level: 1, name: "Insurance" })).toBeInTheDocument();

    await user.keyboard("{Escape}");
    onCollection();
  });

  // 001 US3-17
  it("closes an open dialog without leaving the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    await user.click(screen.getByRole("button", { name: "Edit" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Colt Python" })).toBeInTheDocument();
  });
});

// 001 US1-18
describe("Escape stays on a record while something else wants it (001 FR-040, US1-18)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  // The page is aria-hidden behind an open modal, but still the page.
  const onColt = () => {
    expect(
      screen.getByRole("heading", { level: 1, name: "Colt Python", hidden: true }),
    ).toBeInTheDocument();
    expect(backLink()).toHaveTextContent("Collection");
  };

  async function openEdit(user: ReturnType<typeof userEvent.setup>) {
    await user.click(screen.getByRole("button", { name: "Edit" }));
    return screen.findByRole("dialog");
  }

  it("does not go back while the user is typing in a field on the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);

    await user.click(screen.getByLabelText("Page field"));
    await user.keyboard("abc{Escape}");
    onColt();
    expect(screen.getByLabelText("Page field")).toHaveValue("abc");

    await user.click(screen.getByLabelText("Page note"));
    await user.keyboard("{Escape}");
    onColt();

    // Out of the field, the same key goes back.
    await user.click(screen.getByRole("heading", { level: 1, name: "Colt Python" }));
    await user.keyboard("{Escape}");
    onCollection();
  });

  it("closes a menu open on the page itself without leaving the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    // The calendar keeps focus on its trigger button, not in a text field.
    await user.click(screen.getByRole("button", { name: "Choose page date from a calendar" }));
    expect(document.querySelector(".hd-popover")).not.toBeNull();
    expect(document.querySelector(".hd-dialog__content")).toBeNull();

    await user.keyboard("{Escape}");
    expect(document.querySelector(".hd-popover")).toBeNull();
    onColt();

    // Closing it returns focus to the date's text field, which still holds Escape.
    expect(screen.getByLabelText("Page date")).toHaveFocus();
    await user.keyboard("{Escape}");
    onColt();

    // Out of the field, the same key goes back.
    await user.click(screen.getByRole("heading", { level: 1, name: "Colt Python" }));
    await user.keyboard("{Escape}");
    onCollection();
  });

  it("closes the edit dialog from a text field inside it without leaving the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    const dialog = await openEdit(user);
    const make = within(dialog).getByLabelText(/^Make/);
    await user.click(make);
    expect(make).toHaveFocus();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    onColt();
  });

  it("closes an open select list, then the dialog, without leaving the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    const dialog = await openEdit(user);
    const physical = within(dialog).getByRole("button", { name: /Physical details/ });
    if (physical.getAttribute("aria-expanded") === "false") await user.click(physical);
    await user.click(within(dialog).getByRole("combobox", { name: "Condition" }));
    expect(await screen.findByRole("listbox")).toBeInTheDocument();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    onColt();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    onColt();
  });

  it("closes an open calendar, then the dialog, without leaving the page", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    const dialog = await openEdit(user);
    await user.click(
      within(dialog).getByRole("button", { name: "Choose date acquired from a calendar" }),
    );
    const calendar = document.querySelector(".hd-popover");
    expect(calendar).not.toBeNull();

    await user.keyboard("{Escape}");
    expect(document.querySelector(".hd-popover")).toBeNull();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    onColt();

    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    onColt();
  });
});

describe("Resumed pending changes open where their form is (003 FR-039)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });
  afterEach(() => setResumedDraft(null));

  /** The Colt's edit form, as a draft keeps it, with new notes. */
  const coltValues = {
    make: "Colt",
    model: "Python",
    nickname: "",
    caliber: ".357",
    firearmTypeId: "1",
    serialNumber: "V1",
    noSerialAttested: false,
    notes: "Kept at the lock",
    accessories: "",
    barrelLength: "",
    overallLength: "",
    weightPounds: "",
    weightOunces: "",
    capacity: "",
    finish: "",
    condition: "",
    estimatedValue: "1,250",
    acquisitionType: null,
    acquisitionSource: "",
    acquisitionDate: "",
    acquisitionPrice: "",
    dispositionType: "",
    dispositionRecipient: "",
    dispositionDate: "",
    dispositionPrice: "",
    origin: "",
    yearOfManufacture: "",
    countryOfManufacture: "",
    importerName: "",
    originalMake: "",
    originalModel: "",
    originalSerialNumber: "",
  };

  /** Each form keeps drafts of its own version; the firearm form's is
   * `FIREARM_FORM_VERSION`, the others' 1 (the dispose dialog's, its own). */
  function resume(draft: Omit<Draft, "formVersion" | "label">) {
    const formVersion =
      draft.kind === "firearm" && (draft.mode === "add" || draft.mode === "edit")
        ? FIREARM_FORM_VERSION
        : draft.mode === "dispose"
          ? DISPOSE_FORM_VERSION
          : 1;
    setResumedDraft({ formVersion, label: "Colt Python", ...draft });
  }

  // 003 US6-6: resuming reopens the edit form with the kept input.
  it("an edit reopens the firearm's edit form with the changes", async () => {
    resume({ kind: "firearm", mode: "edit", targetId: 1, values: coltValues });
    renderShell();

    const form = await screen.findByRole("dialog", { name: "Edit Colt Python" });
    expect(within(form).getByLabelText("Notes")).toHaveValue("Kept at the lock");
    // On the firearm's record, behind the modal form.
    expect(
      screen.getByRole("heading", { level: 1, name: "Colt Python", hidden: true }),
    ).toBeInTheDocument();
    expect(peekResumedDraft()).toBeNull();
  });

  it("a new firearm reopens the add form with the changes", async () => {
    resume({
      kind: "firearm",
      mode: "add",
      targetId: null,
      values: { ...coltValues, make: "Sako", model: "85", serialNumber: "" },
    });
    renderShell();

    const form = await screen.findByRole("dialog", { name: "Add firearm" });
    expect(within(form).getByLabelText(/^Make/)).toHaveValue("Sako");
  });

  it("a coverage change reopens the coverage dialog with it", async () => {
    resume({
      kind: "firearm",
      mode: "coverage",
      targetId: 1,
      values: { policyId: String(policy.id), amount: "2,000" },
    });
    renderShell();

    const dialog = await screen.findByRole("dialog", { name: "Insurance coverage" });
    expect(within(dialog).getByLabelText(/^Scheduled amount/)).toHaveValue("2,000");
  });

  it("a policy edit reopens the policy's edit form with the changes", async () => {
    setResumedDraft({
      formVersion: 3,
      kind: "policy",
      mode: "edit",
      targetId: policy.id,
      label: "Collector Floater (edit)",
      values: {
        name: "Collector Floater",
        policyNumber: "CF-100",
        insuranceCompany: "Acme Mutual",
        companyContact: "",
        agentName: "Dana",
        agentContact: "",
        notes: "",
        blanketCoverageLimit: "",
        hasUnscheduled: "",
        limitPerRecord: "",
        mountedShare: "",
        coversUnattached: "",
        appliesWhere: "",
        locationIds: [],
        effectiveStartDate: "2026-01-01",
        effectiveEndDate: "2027-01-01",
      },
    });
    renderShell();

    const form = await screen.findByRole("dialog", { name: "Edit Collector Floater" });
    expect(within(form).getByLabelText("Agent name")).toHaveValue("Dana");
  });
});

// 006 US1, 006 contracts/ui-accessories.md §1.
describe("The Accessories tab (006 FR-016)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
    getAccessory.mockReset().mockResolvedValue(opticDetail);
    listAccessories.mockReset().mockResolvedValue({
      groups: [{ key: "All", host: null, accessories: [opticSummary] }],
    });
  });

  it("puts the tabs in the order Collection, Accessories, Locations, Insurance", () => {
    renderShell();

    const tabs = within(screen.getByRole("navigation", { name: "Sections" }))
      .getAllByRole("button")
      .map(
        (tab) => /^(Collection|Accessories|Locations|Insurance)/.exec(tab.textContent ?? "")?.[1],
      );
    expect(tabs).toEqual(["Collection", "Accessories", "Locations", "Insurance"]);
  });

  it("opens the Accessories page from its tab, and marks the tab current", async () => {
    const user = userEvent.setup();
    renderShell();

    const tab = within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", {
      name: /^Accessories/,
    });
    await user.click(tab);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Accessories" }),
    ).toBeInTheDocument();
    expect(tab).toHaveAttribute("aria-current", "page");
    expect(await screen.findByRole("button", { name: OPTIC })).toBeInTheDocument();
  });

  it("opens the add-accessory form from Add accessory", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(
      within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", {
        name: /^Accessories/,
      }),
    );

    await user.click(await screen.findByRole("button", { name: "Add accessory" }));

    const form = await screen.findByRole("dialog", { name: "Add accessory" });
    expect(within(form).getByRole("combobox", { name: /^Kind/ })).toBeInTheDocument();
  });

  it("opens an accessory's record from its name, and Back returns to the list", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(
      within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", {
        name: /^Accessories/,
      }),
    );

    await user.click(await screen.findByRole("button", { name: OPTIC }));
    await screen.findByRole("heading", { level: 1, name: OPTIC });
    expect(getAccessory).toHaveBeenCalledWith(3);
    expect(backLink()).toHaveTextContent("Accessories");
    // The Accessories tab stays current on its records.
    expect(
      within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", {
        name: /^Accessories/,
      }),
    ).toHaveAttribute("aria-current", "page");

    await user.keyboard("{Escape}");
    expect(
      await screen.findByRole("heading", { level: 1, name: "Accessories" }),
    ).toBeInTheDocument();
  });
});

// 022 US4-3, FR-009, FR-013: each open of a database starts both pages at
// Make & model, A to Z, and each page's sort is its own.
describe("The Sort by menus at the start of an open (022 FR-009)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
    listAccessories.mockReset().mockResolvedValue({
      groups: [{ key: "All", host: null, accessories: [opticSummary] }],
    });
  });

  it("starts both pages at Make & model, and keeps each page's sort its own", async () => {
    const user = userEvent.setup();
    renderShell();
    await screen.findByRole("button", { name: "Sort by, Make & model, a to z" });
    expect(listFirearms).toHaveBeenCalledWith(
      expect.objectContaining({ sort: { by: "make_model", direction: "asc" } }),
    );

    await user.click(screen.getByRole("button", { name: /^Sort by/ }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Est. value" }));
    await screen.findByRole("button", { name: "Sort by, Est. value, highest first" });

    const tabs = within(screen.getByRole("navigation", { name: "Sections" }));
    await user.click(tabs.getByRole("button", { name: /^Accessories/ }));
    await screen.findByRole("heading", { level: 1, name: "Accessories" });
    expect(screen.getByRole("button", { name: "Sort by, Make & model, a to z" })).toBeVisible();

    await user.click(tabs.getByRole("button", { name: /^Collection/ }));
    expect(
      await screen.findByRole("button", { name: "Sort by, Est. value, highest first" }),
    ).toBeVisible();
  });
});

describe("Resumed accessory pending changes open where their form is (006 FR-027; 003 FR-039)", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
    getAccessory.mockReset().mockResolvedValue(opticDetail);
    listAccessories.mockReset().mockResolvedValue({
      groups: [{ key: "All", host: null, accessories: [opticSummary] }],
    });
  });
  afterEach(() => setResumedDraft(null));

  /** Each accessory form and dialog keeps drafts of version 1, the add and
   * edit form (`ACCESSORY_FORM_VERSION`) and the dispose dialog of their own. */
  function resume(draft: Omit<Draft, "formVersion" | "label">, label = `${OPTIC} (edit)`) {
    setResumedDraft({
      formVersion:
        draft.kind === ("bulkEdit" as Draft["kind"])
          ? 1
          : draft.mode === "dispose"
            ? DISPOSE_FORM_VERSION
            : draft.mode === "add" || draft.mode === "edit"
              ? ACCESSORY_FORM_VERSION
              : 1,
      label,
      ...draft,
    });
  }

  // #496: a bulk edit has no single record, and goes back to the list it was made on.
  it("a bulk edit reopens over the Accessories page with only its accessories selected", async () => {
    const second: AccessorySummary = { ...opticSummary, id: 4, model: "Mark 4" };
    listAccessories.mockResolvedValue({
      groups: [{ key: "All", host: null, accessories: [opticSummary, second] }],
    });
    resume(
      {
        kind: "bulkEdit" as Draft["kind"],
        mode: "edit",
        targetId: null,
        values: {
          firearmIds: [],
          accessoryIds: [3],
          ticked: ["make"],
          values: { make: "Walther" },
        },
      },
      "1 accessory (edit)",
    );
    renderShell({
      ...collection,
      accessories: [opticSummary, second],
      accessoriesById: new Map([
        [opticSummary.id, opticSummary],
        [second.id, second],
      ]),
    });

    const form = await screen.findByRole("dialog", { name: "Edit 1 accessory" });
    expect(within(form).getByRole("combobox", { name: "Make" })).toHaveValue("Walther");
    expect(
      screen.getByRole("heading", { level: 1, name: "Accessories", hidden: true }),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(document.querySelector(".hd-selection-bar__text")).toHaveTextContent("1 selected"),
    );
  }, 60_000);

  it("a new accessory reopens the add form with the changes", async () => {
    resume(
      { kind: "accessory", mode: "add", targetId: null, values: { make: "Walther" } },
      "New accessory",
    );
    renderShell();

    const form = await screen.findByRole("dialog", { name: "Add accessory" });
    expect(within(form).getByLabelText(/^Make/)).toHaveValue("Walther");
    expect(peekResumedDraft()).toBeNull();
  });

  it("an edit reopens the accessory's edit form on its record, with the changes", async () => {
    resume({
      kind: "accessory",
      mode: "edit",
      targetId: 3,
      values: { notes: "Kept at the lock" },
    });
    renderShell();

    const form = await screen.findByRole("dialog", { name: `Edit ${OPTIC}` });
    expect(within(form).getByLabelText(/^Notes/)).toHaveValue("Kept at the lock");
    expect(getAccessory).toHaveBeenCalledWith(3);
    // On the accessory's record, behind the modal form.
    expect(
      screen.getByRole("heading", { level: 1, name: OPTIC, hidden: true }),
    ).toBeInTheDocument();
    expect(peekResumedDraft()).toBeNull();
  });

  it("a disposal reopens the dispose dialog with the changes", async () => {
    resume(
      {
        kind: "accessory",
        mode: "dispose",
        targetId: 3,
        values: {
          dispositionType: "sold",
          recipient: "Jane Doe",
          date: "2025-06-15",
          price: "800",
        },
      },
      `${OPTIC} (disposal)`,
    );
    renderShell();

    const dialog = await screen.findByRole("dialog", { name: "Mark as disposed" });
    expect(within(dialog).getByLabelText("Transferred to")).toHaveValue("Jane Doe");
    expect(within(dialog).getByLabelText(/^Price received/)).toHaveValue("800");
    expect(dialog).toHaveTextContent(OPTIC);
  });

  it("a restore reopens the restore dialog on a disposed accessory", async () => {
    getAccessory.mockResolvedValue({
      ...opticDetail,
      status: "disposed",
      dispositionType: "sold",
      dispositionRecipient: "Jane Doe",
      dispositionDate: "2025-06-15",
      dispositionPrice: 800,
    });
    resume(
      {
        kind: "accessory",
        mode: "restore",
        targetId: 3,
        values: { history: "keep", renaming: false, nickname: "" },
      },
      `${OPTIC} (restore)`,
    );
    renderShell();

    const dialog = await screen.findByRole("alertdialog", { name: "Restore to the collection?" });
    expect(within(dialog).getByRole("radio", { name: /Keep as history/ })).toBeChecked();
    expect(dialog).toHaveTextContent(OPTIC);
  });

  it("a coverage change reopens the coverage dialog with it", async () => {
    resume(
      {
        kind: "accessory",
        mode: "coverage",
        targetId: 3,
        values: { policyId: String(policy.id), amount: "900" },
      },
      `${OPTIC} (coverage)`,
    );
    renderShell();

    const dialog = await screen.findByRole("dialog", { name: "Insurance coverage" });
    expect(within(dialog).getByLabelText(/^Scheduled amount/)).toHaveValue("900");
    expect(dialog).toHaveTextContent(OPTIC);
  });
});

// #59, 003 contracts/ui-databases.md §10: the database's notes head the three list
// pages, not the record pages, and dismissing one hides it on all of them.
describe("The database's notes (#59)", () => {
  const NOTES: DatabaseStatus["notes"] = {
    diskEncryption: true,
    restoredWithPassphraseOf: "2026-09-20T09:00:00Z",
    openedBackup: {
      backupOfName: "Main collection",
      madeAt: "2026-09-20T09:00:00Z",
      beforeUpgradeTo: null,
    },
    damagedFileKeptAt: null,
    upgraded: null,
  };

  /** A session that keeps its notes in state, as the provider's status does. */
  function renderWithNotes() {
    function Harness() {
      const [notes, setNotes] = useState(NOTES);
      const value = {
        status: { ...session.status, notes },
        dismissNote: async (note: "diskEncryption" | "openedBackup" | "restored") =>
          setNotes((current) => ({
            ...current,
            ...(note === "diskEncryption" ? { diskEncryption: false } : {}),
            ...(note === "openedBackup" ? { openedBackup: null } : {}),
            ...(note === "restored" ? { restoredWithPassphraseOf: null } : {}),
          })),
      } as unknown as SessionState;
      return (
        <SessionContext.Provider value={value}>
          <CollectionContext.Provider value={collection}>
            <AppShell />
          </CollectionContext.Provider>
        </SessionContext.Provider>
      );
    }
    render(<Harness />);
  }

  const tab = (name: RegExp) =>
    within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", { name });
  const noteRegions = () =>
    ["Restored from a backup", "A backup", "Disk encryption"].map((name) =>
      screen.queryByRole("region", { name }),
    );

  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
    getAccessory.mockReset().mockResolvedValue(opticDetail);
    listAccessories.mockReset().mockResolvedValue({
      groups: [{ key: "All", host: null, accessories: [opticSummary] }],
    });
  });

  it("shows all three notes at the top of the Collection, Accessories and Insurance pages", async () => {
    const user = userEvent.setup();
    renderWithNotes();

    await screen.findByRole("heading", { level: 1, name: "Collection" });
    expect(noteRegions().every(Boolean)).toBe(true);

    await user.click(tab(/^Accessories/));
    await screen.findByRole("heading", { level: 1, name: "Accessories" });
    expect(noteRegions().every(Boolean)).toBe(true);

    await user.click(tab(/^Insurance/));
    await screen.findByRole("heading", { level: 1, name: "Insurance" });
    expect(noteRegions().every(Boolean)).toBe(true);
  });

  it("shows none of them on a firearm, accessory or policy page", async () => {
    const user = userEvent.setup();
    renderWithNotes();

    await openColt(user);
    expect(noteRegions().some(Boolean)).toBe(false);

    await user.click(screen.getByRole("button", { name: policy.name }));
    await screen.findByRole("heading", { name: policy.name });
    expect(noteRegions().some(Boolean)).toBe(false);

    await user.click(tab(/^Accessories/));
    await user.click(await screen.findByRole("button", { name: OPTIC }));
    await screen.findByRole("heading", { level: 1, name: OPTIC });
    expect(noteRegions().some(Boolean)).toBe(false);
  });

  it("hides a note on every page once it is dismissed on one", async () => {
    const user = userEvent.setup();
    renderWithNotes();
    await user.click(tab(/^Accessories/));
    await screen.findByRole("heading", { level: 1, name: "Accessories" });

    const disk = screen.getByRole("region", { name: "Disk encryption" });
    await user.click(within(disk).getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByRole("region", { name: "Disk encryption" })).not.toBeInTheDocument();
    // The others stay until each is dismissed.
    expect(screen.getByRole("region", { name: "A backup" })).toBeInTheDocument();

    await user.click(tab(/^Collection/));
    await screen.findByRole("heading", { level: 1, name: "Collection" });
    expect(screen.queryByRole("region", { name: "Disk encryption" })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "A backup" })).toBeInTheDocument();

    await user.click(tab(/^Insurance/));
    await screen.findByRole("heading", { level: 1, name: "Insurance" });
    expect(screen.queryByRole("region", { name: "Disk encryption" })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Restored from a backup" })).toBeInTheDocument();
  });
});

// 001 US2, the "keeps the search when returning from a record" regression:
// opening a record used to discard the search, grouping and view the user had
// set up. They live in the shell, so the page returned to has them.
describe("The collection's search, grouping and view survive opening a record", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockImplementation(async (input: { query?: string }) => ({
      groups: [{ key: ".357", firearms: input.query ? [summary] : [summary, uninsured] }],
    }));
  });
  afterEach(() => saveAppearance({ browseView: "list" }));

  it("returns to the same search, grouping and tiles", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.type(await screen.findByRole("searchbox"), "python");
    await user.click(screen.getByRole("button", { name: "Group by, None" }));
    await user.click(await screen.findByRole("menuitemradio", { name: "Caliber" }));
    await user.click(screen.getByRole("radio", { name: "Tiles" }));
    await waitFor(() =>
      expect(listFirearms).toHaveBeenLastCalledWith(
        expect.objectContaining({ query: "python", groupBy: "caliber" }),
      ),
    );
    await user.click(await screen.findByRole("button", { name: /Colt Python/ }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });

    await user.click(backLink() as HTMLElement);

    expect(await screen.findByRole("searchbox")).toHaveValue("python");
    expect(screen.getByRole("button", { name: "Group by, Caliber" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Tiles" })).toBeChecked();
    expect(await screen.findByRole("button", { name: /Colt Python/ })).toBeInTheDocument();
    expect(document.querySelector(".hd-tile")).not.toBeNull();
    expect(screen.queryByRole("button", { name: /Ruger 10\/22/ })).not.toBeInTheDocument();
  });
});

const insuranceTab = () =>
  within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", {
    name: /^Insurance/,
  });

describe("The Insurance page's search is kept while the database is open (024 US3-3, FR-009)", () => {
  const tab = (name: RegExp) =>
    within(screen.getByRole("navigation", { name: "Sections" })).getByRole("button", { name });

  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  it("survives leaving the page, and a new open starts empty", async () => {
    const user = userEvent.setup();
    const first = renderShell();
    await user.click(insuranceTab());
    await user.type(await screen.findByRole("searchbox", { name: "Search policies" }), "rider");
    await user.click(tab(/^Collection/));
    await screen.findByRole("heading", { level: 1, name: "Collection" });
    await user.click(insuranceTab());
    expect(await screen.findByRole("searchbox", { name: "Search policies" })).toHaveValue("rider");

    // A lock or a close unmounts the shell (`SessionProvider`).
    first.unmount();
    renderShell();
    await user.click(insuranceTab());
    expect(await screen.findByRole("searchbox", { name: "Search policies" })).toHaveValue("");
  });
});

// 001 ui-review (PR #1 regression): the Insurance tab's number counts the
// active firearms that are uninsured or under-insured, nothing else.
describe("The Insurance tab's count", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    deleteFirearm.mockReset().mockResolvedValue(undefined);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  const underInsured: FirearmSummary = { ...summary, insuranceWarning: "under_insured" };
  // Disposed firearms are left out of coverage checks, whatever their flag.
  const disposed: FirearmSummary = {
    ...uninsured,
    id: 4,
    model: "Mark IV",
    serialNumber: "R4",
    status: "disposed",
  };
  // A policy that is about to lapse is called out on the Insurance page, not
  // counted in the tab.
  const lapsing: InsurancePolicy = { ...policy, id: 8, name: "Lapsing", expiringWarning: true };

  /** The number on the Insurance tab, or 0 when it shows none. */
  const tabCount = () =>
    Number(insuranceTab().querySelector(".hd-tab__alert")?.textContent?.replace(/\D/g, "") ?? 0);

  /** The shell over a collection whose `refresh` drops the deleted firearm,
   * as the real one does after the backend deletes it. */
  function ShellOver({ all }: { all: FirearmSummary[] }) {
    const [firearms, setFirearms] = useState(all);
    const state: CollectionState = {
      ...collection,
      firearms,
      firearmsById: new Map(firearms.map((f) => [f.id, f])),
      policies: [policy, lapsing],
      policiesById: new Map([
        [policy.id, policy],
        [lapsing.id, lapsing],
      ]),
      refresh: async () => setFirearms((list) => list.filter((f) => f.id !== underInsured.id)),
    };
    return (
      <SessionContext.Provider value={session}>
        <CollectionContext.Provider value={state}>
          <AppShell />
        </CollectionContext.Provider>
      </SessionContext.Provider>
    );
  }

  it("counts only active firearms with a warning, and recounts after a delete", async () => {
    const user = userEvent.setup();
    render(<ShellOver all={[underInsured, uninsured, disposed]} />);

    // One under-insured and one uninsured firearm: not the disposed one, and
    // not the policy that is about to lapse.
    expect(tabCount()).toBe(2);

    await openColt(user);
    await user.click(screen.getByRole("button", { name: "Delete" }));
    await user.click(await screen.findByRole("button", { name: "Delete firearm" }));

    await waitFor(() => expect(deleteFirearm).toHaveBeenCalledWith(1, true));
    await waitFor(() => expect(tabCount()).toBe(1));
  });
});

// 001 ui-review (PR #1 regression): a link from one page to another is
// followed by a Back that lands on the page the user came from, and a policy
// opens on its own page.
describe("Following a link to a policy or a firearm, and Back", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockResolvedValue(detail);
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  const onePolicyPage = () => {
    expect(document.querySelectorAll(".hd-policy")).toHaveLength(1);
    expect(document.querySelector(".hd-policy__name")).toHaveTextContent(policy.name);
    // It is the policy's own page, not the Insurance listing.
    expect(screen.queryByRole("heading", { level: 1, name: "Insurance" })).not.toBeInTheDocument();
  };

  it("goes policy → firearm → Back to that policy's own page", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(insuranceTab());
    await user.click(document.querySelector<HTMLElement>("button.hd-policy__open")!);
    await screen.findByRole("heading", { name: policy.name });
    onePolicyPage();

    const card = document.querySelector<HTMLElement>(".hd-policy")!;
    await user.click(within(card).getByRole("button", { name: "Colt Python" }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(backLink()).toHaveTextContent(policy.name);

    await user.click(backLink() as HTMLElement);
    await screen.findByRole("heading", { name: policy.name });
    onePolicyPage();
  });

  // #120: a link back to a page already on the trail returns to it.
  it("goes firearm → policy → that firearm as a return, not a new step", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    await user.click(screen.getByRole("button", { name: policy.name }));
    await screen.findByRole("heading", { name: policy.name });
    expect(backLink()).toHaveTextContent("Colt Python");

    const card = document.querySelector<HTMLElement>(".hd-policy")!;
    await user.click(within(card).getByRole("button", { name: "Colt Python" }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(backLink()).toHaveTextContent("Collection");

    await user.keyboard("{Escape}");
    onCollection();
  });

  it("opens a policy's own page from the Insurance list, and Back returns to the list", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.click(insuranceTab());
    expect(screen.getByRole("heading", { level: 1, name: "Insurance" })).toBeInTheDocument();

    await user.click(document.querySelector<HTMLElement>("button.hd-policy__open")!);
    await screen.findByRole("heading", { name: policy.name });
    onePolicyPage();
    // On its own page the name is the heading, not a link to itself.
    expect(document.querySelector(".hd-policy__open")).toBeNull();
    expect(backLink()).toHaveTextContent("Insurance");

    await user.click(backLink() as HTMLElement);
    expect(await screen.findByRole("heading", { level: 1, name: "Insurance" })).toBeInTheDocument();
  });
});

// #120: following "Mounted on" or a Mounted entry to a record already on the
// back trail counts as going back to it (001 FR-040, as amended).
describe("A link to a record already on the back trail returns to it (#120)", () => {
  const COLT = "Colt Python · Handgun";
  const coltLabel = {
    record: { kind: "firearm" as const, id: 1 },
    make: "Colt",
    model: "Python",
    nickname: null,
    typeName: "Handgun",
    serialNumber: null,
    status: "active" as const,
  };
  const opticLabel = {
    ...coltLabel,
    record: { kind: "accessory" as const, id: 3 },
    make: "Leupold",
    model: "VX-5HD 3-15x44",
    typeName: "Optic",
  };
  const mountLabel = {
    ...opticLabel,
    record: { kind: "accessory" as const, id: 4 },
    make: "Warne",
    model: "RAMP",
    typeName: "Mount",
  };
  const MOUNT = "Warne RAMP · Mount";

  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
    getFirearm.mockReset().mockResolvedValue({
      ...detail,
      mount: { chain: [], mounted: [{ label: opticLabel, host: coltLabel.record, depth: 1 }] },
    });
    getAccessory.mockReset().mockImplementation(async (id: number) =>
      id === 3
        ? {
            ...opticDetail,
            mount: {
              chain: [coltLabel],
              mounted: [{ label: mountLabel, host: opticLabel.record, depth: 1 }],
            },
          }
        : {
            ...opticDetail,
            id: 4,
            make: "Warne",
            model: "RAMP",
            mount: { chain: [opticLabel, coltLabel], mounted: [] },
          },
    );
  });

  it("goes firearm → accessory → Mounted on → back to the collection in one step", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    await user.click(await screen.findByRole("button", { name: OPTIC }));
    await screen.findByRole("heading", { level: 1, name: OPTIC });
    expect(backLink()).toHaveTextContent("Colt Python");

    await user.click(screen.getByRole("button", { name: COLT }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(backLink()).toHaveTextContent("Collection");

    await user.keyboard("{Escape}");
    onCollection();
  });

  it("goes A → B → C → A straight back to A, with A's own back target", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    await user.click(await screen.findByRole("button", { name: OPTIC }));
    await screen.findByRole("heading", { level: 1, name: OPTIC });
    await user.click(await screen.findByRole("button", { name: MOUNT }));
    await screen.findByRole("heading", { level: 1, name: /^Warne RAMP/ });
    expect(backLink()).toHaveTextContent(OPTIC);

    await user.click(screen.getByRole("button", { name: COLT }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(backLink()).toHaveTextContent("Collection");

    await user.keyboard("{Escape}");
    onCollection();
  });

  it("restores the scroll position saved for the page returned to", async () => {
    const user = userEvent.setup();
    renderShell();
    await openColt(user);
    window.scrollY = 640;
    await user.click(await screen.findByRole("button", { name: OPTIC }));
    await screen.findByRole("heading", { level: 1, name: OPTIC });
    window.scrollY = 0;

    await user.click(screen.getByRole("button", { name: COLT }));
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    expect(window.scrollTo).toHaveBeenLastCalledWith(0, 640);
  });
});

// #108, #382: below 75em (1200px at the default text size) the top bar drops the wordmark and shows Import and
// Export as icons, so it fits the window's 800px minimum. The CSS does the
// hiding, so what the names rely on must stay in the markup.
describe("The top bar's narrow form keeps its accessible names (#108)", () => {
  beforeEach(() => {
    listFirearms.mockReset().mockResolvedValue({ groups: [{ key: "", firearms: [summary] }] });
  });

  it("names the brand, Import and Export, with a tooltip on the two buttons", () => {
    renderShell();
    const bar = within(document.querySelector<HTMLElement>(".hd-topbar")!);

    expect(
      bar.getByRole("button", { name: "HoploDex — go to the collection" }),
    ).toBeInTheDocument();
    for (const name of ["Import", "Export"]) {
      const button = bar.getByRole("button", { name });
      expect(button).toHaveAttribute("title", name);
      // The word stays in the page for assistive technology; CSS hides it.
      expect(button.querySelector(".hd-topbar__tool-label")).toHaveTextContent(name);
    }
    // Only the wordmark is dropped when the bar narrows: the owl is not.
    expect(document.querySelector(".hd-brand__name--wide")).toHaveTextContent("HoploDex");
    expect(document.querySelector(".hd-brand .hd-brand__mark")).not.toBeNull();
  });
});

describe("The slideshow in the app's frame (030)", () => {
  beforeEach(() => {
    listFirearms.mockResolvedValue({
      groups: [{ key: "All", firearms: [summary, uninsured] }],
      shownValue: 0,
      reviewPeriods: { valueMonths: 12, verificationMonths: 12 },
    });
    getFirearm.mockResolvedValue(detail);
    URL.createObjectURL = vi.fn(() => "blob:photo");
    URL.revokeObjectURL = vi.fn();
  });

  const photo = () => document.querySelector("[data-photo]")?.getAttribute("data-photo");

  async function startSlideshow(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await screen.findByRole("button", { name: "Slideshow" }));
    await waitFor(() => expect(photo()).toBeDefined());
  }

  // 030 US1-1, US2-8, US1-12.
  it("opens from the collection, whatever its search, and Esc or Close returns to it", async () => {
    const user = userEvent.setup();
    renderShell();
    await user.type(await screen.findByRole("searchbox"), "nothing like it");
    await startSlideshow(user);
    expect(screen.queryByRole("navigation", { name: "Sections" })).toBeNull();
    await user.keyboard("{Control>}n{/Control}");
    expect(screen.queryByRole("dialog")).toBeNull();
    await user.keyboard("{Escape}");
    onCollection();
    expect(screen.getByRole("searchbox")).toHaveValue("nothing like it");

    await startSlideshow(user);
    await user.click(screen.getByRole("button", { name: "Close" }));
    onCollection();
  });

  // 030 US3-9, FR-021.
  it.each(["the back link", "Escape"])(
    "goes from the caption to the record, and by %s back to the same photo, paused",
    async (way) => {
      const user = userEvent.setup();
      renderShell();
      await startSlideshow(user);
      await user.keyboard("{ArrowRight}");
      await waitFor(() => expect(photo()).toBeDefined());
      await user.keyboard("i");
      const left = photo();
      await user.click(await screen.findByRole("button", { name: "Open record" }));
      await screen.findByRole("heading", { level: 1, name: "Colt Python" });
      expect(backLink()).toHaveTextContent("Slideshow");
      if (way === "Escape") await user.keyboard("{Escape}");
      else await user.click(backLink()!);
      await waitFor(() => expect(photo()).toBe(left));
      expect(screen.getByRole("button", { name: "Play" })).toBeInTheDocument();
      expect(screen.getByRole("group", { name: "Details" })).toBeInTheDocument();
      // The next Escape is the slideshow's: the caption, then the slideshow.
      await user.keyboard("{Escape}{Escape}");
      onCollection();
    },
  );

  // 030 SC-005: from the collection to the record and back with no pointer.
  it("reaches a shown record and returns to its photo with the keyboard alone", async () => {
    const user = userEvent.setup();
    renderShell();
    const tabTo = async (name: string) => {
      const target = await screen.findByRole("button", { name });
      for (let i = 0; i < 100 && document.activeElement !== target; i++) await user.tab();
      expect(target).toHaveFocus();
    };
    await tabTo("Slideshow");
    await user.keyboard("{Enter}");
    await waitFor(() => expect(photo()).toBeDefined());
    await user.keyboard("i");
    const shown = photo();
    await tabTo("Open record");
    await user.keyboard("{Enter}");
    await screen.findByRole("heading", { level: 1, name: "Colt Python" });
    await user.keyboard("{Escape}");
    await waitFor(() => expect(photo()).toBe(shown));
  });

  // 030 FR-001: each start is a new slideshow, playing, with no caption.
  it("starts afresh from the button", async () => {
    const user = userEvent.setup();
    renderShell();
    await startSlideshow(user);
    await user.keyboard(" i");
    await user.click(screen.getByRole("button", { name: "Close" }));
    await startSlideshow(user);
    expect(screen.getByRole("button", { name: "Pause" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Details" })).toBeNull();
  });
});

// 036 US3-1 to US3-3, FR-004, FR-008, FR-014: the audit inside the shell.
describe("the audit in the shell", () => {
  beforeEach(() => {
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
    getFirearm.mockReset().mockImplementation(async (id: number) => ({
      ...detail,
      ...(id === 2 ? { id: 2, make: "Ruger", model: "10/22" } : {}),
    }));
    deleteFirearm.mockReset().mockResolvedValue(undefined);
    listFirearms
      .mockReset()
      .mockResolvedValue({ groups: [{ key: "", firearms: [summary, uninsured] }] });
    markVerified.mockReset().mockResolvedValue({
      verifiedOn: "2026-12-06",
      changes: [{ record: { kind: "firearm", id: 1 }, previous: null }],
      markedCount: 1,
      mountedCount: 0,
      disposedLeftOut: 0,
    });
  });

  const onStep = (name: string) => screen.findByRole("heading", { level: 1, name });

  async function startAudit(user: ReturnType<typeof userEvent.setup>) {
    await screen.findByRole("button", { name: "Colt Python" });
    await user.click(screen.getByRole("button", { name: "Audit" }));
    await onStep("Colt Python");
  }

  it("keeps the place through Esc, Resume and a record opened from a step", async () => {
    const user = userEvent.setup();
    renderShell();
    await startAudit(user);
    await user.click(screen.getByRole("button", { name: "Next" }));
    await onStep("Ruger 10/22");

    await user.keyboard("{Escape}");
    onCollection();
    expect(screen.getByRole("button", { name: "Start over" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Resume audit" }));
    await onStep("Ruger 10/22");

    await user.click(screen.getByRole("button", { name: policy.name }));
    await screen.findByRole("heading", { name: policy.name });
    await user.keyboard("{Escape}");
    await onStep("Ruger 10/22");
    expect(screen.getByText("2 of 2")).toBeInTheDocument();
  });

  it("stays in the audit and shows the next step after a delete", async () => {
    const user = userEvent.setup();
    function Shell() {
      const [state, setState] = useState(collection);
      const refresh = async () =>
        setState((s) => ({
          ...s,
          firearms: [uninsured],
          firearmsById: new Map([[uninsured.id, uninsured]]),
        }));
      return (
        <SessionContext.Provider value={session}>
          <CollectionContext.Provider value={{ ...state, refresh }}>
            <AppShell />
          </CollectionContext.Provider>
        </SessionContext.Provider>
      );
    }
    render(<Shell />);
    await startAudit(user);
    await user.click(screen.getAllByRole("button", { name: "Delete" })[0]);
    await user.click(await screen.findByRole("button", { name: "Delete firearm" }));

    await onStep("Ruger 10/22");
    expect(screen.getByRole("region", { name: "Audit" })).toBeInTheDocument();
    expect(screen.getByText("2 of 2")).toBeInTheDocument();
  });

  it("drops a record page's revert once a backup has been restored over it", async () => {
    const user = userEvent.setup();
    const marked = { ...summary, verifiedOn: "2026-12-06" };
    renderShell({
      ...collection,
      firearmsById: new Map([...collection.firearmsById, [marked.id, marked]]),
    });
    await openColt(user);
    await user.click(screen.getByRole("button", { name: "Mark Colt Python verified" }));
    await screen.findByRole("button", { name: /^Revert Last verified/ });
    await user.click(screen.getAllByRole("button", { name: "Restore from backup…" })[0]);
    await user.click(screen.getByRole("button", { name: "Restored from backup" }));

    expect(screen.queryByRole("button", { name: /^Revert Last verified/ })).toBeNull();
  });
});
