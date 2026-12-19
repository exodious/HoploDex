import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { MakeLinkedCopyForm } from "./MakeLinkedCopyForm";

// 042 FR-013, FR-017: what the backend refuses of the name or the folder is
// said on that field (the keys are the ones `make_linked_copy` answers with).

describe("042 US1 - MakeLinkedCopyForm with a refused name or folder", () => {
  it("says both on their fields and stays open", async () => {
    render(
      <MakeLinkedCopyForm
        open
        needsOwnName={false}
        exchangeFolder="D:\\HoploDex exchange"
        onChooseFolder={vi.fn()}
        onChooseDestination={vi.fn().mockResolvedValue({ token: "t1", label: "E:\\" })}
        onSubmit={vi.fn().mockRejectedValue(
          new CommandFailure({
            code: "VALIDATION_ERROR",
            message: "Check the new database's details.",
            fieldErrors: { newName: "No colons in a name.", destination: "Out of reach." },
          }),
        )}
        onExchangeNow={vi.fn()}
        onOpenChange={vi.fn()}
      />,
    );
    await userEvent.type(screen.getByLabelText("Name of the new copy"), "Safe: cabin");
    await userEvent.click(screen.getByRole("button", { name: "Choose where to save it…" }));
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy" }));

    expect(await screen.findByText("No colons in a name.")).toBeInTheDocument();
    expect(screen.getByText("Out of reach.")).toBeInTheDocument();
  });
});
