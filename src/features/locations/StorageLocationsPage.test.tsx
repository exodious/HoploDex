import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { render, setResumedDraft } from "../../test/sessionScope";
import { currentDraft } from "../session/usePendingDraft";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { StorageLocationsPage } from "./StorageLocationsPage";
import type { ListStorageLocationsOutput } from "./types";

const getImpact = vi.fn();
const updateLocation = vi.fn();
const deleteLocation = vi.fn();
vi.mock("./storageLocationService", () => ({
  createStorageLocation: vi.fn(),
  updateStorageLocation: (_scope: unknown, id: number, input: unknown) => updateLocation(id, input),
  moveToStorageLocation: vi.fn(),
  getStorageLocationDeletionImpact: (_scope: unknown, id: number) => getImpact(id),
  deleteStorageLocation: (_scope: unknown, id: number, to: unknown) => deleteLocation(id, to),
}));

const listing: ListStorageLocationsOutput = {
  locations: [
    {
      id: 1,
      name: "Cabin",
      notes: "Up north",
      firearmCount: 1,
      accessoryCount: 2,
      value: 2500,
      disposedCount: 1,
    },
    {
      id: 2,
      name: "Home",
      notes: null,
      firearmCount: 0,
      accessoryCount: 0,
      value: 0,
      disposedCount: 0,
    },
  ],
  unassigned: { firearmCount: 3, accessoryCount: 0, value: 4000 },
};

const refresh = vi.fn().mockResolvedValue(undefined);

function renderPage(storageLocations: ListStorageLocationsOutput = listing) {
  render(
    <CollectionContext.Provider
      value={
        {
          loaded: true,
          refresh,
          firearms: [],
          accessories: [],
          firearmsById: new Map(),
          accessoriesById: new Map(),
          storageLocations,
        } as unknown as CollectionState
      }
    >
      <ToastProvider>
        <StorageLocationsPage />
      </ToastProvider>
    </CollectionContext.Provider>,
  );
}

beforeEach(() => {
  getImpact.mockReset().mockResolvedValue({
    counts: { firearms: 1, accessories: 2 },
    disposedCounts: { firearms: 1, accessories: 0 },
    policies: [],
    onlyLocationOf: [],
  });
  deleteLocation.mockReset().mockResolvedValue({ movedCount: 4 });
  refresh.mockClear();
});

