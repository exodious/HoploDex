import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import { getDirtyForm } from "../session/usePendingDraft";
import { FIREARM_TYPES } from "../../test/collectionFixtures";
import { render, setResumedDraft } from "../../test/sessionScope";
import { AccessoryForm, FORM_VERSION as ACCESSORY_VERSION } from "../accessories/AccessoryForm";
import { CollectionContext, NO_STORAGE_LOCATIONS } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { FirearmForm, FORM_VERSION } from "./FirearmForm";
import { resetServiceMocks } from "./firearmFormTestSupport";
import type { Firearm } from "./types";

beforeEach(resetServiceMocks);
afterEach(() => setResumedDraft(null));

const read = {
  locations: [{ id: 9, name: "Safe room" }],
  unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
};

function collection(storageLocations: unknown): CollectionState {
  return {
    firearmTypes: { types: FIREARM_TYPES },
    accessoryKinds: { kinds: [] },
    firearms: [],
    firearmsById: new Map(),
    accessoriesById: new Map(),
    storageLocations,
  } as unknown as CollectionState;
}

// 014 FR-020: a resumed draft gives up its location only when that location is
// gone, which the form can't know until the list has been read. A resumed form
// opens before then (#491).
describe("a resumed form's storage location, chosen before the list is read", () => {
  it.each([
    ["firearm", FORM_VERSION, <FirearmForm onSubmit={vi.fn()} />],
    ["accessory", ACCESSORY_VERSION, <AccessoryForm onSubmit={vi.fn()} />],
  ] as const)("is kept on a new %s", (kind, formVersion, form) => {
    setResumedDraft({
      formVersion,
      kind,
      mode: "add",
      targetId: null,
      label: `New ${kind}`,
      values: { storageLocationId: "9" },
    });
    const ui = (storageLocations: unknown) => (
      <CollectionContext.Provider value={collection(storageLocations)}>
        {form}
      </CollectionContext.Provider>
    );
    const { rerender } = render(ui(NO_STORAGE_LOCATIONS));
    rerender(ui(read));

    expect(screen.getByRole("combobox", { name: "Storage location" })).toHaveTextContent(
      "Safe room",
    );
  });
});

// The same for a record being edited, and the choices that do have to go.
describe("a resumed edit's storage location", () => {
  const saved = {
    id: 4,
    make: "Glock",
    model: "19",
    serialNumber: "S-1",
    noSerialAttested: false,
    caliber: "9mm",
    firearmTypeId: 1,
    status: "active",
    notes: null,
    storageLocationId: null,
    mountedOn: null,
  } as unknown as Firearm;

  function open(chosen: string) {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "firearm",
      mode: "edit",
      targetId: 4,
      label: "Glock 19 (edit)",
      values: { storageLocationId: chosen },
    });
    const ui = (storageLocations: unknown) => (
      <CollectionContext.Provider value={collection(storageLocations)}>
        <FirearmForm initialValues={saved} onSubmit={vi.fn()} />
      </CollectionContext.Provider>
    );
    const { rerender } = render(ui(NO_STORAGE_LOCATIONS));
    return (list: unknown) => rerender(ui(list));
  }
  const box = () => screen.getByRole("combobox", { name: "Storage location" });

  it("is kept", () => {
    open("9")(read);
    expect(box()).toHaveTextContent("Safe room");
    expect(getDirtyForm()).not.toBeNull();
  });

  it("goes back to the saved one when it was deleted meanwhile", () => {
    open("99")(read);
    expect(box()).toHaveTextContent("No storage location");
    expect(getDirtyForm()).toBeNull();
  });

  it("is cleared once the list is read and holds no location at all", () => {
    const rerender = open("9");
    expect(getDirtyForm()).not.toBeNull();
    rerender({ ...read, locations: [] });
    expect(getDirtyForm()).toBeNull();
  });
});
