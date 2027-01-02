import { act, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { render } from "../../test/sessionScope";
import { currentDraft, getDirtyForm } from "../session/usePendingDraft";
import { BulkEditDialog } from "./BulkEditDialog";

const previewBulkEdit = vi.fn();
const applyBulkEdit = vi.fn();
vi.mock("./bulkEditService", () => ({
  previewBulkEdit: (_scope: unknown, input: unknown) => previewBulkEdit(input),
  applyBulkEdit: (_scope: unknown, input: unknown) => applyBulkEdit(input),
}));
vi.mock("../firearms/firearmsService", () => ({ suggestEntries: vi.fn(async () => []) }));

const collection = {
  firearmsById: new Map(),
  accessoriesById: new Map(),
  firearmTypes: { types: [] },
  actionTypes: { actions: [], allowedByFirearmType: {} },
  accessoryKinds: { kinds: [] },
} as unknown as CollectionState;

describe("BulkEditDialog Save at a close (035, #496)", () => {
  it("fails, keeping the input, when the rest is unchanged and one record is refused", async () => {
    previewBulkEdit.mockResolvedValue({
      changing: 0,
      unchanged: 1,
      leftOut: [{ kind: "refused", reason: "Already in your collection.", count: 1 }],
      notApplicable: [],
      clearing: [],
    });
    const user = userEvent.setup();
    render(
      <CollectionContext.Provider value={collection}>
        <BulkEditDialog
          open
          onOpenChange={vi.fn()}
          chosen={[
            { kind: "firearm", id: 1 },
            { kind: "firearm", id: 2 },
          ]}
          onApplied={vi.fn()}
        />
      </CollectionContext.Provider>,
    );
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");

    let saved = true;
    await act(async () => {
      saved = await getDirtyForm()!.submit();
    });

    expect(saved).toBe(false);
    expect(applyBulkEdit).not.toHaveBeenCalled();
    expect(currentDraft()).not.toBeNull();
  });
});
