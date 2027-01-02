import { act, configure, renderHook, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useEffect } from "react";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../../components";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { DEFAULT_SCOPE, render, setResumedDraft } from "../../test/sessionScope";
import type { Draft } from "../databases/types";
import type { RecordRef } from "../mounts/types";
import { SelectionBar } from "./SelectionBar";
import { useSelection, type Selection } from "./selection";

const markVerified = vi.fn();
const restoreVerified = vi.fn();
vi.mock("../review/reviewService", () => ({
  markVerified: (_scope: unknown, records: unknown) => markVerified(records),
  restoreVerified: (_scope: unknown, changes: unknown) => restoreVerified(changes),
}));

const moveToStorageLocation = vi.fn();
const restoreStorageLocations = vi.fn();
vi.mock("../locations/storageLocationService", () => ({
  moveToStorageLocation: (_scope: unknown, records: unknown, id: unknown) =>
    moveToStorageLocation(records, id),
  restoreStorageLocations: (_scope: unknown, changes: unknown) => restoreStorageLocations(changes),
  createStorageLocation: vi.fn(),
  updateStorageLocation: vi.fn(),
}));

const previewBulkEdit = vi.fn();
const applyBulkEdit = vi.fn();
const restoreBulkEdit = vi.fn();
vi.mock("../bulkEdit/bulkEditService", () => ({
  previewBulkEdit: (_scope: unknown, input: unknown) => previewBulkEdit(input),
  applyBulkEdit: (_scope: unknown, input: unknown) => applyBulkEdit(input),
  restoreBulkEdit: (_scope: unknown, changes: unknown) => restoreBulkEdit(changes),
}));
vi.mock("../firearms/firearmsService", () => ({
  settleEntry: vi.fn(),
  suggestEntries: vi.fn(async () => []),
}));

const rifle: RecordRef = { kind: "firearm", id: 1 };
const pistol: RecordRef = { kind: "firearm", id: 2 };
const sold: RecordRef = { kind: "firearm", id: 3 };
const listed = [rifle, pistol, sold];

/** The bar over a selection the test drives through `selection`. */
function setup(selected: RecordRef[]) {
  const { result } = renderHook(() => useSelection(listed));
  act(() => selected.forEach((r) => result.current.toggle(r, true)));
  const onChanged = vi.fn();
  const view = (selection: Selection) => (
    <ToastProvider>
      <SelectionBar
        selection={selection}
        listed={listed}
        isDisposed={(r) => r.id === sold.id}
        onChanged={onChanged}
      />
    </ToastProvider>
  );
  const rendered = render(view(result.current));
  const rerender = () => rendered.rerender(view(result.current));
  return { selection: result, onChanged, rerender };
}

