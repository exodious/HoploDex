import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { LinkedCopiesDialog } from "./LinkedCopiesDialog";
import { linkState } from "./testData";

// 042 US1, US6, US7: everything about the link in one dialog.

function renderDialog(state = linkState()) {
  const handlers = {
    onOpenChange: vi.fn(),
    onExchangeNow: vi.fn(),
    onChangeFolder: vi.fn(),
    onMakeCopy: vi.fn(),
    onRemove: vi.fn(),
    onGiveUp: vi.fn(),
    onUnlink: vi.fn(),
    onCompare: vi.fn(),
  };
  render(<LinkedCopiesDialog open state={state} {...handlers} />);
  return handlers;
}

describe("042 US1 - LinkedCopiesDialog", () => {
  it("explains linking for a collection that is not linked, and offers to make a copy", async () => {
    const h = renderDialog(linkState({ linked: false, copies: [] }));
    expect(screen.getByText(/each computer keeps its own copy/i)).toBeInTheDocument();
    expect(screen.getByText(/still opens on one computer at a time/i)).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Make a linked copy…" }));
    expect(h.onMakeCopy).toHaveBeenCalledTimes(1);
  });

  it("shows this copy, its folder and the copies with when each was last heard from", async () => {
    const h = renderDialog();
    expect(screen.getByText("D:\\HoploDex exchange")).toBeInTheDocument();
    const table = screen.getByRole("table");
    expect(
      within(table).getByRole("columnheader", { name: /last heard from/i }),
    ).toBeInTheDocument();
    expect(within(table).getByText("Study laptop")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Change…" }));
    expect(h.onChangeFolder).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("button", { name: "Exchange now" }));
    expect(h.onExchangeNow).toHaveBeenCalledTimes(1);
  });

  it("offers Remove only on the other copies", async () => {
    const h = renderDialog();
    const buttons = screen.getAllByRole("button", { name: "Remove…" });
    expect(buttons).toHaveLength(1);
    await userEvent.click(buttons[0]);
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(h.onRemove).toHaveBeenCalledWith("c2");
  });
});

describe("042 US6 - LinkedCopiesDialog", () => {
  it("lists a file that never arrived and lets the person give up on it after a warning", async () => {
    const h = renderDialog(
      linkState({
        held: [{ copyId: "c2", copyName: "Study laptop", number: 4, reason: "predecessor" }],
      }),
    );
    expect(screen.getByText(/missing|hasn.t arrived|never arrived/i)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Give up on it…" }));
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Give up" }));
    expect(h.onGiveUp).toHaveBeenCalledWith("c2", 4);
  });

  it("confirms Unlink with Cancel focused, offers to send unsent changes first, and says what happens to the last copy", async () => {
    const h = renderDialog();
    await userEvent.click(screen.getByRole("button", { name: "Unlink this copy…" }));
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    const send = screen.getByRole("checkbox", { name: /send my unsent changes first/i });
    expect(send).toBeChecked();
    await userEvent.click(send);
    await userEvent.click(screen.getByRole("button", { name: "Unlink" }));
    expect(h.onUnlink).toHaveBeenCalledWith({ sendFirst: false });
  });

  it("warns that unlinking the last copy securely deletes every file of the link", async () => {
    renderDialog(linkState({ copies: [linkState().copies[0]] }));
    await userEvent.click(screen.getByRole("button", { name: "Unlink this copy…" }));
    expect(
      screen.getByText(/every file of the link in the folder is securely deleted/i),
    ).toBeInTheDocument();
  });
});

describe("042 US7 - LinkedCopiesDialog", () => {
  it("offers Compare with another copy on a copy reported as not matching", async () => {
    const h = renderDialog(
      linkState({ problems: [{ kind: "mismatch", copy: "Study laptop", copyId: "c2" }] }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Compare with another copy…" }));
    expect(h.onCompare).toHaveBeenCalledWith("c2");
  });

  it("offers it nowhere when nothing is wrong", () => {
    renderDialog();
    expect(screen.queryByRole("button", { name: "Compare with another copy…" })).toBeNull();
  });
});
