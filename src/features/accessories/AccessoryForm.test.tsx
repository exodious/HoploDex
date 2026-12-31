import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within, cleanup } from "@testing-library/react";
import type { ReactElement } from "react";
import userEvent from "@testing-library/user-event";
import { todayIso } from "../../lib/dates";
import { ACCESSORY_KINDS } from "../../test/collectionFixtures";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { CommandFailure } from "../../services/tauriClient";
import { currentDraft, getDirtyForm } from "../session/usePendingDraft";
import type { DerivedCaliber } from "../firearms/types";
import { AccessoryForm, FORM_VERSION } from "./AccessoryForm";
import type { Accessory, AccessoryDetail, AccessoryKind } from "./types";
import type { RecordLabel } from "../mounts/types";
import { render as renderBase, setResumedDraft } from "../../test/sessionScope";

// 006 US1 (006 contracts/ui-accessories.md §3,
// FR-001 to FR-005, FR-027). The form is a bare form like `FirearmForm`: the
// record page and the shell put it in a large `Dialog` titled "Add accessory"
// or "Edit {name}" (tested with them). The Mounted on row is 006 US2's,
// tested at the end.

// The kinds come from the collection store (`useAccessoryKinds`), as the
// firearm types do; each render gets the seeded twelve unless a test says.
function collectionWith(kinds: AccessoryKind[]): CollectionState {
  return {
    accessoryKinds: { kinds },
    accessoryKindsFailed: false,
  } as unknown as CollectionState;
}

function render(ui: ReactElement, kinds: AccessoryKind[] = ACCESSORY_KINDS) {
  return renderBase(ui, {
    wrapper: ({ children }) => (
      <CollectionContext.Provider value={collectionWith(kinds)}>
        {children}
      </CollectionContext.Provider>
    ),
  });
}

// 004's make, model, cartridge and caliber fields settle and suggest through
// the entries commands, which accessories share (006 FR-003): the same
// stand-ins as firearmFormTestSupport.tsx.
const settleEntry = vi.fn();
const suggestEntries = vi.fn();
vi.mock("../firearms/firearmsService", () => ({
  settleEntry: (_scope: unknown, field: string, text: string) => settleEntry(field, text),
  suggestEntries: (_scope: unknown, field: string, text: string, make?: string | null) =>
    suggestEntries(field, text, make),
}));

// 006 US2: the Mounted on chooser searches the mount
// candidates through the mounts service.
const listMountCandidates = vi.fn();
vi.mock("../mounts/mountsService", () => ({
  listMountCandidates: (_scope: unknown, input: unknown) => listMountCandidates(input),
}));

const DERIVED: Record<string, DerivedCaliber> = {
  "5.56x45mm NATO": { caliber: "5.56mm", source: "catalog" },
};

beforeEach(() => {
  listMountCandidates.mockReset();
  listMountCandidates.mockResolvedValue({ candidates: [] });
  suggestEntries.mockReset();
  suggestEntries.mockResolvedValue([]);
  settleEntry.mockReset();
  settleEntry.mockImplementation(async (field: string, text: string) => ({
    value: text.trim(),
    changedBy: null,
    derivedCaliber: field === "cartridge" ? (DERIVED[text.trim()] ?? null) : null,
  }));
});

afterEach(() => setResumedDraft(null));

const kindField = () => screen.getByRole("combobox", { name: /^Kind/ });

async function chooseKind(user: ReturnType<typeof userEvent.setup>, name: string) {
  await user.click(kindField());
  await user.click(await screen.findByRole("option", { name }));
}

/** Types the required make and model (006 FR-001), for a test about the rest. */
async function nameIt(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByLabelText(/^Make/), "Magpul");
  await user.type(screen.getByLabelText(/^Model/), "MS1");
}

const saved: Accessory = {
  storageLocationId: null,
  id: 3,
  accessoryKindId: 1,
  make: "Leupold",
  model: "VX-5HD 3-15x44",
  serialNumber: "L-5521",
  caliber: null,
  cartridge: null,
  notes: "Zeroed at 100 yards.",
  status: "active",
  estimatedValue: 1000,
  valueUpdatedOn: null,
  verifiedOn: null,
  acquisitionType: null,
  acquisitionSource: "Optics Planet",
  acquisitionDate: "2025-03-01",
  acquisitionPrice: 900,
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
};

