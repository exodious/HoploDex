import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { render } from "../../test/sessionScope";
import type { RecordRef } from "../mounts/types";
import { BulkEditDialog } from "./BulkEditDialog";
import type { BulkEditCounts } from "./types";

const previewBulkEdit = vi.fn();
const applyBulkEdit = vi.fn();
vi.mock("./bulkEditService", () => ({
  previewBulkEdit: (_scope: unknown, input: unknown) => previewBulkEdit(input),
  applyBulkEdit: (_scope: unknown, input: unknown) => applyBulkEdit(input),
  restoreBulkEdit: vi.fn(),
}));
vi.mock("../firearms/firearmsService", () => ({
  settleEntry: vi.fn(async (_scope: unknown, _field: string, text: string) => ({
    value: text.trim(),
    changedBy: null,
    derivedCaliber: null,
  })),
  suggestEntries: vi.fn(async () => []),
}));

const rifle: RecordRef = { kind: "firearm", id: 1 };
const pistol: RecordRef = { kind: "firearm", id: 2 };
const optic: RecordRef = { kind: "accessory", id: 9 };

const collection = {
  firearmsById: new Map(),
  accessoriesById: new Map(),
  firearmTypes: {
    types: [
      {
        id: 1,
        name: "Handgun",
        genericThumbnailKey: "handgun",
        actionTypeApplies: true,
        barrelLengthApplies: true,
        capacityApplies: true,
        caliberFromCartridge: true,
      },
    ],
  },
  actionTypes: { actions: [{ id: 1, name: "Semi-automatic" }], allowedByFirearmType: {} },
  accessoryKinds: { kinds: [{ id: 1, name: "Optic", offered: true }] },
  refresh: vi.fn(),
} as unknown as CollectionState;

const counts = (extra: Partial<BulkEditCounts> = {}): BulkEditCounts => ({
  changing: 2,
  unchanged: 0,
  leftOut: [],
  notApplicable: [],
  clearing: [],
  ...extra,
});

function open(chosen: RecordRef[], onApplied = vi.fn().mockResolvedValue(undefined)) {
  render(
    <CollectionContext.Provider value={collection}>
      <BulkEditDialog open onOpenChange={vi.fn()} chosen={chosen} onApplied={onApplied} />
    </CollectionContext.Provider>,
  );
  return { onApplied };
}

