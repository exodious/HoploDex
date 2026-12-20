import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { MakeLinkedCopyForm } from "./MakeLinkedCopyForm";

// 042 US1, FR-013, FR-017: make a linked copy: this copy's name only the first
// time, the new copy's name, the folder only when none is chosen, where to
// save it. The passphrase is asked in the app's own window, never here.

function renderForm(over: Partial<React.ComponentProps<typeof MakeLinkedCopyForm>> = {}) {
  const props = {
    open: true,
    needsOwnName: true,
    exchangeFolder: "D:\\HoploDex exchange" as string | undefined,
    onChooseFolder: vi.fn().mockResolvedValue(undefined),
    onChooseDestination: vi.fn().mockResolvedValue({ token: "t1", label: "E:\\Study laptop" }),
    onSubmit: vi.fn().mockResolvedValue(undefined),
    onExchangeNow: vi.fn(),
    onOpenChange: vi.fn(),
    ...over,
  };
  render(<MakeLinkedCopyForm {...props} />);
  return props;
}

async function fill(thisName: string | null, name: string) {
  if (thisName !== null) await userEvent.type(screen.getByLabelText("Name of this copy"), thisName);
  await userEvent.type(screen.getByLabelText("Name of the new copy"), name);
  await userEvent.click(screen.getByRole("button", { name: "Choose where to save it…" }));
}

describe("042 US1 - MakeLinkedCopyForm", () => {
  it("asks for this copy's name only the first time", () => {
    renderForm({ needsOwnName: false });
    expect(screen.queryByLabelText("Name of this copy")).toBeNull();
    expect(screen.getByLabelText("Name of the new copy")).toBeInTheDocument();
  });

  it("asks for the exchange folder only when none is chosen", async () => {
    const withFolder = renderForm();
    expect(screen.queryByRole("button", { name: "Choose folder…" })).toBeNull();
    expect(withFolder.onChooseFolder).not.toHaveBeenCalled();
  });

  it("keeps Make off until the names, the folder and the place to save are given", async () => {
    const props = renderForm({ exchangeFolder: undefined });
    const make = screen.getByRole("button", { name: "Make a linked copy" });
    expect(make).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Choose folder…" }));
    expect(props.onChooseFolder).toHaveBeenCalledTimes(1);
  });

  it("limits a name like a database name: 120 characters", async () => {
    renderForm({ needsOwnName: false });
    await userEvent.type(screen.getByLabelText("Name of the new copy"), "x".repeat(121));
    expect(screen.getByLabelText("Name of the new copy")).toHaveValue("x".repeat(120));
  });

  it("submits the names and the chosen place, with no passphrase field on the page", async () => {
    const props = renderForm();
    expect(screen.queryByLabelText(/passphrase/i)).toBeNull();
    await fill("Home desktop", "Study laptop");
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy" }));
    expect(props.onSubmit).toHaveBeenCalledWith({
      thisName: "Home desktop",
      name: "Study laptop",
      destinationToken: "t1",
    });
  });

  it("submits on Enter in a name field when it can be submitted (one Enter rule)", async () => {
    const props = renderForm({ needsOwnName: false });
    await fill(null, "Study laptop");
    await userEvent.type(screen.getByLabelText("Name of the new copy"), "{Enter}");
    expect(props.onSubmit).toHaveBeenCalledTimes(1);
  });

  it("explains a refusal while changes wait and offers Exchange now", async () => {
    const props = renderForm({
      needsOwnName: false,
      onSubmit: vi.fn().mockRejectedValue(
        new CommandFailure({
          code: "LINK_CHANGES_WAITING",
          message: "Changes from another copy are waiting. Apply them first.",
        }),
      ),
    });
    await fill(null, "Study laptop");
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy" }));
    await waitFor(() => expect(screen.getByText(/waiting\. Apply them first/)).toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: "Exchange now" }));
    expect(props.onExchangeNow).toHaveBeenCalledTimes(1);
  });
});