describe("AccessoryForm layout (006 contracts/ui-accessories.md §3)", () => {
  it("lays out Kind, Make and Model, Cartridge and Caliber, Serial number, Estimated value, Acquired, Notes", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    const rows: HTMLElement[] = [
      kindField(),
      screen.getByLabelText(/^Make/),
      screen.getByLabelText(/^Model/),
      screen.getByLabelText(/^Cartridge/),
      screen.getByLabelText(/^Caliber/),
      screen.getByLabelText(/^Serial number/),
      screen.getByLabelText(/^Estimated value/),
      screen.getByLabelText(/^Acquired from/),
      screen.getByLabelText(/^Date acquired/),
      screen.getByLabelText(/^Price paid/),
      screen.getByLabelText(/^Notes/),
    ];
    for (let i = 1; i < rows.length; i++) {
      expect(
        rows[i - 1].compareDocumentPosition(rows[i]) & Node.DOCUMENT_POSITION_FOLLOWING,
        `${i}`,
      ).toBeTruthy();
    }
  });

  it("puts Make and Model together, and Cartridge and Caliber together, as the firearm form does", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    const makeRow = screen.getByLabelText(/^Make/).closest(".hd-form-grid--2");
    expect(makeRow).not.toBeNull();
    expect(makeRow).toContainElement(screen.getByLabelText(/^Model/));
    const cartridgeRow = screen.getByLabelText(/^Cartridge/).closest(".hd-form-grid--2");
    expect(cartridgeRow).not.toBeNull();
    expect(cartridgeRow).toContainElement(screen.getByLabelText(/^Caliber/));
  });

  it("gives Serial number a third and Estimated value a quarter of the row", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    expect(screen.getByLabelText(/^Serial number/).closest(".hd-field")).toHaveClass(
      "hd-field--third",
    );
    // 023 contracts/ui-review-dates.md §3: a quarter of the four-column row it
    // shares with Value updated and Last verified, as FirearmForm's.
    const row = screen.getByLabelText(/^Estimated value/).closest(".hd-form-grid");
    expect(row).toHaveClass("hd-form-grid--4");
    expect(row).toContainElement(screen.getByLabelText(/^Value updated/));
    expect(row).toContainElement(screen.getByLabelText(/^Last verified/));
  });

  it("has no quantity field, and no 'no serial number' box (006 US1-4, FR-004)", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    expect(screen.queryByLabelText(/quantity|count|how many/i)).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/no serial number/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Serial number/)).toBeEnabled();
    expect(screen.getByLabelText(/^Serial number/)).not.toBeRequired();
  });

  it("offers Save and Cancel", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();
    render(<AccessoryForm onSubmit={vi.fn()} onCancel={onCancel} />);

    expect(screen.getByRole("button", { name: "Save" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});

describe("AccessoryForm hints (006 FR-002, FR-005)", () => {
  it("says under Kind that a suppressor is recorded as a firearm", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);
    expect(kindField()).toHaveAccessibleDescription(
      expect.stringContaining("A suppressor is recorded as a firearm."),
    );
  });

  it("explains that a value covers the record as a whole", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);
    expect(screen.getByLabelText(/^Estimated value/)).toHaveAccessibleDescription(
      expect.stringContaining(
        "The value of this accessory as a whole, everything it describes included. Leave out any firearm or accessory recorded separately, such as one mounted on it.",
      ),
    );
  });
});

describe("AccessoryForm kind (006 US1, FR-001, FR-002)", () => {
  it("is a required choice, with nothing chosen on a new record", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    expect(screen.getByText("Kind", { selector: "label" })).toHaveAttribute("data-required");
    expect(kindField()).not.toHaveTextContent("Optic");
  });

  it("offers the offered kinds in list order", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.click(kindField());

    const options = (await screen.findAllByRole("option")).map((o) => o.textContent);
    expect(options).toEqual(ACCESSORY_KINDS.map((kind) => kind.name));
    expect(options[0]).toBe("Optic");
    expect(options[options.length - 1]).toBe("Other");
  });

  it("does not offer a kind that is no longer offered, to a new record", async () => {
    const user = userEvent.setup();
    const kinds = ACCESSORY_KINDS.map((kind) =>
      kind.name === "Conversion kit" ? { ...kind, offered: false } : kind,
    );
    render(<AccessoryForm onSubmit={vi.fn()} />, kinds);

    await user.click(kindField());

    const options = (await screen.findAllByRole("option")).map((o) => o.textContent);
    expect(options).not.toContain("Conversion kit");
    expect(options).toHaveLength(ACCESSORY_KINDS.length - 1);
  });

  it("shows a saved record's kind as selected even when it is no longer offered", async () => {
    const user = userEvent.setup();
    const kinds = ACCESSORY_KINDS.map((kind) =>
      kind.name === "Conversion kit" ? { ...kind, offered: false } : kind,
    );
    const conversion = kinds.find((kind) => kind.name === "Conversion kit")!;
    render(
      <AccessoryForm
        initialValues={{ ...saved, accessoryKindId: conversion.id }}
        onSubmit={vi.fn()}
      />,
      kinds,
    );

    expect(kindField()).toHaveTextContent("Conversion kit");

    await user.click(kindField());
    const options = await screen.findAllByRole("option");
    const selected = options.find((o) => o.getAttribute("aria-selected") === "true");
    expect(selected).toHaveTextContent("Conversion kit");
  });

  it("submits the chosen kind's id", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Magazine");
    await nameIt(user);
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit.mock.calls[0][0].accessoryKindId).toBe(
      ACCESSORY_KINDS.find((kind) => kind.name === "Magazine")!.id,
    );
  });

  it("focuses Kind and says 'Choose a kind.' on a save with none chosen", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await user.type(screen.getByLabelText(/^Make/), "Walther");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(screen.getByText("Choose a kind.")).toBeInTheDocument();
    await waitFor(() => expect(kindField()).toHaveFocus());
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("clears the message once a kind is chosen", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn().mockResolvedValue(undefined)} />);

    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByText("Choose a kind.")).toBeInTheDocument();

    await chooseKind(user, "Sling");
    expect(screen.queryByText("Choose a kind.")).not.toBeInTheDocument();
  });
});

