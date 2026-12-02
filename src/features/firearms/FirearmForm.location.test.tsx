import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FIREARM_TYPES } from "../../test/collectionFixtures";
import { fillRequired, render, resetServiceMocks } from "./firearmFormTestSupport";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { FirearmForm, FORM_VERSION } from "./FirearmForm";
import type { Firearm } from "./types";
import type { RecordLabel } from "../mounts/types";
import { render as renderBase, setResumedDraft } from "../../test/sessionScope";

beforeEach(resetServiceMocks);
afterEach(() => setResumedDraft(null));

// 029 FR-004: the storage location on the firearm's form.
const optic: RecordLabel = {
  record: { kind: "accessory", id: 11 },
  make: "BCM",
  model: "upper",
  nickname: null,
  typeName: "Upper receiver",
  serialNumber: null,
  status: "active",
};

const collection = {
  firearmTypes: { types: FIREARM_TYPES },
  firearms: [],
  firearmsById: new Map(),
  accessoriesById: new Map([[11, { id: 11, storageLocationId: 2 }]]),
  storageLocations: {
    locations: [
      { id: 1, name: "Cabin" },
      { id: 2, name: "Home" },
    ],
    unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
  },
  refresh: vi.fn(),
} as unknown as CollectionState;

function renderForm(ui: React.ReactElement) {
  return renderBase(
    <CollectionContext.Provider value={collection}>{ui}</CollectionContext.Provider>,
  );
}

const locationField = () => screen.getByRole("combobox", { name: "Storage location" });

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
  storageLocationId: 1,
  mountedOn: null,
} as unknown as Firearm;

describe("FirearmForm storage location (029 FR-004)", () => {
  it("starts with no location on a new firearm and sends the one chosen", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    renderForm(<FirearmForm onSubmit={onSubmit} />);
    expect(locationField()).toHaveTextContent("No storage location");

    await fillRequired(user);
    await user.click(locationField());
    await user.click(await screen.findByRole("option", { name: "Home" }));
    await user.click(screen.getByRole("button", { name: "Add firearm" }));

    expect(onSubmit.mock.calls[0][0].storageLocationId).toBe(2);
  });

  it("shows the saved location, marks a change to it and sends none when cleared", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    renderForm(<FirearmForm initialValues={saved} onSubmit={onSubmit} />);
    expect(locationField()).toHaveTextContent("Cabin");

    await user.click(locationField());
    await user.click(await screen.findByRole("option", { name: "No storage location" }));
    expect(screen.getByText(/Changed/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save changes" }));

    expect(onSubmit.mock.calls[0][0].storageLocationId).toBeNull();
  });

  it("is disabled while mounted, shows the host's location and names the host", () => {
    const mounted = { ...saved, mountedOn: optic.record, mount: { chain: [optic], mounted: [] } };
    renderForm(<FirearmForm initialValues={mounted as unknown as Firearm} onSubmit={vi.fn()} />);

    expect(locationField()).toBeDisabled();
    expect(locationField()).toHaveTextContent("Home");
    expect(locationField()).toHaveAccessibleDescription(
      expect.stringContaining("It is wherever BCM upper · Upper receiver is."),
    );
  });

  it("goes back to the saved location when a resumed draft's has been deleted", () => {
    setResumedDraft({
      formVersion: FORM_VERSION,
      kind: "firearm",
      mode: "edit",
      targetId: 4,
      label: "Glock 19 (edit)",
      values: { storageLocationId: "99" },
    });
    renderForm(<FirearmForm initialValues={saved} onSubmit={vi.fn()} />);
    expect(locationField()).toHaveTextContent("Cabin");
  });
});

// Without a provider holding the locations (the other forms' tests), the field
// still renders and sends no location.
describe("FirearmForm storage location without a collection", () => {
  it("sends none", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<FirearmForm onSubmit={onSubmit} />);
    await fillRequired(user);
    await user.click(screen.getByRole("button", { name: "Add firearm" }));
    expect(onSubmit.mock.calls[0][0].storageLocationId).toBeNull();
  });
});
