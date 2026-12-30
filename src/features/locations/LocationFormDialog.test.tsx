import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, screen, waitFor } from "@testing-library/react";
import { useState } from "react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { render, setResumedDraft } from "../../test/sessionScope";
import { currentDraft, getDirtyForm } from "../session/usePendingDraft";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { LocationFormDialog } from "./LocationFormDialog";
import type { StorageLocation } from "./types";

const createStorageLocation = vi.fn();
const updateStorageLocation = vi.fn();

vi.mock("./storageLocationService", () => ({
  createStorageLocation: (_scope: unknown, input: unknown) => createStorageLocation(input),
  updateStorageLocation: (_scope: unknown, id: number, input: unknown) =>
    updateStorageLocation(id, input),
}));

const refresh = vi.fn().mockResolvedValue(undefined);

function renderDialog(props: Partial<Parameters<typeof LocationFormDialog>[0]> = {}) {
  const onOpenChange = vi.fn();
  const onSaved = vi.fn();
  const outerSubmit = vi.fn((event: { preventDefault: () => void }) => event.preventDefault());
  render(
    <CollectionContext.Provider value={{ refresh } as unknown as CollectionState}>
      <form onSubmit={outerSubmit}>
        <LocationFormDialog open onOpenChange={onOpenChange} onSaved={onSaved} {...props} />
      </form>
    </CollectionContext.Provider>,
  );
  return { onOpenChange, onSaved, outerSubmit };
}

beforeEach(() => {
  createStorageLocation.mockReset();
  updateStorageLocation.mockReset();
  refresh.mockClear();
});

describe("LocationFormDialog (029 FR-001, FR-002)", () => {
  it("adds a location from its name and notes, refreshes, and reports it saved", async () => {
    const user = userEvent.setup();
    createStorageLocation.mockResolvedValue({ id: 4, name: "Cabin", notes: "Up north" });
    const { onSaved, onOpenChange } = renderDialog();
    expect(screen.getByRole("dialog", { name: "Add storage location" })).toBeInTheDocument();

    await user.type(screen.getByLabelText(/Name/), "  Cabin ");
    await user.type(screen.getByLabelText("Notes"), "Up north");
    await user.click(screen.getByRole("button", { name: "Add storage location" }));

    expect(createStorageLocation).toHaveBeenCalledWith({ name: "  Cabin ", notes: "Up north" });
    await waitFor(() =>
      expect(onSaved).toHaveBeenCalledWith({ id: 4, name: "Cabin", notes: "Up north" }),
    );
    expect(refresh).toHaveBeenCalledOnce();
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("submits on Enter in the name, and that never submits the form it was opened from", async () => {
    const user = userEvent.setup();
    createStorageLocation.mockResolvedValue({ id: 4, name: "Cabin", notes: null });
    const { outerSubmit } = renderDialog();
    await user.type(screen.getByLabelText(/Name/), "Cabin{Enter}");
    await waitFor(() => expect(createStorageLocation).toHaveBeenCalledOnce());
    expect(outerSubmit).not.toHaveBeenCalled();
  });

  it("asks for a name before sending anything", async () => {
    const user = userEvent.setup();
    renderDialog();
    await user.click(screen.getByRole("button", { name: "Add storage location" }));
    expect(await screen.findByText("Name is required.")).toBeInTheDocument();
    expect(createStorageLocation).not.toHaveBeenCalled();
  });

  it("shows the name the database refuses as a field error and stays open", async () => {
    const user = userEvent.setup();
    createStorageLocation.mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message: "The storage location has validation errors.",
        fieldErrors: { name: "A storage location with this name already exists." },
      }),
    );
    const { onSaved } = renderDialog();
    await user.type(screen.getByLabelText(/Name/), "Home");
    await user.click(screen.getByRole("button", { name: "Add storage location" }));
    expect(
      await screen.findByText("A storage location with this name already exists."),
    ).toBeInTheDocument();
    expect(onSaved).not.toHaveBeenCalled();
    expect(screen.getByLabelText(/Name/)).toHaveFocus();
  });

  it("edits a location with its values filled in, and asks before discarding typed input", async () => {
    const user = userEvent.setup();
    updateStorageLocation.mockResolvedValue({ id: 2, name: "Lodge", notes: null });
    const { onOpenChange } = renderDialog({ location: { id: 2, name: "Cabin", notes: "Old" } });
    expect(screen.getByRole("dialog", { name: "Edit storage location" })).toBeInTheDocument();
    expect(screen.getByLabelText(/Name/)).toHaveValue("Cabin");
    expect(screen.getByLabelText("Notes")).toHaveValue("Old");

    await user.clear(screen.getByLabelText(/Name/));
    await user.type(screen.getByLabelText(/Name/), "Lodge");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(await screen.findByText("Discard changes?")).toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Keep editing" }));

    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() =>
      expect(updateStorageLocation).toHaveBeenCalledWith(2, { name: "Lodge", notes: "Old" }),
    );
  });

  it("closes at once on Cancel when nothing was typed", async () => {
    const user = userEvent.setup();
    const { onOpenChange } = renderDialog();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});

