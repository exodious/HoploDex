import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MakeLinkedCopyForm } from "./MakeLinkedCopyForm";

// 042 US1-1, SC-004: once the copy is made, the dialog says what to do next on
// the other computer, and stays until the person closes it.

describe("042 US1 - MakeLinkedCopyForm after the copy is made", () => {
  it("says what to do on the other computer, then closes with Done", async () => {
    const onOpenChange = vi.fn();
    render(
      <MakeLinkedCopyForm
        open
        needsOwnName={false}
        exchangeFolder="D:\\HoploDex exchange"
        onChooseFolder={vi.fn()}
        onChooseDestination={vi.fn().mockResolvedValue({ token: "t1", label: "E:\\" })}
        onSubmit={vi.fn().mockResolvedValue(undefined)}
        onExchangeNow={vi.fn()}
        onOpenChange={onOpenChange}
      />,
    );
    await userEvent.type(screen.getByLabelText("Name of the new copy"), "Study laptop");
    await userEvent.click(screen.getByRole("button", { name: "Choose where to save it…" }));
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy" }));

    expect(await screen.findByText(/move that file to the other computer/)).toBeInTheDocument();
    expect(screen.getByText(/choose the same exchange folder/)).toBeInTheDocument();
    expect(onOpenChange).not.toHaveBeenCalled();
    const done = screen.getByRole("button", { name: "Done" });
    expect(done).toHaveFocus();
    await userEvent.click(done);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
