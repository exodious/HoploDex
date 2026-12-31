import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, within, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { FIREARM_TYPES } from "../../test/collectionFixtures";
import { fillRequired, render, resetServiceMocks } from "./firearmFormTestSupport";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { FirearmForm, FORM_VERSION } from "./FirearmForm";
import type { Firearm } from "./types";
import type { RecordLabel } from "../mounts/types";
import { render as renderBase, setResumedDraft } from "../../test/sessionScope";
import { currentDraft } from "../session/usePendingDraft";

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
      { id: 9, name: "Safe room" },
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

// #491: input typed in "New storage location…" is kept with this form.
describe("FirearmForm with a new storage location typed on top (003 FR-039)", () => {
  it.each([
    ["untouched", ""],
    ["changed", "Carry gun"],
  ])("keeps it with the %s form, and reopens it on resume", async (_name, nickname) => {
    const user = userEvent.setup();
    const { unmount } = renderForm(<FirearmForm onSubmit={vi.fn()} />);
    if (nickname) await user.type(screen.getByLabelText(/^Nickname/), nickname);
    await user.click(locationField());
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await typeNewLocation(user);

    const draft = currentDraft();
    expect(draft).toMatchObject({ kind: "firearm", mode: "add", label: "New firearm" });
    const values = JSON.stringify(draft?.values);
    expect(values).toContain("Safe room");
    expect(values).toContain("Behind the stairs");
    expect(values).toContain(nickname);

    unmount();
    setResumedDraft(draft);
    renderForm(<FirearmForm onSubmit={vi.fn()} />);
    await expectNewLocationReopened();
    expect(currentDraft()).toEqual(draft);

    const box = screen.getByRole("combobox", { name: "Storage location", hidden: true });
    expect(box).not.toHaveTextContent("Safe room");
    await saveNewLocation(user);
    expect(box).toHaveTextContent("Safe room");
    expect(JSON.stringify(currentDraft())).not.toContain("Behind the stairs");
  });

  it.each([
    ["untouched", ""],
    ["changed", "Carry gun"],
  ])("drops discarded text from the %s form's kept changes", async (_name, nickname) => {
    const user = userEvent.setup();
    renderForm(<FirearmForm onSubmit={vi.fn()} />);
    if (nickname) await user.type(screen.getByLabelText(/^Nickname/), nickname);
    await user.click(locationField());
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await typeNewLocation(user);
    expect(JSON.stringify(currentDraft())).toContain("Safe room");

    const dialog = screen.getByRole("dialog", { name: "Add storage location" });
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await user.click(await screen.findByRole("button", { name: "Discard" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Add storage location" }),
      ).not.toBeInTheDocument(),
    );

    if (!nickname) expect(currentDraft()).toBeNull();
    else {
      const values = JSON.stringify(currentDraft()?.values);
      expect(values).toContain(nickname);
      expect(values).not.toContain("Safe room");
      expect(values).not.toContain("Behind the stairs");
    }
  });

  it("keeps nothing for an untouched form with the dialog open and nothing typed", async () => {
    const user = userEvent.setup();
    renderForm(<FirearmForm onSubmit={vi.fn()} />);
    await user.click(locationField());
    await user.click(await screen.findByRole("option", { name: "New storage location…" }));
    await screen.findByRole("dialog", { name: "Add storage location" });
    expect(currentDraft()).toBeNull();
  });

  it("opens a draft kept before the two new values as before", () => {
    setResumedDraft({
      formVersion: 7,
      kind: "firearm",
      mode: "edit",
      targetId: 4,
      label: "Glock 19 (edit)",
      values: { notes: "Kept earlier" },
    });
    renderForm(<FirearmForm initialValues={saved} onSubmit={vi.fn()} />);
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Kept earlier");
    expect(screen.queryByRole("dialog", { name: "Add storage location" })).not.toBeInTheDocument();
  });
});
