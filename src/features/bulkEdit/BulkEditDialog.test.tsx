import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { CommandFailure } from "../../services/tauriClient";
import { render, setResumedDraft } from "../../test/sessionScope";
import type { Draft } from "../databases/types";
import { currentDraft, getDirtyForm } from "../session/usePendingDraft";
import type { RecordRef } from "../mounts/types";
import { settleEntry } from "../firearms/firearmsService";
import { BulkEditDialog } from "./BulkEditDialog";
import type { BulkEditCounts } from "./types";

const previewBulkEdit = vi.fn();
const applyBulkEdit = vi.fn();
vi.mock("./bulkEditService", () => ({
  previewBulkEdit: (_scope: unknown, input: unknown) => previewBulkEdit(input),
  applyBulkEdit: (_scope: unknown, input: unknown) => applyBulkEdit(input),
  restoreBulkEdit: vi.fn(),
}));
// What the catalog derives from each round (004 FR-004, FR-005).
const DERIVED: Record<string, { caliber: string; source: "catalog" | "guess" }> = {
  "9mm Luger": { caliber: "9mm", source: "catalog" },
  ".45 ACP": { caliber: ".45", source: "catalog" },
  "7.7 Wildcat": { caliber: "7.7mm", source: "guess" },
};
vi.mock("../firearms/firearmsService", () => ({
  settleEntry: vi.fn(async (_scope: unknown, field: string, text: string) => ({
    value: text.trim(),
    changedBy: null,
    derivedCaliber: field === "cartridge" ? (DERIVED[text.trim()] ?? null) : null,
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
      {
        id: 2,
        name: "Suppressor",
        genericThumbnailKey: "suppressor",
        actionTypeApplies: false,
        barrelLengthApplies: false,
        capacityApplies: false,
        caliberFromCartridge: false,
      },
    ],
  },
  actionTypes: {
    actions: [
      { id: 1, name: "Semi-automatic" },
      { id: 2, name: "Pump action" },
    ],
    allowedByFirearmType: { 1: [1] },
  },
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
  const onOpenChange = vi.fn();
  render(
    <CollectionContext.Provider value={collection}>
      <BulkEditDialog open onOpenChange={onOpenChange} chosen={chosen} onApplied={onApplied} />
    </CollectionContext.Provider>,
  );
  return { onApplied, onOpenChange };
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

  it.each([
    ["a plain error", new Error("boom"), "The records couldn't be edited."],
    [
      "a command failure",
      new CommandFailure({ code: "INTERNAL_ERROR", message: "An unexpected error occurred." }),
      "An unexpected error occurred.",
    ],
  ])("says nothing was changed after %s (035 FR-009, US2-5)", async (_kind, error, why) => {
    applyBulkEdit.mockRejectedValue(error);
    const user = userEvent.setup();
    const { onApplied } = open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await user.click(await within(dialog).findByRole("button", { name: /^Apply to/ }));
    expect(await within(dialog).findByText(`${why} Nothing was changed.`)).toBeInTheDocument();
    expect(onApplied).not.toHaveBeenCalled();
  });

  async function openTicked(...fields: string[]) {
    const user = userEvent.setup();
    open([rifle, pistol]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    const check = (field: string) =>
      user.click(within(dialog).getByRole("checkbox", { name: `Change ${field}` }));
    for (const field of fields) await check(field);
    const box = (name: string) => within(dialog).getByRole("combobox", { name });
    const enter = async (name: string, text: string) => {
      await user.clear(box(name));
      await user.type(box(name), text);
      await user.tab();
    };
    const choose = async (name: string, option: string) => {
      await user.click(box(name));
      await user.click(await screen.findByRole("option", { name: option }));
    };
    return { user, dialog, check, box, enter, choose };
  }

  it("fills Caliber from the cartridge and marks a guess (035 US3-4)", async () => {
    const { dialog, box, enter } = await openTicked("cartridge", "caliber");
    await enter("Cartridge", "9mm Luger");
    await waitFor(() => expect(box("Caliber")).toHaveValue("9mm"));
    expect(dialog).toHaveTextContent("From the cartridge.");
    expect(within(dialog).queryByText("Guess")).toBeNull();
    await enter("Cartridge", "7.7 Wildcat");
    await waitFor(() => expect(box("Caliber")).toHaveValue("7.7mm"));
    expect(within(dialog).getByText("Guess")).toBeInTheDocument();
  });

  it("suggests the cartridge's caliber beside a typed one (035 US3-4)", async () => {
    const { user, dialog, box, enter } = await openTicked("cartridge", "caliber");
    await enter("Caliber", ".40");
    await enter("Cartridge", "9mm Luger");
    const use = await within(dialog).findByRole("button", { name: "Use 9mm" });
    expect(box("Caliber")).toHaveValue(".40");
    await user.click(use);
    expect(box("Caliber")).toHaveValue("9mm");
    expect(within(dialog).queryByRole("button", { name: "Use 9mm" })).toBeNull();
  });

  it("follows a Type chosen after the cartridge (035 US3-4, 005 FR-002)", async () => {
    const { dialog, box, enter, choose } = await openTicked("type", "cartridge", "caliber");
    await enter("Cartridge", "9mm Luger");
    await waitFor(() => expect(dialog).toHaveTextContent("From the cartridge."));
    await choose("Type", "Suppressor");
    expect(box("Caliber")).toHaveValue("9mm");
    expect(dialog).not.toHaveTextContent("From the cartridge.");
  });

  it("derives from the remembered cartridge once the Type does (035 US3-4, 005 FR-002)", async () => {
    const { box, enter, choose } = await openTicked("type", "cartridge", "caliber");
    await choose("Type", "Suppressor");
    await enter("Cartridge", "9mm Luger");
    expect(box("Caliber")).toHaveValue("");
    await choose("Type", "Handgun");
    expect(box("Caliber")).toHaveValue("9mm");
  });

  it("doesn't apply a caliber derived from the previous cartridge (035 FR-012)", async () => {
    const { user, dialog, box, enter } = await openTicked("cartridge", "caliber");
    await enter("Cartridge", "9mm Luger");
    await waitFor(() => expect(box("Caliber")).toHaveValue("9mm"));
    await user.clear(box("Cartridge"));
    await user.type(box("Cartridge"), ".45 ACP");
    await within(dialog).findByRole("button", { name: "Apply to 2 firearms" });
    await waitFor(() =>
      expect(previewBulkEdit).toHaveBeenLastCalledWith({
        records: [rifle, pistol],
        fields: [
          { field: "caliber", value: "9mm" },
          { field: "cartridge", value: ".45 ACP" },
        ],
      }),
    );
    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: /^Apply to/ })).toBeEnabled(),
    );
    await user.keyboard("{Enter}");
    await waitFor(() => expect(box("Caliber")).toHaveValue(".45"));
    expect(applyBulkEdit).not.toHaveBeenCalled();

    await waitFor(() =>
      expect(within(dialog).getByRole("button", { name: /^Apply to/ })).toBeEnabled(),
    );
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(applyBulkEdit).toHaveBeenCalledWith({
        records: [rifle, pistol],
        fields: [
          { field: "caliber", value: ".45" },
          { field: "cartridge", value: ".45 ACP" },
        ],
      }),
    );
  });

  it("clears an Action the chosen Type doesn't allow (035 US3-1, 004 FR-019)", async () => {
    const { box, check, choose } = await openTicked("action", "type");
    await choose("Action", "Pump action");
    await choose("Type", "Handgun");
    expect(box("Action")).toHaveTextContent("Choose an action…");

    // The same when the Type comes back into effect by checking it again.
    await check("type");
    await choose("Action", "Pump action");
    await check("type");
    expect(box("Action")).toHaveTextContent("Choose an action…");
  });

  it("shows nothing in an unchecked Caliber, then the derived one once checked (035 FR-012)", async () => {
    const { dialog, box, check, enter } = await openTicked("cartridge");
    await enter("Cartridge", "9mm Luger");
    await within(dialog).findByRole("button", { name: "Apply to 2 firearms" });
    expect(box("Caliber")).toHaveValue("");
    expect(box("Caliber")).toHaveAttribute("placeholder", "Unchanged");
    expect(dialog).not.toHaveTextContent("From the cartridge.");
    await check("caliber");
    expect(box("Caliber")).toHaveValue("9mm");
    expect(dialog).toHaveTextContent("From the cartridge.");
  });

  it("offers only Not recorded for a Type with no action (035 US3-1, 005 FR-003)", async () => {
    const { user, box, choose } = await openTicked("type", "action");
    await choose("Type", "Suppressor");
    await user.click(box("Action"));
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["Not recorded"]);
  });

  it("sizes Barrel length, Capacity and Date acquired as short fields (035 FR-015)", async () => {
    open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    for (const name of ["Barrel length", "Capacity", "Date acquired"]) {
      const input = within(dialog).getByRole("textbox", { name });
      expect(input.closest(".hd-field")).toHaveClass("hd-field--third");
    }
  });

  it("lets a later cartridge replace an unchecked Caliber after Type is chosen (035 FR-012)", async () => {
    const { dialog, box, check, enter, choose } = await openTicked("type", "cartridge");
    await enter("Cartridge", "9mm Luger");
    await choose("Type", "Handgun");
    await enter("Cartridge", ".45 ACP");
    await check("caliber");
    expect(box("Caliber")).toHaveValue(".45");
    expect(within(dialog).queryByRole("button", { name: "Use .45" })).toBeNull();
  });

  it("does the same after Type is checked and unchecked (035 FR-012)", async () => {
    const { dialog, box, check, enter, choose } = await openTicked("type", "cartridge");
    await choose("Type", "Handgun");
    await check("type");
    await enter("Cartridge", "9mm Luger");
    await check("type");
    await check("type");
    await enter("Cartridge", ".45 ACP");
    await check("caliber");
    expect(box("Caliber")).toHaveValue(".45");
    expect(within(dialog).queryByRole("button", { name: "Use .45" })).toBeNull();
  });

  it("derives nothing into an unchecked Caliber for a Suppressor (035 FR-012, 005 FR-002)", async () => {
    const { box, check, enter, choose } = await openTicked("type", "cartridge");
    await enter("Cartridge", "9mm Luger");
    await choose("Type", "Suppressor");
    await check("caliber");
    expect(box("Caliber")).toHaveValue("");
  });

  it("can't be closed while applying, and can after a failure (035 FR-009)", async () => {
    let fail!: (error: Error) => void;
    applyBulkEdit.mockReturnValue(new Promise((_resolve, reject) => (fail = reject)));
    const user = userEvent.setup();
    const { onOpenChange } = open([rifle]);
    const dialog = await screen.findByRole("dialog", { name: "Edit 1 firearm" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    await user.click(await within(dialog).findByRole("button", { name: /^Apply to/ }));

    const cancel = within(dialog).getByRole("button", { name: "Cancel" });
    expect(cancel).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Close" })).toBeNull();
    await user.keyboard("{Escape}");
    expect(onOpenChange).not.toHaveBeenCalled();

    fail(new Error("boom"));
    await waitFor(() => expect(cancel).toBeEnabled());
    expect(within(dialog).getByRole("button", { name: "Close" })).toBeInTheDocument();
    // The refused edit is still unsaved input: it is kept, and closing asks.
    expect(currentDraft()).not.toBeNull();
    await user.keyboard("{Escape}");
    const question = await screen.findByRole("alertdialog", { name: "Discard changes?" });
    expect(onOpenChange).not.toHaveBeenCalled();
    await user.click(within(question).getByRole("button", { name: "Discard" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

// #496: what is typed is kept through a lock, and asked about before it goes.
describe("BulkEditDialog unsaved input (035, #496)", { timeout: 60_000 }, () => {
  // A limit for a hang only: each wait is for the event itself.
  beforeAll(() => configure({ asyncUtilTimeout: 30_000 }));
  afterAll(() => configure({ asyncUtilTimeout: 1_000 }));
  beforeEach(() => {
    previewBulkEdit.mockReset().mockResolvedValue(counts());
    applyBulkEdit.mockReset().mockResolvedValue({ ...counts(), changes: [] });
  });
  afterEach(() => setResumedDraft(null));

  async function openDialog(chosen: RecordRef[] = [rifle, pistol]) {
    const user = userEvent.setup();
    const handlers = open(chosen);
    const dialog = await screen.findByRole("dialog", { name: /^Edit / });
    const check = (field: string) =>
      user.click(within(dialog).getByRole("checkbox", { name: `Change ${field}` }));
    const finish = () => within(dialog).getByRole("textbox", { name: "Finish" });
    return { user, dialog, check, finish, ...handlers };
  }

  it("stages the checked fields, their values and the records' ids, and nothing with none checked", async () => {
    const { user, check, finish } = await openDialog([rifle, pistol, optic]);
    expect(currentDraft()).toBeNull();

    await check("finish");
    await user.type(finish(), "Blued");

    expect(currentDraft()).toMatchObject({
      formVersion: 1,
      kind: "bulkEdit",
      mode: "edit",
      targetId: null,
      label: "3 records (edit)",
      values: {
        firearmIds: [1, 2],
        accessoryIds: [9],
        ticked: ["finish"],
        values: { finish: "Blued" },
      },
    });

    await check("finish");
    expect(currentDraft()).toBeNull();
  });

  it("names the records by their kind", async () => {
    const { check } = await openDialog([rifle, pistol]);
    await check("finish");
    expect(currentDraft()?.label).toBe("2 firearms (edit)");
  });

  it("names accessories by their kind", async () => {
    const { user, dialog } = await openDialog([optic, { kind: "accessory", id: 10 }]);
    await user.click(within(dialog).getByRole("checkbox", { name: "Change make" }));
    expect(currentDraft()?.label).toBe("2 accessories (edit)");
  });

  it("fills every kind of value as it was left, and keeps a typed caliber when Type changes", async () => {
    setResumedDraft({
      formVersion: 1,
      kind: "bulkEdit",
      mode: "edit",
      targetId: null,
      label: "2 firearms (edit)",
      values: {
        firearmIds: [1, 2],
        accessoryIds: [],
        ticked: [
          "make",
          "firearmTypeId",
          "actionTypeId",
          "caliber",
          "cartridge",
          "barrelLengthHundredths",
          "capacity",
          "condition",
          "acquisitionDate",
        ],
        values: {
          make: "Glock",
          firearmTypeId: "1",
          actionTypeId: "1",
          caliber: ".40",
          cartridge: "9mm Luger",
          barrelLengthHundredths: "4.25",
          capacity: "15",
          condition: "none",
          acquisitionDate: "2020-01-15",
        },
      },
    } as unknown as Draft);
    const { user, dialog } = await openDialog();
    const field = (role: "combobox" | "textbox", name: string) =>
      within(dialog).getByRole(role, { name });

    expect(field("combobox", "Make")).toHaveValue("Glock");
    expect(field("combobox", "Type")).toHaveTextContent("Handgun");
    expect(field("combobox", "Action")).toHaveTextContent("Semi-automatic");
    expect(field("combobox", "Caliber")).toHaveValue(".40");
    expect(field("combobox", "Cartridge")).toHaveValue("9mm Luger");
    expect(field("textbox", "Barrel length")).toHaveValue("4.25");
    expect(field("textbox", "Capacity")).toHaveValue("15");
    expect(field("combobox", "Condition")).toHaveTextContent("Not recorded");
    expect(field("textbox", "Date acquired")).toHaveValue("2020-01-15");
    await waitFor(() =>
      expect(previewBulkEdit).toHaveBeenLastCalledWith({
        records: [rifle, pistol],
        fields: [
          { field: "make", value: "Glock" },
          { field: "firearmTypeId", value: 1 },
          { field: "actionTypeId", value: 1 },
          { field: "caliber", value: ".40" },
          { field: "cartridge", value: "9mm Luger" },
          { field: "barrelLengthHundredths", value: 425 },
          { field: "capacity", value: 15 },
          { field: "condition", value: null },
          { field: "acquisitionDate", value: "2020-01-15" },
        ],
      }),
    );

    await user.click(field("combobox", "Type"));
    await user.click(await screen.findByRole("option", { name: "Suppressor" }));
    expect(field("combobox", "Caliber")).toHaveValue(".40");
  });

  it("fills the dialog from a resumed draft", async () => {
    const draft = {
      formVersion: 1,
      kind: "bulkEdit",
      mode: "edit",
      targetId: null,
      label: "2 firearms (edit)",
      values: {
        firearmIds: [1, 2],
        accessoryIds: [],
        ticked: ["finish", "condition"],
        values: { finish: "Blued", condition: "good" },
      },
    } as unknown as Draft;
    setResumedDraft(draft);
    const { dialog, finish } = await openDialog();

    expect(within(dialog).getByRole("checkbox", { name: "Change finish" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Change condition" })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: "Change make" })).not.toBeChecked();
    expect(finish()).toHaveValue("Blued");
    expect(within(dialog).getByRole("combobox", { name: "Condition" })).toHaveTextContent("Good");
    await waitFor(() =>
      expect(previewBulkEdit).toHaveBeenCalledWith({
        records: [rifle, pistol],
        fields: [
          { field: "finish", value: "Blued" },
          { field: "condition", value: "good" },
        ],
      }),
    );
  });

  it("keeps nothing once applied, even while the list is still reloading", async () => {
    const user = userEvent.setup();
    // The selection bar closes the dialog only after the list has reloaded.
    const onApplied = vi.fn(() => new Promise<void>(() => {}));
    open([rifle, pistol], onApplied);
    const dialog = await screen.findByRole("dialog", { name: "Edit 2 firearms" });
    await user.click(within(dialog).getByRole("checkbox", { name: "Change finish" }));
    await user.type(within(dialog).getByRole("textbox", { name: "Finish" }), "Blued");
    expect(currentDraft()).not.toBeNull();

    await user.click(await within(dialog).findByRole("button", { name: /^Apply to/ }));
    await waitFor(() => expect(onApplied).toHaveBeenCalled());

    await waitFor(() => expect(currentDraft()).toBeNull());
    expect(getDirtyForm()).toBeNull();
  });

  describe.each(["Cancel", "Escape", "×"])("%s", (way) => {
    it("closes at once with no field checked, and asks Discard changes? with one", async () => {
      const { user, dialog, check, onOpenChange } = await openDialog();
      const close = () =>
        way === "Escape"
          ? user.keyboard("{Escape}")
          : user.click(
              within(dialog).getByRole("button", { name: way === "×" ? "Close" : "Cancel" }),
            );

      await close();
      expect(onOpenChange).toHaveBeenCalledWith(false);
      expect(screen.queryByRole("alertdialog")).toBeNull();
      onOpenChange.mockClear();

      await check("finish");
      await close();
      expect(
        await screen.findByRole("alertdialog", { name: "Discard changes?" }),
      ).toBeInTheDocument();
      expect(onOpenChange).not.toHaveBeenCalled();

      await user.click(
        within(screen.getByRole("alertdialog")).getByRole("button", { name: "Keep editing" }),
      );
      expect(onOpenChange).not.toHaveBeenCalled();
      expect(within(dialog).getByRole("checkbox", { name: "Change finish" })).toBeChecked();
      expect(currentDraft()).not.toBeNull();
    });
  });

  describe("Save at a close, switch or quit", () => {
    /** What the close question's Save runs. */
    async function save(): Promise<boolean> {
      const form = getDirtyForm();
      expect(form?.label).toBe("2 firearms (edit)");
      let saved = false;
      await act(async () => {
        saved = await form!.submit();
      });
      return saved;
    }

    it("applies the edit, as Apply does", async () => {
      const { user, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(true);
      expect(applyBulkEdit).toHaveBeenCalledWith({
        records: [rifle, pistol],
        fields: [{ field: "finish", value: "Blued" }],
      });
    });

    it("fails and shows why with a value missing", async () => {
      const { dialog, check } = await openDialog();
      await check("make");

      expect(await save()).toBe(false);
      expect(await within(dialog).findByText("Make is required.")).toBeInTheDocument();
      expect(applyBulkEdit).not.toHaveBeenCalled();
    });

    it.each([
      ["action", "Action is required."],
      ["condition", "Condition is required."],
      ["how acquired", "How acquired is required."],
    ])("fails and shows why with %s checked and nothing chosen", async (field, why) => {
      const { dialog, check } = await openDialog();
      await check(field);

      expect(await save()).toBe(false);
      expect(await within(dialog).findByText(why)).toBeInTheDocument();
      expect(applyBulkEdit).not.toHaveBeenCalled();
    });

    it("fails and shows why when the edit is refused", async () => {
      applyBulkEdit.mockRejectedValue(
        new CommandFailure({ code: "INTERNAL_ERROR", message: "An unexpected error occurred." }),
      );
      const { user, dialog, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(false);
      expect(
        await within(dialog).findByText("An unexpected error occurred. Nothing was changed."),
      ).toBeInTheDocument();
    });

    it("lets the close go on, applying nothing, when the edit would change nothing", async () => {
      previewBulkEdit.mockResolvedValue(counts({ changing: 0, unchanged: 2 }));
      const { user, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(true);
      expect(applyBulkEdit).not.toHaveBeenCalled();
    });

    it("fails, keeping the input, when the edit can't be checked", async () => {
      previewBulkEdit.mockRejectedValue(
        new CommandFailure({ code: "INTERNAL_ERROR", message: "An unexpected error occurred." }),
      );
      const { user, dialog, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(false);
      await waitFor(() => expect(dialog).toHaveTextContent("An unexpected error occurred."));
      expect(applyBulkEdit).not.toHaveBeenCalled();
      expect(currentDraft()).not.toBeNull();
    });

    it("applies a spelling corrected at Save, or else reports it wasn't saved", async () => {
      const { user, dialog, check } = await openDialog();
      await check("make");
      await user.type(within(dialog).getByRole("combobox", { name: "Make" }), "glock");
      vi.mocked(settleEntry).mockResolvedValueOnce({
        value: "Glock",
        changedBy: "record",
        derivedCaliber: null,
      });

      if (await save()) {
        expect(applyBulkEdit).toHaveBeenCalledWith({
          records: [rifle, pistol],
          fields: [{ field: "make", value: "Glock" }],
        });
      } else {
        expect(applyBulkEdit).not.toHaveBeenCalled();
        expect(currentDraft()).not.toBeNull();
      }
    });

    // Open point 1: nothing would change, but only because records are refused.
    const refused = { kind: "refused" as const, reason: "Already in your collection." };

    it("fails and shows why when every record is refused", async () => {
      previewBulkEdit.mockResolvedValue(
        counts({ changing: 0, leftOut: [{ ...refused, count: 2 }] }),
      );
      const { user, dialog, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(false);
      await waitFor(() => expect(dialog).toHaveTextContent("2 refused"));
      expect(currentDraft()).not.toBeNull();
    });

    it("applies to the others, and lets the close go on, when only some are refused", async () => {
      previewBulkEdit.mockResolvedValue(
        counts({ changing: 1, leftOut: [{ ...refused, count: 1 }] }),
      );
      const { user, check, finish } = await openDialog();
      await check("finish");
      await user.type(finish(), "Blued");

      expect(await save()).toBe(true);
      expect(applyBulkEdit).toHaveBeenCalled();
    });
  });

  it("keeps 10,000 selected records in at most 100 KB", async () => {
    const chosen: RecordRef[] = Array.from({ length: 10_000 }, (_, i) => ({
      kind: "firearm",
      id: i + 1,
    }));
    const { check } = await openDialog(chosen);
    await check("finish");

    const values = currentDraft()?.values as { firearmIds: number[] };
    expect(values.firearmIds).toHaveLength(10_000);
    expect(new TextEncoder().encode(JSON.stringify(values)).length).toBeLessThanOrEqual(100_000);
  });
});