// 035 US1, US2: the dialog, its fields and its count line.
describe("BulkEditDialog (035 FR-002 to FR-009)", () => {
  beforeEach(() => {
    previewBulkEdit.mockReset().mockResolvedValue(counts());
    applyBulkEdit.mockReset().mockResolvedValue({ ...counts(), changes: [] });
  });

  it("starts with every field unchecked and nothing to apply (035 US1-1)", async () => {
    open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    expect(within(dialog).getByRole("checkbox", { name: "Change finish" })).not.toBeChecked();
    expect(within(dialog).getByRole("combobox", { name: "Condition" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    expect(previewBulkEdit).not.toHaveBeenCalled();
  });

  it("offers a firearm's fields only for firearms and an accessory's only for accessories (035 FR-003)", async () => {
    open([optic]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 accessory" });
    expect(within(dialog).getByRole("checkbox", { name: "Change kind" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("checkbox", { name: "Change condition" })).toBeNull();
    expect(within(dialog).queryByRole("checkbox", { name: "Change capacity" })).toBeNull();
  });

  it("counts what the checked fields do and applies to that many (035 US1-2, US2-1)", async () => {
    const user = userEvent.setup();
    const { onApplied } = open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });

    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");

    await waitFor(() =>
      expect(previewBulkEdit).toHaveBeenCalledWith({
        records: [rifle, pistol],
        fields: [{ field: "finish", value: "Blued" }],
      }),
    );
    const apply = await within(dialog).findByRole("button", { name: "Apply to 2 firearms" });
    expect(dialog).toHaveTextContent("2 of the 2 selected records change.");
    await user.click(apply);

    expect(applyBulkEdit).toHaveBeenCalledWith({
      records: [rifle, pistol],
      fields: [{ field: "finish", value: "Blued" }],
    });
    await waitFor(() => expect(onApplied).toHaveBeenCalledWith(expect.anything(), ["finish"]));
  });

  it("applies on Enter in a single-line field (#44)", async () => {
    const user = userEvent.setup();
    const { onApplied } = open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await within(dialog).findByRole("button", { name: "Apply to 2 firearms" });
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "{Enter}");
    await waitFor(() => expect(onApplied).toHaveBeenCalled());
  });

  it("shows what is left out and what a clear removes, and cannot apply when nothing changes (035 US2-2, US2-3)", async () => {
    previewBulkEdit.mockResolvedValue(
      counts({
        changing: 0,
        unchanged: 1,
        leftOut: [{ kind: "disposed", reason: null, count: 1 }],
        clearing: [{ field: "finish", count: 1 }],
      }),
    );
    const user = userEvent.setup();
    open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));

    await waitFor(() => expect(dialog).toHaveTextContent("Left out: 1 disposed."));
    expect(dialog).toHaveTextContent("Clears Finish on 1 record that has one.");
    expect(within(dialog).getByRole("button", { name: /^Apply/ })).toBeDisabled();
  });

  it("keeps Make and Model required, with no Not recorded to choose (035 FR-004)", async () => {
    const user = userEvent.setup();
    open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change make" }));
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    expect(previewBulkEdit).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("checkbox", { name: "Change condition" }));
    await user.click(within(dialog).getByRole("combobox", { name: "Condition" }));
    expect(await screen.findByRole("option", { name: "Not recorded" })).toBeInTheDocument();
  });

  it("reads Unchanged in every list while unchecked, as Type does (035 FR-002)", async () => {
    open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    for (const name of ["Type", "Action", "Condition", "How acquired"]) {
      expect(within(dialog).getByRole("combobox", { name })).toHaveTextContent("Unchanged");
    }
  });

  it("starts Action, Condition and How acquired with no choice, so checking one can't clear it (035 FR-004, US1-6)", async () => {
    const user = userEvent.setup();
    open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    const placeholders: [string, string][] = [
      ["Action", "Choose an action…"],
      ["Condition", "Choose a condition…"],
      ["How acquired", "Choose how it was acquired…"],
    ];
    for (const [name, placeholder] of placeholders) {
      await user.click(
        within(dialog).getByRole("checkbox", { name: `Change ${name.toLowerCase()}` }),
      );
      expect(within(dialog).getByRole("combobox", { name })).toHaveTextContent(placeholder);
    }
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(previewBulkEdit).not.toHaveBeenCalled();
  });

  it("clears a list only when Not recorded is chosen (035 FR-004, US1-6)", async () => {
    const user = userEvent.setup();
    open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change condition" }));
    await user.click(within(dialog).getByRole("combobox", { name: "Condition" }));
    await user.click(await screen.findByRole("option", { name: "Not recorded" }));
    await waitFor(() =>
      expect(previewBulkEdit).toHaveBeenCalledWith({
        records: [rifle],
        fields: [{ field: "condition", value: null }],
      }),
    );
    expect(
      await within(dialog).findByRole("button", { name: "Apply to 2 firearms" }),
    ).toBeEnabled();
  });

  it("says why when the edit can't be applied and keeps the dialog open", async () => {
    applyBulkEdit.mockRejectedValue(new Error("boom"));
    const user = userEvent.setup();
    const { onApplied } = open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await user.click(await within(dialog).findByRole("button", { name: /^Apply to/ }));
    expect(await within(dialog).findByText(/Nothing was changed/)).toBeInTheDocument();
    expect(onApplied).not.toHaveBeenCalled();
  });
});