describe("AccessoryForm saving (006 US1-1, US1-5)", () => {
  it("saves with only a kind, make and model: every other field is optional", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    await user.type(screen.getByLabelText(/^Make/), "Magpul");
    await user.type(screen.getByLabelText(/^Model/), "MS1");
    await user.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      make: "Magpul",
      model: "MS1",
      serialNumber: null,
      caliber: null,
      cartridge: null,
      notes: null,
      status: "active",
      estimatedValue: null,
      acquisitionType: null,
      acquisitionSource: null,
      acquisitionDate: null,
      acquisitionPrice: null,
      insurancePolicyId: null,
      scheduledCoverageAmount: null,
      mountedOn: null,
    });
  });

  it("requires a make and a model, as a firearm's form does (006 FR-001)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<AccessoryForm onSubmit={onSubmit} />);

    expect(screen.getByLabelText(/^Make/)).toBeRequired();
    expect(screen.getByLabelText(/^Model/)).toBeRequired();

    await chooseKind(user, "Sling");
    await user.type(screen.getByLabelText(/^Model/), "   ");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit).not.toHaveBeenCalled();
    expect(screen.getByText("Enter the make.")).toBeInTheDocument();
    expect(screen.getByText("Enter the model.")).toBeInTheDocument();
    expect(screen.getByLabelText(/^Make/)).toHaveFocus();
  });

  it("submits trimmed text and whole dollars", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Optic");
    await user.type(screen.getByLabelText(/^Make/), " Leupold ");
    await user.type(screen.getByLabelText(/^Model/), "VX-5HD 3-15x44");
    await user.type(screen.getByLabelText(/^Serial number/), " L-5521 ");
    await user.type(screen.getByLabelText(/^Estimated value/), "1000");
    await user.type(screen.getByLabelText(/^Acquired from/), "Optics Planet");
    await user.type(screen.getByLabelText(/^Price paid/), "900");
    await user.type(screen.getByLabelText(/^Notes/), "Zeroed at 100 yards.");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      accessoryKindId: ACCESSORY_KINDS.find((kind) => kind.name === "Optic")!.id,
      make: "Leupold",
      model: "VX-5HD 3-15x44",
      serialNumber: "L-5521",
      estimatedValue: 1000,
      acquisitionType: null,
      acquisitionSource: "Optics Planet",
      acquisitionPrice: 900,
      notes: "Zeroed at 100 yards.",
    });
  });

  it("refuses an amount above $99,999,999 before sending, and accepts exactly that (#67)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    await user.type(screen.getByLabelText(/^Make/), "Vortex");
    await user.type(screen.getByLabelText(/^Model/), "Padded");
    await user.type(screen.getByLabelText(/^Estimated value/), "100000000");
    await user.type(screen.getByLabelText(/^Price paid/), "100000000");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(screen.getAllByText("Enter an amount of $99,999,999 or less.")).toHaveLength(2);
    expect(onSubmit).not.toHaveBeenCalled();

    for (const label of [/^Estimated value/, /^Price paid/]) {
      const field = screen.getByLabelText(label);
      await user.clear(field);
      await user.type(field, "99999999");
    }
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      estimatedValue: 99_999_999,
      acquisitionPrice: 99_999_999,
    });
  });

  it("prefills every field when editing", () => {
    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    expect(kindField()).toHaveTextContent("Optic");
    expect(screen.getByLabelText(/^Make/)).toHaveValue("Leupold");
    expect(screen.getByLabelText(/^Model/)).toHaveValue("VX-5HD 3-15x44");
    expect(screen.getByLabelText(/^Serial number/)).toHaveValue("L-5521");
    expect(screen.getByLabelText(/^Estimated value/)).toHaveValue("1000");
    expect(screen.getByLabelText(/^Acquired from/)).toHaveValue("Optics Planet");
    expect(screen.getByLabelText(/^Price paid/)).toHaveValue("900");
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Zeroed at 100 yards.");
  });

  it("blocks a future acquisition date, as the firearm form does", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    const next = new Date();
    next.setUTCFullYear(next.getUTCFullYear() + 1);
    await user.type(screen.getByLabelText(/^Date acquired/), next.toISOString().slice(0, 10));
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(screen.getByText("Acquisition date can't be in the future.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("shows the backend's field errors on the fields, as the firearm form does", async () => {
    const user = userEvent.setup();
    const message = "Estimated value must be 0 or more.";
    const onSubmit = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message,
        fieldErrors: { estimatedValue: message },
      }),
    );
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    await nameIt(user);
    await user.click(screen.getByRole("button", { name: "Save" }));

    const error = await screen.findByText(message);
    expect(error).toBeInTheDocument();
    expect(screen.getByLabelText(/^Estimated value/)).toHaveAccessibleDescription(
      expect.stringContaining(message),
    );
  });

  it("moves focus to the first field the backend refused, in the form's order", async () => {
    // The constitution's UI consistency: as the firearm form and the policy form do.
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message: "The accessory record has validation errors.",
        fieldErrors: {
          notes: "Notes are too long.",
          estimatedValue: "Estimated value must be 0 or more.",
        },
      }),
    );
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    await nameIt(user);
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText("Estimated value must be 0 or more.")).toBeInTheDocument();
    expect(screen.getByLabelText(/^Estimated value/)).toHaveFocus();
  });
});

