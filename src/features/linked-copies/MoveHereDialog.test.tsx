import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MoveHereDialog } from "./MoveHereDialog";

// 042 US5, FR-014: moving a copy to this computer needs a ticked confirmation;
// the passphrase is typed in the app's own window.

function renderMove() {
  const onMove = vi.fn();
  const onOpenChange = vi.fn();
  render(<MoveHereDialog open name="Study laptop" onMove={onMove} onOpenChange={onOpenChange} />);
  return { onMove, onOpenChange };
}

describe("042 US5 - MoveHereDialog", () => {
  it("keeps Move off until the confirmation is ticked", async () => {
    const { onMove } = renderMove();
    const move = screen.getByRole("button", { name: "Move" });
    expect(move).toBeDisabled();
    await userEvent.click(
      screen.getByRole("checkbox", { name: "This copy is no longer used on any other computer" }),
    );
    expect(move).toBeEnabled();
    await userEvent.click(move);
    expect(onMove).toHaveBeenCalledTimes(1);
  });

  it("never asks for the passphrase on the page, and says where it is asked", () => {
    renderMove();
    expect(screen.queryByLabelText(/passphrase/i)).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByText(/passphrase window/i)).toBeInTheDocument();
  });

  it("does nothing on Enter until it can be submitted, then submits (one Enter rule)", async () => {
    const { onMove } = renderMove();
    const box = screen.getByRole("checkbox");
    box.focus();
    await userEvent.keyboard("{Enter}");
    expect(onMove).not.toHaveBeenCalled();
    await userEvent.click(box);
    screen.getByRole("button", { name: "Move" }).focus();
    await userEvent.keyboard("{Enter}");
    expect(onMove).toHaveBeenCalledTimes(1);
  });

  it("closes with Cancel and moves nothing", async () => {
    const { onMove, onOpenChange } = renderMove();
    await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(onMove).not.toHaveBeenCalled();
  });
});