describe("StorageLocationsPage (029 FR-002)", () => {
  it("lists each location with its notes, what is kept there and its value", () => {
    renderPage();
    expect(
      screen.getByRole("heading", { level: 1, name: "Storage locations" }),
    ).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Storage locations" });
    const cabin = within(table).getByRole("row", { name: /Cabin/ });
    expect(cabin).toHaveTextContent("Up north");
    expect(cabin).toHaveTextContent("1 firearm and 2 accessories");
    expect(cabin).toHaveTextContent("and 1 disposed of");
    expect(cabin).toHaveTextContent("$2,500");
    expect(within(table).getByRole("row", { name: /Home/ })).toHaveTextContent("Nothing kept here");
  });

  // 033 FR-008: below 50em the rows stack as cards, which can cost a table its
  // roles in WebKit, so they are spelled out; the stacked values carry labels.
  it("spells out its table roles, and labels the value and coverage for a stacked row", () => {
    renderPage();
    const table = screen.getByRole("table", { name: "Storage locations" });
    expect(table).toHaveAttribute("role", "table");
    for (const row of table.querySelectorAll("tr")) {
      expect(row).toHaveAttribute("role", "row");
      for (const cell of row.querySelectorAll("th, td")) {
        expect(["columnheader", "rowheader", "cell"]).toContain(cell.getAttribute("role"));
      }
    }
    const cabin = within(table).getByRole("row", { name: /Cabin/ });
    expect(cabin.querySelector(".hd-col--value")).toHaveAttribute("data-label", "Value");
    expect(cabin.querySelector(".hd-col--coverage")).toHaveAttribute(
      "data-label",
      "Unscheduled coverage",
    );
  });

  it("shows records with no location as a row without actions", () => {
    renderPage();
    const row = screen.getByRole("row", { name: /No storage location/ });
    expect(row).toHaveTextContent("3 firearms");
    expect(row).toHaveTextContent("$4,000");
    expect(within(row).queryByRole("button")).not.toBeInTheDocument();
  });

  it("leaves that row out when every record has a location", () => {
    renderPage({ ...listing, unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 } });
    expect(screen.queryByRole("row", { name: /No storage location/ })).not.toBeInTheDocument();
  });

  it("explains what locations are for, with the primary action, when there are none", async () => {
    const user = userEvent.setup();
    renderPage({ locations: [], unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 } });
    expect(screen.getByText("Say where everything is kept")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add storage location" }));
    expect(await screen.findByRole("dialog", { name: "Add storage location" })).toBeInTheDocument();
  });

  it("offers Add firearms and accessories…, Edit and Delete on each location", async () => {
    const user = userEvent.setup();
    renderPage();
    const cabin = screen.getByRole("row", { name: /Cabin/ });
    await user.click(within(cabin).getByRole("button", { name: "Edit Cabin" }));
    expect(
      await screen.findByRole("dialog", { name: "Edit storage location" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/Name/)).toHaveValue("Cabin");
  });

  it("asks where the records go before deleting, then deletes and refreshes", async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(screen.getByRole("button", { name: "Delete Cabin" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("1 firearm and 2 accessories, and 1 firearm you disposed of");
    const confirm = within(dialog).getByRole("button", { name: "Delete storage location" });
    expect(confirm).toBeDisabled();

    await user.click(within(dialog).getByRole("radio", { name: /Move to another location/ }));
    await user.click(within(dialog).getByRole("combobox", { name: /Move to/ }));
    await user.click(await screen.findByRole("option", { name: "Home" }));
    await user.click(confirm);

    expect(deleteLocation).toHaveBeenCalledWith(1, 2);
    expect(refresh).toHaveBeenCalled();
  });

  it("deletes with no location as the destination", async () => {
    const user = userEvent.setup();
    renderPage();
    await user.click(screen.getByRole("button", { name: "Delete Cabin" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("radio", { name: /Leave with no location/ }));
    await user.click(within(dialog).getByRole("button", { name: "Delete storage location" }));
    expect(deleteLocation).toHaveBeenCalledWith(1, null);
  });

  it("refuses to delete a location a policy applies only at, and names the policy", async () => {
    const user = userEvent.setup();
    getImpact.mockResolvedValue({
      counts: { firearms: 0, accessories: 0 },
      disposedCounts: { firearms: 0, accessories: 0 },
      policies: [{ id: 5, name: "Cabin policy" }],
      onlyLocationOf: [{ id: 5, name: "Cabin policy" }],
    });
    renderPage();
    await user.click(screen.getByRole("button", { name: "Delete Home" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("Cabin policy applies only at this storage location");
    expect(within(dialog).getByRole("button", { name: "Delete storage location" })).toBeDisabled();
  });

  it("deletes an empty location after one question", async () => {
    const user = userEvent.setup();
    getImpact.mockResolvedValue({
      counts: { firearms: 0, accessories: 0 },
      disposedCounts: { firearms: 0, accessories: 0 },
      policies: [],
      onlyLocationOf: [],
    });
    renderPage();
    await user.click(screen.getByRole("button", { name: "Delete Home" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Delete storage location" }));
    expect(deleteLocation).toHaveBeenCalledWith(2, null);
  });
});

// #491: an edit kept through a lock opens again from this page.
describe("StorageLocationsPage with a resumed edit (003 FR-039)", () => {
  afterEach(() => setResumedDraft(null));

  it("opens the Edit dialog filled, and saving updates that location", async () => {
    const user = userEvent.setup();
    updateLocation.mockResolvedValue({ id: 1, name: "Lodge", notes: "Up north" });
    renderPage();
    await user.click(screen.getByRole("button", { name: "Edit Cabin" }));
    await user.clear(screen.getByLabelText(/^Name/));
    await user.type(screen.getByLabelText(/^Name/), "Lodge");
    const draft = currentDraft();
    expect(draft).toMatchObject({ kind: "location", mode: "edit", targetId: 1 });

    cleanup();
    setResumedDraft(draft);
    renderPage();
    const dialog = await screen.findByRole("dialog", { name: "Edit storage location" });
    expect(within(dialog).getByLabelText(/^Name/)).toHaveValue("Lodge");
    expect(within(dialog).getByLabelText("Notes")).toHaveValue("Up north");
    await user.click(within(dialog).getByRole("button", { name: "Save changes" }));
    expect(updateLocation).toHaveBeenCalledWith(1, { name: "Lodge", notes: "Up north" });
  });
});