// specs/004-cartridges-action-types, reused by specs/006 US1-6: a blank
// caliber is filled from the cartridge, with 004's hints.
describe("AccessoryForm cartridge and caliber (006 US1-6)", () => {
  const cartridgeField = () => screen.getByLabelText(/^Cartridge/);
  const caliberField = () => screen.getByLabelText(/^Caliber/);

  it("fills an empty Caliber from the cartridge '5.56x45mm NATO' with 004's hint", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.type(cartridgeField(), "5.56x45mm NATO");
    await user.tab();

    await waitFor(() => expect(caliberField()).toHaveValue("5.56mm"));
    expect(settleEntry).toHaveBeenCalledWith("cartridge", "5.56x45mm NATO");
    expect(screen.getByText("From the cartridge.")).toBeInTheDocument();
  });

  it("leaves a caliber the user entered alone", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.type(caliberField(), ".223");
    await user.type(cartridgeField(), "5.56x45mm NATO");
    await user.tab();

    await waitFor(() => expect(settleEntry).toHaveBeenCalledWith("cartridge", "5.56x45mm NATO"));
    expect(caliberField()).toHaveValue(".223");
    expect(screen.queryByText("From the cartridge.")).not.toBeInTheDocument();
  });

  it("suggests make, model, cartridge and caliber through the shared entry commands (006 FR-003)", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.type(screen.getByLabelText(/^Make/), "Leu");

    await waitFor(() => expect(suggestEntries).toHaveBeenCalledWith("make", "Leu", undefined));
  });

  it("submits the derived caliber and the cartridge", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Magazine");
    await nameIt(user);
    await user.type(cartridgeField(), "5.56x45mm NATO");
    await user.tab();
    await waitFor(() => expect(caliberField()).toHaveValue("5.56mm"));
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      cartridge: "5.56x45mm NATO",
      caliber: "5.56mm",
    });
  });
});

// specs/003 FR-010 and FR-039 through the shared pending-draft hook: closing
// with changes asks save, discard or cancel (the session layer asks, using
// the label and submit the form registers), and a lock keeps the input as
// pending changes labeled with the accessory's name (006 FR-027).
describe("AccessoryForm unsaved changes (006 FR-027)", () => {
  it("is not dirty until something changes", () => {
    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);
    expect(getDirtyForm()).toBeNull();
    expect(currentDraft()).toBeNull();
  });

  it("registers a new accessory's unsaved input as 'New accessory'", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.type(screen.getByLabelText(/^Make/), "Walther");

    expect(getDirtyForm()?.label).toBe("New accessory");
    expect(currentDraft()).toMatchObject({
      formVersion: FORM_VERSION,
      kind: "accessory",
      mode: "add",
      targetId: null,
      label: "New accessory",
    });
  });

  it("labels an edit by the accessory's name", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    await user.type(screen.getByLabelText(/^Notes/), " More.");

    expect(getDirtyForm()?.label).toBe("Leupold VX-5HD 3-15x44 · Optic (edit)");
    expect(currentDraft()).toMatchObject({
      formVersion: FORM_VERSION,
      kind: "accessory",
      mode: "edit",
      targetId: 3,
      label: "Leupold VX-5HD 3-15x44 · Optic (edit)",
    });
  });

  it("keeps the draft's values, so a lock can write them as pending changes", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    await user.type(screen.getByLabelText(/^Make/), "Walther");

    const values = currentDraft()?.values as Record<string, unknown>;
    expect(values.make).toBe("Walther");
  });

  it("saves through the form's own submit when the question is answered Save", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Sling");
    await nameIt(user);
    expect(getDirtyForm()).not.toBeNull();

    await expect(getDirtyForm()!.submit()).resolves.toBe(true);
    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit.mock.calls[0][0].accessoryKindId).toBe(10);
  });

  it("answers false from submit when the form can't be saved, leaving it showing why", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<AccessoryForm onSubmit={onSubmit} />);

    await user.type(screen.getByLabelText(/^Make/), "Walther");

    await expect(getDirtyForm()!.submit()).resolves.toBe(false);
    expect(onSubmit).not.toHaveBeenCalled();
    expect(await screen.findByText("Choose a kind.")).toBeInTheDocument();
  });

  it("opens with resumed pending changes as its unsaved input", () => {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "accessory",
      mode: "edit",
      targetId: 3,
      label: "Leupold VX-5HD 3-15x44 · Optic (edit)",
      values: { make: "Leupold", notes: "Swapped the mount; half typed" },
    });

    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Swapped the mount; half typed");
    // A field the draft doesn't hold takes the record's value.
    expect(screen.getByLabelText(/^Model/)).toHaveValue("VX-5HD 3-15x44");
    expect(getDirtyForm()?.label).toBe("Leupold VX-5HD 3-15x44 · Optic (edit)");
  });

  it("ignores a draft of another form version or another record", () => {
    setResumedDraft({
      formVersion: FORM_VERSION + 1,
      kind: "accessory",
      mode: "edit",
      targetId: 3,
      label: "Leupold (edit)",
      values: { notes: "From a newer form" },
    });

    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Zeroed at 100 yards.");
  });

  it("is version 4 of its drafts, with the storage location (029 research.md §7)", () => {
    expect(FORM_VERSION).toBe(4);
  });
});

