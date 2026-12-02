import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import {
  observedTargets,
  scrollAnchorTo,
  stubIntersectionObserver,
} from "../../test/intersectionObserver";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { NavigationContext } from "../app/navigation";
import type { Navigation } from "../app/navigation";
import * as databasesService from "../databases/databasesService";
import * as restoreService from "../restore/restoreService";
import * as insuranceService from "./insuranceService";
import { PolicyPage } from "./PolicyPage";
import type { InsurancePolicy } from "./types";
import { FIREARM_TYPES, ACCESSORY_KINDS } from "../../test/collectionFixtures";
import { render } from "../../test/sessionScope";

vi.mock("./insuranceService");
vi.mock("../databases/databasesService");
vi.mock("../restore/restoreService");
// 019 FR-002: the page's documents are DocumentList's, tested on their own.
vi.mock("../media/DocumentList", () => ({
  DocumentList: ({ owner }: { owner: { kind: string; id: number } }) => (
    <section aria-label="Documents" data-owner={`${owner.kind}:${owner.id}`} />
  ),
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

const collection: CollectionState = {
  firearms: [],
  firearmsById: new Map(),
  accessories: [],
  accessoriesById: new Map(),
  summary: null,
  policies: [policy],
  policiesById: new Map([[policy.id, policy]]),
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
};

const navigation: Navigation = {
  route: { page: "policy", id: policy.id },
  navigate: () => {},
  open: () => {},
  back: { label: "Colt Python", go: vi.fn() },
  openDialog: () => {},
};

function renderPage() {
  render(
    <CollectionContext.Provider value={collection}>
      <NavigationContext.Provider value={navigation}>
        <PolicyPage id={policy.id} />
      </NavigationContext.Provider>
    </CollectionContext.Provider>,
  );
}

const strip = () => document.querySelector<HTMLElement>(".hd-runhead");
const headingActions = () => document.querySelector<HTMLElement>(".hd-policy__actions")!;
const stripActions = () => strip()!.querySelector<HTMLElement>(".hd-runhead__actions")!;
const labels = (container: HTMLElement) =>
  within(container)
    .getAllByRole("button")
    .map((b) => b.getAttribute("aria-label") ?? b.textContent?.trim());

/** The title of whichever dialog is open. */
function openDialogTitle() {
  const dialog = screen.queryByRole("dialog") ?? screen.queryByRole("alertdialog");
  const titleId = dialog?.getAttribute("aria-labelledby");
  return titleId ? document.getElementById(titleId)?.textContent : undefined;
}

function scrolledPastHeader() {
  renderPage();
  expect(screen.getByRole("heading", { name: policy.name })).toBeInTheDocument();
  expect(strip()).toBeNull();
  scrollAnchorTo(-400);
  expect(strip()).not.toBeNull();
}

// 001 US3-17
describe("PolicyPage pinned strip (001 FR-041, US3-17)", () => {
  beforeEach(() => {
    stubIntersectionObserver();
    window.scrollTo = vi.fn() as unknown as typeof window.scrollTo;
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

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("waits for the card's actions, not its whole header, to scroll away (#47)", () => {
    renderPage();

    const actions = document.querySelector(".hd-policy__actions");
    expect(observedTargets()).toEqual([actions]);
    expect(actions).toHaveTextContent("Edit");
    expect(strip()).toBeNull();
    scrollAnchorTo(-10);
    expect(strip()).not.toBeNull();
  });

  it("keeps the way back, the name and the heading's actions in reach", () => {
    scrolledPastHeader();

    const back = within(strip()!).getByRole("button", { name: /Colt Python/ });
    expect(back).toHaveAttribute("aria-keyshortcuts", "Escape");
    expect(
      within(strip()!).getByRole("button", { name: /Collector Floater.*CF-100.*back to top/ }),
    ).toBeInTheDocument();
    expect(labels(stripActions())).toEqual([
      "Edit",
      "Restore from backup…",
      "Delete Collector Floater",
    ]);
    expect(labels(stripActions())).toEqual(labels(headingActions()));
  });

  it.each(["Edit", "Delete Collector Floater"])(
    "the strip's %s opens the same dialog as the heading's",
    async (action) => {
      const user = userEvent.setup();
      scrolledPastHeader();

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

describe("019 US1 - Keep a policy's paperwork with the policy", () => {
  beforeEach(() => {
    stubIntersectionObserver();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  // 019 FR-002, 019 contracts/ui-policy-documents.md §1: the card in the main
  // column and the policy's own documents in the side column, as a record page.
  it("puts the policy's documents in a column beside its card", () => {
    renderPage();
    const card = screen.getByRole("article", { name: policy.name });
    const documents = screen.getByRole("region", { name: "Documents" });
    expect(documents).toHaveAttribute("data-owner", `policy:${policy.id}`);
    const grid = card.closest(".hd-record__grid")!;
    expect(grid).toHaveClass("hd-policy-page__grid");
    expect(card.closest(".hd-record__main")?.parentElement).toBe(grid);
    expect(documents.closest(".hd-record__side")?.parentElement).toBe(grid);
    // The side column follows the card in reading and Tab order
    // (019 contracts/ui-policy-documents.md §5).
    expect(card.compareDocumentPosition(documents) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

describe("031 FR-006 - Restoring a policy closes the backups with its window", () => {
  beforeEach(() => {
    stubIntersectionObserver();
    vi.mocked(databasesService.listBackups)
      .mockReset()
      .mockResolvedValue({ folder: "/b", available: true, backups: [] });
    vi.mocked(restoreService.onRestoreSourceProgress)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(restoreService.onRestoreSourcesClosed)
      .mockReset()
      .mockReturnValue(() => {});
    vi.mocked(restoreService.closeRestoreSources).mockReset().mockResolvedValue(undefined);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("closes the opened backups when the window closes and lists them afresh when it reopens", async () => {
    const user = userEvent.setup();
    renderPage();
    expect(databasesService.listBackups).not.toHaveBeenCalled();

    await user.click(screen.getAllByRole("button", { name: "Restore from backup…" })[0]!);
    await screen.findByRole("dialog", { name: /Restore Collector Floater from a backup/ });
    expect(databasesService.listBackups).toHaveBeenCalledTimes(1);
    expect(restoreService.closeRestoreSources).not.toHaveBeenCalled();

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(restoreService.closeRestoreSources).toHaveBeenCalledTimes(1);

    await user.click(screen.getAllByRole("button", { name: "Restore from backup…" })[0]!);
    await screen.findByRole("dialog", { name: /Restore Collector Floater from a backup/ });
    expect(databasesService.listBackups).toHaveBeenCalledTimes(2);
  });
});
