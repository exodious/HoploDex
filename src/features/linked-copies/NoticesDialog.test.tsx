import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NoticesDialog } from "./NoticesDialog";
import { notice } from "./testData";
import type { LinkNotice } from "./types";

// 042 US4, FR-012, FR-016: every notice is answered by the person, with
// exactly the answers the core allows for its kind, and nothing is answered
// for them.

function renderNotices(notices: LinkNotice[]) {
  const onAnswer = vi.fn();
  const onOpenChange = vi.fn();
  render(<NoticesDialog open notices={notices} onAnswer={onAnswer} onOpenChange={onOpenChange} />);
  return { onAnswer, onOpenChange };
}

const names = () => screen.getAllByRole("button").map((b) => b.textContent);

describe("042 US4 - NoticesDialog", () => {
  it("offers accept, remove, and remove with the maker for a new copy", async () => {
    const { onAnswer } = renderNotices([notice({ kind: "made" })]);
    expect(names()).toEqual(
      expect.arrayContaining(["Accept", "Remove…", "Remove it and the copy that made it…"]),
    );
    await userEvent.click(screen.getByRole("button", { name: "Accept" }));
    expect(onAnswer).toHaveBeenCalledWith("n1", "accept");
  });

  it("offers accept or remove for a move, and nothing for a first opening or a copy that left", () => {
    renderNotices([
      notice({ id: "m", kind: "moved", about: "Study laptop" }),
      notice({ id: "o", kind: "opened", about: "Garage laptop", needsAnswer: false }),
      notice({ id: "l", kind: "left", about: "Old netbook", needsAnswer: false }),
    ]);
    expect(screen.getAllByRole("button", { name: "Accept" })).toHaveLength(1);
    expect(screen.getAllByRole("button", { name: "Remove…" })).toHaveLength(1);
    expect(screen.getByText(/Garage laptop/)).toBeInTheDocument();
    expect(screen.getByText(/Old netbook/)).toBeInTheDocument();
  });

  it("offers only the removals for tampering, since no keys can be kept", () => {
    renderNotices([notice({ kind: "tampering", about: "Garage laptop" })]);
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
    expect(screen.getByRole("button", { name: "Remove…" })).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Remove it and (the copy that made it|its maker)…/ }),
    ).toBeInTheDocument();
  });

  it("offers to accept a removal, or to remove the sender instead", async () => {
    const { onAnswer } = renderNotices([
      notice({ kind: "removed", about: "Old netbook", by: "Study laptop" }),
    ]);
    expect(screen.getByRole("button", { name: "Accept" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove…" }));
    expect(screen.getByText(/Study laptop/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onAnswer).toHaveBeenCalledWith("n1", "remove");
  });

  it("shows both the time the copy says and the time it was first heard of", () => {
    renderNotices([notice()]);
    expect(screen.getByText(/says/i)).toBeInTheDocument();
    expect(screen.getByText(/first heard/i)).toBeInTheDocument();
  });

  it("confirms a removal first, listing what it cannot take back, with Cancel focused", async () => {
    const { onAnswer } = renderNotices([notice()]);
    await userEvent.click(screen.getByRole("button", { name: "Remove…" }));
    expect(screen.getByText(/keeps the collection as it was/i)).toBeInTheDocument();
    expect(screen.getByText(/already read/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(onAnswer).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Remove" }));
    expect(onAnswer).toHaveBeenCalledWith("n1", "remove");
  });

  it("shows names and dates as the text another copy wrote, said to be only its claim", () => {
    renderNotices([notice({ about: "<img src=x onerror=alert(1)>" })]);
    expect(document.querySelector("img")).toBeNull();
    expect(screen.getByText(/<img src=x onerror=alert\(1\)>/)).toBeInTheDocument();
    expect(screen.getByText(/only what that copy claims|that copy says/i)).toBeInTheDocument();
  });
});