// #491: input typed in "New storage location…" is kept with this form.
describe("AccessoryForm with a new storage location typed on top (003 FR-039)", () => {
  it.each([
    ["untouched", ""],
    ["changed", "Walther"],
  ])("keeps it with the %s form, and reopens it on resume", async (_name, make) => {
    const user = userEvent.setup();
    const places = {
      accessoryKinds: { kinds: ACCESSORY_KINDS },
      accessoryKindsFailed: false,
      storageLocations: {
        locations: [{ id: 9, name: "Safe room" }],
        unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
      },
      refresh: vi.fn(),
    } as unknown as CollectionState;
    const form = (
      <CollectionContext.Provider value={places}>
        <AccessoryForm onSubmit={vi.fn()} />
      </CollectionContext.Provider>
    );
    const { unmount } = render(form);
    if (make) await user.type(screen.getByLabelText(/^Make/), make);
    await user.click(screen.getByRole("combobox", { name: "Storage location" }));
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await typeNewLocation(user);

    const draft = currentDraft();
    expect(draft).toMatchObject({ kind: "accessory", mode: "add" });
    const values = JSON.stringify(draft?.values);
    expect(values).toContain("Safe room");
    expect(values).toContain("Behind the stairs");
    expect(values).toContain(make);

    unmount();
    setResumedDraft(draft);
    render(form);
    await expectNewLocationReopened();
    expect(currentDraft()).toEqual(draft);

    const box = screen.getByRole("combobox", { name: "Storage location", hidden: true });
    expect(box).not.toHaveTextContent("Safe room");
    await saveNewLocation(user);
    expect(box).toHaveTextContent("Safe room");
  });

  it("opens a draft kept before the two new values as before", () => {
    setResumedDraft({
      formVersion: 4,
      kind: "accessory",
      mode: "add",
      targetId: null,
      label: "New accessory",
      values: { notes: "Kept earlier" },
    });
    render(<AccessoryForm onSubmit={vi.fn()} />);
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Kept earlier");
    expect(screen.queryByRole("dialog", { name: "Add storage location" })).not.toBeInTheDocument();
  });
});

describe("AccessoryForm structure", () => {
  it("is a form named by its fields, with the kind first", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    const form = kindField().closest("form");
    expect(form).not.toBeNull();
    const first = within(form!).getAllByRole("combobox")[0];
    expect(first).toBe(kindField());
  });
});

// 008 research.md §10, 008 contracts/ui.md §3: the free-text
// maximums, shown at once and never cut off.
describe("AccessoryForm free-text maximums", () => {
  it.each([
    ["Serial number", 200],
    ["Acquired from", 200],
    ["Notes", 4000],
  ])("shows %s's maximum of %i at once and refuses to save", async (label, max) => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);
    await chooseKind(user, "Sling");
    await nameIt(user);
    const message = `${label} can be at most ${max.toLocaleString("en-US")} characters.`;
    const field = screen.getByLabelText(label);

    fireEvent.change(field, { target: { value: "x".repeat(max) } });
    expect(screen.queryByText(message)).not.toBeInTheDocument();

    const long = "x".repeat(max + 1);
    fireEvent.change(field, { target: { value: long } });
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(field).toHaveValue(long);
    expect(field).toHaveAccessibleDescription(expect.stringContaining(message));

    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit).not.toHaveBeenCalled();

    fireEvent.change(field, { target: { value: "x".repeat(max) } });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
  });

  it("counts characters after trimming, shows a count under the notes from 3,600, and sets no maxLength", () => {
    const { container } = render(<AccessoryForm onSubmit={vi.fn()} />);

    fireEvent.change(screen.getByLabelText("Serial number"), {
      target: { value: `  ${"\u{1F52B}".repeat(200)}  ` },
    });
    expect(screen.queryByText(/can be at most/)).not.toBeInTheDocument();

    const notes = screen.getByLabelText("Notes");
    fireEvent.change(notes, { target: { value: "x".repeat(3599) } });
    expect(screen.queryByText(/of 4,000/)).not.toBeInTheDocument();
    fireEvent.change(notes, { target: { value: "x".repeat(3600) } });
    expect(screen.getByText("3,600 of 4,000")).toBeInTheDocument();

    expect(container.querySelectorAll("[maxlength]")).toHaveLength(0);
  });
});

