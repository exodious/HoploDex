import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ToastProvider } from "../../components";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { AddToLocationDialog, MAX_ROWS } from "./AddToLocationDialog";

const moveToStorageLocation = vi.fn();
vi.mock("./storageLocationService", () => ({
  moveToStorageLocation: (_scope: unknown, records: unknown, id: unknown) =>
    moveToStorageLocation(records, id),
  createStorageLocation: vi.fn(),
  updateStorageLocation: vi.fn(),
}));

const refresh = vi.fn().mockResolvedValue(undefined);
const cabin = { id: 1, name: "Cabin", notes: null };

function firearm(id: number, extra: object = {}) {
  return {
    id,
    make: "Make",
    model: `Model ${id}`,
    nickname: null,
    serialNumber: `S${id}`,
    status: "active",
    storageLocationId: null,
    mountedOn: null,
    ...extra,
  };
}

function renderDialog(firearms: object[], accessories: object[] = []) {
  const onOpenChange = vi.fn();
  render(
    <CollectionContext.Provider
      value={{ firearms, accessories, refresh } as unknown as CollectionState}
    >
      <ToastProvider>
        <AddToLocationDialog open onOpenChange={onOpenChange} location={cabin} />
      </ToastProvider>
    </CollectionContext.Provider>,
  );
  return onOpenChange;
}

beforeEach(() => {
  moveToStorageLocation.mockReset().mockResolvedValue({
    changes: [],
    movedCount: 2,
    mountedCount: 0,
    mountedLeftOut: 0,
    disposedLeftOut: 0,
  });
  refresh.mockClear();
});

describe("AddToLocationDialog (029 FR-005)", () => {
  it("lists active records, and disables those already there or mounted, saying why", () => {
    renderDialog(
      [
        firearm(1),
        firearm(2, { storageLocationId: 1 }),
        firearm(3, { status: "disposed" }),
        firearm(4, {
          mountedOn: {
            make: "Rem",
            model: "700",
            nickname: null,
            record: { kind: "firearm", id: 9 },
            typeName: "Rifle",
          },
        }),
      ],
      [],
    );
    const list = screen.getByRole("list", { name: "Firearms and accessories" });
    const boxes = within(list).getAllByRole("checkbox");
    expect(boxes).toHaveLength(3);
    expect(within(list).getByRole("checkbox", { name: "Make Model 1" })).toBeEnabled();
    expect(within(list).getByRole("checkbox", { name: "Make Model 2" })).toBeDisabled();
    expect(list).toHaveTextContent("Already here");
    expect(within(list).getByRole("checkbox", { name: "Make Model 4" })).toBeDisabled();
    expect(list).toHaveTextContent("Mounted on Rem 700");
    expect(screen.queryByRole("checkbox", { name: "Make Model 3" })).not.toBeInTheDocument();
  });

  it("narrows by a search, counts the choice on its button and moves the chosen records", async () => {
    const user = userEvent.setup();
    const onOpenChange = renderDialog([firearm(1), firearm(2), firearm(3)]);
    const move = screen.getByRole("button", { name: "Move here" });
    expect(move).toBeDisabled();

    await user.type(screen.getByRole("searchbox", { name: "Search" }), "model 2");
    expect(screen.queryByRole("checkbox", { name: "Make Model 1" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("checkbox", { name: "Make Model 2" }));
    await user.clear(screen.getByRole("searchbox", { name: "Search" }));
    await user.click(screen.getByRole("checkbox", { name: "Make Model 3" }));
    await user.click(screen.getByRole("button", { name: "Move 2 items to Cabin" }));

    expect(moveToStorageLocation).toHaveBeenCalledWith(
      [
        { kind: "firearm", id: 2 },
        { kind: "firearm", id: 3 },
      ],
      1,
    );
    await vi.waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(refresh).toHaveBeenCalled();
  });

  it("chooses every choosable shown record with Select all shown", async () => {
    const user = userEvent.setup();
    renderDialog([firearm(1), firearm(2, { storageLocationId: 1 }), firearm(3)]);
    await user.click(screen.getByRole("checkbox", { name: "Select all shown" }));
    expect(screen.getByRole("button", { name: "Move 2 items to Cabin" })).toBeEnabled();
    await user.click(screen.getByRole("checkbox", { name: "Select all shown" }));
    expect(screen.getByRole("button", { name: "Move here" })).toBeDisabled();
  });

  it("draws at most 200 rows and says to search for the rest", () => {
    renderDialog(Array.from({ length: MAX_ROWS + 25 }, (_, i) => firearm(i + 1)));
    expect(screen.getAllByRole("checkbox")).toHaveLength(MAX_ROWS + 1);
    expect(
      screen.getByText("Showing the first 200 of 225. Search to find the rest."),
    ).toBeInTheDocument();
  });

  it("lists records with no storage location first, then the rest (029 FR-005)", () => {
    // Elsewhere: 1 and 3; none: 2 and 4. Names are "Make Model <id>".
    renderDialog([
      firearm(1, { storageLocationId: 2 }),
      firearm(2),
      firearm(3, { storageLocationId: 2 }),
      firearm(4),
    ]);
    const boxes = ["Make Model 2", "Make Model 4", "Make Model 1", "Make Model 3"].map((name) =>
      screen.getByRole("checkbox", { name }),
    );
    boxes.slice(1).forEach((box, i) => {
      expect(boxes[i].compareDocumentPosition(box) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    });
  });

  it("draws the records with no location before the cap cuts the list (029 FR-005)", () => {
    // 210 at another location, then one with none: the one still makes the 200.
    renderDialog([
      ...Array.from({ length: 210 }, (_, i) => firearm(i + 1, { storageLocationId: 2 })),
      firearm(211),
    ]);
    expect(screen.getByRole("checkbox", { name: "Make Model 211" })).toBeInTheDocument();
    expect(screen.getAllByRole("checkbox")).toHaveLength(MAX_ROWS + 1);
  });

  it("says when nothing matches", async () => {
    const user = userEvent.setup();
    renderDialog([firearm(1)]);
    await user.type(screen.getByRole("searchbox", { name: "Search" }), "zzz");
    expect(screen.getByText("Nothing matches “zzz”.")).toBeInTheDocument();
  });
});
