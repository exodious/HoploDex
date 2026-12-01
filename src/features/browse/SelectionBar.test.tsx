import { act, renderHook, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../../components";
import { render } from "../../test/sessionScope";
import type { RecordRef } from "../mounts/types";
import { SelectionBar } from "./SelectionBar";
import { useSelection, type Selection } from "./selection";

const markVerified = vi.fn();
const restoreVerified = vi.fn();
vi.mock("../review/reviewService", () => ({
  markVerified: (_scope: unknown, records: unknown) => markVerified(records),
  restoreVerified: (_scope: unknown, changes: unknown) => restoreVerified(changes),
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

  it("marks nothing when the question is cancelled", async () => {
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