// 006 US2 (006 contracts/ui-accessories.md §4, §3 row 5; 006 FR-010, FR-012,
// US2-4). A saved accessory's current host arrives
// with its detail (`mount.chain[0]`), which is what the record page passes as
// `initialValues`; `presetMountedOn` (a `RecordLabel`) is the record whose
// "Mount > New accessory…" opened the form. The form sends only the host's
// `RecordRef` as `mountedOn`.
describe("AccessoryForm Mounted on (006 US2)", () => {
  const HINT = "The firearm or accessory it is on now, if any.";

  const rifle: RecordLabel = {
    record: { kind: "firearm", id: 9 },
    make: "LaRue",
    model: "PredatAR",
    nickname: null,
    typeName: "Rifle",
    serialNumber: "L-9",
    status: "active",
  };
  const upper: RecordLabel = {
    record: { kind: "accessory", id: 11 },
    make: "BCM",
    model: "upper",
    nickname: null,
    typeName: "Upper receiver",
    serialNumber: null,
    status: "active",
  };

  const mountedOnField = () => screen.getByRole("combobox", { name: /^Mounted on/ });

  const mountedOptic: AccessoryDetail = {
    ...saved,
    dispositionHistory: [],
    mountedOn: upper.record,
    mount: { chain: [upper, rifle], mounted: [] },
  };

  it("is row 5, after Serial number and before Estimated value", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);

    const follows = (a: HTMLElement, b: HTMLElement) =>
      Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
    expect(follows(screen.getByLabelText(/^Serial number/), mountedOnField())).toBe(true);
    expect(follows(mountedOnField(), screen.getByLabelText(/^Estimated value/))).toBe(true);
  });

  it("gives the hint 'The firearm or accessory it is on now, if any.'", () => {
    render(<AccessoryForm onSubmit={vi.fn()} />);
    expect(mountedOnField()).toHaveAccessibleDescription(expect.stringContaining(HINT));
  });

  it("reads 'Not mounted' on a new accessory and submits mountedOn null", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);

    expect(mountedOnField()).toHaveAttribute("placeholder", "Not mounted");
    await chooseKind(user, "Sling");
    await nameIt(user);
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0].mountedOn).toBeNull();
  });

  it("searches the hosts, leaving out this accessory when editing", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    await user.click(mountedOnField());

    await waitFor(() =>
      expect(listMountCandidates).toHaveBeenLastCalledWith(
        expect.objectContaining({ role: "host", record: { kind: "accessory", id: 3 } }),
      ),
    );
  });

  it("doesn't offer as its host a record the Mounted list will mount on it (014 FR-026, Edge Cases)", async () => {
    const user = userEvent.setup();
    listMountCandidates.mockResolvedValue({
      candidates: [
        { label: rifle, mountedOn: null },
        { label: upper, mountedOn: null },
      ],
    });
    render(<AccessoryForm initialValues={saved} onSubmit={vi.fn()} />);

    await user.click(screen.getByRole("combobox", { name: /^Add to Mounted/ }));
    await user.click(await screen.findByRole("option", { name: /LaRue PredatAR/ }));
    await user.click(mountedOnField());

    expect(await screen.findByRole("option", { name: /BCM upper/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /LaRue PredatAR/ })).not.toBeInTheDocument();
  });

  it("sends the chosen host's RecordRef as mountedOn on save", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    listMountCandidates.mockResolvedValue({ candidates: [{ label: rifle, mountedOn: null }] });
    render(<AccessoryForm onSubmit={onSubmit} />);

    await chooseKind(user, "Optic");
    await nameIt(user);
    await user.click(mountedOnField());
    await user.click(await screen.findByRole("option", { name: /LaRue PredatAR/ }));
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0].mountedOn).toEqual({ kind: "firearm", id: 9 });
  });

  it("shows the current host when editing and keeps it on save", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm initialValues={mountedOptic} onSubmit={onSubmit} />);

    expect(mountedOnField()).toHaveDisplayValue(/BCM upper · Upper receiver/);
    // 014 FR-015: Save needs something to differ from what is saved.
    await user.type(screen.getByLabelText(/^Notes/), "x");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0].mountedOn).toEqual({ kind: "accessory", id: 11 });
  });

  it("sends mountedOn null when the host is cleared", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm initialValues={mountedOptic} onSubmit={onSubmit} />);

    await user.click(screen.getByRole("button", { name: /clear|×/i }));
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0].mountedOn).toBeNull();
  });

  it("presets Mounted on to the record it was opened from, and sends it (006 US2-4)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm presetMountedOn={rifle} onSubmit={onSubmit} />);

    expect(mountedOnField()).toHaveDisplayValue(/LaRue PredatAR/);
    await chooseKind(user, "Optic");
    await nameIt(user);
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(onSubmit.mock.calls[0][0].mountedOn).toEqual({ kind: "firearm", id: 9 });
  });

  it("lets the preset be changed or cleared", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    listMountCandidates.mockResolvedValue({ candidates: [{ label: upper, mountedOn: null }] });
    render(<AccessoryForm presetMountedOn={rifle} onSubmit={onSubmit} />);

    await chooseKind(user, "Optic");
    await nameIt(user);
    await user.click(mountedOnField());
    await user.click(await screen.findByRole("option", { name: /BCM upper/ }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit.mock.calls[0][0].mountedOn).toEqual({ kind: "accessory", id: 11 });

    await user.click(screen.getByRole("button", { name: /clear|×/i }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit.mock.calls[1][0].mountedOn).toBeNull();
  });

  it("shows a mountedOn field error on the Mounted on field", async () => {
    const user = userEvent.setup();
    const message = "An accessory can't be mounted on itself, or on something mounted on it.";
    const onSubmit = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message,
        fieldErrors: { mountedOn: message },
      }),
    );
    render(<AccessoryForm initialValues={mountedOptic} onSubmit={onSubmit} />);

    // 014 FR-015: Save needs something to differ from what is saved.
    await user.type(screen.getByLabelText(/^Notes/), "x");
    await user.click(screen.getByRole("button", { name: "Save" }));

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(mountedOnField()).toHaveAccessibleDescription(expect.stringContaining(message));
  });
});

