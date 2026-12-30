import { describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { LocationSelect } from "./LocationSelect";
import { MoveToLocationDialog } from "./MoveToLocationDialog";
import { currentDraft } from "../session/usePendingDraft";

vi.mock("./storageLocationService", () => ({
  createStorageLocation: vi.fn().mockResolvedValue({ id: 9, name: "Safe", notes: null }),
  updateStorageLocation: vi.fn(),
}));

const collection = {
  refresh: vi.fn().mockResolvedValue(undefined),
  storageLocations: {
    locations: [
      { id: 1, name: "Cabin" },
      { id: 2, name: "Home" },
    ],
    unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
  },
} as unknown as CollectionState;

function renderSelect(onChange = vi.fn(), value: number | null = null, except?: number) {
  render(
    <CollectionContext.Provider value={collection}>
      <LocationSelect value={value} onChange={onChange} except={except} />
    </CollectionContext.Provider>,
  );
  return onChange;
}

describe("LocationSelect (029 FR-002)", () => {
  it("offers no location, each location by name, and a new one", async () => {
    const user = userEvent.setup();
    renderSelect();
    const trigger = screen.getByRole("combobox", { name: "Storage location" });
    expect(trigger).toHaveTextContent("No storage location");
    await user.click(trigger);
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "No storage location",
      "Cabin",
      "Home",
      "New storage location…",
    ]);
  });

  it("reports the chosen id, and null for no location", async () => {
    const user = userEvent.setup();
    const onChange = renderSelect(vi.fn(), 2);
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    await user.click(await screen.findByRole("option", { name: "Cabin" }));
    expect(onChange).toHaveBeenLastCalledWith(1);
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    await user.click(await screen.findByRole("option", { name: "No storage location" }));
    expect(onChange).toHaveBeenLastCalledWith(null);
  });

  it("leaves out the excepted location", async () => {
    const user = userEvent.setup();
    renderSelect(vi.fn(), null, 1);
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    expect(screen.queryByRole("option", { name: "Cabin" })).not.toBeInTheDocument();
  });

  it("adds a location from the list and chooses it", async () => {
    const user = userEvent.setup();
    const onChange = renderSelect();
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await user.type(await screen.findByLabelText(/Name/), "Safe");
    await user.click(screen.getByRole("button", { name: "Add storage location" }));
    await waitFor(() => expect(onChange).toHaveBeenCalledWith(9));
  });
});

// #491, 029 FR-005: the same dialog opened from "Move to location…" has no
// form beneath it that is kept, so its input is kept as its own.
describe("New storage location from Move to location…", () => {
  it("stages the typed input as a new storage location", async () => {
    const user = userEvent.setup();
    const moving = {
      ...collection,
      firearms: [],
      accessories: [],
      firearmsById: new Map(),
      accessoriesById: new Map(),
    } as unknown as CollectionState;
    render(
      <CollectionContext.Provider value={moving}>
        <MoveToLocationDialog
          open
          onOpenChange={vi.fn()}
          chosen={[{ kind: "firearm", id: 1 }]}
          onMove={vi.fn()}
        />
      </CollectionContext.Provider>,
    );
    await user.click(screen.getByRole("combobox", { name: /^Move to/ }));
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await user.type(await screen.findByLabelText(/Name/), "Safe room");

    expect(currentDraft()).toMatchObject({
      kind: "location",
      mode: "add",
      targetId: null,
      label: "New storage location",
    });
    expect(JSON.stringify(currentDraft()?.values)).toContain("Safe room");
  });
});

// #491: in a form, the new location joins the list in the same update that
// chooses it, and the box must still show it.
describe("New storage location inside a form", () => {
  it("shows the new location once it is saved, and reports only its id", async () => {
    const user = userEvent.setup();
    const chosen = vi.fn();
    function Host() {
      const [locations, setLocations] = useState([{ id: 1, name: "Cabin" }]);
      const [value, setValue] = useState<number | null>(null);
      const collection = {
        storageLocations: {
          locations,
          unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
        },
        refresh: async () => {},
      } as unknown as CollectionState;
      return (
        <CollectionContext.Provider value={collection}>
          <form>
            <LocationSelect
              value={value}
              onChange={(id) => {
                chosen(id);
                setValue(id);
                if (id === 9) setLocations((l) => [...l, { id: 9, name: "Safe room" }]);
              }}
            />
          </form>
        </CollectionContext.Provider>
      );
    }
    render(<Host />);
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await user.type(await screen.findByLabelText(/Name/), "Safe room");
    await user.click(screen.getByRole("button", { name: "Add storage location" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(screen.getByRole("combobox", { name: "Storage location" })).toHaveTextContent(
      "Safe room",
    );
    expect(chosen.mock.calls).toEqual([[9]]);
  });
});