describe("SelectionBar (023 FR-007; 023 contracts/ui-review-dates.md §4)", () => {
  beforeEach(() => {
    markVerified.mockReset().mockResolvedValue({
      verifiedOn: "2026-11-29",
      changes: [{ record: rifle, previous: null }],
      markedCount: 2,
      mountedCount: 1,
      disposedLeftOut: 1,
    });
    restoreVerified.mockReset().mockResolvedValue({ restoredCount: 1 });
  });

  it("is a region named Selection that says how many are selected, and offers Select all (023 US3-2)", () => {
    setup([rifle]);
    const bar = screen.getByRole("region", { name: "Selection" });
    expect(within(bar).getByRole("status")).toHaveTextContent("1 selected");
    expect(within(bar).getByRole("button", { name: "Mark verified" })).toBeEnabled();
    expect(within(bar).getByRole("button", { name: "Select all 3" })).toBeInTheDocument();
    expect(within(bar).getByRole("button", { name: "Clear selection" })).toBeInTheDocument();
  });

  it("is not shown with nothing selected", () => {
    setup([]);
    expect(screen.queryByRole("region", { name: "Selection" })).not.toBeInTheDocument();
  });

  it("has its status region before the first selection, so that is announced (023 FR-023)", () => {
    const { selection, rerender } = setup([]);
    const status = screen
      .getAllByRole("status")
      .find((node) => node.classList.contains("hd-selection-bar__text"))!;
    expect(status).toBeEmptyDOMElement();
    act(() => selection.current.toggle(rifle, true));
    rerender();
    expect(status).toHaveTextContent("1 selected");
    expect(screen.getByRole("region", { name: "Selection" })).toContainElement(status);
  });

  it("asks first, then marks every selected record, says what it did and offers Undo (023 US3-3, US3-5)", async () => {
    const user = userEvent.setup();
    const { selection, onChanged, rerender } = setup([rifle, pistol, sold]);
    await user.click(screen.getByRole("button", { name: "Mark verified" }));
    const dialog = screen.getByRole("alertdialog", { name: "Mark 2 records verified today?" });
    await user.click(within(dialog).getByRole("button", { name: "Mark verified" }));

    expect(markVerified).toHaveBeenCalledWith([rifle, pistol, sold]);
    expect(onChanged).toHaveBeenCalled();
    expect(selection.current.selected.size).toBe(0);
    rerender();
    expect(
      await screen.findByText(
        "Marked 2 verified, with 1 record mounted on them. 1 disposed record was left out.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(restoreVerified).toHaveBeenCalledWith([{ record: rifle, previous: null }]);
    expect(await screen.findByText("Undone.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Undo" })).not.toBeInTheDocument();
  });

  it("moves focus to Undo after Mark verified, then to the result text after Undo (#315)", async () => {
    const user = userEvent.setup();
    // A live selection, so the bar re-renders when marking clears it.
    function Live() {
      const selection = useSelection(listed);
      useEffect(() => selection.toggle(rifle, true), []); // eslint-disable-line react-hooks/exhaustive-deps
      return (
        <ToastProvider>
          <SelectionBar
            selection={selection}
            listed={listed}
            isDisposed={() => false}
            onChanged={vi.fn()}
          />
        </ToastProvider>
      );
    }
    render(<Live />);
    await user.click(await screen.findByRole("button", { name: "Mark verified" }));
    const dialog = screen.getByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Mark verified" }));
    const undo = await screen.findByRole("button", { name: "Undo" });
    await waitFor(() => expect(undo).toHaveFocus());

    await user.keyboard("{Enter}");
    const status = (await screen.findByText("Undone.")) as HTMLElement;
    await waitFor(() => expect(status).toHaveFocus());
  });

  it("opens its question on Mark verified, so Enter confirms (023 US3-3)", async () => {
    const user = userEvent.setup();
    setup([rifle]);
    await user.click(screen.getByRole("button", { name: "Mark verified" }));
    const dialog = screen.getByRole("alertdialog");
    expect(within(dialog).getByRole("button", { name: "Mark verified" })).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(markVerified).toHaveBeenCalledWith([rifle]);
  });

  it("keeps the count it asked about while the list reloads (023 US3-3)", async () => {
    const user = userEvent.setup();
    const { selection, onChanged, rerender } = setup([rifle, pistol, sold]);
    onChanged.mockReturnValue(new Promise(() => {}));
    await user.click(screen.getByRole("button", { name: "Mark verified" }));
    const dialog = screen.getByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Mark verified" }));

    expect(selection.current.selected.size).toBe(0);
    rerender();
    expect(dialog).toBeInTheDocument();
    expect(dialog).toHaveAccessibleName("Mark 2 records verified today?");
  });

  it("marks nothing when the question is canceled", async () => {
    const user = userEvent.setup();
    setup([rifle]);
    await user.click(screen.getByRole("button", { name: "Mark verified" }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(markVerified).not.toHaveBeenCalled();
  });

  it("can't mark a selection of only disposed records (023 US3-5)", () => {
    setup([sold]);
    const mark = screen.getByRole("button", { name: "Mark verified" });
    expect(mark).toBeDisabled();
    expect(mark).toHaveAttribute("title", "Only disposed records are selected");
  });
});

// 029 FR-005: "Move to location…" and its Undo.
describe("SelectionBar Move to location (029 FR-005)", () => {
  const optic: RecordRef = { kind: "accessory", id: 9 };
  const summary = (id: number, extra: object = {}) => ({ id, status: "active", ...extra });
  const collection = {
    firearmsById: new Map([
      [1, summary(1)],
      [2, summary(2)],
      [3, summary(3, { status: "disposed" })],
    ]),
    accessoriesById: new Map([
      [9, summary(9, { mountedOn: { record: { kind: "firearm", id: 7 } } })],
    ]),
    refresh: vi.fn(),
    storageLocations: {
      locations: [
        { id: 1, name: "Cabin" },
        { id: 2, name: "Home" },
      ],
      unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
    },
  } as unknown as CollectionState;

  beforeEach(() => {
    moveToStorageLocation.mockReset().mockResolvedValue({
      changes: [{ record: rifle, previous: null }],
      movedCount: 2,
      mountedCount: 1,
      mountedLeftOut: 1,
      disposedLeftOut: 1,
    });
    restoreStorageLocations.mockReset().mockResolvedValue({ restoredCount: 1 });
  });

  function setupMove(selected: RecordRef[]) {
    const { result } = renderHook(() => useSelection([...listed, optic]));
    act(() => selected.forEach((r) => result.current.toggle(r, true)));
    const onChanged = vi.fn();
    const view = (selection: Selection) => (
      <CollectionContext.Provider value={collection}>
        <ToastProvider>
          <SelectionBar
            selection={selection}
            listed={[...listed, optic]}
            isDisposed={(r) => r.id === sold.id && r.kind === "firearm"}
            onChanged={onChanged}
          />
        </ToastProvider>
      </CollectionContext.Provider>
    );
    const rendered = render(view(result.current));
    return {
      selection: result,
      onChanged,
      rerender: () => rendered.rerender(view(result.current)),
    };
  }

  it("counts what moves and what is left out, moves to the chosen place and offers Undo", async () => {
    const user = userEvent.setup();
    const { onChanged, selection, rerender } = setupMove([rifle, pistol, sold, optic]);

    await user.click(screen.getByRole("button", { name: "Move to location…" }));
    const dialog = await screen.findByRole("dialog", { name: "Move to a storage location" });
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "2 selected records move. Left out: 1 disposed and 1 mounted on something that isn't being moved.",
    );
    expect(within(dialog).getByRole("button", { name: "Move" })).toBeDisabled();

    await user.click(within(dialog).getByRole("combobox", { name: /Move to/ }));
    await user.click(await screen.findByRole("option", { name: "Cabin" }));
    await user.click(within(dialog).getByRole("button", { name: "Move" }));

    expect(moveToStorageLocation).toHaveBeenCalledWith([rifle, pistol, sold, optic], 1);
    expect(onChanged).toHaveBeenCalled();
    rerender();
    expect(selection.current.selected.size).toBe(0);
    const bar = screen.getByRole("region", { name: "Selection" });
    expect(within(bar).getByRole("status")).toHaveTextContent(
      "Moved 2 records to Cabin. 1 record mounted on them went too. Left out: 1 disposed and 1 mounted on something that stayed.",
    );

    await user.click(within(bar).getByRole("button", { name: "Undo" }));
    expect(restoreStorageLocations).toHaveBeenCalledWith([{ record: rifle, previous: null }]);
    expect(await within(bar).findByText("Undone.")).toBeInTheDocument();
  });

  it("moves focus to Undo after Move, since the button that opened it is gone (#315)", async () => {
    const user = userEvent.setup();
    // A live selection, so the bar re-renders when the move clears it.
    function Live() {
      const selection = useSelection(listed);
      useEffect(() => selection.toggle(rifle, true), []); // eslint-disable-line react-hooks/exhaustive-deps
      return (
        <CollectionContext.Provider value={collection}>
          <ToastProvider>
            <SelectionBar
              selection={selection}
              listed={listed}
              isDisposed={() => false}
              onChanged={vi.fn()}
            />
          </ToastProvider>
        </CollectionContext.Provider>
      );
    }
    render(<Live />);
    await user.click(await screen.findByRole("button", { name: "Move to location…" }));
    const dialog = await screen.findByRole("dialog", { name: "Move to a storage location" });
    await user.click(within(dialog).getByRole("combobox", { name: /Move to/ }));
    await user.click(await screen.findByRole("option", { name: "Cabin" }));
    await user.click(within(dialog).getByRole("button", { name: "Move" }));
    const undo = await screen.findByRole("button", { name: "Undo" });
    await waitFor(() => expect(undo).toHaveFocus());
  });

  it("moves focus to Undo even when the reload is still running as the dialog closes (#315)", async () => {
    const user = userEvent.setup();
    // The list reload stays pending, so Undo is disabled (busy) until the test lets it finish.
    let finishReload: () => void = () => {};
    const onChanged = vi.fn(() => new Promise<void>((resolve) => (finishReload = resolve)));
    function Live() {
      const selection = useSelection(listed);
      useEffect(() => selection.toggle(rifle, true), []); // eslint-disable-line react-hooks/exhaustive-deps
      return (
        <CollectionContext.Provider value={collection}>
          <ToastProvider>
            <SelectionBar
              selection={selection}
              listed={listed}
              isDisposed={() => false}
              onChanged={onChanged}
            />
          </ToastProvider>
        </CollectionContext.Provider>
      );
    }
    render(<Live />);
    await user.click(await screen.findByRole("button", { name: "Move to location…" }));
    const dialog = await screen.findByRole("dialog", { name: "Move to a storage location" });
    await user.click(within(dialog).getByRole("combobox", { name: /Move to/ }));
    await user.click(await screen.findByRole("option", { name: "Cabin" }));
    await user.click(within(dialog).getByRole("button", { name: "Move" }));
    const undo = await screen.findByRole("button", { name: "Undo" });
    expect(undo).toBeDisabled();
    finishReload();
    await waitFor(() => expect(undo).toBeEnabled());
    await waitFor(() => expect(undo).toHaveFocus());
  });

  it("is disabled when only disposed records are selected", () => {
    setupMove([sold]);
    expect(screen.getByRole("button", { name: "Move to location…" })).toBeDisabled();
  });
});

// 035 FR-001, FR-009, FR-010: "Edit…", its result and its Undo.
describe("SelectionBar Edit (035 FR-001, FR-009, FR-010)", () => {
  const counts = { changing: 2, unchanged: 0, leftOut: [], notApplicable: [], clearing: [] };
  const collection = {
    firearmsById: new Map(),
    accessoriesById: new Map(),
    firearmTypes: { types: [] },
    actionTypes: { actions: [], allowedByFirearmType: {} },
    accessoryKinds: { kinds: [] },
    refresh: vi.fn(),
  } as unknown as CollectionState;

  beforeEach(() => {
    previewBulkEdit.mockReset().mockResolvedValue(counts);
    applyBulkEdit.mockReset().mockResolvedValue({
      ...counts,
      changes: [{ record: rifle, previous: [{ field: "finish", value: null }] }],
    });
    restoreBulkEdit.mockReset().mockResolvedValue({ restoredCount: 2 });
  });

  function Live({
    disposed = false,
    onChanged = vi.fn(),
  }: {
    disposed?: boolean;
    onChanged?: () => Promise<void> | void;
  }) {
    const selection = useSelection(listed);
    useEffect(() => {
      selection.toggle(rifle, true);
      selection.toggle(pistol, true);
    }, []); // eslint-disable-line react-hooks/exhaustive-deps
    return (
      <CollectionContext.Provider value={collection}>
        <ToastProvider>
          <SelectionBar
            selection={selection}
            listed={listed}
            isDisposed={() => disposed}
            onChanged={onChanged}
          />
        </ToastProvider>
      </CollectionContext.Provider>
    );
  }

  async function applyFinish(user: ReturnType<typeof userEvent.setup>) {
    await user.click(await screen.findByRole("button", { name: "Edit…" }));
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await user.click(await within(dialog).findByRole("button", { name: "Apply to 2 firearms" }));
    return dialog;
  }

  it("edits the chosen records, reports the result, hands focus to Undo and puts the values back", async () => {
    const user = userEvent.setup();
    render(<Live />);
    await user.click(await screen.findByRole("button", { name: "Edit…" }));
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await user.click(await within(dialog).findByRole("button", { name: "Apply to 2 firearms" }));

    expect(applyBulkEdit).toHaveBeenCalledWith({
      records: [rifle, pistol],
      fields: [{ field: "finish", value: "Blued" }],
    });
    const undo = await screen.findByRole("button", { name: "Undo" });
    await waitFor(() => expect(undo).toHaveFocus());
    expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent(
      "Changed Finish on 2 records.",
    );

    await user.click(undo);
    expect(restoreBulkEdit).toHaveBeenCalledWith([
      { record: rifle, previous: [{ field: "finish", value: null }] },
    ]);
    expect(await screen.findByText("Undone.")).toBeInTheDocument();
  });

  it("keeps showing the records it edits while the list reloads after Apply (035 FR-010)", async () => {
    const user = userEvent.setup();
    let finishReload: () => void = () => {};
    render(<Live onChanged={() => new Promise<void>((resolve) => (finishReload = resolve))} />);
    const dialog = await applyFinish(user);
    await screen.findByRole("button", { name: "Undo" });
    expect(dialog).toHaveAccessibleName("Edit 2 firearms");
    expect(within(dialog).getByRole("textbox", { name: "Finish" })).toBeInTheDocument();
    expect(within(dialog).queryByText(/0 records selected/)).not.toBeInTheDocument();
    finishReload();
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("closes the dialog and doesn't say nothing changed when only the reload fails (035 FR-010)", async () => {
    const user = userEvent.setup();
    render(<Live onChanged={() => Promise.reject(new Error("reload"))} />);
    const dialog = await applyFinish(user);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(screen.queryByText(/Nothing was changed/)).not.toBeInTheDocument();
    expect(await screen.findByText(/The list couldn't be refreshed/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Undo" })).toBeEnabled();
  });

  it("is disabled when only disposed records are selected", async () => {
    render(<Live disposed />);
    expect(await screen.findByRole("button", { name: "Edit…" })).toBeDisabled();
  });
});

// #496: bulk edit input kept at a lock comes back with its records selected.
describe("SelectionBar resumed bulk edit (035, #496)", { timeout: 60_000 }, () => {
  // A limit for a hang only: each wait is for the event itself.
  beforeAll(() => configure({ asyncUtilTimeout: 30_000 }));
  afterAll(() => configure({ asyncUtilTimeout: 1_000 }));
  const opened = vi.fn(async () => {});
  const failed = vi.fn(async () => null);

  beforeEach(() => {
    opened.mockClear();
    failed.mockClear();
    previewBulkEdit.mockReset().mockResolvedValue({
      changing: 2,
      unchanged: 0,
      leftOut: [],
      notApplicable: [],
      clearing: [],
    });
  });
  afterEach(() => setResumedDraft(null));

  function resume(firearmIds: number[]) {
    setResumedDraft({
      formVersion: 1,
      kind: "bulkEdit",
      mode: "edit",
      targetId: null,
      label: `${firearmIds.length} firearms (edit)`,
      values: {
        firearmIds,
        accessoryIds: [],
        ticked: ["finish"],
        values: { finish: "Blued" },
      },
    } as unknown as Draft);
    DEFAULT_SCOPE.resumeOpened = opened;
    DEFAULT_SCOPE.resumeFailed = failed;
  }

  /** A record the draft doesn't name: it must stay unselected. */
  const other: RecordRef = { kind: "firearm", id: 4 };

  /** The collection's records, all of them loaded, whatever the list shows. */
  const collection = {
    loaded: true,
    firearmsById: new Map(
      [rifle, pistol, sold, other].map((r) => [
        r.id,
        { id: r.id, firearmTypeName: "Rifle", status: r === sold ? "disposed" : "active" },
      ]),
    ),
    accessoriesById: new Map(),
    firearmTypes: { types: [] },
    actionTypes: { actions: [], allowedByFirearmType: {} },
    accessoryKinds: { kinds: [] },
    storageLocations: { locations: [], unassigned: {} },
  } as unknown as CollectionState;

  function Live({ rows }: { rows: RecordRef[] }) {
    const selection = useSelection(rows);
    return (
      <CollectionContext.Provider value={collection}>
        <ToastProvider>
          <SelectionBar
            selection={selection}
            listed={rows}
            isDisposed={() => false}
            onChanged={vi.fn()}
          />
        </ToastProvider>
      </CollectionContext.Provider>
    );
  }

  const barText = () => document.querySelector(".hd-selection-bar__text");
  const previewed = () =>
    waitFor(() =>
      expect(previewBulkEdit).toHaveBeenLastCalledWith({
        records: [rifle, pistol],
        fields: [{ field: "finish", value: "Blued" }],
      }),
    );

  it("selects the draft's records and opens the dialog filled in", async () => {
    resume([1, 2]);
    render(<Live rows={[rifle, pistol, other]} />);

    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    expect(within(dialog).getByRole("textbox", { name: "Finish" })).toHaveValue("Blued");
    await waitFor(() => expect(barText()).toHaveTextContent("2 selected"));
    await previewed();
    await waitFor(() => expect(opened).toHaveBeenCalled());
    expect(failed).not.toHaveBeenCalled();
  });

  it("leaves out a record removed meanwhile", async () => {
    resume([1, 2, 99]);
    render(<Live rows={[rifle, pistol, other]} />);

    await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await previewed();
    expect(barText()).toHaveTextContent("2 selected");
    expect(failed).not.toHaveBeenCalled();
  });

  it("opens with the others when a selected record is disposed, which the list hides", async () => {
    resume([1, 2, sold.id]);
    render(<Live rows={[rifle, pistol, other]} />);

    await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await previewed();
    expect(barText()).toHaveTextContent("2 selected");
    expect(failed).not.toHaveBeenCalled();
  });

  it("reports the resume as failed, keeping the changes, when no record is left", async () => {
    resume([98, 99]);
    render(<Live rows={[rifle, pistol, other]} />);

    await waitFor(() => expect(failed).toHaveBeenCalled());
    expect(opened).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(previewBulkEdit).not.toHaveBeenCalled();
  });

  it("waits for the list to arrive before opening", async () => {
    resume([1, 2]);
    const { rerender } = render(<Live rows={[]} />);
    expect(failed).not.toHaveBeenCalled();
    expect(opened).not.toHaveBeenCalled();

    rerender(<Live rows={[rifle, pistol, other]} />);

    await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await previewed();
    expect(failed).not.toHaveBeenCalled();
  });
});