describe("014 US1 - See Which Fields I Have Changed (the accessory form)", () => {
  it("marks a changed field, reverts it, and Save follows (014 FR-001, US2-1, US3-3)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<AccessoryForm initialValues={saved} onSubmit={onSubmit} />);
    const save = screen.getByRole("button", { name: "Save" });
    expect(save).toHaveAttribute("aria-disabled", "true");

    const notes = screen.getByLabelText(/^Notes/);
    await user.type(notes, " Again.");
    expect(screen.getByText("Changed")).toBeInTheDocument();
    expect(save).not.toHaveAttribute("aria-disabled");
    await user.click(
      screen.getByRole("button", { name: "Revert Notes to “Zeroed at 100 yards.”" }),
    );
    expect(notes).toHaveValue("Zeroed at 100 yards.");
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(onSubmit).not.toHaveBeenCalled();
  });
});

// 023 FR-004, FR-009 (023 contracts/ui-review-dates.md §3), as FirearmForm's.
describe("AccessoryForm value and verification dates (023 US5-1)", () => {
  it("fills Value updated with today as the amount changes and sends both days", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(
      <AccessoryForm
        initialValues={{ ...saved, valueUpdatedOn: "2025-03-03", verifiedOn: "2025-08-14" }}
        onSubmit={onSubmit}
      />,
    );
    const amount = screen.getByLabelText(/^Estimated value/);
    const updated = screen.getByLabelText("Value updated");
    await user.clear(amount);
    await user.type(amount, "1100");
    expect(updated).toHaveValue(todayIso());
    await user.clear(amount);
    await user.type(amount, "1000");
    expect(updated).toHaveValue("2025-03-03");
    await user.clear(screen.getByLabelText("Last verified"));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      estimatedValue: 1000,
      valueUpdatedOn: "2025-03-03",
      verifiedOn: null,
    });
  });

  it("refuses a value date without a value", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm onSubmit={onSubmit} />);
    await nameIt(user);
    await user.type(screen.getByLabelText("Value updated"), "2025-01-01");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit).not.toHaveBeenCalled();
    expect(await screen.findByText("Value updated needs an estimated value.")).toBeInTheDocument();
  });

  const dated = { ...saved, valueUpdatedOn: "2025-03-03" };
  const retype = async (
    user: ReturnType<typeof userEvent.setup>,
    field: HTMLElement,
    to: string,
  ) => {
    await user.clear(field);
    await user.type(field, to);
  };

  it.each([
    ["unchanged", "1000"],
    ["changed", "1100"],
  ])("refuses a cleared Value updated with the amount %s", async (_, to) => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm initialValues={dated} onSubmit={onSubmit} />);
    await retype(user, screen.getByLabelText(/^Estimated value/), to);
    await user.clear(screen.getByLabelText("Value updated"));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(onSubmit).not.toHaveBeenCalled();
    expect(
      await screen.findByText("Value updated needs a date while there is an estimated value."),
    ).toBeInTheDocument();
  });

  it("keeps following the amount after Value updated is only tabbed through", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
    const updated = screen.getByLabelText("Value updated");
    await user.click(updated);
    await user.tab();
    await retype(user, screen.getByLabelText(/^Estimated value/), "1100");
    expect(updated).toHaveValue(todayIso());
  });

  it("puts back the saved day when the amount is reverted", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
    const amount = screen.getByLabelText(/^Estimated value/);
    await retype(user, amount, "1100");
    await user.click(screen.getByRole("button", { name: /^Revert Estimated value/ }));
    expect(amount).toHaveValue("1000");
    expect(screen.getByLabelText("Value updated")).toHaveValue("2025-03-03");
  });

  it("follows the amount again once Value updated is reverted", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
    const updated = screen.getByLabelText("Value updated");
    await retype(user, updated, "2026-03-01");
    await user.click(screen.getByRole("button", { name: /^Revert Value updated/ }));
    expect(updated).toHaveValue("2025-03-03");
    await retype(user, screen.getByLabelText(/^Estimated value/), "1100");
    expect(updated).toHaveValue(todayIso());
  });

  it.each([
    ["a changed amount on an undated value", null, "1100", () => todayIso()],
    ["a changed amount on a dated value", "2025-03-03", "1100", () => todayIso()],
    ["a cleared amount", "2025-03-03", "", () => ""],
  ])(
    "reverts Value updated to what follows %s (023 FR-002, FR-004)",
    async (_, valueUpdatedOn, to, expected) => {
      const user = userEvent.setup();
      const onSubmit = vi.fn().mockResolvedValue(undefined);
      render(<AccessoryForm initialValues={{ ...dated, valueUpdatedOn }} onSubmit={onSubmit} />);
      const amount = screen.getByLabelText(/^Estimated value/);
      const updated = screen.getByLabelText("Value updated");
      await user.clear(amount);
      if (to) await user.type(amount, to);
      await user.clear(updated);
      await user.type(updated, "2026-03-01");
      await user.click(screen.getByRole("button", { name: /^Revert Value updated/ }));
      expect(updated).toHaveValue(expected());
      await user.click(screen.getByRole("button", { name: "Save" }));
      expect(onSubmit.mock.calls[0][0]).toMatchObject({
        estimatedValue: to ? Number(to) : null,
        valueUpdatedOn: expected() || null,
      });
    },
  );

  /** The draft a lock would keep, resumed in a new form. */
  function resumeCurrentDraft() {
    const values = structuredClone(currentDraft()!.values);
    cleanup();
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "accessory",
      mode: "edit",
      targetId: 3,
      label: "Leupold (edit)",
      values,
    });
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
  }

  it("keeps a typed day from resumed pending changes when the amount changes", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
    const typed = screen.getByLabelText("Value updated");
    await user.clear(typed);
    await user.type(typed, "2026-03-01");
    resumeCurrentDraft();
    await user.clear(screen.getByLabelText(/^Estimated value/));
    await user.type(screen.getByLabelText(/^Estimated value/), "1100");
    expect(screen.getByLabelText("Value updated")).toHaveValue("2026-03-01");
    setResumedDraft(null);
  });

  it("still follows the amount after resuming a day it filled in on an earlier date", async () => {
    const user = userEvent.setup();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 0, 1, 12));
    render(<AccessoryForm initialValues={dated} onSubmit={vi.fn()} />);
    await user.clear(screen.getByLabelText(/^Estimated value/));
    await user.type(screen.getByLabelText(/^Estimated value/), "1100");
    expect(screen.getByLabelText("Value updated")).toHaveValue("2026-01-01");
    vi.useRealTimers();
    resumeCurrentDraft();
    const amount = screen.getByLabelText(/^Estimated value/);
    await user.type(amount, "0");
    expect(screen.getByLabelText("Value updated")).toHaveValue(todayIso());
    await user.click(screen.getByRole("button", { name: /^Revert Estimated value/ }));
    expect(screen.getByLabelText("Value updated")).toHaveValue("2025-03-03");
    setResumedDraft(null);
  });
});