// #491: what is typed here is kept through a lock, as in the other forms.

/** The dialog as a page holds it: it closes when it says so. */
function Host({ location }: { location?: StorageLocation }) {
  const [open, setOpen] = useState(true);
  return (
    <CollectionContext.Provider value={{ refresh } as unknown as CollectionState}>
      <LocationFormDialog open={open} onOpenChange={setOpen} location={location} />
    </CollectionContext.Provider>
  );
}

const cabin: StorageLocation = { id: 2, name: "Cabin", notes: "Old" };

describe("LocationFormDialog unsaved input (003 FR-039)", () => {
  afterEach(() => setResumedDraft(null));

  it("stages typed input as a new location, and a resumed draft fills the form", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<Host />);
    await user.type(screen.getByLabelText(/Name/), "Safe room");
    await user.type(screen.getByLabelText("Notes"), "Behind the stairs");

    const draft = currentDraft();
    expect(draft).toMatchObject({
      kind: "location",
      mode: "add",
      targetId: null,
      label: "New storage location",
    });

    unmount();
    setResumedDraft(draft);
    render(<Host />);
    expect(screen.getByLabelText(/Name/)).toHaveValue("Safe room");
    expect(screen.getByLabelText("Notes")).toHaveValue("Behind the stairs");
  });

  it("resumes an edit over the saved location, and saving keeps nothing", async () => {
    const user = userEvent.setup();
    updateStorageLocation.mockResolvedValue({ ...cabin, name: "Lodge" });
    const { unmount } = render(<Host location={cabin} />);
    await user.clear(screen.getByLabelText(/Name/));
    await user.type(screen.getByLabelText(/Name/), "Lodge");

    const draft = currentDraft();
    expect(draft).toMatchObject({
      kind: "location",
      mode: "edit",
      targetId: 2,
      label: "Cabin (edit)",
    });

    unmount();
    setResumedDraft(draft);
    render(<Host location={cabin} />);
    expect(screen.getByLabelText(/Name/)).toHaveValue("Lodge");
    expect(screen.getByLabelText("Notes")).toHaveValue("Old");

    await user.click(screen.getByRole("button", { name: "Save changes" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(currentDraft()).toBeNull();
  });

  it("keeps nothing once Cancel discards the input", async () => {
    const user = userEvent.setup();
    render(<Host />);
    await user.type(screen.getByLabelText(/Name/), "Safe room");
    expect(currentDraft()).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await user.click(await screen.findByRole("button", { name: "Discard" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(currentDraft()).toBeNull();
  });

  it("keeps nothing for an untouched add or edit, or an edit put back as saved", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<Host />);
    expect(currentDraft()).toBeNull();
    unmount();

    render(<Host location={cabin} />);
    expect(currentDraft()).toBeNull();
    await user.type(screen.getByLabelText(/Name/), "s");
    await user.type(screen.getByLabelText(/Name/), "{Backspace}");
    expect(currentDraft()).toBeNull();
  });

  it("saves through the form's own submit when the question is answered Save", async () => {
    const user = userEvent.setup();
    createStorageLocation.mockResolvedValue({ id: 4, name: "Safe room", notes: null });
    render(<Host />);
    await user.type(screen.getByLabelText(/Name/), "Safe room");

    await act(async () => {
      await expect(getDirtyForm()!.submit()).resolves.toBe(true);
    });
    expect(createStorageLocation).toHaveBeenCalledWith({ name: "Safe room", notes: null });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("answers false from submit without a name, leaving the form showing why", async () => {
    const user = userEvent.setup();
    render(<Host />);
    await user.type(screen.getByLabelText("Notes"), "Behind the stairs");

    await act(async () => {
      await expect(getDirtyForm()!.submit()).resolves.toBe(false);
    });
    expect(createStorageLocation).not.toHaveBeenCalled();
    expect(screen.getByText("Name is required.")).toBeInTheDocument();
  });

  it("shortens the label of a name at the 200-character limit", async () => {
    const user = userEvent.setup();
    const name = "A".repeat(200);
    render(<Host location={{ id: 2, name, notes: null }} />);
    await user.type(screen.getByLabelText("Notes"), "x");

    const label = currentDraft()?.label ?? "";
    expect(label).toContain("AAAAAAAAAA");
    expect([...label].length).toBeLessThanOrEqual(200);
  });
});
