import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { render } from "../../test/sessionScope";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";
import { LocationFormDialog } from "./LocationFormDialog";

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