// 027 contracts/ui.md: the same Acquisition group as the firearm form's.
describe("AccessoryForm acquisition (027)", () => {
  const how = () => screen.getByRole("combobox", { name: "How acquired" });
  const from = () => screen.getByRole("combobox", { name: "Acquired from" });

  async function choose(user: ReturnType<typeof userEvent.setup>, label: string) {
    await user.click(how());
    await user.click(await screen.findByRole("option", { name: label }));
  }

  it("lays out How acquired and the wider Acquired from, the hint following the choice (027 US1-1, US1-3)", async () => {
    const user = userEvent.setup();
    render(<AccessoryForm onSubmit={vi.fn()} />);

    expect(how()).toHaveTextContent("Not recorded");
    expect(from().closest("[data-field='acquisitionSource']")).toHaveClass("hd-form-span-3");
    await user.type(from(), "Dana");
    await choose(user, "Built");

    expect(from()).toHaveAccessibleDescription(
      "Who supplied the receiver or main part, if anyone.",
    );
    expect(from()).toHaveValue("Dana");
  });

  it("saves a changed choice, and marks and reverts it (027 US1-2, US1-5)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<AccessoryForm initialValues={saved} onSubmit={onSubmit} />);

    await choose(user, "Traded");
    await user.click(screen.getByRole("button", { name: /Revert How acquired/ }));
    expect(how()).toHaveTextContent("Not recorded");

    await choose(user, "Traded");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      acquisitionType: "traded",
      acquisitionSource: "Optics Planet",
    });
  });

  it("snaps Acquired from, and refuses a new control character (027 US3-2, US3-4)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    settleEntry.mockResolvedValue({
      value: "Optics Planet",
      changedBy: "record",
      derivedCaliber: null,
    });
    render(<AccessoryForm onSubmit={onSubmit} />);
    await chooseKind(user, "Sling");
    await nameIt(user);

    await user.type(from(), "optics planet");
    await user.tab();
    await waitFor(() => expect(from()).toHaveValue("Optics Planet"));
    expect(settleEntry).toHaveBeenCalledWith("acquisitionSource", "optics planet");

    settleEntry.mockRejectedValue(new Error("unused"));
    fireEvent.change(from(), { target: { value: "Gun\tshow" } });
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(
      await screen.findByText("Acquired from can't contain control characters."),
    ).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });
});

vi.mock("../locations/storageLocationService", () => ({
  createStorageLocation: () => Promise.resolve({ id: 9, name: "Safe room", notes: null }),
  updateStorageLocation: vi.fn(),
}));

/** Saves the reopened dialog, and waits for it to go. */
async function saveNewLocation(user: ReturnType<typeof userEvent.setup>) {
  const dialog = screen.getByRole("dialog", { name: "Add storage location" });
  await user.click(within(dialog).getByRole("button", { name: "Add storage location" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Add storage location" })).not.toBeInTheDocument(),
  );
}

/** Types in the storage location dialog that is on top. */
async function typeNewLocation(user: ReturnType<typeof userEvent.setup>) {
  const dialog = await screen.findByRole("dialog", { name: "Add storage location" });
  await user.type(within(dialog).getByLabelText(/^Name/), "Safe room");
  await user.type(within(dialog).getByLabelText("Notes"), "Behind the stairs");
}

/** The storage location dialog a resumed form opened on top of itself. */
async function expectNewLocationReopened() {
  const dialog = await screen.findByRole("dialog", { name: "Add storage location" });
  expect(within(dialog).getByLabelText(/^Name/)).toHaveValue("Safe room");
  expect(within(dialog).getByLabelText("Notes")).toHaveValue("Behind the stairs");
}
